//! Zero-allocation `ROS-IMEX` / `ARK4(3)6L[2]SA` partitioned additive-implicit
//! Rosenbrock-IMEX driver (`critical_depth = 5`, `gamma = 0.25`, `newton_iterations = 0`).
//!
//! Consumes the verified [`ARK4_3_6L2SA_TABLEAU`] from `rodas5p_core::frg_imex_algebra`
//! with zero heap allocations inside step, stage, and linear solve loops.

use std::mem::size_of;
use std::sync::Arc;

use serde::Serialize;

use rodas5p_core::frg_connection::estimate_pencil_contraction_from_vectors;
use rodas5p_core::frg_imex_algebra::ARK4_3_6L2SA_TABLEAU;
use rodas5p_core::sparse_direct::{SparseDirectSolver, SparseLuPath};
use rodas5p_core::{
    CoreError, CoreResult, LinearOperator, OperatorApplicationWork, WorkCounters,
    next_operator_token, safe_l2, scaled_error_component,
};
use rodas5p_krylov::{GmresConfig, ResidualAccounting, StagedGmresWorkspace};

use crate::output::OutputCollector;
use crate::problem::{JvpFn, NonlinearFn, SparseLinearPart};
use crate::rodas5p_matrix_free_fast::{CurrentWProjection, G3ProjectionOutcome};
use crate::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, ObservedIntegrationResult,
    OutputSchedule, adaptive_next_step_after_attempt,
};

/// Driver identifier for the `ARK4(3)6L[2]SA` IMEX-Rosenbrock integrator.
pub const IMEX_ARK43_6L2SA_DRIVER_ID: &str = "imex-ark43-6l2sa-v1";

/// Zero-allocation stiff linear operator interface for partitioned IMEX integration `y' = L(t) y + N(t, y)`.
pub trait ImexStiffLinear: Send + Sync {
    fn dimension(&self) -> usize;

    /// Compute `out = L(t) * y` in-place (zero heap allocs).
    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()>;

    /// Prepare shifted operator `D = I - shift * L(t)` (`shift = h * gamma`).
    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()>;

    /// Solve `(I - shift * L(t)) u = rhs` into `u` in-place (zero heap allocs).
    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()>;

    /// True when `L` is time-independent (`L(t) == L`), enabling exact 0-extra-matvec stage recovery.
    fn is_time_independent(&self) -> bool {
        true
    }
}

/// Sparse direct CSC LU backend for time-independent linear operators `L`.
///
/// Preallocates the shifted CSC pattern `I - shift * L` with guaranteed sorted diagonal
/// entries and builds the symbolic LU factorization once in [`Self::new`].
pub struct SparseDirectImexLinear {
    dimension: usize,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    diag_one: Vec<f64>,
    l_values: Vec<f64>,
    shifted_values: Vec<f64>,
    solver: SparseDirectSolver,
    prepared_shift_bits: Option<u64>,
}

impl SparseDirectImexLinear {
    /// Construct a preallocated sparse direct IMEX linear backend from `linear_part`.
    pub fn new(linear_part: &SparseLinearPart, lu_path: SparseLuPath) -> CoreResult<Self> {
        linear_part.validate()?;
        if linear_part.nrows != linear_part.ncols {
            return Err(CoreError::Dimension(
                "SparseDirectImexLinear requires a square sparse matrix".into(),
            ));
        }
        let n = linear_part.nrows;
        let est_nnz = linear_part.values.len().saturating_add(n);
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(est_nnz);
        let mut diag_one = Vec::with_capacity(est_nnz);
        let mut l_values = Vec::with_capacity(est_nnz);
        col_ptr.push(0);

        for col in 0..n {
            let start = linear_part.col_ptr[col];
            let end = linear_part.col_ptr[col + 1];
            let mut inserted_diag = false;
            for k in start..end {
                let row = linear_part.row_idx[k];
                let val = linear_part.values[k];
                if !inserted_diag && row >= col {
                    if row == col {
                        row_idx.push(col);
                        diag_one.push(1.0);
                        l_values.push(val);
                        inserted_diag = true;
                        continue;
                    } else {
                        row_idx.push(col);
                        diag_one.push(1.0);
                        l_values.push(0.0);
                        inserted_diag = true;
                    }
                }
                row_idx.push(row);
                diag_one.push(0.0);
                l_values.push(val);
            }
            if !inserted_diag {
                row_idx.push(col);
                diag_one.push(1.0);
                l_values.push(0.0);
            }
            col_ptr.push(row_idx.len());
        }

        let shifted_values = vec![0.0; row_idx.len()];
        let solver =
            SparseDirectSolver::try_new_symbolic_with_path(n, &col_ptr, &row_idx, lu_path)?;

        Ok(Self {
            dimension: n,
            col_ptr,
            row_idx,
            diag_one,
            l_values,
            shifted_values,
            solver,
            prepared_shift_bits: None,
        })
    }

    pub fn solver(&self) -> &SparseDirectSolver {
        &self.solver
    }
}

impl ImexStiffLinear for SparseDirectImexLinear {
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
                "SparseDirectImexLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SparseDirectImexLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        counters.linear_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        out.fill(0.0);
        for (col, &yj) in y.iter().enumerate() {
            for k in self.col_ptr[col]..self.col_ptr[col + 1] {
                let row = self.row_idx[k];
                out[row] += self.l_values[k] * yj;
            }
        }
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SparseDirectImexLinear::apply_l output contains NaN/Inf".into(),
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
            return Err(CoreError::InvalidInput(
                "SparseDirectImexLinear::prepare_shifted requires finite t and shift >= 0".into(),
            ));
        }
        let bits = shift.to_bits();
        if self.prepared_shift_bits == Some(bits) {
            return Ok(());
        }
        self.prepared_shift_bits = None;
        for ((sv, &d1), &lv) in self
            .shifted_values
            .iter_mut()
            .zip(&self.diag_one)
            .zip(&self.l_values)
        {
            *sv = d1 - shift * lv;
        }
        self.solver
            .refactorize(&self.col_ptr, &self.row_idx, &self.shifted_values, counters)?;
        self.prepared_shift_bits = Some(bits);
        Ok(())
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if self.prepared_shift_bits.is_none() {
            return Err(CoreError::LinearSolve(
                "SparseDirectImexLinear::solve_shifted_into called before prepare_shifted".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        self.solver.solve(rhs, u, counters)?;
        counters.linear_solves += 1;
        Ok(())
    }
}

/// Callback closure for `out = L(t) y`.
pub type ImexApplyLFn =
    Box<dyn FnMut(f64, &[f64], &mut [f64], &mut WorkCounters) -> CoreResult<()> + Send + Sync>;
/// Callback closure for preparing `(I - shift * L(t))`.
pub type ImexPrepareShiftedFn =
    Box<dyn FnMut(f64, f64, &mut WorkCounters) -> CoreResult<()> + Send + Sync>;
/// Callback closure for solving `(I - shift * L(t)) u = rhs` into `u`.
pub type ImexSolveShiftedFn =
    Box<dyn FnMut(&[f64], &mut [f64], f64, &mut WorkCounters) -> CoreResult<()> + Send + Sync>;

/// Custom zero-allocation callback backend for structured spectral/separable operators
/// (e.g., `SeparableStages` 2D/3D FFT & sphere FFT+tridiagonal).
pub struct CustomCallbackImexLinear {
    dimension: usize,
    time_independent: bool,
    apply_l_fn: ImexApplyLFn,
    prepare_shifted_fn: ImexPrepareShiftedFn,
    solve_shifted_fn: ImexSolveShiftedFn,
}

impl CustomCallbackImexLinear {
    pub fn new(
        dimension: usize,
        time_independent: bool,
        apply_l_fn: ImexApplyLFn,
        prepare_shifted_fn: ImexPrepareShiftedFn,
        solve_shifted_fn: ImexSolveShiftedFn,
    ) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "CustomCallbackImexLinear dimension must be positive".into(),
            ));
        }
        Ok(Self {
            dimension,
            time_independent,
            apply_l_fn,
            prepare_shifted_fn,
            solve_shifted_fn,
        })
    }
}

impl ImexStiffLinear for CustomCallbackImexLinear {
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
                "CustomCallbackImexLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "CustomCallbackImexLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        (self.apply_l_fn)(t, y, out, counters)?;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "CustomCallbackImexLinear::apply_l output contains NaN/Inf".into(),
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
            return Err(CoreError::InvalidInput(
                "CustomCallbackImexLinear::prepare_shifted requires finite t and shift >= 0".into(),
            ));
        }
        (self.prepare_shifted_fn)(t, shift, counters)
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
                "CustomCallbackImexLinear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "CustomCallbackImexLinear::solve_shifted_into RHS contains NaN/Inf".into(),
            ));
        }
        (self.solve_shifted_fn)(rhs, u, tol, counters)?;
        if !u.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "CustomCallbackImexLinear::solve_shifted_into output contains NaN/Inf".into(),
            ));
        }
        Ok(())
    }

    fn is_time_independent(&self) -> bool {
        self.time_independent
    }
}

