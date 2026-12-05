//! Spatial IMEX (`ARK4(3)6L[2]SA`) zero-allocation adapters for [`DiffusionGrid`]
//! and [`SeparableStages`], plus the public [`crate::VigilODE::solve_imex`] facade.

use rodas5p_core::{CoreError, CoreResult, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexDenseSegments, ImexRosenbrockConfig, ImexRosenbrockResult,
    ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear, OutputSchedule,
};
use serde::Serialize;

use crate::spatial::separable::DeclaredKernel;
use crate::spatial::{BoxTransform, DiffusionGrid, SeparableStages, SpatialRows};
use crate::{Atol, Callback, FailureReason, Options, SolveError, Status, Unsupported, WorkRecord};

/// Zero-allocation [`ImexStiffLinear`] backend for a single [`DiffusionGrid`] (periodic
/// 2D/3D box or latitude-longitude sphere) or [`SeparableStages`] operator `L + c I`.
///
/// `apply_l` executes [`DiffusionGrid::apply`] plus `linear_rate * y` in-place with zero
/// heap allocations. `prepare_shifted` and `solve_shifted_into` solve `(I - shift * L) u = rhs`
/// via the exact FFT / spherical FFT+Thomas `DeclaredKernel` scaled by `z = 1.0 / shift`:
/// `(z I - L) u = rhs / shift`.
pub struct SeparableImexLinear {
    grid: DiffusionGrid,
    linear_rate: f64,
    rows: SpatialRows,
    periodic_central_rate: Option<f64>,
    kernel: DeclaredKernel,
    prepared_shift_bits: Option<u64>,
    inv_shift: f64,
    zero_shift: bool,
}

// Grow a nonoverlapping TwoSum expansion. Ordinary IEEE binary64 operations
// retain the exact sum; no fast-math/reassociation is used. At most seven
// terms (one diagonal and two edges per axis) are needed. Setup only.
fn exact_periodic_diagonal_balance(diagonal: f64, rates: &[f64]) -> bool {
    let mut expansion = [0.0f64; 7];
    let mut len = 0;
    for value in std::iter::once(diagonal).chain(rates.iter().flat_map(|&r| [r, r])) {
        let mut q = value;
        let mut next = [0.0f64; 7];
        let mut n = 0;
        for &a in &expansion[..len] {
            let s = q + a;
            let bv = s - q;
            let av = s - bv;
            let error = (q - av) + (a - bv);
            if ![s, bv, av, error].iter().all(|x| x.is_finite()) {
                return false;
            }
            if error != 0.0 {
                next[n] = error;
                n += 1;
            }
            q = s;
        }
        if q != 0.0 {
            next[n] = q;
            n += 1;
        }
        expansion = next;
        len = n;
    }
    len == 0
}

impl SeparableImexLinear {
    /// Construct a separable IMEX linear operator `L + linear_rate I` on `grid`.
    pub fn new(
        grid: &DiffusionGrid,
        linear_rate: f64,
        rows: SpatialRows,
    ) -> Result<Self, SolveError> {
        let stages = grid.separable_stages(linear_rate)?;
        Self::from_stages(&stages, rows)
    }

