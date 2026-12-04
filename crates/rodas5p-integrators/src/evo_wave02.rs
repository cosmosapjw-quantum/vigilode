//! Opt-in VIGILODE-EVO-v1.0 wave02 native consumers (`W2`):
//! - `SHIFTED_STRUCTURE` (`ShiftedStructureBandLinear`, `#07`): exact O(n) tridiagonal
//!   (`|i - j| <= 1`, `rank = 0`, `refresh = every-change`) backend consuming
//!   `rodas5p_core::low_rank_bordered::{LowRankBorderedPreconditioner, LowRankApplyWorkspace}`
//!   inside `ARK4(3)6L[2]SA` with original-CSC live residual verification and explicit
//!   typed refusal of cyclic/off-band or non-diagonally-dominant matrices.
//! - `KRYLOV_TRANSPORT` (`KrylovTransportW2Linear`, `#05`, `KT-pooled-0`, `KT-seed`):
//!   three explicit modes (`SeedBypass` via `solve_gmres`, unconfounded `PooledNoRecycle`
//!   via `solve_gmres_into` + pre-sized `GmresWorkspace::with_ls_workspace()`, and
//!   `PhysicalTransport` `k = 4` with `W_sigma U = U - sigma L U`, `every-shift` QR refresh,
//!   stage-1 live operator mismatch guard, and live `Some(&x0)` residual certification).
//! - `PHI_SOURCE` (`PhiSourceWorkspace`, `#12` & `PS-seed`): certified O(nnz) sparse CSC
//!   Newton-Leja (`degree_cap = 8`) exponential integrators consuming
//!   `rodas5p_core::leja_action` tables and `directed::*` outward arithmetic, with stack-fixed
//!   zero-allocation Opitz divided differences bit-identical to `leja_divided_differences_certified`,
//!   4-stage strong-stiff-order-3 VoC ETD3RK (`c = (0, 1/2, 1/2, 1)`) for `PS-12`,
//!   order-1 VoC ETD1 for `PS-seed`, continuous VoC dense output, and separated error bounds.
//!
//! Research opt-in only. Does not alter VigilODE production defaults or original G0 criteria.

use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, IdentityPreconditioner, LinearOperator,
    OperatorApplicationWork, WorkCounters,
    directed::{
        Interval, add_down, add_up, div_down, div_up, exp_interval, mul_down, mul_up, sqrt_up,
        sub_down, sub_up,
    },
    leja_action::{
        LEJA_RANGE_LIMIT, leja_node_bounds_with_setup_work, leja_points,
        leja_points_with_setup_work, leja_suffix_bounds_with_setup_work,
    },
    leja_setup_work::LejaSetupWork,
    low_rank_bordered::{LowRankApplyWorkspace, LowRankBorderedPreconditioner},
    polynomial_action::JOINT_PHI_TERMS,
    safe_l2, scaled_error_component,
};
use rodas5p_krylov::{GmresCapacity, GmresConfig, GmresWorkspace, solve_gmres, solve_gmres_into};
use serde::Serialize;

use crate::{
    AdaptiveControllerState, AdaptiveStepConfig, ImexSplitProblem, ImexStiffLinear, LinearJvpFn,
    ObservedIntegrationResult, OutputSchedule, SparseLinearPart, adaptive_next_step_after_attempt,
};

pub const EVO_WAVE02_SHIFTED_STRUCTURE_DRIVER_ID: &str =
    "evo-wave02-shifted-structure-band-ark43-v1";
pub const EVO_WAVE02_KRYLOV_TRANSPORT_DRIVER_ID: &str = "evo-wave02-krylov-transport-ark43-v1";
pub const EVO_WAVE02_PHI_SOURCE_DRIVER_ID: &str = "evo-wave02-phi-source-leja-etd-v1";

const MAX_WAVE02_DIMENSION: usize = 8192;
const ZERO_NODES: usize = JOINT_PHI_TERMS - 1;
const MAX_PHI_DEGREE_CAP: usize = 8;
const MAX_OPITZ_SIZE: usize = ZERO_NODES + MAX_PHI_DEGREE_CAP + 1;
const MAX_OPITZ_TAYLOR_TERMS: usize = 100_000;
const OPITZ_RELATIVE_TAIL: f64 = 1.0 / (1u64 << 60) as f64;

static WAVE02_OP_TOKEN: AtomicU64 = AtomicU64::new(100_000);

fn next_wave02_token() -> u64 {
    WAVE02_OP_TOKEN.fetch_add(1, Ordering::Relaxed)
}

#[inline(always)]
fn csc_matvec_unchecked(
    n: usize,
    col_ptr: &[usize],
    row_idx: &[usize],
    values: &[f64],
    x: &[f64],
    y: &mut [f64],
) {
    y[..n].fill(0.0);
    for (j, &xj) in x.iter().enumerate().take(n) {
        if xj == 0.0 {
            continue;
        }
        let start = col_ptr[j];
        let end = col_ptr[j + 1];
        for k in start..end {
            y[row_idx[k]] += values[k] * xj;
        }
    }
}

// ============================================================================
// 1. SHIFTED_STRUCTURE (`SS-07`: band-lowrank, rank = 0, refresh = every-change)
// ============================================================================

/// Telemetry emitted by [`ShiftedStructureBandLinear`].
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct ShiftedStructureBandStats {
    pub dimension: usize,
    pub prepares: u64,
    pub factorizations: u64,
    pub same_shift_hits: u64,
    pub solves: u64,
    pub invalidations: u64,
    pub max_live_residual_l2: f64,
}

/// Exact O(n) tridiagonal (`|i - j| <= 1`, `rank = 0`) shifted linear backend
/// implementing [`ImexStiffLinear`] via [`LowRankBorderedPreconditioner`].
///
/// Refuses cyclic/off-band stencils and non-diagonally-dominant/singular shifts
/// cleanly with typed errors and zero silent fallback.
pub struct ShiftedStructureBandLinear {
    dimension: usize,
    lower: usize,
    upper: usize,
    stride: usize,
    sub: Vec<f64>,
    diag: Vec<f64>,
    sup: Vec<f64>,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
    packed_a: Vec<f64>,
    precond: LowRankBorderedPreconditioner,
    apply_ws: LowRankApplyWorkspace,
    sol_buf: Vec<f64>,
    lu_buf: Vec<f64>,
    prepared_shift: f64,
    prepared_ready: bool,
    stats: ShiftedStructureBandStats,
}

impl ShiftedStructureBandLinear {
    /// Construct from a validated square CSC matrix containing ONLY tridiagonal
    /// nonzeros (`|i - j| <= 1`). Any nonzero outside the tridiagonal band is refused.
    pub fn from_sparse_tridiagonal(lp: &SparseLinearPart) -> CoreResult<Self> {
        lp.validate()?;
        if lp.nrows != lp.ncols || lp.nrows == 0 || lp.nrows > MAX_WAVE02_DIMENSION {
            return Err(CoreError::InvalidInput(format!(
                "SHIFTED_STRUCTURE band-lowrank rank=0 requires square 1 <= n <= {MAX_WAVE02_DIMENSION}, got {}x{}",
                lp.nrows, lp.ncols
            )));
        }
        let n = lp.nrows;
        let mut sub = vec![0.0_f64; n];
        let mut diag = vec![0.0_f64; n];
        let mut sup = vec![0.0_f64; n];
        for j in 0..n {
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                let i = lp.row_idx[k];
                let v = lp.values[k];
                if v == 0.0 {
                    continue;
                }
                if i == j {
                    diag[i] += v;
                } else if i == j + 1 {
                    sub[i] += v;
                } else if j == i + 1 {
                    sup[i] += v;
                } else {
                    return Err(CoreError::InvalidInput(format!(
                        "SHIFTED_STRUCTURE band-lowrank rank=0 refuses off-tridiagonal nonzero at ({i}, {j}) = {v:e}"
                    )));
                }
            }
        }
        let (lower, upper) = if n == 1 { (0, 0) } else { (1, 1) };
        let stride = lower + upper + 1;
        let precond = LowRankBorderedPreconditioner::new(n, 0, 0, lower, upper)?;
        let apply_ws = LowRankApplyWorkspace::new(n, 0, 0)?;
        Ok(Self {
            dimension: n,
            lower,
            upper,
            stride,
            sub,
            diag,
            sup,
            col_ptr: lp.col_ptr.clone(),
            row_idx: lp.row_idx.clone(),
            values: lp.values.clone(),
            packed_a: vec![0.0_f64; n * stride],
            precond,
            apply_ws,
            sol_buf: vec![0.0_f64; n],
            lu_buf: vec![0.0_f64; n],
            prepared_shift: 0.0,
            prepared_ready: false,
            stats: ShiftedStructureBandStats {
                dimension: n,
                ..Default::default()
            },
        })
    }

    pub fn invalidate(&mut self) {
        self.prepared_ready = false;
        self.stats.invalidations += 1;
    }

    pub fn reset_stats(&mut self) {
        self.stats = ShiftedStructureBandStats {
            dimension: self.dimension,
            ..Default::default()
        };
    }

    pub fn stats(&self) -> ShiftedStructureBandStats {
        self.stats
    }
}

impl ImexStiffLinear for ShiftedStructureBandLinear {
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
            return Err(CoreError::NonFinite(
                "ShiftedStructureBandLinear::apply_l time must be finite".into(),
            ));
        }
        if y.len() != self.dimension || out.len() != self.dimension {
            return Err(CoreError::Dimension(
                "ShiftedStructureBandLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "ShiftedStructureBandLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        csc_matvec_unchecked(
            self.dimension,
            &self.col_ptr,
            &self.row_idx,
            &self.values,
            y,
            out,
        );
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        counters.linear_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "ShiftedStructureBandLinear::apply_l output contains NaN/Inf".into(),
            ));
        }
        Ok(())
    }

    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.stats.prepares += 1;
        if !t.is_finite() || !shift.is_finite() || shift < 0.0 {
            self.invalidate();
            return Err(CoreError::InvalidInput(
                "ShiftedStructureBandLinear::prepare_shifted requires finite t and shift >= 0"
                    .into(),
            ));
        }
        if self.prepared_ready && self.prepared_shift.to_bits() == shift.to_bits() {
            self.stats.same_shift_hits += 1;
            return Ok(());
        }
        let n = self.dimension;
        let stride = self.stride;
        let lower = self.lower;
        self.packed_a.fill(0.0);
        for i in 0..n {
            if lower > 0 && i > 0 {
                self.packed_a[i * stride] = -shift * self.sub[i];
            }
            self.packed_a[i * stride + lower] = 1.0 - shift * self.diag[i];
            if self.upper > 0 && i + 1 < n {
                self.packed_a[i * stride + lower + 1] = -shift * self.sup[i];
            }
        }
        match self
            .precond
            .refactor(n, 0, 0, &self.packed_a, &[], &[], &[], &[], &[])
        {
            Ok(()) => {
                self.prepared_shift = shift;
                self.prepared_ready = true;
                self.stats.factorizations += 1;
                counters.direct_factorizations += 1;
                Ok(())
            }
            Err(err) => {
                self.prepared_ready = false;
                self.stats.invalidations += 1;
                Err(err)
            }
        }
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !self.prepared_ready {
            return Err(CoreError::LinearSolve(
                "ShiftedStructureBandLinear::solve_shifted_into called without valid factors"
                    .into(),
            ));
        }
        let n = self.dimension;
        if rhs.len() != n || u.len() != n {
            return Err(CoreError::Dimension(
                "ShiftedStructureBandLinear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "ShiftedStructureBandLinear tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "ShiftedStructureBandLinear RHS contains NaN/Inf".into(),
            ));
        }
        self.precond
            .apply_with_workspace(rhs, &mut self.sol_buf, &mut self.apply_ws)?;
        self.stats.solves += 1;
        counters.linear_solves += 1;
        if !self.sol_buf.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "ShiftedStructureBandLinear solution contains NaN/Inf".into(),
            ));
        }
        // Live residual verification against the original CSC operator L.
        csc_matvec_unchecked(
            n,
            &self.col_ptr,
            &self.row_idx,
            &self.values,
            &self.sol_buf,
            &mut self.lu_buf,
        );
        let shift = self.prepared_shift;
        for ((lui, &bi), &si) in self.lu_buf.iter_mut().zip(rhs).zip(&self.sol_buf) {
            *lui = bi - (si - shift * *lui);
        }
        let r_norm = safe_l2(&self.lu_buf);
        if !(r_norm.is_finite() && r_norm <= tol) {
            return Err(CoreError::LinearSolve(format!(
                "ShiftedStructureBandLinear live CSC residual {r_norm:.3e} exceeds tolerance {tol:.3e}"
            )));
        }
        self.stats.max_live_residual_l2 = self.stats.max_live_residual_l2.max(r_norm);
        u.copy_from_slice(&self.sol_buf);
        Ok(())
    }

    fn is_time_independent(&self) -> bool {
        true
    }
}

// ============================================================================
// 2. KRYLOV_TRANSPORT (`KT-05` k=4, unconfounded `KT-pooled-0`, `KT-seed`)
// ============================================================================