/// Linear operator JVP callback `out = L(t) v`.
pub type LinearJvpFn = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
type LinearJvpRef<'a> = &'a (dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync);

struct ShiftedImexOp<'a> {
    dimension: usize,
    t: f64,
    shift: f64,
    apply_l: LinearJvpRef<'a>,
    token: u64,
}

impl LinearOperator for ShiftedImexOp<'_> {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.dimension || y.len() != self.dimension {
            return Err(CoreError::Dimension("ShiftedImexOp shape mismatch".into()));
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
        if x.len() != self.dimension || y.len() != self.dimension {
            return Err(CoreError::Dimension("ShiftedImexOp shape mismatch".into()));
        }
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

/// Experimental cross-prepare reuse for a caller-declared immutable linear
/// operator in fixed physical Euclidean coordinates. Default remains reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImexShiftReuseMode {
    Refresh,
    Transport,
    /// Retain only two columns; reject weak inherited space on first RHS.
    Adaptive,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct ImexShiftReuseStats {
    pub prepares: u64,
    pub rebase_calls: u64,
    pub transported_columns: u64,
    pub refreshed_columns: u64,
    pub retained_same_shift: u64,
    pub periodic_resets: u64,
    pub ratio_resets: u64,
    pub invalidations: u64,
    pub max_rank: usize,
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub weak_inherited_resets: u64,
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub strong_inherited_uses: u64,
}

fn is_zero_u64(x: &u64) -> bool {
    *x == 0
}

/// Matrix-free Krylov backend for `(I - shift * L(t)) u = rhs` using
/// `CurrentWProjection` (`cap = 8`) + `StagedGmresWorkspace::solve_column_tested_preverified_into`.
pub struct MatrixFreeKrylovImexLinear {
    dimension: usize,
    time_independent: bool,
    apply_l_fn: LinearJvpFn,
    staged: StagedGmresWorkspace,
    projection: CurrentWProjection,
    gmres_config: GmresConfig,
    min_projection_cosine: f64,
    max_basis_amplification: f64,
    first_cycle_columns: usize,
    prepared_t: f64,
    prepared_shift: f64,
    prepared_token: u64,
    prepared_ready: bool,
    shift_reuse: Option<ImexShiftReuseMode>,
    shift_reuse_stats: ImexShiftReuseStats,
    shift_reuse_age: u64,
    inherited_first_rhs: bool,
}

impl MatrixFreeKrylovImexLinear {
    pub fn new(
        dimension: usize,
        time_independent: bool,
        apply_l_fn: LinearJvpFn,
        gmres_config: GmresConfig,
    ) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "MatrixFreeKrylovImexLinear dimension must be positive".into(),
            ));
        }
        gmres_config.validate()?;
        let first_cycle_columns = 10.min(gmres_config.restart).max(1);
        let max_cols = gmres_config
            .restart
            .min(gmres_config.max_arnoldi)
            .min(dimension.max(1));
        let mut staged = StagedGmresWorkspace::default();
        staged.prepare(dimension, max_cols);
        Ok(Self {
            dimension,
            time_independent,
            apply_l_fn,
            staged,
            projection: CurrentWProjection::new(dimension, 8, 1.0),
            gmres_config,
            min_projection_cosine: 0.20,
            max_basis_amplification: 500.0,
            first_cycle_columns,
            prepared_t: 0.0,
            prepared_shift: 0.0,
            prepared_token: next_operator_token(),
            prepared_ready: false,
            shift_reuse: None,
            shift_reuse_stats: ImexShiftReuseStats::default(),
            shift_reuse_age: 0,
            inherited_first_rhs: false,
        })
    }

    /// Explicitly opt in to K1. Caller promises unchanged L and physical
    /// coordinates/metric within an epoch; invalidate before any such change.
    /// No preconditioner is used by this backend.
    pub fn with_fixed_operator_shift_reuse(mut self, mode: ImexShiftReuseMode) -> CoreResult<Self> {
        if !self.time_independent || self.dimension > 8192 {
            return Err(CoreError::InvalidInput(
                "K1 needs fixed L and n<=8192".into(),
            ));
        }
        self.shift_reuse = Some(mode);
        self.invalidate_shift_reuse();
        self.shift_reuse_stats = ImexShiftReuseStats::default();
        Ok(self)
    }

    /// Drop retained images, old shift authority and active projection.
    pub fn invalidate_shift_reuse(&mut self) {
        self.projection.reset();
        self.prepared_ready = false;
        self.shift_reuse_age = 0;
        self.inherited_first_rhs = false;
        self.shift_reuse_stats.invalidations += 1;
    }

    pub fn shift_reuse_stats(&self) -> ImexShiftReuseStats {
        self.shift_reuse_stats
    }
    pub fn shift_reuse_retained_bytes(&self) -> (usize, usize) {
        (self.projection.bytes(), self.staged.retained_bytes())
    }

    pub fn with_projection_guards(
        mut self,
        min_projection_cosine: f64,
        max_basis_amplification: f64,
    ) -> CoreResult<Self> {
        if !min_projection_cosine.is_finite() || !(0.0..=1.0).contains(&min_projection_cosine) {
            return Err(CoreError::InvalidInput(
                "min_projection_cosine must lie in [0.0, 1.0]".into(),
            ));
        }
        if !max_basis_amplification.is_finite() || max_basis_amplification < 1.0 {
            return Err(CoreError::InvalidInput(
                "max_basis_amplification must be finite and >= 1.0".into(),
            ));
        }
        self.min_projection_cosine = min_projection_cosine;
        self.max_basis_amplification = max_basis_amplification;
        Ok(self)
    }
}