    /// Check a canonical CSC descriptor against a declared constant scalar periodic
    /// diffusion stencil, then construct its existing Fourier shifted solver.
    ///
    /// Cells has one to three axes, with axis 0 fastest. Each rate is the
    /// already-discretized diffusivity / spacing^2, in inverse-time units.
    /// Every axis has at least two cells. Coincident neighbors on a two-cell
    /// axis contribute twice. Explicit zero entries and omitted zero entries
    /// have identical semantics.
    /// The exposed grid uses unit index-cell lengths and measures; physical
    /// lengths or cell volumes cannot be reconstructed from rates alone.
    ///
    /// Admission checks every stored coefficient and every required neighbor.
    /// The diagonal must be the negative *exact real* sum of the binary64
    /// edge rates, not merely a rounded approximation. Thus a mathematically
    /// similar descriptor with a rounded, unbalanced diagonal may be refused;
    /// the caller can retain the generic sparse solver. No approximate
    /// declaration, case-name selection, or silent fallback is performed.
    ///
    /// This setup check establishes equality of the represented operators.
    /// Floating FFT evaluation still rounds; it is not a residual certificate
    /// or a global integration-error guarantee. The usual finite-positive
    /// reciprocal-shift range of this backend remains applicable.
    pub fn from_checked_sparse_periodic_diffusion(
        linear_part: &rodas5p_integrators::SparseLinearPart,
        cells: &[usize],
        rates: &[f64],
        rows: SpatialRows,
    ) -> Result<Self, SolveError> {
        let invalid = |message: &str| {
            SolveError::InvalidInput(format!("checked periodic diffusion: {message}"))
        };
        linear_part
            .validate()
            .map_err(|e| invalid(&e.to_string()))?;
        if !(1..=3).contains(&cells.len()) || rates.len() != cells.len() {
            return Err(invalid("one to three matching cell/rate axes are required"));
        }
        if cells.iter().any(|&n| n < 2) || rates.iter().any(|&r| !r.is_finite() || r < 0.0) {
            return Err(invalid(
                "each axis needs at least two cells and a finite nonnegative rate",
            ));
        }
        let n = cells
            .iter()
            .try_fold(1usize, |n, &m| n.checked_mul(m))
            .ok_or_else(|| invalid("dimension product overflow"))?;
        if linear_part.nrows != n || linear_part.ncols != n {
            return Err(invalid("CSC dimension does not match the declared grid"));
        }
        // Read the diagonal from the descriptor; exact expansion arithmetic
        // prevents rounded cancellation from silently changing the zero mode.
        let diagonal = linear_part.row_idx[linear_part.col_ptr[0]..linear_part.col_ptr[1]]
            .binary_search(&0)
            .ok()
            .map_or(0.0, |k| linear_part.values[linear_part.col_ptr[0] + k]);
        if !exact_periodic_diagonal_balance(diagonal, rates) {
            return Err(invalid(
                "diagonal is not the negative exact sum of the represented edge rates",
            ));
        }
        for col in 0..n {
            let mut expected = [(0usize, 0.0f64); 6];
            let mut count = 0;
            let mut stride = 1;
            for (&m, &rate) in cells.iter().zip(rates) {
                let x = (col / stride) % m;
                let start = col - x * stride;
                for neighbor in [(x + m - 1) % m, (x + 1) % m] {
                    let row = start + neighbor * stride;
                    if let Some((_, value)) = expected[..count].iter_mut().find(|(i, _)| *i == row)
                    {
                        *value += rate;
                        if !value.is_finite() {
                            return Err(invalid("aggregated periodic edge rate overflow"));
                        }
                    } else {
                        expected[count] = (row, rate);
                        count += 1;
                    }
                }
                stride *= m;
            }
            let lo = linear_part.col_ptr[col];
            let hi = linear_part.col_ptr[col + 1];
            let stored_rows = &linear_part.row_idx[lo..hi];
            let stored_values = &linear_part.values[lo..hi];
            let stored_diagonal = stored_rows
                .binary_search(&col)
                .ok()
                .map_or(0.0, |k| stored_values[k]);
            if stored_diagonal != diagonal {
                return Err(invalid("nonuniform or missing diagonal"));
            }
            for (&row, &value) in stored_rows.iter().zip(stored_values) {
                let wanted = if row == col {
                    diagonal
                } else {
                    expected[..count]
                        .iter()
                        .find(|(i, _)| *i == row)
                        .map_or(0.0, |(_, v)| *v)
                };
                if value != wanted {
                    return Err(invalid("CSC coefficient or periodic structure mismatch"));
                }
            }
            for &(row, wanted) in &expected[..count] {
                let got = stored_rows
                    .binary_search(&row)
                    .ok()
                    .map_or(0.0, |k| stored_values[k]);
                if got != wanted {
                    return Err(invalid("required periodic neighbor is absent"));
                }
            }
        }
        // Unit index cells preserve the supplied rate bits: length / cells = 1.
        let stages = match cells.len() {
            1 => SeparableStages::periodic_upwind_line(
                cells[0],
                cells[0] as f64,
                rates[0],
                0.0,
                0.0,
            )?,
            2 => DiffusionGrid::periodic_box(
                [cells[0], cells[1]],
                [cells[0] as f64, cells[1] as f64],
                [rates[0], rates[1]],
            )?
            .separable_stages(0.0)?,
            3 => DiffusionGrid::periodic_box(
                [cells[0], cells[1], cells[2]],
                [cells[0] as f64, cells[1] as f64, cells[2] as f64],
                [rates[0], rates[1], rates[2]],
            )?
            .separable_stages(0.0)?,
            _ => unreachable!("axis count validated"),
        };
        Self::from_stages(&stages, rows)
    }