/// Execution mode for [`KrylovTransportW2Linear`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum KrylovTransportW2Mode {
    /// Declared SSOT seed (`5f4315ba...`): explicit non-recycling `solve_gmres` bypass.
    SeedBypass,
    /// Mandatory unconfounded module-off control (`KT-pooled-0`): `recycle_dimension = 0`,
    /// no carried basis/image or refresh, sharing the exact same pre-sized `GmresWorkspace`.
    PooledNoRecycle,
    /// Physical basis/image transport `W_sigma U = U - sigma L U` with `every-shift` QR refresh.
    PhysicalTransport { recycle_dimension: usize },
}

impl KrylovTransportW2Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SeedBypass => "seed-bypass",
            Self::PooledNoRecycle => "pooled-no-recycle",
            Self::PhysicalTransport { .. } => "physical-transport",
        }
    }

    pub fn recycle_dimension(self) -> usize {
        match self {
            Self::SeedBypass | Self::PooledNoRecycle => 0,
            Self::PhysicalTransport { recycle_dimension } => recycle_dimension,
        }
    }
}

/// Configuration for [`KrylovTransportW2Linear`].
#[derive(Clone, Debug, Serialize)]
pub struct KrylovTransportW2Config {
    pub mode: KrylovTransportW2Mode,
    pub inner_fraction: f64,
    pub gmres: GmresConfig,
    pub max_basis_amplification: f64,
    pub min_projection_cosine: f64,
}

impl KrylovTransportW2Config {
    pub fn seed_bypass() -> Self {
        Self {
            mode: KrylovTransportW2Mode::SeedBypass,
            inner_fraction: 0.1,
            gmres: GmresConfig {
                restart: 40,
                max_arnoldi: 400,
                rtol: 1e-8,
                atol: 1e-12,
            },
            max_basis_amplification: 500.0,
            min_projection_cosine: 0.15,
        }
    }

    pub fn pooled_no_recycle() -> Self {
        Self {
            mode: KrylovTransportW2Mode::PooledNoRecycle,
            ..Self::seed_bypass()
        }
    }

    pub fn candidate_05_transport() -> Self {
        Self {
            mode: KrylovTransportW2Mode::PhysicalTransport {
                recycle_dimension: 4,
            },
            ..Self::seed_bypass()
        }
    }

    pub fn candidate_03_control() -> Self {
        Self {
            mode: KrylovTransportW2Mode::PhysicalTransport {
                recycle_dimension: 2,
            },
            ..Self::seed_bypass()
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if let KrylovTransportW2Mode::PhysicalTransport { recycle_dimension } = self.mode
            && (recycle_dimension == 0 || recycle_dimension > 16)
        {
            return Err(CoreError::InvalidInput(
                "PhysicalTransport recycle_dimension must lie in 1..=16".into(),
            ));
        }
        if !(self.inner_fraction.is_finite()
            && self.inner_fraction > 0.0
            && self.inner_fraction < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "KrylovTransportW2Config inner_fraction must lie in (0, 1)".into(),
            ));
        }
        if !(self.max_basis_amplification.is_finite() && self.max_basis_amplification >= 1.0) {
            return Err(CoreError::InvalidInput(
                "max_basis_amplification must be >= 1.0".into(),
            ));
        }
        if !(self.min_projection_cosine.is_finite()
            && (0.0..=1.0).contains(&self.min_projection_cosine))
        {
            return Err(CoreError::InvalidInput(
                "min_projection_cosine must lie in [0, 1]".into(),
            ));
        }
        self.gmres.validate()
    }
}

/// Telemetry emitted by [`KrylovTransportW2Linear`].
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct KrylovTransportW2Stats {
    pub mode: &'static str,
    pub recycle_dimension: usize,
    pub inner_fraction: f64,
    pub prepares: u64,
    pub refreshes: u64,
    pub gmres_bypass_calls: u64,
    pub pooled_gmres_calls: u64,
    pub transport_solves: u64,
    pub projection_exact_exits: u64,
    pub projection_warm_starts: u64,
    pub projection_skipped: u64,
    pub live_residual_checks: u64,
    pub live_residual_mismatches: u64,
    pub invalidations: u64,
    pub carried_rank: usize,
    pub carried_bytes: usize,
    pub workspace_bytes: usize,
}

type ApplyLFnRef<'a> = &'a (dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync);

struct Wave02ShiftedOp<'a> {
    dimension: usize,
    t: f64,
    shift: f64,
    apply_l: ApplyLFnRef<'a>,
    token: u64,
}

impl LinearOperator for Wave02ShiftedOp<'_> {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.dimension || y.len() != self.dimension {
            return Err(CoreError::Dimension(
                "Wave02ShiftedOp shape mismatch".into(),
            ));
        }
        (self.apply_l)(self.t, x, y)?;
        for (yi, &xi) in y.iter_mut().zip(x) {
            *yi = xi - self.shift * *yi;
        }
        Ok(())
    }

    fn apply_with_work(
        &self,
        x: &[f64],
        y: &mut [f64],
        work: &mut OperatorApplicationWork,
    ) -> CoreResult<()> {
        work.accumulate(self.application_work());
        self.apply(x, y)
    }

    fn application_work(&self) -> OperatorApplicationWork {
        OperatorApplicationWork {
            jvp_calls: 1,
            jvp_vectors: 1,
            ..OperatorApplicationWork::default()
        }
    }

    fn token(&self) -> u64 {
        self.token
    }
}

fn build_presized_gmres_workspace(n: usize, gmres_restart: usize) -> CoreResult<GmresWorkspace> {
    let mut gmres_ws = GmresWorkspace::with_ls_workspace();
    let cols = gmres_restart.min(n.max(1)).max(1);
    if let Some(ls) = gmres_ws.ls_workspace_mut() {
        let mut a = DenseMatrix::zeros(cols + 1, cols);
        for j in 0..cols {
            a[(j, j)] = 1.0;
        }
        let b = vec![0.0_f64; cols + 1];
        let mut sol = Vec::with_capacity(cols);
        ls.solve_into(&a, &b, &mut sol)?;
        ls.reset_growth_events();
    }
    Ok(gmres_ws)
}

struct TransportW2Carry {
    cap: usize,
    rank: usize,
    next_slot: usize,
    u_cols: Vec<Vec<f64>>,
    v_cols: Vec<Vec<f64>>,
    c_cols: Vec<Vec<f64>>,
    q_cols: Vec<Vec<f64>>,
    r_mat: Vec<Vec<f64>>,
    active_cols: Vec<usize>,
    qr_valid: bool,
    x0: Vec<f64>,
    wx0: Vec<f64>,
    wx0_live: Vec<f64>,
    r0: Vec<f64>,
    cand: Vec<f64>,
    cand_v: Vec<f64>,
}

impl TransportW2Carry {
    fn new(n: usize, cap: usize) -> Self {
        Self {
            cap,
            rank: 0,
            next_slot: 0,
            u_cols: (0..cap).map(|_| vec![0.0; n]).collect(),
            v_cols: (0..cap).map(|_| vec![0.0; n]).collect(),
            c_cols: (0..cap).map(|_| vec![0.0; n]).collect(),
            q_cols: (0..cap).map(|_| vec![0.0; n]).collect(),
            r_mat: (0..cap).map(|_| vec![0.0; cap]).collect(),
            active_cols: Vec::with_capacity(cap),
            qr_valid: false,
            x0: vec![0.0; n],
            wx0: vec![0.0; n],
            wx0_live: vec![0.0; n],
            r0: vec![0.0; n],
            cand: vec![0.0; n],
            cand_v: vec![0.0; n],
        }
    }

    fn bytes(&self) -> usize {
        let n = self.x0.len();
        (4 * self.cap * n + self.cap * self.cap + 6 * n) * std::mem::size_of::<f64>()
    }

    fn reset(&mut self) {
        self.rank = 0;
        self.next_slot = 0;
        self.active_cols.clear();
        self.qr_valid = false;
    }

    fn rebuild_qr(&mut self, shift: f64, counters: &mut WorkCounters) {
        self.active_cols.clear();
        self.qr_valid = false;
        if self.rank == 0 {
            return;
        }
        let n = self.x0.len();
        for j in 0..self.rank {
            let uj = &self.u_cols[j];
            let vj = &self.v_cols[j];
            let cj = &mut self.c_cols[j];
            for q in 0..n {
                cj[q] = uj[q] - shift * vj[q];
            }
            counters.orthogonalization_vector_updates += 1;
        }
        let mut kept = 0usize;
        for col in 0..self.rank {
            self.q_cols[kept].copy_from_slice(&self.c_cols[col]);
            let c_norm = safe_l2(&self.q_cols[kept]);
            counters.orthogonalization_inner_products += 1;
            if !(c_norm.is_finite() && c_norm > 1e-14) {
                continue;
            }
            for row in &mut self.r_mat {
                row[kept] = 0.0;
            }
            for i in 0..kept {
                let mut dot = 0.0_f64;
                for q in 0..n {
                    dot += self.q_cols[kept][q] * self.q_cols[i][q];
                }
                counters.orthogonalization_inner_products += 1;
                self.r_mat[i][kept] = dot;
                for q in 0..n {
                    self.q_cols[kept][q] -= dot * self.q_cols[i][q];
                }
                counters.orthogonalization_vector_updates += 1;
            }
            let r_diag = safe_l2(&self.q_cols[kept]);
            counters.orthogonalization_inner_products += 1;
            if !(r_diag.is_finite() && r_diag > 1e-10 * c_norm) {
                continue;
            }
            let inv_r = 1.0 / r_diag;
            for q in 0..n {
                self.q_cols[kept][q] *= inv_r;
            }
            self.r_mat[kept][kept] = r_diag;
            self.active_cols.push(col);
            kept += 1;
        }
        self.qr_valid = !self.active_cols.is_empty();
    }
}

/// Wave02 `KRYLOV_TRANSPORT` linear backend implementing [`ImexStiffLinear`].
pub struct KrylovTransportW2Linear {
    dimension: usize,
    time_independent: bool,
    apply_l_fn: LinearJvpFn,
    config: KrylovTransportW2Config,
    prepared_t: f64,
    prepared_shift: f64,
    prepared_token: u64,
    prepared_ready: bool,
    first_solve_after_prepare: bool,
    gmres_ws: Option<GmresWorkspace>,
    carry: Option<TransportW2Carry>,
    stats: KrylovTransportW2Stats,
}

impl KrylovTransportW2Linear {
    pub fn new(
        dimension: usize,
        time_independent: bool,
        apply_l_fn: LinearJvpFn,
        config: KrylovTransportW2Config,
    ) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "KrylovTransportW2Linear dimension must be positive".into(),
            ));
        }
        config.validate()?;
        if !time_independent || dimension > MAX_WAVE02_DIMENSION {
            return Err(CoreError::InvalidInput(format!(
                "KRYLOV_TRANSPORT requires immutable time-independent L and dimension <= {MAX_WAVE02_DIMENSION}"
            )));
        }
        let (gmres_ws, carry) = match config.mode {
            KrylovTransportW2Mode::SeedBypass => (None, None),
            KrylovTransportW2Mode::PooledNoRecycle => (
                Some(build_presized_gmres_workspace(
                    dimension,
                    config.gmres.restart,
                )?),
                None,
            ),
            KrylovTransportW2Mode::PhysicalTransport { recycle_dimension } => (
                Some(build_presized_gmres_workspace(
                    dimension,
                    config.gmres.restart,
                )?),
                Some(TransportW2Carry::new(dimension, recycle_dimension)),
            ),
        };
        let carried_bytes = carry.as_ref().map_or(0, TransportW2Carry::bytes);
        let workspace_bytes = gmres_ws.as_ref().map_or(0, GmresWorkspace::retained_bytes);
        Ok(Self {
            dimension,
            time_independent,
            apply_l_fn,
            prepared_t: 0.0,
            prepared_shift: 0.0,
            prepared_token: next_wave02_token(),
            prepared_ready: false,
            first_solve_after_prepare: false,
            stats: KrylovTransportW2Stats {
                mode: config.mode.as_str(),
                recycle_dimension: config.mode.recycle_dimension(),
                inner_fraction: config.inner_fraction,
                carried_bytes,
                workspace_bytes,
                ..Default::default()
            },
            config,
            gmres_ws,
            carry,
        })
    }

    pub fn invalidate_operator_epoch(&mut self) {
        if let Some(carry) = self.carry.as_mut() {
            carry.reset();
        }
        self.prepared_ready = false;
        self.first_solve_after_prepare = false;
        self.stats.carried_rank = 0;
        self.stats.invalidations += 1;
    }

    pub fn reset_stats(&mut self) {
        self.stats = KrylovTransportW2Stats {
            mode: self.config.mode.as_str(),
            recycle_dimension: self.config.mode.recycle_dimension(),
            inner_fraction: self.config.inner_fraction,
            carried_rank: self.carry.as_ref().map_or(0, |c| c.rank),
            carried_bytes: self.carry.as_ref().map_or(0, TransportW2Carry::bytes),
            workspace_bytes: self
                .gmres_ws
                .as_ref()
                .map_or(0, GmresWorkspace::retained_bytes),
            ..Default::default()
        };
    }

    pub fn stats(&self) -> KrylovTransportW2Stats {
        self.stats
    }

    pub fn config(&self) -> &KrylovTransportW2Config {
        &self.config
    }
}