impl ImexStiffLinear for MatrixFreeKrylovImexLinear {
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
                "MatrixFreeKrylovImexLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "MatrixFreeKrylovImexLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        counters.linear_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        (self.apply_l_fn)(t, y, out)?;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "MatrixFreeKrylovImexLinear::apply_l output contains NaN/Inf".into(),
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
        if !t.is_finite() || !shift.is_finite() || shift < 0. {
            if self.shift_reuse.is_some() {
                self.invalidate_shift_reuse();
            }
            return Err(CoreError::InvalidInput(
                "MatrixFreeKrylovImexLinear::prepare_shifted requires finite t and shift >= 0"
                    .into(),
            ));
        }
        let old_ready = self.prepared_ready;
        let old_shift = self.prepared_shift;
        self.prepared_ready = false;
        self.prepared_t = t;
        self.prepared_shift = shift;
        self.prepared_token = next_operator_token();
        if let Some(mode) = self.shift_reuse {
            self.shift_reuse_stats.prepares += 1;
            self.shift_reuse_age += 1;
            let age = self.shift_reuse_age;
            let retain = if mode == ImexShiftReuseMode::Adaptive {
                2
            } else {
                4
            };
            if !old_ready || shift == 0. || old_shift == 0. || self.projection.rank() == 0 {
                self.projection.reset();
            } else if age % 16 == 0 {
                self.projection.reset();
                self.shift_reuse_stats.periodic_resets += 1;
            } else if shift.to_bits() == old_shift.to_bits() {
                self.shift_reuse_stats.retained_same_shift +=
                    self.projection.retain_prefix(retain) as u64;
            } else {
                let ratio = shift / old_shift;
                if !ratio.is_finite() || !(0.25..=4.).contains(&ratio) {
                    self.projection.reset();
                    self.shift_reuse_stats.ratio_resets += 1;
                } else {
                    let op = ShiftedImexOp {
                        dimension: self.dimension,
                        t,
                        shift,
                        apply_l: &*self.apply_l_fn,
                        token: self.prepared_token,
                    };
                    let algebraic = mode != ImexShiftReuseMode::Refresh && age % 8 != 0;
                    self.shift_reuse_stats.rebase_calls += 1;
                    counters.recycle_cross_operator_refreshes += 1;
                    let kept = self.projection.rebase_shift(
                        &op,
                        if algebraic { Some(ratio) } else { None },
                        retain,
                        self.max_basis_amplification,
                        counters,
                    )?;
                    if algebraic {
                        self.shift_reuse_stats.transported_columns += kept as u64;
                    } else {
                        self.shift_reuse_stats.refreshed_columns += kept as u64;
                    }
                }
            }
        } else {
            self.projection.reset();
        }
        self.inherited_first_rhs =
            self.shift_reuse == Some(ImexShiftReuseMode::Adaptive) && self.projection.rank() > 0;
        self.prepared_ready = true;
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
                "MatrixFreeKrylovImexLinear::solve_shifted_into called before prepare_shifted"
                    .into(),
            ));
        }
        if rhs.len() != self.dimension || u.len() != self.dimension {
            return Err(CoreError::Dimension(
                "MatrixFreeKrylovImexLinear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "MatrixFreeKrylovImexLinear::solve_shifted_into RHS contains NaN/Inf".into(),
            ));
        }

        let op = ShiftedImexOp {
            dimension: self.dimension,
            t: self.prepared_t,
            shift: self.prepared_shift,
            apply_l: &*self.apply_l_fn,
            token: self.prepared_token,
        };

        let inherited = std::mem::take(&mut self.inherited_first_rhs);
        let outcome = if inherited {
            // Existing complement screen before the single live W application.
            let result = self
                .projection
                .project_physical_with_guard(&op, rhs, tol, 0.5, counters)?;
            let strong = match result {
                G3ProjectionOutcome::ExactExit { .. } => true,
                G3ProjectionOutcome::WarmStart { residual_norm } => {
                    residual_norm <= 0.5 * safe_l2(rhs)
                }
                _ => false,
            };
            if strong {
                self.shift_reuse_stats.strong_inherited_uses += 1;
                result
            } else {
                self.shift_reuse_stats.weak_inherited_resets += 1;
                self.projection.reset();
                G3ProjectionOutcome::Skipped
            }
        } else {
            self.projection.project_with_guard(
                &op,
                rhs,
                tol,
                self.min_projection_cosine,
                counters,
            )?
        };
        let initial_verified = match outcome {
            G3ProjectionOutcome::ExactExit { .. } => {
                counters.linear_solves += 1;
                u.copy_from_slice(self.projection.candidate());
                return Ok(());
            }
            G3ProjectionOutcome::WarmStart { residual_norm } => Some((
                self.projection.candidate(),
                self.projection.operator_output(),
                self.projection.residual(),
                residual_norm,
            )),
            G3ProjectionOutcome::Skipped | G3ProjectionOutcome::Rejected => None,
        };

        let stage_cfg = GmresConfig {
            atol: tol,
            rtol: 0.0,
            ..self.gmres_config
        };
        let report = self.staged.solve_column_tested_preverified_into(
            &op,
            rhs,
            None,
            initial_verified,
            &stage_cfg,
            self.first_cycle_columns,
            ResidualAccounting::ReuseConfirmed,
            u,
            counters,
            None,
        )?;
        if !(report.residual_norm.is_finite() && report.residual_norm <= tol) {
            return Err(CoreError::LinearSolve(format!(
                "MatrixFreeKrylovImexLinear: GMRES residual {:.3e} exceeds tolerance {:.3e}",
                report.residual_norm, tol
            )));
        }
        self.projection.insert_known_image_guarded(
            u,
            self.staged.last_operator_output(),
            self.max_basis_amplification,
            counters,
        );
        if self.shift_reuse.is_some() {
            self.shift_reuse_stats.max_rank =
                self.shift_reuse_stats.max_rank.max(self.projection.rank());
        }
        Ok(())
    }

    fn is_time_independent(&self) -> bool {
        self.time_independent
    }
}

/// Partitioned nonlinear callback specification `N(t, y)` for `y' = L(t) y + N(t, y)`.
#[derive(Clone)]
pub struct ImexSplitProblem {
    pub name: String,
    pub dimension: usize,
    pub autonomous: bool,
    pub nonlinear: NonlinearFn,
    pub nonlinear_jvp: Option<JvpFn>,
}

impl ImexSplitProblem {
    pub fn new(
        name: impl Into<String>,
        dimension: usize,
        autonomous: bool,
        nonlinear: NonlinearFn,
    ) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "ImexSplitProblem dimension must be positive".into(),
            ));
        }
        Ok(Self {
            name: name.into(),
            dimension,
            autonomous,
            nonlinear,
            nonlinear_jvp: None,
        })
    }

    pub fn with_nonlinear_jvp(mut self, jvp: JvpFn) -> Self {
        self.nonlinear_jvp = Some(jvp);
        self
    }

    pub fn eval_nonlinear_into(
        &self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() {
            return Err(CoreError::NonFinite(
                "IMEX nonlinear time must be finite".into(),
            ));
        }
        if y.len() != self.dimension || out.len() != self.dimension {
            return Err(CoreError::Dimension(
                "IMEX nonlinear state shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX nonlinear input contains NaN/Inf".into(),
            ));
        }
        counters.rhs_calls += 1;
        counters.rhs_evaluations += 1;
        (self.nonlinear)(t, y, out)?;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX nonlinear output contains NaN/Inf".into(),
            ));
        }
        Ok(())
    }

    pub fn eval_nonlinear_jvp_into(
        &self,
        t: f64,
        y: &[f64],
        v: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let jvp = self.nonlinear_jvp.as_ref().ok_or_else(|| {
            CoreError::InvalidInput("ImexSplitProblem has no nonlinear JVP".into())
        })?;
        if !t.is_finite() {
            return Err(CoreError::NonFinite(
                "IMEX nonlinear JVP time must be finite".into(),
            ));
        }
        if y.len() != self.dimension || v.len() != self.dimension || out.len() != self.dimension {
            return Err(CoreError::Dimension(
                "IMEX nonlinear JVP shape mismatch".into(),
            ));
        }
        if !y.iter().chain(v.iter()).all(|x| x.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX nonlinear JVP input contains NaN/Inf".into(),
            ));
        }
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        jvp(t, y, v, out)?;
        if !out.iter().all(|x| x.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX nonlinear JVP output contains NaN/Inf".into(),
            ));
        }
        Ok(())
    }
}

/// Configuration for [`ImexRosenbrockWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ImexRosenbrockConfig {
    pub linear_rtol_factor: f64,
    pub enable_ros_defect_sweep: bool,
}

impl Default for ImexRosenbrockConfig {
    fn default() -> Self {
        Self {
            linear_rtol_factor: 0.005,
            enable_ros_defect_sweep: false,
        }
    }
}

impl ImexRosenbrockConfig {
    pub fn validate(&self) -> CoreResult<()> {
        if !(self.linear_rtol_factor.is_finite()
            && self.linear_rtol_factor > 0.0
            && self.linear_rtol_factor < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "ImexRosenbrockConfig linear_rtol_factor must lie in (0, 1)".into(),
            ));
        }
        Ok(())
    }
}

/// Result returned by [`ImexRosenbrockWorkspace::integrate_observed`] and
/// [`ImexRosenbrockWorkspace::integrate_fixed_steps_observed`].
#[derive(Clone, Debug)]
pub struct ImexRosenbrockResult {
    pub observed: ObservedIntegrationResult,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub attempts: usize,
    pub critical_depth: usize,
    pub defect_sweeps_applied: u64,
    pub driver: &'static str,
}

fn safe_l2_diff(a: &[f64], b: &[f64]) -> f64 {
    let mut max_abs = 0.0_f64;
    for (&x, &y) in a.iter().zip(b) {
        let d = (x - y).abs();
        if !d.is_finite() {
            return f64::INFINITY;
        }
        if d > max_abs {
            max_abs = d;
        }
    }
    if max_abs == 0.0 {
        return 0.0;
    }
    let inv = 1.0 / max_abs;
    let mut sum_sq = 0.0_f64;
    for (&x, &y) in a.iter().zip(b) {
        let s = (x - y) * inv;
        sum_sq += s * s;
    }
    max_abs * sum_sq.sqrt()
}

struct ImexStageScratch {
    dimension: usize,
    h_ki: [Vec<f64>; 6],
    ke: [Vec<f64>; 6],
    ki_tmp: Vec<f64>,
    rhs_u: Vec<f64>,
    u_stage: Vec<f64>,
    y_stage: Vec<f64>,
    y_trial: Vec<f64>,
    err_buf: Vec<f64>,
    probe_v: Vec<f64>,
    dc_rhs: Vec<f64>,
    dc_delta: Vec<f64>,
    dc_jn_y0: Vec<f64>,
    dc_jn_u: Vec<f64>,
    last_attempt_sweeps: u64,
    defect_sweeps_applied: u64,
}