    /// Construct a separable IMEX linear operator from an existing [`SeparableStages`].
    pub fn from_stages(stages: &SeparableStages, rows: SpatialRows) -> Result<Self, SolveError> {
        let periodic_central_rate = stages.periodic_upwind_rate();
        if periodic_central_rate.is_some() && !stages.grid().is_1d_periodic_box() {
            return Err(SolveError::InvalidInput(
                "periodic central advection in SeparableImexLinear requires a 1D periodic box"
                    .into(),
            ));
        }
        let kernel = stages.declared_kernel();
        Ok(Self {
            grid: stages.grid().clone(),
            linear_rate: stages.linear_rate(),
            rows,
            periodic_central_rate,
            kernel,
            prepared_shift_bits: None,
            inv_shift: 0.0,
            zero_shift: false,
        })
    }

    /// Rebuild the internal box FFT kernel using `transform` (`PairedReal` or `Complex`).
    pub fn with_box_transform(self, transform: BoxTransform) -> Result<Self, SolveError> {
        if self.periodic_central_rate.is_some() {
            return Err(SolveError::InvalidInput(
                "with_box_transform on periodic_upwind_line should be set on SeparableStages before SeparableImexLinear::from_stages".into(),
            ));
        }
        let stages = self
            .grid
            .separable_stages(self.linear_rate)?
            .with_box_transform(transform);
        Self::from_stages(&stages, self.rows)
    }

    /// Underlying spatial diffusion grid.
    pub fn grid(&self) -> &DiffusionGrid {
        &self.grid
    }

    /// Declared linear rate `c` of `L + c I`.
    pub fn linear_rate(&self) -> f64 {
        self.linear_rate
    }

    fn apply_l_raw(&self, y: &[f64], out: &mut [f64]) -> CoreResult<()> {
        self.grid
            .apply(y, out, self.rows)
            .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
        if let Some(v) = self.periodic_central_rate
            && v != 0.0
        {
            debug_assert!(self.grid.is_1d_periodic_box());
            let n = self.grid.dimension();
            for (i, dst) in out.iter_mut().enumerate() {
                let prev = if i == 0 { n - 1 } else { i - 1 };
                let next = if i + 1 == n { 0 } else { i + 1 };
                *dst -= 0.5 * v * (y[next] - y[prev]);
            }
        }
        if self.linear_rate != 0.0 {
            let c = self.linear_rate;
            for (dst, &yi) in out.iter_mut().zip(y) {
                *dst += c * yi;
            }
        }
        Ok(())
    }

    fn prepare_shifted_raw(&mut self, shift: f64) -> CoreResult<bool> {
        let bits = shift.to_bits();
        if self.prepared_shift_bits == Some(bits) {
            return Ok(false);
        }
        self.prepared_shift_bits = None;
        if shift == 0.0 {
            self.zero_shift = true;
            self.inv_shift = 0.0;
            self.prepared_shift_bits = Some(bits);
            return Ok(true);
        }
        let z = 1.0 / shift;
        if !z.is_finite() || z <= 0.0 {
            return Err(CoreError::LinearSolve(format!(
                "SeparableImexLinear: shift 1/(h*gamma) for shift={shift} is outside finite positive binary64 range"
            )));
        }
        self.zero_shift = false;
        self.kernel.prepare(z)?;
        self.inv_shift = z;
        self.prepared_shift_bits = Some(bits);
        Ok(true)
    }

    fn solve_shifted_raw(&mut self, rhs: &[f64], u: &mut [f64]) -> CoreResult<()> {
        if self.prepared_shift_bits.is_none() {
            return Err(CoreError::LinearSolve(
                "SeparableImexLinear::solve_shifted_into called before prepare_shifted".into(),
            ));
        }
        if self.zero_shift {
            u.copy_from_slice(rhs);
            return Ok(());
        }
        let inv_shift = self.inv_shift;
        for (dst, &r) in u.iter_mut().zip(rhs) {
            *dst = r * inv_shift;
        }
        self.kernel.solve(u);
        Ok(())
    }
}