impl ImexStiffLinear for KrylovTransportW2Linear {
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
            return Err(CoreError::NonFinite(
                "KrylovTransportW2Linear::apply_l time must be finite".into(),
            ));
        }
        if y.len() != self.dimension || out.len() != self.dimension {
            return Err(CoreError::Dimension(
                "KrylovTransportW2Linear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "KrylovTransportW2Linear::apply_l input contains NaN/Inf".into(),
            ));
        }
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        counters.linear_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        (self.apply_l_fn)(t, y, out)?;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "KrylovTransportW2Linear::apply_l output contains NaN/Inf".into(),
            ));
        }
        Ok(())
    }

    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() || !shift.is_finite() || shift < 0.0 {
            self.invalidate_operator_epoch();
            return Err(CoreError::InvalidInput(
                "KrylovTransportW2Linear::prepare_shifted requires finite t and shift >= 0".into(),
            ));
        }
        self.prepared_t = t;
        self.prepared_shift = shift;
        self.prepared_token = next_wave02_token();
        self.prepared_ready = true;
        self.first_solve_after_prepare = true;
        self.stats.prepares += 1;

        if let Some(carry) = self.carry.as_mut()
            && carry.rank > 0
        {
            carry.rebuild_qr(shift, counters);
            self.stats.refreshes += 1;
            counters.recycle_cross_operator_refreshes += 1;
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
        if !self.prepared_ready {
            return Err(CoreError::LinearSolve(
                "KrylovTransportW2Linear::solve_shifted_into called before prepare_shifted".into(),
            ));
        }
        let n = self.dimension;
        if rhs.len() != n || u.len() != n {
            return Err(CoreError::Dimension(
                "KrylovTransportW2Linear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "KrylovTransportW2Linear::solve_shifted_into RHS contains NaN/Inf".into(),
            ));
        }

        let op = Wave02ShiftedOp {
            dimension: n,
            t: self.prepared_t,
            shift: self.prepared_shift,
            apply_l: &*self.apply_l_fn,
            token: self.prepared_token,
        };
        let identity = IdentityPreconditioner::new(n);
        let stage_cfg = GmresConfig {
            atol: tol,
            rtol: 0.0,
            ..self.config.gmres.clone()
        };

        // Mode 1: Declared SSOT seed (`solve_gmres` bypass, zero carry, zero workspace reuse).
        if matches!(self.config.mode, KrylovTransportW2Mode::SeedBypass) {
            self.stats.gmres_bypass_calls += 1;
            let report = solve_gmres(&op, &identity, rhs, None, &stage_cfg, counters)?;
            if !(report.residual_norm.is_finite() && report.residual_norm <= tol) {
                return Err(CoreError::LinearSolve(format!(
                    "KrylovTransportW2 SeedBypass GMRES residual {:.3e} exceeds {:.3e}",
                    report.residual_norm, tol
                )));
            }
            u.copy_from_slice(&report.x);
            return Ok(());
        }

        let gmres_ws = self.gmres_ws.as_mut().expect("pooled workspace present");

        // Mode 2: Mandatory unconfounded control (`KT-pooled-0`, recycle_dimension == 0,
        // identical pre-sized GmresWorkspace::with_ls_workspace(), zero basis/refresh).
        let Some(carry) = self.carry.as_mut() else {
            self.stats.pooled_gmres_calls += 1;
            let report = solve_gmres_into(
                &op,
                &identity,
                rhs,
                None,
                &stage_cfg,
                None,
                u,
                gmres_ws,
                GmresCapacity::unbounded(),
                counters,
            )?;
            if !(report.residual_norm.is_finite() && report.residual_norm <= tol) {
                return Err(CoreError::LinearSolve(format!(
                    "KrylovTransportW2 PooledNoRecycle GMRES residual {:.3e} exceeds {:.3e}",
                    report.residual_norm, tol
                )));
            }
            self.stats.workspace_bytes = gmres_ws.retained_bytes();
            return Ok(());
        };

        // Mode 3: Physical basis/image transport (`k = 4` for KT-05, `k = 2` for KT-03 control).
        self.stats.transport_solves += 1;
        let first_after_prepare = std::mem::take(&mut self.first_solve_after_prepare);
        let rhs_norm = safe_l2(rhs);
        let mut used_warmstart = false;
        let mut operator_mismatch_invalidated = false;

        if carry.qr_valid && rhs_norm > 0.0 {
            let k = carry.active_cols.len();
            let mut qt_b = [0.0_f64; 16];
            let mut alpha = [0.0_f64; 16];
            let mut proj_sq = 0.0_f64;
            for (slot_qb, qi) in qt_b.iter_mut().zip(carry.q_cols.iter()).take(k) {
                let mut dot = 0.0_f64;
                for (&qiv, &bv) in qi.iter().zip(rhs) {
                    dot += qiv * bv;
                }
                counters.orthogonalization_inner_products += 1;
                *slot_qb = dot;
                proj_sq += dot * dot;
            }
            let cosine = proj_sq.sqrt() / rhs_norm;
            if cosine.is_finite() && cosine >= self.config.min_projection_cosine {
                let mut solve_ok = true;
                for i in (0..k).rev() {
                    let mut acc = qt_b[i];
                    for (&rij, &aj) in carry.r_mat[i][(i + 1)..k].iter().zip(&alpha[(i + 1)..k]) {
                        acc -= rij * aj;
                    }
                    let diag = carry.r_mat[i][i];
                    if !(diag.is_finite() && diag.abs() > 1e-14) {
                        solve_ok = false;
                        break;
                    }
                    alpha[i] = acc / diag;
                }
                if solve_ok {
                    carry.x0.fill(0.0);
                    carry.wx0.fill(0.0);
                    for (&col, &ai) in carry.active_cols.iter().zip(alpha.iter()).take(k) {
                        let ui = &carry.u_cols[col];
                        let ci = &carry.c_cols[col];
                        for q in 0..n {
                            carry.x0[q] += ai * ui[q];
                            carry.wx0[q] += ai * ci[q];
                        }
                        counters.orthogonalization_vector_updates += 2;
                    }
                    let wx_norm = safe_l2(&carry.wx0);
                    if wx_norm.is_finite()
                        && wx_norm <= self.config.max_basis_amplification * rhs_norm
                    {
                        let mut live_ok = true;
                        if first_after_prepare {
                            self.stats.live_residual_checks += 1;
                            op.apply(&carry.x0, &mut carry.wx0_live)?;
                            counters.jvp_calls += 1;
                            counters.jvp_vectors += 1;
                            counters.linear_matvecs += 1;
                            counters.linear_matvec_vectors += 1;
                            let mut diff_sq = 0.0_f64;
                            let mut live_sq = 0.0_f64;
                            for q in 0..n {
                                let d = carry.wx0[q] - carry.wx0_live[q];
                                diff_sq += d * d;
                                live_sq += carry.wx0_live[q] * carry.wx0_live[q];
                            }
                            let diff_norm = diff_sq.sqrt();
                            let scale = live_sq.sqrt().max(rhs_norm).max(tol);
                            let mismatch_tol = (1e-9 * scale)
                                .min(0.25 * tol)
                                .max(64.0 * f64::EPSILON * scale);
                            if !(diff_norm.is_finite() && diff_norm <= mismatch_tol) {
                                self.stats.live_residual_mismatches += 1;
                                carry.reset();
                                self.stats.carried_rank = 0;
                                self.stats.invalidations += 1;
                                live_ok = false;
                                operator_mismatch_invalidated = true;
                            }
                        }
                        if live_ok {
                            let wx_ref = if first_after_prepare {
                                &carry.wx0_live
                            } else {
                                &carry.wx0
                            };
                            for q in 0..n {
                                carry.r0[q] = rhs[q] - wx_ref[q];
                            }
                            let r0_norm = safe_l2(&carry.r0);
                            if first_after_prepare && r0_norm.is_finite() && r0_norm <= tol {
                                self.stats.projection_exact_exits += 1;
                                counters.recycle_projection_calls += 1;
                                counters.linear_solves += 1;
                                u.copy_from_slice(&carry.x0);
                                self.stats.workspace_bytes = gmres_ws.retained_bytes();
                                return Ok(());
                            }
                            if r0_norm.is_finite() && r0_norm < rhs_norm {
                                let report = solve_gmres_into(
                                    &op,
                                    &identity,
                                    rhs,
                                    Some(&carry.x0),
                                    &stage_cfg,
                                    None,
                                    u,
                                    gmres_ws,
                                    GmresCapacity::unbounded(),
                                    counters,
                                )?;
                                if !(report.residual_norm.is_finite()
                                    && report.residual_norm <= tol)
                                {
                                    return Err(CoreError::LinearSolve(format!(
                                        "KrylovTransportW2 warmstart GMRES residual {:.3e} exceeds {:.3e}",
                                        report.residual_norm, tol
                                    )));
                                }
                                counters.recycle_projection_calls += 1;
                                self.stats.workspace_bytes = gmres_ws.retained_bytes();
                                if report.iterations == 0 {
                                    self.stats.projection_exact_exits += 1;
                                    return Ok(());
                                }
                                used_warmstart = true;
                                self.stats.projection_warm_starts += 1;
                            }
                        }
                    }
                }
            }
        }

        if !used_warmstart {
            self.stats.projection_skipped += 1;
            let report = solve_gmres_into(
                &op,
                &identity,
                rhs,
                None,
                &stage_cfg,
                None,
                u,
                gmres_ws,
                GmresCapacity::unbounded(),
                counters,
            )?;
            if !(report.residual_norm.is_finite() && report.residual_norm <= tol) {
                return Err(CoreError::LinearSolve(format!(
                    "KrylovTransportW2 GMRES residual {:.3e} exceeds {:.3e}",
                    report.residual_norm, tol
                )));
            }
            self.stats.workspace_bytes = gmres_ws.retained_bytes();
        }

        // Update physical orthonormal basis U and exact images V = L U.
        if !operator_mismatch_invalidated && (carry.rank < carry.cap || first_after_prepare) {
            carry.cand.copy_from_slice(u);
            let u_norm = safe_l2(&carry.cand);
            if u_norm.is_finite() && u_norm > 1e-14 {
                let slot = if carry.rank < carry.cap {
                    carry.rank
                } else {
                    carry.next_slot % carry.cap
                };
                for i in 0..carry.rank {
                    if carry.rank == carry.cap && i == slot {
                        continue;
                    }
                    let mut dot = 0.0_f64;
                    let ui = &carry.u_cols[i];
                    for (&cv, &uiv) in carry.cand.iter().zip(ui) {
                        dot += cv * uiv;
                    }
                    counters.orthogonalization_inner_products += 1;
                    for (cv, &uiv) in carry.cand.iter_mut().zip(ui) {
                        *cv -= dot * uiv;
                    }
                    counters.orthogonalization_vector_updates += 1;
                }
                let orth_norm = safe_l2(&carry.cand);
                counters.orthogonalization_inner_products += 1;
                if orth_norm.is_finite() && orth_norm > 1e-8 * u_norm {
                    let inv = 1.0 / orth_norm;
                    for q in 0..n {
                        carry.cand[q] *= inv;
                    }
                    (self.apply_l_fn)(self.prepared_t, &carry.cand, &mut carry.cand_v)?;
                    counters.jvp_calls += 1;
                    counters.jvp_vectors += 1;
                    counters.linear_matvecs += 1;
                    counters.linear_matvec_vectors += 1;
                    counters.recycle_refresh_matvecs += 1;
                    if carry.cand_v.iter().all(|v| v.is_finite()) {
                        carry.u_cols[slot].copy_from_slice(&carry.cand);
                        carry.v_cols[slot].copy_from_slice(&carry.cand_v);
                        if carry.rank < carry.cap {
                            carry.rank += 1;
                        } else {
                            carry.next_slot = (carry.next_slot + 1) % carry.cap;
                        }
                        self.stats.carried_rank = carry.rank;
                        counters.recycle_updates += 1;
                        carry.rebuild_qr(self.prepared_shift, counters);
                    }
                }
            }
        }
        Ok(())
    }

    fn is_time_independent(&self) -> bool {
        self.time_independent
    }
}

// ============================================================================
// 3. PHI_SOURCE (`PS-12` strong stiff order 3, `PS-seed` order 1, Leja deg 8)
// ============================================================================

/// Configuration for [`PhiSourceWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PhiSourceConfig {
    pub degree_cap: usize,
    pub source_order: usize,
    pub phi_budget_fraction: f64,
}

impl PhiSourceConfig {
    /// Declared SSOT seed (`e82d46af...`): `action="leja", degree=8, source_order=1`.
    pub fn seed_order1() -> Self {
        Self {
            degree_cap: 8,
            source_order: 1,
            phi_budget_fraction: 0.25,
        }
    }