impl ImexStageScratch {
    fn new(dimension: usize) -> Self {
        let h_ki = std::array::from_fn(|_| vec![0.0; dimension]);
        let ke = std::array::from_fn(|_| vec![0.0; dimension]);
        let mut probe_v = vec![0.0; dimension];
        for (k, v) in probe_v.iter_mut().enumerate() {
            *v = (0.37 * (k as f64) + 0.11).cos();
        }
        Self {
            dimension,
            h_ki,
            ke,
            ki_tmp: vec![0.0; dimension],
            rhs_u: vec![0.0; dimension],
            u_stage: vec![0.0; dimension],
            y_stage: vec![0.0; dimension],
            y_trial: vec![0.0; dimension],
            err_buf: vec![0.0; dimension],
            probe_v,
            dc_rhs: vec![0.0; dimension],
            dc_delta: vec![0.0; dimension],
            dc_jn_y0: vec![0.0; dimension],
            dc_jn_u: vec![0.0; dimension],
            last_attempt_sweeps: 0,
            defect_sweeps_applied: 0,
        }
    }

    fn eval_dense_coeffs_into(
        &self,
        h: f64,
        d1: &mut [f64],
        d2: &mut [f64],
        d3: &mut [f64],
    ) -> CoreResult<()> {
        let n = self.dimension;
        if d1.len() != n || d2.len() != n || d3.len() != n {
            return Err(CoreError::Dimension(
                "IMEX dense coefficient buffer mismatch".into(),
            ));
        }
        let tab = &ARK4_3_6L2SA_TABLEAU;
        d1.fill(0.0);
        d2.fill(0.0);
        d3.fill(0.0);
        for i in 0..6 {
            let c1 = tab.dense_d1[i];
            let c2 = tab.dense_d2[i];
            let c3 = tab.dense_d3[i];
            let hki_i = &self.h_ki[i];
            let ke_i = &self.ke[i];
            for k in 0..n {
                let stage_k = hki_i[k] + h * ke_i[k];
                d1[k] += c1 * stage_k;
                d2[k] += c2 * stage_k;
                d3[k] += c3 * stage_k;
            }
        }
        Ok(())
    }

    fn eval_dense_into(
        &self,
        y_start: &[f64],
        theta: f64,
        h: f64,
        out: &mut [f64],
    ) -> CoreResult<()> {
        let n = self.dimension;
        if y_start.len() != n || out.len() != n {
            return Err(CoreError::Dimension(
                "IMEX dense output state shape mismatch".into(),
            ));
        }
        if !(theta.is_finite() && (0.0..=1.0).contains(&theta) && h.is_finite() && h >= 0.0) {
            return Err(CoreError::InvalidInput(
                "IMEX dense output requires finite theta in [0, 1] and h >= 0".into(),
            ));
        }
        let tab = &ARK4_3_6L2SA_TABLEAU;
        out.copy_from_slice(y_start);
        for i in 0..6 {
            let b_star =
                theta * (tab.dense_d1[i] + theta * (tab.dense_d2[i] + theta * tab.dense_d3[i]));
            let hki_i = &self.h_ki[i];
            let ke_i = &self.ke[i];
            for k in 0..n {
                out[k] += b_star * (hki_i[k] + h * ke_i[k]);
            }
        }
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX dense output produced NaN/Inf".into(),
            ));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
    fn attempt(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t: f64,
        y: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        config: &ImexRosenbrockConfig,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        let n = self.dimension;
        if problem.dimension != n || linear.dimension() != n {
            return Err(CoreError::Dimension(
                "ImexRosenbrockWorkspace dimension mismatch with problem or linear backend".into(),
            ));
        }
        if y.len() != n {
            return Err(CoreError::Dimension(
                "IMEX attempt input state length mismatch".into(),
            ));
        }
        if !(t.is_finite()
            && h.is_finite()
            && h > 0.0
            && atol.is_finite()
            && atol >= 0.0
            && rtol.is_finite()
            && rtol >= 0.0
            && (atol > 0.0 || rtol > 0.0))
        {
            return Err(CoreError::InvalidInput(
                "IMEX attempt requires finite t, h > 0, and valid atol/rtol".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX attempt input state contains NaN/Inf".into(),
            ));
        }
        config.validate()?;
        self.last_attempt_sweeps = 0;

        let tab = &ARK4_3_6L2SA_TABLEAU;
        let gamma = tab.gamma;
        let time_independent = linear.is_time_independent();

        // Stage 0 (explicit): k_{I,0} = L(t) y, k_{E,0} = N(t, y).
        linear.apply_l(t, y, &mut self.ki_tmp, counters)?;
        for k in 0..n {
            self.h_ki[0][k] = h * self.ki_tmp[k];
        }
        problem.eval_nonlinear_into(t, y, &mut self.ke[0], counters)?;

        let shift = h * gamma;
        let tol_factor = (config.linear_rtol_factor * rtol).clamp(1.0e-13, 1.0e-6);

        let apply_dc = if config.enable_ros_defect_sweep && problem.nonlinear_jvp.is_some() {
            linear.prepare_shifted(t, shift, counters)?;
            problem.eval_nonlinear_jvp_into(t, y, &self.probe_v, &mut self.dc_rhs, counters)?;
            for v in &mut self.dc_rhs {
                *v *= shift;
            }
            let probe_tol = tol_factor * safe_l2(&self.dc_rhs).max(atol);
            linear.solve_shifted_into(&self.dc_rhs, &mut self.dc_delta, probe_tol, counters)?;
            let report = estimate_pencil_contraction_from_vectors(&self.probe_v, &self.dc_delta)
                .map_err(|_| {
                    CoreError::LinearSolve("ROS-IMEX-DC pencil contraction estimate failed".into())
                })?;
            report.theta_hi > 0.25
        } else {
            false
        };

        if time_independent && !(config.enable_ros_defect_sweep && problem.nonlinear_jvp.is_some())
        {
            linear.prepare_shifted(t, shift, counters)?;
        }

        if apply_dc {
            // Exact compensated splitting: L_eff = L + J_N(t, y), N_eff(s, z) = N(s, z) - J_N(t, y) z
            // so L_eff z + N_eff(s, z) === L z + N(s, z) identically for every stage and dense output.
            problem.eval_nonlinear_jvp_into(t, y, y, &mut self.dc_jn_y0, counters)?;
            for k in 0..n {
                self.h_ki[0][k] += h * self.dc_jn_y0[k];
                self.ke[0][k] -= self.dc_jn_y0[k];
            }
        }

        let inv_gamma = 1.0 / gamma;
        let mut step_sweeps = 0_u64;

        // Implicit stages i = 1..6 (5 linear solves => critical_depth == 5).
        for i in 1..6 {
            let ti = t + tab.c[i] * h;
            if time_independent {
                for k in 0..n {
                    self.rhs_u[k] = gamma * self.h_ki[0][k];
                }
            } else {
                linear.prepare_shifted(ti, shift, counters)?;
                linear.apply_l(ti, y, &mut self.ki_tmp, counters)?;
                if apply_dc {
                    for k in 0..n {
                        self.rhs_u[k] = gamma * (h * (self.ki_tmp[k] + self.dc_jn_y0[k]));
                    }
                } else {
                    for k in 0..n {
                        self.rhs_u[k] = gamma * (h * self.ki_tmp[k]);
                    }
                }
            }

            for j in 0..i {
                let a_ij = tab.a_imp[i][j];
                let ae_ij = tab.a_exp[i][j];
                if a_ij != 0.0 || ae_ij != 0.0 {
                    let h_ae_ij = h * ae_ij;
                    let hki_j = &self.h_ki[j];
                    let ke_j = &self.ke[j];
                    for k in 0..n {
                        self.rhs_u[k] += a_ij * hki_j[k] + h_ae_ij * ke_j[k];
                    }
                }
            }

            let tol = tol_factor * safe_l2(&self.rhs_u).max(atol);
            linear.solve_shifted_into(&self.rhs_u, &mut self.u_stage, tol, counters)?;

            if apply_dc {
                let mut prev_diff = f64::INFINITY;
                let mut converged = false;
                for sweep in 0..48 {
                    problem.eval_nonlinear_jvp_into(
                        t,
                        y,
                        &self.u_stage,
                        &mut self.dc_jn_u,
                        counters,
                    )?;
                    for k in 0..n {
                        self.dc_rhs[k] = self.rhs_u[k] + shift * self.dc_jn_u[k];
                    }
                    let dc_tol = tol.min(tol_factor * safe_l2(&self.dc_rhs).max(atol));
                    linear.solve_shifted_into(
                        &self.dc_rhs,
                        &mut self.dc_delta,
                        dc_tol,
                        counters,
                    )?;
                    let diff = safe_l2_diff(&self.dc_delta, &self.u_stage);
                    if !diff.is_finite() {
                        return Err(CoreError::LinearSolve(
                            "ROS-IMEX compensated defect sweep produced non-finite update".into(),
                        ));
                    }
                    self.u_stage.copy_from_slice(&self.dc_delta);
                    step_sweeps += 1;
                    if diff <= tol * 0.5 || diff <= 32.0 * f64::EPSILON * safe_l2(&self.u_stage) {
                        converged = true;
                        break;
                    }
                    if sweep > 0 && diff >= 0.95 * prev_diff {
                        return Err(CoreError::LinearSolve(
                            "ROS-IMEX compensated defect sweep failed to contract".into(),
                        ));
                    }
                    prev_diff = diff;
                }
                if !converged {
                    return Err(CoreError::LinearSolve(
                        "ROS-IMEX compensated defect sweep did not converge".into(),
                    ));
                }
            }

            for k in 0..n {
                self.y_stage[k] = y[k] + self.u_stage[k];
            }

            if time_independent {
                // Exact zero-matvec recovery for both unsplit and compensated splitting:
                // for apply_dc, h_ki[0] + (u_next - rhs_u)/gamma = h*(L y_stage + jn_y0 + jn_u_prev).
                for k in 0..n {
                    self.h_ki[i][k] =
                        self.h_ki[0][k] + (self.u_stage[k] - self.rhs_u[k]) * inv_gamma;
                }
            } else {
                linear.apply_l(ti, &self.y_stage, &mut self.ki_tmp, counters)?;
                if apply_dc {
                    for k in 0..n {
                        self.h_ki[i][k] = h * (self.ki_tmp[k] + self.dc_jn_y0[k] + self.dc_jn_u[k]);
                    }
                } else {
                    for k in 0..n {
                        self.h_ki[i][k] = h * self.ki_tmp[k];
                    }
                }
            }

            problem.eval_nonlinear_into(ti, &self.y_stage, &mut self.ke[i], counters)?;
            if apply_dc {
                for k in 0..n {
                    self.ke[i][k] -= self.dc_jn_y0[k] + self.dc_jn_u[k];
                }
            }
        }

        // Main 4th-order update and 3rd-order embedded error estimate.
        self.y_trial.copy_from_slice(y);
        self.err_buf.fill(0.0);
        for i in 0..6 {
            let bi = tab.b[i];
            let diff_i = bi - tab.b_hat[i];
            let hki_i = &self.h_ki[i];
            let ke_i = &self.ke[i];
            for k in 0..n {
                let incr = hki_i[k] + h * ke_i[k];
                self.y_trial[k] += bi * incr;
                self.err_buf[k] += diff_i * incr;
            }
        }

        if !self.y_trial.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX-Rosenbrock step produced NaN/Inf".into(),
            ));
        }

        let mut sum = 0.0_f64;
        for k in 0..n {
            let scale = atol + rtol * y[k].abs().max(self.y_trial[k].abs());
            if !(scale.is_finite() && scale >= 0.0) {
                return Err(CoreError::InvalidInput(
                    "every output error scale must be finite and nonnegative".into(),
                ));
            }
            let z = scaled_error_component(self.err_buf[k], scale);
            sum += z * z;
        }
        let norm = (sum / n as f64).sqrt();
        self.last_attempt_sweeps = step_sweeps;
        Ok(if norm.is_finite() {
            norm
        } else {
            f64::INFINITY
        })
    }
}