impl ImexStiffLinear for SeparableImexLinear {
    fn dimension(&self) -> usize {
        self.grid.dimension()
    }

    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() {
            return Err(CoreError::NonFinite("apply_l time must be finite".into()));
        }
        let n = self.dimension();
        if y.len() != n || out.len() != n {
            return Err(CoreError::Dimension(
                "SeparableImexLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableImexLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        self.apply_l_raw(y, out)?;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableImexLinear::apply_l output contains NaN/Inf".into(),
            ));
        }
        counters.linear_matvecs = counters.linear_matvecs.saturating_add(1);
        counters.linear_matvec_vectors = counters.linear_matvec_vectors.saturating_add(1);
        Ok(())
    }

    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() || !shift.is_finite() || shift < 0.0 {
            return Err(CoreError::InvalidInput(
                "SeparableImexLinear::prepare_shifted requires finite t and shift >= 0".into(),
            ));
        }
        if self.prepare_shifted_raw(shift)? {
            counters.direct_factorizations = counters.direct_factorizations.saturating_add(1);
        }
        Ok(())
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let n = self.dimension();
        if rhs.len() != n || u.len() != n {
            return Err(CoreError::Dimension(
                "SeparableImexLinear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableImexLinear::solve_shifted_into RHS contains NaN/Inf".into(),
            ));
        }
        self.solve_shifted_raw(rhs, u)?;
        if !u.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableImexLinear::solve_shifted_into output contains NaN/Inf".into(),
            ));
        }
        counters.linear_solves = counters.linear_solves.saturating_add(1);
        counters.direct_solve_calls = counters.direct_solve_calls.saturating_add(1);
        Ok(())
    }
}

/// Multi-component block-diagonal [`ImexStiffLinear`] adapter wrapping independent
/// [`SeparableImexLinear`] blocks stored contiguously (for multi-species reaction-diffusion
/// systems such as Gray–Scott and Brusselator).
pub struct SeparableBlockImexLinear {
    blocks: Vec<SeparableImexLinear>,
    offsets: Vec<usize>,
    dimension: usize,
}

impl SeparableBlockImexLinear {
    /// Construct a block-diagonal separable IMEX operator from ordered species `blocks`.
    pub fn new(blocks: Vec<SeparableImexLinear>) -> Result<Self, SolveError> {
        if blocks.is_empty() {
            return Err(SolveError::InvalidInput(
                "SeparableBlockImexLinear requires at least one block".into(),
            ));
        }
        let mut offsets = Vec::with_capacity(blocks.len());
        let mut total = 0usize;
        for b in &blocks {
            offsets.push(total);
            total = total.checked_add(b.dimension()).ok_or_else(|| {
                SolveError::InvalidInput("SeparableBlockImexLinear dimension overflow".into())
            })?;
        }
        Ok(Self {
            blocks,
            offsets,
            dimension: total,
        })
    }

    /// Read-only view of the underlying component blocks.
    pub fn blocks(&self) -> &[SeparableImexLinear] {
        &self.blocks
    }
}