    /// Wave02 selected candidate `#12` (`c3615910...`): `action="leja", degree=8, source_order=3`.
    pub fn candidate_12_order3() -> Self {
        Self {
            degree_cap: 8,
            source_order: 3,
            phi_budget_fraction: 0.25,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.degree_cap == 0 || self.degree_cap > MAX_PHI_DEGREE_CAP {
            return Err(CoreError::InvalidInput(format!(
                "PhiSourceConfig degree_cap must lie in 1..={MAX_PHI_DEGREE_CAP}"
            )));
        }
        if self.source_order != 1 && self.source_order != 3 {
            return Err(CoreError::InvalidInput(
                "PhiSourceConfig source_order must be 1 (PS-seed) or 3 (PS-12)".into(),
            ));
        }
        if !(self.phi_budget_fraction.is_finite()
            && self.phi_budget_fraction > 0.0
            && self.phi_budget_fraction <= 1.0)
        {
            return Err(CoreError::InvalidInput(
                "PhiSourceConfig phi_budget_fraction must lie in (0, 1]".into(),
            ));
        }
        Ok(())
    }
}

/// Verified Gershgorin spectral enclosure of a symmetric sparse CSC matrix:
/// `spec(L) subset [-rho_max_neg, -lambda_min_neg]` with
/// `-16 * f64::EPSILON * rho_max_neg <= lambda_min_neg <= rho_max_neg`
/// (preserving any few-ULP outward rounding slack on conservative zero-row-sum Laplacians
/// honestly in the upper endpoint `b` and `exp_interval(b.max(0.0))`).
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct SymmetricSparseSpectrum {
    pub dimension: usize,
    pub lambda_min_neg: f64,
    pub rho_max_neg: f64,
    pub nnz: usize,
}

/// Telemetry emitted by [`PhiSourceWorkspace`] with all 5 error components separated.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct PhiSourceStats {
    pub degree_cap: usize,
    pub source_order: usize,
    pub spectral_lambda: f64,
    pub spectral_rho: f64,
    pub phi_actions: u64,
    pub phi_coeff_setups: u64,
    pub phi_cache_hits: u64,
    pub phi_truncation_rejections: u64,
    pub ode_error_rejections: u64,
    pub max_truncation_bound: f64,
    pub max_divided_difference_bound: f64,
    pub max_recurrence_bound: f64,
    pub max_summation_bound: f64,
    pub max_total_phi_bound: f64,
    pub max_source_interpolation_defect: f64,
    pub emitted_samples: usize,
    pub retained_segments: usize,
}

#[derive(Clone, Debug)]
pub struct PhiSourceResult {
    pub observed: ObservedIntegrationResult,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub attempts: usize,
    pub stats: PhiSourceStats,
    pub driver: &'static str,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PhiStepOutcome {
    pub wrms_error: f64,
    pub phi_rejected: bool,
    pub h_phi_suggested: f64,
    pub truncation_bound: f64,
    pub divided_difference_bound: f64,
    pub recurrence_bound: f64,
    pub summation_bound: f64,
    pub source_defect_l2: f64,
}

/// Verify exact CSC symmetry (`L == L^T`) and outward Gershgorin nonpositivity
/// (`spec(L) subset [-rho, -lambda]`, `0 <= lambda <= rho`).
pub fn validate_symmetric_nonpositive_sparse(
    lp: &SparseLinearPart,
) -> CoreResult<SymmetricSparseSpectrum> {
    lp.validate()?;
    if lp.nrows != lp.ncols || lp.nrows == 0 || lp.nrows > MAX_WAVE02_DIMENSION {
        return Err(CoreError::InvalidInput(format!(
            "PHI_SOURCE requires square 1 <= n <= {MAX_WAVE02_DIMENSION}, got {}x{}",
            lp.nrows, lp.ncols
        )));
    }
    let n = lp.nrows;
    let mut gersh_lo = f64::INFINITY;
    let mut gersh_hi = f64::NEG_INFINITY;

    for j in 0..n {
        let mut diag_j = 0.0_f64;
        let mut off_rad = 0.0_f64;
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            let i = lp.row_idx[k];
            let val = lp.values[k];
            if i == j {
                diag_j = val;
            } else {
                // Verify exact symmetry L[i, j] == L[j, i].
                let col_i_rows = &lp.row_idx[lp.col_ptr[i]..lp.col_ptr[i + 1]];
                let tval = match col_i_rows.binary_search(&j) {
                    Ok(pos) => lp.values[lp.col_ptr[i] + pos],
                    Err(_) => 0.0,
                };
                if val != tval {
                    return Err(CoreError::InvalidInput(format!(
                        "PHI_SOURCE refuses non-symmetric CSC entry ({i},{j})={val:e} != ({j},{i})={tval:e}"
                    )));
                }
                off_rad = add_up(off_rad, val.abs())?;
            }
        }
        let lo_j = sub_down(diag_j, off_rad)?;
        let hi_j = add_up(diag_j, off_rad)?;
        gersh_lo = gersh_lo.min(lo_j);
        gersh_hi = gersh_hi.max(hi_j);
    }
    if !(gersh_lo.is_finite() && gersh_hi.is_finite()) {
        return Err(CoreError::NonFinite(
            "PHI_SOURCE Gershgorin enclosure overflowed".into(),
        ));
    }
    if gersh_hi > 0.0 {
        // Conservative zero-row-sum Laplacians (e.g. 2D periodic H08/H09 with non-power-of-two
        // grid factors) can have an exact binary64 outward Gershgorin upper bound of a few ULPs
        // above zero. Admit ONLY <= 16*eps*|gersh_lo| and preserve the positive upper bound
        // honestly in `lambda_min_neg = -gersh_hi` so the Leja interval [a, b] and
        // exp_interval(b.max(0.0)) strictly enclose the represented binary64 matrix.
        let ulp_slack = 16.0 * f64::EPSILON * (-gersh_lo).max(0.0);
        if gersh_lo >= 0.0 || gersh_hi > ulp_slack {
            return Err(CoreError::InvalidInput(format!(
                "PHI_SOURCE refuses non-negative Gershgorin upper bound {gersh_hi:e} > 0"
            )));
        }
    }
    let lambda_min_neg = -gersh_hi;
    let rho_max_neg = (-gersh_lo).max(0.0);
    Ok(SymmetricSparseSpectrum {
        dimension: n,
        lambda_min_neg,
        rho_max_neg,
        nnz: lp.values.len(),
    })
}