/// Owned payload and capacity of a full accepted-step dense segment store.
/// Payload bytes exclude Vec headers, allocator overhead, and solver workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImexDenseStorageStats {
    pub segments: usize,
    pub dimension: usize,
    pub payload_len_bytes: usize,
    pub payload_capacity_bytes: usize,
    pub time_capacity: usize,
    pub state_capacity: usize,
    pub coefficient_capacity: usize,
}

/// Stored `ARK4(3)6L[2]SA` continuous cubic dense segments across accepted steps.
#[derive(Clone, Debug, PartialEq)]
pub struct ImexDenseSegments {
    n: usize,
    t: Vec<f64>,
    states: Vec<f64>,
    d1: Vec<f64>,
    d2: Vec<f64>,
    d3: Vec<f64>,
}

impl ImexDenseSegments {
    /// Allocate an empty segment store starting at `(t0, y0)`.
    pub fn new(t0: f64, y0: &[f64], capacity: usize) -> CoreResult<Self> {
        let n = y0.len();
        if n == 0 || !t0.is_finite() || !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::InvalidInput(
                "ImexDenseSegments requires non-empty finite initial state".into(),
            ));
        }
        let mut t = Vec::with_capacity(capacity.max(1) + 1);
        t.push(t0);
        let mut states = Vec::with_capacity((capacity.max(1) + 1) * n);
        states.extend_from_slice(y0);
        Ok(Self {
            n,
            t,
            states,
            d1: Vec::with_capacity(capacity.max(1) * n),
            d2: Vec::with_capacity(capacity.max(1) * n),
            d3: Vec::with_capacity(capacity.max(1) * n),
        })
    }

    /// Number of stored accepted step segments.
    pub fn len(&self) -> usize {
        self.t.len().saturating_sub(1)
    }

    /// True if no accepted step segments are stored.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// State dimension.
    pub fn dimension(&self) -> usize {
        self.n
    }

    /// Accepted step boundary times `t_0 .. t_m`.
    pub fn times(&self) -> &[f64] {
        &self.t
    }

    /// Inspect allocated full-history storage without cloning its contents.
    pub fn storage_stats(&self) -> ImexDenseStorageStats {
        ImexDenseStorageStats {
            segments: self.len(),
            dimension: self.n,
            payload_len_bytes: self.payload_len_bytes(),
            payload_capacity_bytes: self.payload_capacity_bytes(),
            time_capacity: self.t.capacity(),
            state_capacity: self.states.capacity(),
            coefficient_capacity: self.d1.capacity() + self.d2.capacity() + self.d3.capacity(),
        }
    }

    /// Bytes of initialized time, boundary-state, and coefficient payloads.
    /// Excludes Vec headers, allocator overhead, and solver workspace.
    pub fn payload_len_bytes(&self) -> usize {
        (self.t.len() + self.states.len() + self.d1.len() + self.d2.len() + self.d3.len())
            * size_of::<f64>()
    }

    /// Bytes reserved by the owned f64 buffers, including unused capacity.
    /// Excludes Vec headers, allocator overhead, and solver workspace.
    pub fn payload_capacity_bytes(&self) -> usize {
        (self.t.capacity()
            + self.states.capacity()
            + self.d1.capacity()
            + self.d2.capacity()
            + self.d3.capacity())
            * size_of::<f64>()
    }

    /// Stored state at boundary `k <= len()`.
    pub fn state(&self, k: usize) -> &[f64] {
        &self.states[k * self.n..(k + 1) * self.n]
    }

    fn push_from_scratch(
        &mut self,
        t_new: f64,
        y_new: &[f64],
        scratch: &ImexStageScratch,
        h: f64,
    ) -> CoreResult<()> {
        let n = self.n;
        let offset = self.len() * n;
        self.d1.resize(offset + n, 0.0);
        self.d2.resize(offset + n, 0.0);
        self.d3.resize(offset + n, 0.0);
        scratch.eval_dense_coeffs_into(
            h,
            &mut self.d1[offset..offset + n],
            &mut self.d2[offset..offset + n],
            &mut self.d3[offset..offset + n],
        )?;
        self.t.push(t_new);
        self.states.extend_from_slice(y_new);
        Ok(())
    }

    /// Evaluate the 3rd-order `ARK4(3)6L[2]SA` continuous extension at `t` into `out`.
    pub fn evaluate_into(&self, t: f64, out: &mut [f64]) -> CoreResult<()> {
        if out.len() != self.n {
            return Err(CoreError::Dimension(
                "IMEX dense output buffer shape mismatch".into(),
            ));
        }
        let first = self.t[0];
        let last = self.t[self.t.len() - 1];
        if !(t.is_finite() && t >= first && t <= last) {
            return Err(CoreError::InvalidInput(
                "IMEX dense output queried outside integrated span".into(),
            ));
        }
        if t == first {
            out.copy_from_slice(self.state(0));
            return Ok(());
        }
        let k = self.t[1..].partition_point(|&end| end < t);
        let t_old = self.t[k];
        let t_new = self.t[k + 1];
        if t == t_new {
            out.copy_from_slice(self.state(k + 1));
            return Ok(());
        }
        let theta = (t - t_old) / (t_new - t_old);
        if theta == 0.0 {
            out.copy_from_slice(self.state(k));
            return Ok(());
        }
        let n = self.n;
        let y_old = self.state(k);
        let off = k * n;
        let d1 = &self.d1[off..off + n];
        let d2 = &self.d2[off..off + n];
        let d3 = &self.d3[off..off + n];
        for c in 0..n {
            out[c] = y_old[c] + theta * (d1[c] + theta * (d2[c] + theta * d3[c]));
        }
        if out.iter().all(|v| v.is_finite()) {
            Ok(())
        } else {
            Err(CoreError::NonFinite(
                "IMEX dense output evaluation produced NaN/Inf".into(),
            ))
        }
    }
}