impl ImexStiffLinear for SeparableBlockImexLinear {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() {
            return Err(CoreError::NonFinite("apply_l time must be finite".into()));
        }
        if y.len() != self.dimension || out.len() != self.dimension {
            return Err(CoreError::Dimension(
                "SeparableBlockImexLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableBlockImexLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        for (block, &off) in self.blocks.iter().zip(&self.offsets) {
            let dim = block.dimension();
            block.apply_l_raw(&y[off..off + dim], &mut out[off..off + dim])?;
        }
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableBlockImexLinear::apply_l output contains NaN/Inf".into(),
            ));
        }
        counters.linear_matvecs = counters.linear_matvecs.saturating_add(1);
        counters.linear_matvec_vectors = counters.linear_matvec_vectors.saturating_add(1);
        Ok(())
    }

    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() || !shift.is_finite() || shift < 0.0 {
            return Err(CoreError::InvalidInput(
                "SeparableBlockImexLinear::prepare_shifted requires finite t and shift >= 0".into(),
            ));
        }
        let mut refactored = false;
        for idx in 0..self.blocks.len() {
            match self.blocks[idx].prepare_shifted_raw(shift) {
                Ok(changed) => {
                    if changed {
                        refactored = true;
                    }
                }
                Err(e) => {
                    for b in &mut self.blocks {
                        b.prepared_shift_bits = None;
                    }
                    return Err(e);
                }
            }
        }
        if refactored {
            counters.direct_factorizations = counters.direct_factorizations.saturating_add(1);
        }
        Ok(())
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if rhs.len() != self.dimension || u.len() != self.dimension {
            return Err(CoreError::Dimension(
                "SeparableBlockImexLinear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableBlockImexLinear::solve_shifted_into RHS contains NaN/Inf".into(),
            ));
        }
        for (block, &off) in self.blocks.iter_mut().zip(&self.offsets) {
            let dim = block.dimension();
            block.solve_shifted_raw(&rhs[off..off + dim], &mut u[off..off + dim])?;
        }
        if !u.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SeparableBlockImexLinear::solve_shifted_into output contains NaN/Inf".into(),
            ));
        }
        counters.linear_solves = counters.linear_solves.saturating_add(1);
        counters.direct_solve_calls = counters.direct_solve_calls.saturating_add(1);
        Ok(())
    }
}

/// Statistics and work record for a partitioned IMEX solve via [`crate::VigilODE::solve_imex`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ImexStats {
    /// Solver options supplied by the caller.
    pub options: Options,
    /// IMEX-Rosenbrock configuration used.
    pub config: ImexRosenbrockConfig,
    /// Requested integration span `(t0, tf)`.
    pub t_span: (f64, f64),
    /// State dimension.
    pub dimension: usize,
    /// Total step attempts (accepted + rejected).
    pub attempts: usize,
    /// Accepted steps.
    pub accepted_steps: usize,
    /// Rejected steps.
    pub rejected_steps: usize,
    /// Internal accepted steps.
    pub internal_steps: usize,
    /// Steps clipped to land on scheduled output points.
    pub output_clipped_steps: usize,
    /// Exact work counters charged across the integration.
    pub counters: WorkRecord,
    /// Number of `ROS-IMEX-DC` defect sweeps applied.
    pub defect_sweeps_applied: u64,
    /// Driver identifier (`imex-ark43-6l2sa-v1`).
    pub driver: &'static str,
    /// Driver status message.
    pub message: String,
}

/// Result returned by [`crate::VigilODE::solve_imex`] and [`crate::VigilODE::solve_imex_with_workspace`].
#[derive(Clone, Debug)]
pub struct ImexSolution {
    /// Output times (every accepted step when `options.dense_output == true`, or scheduled times).
    pub t: Vec<f64>,
    /// States matching [`Self::t`].
    pub y: Vec<Vec<f64>>,
    /// Run outcome (`Success` or `Failed`).
    pub status: Status,
    /// Detailed IMEX run statistics and work counters.
    pub stats: ImexStats,
    /// Stage critical depth (`5` for `ARK4(3)6L[2]SA`).
    pub critical_depth: usize,
    dense: Option<ImexDenseSegments>,
}

impl ImexSolution {
    /// True when integration reached `t_span.1`.
    pub fn is_success(&self) -> bool {
        self.status == Status::Success
    }

    /// Last recorded output state.
    pub fn final_state(&self) -> Option<&[f64]> {
        self.y.last().map(Vec::as_slice)
    }

    /// Exact work record for the integration.
    pub fn work(&self) -> WorkRecord {
        self.stats.counters
    }

    /// Number of accepted steps.
    pub fn accepted_steps(&self) -> usize {
        self.stats.accepted_steps
    }

    /// Number of rejected steps.
    pub fn rejected_steps(&self) -> usize {
        self.stats.rejected_steps
    }

    /// Evaluate the state at `t`.
    ///
    /// With `options.dense_output == true`, evaluates the exact 3rd-order stiffly-bounded
    /// `ARK4(3)6L[2]SA` cubic `D1/D2/D3` interpolant on any `t` within the accepted span.
    /// Without dense output, returns stored scheduled states when `t` appears in [`Self::t`].
    pub fn at(&self, t: f64) -> Option<Vec<f64>> {
        if let Some(segs) = &self.dense {
            let mut out = vec![0.0; segs.dimension()];
            self.at_into(t, &mut out)?;
            Some(out)
        } else {
            self.t
                .iter()
                .position(|&time| time == t)
                .map(|idx| self.y[idx].clone())
        }
    }