/// Zero-allocation stack-fixed Opitz certified scaled divided differences for `degree_cap <= 8`.
///
/// Exact arithmetic replay of `rodas5p_core::leja_action::leja_divided_differences_certified`
/// using stack arrays `[f64; MAX_OPITZ_SIZE]` (`MAX_OPITZ_SIZE = 13`) for bit-identical outputs
/// with 0 heap allocations.
#[allow(clippy::type_complexity, clippy::needless_range_loop)]
pub fn stack_opitz_divided_differences_certified(
    center: f64,
    scale: f64,
    degree_cap: usize,
) -> CoreResult<(
    [[f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
    [[f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
)> {
    if degree_cap > MAX_PHI_DEGREE_CAP {
        return Err(CoreError::InvalidInput(format!(
            "stack Opitz divided differences require degree_cap <= {MAX_PHI_DEGREE_CAP}"
        )));
    }
    let xi_len = degree_cap + 1;
    let xi = &leja_points()[..xi_len];
    if !(center.is_finite() && scale.is_finite() && center <= 0.0 && scale >= 0.0) {
        return Err(CoreError::InvalidInput(
            "Opitz divided differences require finite center <= 0 and scale >= 0".into(),
        ));
    }
    if scale == 0.0 && xi_len > 1 {
        return Err(CoreError::InvalidInput(
            "zero scale admits only degree 0".into(),
        ));
    }

    let two_gamma_hi = mul_up(2.0, scale)?;
    let shift_lo = sub_down(center, two_gamma_hi)?;
    let two_gamma_lo = mul_down(2.0, scale)?;
    let shift_hi = sub_up(center, two_gamma_lo)?;
    if shift_lo < -LEJA_RANGE_LIMIT - 1.0 {
        return Err(CoreError::InvalidInput(format!(
            "Leja left endpoint {shift_lo:e} beyond -{LEJA_RANGE_LIMIT}"
        )));
    }
    let exp_s_lo = exp_interval(shift_lo)?.lo;
    let mut exp_s_hi = exp_interval(shift_hi)?.hi;
    if exp_s_hi <= 0.0 {
        exp_s_hi = 0.0_f64.next_up();
    }
    let exp_s = Interval::new(exp_s_lo, exp_s_hi)?;

    let zero_node_lo = (-shift_hi).max(0.0);
    let zero_node_hi = (-shift_lo).max(0.0);
    let size = ZERO_NODES + xi_len;

    let mut diagonal_lo = [0.0_f64; MAX_OPITZ_SIZE];
    let mut diagonal_hi = [0.0_f64; MAX_OPITZ_SIZE];
    for i in 0..ZERO_NODES {
        diagonal_lo[i] = zero_node_lo;
        diagonal_hi[i] = zero_node_hi;
    }
    for (idx, &x) in xi.iter().enumerate() {
        let x2_lo = add_down(x, 2.0)?;
        let x2_hi = add_up(x, 2.0)?;
        diagonal_lo[ZERO_NODES + idx] = mul_down(scale, x2_lo)?.max(0.0);
        diagonal_hi[ZERO_NODES + idx] = mul_up(scale, x2_hi)?;
    }

    let mut sub_lo = [0.0_f64; MAX_OPITZ_SIZE];
    let mut sub_hi = [0.0_f64; MAX_OPITZ_SIZE];
    for i in 0..ZERO_NODES {
        sub_lo[i] = 1.0;
        sub_hi[i] = 1.0;
    }
    for i in ZERO_NODES..(size - 1) {
        sub_lo[i] = scale;
        sub_hi[i] = scale;
    }

    let mut max_entry = diagonal_hi[0];
    for i in 1..size {
        let row_sum = add_up(diagonal_hi[i], sub_hi[i - 1])?;
        if row_sum > max_entry {
            max_entry = row_sum;
        }
    }
    let min_terms = (size as f64).max(mul_up(2.0, max_entry)?);

    let mut cols_lo = [[0.0_f64; MAX_OPITZ_SIZE]; ZERO_NODES + 1];
    let mut cols_hi = [[0.0_f64; MAX_OPITZ_SIZE]; ZERO_NODES + 1];

    for col in 0..=ZERO_NODES.min(size - 1) {
        let mut term_lo = [0.0_f64; MAX_OPITZ_SIZE];
        let mut term_hi = [0.0_f64; MAX_OPITZ_SIZE];
        term_lo[col] = 1.0;
        term_hi[col] = 1.0;
        let mut sum_lo = term_lo;
        let mut sum_hi = term_hi;
        let mut converged = false;

        for n in 1..=MAX_OPITZ_TAYLOR_TERMS {
            let inv_lo = div_down(1.0, n as f64)?;
            let inv_hi = div_up(1.0, n as f64)?;
            for i in (col..size).rev() {
                let below_lo = if i > col {
                    mul_down(sub_lo[i - 1], term_lo[i - 1])?
                } else {
                    0.0
                };
                let below_hi = if i > col {
                    mul_up(sub_hi[i - 1], term_hi[i - 1])?
                } else {
                    0.0
                };
                let dterm_lo = mul_down(diagonal_lo[i], term_lo[i])?;
                let num_lo = add_down(dterm_lo, below_lo)?;
                term_lo[i] = mul_down(num_lo, inv_lo)?.max(0.0);
                let dterm_hi = mul_up(diagonal_hi[i], term_hi[i])?;
                let num_hi = add_up(dterm_hi, below_hi)?;
                term_hi[i] = mul_up(num_hi, inv_hi)?;
            }
            let mut small = true;
            for i in col..size {
                sum_lo[i] = add_down(sum_lo[i], term_lo[i])?;
                sum_hi[i] = add_up(sum_hi[i], term_hi[i])?;
                if term_hi[i] > mul_up(OPITZ_RELATIVE_TAIL, sum_hi[i])? {
                    small = false;
                }
            }
            if !sum_hi[..size].iter().all(|x| x.is_finite()) {
                return Err(CoreError::NonFinite(
                    "stack Opitz series left binary64 range".into(),
                ));
            }
            if small && n as f64 > min_terms {
                let ratio = div_up(max_entry, (n + 1) as f64)?;
                if ratio < 1.0 {
                    let one_minus_ratio = sub_down(1.0, ratio)?;
                    let geom = div_up(ratio, one_minus_ratio)?;
                    let t_inf = term_hi[col..size].iter().copied().fold(0.0_f64, f64::max);
                    let tail = mul_up(t_inf, geom)?;
                    for i in col..size {
                        sum_hi[i] = add_up(sum_hi[i], tail)?;
                    }
                    converged = true;
                    break;
                }
            }
        }
        if !converged {
            return Err(CoreError::InvalidInput(
                "stack Opitz divided-difference series did not converge".into(),
            ));
        }
        cols_lo[col] = sum_lo;
        cols_hi[col] = sum_hi;
    }

    let mut d = [[0.0_f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1];
    let mut d_rad = [[0.0_f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1];
    for j in 0..xi_len {
        for k in 0..JOINT_PHI_TERMS {
            let col = ZERO_NODES - k;
            let row = ZERO_NODES + j;
            let val_lo = mul_down(cols_lo[col][row], exp_s.lo)?.max(0.0);
            let val_hi = mul_up(cols_hi[col][row], exp_s.hi)?;
            let mid = 0.5 * (val_lo + val_hi);
            let dist_hi = sub_up(val_hi, mid)?;
            let dist_lo = sub_up(mid, val_lo)?;
            d[j][k] = mid;
            d_rad[j][k] = dist_hi.max(dist_lo).max(0.0);
        }
    }
    Ok((d, d_rad))
}

/// Inline exact Knuth TwoSum and FMA outward rounding helpers matching
/// `rodas5p_core::directed` bit-for-bit without cross-crate call overhead in hot sparse loops.
const EXACT_FMA_FLOOR: f64 = 1.0e-289;

#[inline(always)]
fn two_sum_err(a: f64, b: f64, s: f64) -> f64 {
    let bb = s - a;
    (a - (s - bb)) + (b - bb)
}

#[inline(always)]
fn add_up_inl(a: f64, b: f64) -> f64 {
    let s = a + b;
    if two_sum_err(a, b, s) > 0.0 {
        s.next_up()
    } else {
        s
    }
}

#[inline(always)]
fn add_down_inl(a: f64, b: f64) -> f64 {
    let s = a + b;
    if two_sum_err(a, b, s) < 0.0 {
        s.next_down()
    } else {
        s
    }
}

#[inline(always)]
fn sub_up_inl(a: f64, b: f64) -> f64 {
    add_up_inl(a, -b)
}

#[inline(always)]
fn sub_down_inl(a: f64, b: f64) -> f64 {
    add_down_inl(a, -b)
}

#[inline(always)]
fn mul_up_inl(a: f64, b: f64) -> f64 {
    let p = a * b;
    if p == 0.0 && (a == 0.0 || b == 0.0) {
        return 0.0;
    }
    if p.abs() < EXACT_FMA_FLOOR {
        return p.next_up();
    }
    if a.mul_add(b, -p) > 0.0 {
        p.next_up()
    } else {
        p
    }
}

#[inline(always)]
fn mul_down_inl(a: f64, b: f64) -> f64 {
    let p = a * b;
    if p == 0.0 && (a == 0.0 || b == 0.0) {
        return 0.0;
    }
    if p.abs() < EXACT_FMA_FLOOR {
        return p.next_down();
    }
    if a.mul_add(b, -p) < 0.0 {
        p.next_down()
    } else {
        p
    }
}

#[inline(always)]
fn div_up_inl(a: f64, b: f64) -> f64 {
    let q = a / b;
    if q == 0.0 && a == 0.0 {
        return 0.0;
    }
    if q.abs() < EXACT_FMA_FLOOR || (q * b).abs() < EXACT_FMA_FLOOR {
        return q.next_up();
    }
    // Exact remainder r = a - q * b; if r / b > 0, q rounded down.
    let r = (-q).mul_add(b, a);
    if (b > 0.0 && r > 0.0) || (b < 0.0 && r < 0.0) {
        q.next_up()
    } else {
        q
    }
}

#[inline(always)]
fn div_down_inl(a: f64, b: f64) -> f64 {
    let q = a / b;
    if q == 0.0 && a == 0.0 {
        return 0.0;
    }
    if q.abs() < EXACT_FMA_FLOOR || (q * b).abs() < EXACT_FMA_FLOOR {
        return q.next_down();
    }
    let r = (-q).mul_add(b, a);
    if (b > 0.0 && r < 0.0) || (b < 0.0 && r > 0.0) {
        q.next_down()
    } else {
        q
    }
}

/// Exposed for adversarial regression testing of inline outward division against `directed::*`.
#[doc(hidden)]
pub fn inline_div_enclosure_for_test(a: f64, b: f64) -> (f64, f64) {
    (div_down_inl(a, b), div_up_inl(a, b))
}

#[inline(always)]
fn cert_l2_upper(v: &[f64]) -> CoreResult<f64> {
    let mut acc = 0.0_f64;
    for &x in v {
        let ax = x.abs();
        acc = add_up_inl(acc, mul_up_inl(ax, ax));
    }
    if !acc.is_finite() {
        return Err(CoreError::NonFinite("cert_l2_upper overflow".into()));
    }
    sqrt_up(acc)
}

#[inline(always)]
fn interval_distance_upper(point: f64, enc: Interval) -> CoreResult<f64> {
    let d1 = sub_up_inl(enc.hi, point).max(0.0);
    let d2 = sub_up_inl(point, enc.lo).max(0.0);
    let d = d1.max(d2);
    if !d.is_finite() {
        return Err(CoreError::NonFinite(
            "interval_distance_upper overflow".into(),
        ));
    }
    Ok(d)
}

#[inline(always)]
fn enlarge_scale_for_support(a: f64, b: f64, center: f64, mut scale: f64) -> CoreResult<f64> {
    if scale > 0.0 {
        while sub_down(center, mul_up(2.0, scale)?)? > a || add_up(center, mul_up(2.0, scale)?)? < b
        {
            scale = scale.next_up();
        }
        loop {
            let half_lo = div_down(sub_down(a, center)?, scale)?;
            let half_hi = div_up(sub_up(b, center)?, scale)?;
            if half_lo >= -2.0 && half_hi <= 2.0 {
                break;
            }
            scale = scale.next_up();
            if !scale.is_finite() {
                return Err(CoreError::NonFinite("Leja scale overflow".into()));
            }
        }
    }
    Ok(scale)
}

#[inline(always)]
fn csc_matvec_interval_into(
    n: usize,
    col_ptr: &[usize],
    row_idx: &[usize],
    values: &[f64],
    x: &[f64],
    out_lo: &mut [f64],
    out_hi: &mut [f64],
) -> CoreResult<()> {
    out_lo[..n].fill(0.0);
    out_hi[..n].fill(0.0);
    for (j, &xj) in x.iter().enumerate().take(n) {
        if xj == 0.0 {
            continue;
        }
        for k in col_ptr[j]..col_ptr[j + 1] {
            let i = row_idx[k];
            let v = values[k];
            out_lo[i] = add_down_inl(out_lo[i], mul_down_inl(v, xj));
            out_hi[i] = add_up_inl(out_hi[i], mul_up_inl(v, xj));
        }
    }
    if !out_lo[..n].iter().all(|v| v.is_finite()) || !out_hi[..n].iter().all(|v| v.is_finite()) {
        return Err(CoreError::NonFinite(
            "sparse CSC interval matvec overflow".into(),
        ));
    }
    Ok(())
}

#[inline(always)]
fn scalar_phi_exact_interval(z: f64) -> CoreResult<([f64; 4], [f64; 4])> {
    if z == 0.0 {
        return Ok(([1.0, 1.0, 0.5, 1.0 / 6.0], [0.0, 0.0, 0.0, 1.0e-16]));
    }
    // Single-node certified Opitz at center = z, scale = 0.0 (exact scalar phi_0..phi_3).
    let (d, dr) = stack_opitz_divided_differences_certified(z, 0.0, 0)?;
    Ok((
        [d[0][0], d[0][1], d[0][2], d[0][3]],
        [dr[0][0], dr[0][1], dr[0][2], dr[0][3]],
    ))
}

#[derive(Clone, Copy)]
struct StackLejaCacheSlot {
    valid: bool,
    h_bits: u64,
    center: f64,
    scale: f64,
    derivative_exp: f64,
    d: [[f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
    d_rad: [[f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
}

impl Default for StackLejaCacheSlot {
    fn default() -> Self {
        Self {
            valid: false,
            h_bits: 0,
            center: 0.0,
            scale: 0.0,
            derivative_exp: 1.0,
            d: [[0.0; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
            d_rad: [[0.0; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
        }
    }
}

/// Zero-hot-loop-allocation certified sparse CSC Newton-Leja workspace for `PHI_SOURCE`
/// (`PS-12`: 4-stage strong-stiff-order-3 VoC ETD3RK; `PS-seed`: order-1 VoC ETD1).
pub struct PhiSourceWorkspace {
    dimension: usize,
    config: PhiSourceConfig,
    spectrum: SymmetricSparseSpectrum,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
    xi: &'static [f64],
    node_bounds: &'static [f64],
    suffix_bounds: &'static Vec<Vec<f64>>,
    cache: [StackLejaCacheSlot; 3],
    cache_next: usize,
    // Preallocated Newton-Leja buffers (4 active columns for phi_0..phi_3)
    cur: [Vec<f64>; 4],
    prod: [Vec<f64>; 4],
    prod_lo: [Vec<f64>; 4],
    prod_hi: [Vec<f64>; 4],
    sums: [Vec<f64>; 4],
    sums_lo: [Vec<f64>; 4],
    sums_hi: [Vec<f64>; 4],
    out_lo: Vec<f64>,
    out_hi: Vec<f64>,
    local_defect: Vec<f64>,
    // Preallocated ETD stage & VoC dense buffers
    n1: Vec<f64>,
    n2: Vec<f64>,
    n3: Vec<f64>,
    n4: Vec<f64>,
    y2: Vec<f64>,
    y3: Vec<f64>,
    y4: Vec<f64>,
    diff_buf: Vec<f64>,
    err_buf: Vec<f64>,
    d1: Vec<f64>,
    d2: Vec<f64>,
    y_old_step: Vec<f64>,
    y_dense: Vec<f64>,
    stats: PhiSourceStats,
}

impl PhiSourceWorkspace {
    pub fn new(lp: &SparseLinearPart, config: PhiSourceConfig) -> CoreResult<Self> {
        config.validate()?;
        let spectrum = validate_symmetric_nonpositive_sparse(lp)?;
        let n = spectrum.dimension;
        // Prime static OnceLock Leja tables during construction (tracked in LejaSetupWork)
        // so step_into performs 0 allocations.
        let mut setup = LejaSetupWork::default();
        let xi = leja_points_with_setup_work(&mut setup);
        let node_bounds = leja_node_bounds_with_setup_work(&mut setup);
        let suffix_bounds = leja_suffix_bounds_with_setup_work(&mut setup);
        Ok(Self {
            dimension: n,
            config,
            spectrum,
            col_ptr: lp.col_ptr.clone(),
            row_idx: lp.row_idx.clone(),
            values: lp.values.clone(),
            xi,
            node_bounds,
            suffix_bounds,
            cache: [StackLejaCacheSlot::default(); 3],
            cache_next: 0,
            cur: std::array::from_fn(|_| vec![0.0; n]),
            prod: std::array::from_fn(|_| vec![0.0; n]),
            prod_lo: std::array::from_fn(|_| vec![0.0; n]),
            prod_hi: std::array::from_fn(|_| vec![0.0; n]),
            sums: std::array::from_fn(|_| vec![0.0; n]),
            sums_lo: std::array::from_fn(|_| vec![0.0; n]),
            sums_hi: std::array::from_fn(|_| vec![0.0; n]),
            out_lo: vec![0.0; n],
            out_hi: vec![0.0; n],
            local_defect: vec![0.0; n],
            n1: vec![0.0; n],
            n2: vec![0.0; n],
            n3: vec![0.0; n],
            n4: vec![0.0; n],
            y2: vec![0.0; n],
            y3: vec![0.0; n],
            y4: vec![0.0; n],
            diff_buf: vec![0.0; n],
            err_buf: vec![0.0; n],
            d1: vec![0.0; n],
            d2: vec![0.0; n],
            y_old_step: vec![0.0; n],
            y_dense: vec![0.0; n],
            stats: PhiSourceStats {
                degree_cap: config.degree_cap,
                source_order: config.source_order,
                spectral_lambda: spectrum.lambda_min_neg,
                spectral_rho: spectrum.rho_max_neg,
                ..Default::default()
            },
        })
    }

    pub fn spectrum(&self) -> SymmetricSparseSpectrum {
        self.spectrum
    }

    pub fn reset_stats(&mut self) {
        self.stats = PhiSourceStats {
            degree_cap: self.config.degree_cap,
            source_order: self.config.source_order,
            spectral_lambda: self.spectrum.lambda_min_neg,
            spectral_rho: self.spectrum.rho_max_neg,
            ..Default::default()
        };
    }

    pub fn stats(&self) -> PhiSourceStats {
        self.stats
    }

    fn get_or_compute_leja_slot(
        &mut self,
        h: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<usize> {
        let h_bits = h.to_bits();
        for idx in 0..self.cache.len() {
            if self.cache[idx].valid && self.cache[idx].h_bits == h_bits {
                self.stats.phi_cache_hits += 1;
                return Ok(idx);
            }
        }
        let a = -mul_up(h, self.spectrum.rho_max_neg)?;
        let b = if self.spectrum.lambda_min_neg >= 0.0 {
            -mul_down(h, self.spectrum.lambda_min_neg)?
        } else {
            mul_up(h, -self.spectrum.lambda_min_neg)?
        };
        if -a > LEJA_RANGE_LIMIT {
            return Err(CoreError::InvalidInput(format!(
                "PHI_SOURCE h*rho = {:e} exceeds LEJA_RANGE_LIMIT={LEJA_RANGE_LIMIT}",
                -a
            )));
        }
        let center = 0.5 * (a + b);
        let raw_scale = div_up(sub_up(b, a)?, 4.0)?;
        let scale = enlarge_scale_for_support(a, b, center, raw_scale)?;
        let support_hi = add_up(center, mul_up(2.0, scale)?)?;
        let derivative_exp = exp_interval(b.max(support_hi).max(0.0))?.hi;
        let (d, d_rad) =
            stack_opitz_divided_differences_certified(center, scale, self.config.degree_cap)?;
        let slot = self.cache_next % self.cache.len();
        self.cache_next = self.cache_next.wrapping_add(1);
        self.cache[slot] = StackLejaCacheSlot {
            valid: true,
            h_bits,
            center,
            scale,
            derivative_exp,
            d,
            d_rad,
        };
        self.stats.phi_coeff_setups += 1;
        counters.poly_coefficient_setups += 1;
        Ok(slot)
    }

    /// Certified sparse CSC fused action `out = sum_{k=0..4} scales[k] * phi_k(h L) v_k`,
    /// returning separated outward upper bounds `[truncation, divided_diff, recurrence, summation]`.
    #[allow(clippy::too_many_arguments)]
    pub fn sparse_phi_action_certified(
        &mut self,
        h: f64,
        v0: Option<&[f64]>,
        v1: Option<&[f64]>,
        v2: Option<&[f64]>,
        v3: Option<&[f64]>,
        scales: [f64; 4],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        if out.len() != n {
            return Err(CoreError::Dimension(
                "phi action output length mismatch".into(),
            ));
        }
        if !(h.is_finite() && h >= 0.0 && scales.iter().all(|s| s.is_finite())) {
            return Err(CoreError::InvalidInput(
                "phi action requires finite h >= 0 and finite scales".into(),
            ));
        }
        let vecs = [v0, v1, v2, v3];
        let mut present = [false; 4];
        for (k, vk) in vecs.iter().enumerate() {
            if let Some(v) = vk {
                if v.len() != n {
                    return Err(CoreError::Dimension(
                        "phi input vector length mismatch".into(),
                    ));
                }
                self.cur[k][..n].copy_from_slice(v);
                present[k] = true;
            }
        }
        self.run_preloaded_phi(h, present, scales, false, out, counters)
    }

    fn record_bounds(&mut self, b: [f64; 4]) -> CoreResult<f64> {
        let tot = add_up(b[0], add_up(b[1], add_up(b[2], b[3])?)?)?;
        self.stats.max_truncation_bound = self.stats.max_truncation_bound.max(b[0]);
        self.stats.max_divided_difference_bound = self.stats.max_divided_difference_bound.max(b[1]);
        self.stats.max_recurrence_bound = self.stats.max_recurrence_bound.max(b[2]);
        self.stats.max_summation_bound = self.stats.max_summation_bound.max(b[3]);
        self.stats.max_total_phi_bound = self.stats.max_total_phi_bound.max(tot);
        Ok(tot)
    }

    /// Execute one trial step of `PS-12` (`source_order = 3`) or `PS-seed` (`source_order = 1`)
    /// in-place with zero heap allocations.
    ///
    /// On `phi_rejected == true`, `y_out` is untouched and `h_phi_suggested` gives the shrunk step.
    /// On `phi_rejected == false`, `y_out` holds the trial endpoint and `wrms_error` is the
    /// embedded ODE error norm (`<= 1.0` for acceptance).
    #[allow(clippy::too_many_arguments)]
    pub fn step_into(
        &mut self,
        problem: &ImexSplitProblem,
        t: f64,
        y: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<PhiStepOutcome> {
        let n = self.dimension;
        if problem.dimension != n || y.len() != n || y_out.len() != n {
            return Err(CoreError::Dimension(
                "PhiSourceWorkspace::step_into dimension mismatch".into(),
            ));
        }
        if !(t.is_finite()
            && h.is_finite()
            && h > 0.0
            && (t + h).is_finite()
            && t + h > t
            && atol.is_finite()
            && atol >= 0.0
            && rtol.is_finite()
            && rtol >= 0.0
            && (atol > 0.0 || rtol > 0.0))
        {
            return Err(CoreError::InvalidInput(
                "PhiSourceWorkspace::step_into requires valid finite forward step and tolerances"
                    .into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "PhiSourceWorkspace input state contains NaN/Inf".into(),
            ));
        }

        // Guard against exceeding LEJA_RANGE_LIMIT (retryable step shrink).
        let h_rho = mul_up(h, self.spectrum.rho_max_neg)?;
        if h_rho > LEJA_RANGE_LIMIT {
            let h_sug = (0.85 * LEJA_RANGE_LIMIT / self.spectrum.rho_max_neg).min(0.5 * h);
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: h_sug,
                ..Default::default()
            });
        }

        let y_norm = safe_l2(y);
        let phi_budget = self.config.phi_budget_fraction * (atol + rtol * y_norm.max(1.0));
        self.y_old_step[..n].copy_from_slice(y);

        // Stage 1: N_1 = N(t, y)
        problem.eval_nonlinear_into(t, y, &mut self.n1, counters)?;
        if !self.n1.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite("N(t, y) produced NaN/Inf".into()));
        }

        let deg_pow = 1.0 / (self.config.degree_cap as f64 + 1.0);
        let suggest_phi_h = |bound: f64, budget: f64, h_cur: f64| -> f64 {
            let ratio = if bound > 0.0 && budget > 0.0 {
                (0.8 * budget / bound).powf(deg_pow).clamp(0.1, 0.5)
            } else {
                0.25
            };
            h_cur * ratio
        };

        let mut step_b = [0.0_f64; 4];
        let mut accum_b = |b: [f64; 4]| -> CoreResult<f64> {
            for k in 0..4 {
                step_b[k] = add_up(step_b[k], b[k])?;
            }
            add_up(step_b[0], add_up(step_b[1], add_up(step_b[2], step_b[3])?)?)
        };

        if self.config.source_order == 1 {
            // PS-seed: order-1 VoC ETD1
            // y_{n+1} = phi_0(h L) y + h phi_1(h L) N_1
            // embedded defect: e_{n+1} = h phi_2(h L) (N(t + h, y_{n+1}) - N_1)
            let b_main = self.apply_phi_y_n1(h, [1.0, h, 0.0, 0.0], counters)?;
            let tot_main = accum_b(b_main)?;
            if tot_main > phi_budget {
                return Ok(PhiStepOutcome {
                    wrms_error: f64::INFINITY,
                    phi_rejected: true,
                    h_phi_suggested: suggest_phi_h(tot_main, phi_budget, h),
                    truncation_bound: step_b[0],
                    divided_difference_bound: step_b[1],
                    recurrence_bound: step_b[2],
                    summation_bound: step_b[3],
                    source_defect_l2: 0.0,
                });
            }
            // Embedded error defect: N_end = N(t + h, y4)
            problem.eval_nonlinear_into(t + h, &self.y4, &mut self.n4, counters)?;
            if !self.n4.iter().all(|v| v.is_finite()) {
                return Err(CoreError::NonFinite(
                    "N(t+h, y_next) produced NaN/Inf".into(),
                ));
            }
            for i in 0..n {
                self.diff_buf[i] = self.n4[i] - self.n1[i];
            }
            let b_err = self.apply_phi_diff_into_err(h, [0.0, 0.0, h, 0.0], counters)?;
            let tot_all = accum_b(b_err)?;
            if tot_all > phi_budget {
                return Ok(PhiStepOutcome {
                    wrms_error: f64::INFINITY,
                    phi_rejected: true,
                    h_phi_suggested: suggest_phi_h(tot_all, phi_budget, h),
                    truncation_bound: step_b[0],
                    divided_difference_bound: step_b[1],
                    recurrence_bound: step_b[2],
                    summation_bound: step_b[3],
                    source_defect_l2: 0.0,
                });
            }
            let _ = self.record_bounds(step_b)?;
            let mut sum_sq = 0.0_f64;
            for ((&yi, &y4i), &ei) in y.iter().zip(&self.y4).zip(&self.err_buf) {
                let sc = atol + rtol * yi.abs().max(y4i.abs());
                let r = scaled_error_component(ei, sc);
                sum_sq += r * r;
            }
            let wrms_err = (sum_sq / n as f64).sqrt();
            let def_l2 = safe_l2(&self.err_buf);
            self.stats.max_source_interpolation_defect =
                self.stats.max_source_interpolation_defect.max(def_l2);
            y_out.copy_from_slice(&self.y4);
            return Ok(PhiStepOutcome {
                wrms_error: wrms_err,
                phi_rejected: false,
                h_phi_suggested: h,
                truncation_bound: step_b[0],
                divided_difference_bound: step_b[1],
                recurrence_bound: step_b[2],
                summation_bound: step_b[3],
                source_defect_l2: def_l2,
            });
        }

        // PS-12: 4-stage strong-stiff-order-3 VoC ETD3RK on c = (0, 1/2, 1/2, 1)
        // Stage 2: Y_2 = phi_0(hL/2) y + (h/2) phi_1(hL/2) N_1
        let h_half = 0.5 * h;
        let b_y2 = self.apply_phi_y_n1_into_y2(h_half, [1.0, h_half, 0.0, 0.0], counters)?;
        let tot2 = accum_b(b_y2)?;
        if tot2 > phi_budget {
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: suggest_phi_h(tot2, phi_budget, h),
                truncation_bound: step_b[0],
                divided_difference_bound: step_b[1],
                recurrence_bound: step_b[2],
                summation_bound: step_b[3],
                source_defect_l2: 0.0,
            });
        }
        problem.eval_nonlinear_into(t + h_half, &self.y2, &mut self.n2, counters)?;
        if !self.n2.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite("PS-12 N2 produced NaN/Inf".into()));
        }

        // Stage 3: Y_3 = Y_2 + (h/2) phi_2(hL/2) (N_2 - N_1)   [exact psi_{2,3} == 0]
        for i in 0..n {
            self.diff_buf[i] = self.n2[i] - self.n1[i];
        }
        let b_y3 = self.apply_phi_diff_into_err(h_half, [0.0, 0.0, h_half, 0.0], counters)?;
        let tot3 = accum_b(b_y3)?;
        if tot3 > phi_budget {
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: suggest_phi_h(tot3, phi_budget, h),
                truncation_bound: step_b[0],
                divided_difference_bound: step_b[1],
                recurrence_bound: step_b[2],
                summation_bound: step_b[3],
                source_defect_l2: 0.0,
            });
        }
        for i in 0..n {
            self.y3[i] = self.y2[i] + self.err_buf[i];
        }
        problem.eval_nonlinear_into(t + h_half, &self.y3, &mut self.n3, counters)?;
        if !self.n3.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite("PS-12 N3 produced NaN/Inf".into()));
        }

        // Stage 4 (also exact stiff-order-2 embedded readout Y_4):
        // Y_4 = phi_0(hL) y + h phi_1(hL) N_1 + 2 h phi_2(hL) (N_3 - N_1)   [exact psi_{2,4} == 0]
        for i in 0..n {
            self.diff_buf[i] = self.n3[i] - self.n1[i];
        }
        let b_y4 = self.apply_phi_y_n1_diff_into_y4(h, [1.0, h, 2.0 * h, 0.0], counters)?;
        let tot4 = accum_b(b_y4)?;
        if tot4 > phi_budget {
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: suggest_phi_h(tot4, phi_budget, h),
                truncation_bound: step_b[0],
                divided_difference_bound: step_b[1],
                recurrence_bound: step_b[2],
                summation_bound: step_b[3],
                source_defect_l2: 0.0,
            });
        }
        problem.eval_nonlinear_into(t + h, &self.y4, &mut self.n4, counters)?;
        if !self.n4.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite("PS-12 N4 produced NaN/Inf".into()));
        }

        // Quadratic VoC coefficients for continuous dense output and shortcut readout:
        // d1 = -3 N_1 + 4 N_3 - N_4, d2 = 4(N_1 - 2 N_3 + N_4)
        // Exact algebraic identity: y_{n+1} = Y_4 + h (phi_3(hL) - (1/4) phi_2(hL)) d2
        for i in 0..n {
            self.d1[i] = -3.0 * self.n1[i] + 4.0 * self.n3[i] - self.n4[i];
            self.d2[i] = 4.0 * (self.n1[i] - 2.0 * self.n3[i] + self.n4[i]);
        }
        let b_err = self.apply_phi_d2_into_err(h, [0.0, 0.0, -0.25 * h, h], counters)?;
        let tot_all = accum_b(b_err)?;
        if tot_all > phi_budget {
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: suggest_phi_h(tot_all, phi_budget, h),
                truncation_bound: step_b[0],
                divided_difference_bound: step_b[1],
                recurrence_bound: step_b[2],
                summation_bound: step_b[3],
                source_defect_l2: 0.0,
            });
        }

        let _ = self.record_bounds(step_b)?;
        let mut sum_sq = 0.0_f64;
        for i in 0..n {
            let y_next = self.y4[i] + self.err_buf[i];
            if !y_next.is_finite() {
                return Err(CoreError::NonFinite(
                    "PS-12 readout produced NaN/Inf".into(),
                ));
            }
            let sc = atol + rtol * y[i].abs().max(y_next.abs());
            let r = scaled_error_component(self.err_buf[i], sc);
            sum_sq += r * r;
            y_out[i] = y_next;
        }
        let wrms_err = (sum_sq / n as f64).sqrt();
        let def_l2 = safe_l2(&self.err_buf);
        self.stats.max_source_interpolation_defect =
            self.stats.max_source_interpolation_defect.max(def_l2);
        Ok(PhiStepOutcome {
            wrms_error: wrms_err,
            phi_rejected: false,
            h_phi_suggested: h,
            truncation_bound: step_b[0],
            divided_difference_bound: step_b[1],
            recurrence_bound: step_b[2],
            summation_bound: step_b[3],
            source_defect_l2: def_l2,
        })
    }

    // Internal borrow-clean zero-alloc helpers moving preallocated workspace vectors through `cur`.
    fn apply_phi_y_n1(
        &mut self,
        h: f64,
        scales: [f64; 4],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.cur[0][..n].copy_from_slice(&self.y_old_step);
        self.cur[1][..n].copy_from_slice(&self.n1);
        let mut out = std::mem::take(&mut self.y4);
        let res = self.run_preloaded_phi(
            h,
            [true, true, false, false],
            scales,
            false,
            &mut out,
            counters,
        );
        self.y4 = out;
        res
    }

    fn apply_phi_y_n1_into_y2(
        &mut self,
        h: f64,
        scales: [f64; 4],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.cur[0][..n].copy_from_slice(&self.y_old_step);
        self.cur[1][..n].copy_from_slice(&self.n1);
        let mut out = std::mem::take(&mut self.y2);
        let res = self.run_preloaded_phi(
            h,
            [true, true, false, false],
            scales,
            false,
            &mut out,
            counters,
        );
        self.y2 = out;
        res
    }

    fn apply_phi_y_n1_diff_into_y4(
        &mut self,
        h: f64,
        scales: [f64; 4],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.cur[0][..n].copy_from_slice(&self.y_old_step);
        self.cur[1][..n].copy_from_slice(&self.n1);
        self.cur[2][..n].copy_from_slice(&self.diff_buf);
        let mut out = std::mem::take(&mut self.y4);
        let res = self.run_preloaded_phi(
            h,
            [true, true, true, false],
            scales,
            false,
            &mut out,
            counters,
        );
        self.y4 = out;
        res
    }

    fn apply_phi_diff_into_err(
        &mut self,
        h: f64,
        scales: [f64; 4],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.cur[0][..n].copy_from_slice(&self.diff_buf);
        let mut out = std::mem::take(&mut self.err_buf);
        let res = self.run_preloaded_phi(
            h,
            [true, false, false, false],
            scales,
            true,
            &mut out,
            counters,
        );
        self.err_buf = out;
        res
    }

    fn apply_phi_d2_into_err(
        &mut self,
        h: f64,
        scales: [f64; 4],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.cur[0][..n].copy_from_slice(&self.d2);
        let mut out = std::mem::take(&mut self.err_buf);
        let res = self.run_preloaded_phi(
            h,
            [true, false, false, false],
            scales,
            true,
            &mut out,
            counters,
        );
        self.err_buf = out;
        res
    }

    fn eval_voc_dense_into(
        &mut self,
        h: f64,
        theta: f64,
        y_end: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let n = self.dimension;
        if theta <= 0.0 {
            self.y_dense[..n].copy_from_slice(&self.y_old_step);
            return Ok(());
        }
        if theta >= 1.0 {
            self.y_dense[..n].copy_from_slice(y_end);
            return Ok(());
        }
        let th_h = theta * h;
        self.cur[0][..n].copy_from_slice(&self.y_old_step);
        self.cur[1][..n].copy_from_slice(&self.n1);
        let (present, scales) = if self.config.source_order == 1 {
            ([true, true, false, false], [1.0, th_h, 0.0, 0.0])
        } else {
            self.cur[2][..n].copy_from_slice(&self.d1);
            self.cur[3][..n].copy_from_slice(&self.d2);
            (
                [true, true, true, true],
                [1.0, th_h, theta * th_h, theta * theta * th_h],
            )
        };
        let mut out = std::mem::take(&mut self.y_dense);
        let res = self.run_preloaded_phi(th_h, present, scales, false, &mut out, counters);
        self.y_dense = out;
        let bounds = res?;
        let _ = self.record_bounds(bounds)?;
        Ok(())
    }

    #[allow(clippy::needless_range_loop)]
    fn run_preloaded_phi(
        &mut self,
        h: f64,
        present: [bool; 4],
        scales: [f64; 4],
        same_vec: bool,
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.stats.phi_actions += 1;
        let mut active_cols = [false; 4];
        let mut active_count = 0usize;
        if same_vec {
            if present[0]
                && scales.iter().any(|&s| s != 0.0)
                && self.cur[0][..n].iter().any(|&x| x != 0.0)
            {
                active_cols[0] = true;
                active_count = 1;
            }
        } else {
            for k in 0..4 {
                if present[k] && scales[k] != 0.0 && self.cur[k][..n].iter().any(|&x| x != 0.0) {
                    active_cols[k] = true;
                    active_count += 1;
                }
            }
        }
        if active_count == 0 {
            out[..n].fill(0.0);
            return Ok([0.0; 4]);
        }

        let is_scalar = h == 0.0
            || self.spectrum.rho_max_neg == 0.0
            || self.spectrum.lambda_min_neg == self.spectrum.rho_max_neg;
        if is_scalar {
            let a = -mul_up(h, self.spectrum.rho_max_neg)?;
            let b = -mul_down(h, self.spectrum.lambda_min_neg)?;
            let z = if h == 0.0 || self.spectrum.rho_max_neg == 0.0 {
                0.0
            } else {
                b
            };
            let (phi_s, phi_rad) = scalar_phi_exact_interval(z)?;
            let interval_width = sub_up(b, a)?;
            let derivative_exp = exp_interval(b.max(0.0))?.hi;
            let scalar_facts = [1.0_f64, 2.0, 6.0, 24.0];
            counters.poly_coefficient_setups += 1;
            out[..n].fill(0.0);
            self.out_lo[..n].fill(0.0);
            self.out_hi[..n].fill(0.0);
            let mut t2 = 0.0_f64;
            for k in 0..4 {
                let col = if same_vec { 0 } else { k };
                if scales[k] == 0.0 || !active_cols[col] {
                    continue;
                }
                let coeff = scales[k] * phi_s[k];
                let c_lo = mul_down(scales[k], phi_s[k])?;
                let c_hi = mul_up(scales[k], phi_s[k])?;
                let w_norm = cert_l2_upper(&self.cur[col][..n])?;
                let d_err = mul_up(phi_rad[k], w_norm)?;
                let width_err = mul_up(
                    derivative_exp,
                    mul_up(div_up(interval_width, scalar_facts[k])?, w_norm)?,
                )?;
                t2 = add_up(t2, mul_up(scales[k].abs(), add_up(d_err, width_err)?)?)?;
                for i in 0..n {
                    let x = self.cur[col][i];
                    out[i] += coeff * x;
                    let p_lo = mul_down(c_lo, x)?.min(mul_down(c_hi, x)?);
                    let p_hi = mul_up(c_lo, x)?.max(mul_up(c_hi, x)?);
                    self.out_lo[i] = add_down(self.out_lo[i], p_lo)?;
                    self.out_hi[i] = add_up(self.out_hi[i], p_hi)?;
                }
            }
            for i in 0..n {
                self.local_defect[i] = interval_distance_upper(
                    out[i],
                    Interval::new(self.out_lo[i], self.out_hi[i])?,
                )?;
            }
            let t4 = cert_l2_upper(&self.local_defect[..n])?;
            return Ok([0.0, t2, 0.0, t4]);
        }

        let deg_cap = self.config.degree_cap;
        let slot_idx = self.get_or_compute_leja_slot(h, counters)?;
        let slot = self.cache[slot_idx];
        let center = slot.center;
        let scale = slot.scale;
        let derivative_exp = slot.derivative_exp;

        for k in 0..4 {
            self.sums[k][..n].fill(0.0);
            self.sums_lo[k][..n].fill(0.0);
            self.sums_hi[k][..n].fill(0.0);
        }

        let mut r0_norms = [0.0_f64; 4];
        let mut r_cur_norms = [0.0_f64; 4];
        for col in 0..4 {
            if active_cols[col] {
                let rn = cert_l2_upper(&self.cur[col][..n])?;
                r0_norms[col] = rn;
                r_cur_norms[col] = rn;
            }
        }

        let mut coeff_rad_sums = [0.0_f64; 4];
        let factorials = [1.0_f64, 2.0, 6.0, 24.0];
        let mut rem_coeffs = [0.0_f64; 4];
        for k in 0..4 {
            let col = if same_vec { 0 } else { k };
            if scales[k] == 0.0 || !active_cols[col] {
                continue;
            }
            rem_coeffs[k] = div_up(scale, factorials[k])?;
            coeff_rad_sums[k] = mul_up(slot.d_rad[0][k], r0_norms[col])?;
            let dj = slot.d[0][k];
            for i in 0..n {
                let x = self.cur[col][i];
                self.sums[k][i] += dj * x;
                self.sums_lo[k][i] = add_down_inl(self.sums_lo[k][i], mul_down_inl(dj, x));
                self.sums_hi[k][i] = add_up_inl(self.sums_hi[k][i], mul_up_inl(dj, x));
            }
        }

        let mut step_residuals = [[0.0_f64; 4]; MAX_PHI_DEGREE_CAP];
        let mut tail_bounds = [[0.0_f64; 4]; MAX_PHI_DEGREE_CAP];
        let mut t1 = 0.0_f64;
        let mut t2 = 0.0_f64;
        let mut t3 = 0.0_f64;

        for j in 1..=deg_cap {
            counters.poly_block_products += 1;
            let node = self.xi[j - 1];
            for col in 0..4 {
                if !active_cols[col] {
                    continue;
                }
                counters.poly_vector_products += 1;
                counters.linear_matvecs += 1;
                counters.linear_matvec_vectors += 1;
                csc_matvec_unchecked(
                    n,
                    &self.col_ptr,
                    &self.row_idx,
                    &self.values,
                    &self.cur[col],
                    &mut self.prod[col],
                );
                csc_matvec_interval_into(
                    n,
                    &self.col_ptr,
                    &self.row_idx,
                    &self.values,
                    &self.cur[col],
                    &mut self.prod_lo[col],
                    &mut self.prod_hi[col],
                )?;

                for i in 0..n {
                    let old = self.cur[col][i];
                    let p = self.prod[col][i];
                    let next = (h * p - center * old) / scale - node * old;
                    self.cur[col][i] = next;

                    let hp_lo = mul_down_inl(h, self.prod_lo[col][i]);
                    let hp_hi = mul_up_inl(h, self.prod_hi[col][i]);
                    let c_lo = mul_down_inl(center, old);
                    let c_hi = mul_up_inl(center, old);
                    let num_lo = sub_down_inl(hp_lo, c_hi);
                    let num_hi = sub_up_inl(hp_hi, c_lo);
                    let q_lo = div_down_inl(num_lo, scale);
                    let q_hi = div_up_inl(num_hi, scale);
                    let n_lo = mul_down_inl(node, old);
                    let n_hi = mul_up_inl(node, old);
                    let ex_lo = sub_down_inl(q_lo, n_hi);
                    let ex_hi = sub_up_inl(q_hi, n_lo);
                    let d1 = sub_up_inl(ex_hi, next).max(0.0);
                    let d2 = sub_up_inl(next, ex_lo).max(0.0);
                    self.local_defect[i] = d1.max(d2);
                }
                if !self.cur[col][..n].iter().all(|x| x.is_finite())
                    || !self.local_defect[..n].iter().all(|x| x.is_finite())
                {
                    return Err(CoreError::NonFinite(
                        "sparse Newton-Leja recurrence produced NaN/Inf".into(),
                    ));
                }
                step_residuals[j - 1][col] = cert_l2_upper(&self.local_defect[..n])?;
                r_cur_norms[col] = cert_l2_upper(&self.cur[col][..n])?;
            }

            let m_val = self.node_bounds[j];
            let mut cur_t1 = 0.0_f64;
            let mut cur_t2 = 0.0_f64;
            let mut cur_t3 = 0.0_f64;
            for k in 0..4 {
                let col = if same_vec { 0 } else { k };
                if scales[k] == 0.0 || !active_cols[col] {
                    continue;
                }
                let dj = slot.d[j][k];
                for i in 0..n {
                    let x = self.cur[col][i];
                    self.sums[k][i] += dj * x;
                    self.sums_lo[k][i] = add_down_inl(self.sums_lo[k][i], mul_down_inl(dj, x));
                    self.sums_hi[k][i] = add_up_inl(self.sums_hi[k][i], mul_up_inl(dj, x));
                }
                rem_coeffs[k] = div_up(mul_up(rem_coeffs[k], scale)?, (j + 1 + k) as f64)?;
                let t1_k = mul_up(
                    scales[k].abs(),
                    mul_up(
                        derivative_exp,
                        mul_up(r0_norms[col], mul_up(m_val, rem_coeffs[k])?)?,
                    )?,
                )?;
                cur_t1 = add_up(cur_t1, t1_k)?;

                coeff_rad_sums[k] = add_up(
                    coeff_rad_sums[k],
                    mul_up(slot.d_rad[j][k], r_cur_norms[col])?,
                )?;
                cur_t2 = add_up(cur_t2, mul_up(scales[k].abs(), coeff_rad_sums[k])?)?;

                let d_mag = add_up(dj.abs(), slot.d_rad[j][k])?;
                let mut col_sum = 0.0_f64;
                for step_i in 0..j {
                    tail_bounds[step_i][k] = add_up(
                        tail_bounds[step_i][k],
                        mul_up(d_mag, self.suffix_bounds[step_i + 1][j])?,
                    )?;
                    col_sum = add_up(
                        col_sum,
                        mul_up(tail_bounds[step_i][k], step_residuals[step_i][col])?,
                    )?;
                }
                cur_t3 = add_up(cur_t3, mul_up(scales[k].abs(), col_sum)?)?;
            }
            t1 = cur_t1;
            t2 = cur_t2;
            t3 = cur_t3;
        }

        out[..n].fill(0.0);
        self.out_lo[..n].fill(0.0);
        self.out_hi[..n].fill(0.0);
        for k in 0..4 {
            let col = if same_vec { 0 } else { k };
            let sc = scales[k];
            if sc == 0.0 || !active_cols[col] {
                continue;
            }
            for i in 0..n {
                out[i] += sc * self.sums[k][i];
                let (lo_i, hi_i) = if sc >= 0.0 {
                    (
                        mul_down(sc, self.sums_lo[k][i])?,
                        mul_up(sc, self.sums_hi[k][i])?,
                    )
                } else {
                    (
                        mul_down(sc, self.sums_hi[k][i])?,
                        mul_up(sc, self.sums_lo[k][i])?,
                    )
                };
                self.out_lo[i] = add_down(self.out_lo[i], lo_i)?;
                self.out_hi[i] = add_up(self.out_hi[i], hi_i)?;
            }
        }
        for i in 0..n {
            self.local_defect[i] =
                interval_distance_upper(out[i], Interval::new(self.out_lo[i], self.out_hi[i])?)?;
        }
        let t4 = cert_l2_upper(&self.local_defect[..n])?;
        Ok([t1, t2, t3, t4])
    }

    /// Fixed-step integration with continuous VoC dense output emitted directly on `schedule`.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_observed(
        &mut self,
        problem: &ImexSplitProblem,
        span: (f64, f64),
        y0: &[f64],
        steps: usize,
        atol: f64,
        rtol: f64,
        schedule: &OutputSchedule,
    ) -> CoreResult<PhiSourceResult> {
        let (t0, tf) = span;
        if steps == 0 || !t0.is_finite() || !tf.is_finite() || tf <= t0 {
            return Err(CoreError::InvalidInput(
                "fixed-step PHI_SOURCE requires steps > 0 and tf > t0".into(),
            ));
        }
        if y0.len() != self.dimension {
            return Err(CoreError::Dimension("y0 length mismatch".into()));
        }
        self.reset_stats();
        let req_times = schedule.times();
        let h_nom = (tf - t0) / steps as f64;
        let mut y_cur = y0.to_vec();
        let mut y_next = vec![0.0; self.dimension];
        let mut counters = WorkCounters::default();
        let mut out_t = Vec::with_capacity(req_times.len());
        let mut out_y = Vec::with_capacity(req_times.len());
        let mut next_req = 0usize;
        while next_req < req_times.len() && req_times[next_req] <= t0 {
            out_t.push(req_times[next_req]);
            out_y.push(y_cur.clone());
            next_req += 1;
        }
        for step in 0..steps {
            let t_cur = t0 + step as f64 * h_nom;
            let t_end = if step + 1 == steps {
                tf
            } else {
                t0 + (step + 1) as f64 * h_nom
            };
            let h = t_end - t_cur;
            // Fixed-step ladder bypasses adaptive phi rejection by passing generous budget to step_into.
            let outcome = self.step_into(
                problem,
                t_cur,
                &y_cur,
                h,
                1e6,
                1.0,
                &mut y_next,
                &mut counters,
            )?;
            if outcome.phi_rejected {
                return Err(CoreError::InvalidInput(
                    "fixed-step PHI_SOURCE exceeded LEJA_RANGE_LIMIT".into(),
                ));
            }
            let _ = (atol, rtol);
            while next_req < req_times.len() && req_times[next_req] <= t_end {
                let tr = req_times[next_req];
                let theta = ((tr - t_cur) / h).clamp(0.0, 1.0);
                self.eval_voc_dense_into(h, theta, &y_next, &mut counters)?;
                out_t.push(tr);
                out_y.push(self.y_dense.clone());
                next_req += 1;
            }
            y_cur.copy_from_slice(&y_next);
            counters.accepted_steps += 1;
        }
        self.stats.emitted_samples = out_t.len();
        self.stats.retained_segments = 0;
        let observed = ObservedIntegrationResult {
            t: out_t,
            y: out_y,
            counters,
            success: true,
            message: "fixed-step PHI_SOURCE completed".into(),
            output_clipped_steps: 0,
            internal_steps: steps,
        };
        Ok(PhiSourceResult {
            observed,
            accepted_steps: steps,
            rejected_steps: 0,
            attempts: steps,
            stats: self.stats,
            driver: EVO_WAVE02_PHI_SOURCE_DRIVER_ID,
        })
    }

    /// Adaptive integration with separate certified Leja truncation and ODE WRMS gates,
    /// streaming continuous VoC dense output directly on `schedule` (`retained_segments == 0`),
    /// and transactional `FatalCallback` prefix + counter preservation.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        schedule: &OutputSchedule,
    ) -> CoreResult<PhiSourceResult> {
        let (t0, tf) = span;
        if !t0.is_finite() || !tf.is_finite() || tf <= t0 {
            return Err(CoreError::InvalidInput(
                "PHI_SOURCE requires finite t0 < tf".into(),
            ));
        }
        if y0.len() != self.dimension {
            return Err(CoreError::Dimension("y0 length mismatch".into()));
        }
        adaptive.validate()?;
        self.reset_stats();

        let req_times = schedule.times();
        let mut out_t = Vec::with_capacity(req_times.len());
        let mut out_y = Vec::with_capacity(req_times.len());
        let mut y_cur = y0.to_vec();
        let mut y_next = vec![0.0; self.dimension];
        let mut counters = WorkCounters::default();
        let mut controller = AdaptiveControllerState::default();
        let estimator_order = if self.config.source_order == 3 { 2 } else { 1 };

        let mut next_req = 0usize;
        while next_req < req_times.len() && req_times[next_req] <= t0 {
            out_t.push(req_times[next_req]);
            out_y.push(y_cur.clone());
            next_req += 1;
        }

        let mut t = t0;
        let mut h = adaptive.initial_step.min(tf - t0).min(adaptive.max_step);
        if self.spectrum.rho_max_neg > 0.0 {
            let safe_h = 0.85 * LEJA_RANGE_LIMIT / self.spectrum.rho_max_neg;
            h = h.min(safe_h);
        }
        let mut h_phi_cap = f64::INFINITY;
        let mut clean_accepts_since_phi_rej = 0usize;
        let mut accepted = 0usize;
        let mut rejected = 0usize;
        let mut attempts = 0usize;
        let mut success = false;
        let mut message = String::new();

        while t < tf {
            if attempts >= adaptive.max_attempts {
                message = format!("PHI_SOURCE reached max_attempts={}", adaptive.max_attempts);
                break;
            }
            attempts += 1;
            let remaining = tf - t;
            let requested_h = h;
            let (trial_h, clipped) = if h >= remaining || t + h >= tf {
                (remaining, true)
            } else {
                (h, false)
            };
            if !(trial_h.is_finite() && trial_h > 0.0 && t + trial_h > t) {
                message = "PHI_SOURCE step collapsed below clock resolution".into();
                break;
            }

            let step_res = self.step_into(
                problem,
                t,
                &y_cur,
                trial_h,
                adaptive.atol,
                adaptive.rtol,
                &mut y_next,
                &mut counters,
            );

            match step_res {
                Err(CoreError::FatalCallback(msg)) => {
                    message = format!("fatal callback: {msg}");
                    break;
                }
                Err(CoreError::NonFinite(msg)) => {
                    rejected += 1;
                    counters.rejected_steps += 1;
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        requested_h,
                        trial_h,
                        10.0,
                        estimator_order,
                        false,
                        clipped,
                    )?;
                    if h < adaptive.min_step {
                        message = format!("non-finite abort: {msg}");
                        break;
                    }
                }
                Err(other) => return Err(other),
                Ok(outcome) => {
                    if outcome.phi_rejected {
                        rejected += 1;
                        counters.rejected_steps += 1;
                        self.stats.phi_truncation_rejections += 1;
                        let h_next = outcome.h_phi_suggested.min(0.5 * trial_h);
                        // Hold steady at the certified degree-cap step size to eliminate
                        // PI-controller step-size chatter (2:1 wasted rejections).
                        h_phi_cap = h_phi_cap.min(h_next);
                        clean_accepts_since_phi_rej = 0;
                        h = h_next;
                        if h < adaptive.min_step {
                            message = "PHI_SOURCE Leja truncation rejected below min_step".into();
                            break;
                        }
                        continue;
                    }
                    if outcome.wrms_error <= 1.0 {
                        let t_end = if clipped { tf } else { t + trial_h };
                        let mut dense_fatal = None;
                        while next_req < req_times.len() && req_times[next_req] <= t_end {
                            let tr = req_times[next_req];
                            let theta = ((tr - t) / (t_end - t)).clamp(0.0, 1.0);
                            if let Err(e) =
                                self.eval_voc_dense_into(t_end - t, theta, &y_next, &mut counters)
                            {
                                dense_fatal = Some(e);
                                break;
                            }
                            out_t.push(tr);
                            out_y.push(self.y_dense.clone());
                            next_req += 1;
                        }
                        if let Some(e) = dense_fatal {
                            message = format!("dense evaluation error: {e}");
                            break;
                        }
                        y_cur.copy_from_slice(&y_next);
                        t = t_end;
                        accepted += 1;
                        counters.accepted_steps += 1;
                        if t >= tf {
                            success = true;
                            message = "PHI_SOURCE adaptive integration succeeded".into();
                            break;
                        }
                        if h_phi_cap.is_finite() {
                            clean_accepts_since_phi_rej += 1;
                            if clean_accepts_since_phi_rej >= 32 {
                                h_phi_cap *= 1.02;
                                clean_accepts_since_phi_rej = 0;
                            }
                        }
                        let h_ode = adaptive_next_step_after_attempt(
                            &mut controller,
                            adaptive,
                            requested_h,
                            trial_h,
                            outcome.wrms_error,
                            estimator_order,
                            true,
                            clipped,
                        )?;
                        h = h_ode.min(h_phi_cap);
                    } else {
                        rejected += 1;
                        counters.rejected_steps += 1;
                        self.stats.ode_error_rejections += 1;
                        h = adaptive_next_step_after_attempt(
                            &mut controller,
                            adaptive,
                            requested_h,
                            trial_h,
                            outcome.wrms_error,
                            estimator_order,
                            false,
                            clipped,
                        )?;
                        if h < adaptive.min_step {
                            message = "PHI_SOURCE ODE error rejected below min_step".into();
                            break;
                        }
                    }
                }
            }
        }

        if t >= tf && !success {
            success = true;
            message = "PHI_SOURCE completed".into();
        }
        self.stats.emitted_samples = out_t.len();
        self.stats.retained_segments = 0;
        let observed = ObservedIntegrationResult {
            t: out_t,
            y: out_y,
            counters,
            success,
            message,
            output_clipped_steps: 0,
            internal_steps: accepted,
        };
        Ok(PhiSourceResult {
            observed,
            accepted_steps: accepted,
            rejected_steps: rejected,
            attempts,
            stats: self.stats,
            driver: EVO_WAVE02_PHI_SOURCE_DRIVER_ID,
        })
    }
}