/// Capacity and work of the opt-in requested-only dense sampler.
///
/// Byte counts describe owned `f64` buffers and row metadata, not process RSS,
/// allocator headers, the shared solver workspace, or its endpoint clock.
/// Observation capacity is measured before truncating an incomplete prefix.
/// The coefficient scratch is temporary and is released before return.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ImexDenseSamplingStats {
    pub requested_samples: usize,
    pub emitted_samples: usize,
    pub accepted_intervals: usize,
    pub coefficient_builds: usize,
    pub retained_segments: usize,
    pub retained_payload_bytes: usize,
    pub observation_capacity_bytes: usize,
    pub row_metadata_capacity_bytes: usize,
    pub coefficient_scratch_capacity_bytes: usize,
    pub peak_pending_samples: usize,
}

// Requested rows are allocated once. Preparation may write uncommitted rows,
// but only commit() advances the visible prefix. No accepted-step history is
// retained, and rejected attempts never reach this sampler.
struct ImexDenseSamples<'a> {
    schedule: &'a OutputSchedule,
    n: usize,
    times: Vec<f64>,
    states: Vec<Vec<f64>>,
    d1: Vec<f64>,
    d2: Vec<f64>,
    d3: Vec<f64>,
    next_index: usize,
    prepared_end: usize,
    accepted_intervals: usize,
    coefficient_builds: usize,
    peak_pending_samples: usize,
}

impl<'a> ImexDenseSamples<'a> {
    fn new(schedule: &'a OutputSchedule, y0: &[f64]) -> CoreResult<Self> {
        let n = y0.len();
        let q = schedule.times().len();
        if n == 0 || y0.iter().any(|v| !v.is_finite()) {
            return Err(CoreError::InvalidInput(
                "IMEX dense sampler requires a nonempty finite initial state".into(),
            ));
        }
        n.checked_mul(q)
            .and_then(|size| size.checked_mul(size_of::<f64>()))
            .filter(|&bytes| bytes <= isize::MAX as usize)
            .ok_or_else(|| CoreError::InvalidInput("IMEX dense sample shape overflow".into()))?;
        let mut times = Vec::with_capacity(q);
        times.push(schedule.times()[0]);
        let mut states: Vec<Vec<f64>> = (0..q).map(|_| vec![0.0; n]).collect();
        states[0].copy_from_slice(y0);
        Ok(Self {
            schedule,
            n,
            times,
            states,
            d1: vec![0.0; n],
            d2: vec![0.0; n],
            d3: vec![0.0; n],
            next_index: 1,
            prepared_end: 1,
            accepted_intervals: 0,
            coefficient_builds: 0,
            peak_pending_samples: 0,
        })
    }

    fn prepare(
        &mut self,
        t_old: f64,
        t_new: f64,
        y_old: &[f64],
        y_new: &[f64],
        scratch: &ImexStageScratch,
        h: f64,
    ) -> CoreResult<()> {
        self.prepared_end = self.next_index;
        if y_old.len() != self.n || y_new.len() != self.n {
            return Err(CoreError::Dimension(
                "IMEX sampled dense state shape mismatch".into(),
            ));
        }
        if !(t_old.is_finite() && t_new.is_finite() && t_new > t_old) {
            return Err(CoreError::InvalidInput(
                "IMEX sampled dense interval must increase".into(),
            ));
        }
        let Some(&next) = self.schedule.times().get(self.next_index) else {
            return Ok(());
        };
        if next <= t_old {
            return Err(CoreError::InvalidInput(
                "IMEX dense sample was skipped".into(),
            ));
        }
        if next > t_new {
            return Ok(());
        }
        // Match the full-store coefficient formation and evaluation order
        // exactly. The stage-by-stage eval_dense_into uses different rounding.
        if next < t_new {
            scratch.eval_dense_coeffs_into(h, &mut self.d1, &mut self.d2, &mut self.d3)?;
            self.coefficient_builds += 1;
        }
        let mut end = self.next_index;
        while let Some(&requested) = self.schedule.times().get(end) {
            if requested > t_new {
                break;
            }
            let row = &mut self.states[end];
            if requested == t_new {
                row.copy_from_slice(y_new);
            } else {
                let theta = (requested - t_old) / (t_new - t_old);
                if !(theta.is_finite() && theta >= 0.0 && theta <= 1.0) {
                    return Err(CoreError::InvalidInput(
                        "IMEX dense sample outside interval".into(),
                    ));
                }
                if theta == 0.0 {
                    row.copy_from_slice(y_old);
                } else {
                    for c in 0..self.n {
                        row[c] = y_old[c]
                            + theta * (self.d1[c] + theta * (self.d2[c] + theta * self.d3[c]));
                    }
                }
            }
            if row.iter().any(|v| !v.is_finite()) {
                return Err(CoreError::NonFinite(
                    "IMEX sampled dense output produced NaN/Inf".into(),
                ));
            }
            end += 1;
        }
        self.prepared_end = end;
        self.peak_pending_samples = self.peak_pending_samples.max(end - self.next_index);
        Ok(())
    }

    fn commit(&mut self) {
        self.times
            .extend_from_slice(&self.schedule.times()[self.next_index..self.prepared_end]);
        self.next_index = self.prepared_end;
        self.accepted_intervals += 1;
    }

    fn finish(mut self) -> (Vec<f64>, Vec<Vec<f64>>, ImexDenseSamplingStats) {
        let stats = ImexDenseSamplingStats {
            requested_samples: self.schedule.times().len(),
            emitted_samples: self.next_index,
            accepted_intervals: self.accepted_intervals,
            coefficient_builds: self.coefficient_builds,
            retained_segments: 0,
            retained_payload_bytes: self.next_index * (self.n + 1) * size_of::<f64>(),
            observation_capacity_bytes: (self.times.capacity()
                + self.states.iter().map(Vec::capacity).sum::<usize>())
                * size_of::<f64>(),
            row_metadata_capacity_bytes: self.states.capacity() * size_of::<Vec<f64>>(),
            coefficient_scratch_capacity_bytes: (self.d1.capacity()
                + self.d2.capacity()
                + self.d3.capacity())
                * size_of::<f64>(),
            peak_pending_samples: self.peak_pending_samples,
        };
        self.states.truncate(self.next_index);
        (self.times, self.states, stats)
    }
}

/// Preallocated zero-allocation workspace for `ARK4(3)6L[2]SA` partitioned IMEX integration.
pub struct ImexRosenbrockWorkspace {
    dimension: usize,
    scratch: ImexStageScratch,
    y_cur: Vec<f64>,
    y_prev: Vec<f64>,
    dense_tmp: Vec<f64>,
}

fn failure_kind(error: &CoreError) -> Option<AdaptiveFailureKind> {
    match error {
        CoreError::LinearSolve(_) => Some(AdaptiveFailureKind::LinearSolve),
        CoreError::NonlinearSolve(_) => Some(AdaptiveFailureKind::NonlinearSolve),
        CoreError::NonFinite(_) => Some(AdaptiveFailureKind::NonFinite),
        _ => None,
    }
}