    /// Zero-allocation evaluation of the state at `t` into `out`.
    pub fn at_into(&self, t: f64, out: &mut [f64]) -> Option<()> {
        if let Some(segs) = &self.dense {
            if t > *self.t.last()? {
                return None;
            }
            segs.evaluate_into(t, out).ok()
        } else {
            let idx = self.t.iter().position(|&time| time == t)?;
            let row = &self.y[idx];
            if out.len() != row.len() {
                return None;
            }
            out.copy_from_slice(row);
            Some(())
        }
    }
}

fn validate_imex_request(
    problem: &ImexSplitProblem,
    linear: &dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    config: &ImexRosenbrockConfig,
) -> Result<f64, SolveError> {
    let n = problem.dimension;
    if n == 0 {
        return Err(SolveError::InvalidInput(
            "IMEX problem dimension must be positive".into(),
        ));
    }
    if linear.dimension() != n {
        return Err(SolveError::InvalidInput(format!(
            "IMEX linear backend dimension {} does not match problem dimension {n}",
            linear.dimension()
        )));
    }
    if y0.len() != n {
        return Err(SolveError::InvalidInput(format!(
            "y0 length {} does not match problem dimension {n}",
            y0.len()
        )));
    }
    if !y0.iter().all(|v| v.is_finite()) {
        return Err(SolveError::InvalidInput(
            "y0 contains non-finite values".into(),
        ));
    }
    if !span.0.is_finite() || !span.1.is_finite() || span.0 > span.1 {
        return Err(SolveError::InvalidInput(format!(
            "span ({:e}, {:e}) must be finite with t0 <= t1",
            span.0, span.1
        )));
    }
    if !options.rtol.is_finite() || options.rtol <= 0.0 {
        return Err(SolveError::InvalidInput(format!(
            "rtol must be finite and > 0.0, got {}",
            options.rtol
        )));
    }
    if !options.h0.is_finite() || options.h0 <= 0.0 {
        return Err(SolveError::InvalidInput(format!(
            "h0 must be finite and > 0.0, got {}",
            options.h0
        )));
    }
    if options.max_steps == 0 {
        return Err(SolveError::InvalidInput("max_steps must be > 0".into()));
    }
    let atol = match &options.atol {
        Atol::Scalar(a) => {
            if !a.is_finite() || *a <= 0.0 {
                return Err(SolveError::InvalidInput(format!(
                    "scalar atol must be finite and > 0.0, got {a}"
                )));
            }
            *a
        }
        Atol::Vector(v) => {
            if v.len() != n {
                return Err(SolveError::InvalidInput(format!(
                    "atol vector length {} does not match problem dimension {n}",
                    v.len()
                )));
            }
            if !v.iter().all(|a| a.is_finite() && *a >= 0.0) {
                return Err(SolveError::InvalidInput(
                    "every vector atol entry must be finite and nonnegative".into(),
                ));
            }
            return Err(SolveError::Unsupported(
                Unsupported::VectorAtolOnMatrixFreeRoute,
            ));
        }
    };
    config
        .validate()
        .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
    Ok(atol)
}