impl ImexRosenbrockWorkspace {
    /// Preallocate all flat stage, residual, and probe buffers for `dimension`.
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "ImexRosenbrockWorkspace dimension must be positive".into(),
            ));
        }
        Ok(Self {
            dimension,
            scratch: ImexStageScratch::new(dimension),
            y_cur: vec![0.0; dimension],
            y_prev: vec![0.0; dimension],
            dense_tmp: vec![0.0; dimension],
        })
    }

    pub fn dimension(&self) -> usize {
        self.dimension
    }

    /// Candidate state `y_trial` computed by the most recent [`Self::attempt`].
    pub fn y_new(&self) -> &[f64] {
        &self.scratch.y_trial
    }

    /// Cumulative `ROS-IMEX-DC` defect sweeps applied across calls on this workspace.
    pub fn defect_sweeps_applied(&self) -> u64 {
        self.scratch.defect_sweeps_applied
    }

    /// Continuous 3rd-order stiffly-bounded dense output helper evaluated at `theta in [0, 1]`
    /// using `ARK4_3_6L2SA_TABLEAU.dense_d1/d2/d3`. Zero heap allocations.
    pub fn eval_dense_into(
        &self,
        y_start: &[f64],
        theta: f64,
        h: f64,
        out: &mut [f64],
    ) -> CoreResult<()> {
        self.scratch.eval_dense_into(y_start, theta, h, out)
    }

    /// Execute one increment-form `ARK4(3)6L[2]SA` trial step from `(t, y)` with step size `h`.
    ///
    /// Performs zero heap allocations and never mutates `y`. All operator and nonlinear
    /// work is charged into `counters` even if the step is rejected or returns an error.
    #[allow(clippy::too_many_arguments)]
    pub fn attempt(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t: f64,
        y: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        config: &ImexRosenbrockConfig,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        self.scratch
            .attempt(problem, linear, t, y, h, atol, rtol, config, counters)
    }

    /// Adaptive integration over `t_span` with `OutputSchedule` observation.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        output: &OutputSchedule,
        config: &ImexRosenbrockConfig,
    ) -> CoreResult<ImexRosenbrockResult> {
        self.integrate_observed_inner(
            problem, linear, t_span, y0, adaptive, output, config, None, None,
        )
    }

    /// Adaptive integration recording cubic dense-output segments for every accepted step.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_dense_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        output: &OutputSchedule,
        config: &ImexRosenbrockConfig,
    ) -> CoreResult<(ImexRosenbrockResult, ImexDenseSegments)> {
        let mut segments = ImexDenseSegments::new(t_span.0, y0, 16)?;
        let res = self.integrate_observed_inner(
            problem,
            linear,
            t_span,
            y0,
            adaptive,
            output,
            config,
            Some(&mut segments),
            None,
        )?;
        Ok((res, segments))
    }

    /// Adaptive integration sampling the existing cubic extension only at requested times.
    ///
    /// This opt-in path uses the same accepted mesh and coefficients as
    /// `integrate_dense_observed` with an endpoint-only schedule. Interior
    /// requests do not clip steps, alter error control, or add model calls.
    /// It retains O(q*n) requested values and O(n) temporary coefficients,
    /// instead of O(m*n) dense segments for m accepted steps. Arbitrary later
    /// queries are unavailable; use `integrate_dense_observed` for that contract.
    ///
    /// Each accepted interval prepares all due rows before publishing them.
    /// On an incomplete integration, only the accepted requested prefix is
    /// returned. A failed interpolation returns an error, never a partial row.
    /// This changes storage and observation cost, not interpolation accuracy.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_dense_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        output: &OutputSchedule,
        config: &ImexRosenbrockConfig,
    ) -> CoreResult<(ImexRosenbrockResult, ImexDenseSamplingStats)> {
        output.validate_span(t_span.0, t_span.1)?;
        let mut samples = ImexDenseSamples::new(output, y0)?;
        let endpoints = OutputSchedule::new(if t_span.0 == t_span.1 {
            vec![t_span.0]
        } else {
            vec![t_span.0, t_span.1]
        })?;
        let mut result = self.integrate_observed_inner(
            problem,
            linear,
            t_span,
            y0,
            adaptive,
            &endpoints,
            config,
            None,
            Some(&mut samples),
        )?;
        let (times, states, stats) = samples.finish();
        if result.observed.success && stats.emitted_samples != stats.requested_samples {
            return Err(CoreError::InvalidInput(
                "IMEX dense sampler did not fill requested schedule".into(),
            ));
        }
        result.observed.t = times;
        result.observed.y = states;
        result.observed.output_clipped_steps = 0;
        Ok((result, stats))
    }

    #[allow(clippy::too_many_arguments)]
    fn integrate_observed_inner(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        output: &OutputSchedule,
        config: &ImexRosenbrockConfig,
        mut dense: Option<&mut ImexDenseSegments>,
        mut samples: Option<&mut ImexDenseSamples<'_>>,
    ) -> CoreResult<ImexRosenbrockResult> {
        adaptive.validate()?;
        config.validate()?;
        output.validate_span(t_span.0, t_span.1)?;
        let (mut t, tf) = t_span;
        if tf < t
            || y0.len() != self.dimension
            || problem.dimension != self.dimension
            || linear.dimension() != self.dimension
        {
            return Err(CoreError::InvalidInput(
                "invalid IMEX-Rosenbrock integration input".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX-Rosenbrock initial state contains NaN/Inf".into(),
            ));
        }

        self.y_cur.copy_from_slice(y0);
        let mut h = adaptive.initial_step.min(crate::output::step_to(t, tf)?);
        let mut controller = AdaptiveControllerState::default();
        let mut counters = WorkCounters::default();
        let mut collector =
            OutputCollector::new(output, t_span, y0)?.with_max_step(adaptive.step_cap());
        let mut attempts = 0_usize;
        let mut accepted_steps = 0_usize;
        let mut rejected_steps = 0_usize;
        let mut fatal_callback = false;
        let sweeps_before = self.scratch.defect_sweeps_applied;

        while t < tf && attempts < adaptive.max_attempts {
            let Some(next_h) =
                crate::output::adaptive_end_step(t, h, tf, adaptive.step_cap(), &controller)?
            else {
                break;
            };
            h = next_h;
            if (crate::output::below_min_step(t, h, adaptive.min_step) && t + h < tf) || t + h == t
            {
                break;
            }
            let (trial_h, clipped) = collector.limit_step(t, h, tf)?;
            attempts += 1;

            let outcome = self.scratch.attempt(
                problem,
                linear,
                t,
                &self.y_cur,
                trial_h,
                adaptive.atol,
                adaptive.rtol,
                config,
                &mut counters,
            );

            let (error, failure) = match outcome {
                Ok(error) if error <= 1.0 => (error, None),
                Ok(error) => (error, Some(AdaptiveFailureKind::LocalError)),
                Err(CoreError::FatalCallback(_)) => {
                    fatal_callback = true;
                    (f64::INFINITY, Some(AdaptiveFailureKind::NonFinite))
                }
                Err(error) => match failure_kind(&error) {
                    Some(kind) => (f64::INFINITY, Some(kind)),
                    None => return Err(error),
                },
            };

            match failure {
                None => {
                    if let Some(sampler) = samples.as_deref_mut() {
                        sampler.prepare(
                            t,
                            t + trial_h,
                            &self.y_cur,
                            &self.scratch.y_trial,
                            &self.scratch,
                            trial_h,
                        )?;
                    }
                    counters.accepted_steps += 1;
                    accepted_steps += 1;
                    self.scratch.defect_sweeps_applied += self.scratch.last_attempt_sweeps;
                    t += trial_h;
                    self.y_cur.copy_from_slice(&self.scratch.y_trial);
                    if let Some(segs) = dense.as_deref_mut() {
                        segs.push_from_scratch(t, &self.y_cur, &self.scratch, trial_h)?;
                    }
                    collector.accept(t, &self.y_cur, clipped)?;
                    if let Some(sampler) = samples.as_deref_mut() {
                        sampler.commit();
                    }
                }
                Some(kind) => {
                    counters.rejected_steps += 1;
                    rejected_steps += 1;
                    match kind {
                        AdaptiveFailureKind::LocalError => counters.local_error_failures += 1,
                        AdaptiveFailureKind::LinearSolve => counters.linear_solve_failures += 1,
                        AdaptiveFailureKind::NonlinearSolve => {
                            counters.nonlinear_solve_failures += 1
                        }
                        AdaptiveFailureKind::NonFinite => counters.nonfinite_step_failures += 1,
                    }
                }
            }

            if fatal_callback {
                break;
            }
            h = adaptive_next_step_after_attempt(
                &mut controller,
                adaptive,
                h,
                trial_h,
                error,
                4,
                failure.is_none(),
                clipped,
            )?;
        }

        let success = t >= tf;
        let (times, states, output_clipped_steps) = if success {
            collector.finish()?
        } else {
            collector.finish_partial()
        };

        Ok(ImexRosenbrockResult {
            observed: ObservedIntegrationResult {
                t: times,
                y: states,
                success,
                message: if success {
                    "success".into()
                } else if fatal_callback {
                    "fatal callback; accepted prefix retained".into()
                } else {
                    "maximum step count or minimum step reached".into()
                },
                counters,
                internal_steps: accepted_steps,
                output_clipped_steps,
            },
            accepted_steps,
            rejected_steps,
            attempts,
            critical_depth: ARK4_3_6L2SA_TABLEAU.critical_depth,
            defect_sweeps_applied: self.scratch.defect_sweeps_applied - sweeps_before,
            driver: IMEX_ARK43_6L2SA_DRIVER_ID,
        })
    }

    /// Zero-allocation adaptive endpoint solve writing the final accepted state into `y_out`.
    /// Returns `(attempts, accepted_steps, rejected_steps, success)`.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_endpoints_into(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &ImexRosenbrockConfig,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<(usize, usize, usize, bool)> {
        adaptive.validate()?;
        config.validate()?;
        let (mut t, tf) = t_span;
        if tf < t
            || y0.len() != self.dimension
            || y_out.len() != self.dimension
            || problem.dimension != self.dimension
            || linear.dimension() != self.dimension
        {
            return Err(CoreError::InvalidInput(
                "invalid IMEX-Rosenbrock endpoint integration input".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX-Rosenbrock initial state contains NaN/Inf".into(),
            ));
        }

        self.y_cur.copy_from_slice(y0);
        let mut h = adaptive.initial_step.min(crate::output::step_to(t, tf)?);
        let mut controller = AdaptiveControllerState::default();
        let mut attempts = 0_usize;
        let mut accepted_steps = 0_usize;
        let mut rejected_steps = 0_usize;
        let mut fatal_callback = false;

        while t < tf && attempts < adaptive.max_attempts {
            let Some(next_h) =
                crate::output::adaptive_end_step(t, h, tf, adaptive.step_cap(), &controller)?
            else {
                break;
            };
            h = next_h;
            if (crate::output::below_min_step(t, h, adaptive.min_step) && t + h < tf) || t + h == t
            {
                break;
            }
            let trial_h = crate::output::end_step_capped(t, h, tf, adaptive.step_cap())?;
            attempts += 1;

            let outcome = self.scratch.attempt(
                problem,
                linear,
                t,
                &self.y_cur,
                trial_h,
                adaptive.atol,
                adaptive.rtol,
                config,
                counters,
            );

            let (error, failure) = match outcome {
                Ok(error) if error <= 1.0 => (error, None),
                Ok(error) => (error, Some(AdaptiveFailureKind::LocalError)),
                Err(CoreError::FatalCallback(_)) => {
                    fatal_callback = true;
                    (f64::INFINITY, Some(AdaptiveFailureKind::NonFinite))
                }
                Err(error) => match failure_kind(&error) {
                    Some(kind) => (f64::INFINITY, Some(kind)),
                    None => return Err(error),
                },
            };

            match failure {
                None => {
                    counters.accepted_steps += 1;
                    accepted_steps += 1;
                    self.scratch.defect_sweeps_applied += self.scratch.last_attempt_sweeps;
                    t += trial_h;
                    self.y_cur.copy_from_slice(&self.scratch.y_trial);
                }
                Some(kind) => {
                    counters.rejected_steps += 1;
                    rejected_steps += 1;
                    match kind {
                        AdaptiveFailureKind::LocalError => counters.local_error_failures += 1,
                        AdaptiveFailureKind::LinearSolve => counters.linear_solve_failures += 1,
                        AdaptiveFailureKind::NonlinearSolve => {
                            counters.nonlinear_solve_failures += 1
                        }
                        AdaptiveFailureKind::NonFinite => counters.nonfinite_step_failures += 1,
                    }
                }
            }

            if fatal_callback {
                break;
            }
            h = adaptive_next_step_after_attempt(
                &mut controller,
                adaptive,
                h,
                trial_h,
                error,
                4,
                failure.is_none(),
                false,
            )?;
        }

        y_out.copy_from_slice(&self.y_cur);
        Ok((attempts, accepted_steps, rejected_steps, t >= tf))
    }

    /// Fixed-step integration over `t_span` with `n_steps` uniform steps and `OutputSchedule`
    /// observation (supporting both `Endpoints` and `Uniform` schedules).
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
        output: &OutputSchedule,
        config: &ImexRosenbrockConfig,
    ) -> CoreResult<ImexRosenbrockResult> {
        config.validate()?;
        output.validate_span(t_span.0, t_span.1)?;
        let (t0, tf) = t_span;
        if n_steps == 0
            || !t0.is_finite()
            || !tf.is_finite()
            || tf <= t0
            || y0.len() != self.dimension
            || problem.dimension != self.dimension
            || linear.dimension() != self.dimension
        {
            return Err(CoreError::InvalidInput(
                "invalid IMEX-Rosenbrock fixed-step integration input".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX-Rosenbrock initial state contains NaN/Inf".into(),
            ));
        }

        self.y_cur.copy_from_slice(y0);
        let mut t = t0;
        let mut counters = WorkCounters::default();
        let mut collector = OutputCollector::new(output, t_span, y0)?;
        let sweeps_before = self.scratch.defect_sweeps_applied;

        for step in 0..n_steps {
            let t_next = if step + 1 == n_steps {
                tf
            } else {
                t0 + ((step + 1) as f64) * (tf - t0) / (n_steps as f64)
            };
            let step_h = crate::output::step_to(t, t_next)?;
            let _ = self.scratch.attempt(
                problem,
                linear,
                t,
                &self.y_cur,
                step_h,
                1.0e-12,
                1.0e-12,
                config,
                &mut counters,
            )?;
            self.y_prev.copy_from_slice(&self.y_cur);
            self.y_cur.copy_from_slice(&self.scratch.y_trial);
            counters.accepted_steps += 1;
            self.scratch.defect_sweeps_applied += self.scratch.last_attempt_sweeps;
            let (scratch, dense_tmp, y_prev, y_cur) = (
                &self.scratch,
                &mut self.dense_tmp,
                &self.y_prev,
                &self.y_cur,
            );
            collector.accept_dense_interval(t, t_next, y_cur, |theta| {
                scratch.eval_dense_into(y_prev, theta, step_h, dense_tmp)?;
                Ok(dense_tmp.clone())
            })?;
            t = t_next;
        }

        let (times, states, output_clipped_steps) = collector.finish()?;
        Ok(ImexRosenbrockResult {
            observed: ObservedIntegrationResult {
                t: times,
                y: states,
                success: true,
                message: "success".into(),
                counters,
                internal_steps: n_steps,
                output_clipped_steps,
            },
            accepted_steps: n_steps,
            rejected_steps: 0,
            attempts: n_steps,
            critical_depth: ARK4_3_6L2SA_TABLEAU.critical_depth,
            defect_sweeps_applied: self.scratch.defect_sweeps_applied - sweeps_before,
            driver: IMEX_ARK43_6L2SA_DRIVER_ID,
        })
    }

    /// Zero-allocation fixed-step integration writing the final state into `y_out`.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_endpoints_into(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
        config: &ImexRosenbrockConfig,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        config.validate()?;
        let (t0, tf) = t_span;
        if n_steps == 0
            || !t0.is_finite()
            || !tf.is_finite()
            || tf <= t0
            || y0.len() != self.dimension
            || y_out.len() != self.dimension
            || problem.dimension != self.dimension
            || linear.dimension() != self.dimension
        {
            return Err(CoreError::InvalidInput(
                "invalid IMEX-Rosenbrock fixed-step endpoint input".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "IMEX-Rosenbrock initial state contains NaN/Inf".into(),
            ));
        }

        self.y_cur.copy_from_slice(y0);
        let mut t = t0;
        for step in 0..n_steps {
            let t_next = if step + 1 == n_steps {
                tf
            } else {
                t0 + ((step + 1) as f64) * (tf - t0) / (n_steps as f64)
            };
            let step_h = crate::output::step_to(t, t_next)?;
            let _ = self.scratch.attempt(
                problem,
                linear,
                t,
                &self.y_cur,
                step_h,
                1.0e-12,
                1.0e-12,
                config,
                counters,
            )?;
            self.y_cur.copy_from_slice(&self.scratch.y_trial);
            counters.accepted_steps += 1;
            self.scratch.defect_sweeps_applied += self.scratch.last_attempt_sweeps;
            t = t_next;
        }
        y_out.copy_from_slice(&self.y_cur);
        Ok(())
    }
}

#[cfg(test)]
mod sampled_dense_tests {
    use super::*;

    #[test]
    fn failed_dense_preparation_does_not_publish_earlier_rows() {
        let output = OutputSchedule::new(vec![0.0, 0.5, 1.0]).unwrap();
        let mut samples = ImexDenseSamples::new(&output, &[1.0]).unwrap();
        let scratch = ImexStageScratch::new(1);
        // The interior row is valid, but the final row fails the finite check.
        assert!(
            samples
                .prepare(0.0, 1.0, &[1.0], &[f64::NAN], &scratch, 1.0)
                .is_err()
        );
        assert_eq!(samples.times, vec![0.0]);
        assert_eq!(samples.next_index, 1);
        assert_eq!(samples.prepared_end, 1);
        let (times, states, stats) = samples.finish();
        assert_eq!(times, vec![0.0]);
        assert_eq!(states, vec![vec![1.0]]);
        assert_eq!(stats.emitted_samples, 1);
        assert_eq!(stats.accepted_intervals, 0);
    }
}