fn build_imex_solution(
    problem: &ImexSplitProblem,
    span: (f64, f64),
    options: &Options,
    config: &ImexRosenbrockConfig,
    adaptive: &AdaptiveStepConfig,
    res: ImexRosenbrockResult,
    dense: Option<ImexDenseSegments>,
) -> ImexSolution {
    let status = if res.observed.success {
        Status::Success
    } else if res.observed.message.contains("fatal") {
        Status::Failed(FailureReason::CallbackFailed {
            callback: Callback::Rhs,
            t: res.observed.t.last().copied().unwrap_or(span.0),
            message: res.observed.message.clone(),
        })
    } else if res.attempts >= options.max_steps {
        Status::Failed(FailureReason::MaxStepsReached {
            max_steps: options.max_steps,
        })
    } else {
        Status::Failed(FailureReason::StepSizeTooSmall {
            min_step: adaptive.min_step,
        })
    };

    let (t, y) = if let Some(ref segs) = dense {
        let times = segs.times().to_vec();
        let states = (0..=segs.len()).map(|k| segs.state(k).to_vec()).collect();
        (times, states)
    } else {
        (res.observed.t, res.observed.y)
    };

    let stats = ImexStats {
        options: options.clone(),
        config: *config,
        t_span: span,
        dimension: problem.dimension,
        attempts: res.attempts,
        accepted_steps: res.accepted_steps,
        rejected_steps: res.rejected_steps,
        internal_steps: res.observed.internal_steps,
        output_clipped_steps: res.observed.output_clipped_steps,
        counters: WorkRecord::from(&res.observed.counters),
        defect_sweeps_applied: res.defect_sweeps_applied,
        driver: res.driver,
        message: res.observed.message,
    };

    ImexSolution {
        t,
        y,
        status,
        stats,
        critical_depth: res.critical_depth,
        dense,
    }
}

/// Partitioned IMEX-Rosenbrock (`ARK4(3)6L[2]SA`) solve using a freshly allocated workspace.
pub fn solve_imex(
    problem: &ImexSplitProblem,
    linear: &mut dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    config: &ImexRosenbrockConfig,
) -> Result<ImexSolution, SolveError> {
    let mut ws = ImexRosenbrockWorkspace::new(problem.dimension)
        .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
    solve_imex_with_workspace(problem, linear, span, y0, options, config, &mut ws)
}

/// Partitioned IMEX-Rosenbrock (`ARK4(3)6L[2]SA`) solve reusing `workspace`.
pub fn solve_imex_with_workspace(
    problem: &ImexSplitProblem,
    linear: &mut dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    config: &ImexRosenbrockConfig,
    workspace: &mut ImexRosenbrockWorkspace,
) -> Result<ImexSolution, SolveError> {
    let mut times = Vec::with_capacity(2);
    times.push(span.0);
    if span.1 > span.0 {
        times.push(span.1);
    }
    let schedule =
        OutputSchedule::new(times).map_err(|e| SolveError::InvalidInput(e.to_string()))?;
    solve_imex_with_schedule(
        problem, linear, span, y0, options, config, &schedule, workspace,
    )
}

/// Partitioned IMEX-Rosenbrock (`ARK4(3)6L[2]SA`) solve with an explicit [`OutputSchedule`]
/// (supporting `Uniform` grids as well as `options.dense_output == true`).
#[allow(clippy::too_many_arguments)]
pub fn solve_imex_with_schedule(
    problem: &ImexSplitProblem,
    linear: &mut dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    config: &ImexRosenbrockConfig,
    schedule: &OutputSchedule,
    workspace: &mut ImexRosenbrockWorkspace,
) -> Result<ImexSolution, SolveError> {
    let atol = validate_imex_request(problem, linear, span, y0, options, config)?;
    if workspace.dimension() != problem.dimension {
        return Err(SolveError::InvalidInput(format!(
            "IMEX workspace dimension {} does not match problem dimension {}",
            workspace.dimension(),
            problem.dimension
        )));
    }
    schedule
        .validate_span(span.0, span.1)
        .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
    let adaptive = AdaptiveStepConfig {
        rtol: options.rtol,
        atol,
        initial_step: options.h0,
        max_attempts: options.max_steps,
        ..AdaptiveStepConfig::default()
    };
    adaptive
        .validate()
        .map_err(|e| SolveError::InvalidInput(e.to_string()))?;

    if options.dense_output {
        let (res, segs) = workspace
            .integrate_dense_observed(problem, linear, span, y0, &adaptive, schedule, config)
            .map_err(|e| SolveError::Driver(e.to_string()))?;
        Ok(build_imex_solution(
            problem,
            span,
            options,
            config,
            &adaptive,
            res,
            Some(segs),
        ))
    } else {
        let res = workspace
            .integrate_observed(problem, linear, span, y0, &adaptive, schedule, config)
            .map_err(|e| SolveError::Driver(e.to_string()))?;
        Ok(build_imex_solution(
            problem, span, options, config, &adaptive, res, None,
        ))
    }
}
