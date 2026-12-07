//! Per-stage GMRES and shared-basis Krylov stage clients (loop node V06).
//!
//! [`KrylovStageClient`] solves the stage systems `W x = b`,
//! `W = I/(h gamma) - J`, of
//! [`crate::integrate_rodas5p_fast_client_observed_with_atol`] with the
//! problem's JVP only. It has two modes with one stopping test:
//!
//! * per stage ([`KrylovStageClient::per_stage`]): every solve builds its
//!   own Krylov space with restarted GMRES;
//! * shared basis ([`KrylovStageClient::shared_basis`]): the eight solves of
//!   one attempt extend one basis through
//!   [`rodas5p_krylov::shared_basis::SharedBasis`], as the opt-in hook of
//!   the protected matrix-free driver does (`rodas5p_matrix_free_fast.rs`,
//!   `attempt_inner`); a solve the kernel does not finish falls back to the
//!   per-stage GMRES from a zero start.
//!
//! # Stopping test
//!
//! [`StageStoppingRule`] is the test of the protected matrix-free driver,
//! which solves the scaled system `(I - h gamma J) x = h gamma b` and
//! accepts an iterate when the 2-norm of its true residual is at most
//! `max(gamma atol, rtol ||h gamma b||)` (`rodas5p_matrix_free_fast.rs`,
//! `linear_atol` and `GmresConfig`; `rodas5p-krylov` `gmres_into.rs`, the
//! true residual at the top of every restart pass; `common.rs`,
//! `residual_threshold`). Divided by `h gamma` it reads
//! `||b - W x|| <= max(atol gamma / (h gamma), rtol ||b||)`, the form used
//! here. Both modes accept an iterate only on a true residual formed with
//! one fresh JVP (or on the right-hand side itself for the zero iterate);
//! that JVP is charged like every other.
//!
//! The protected kernel tests the residual once per restart pass. The
//! per-stage mode can do the same ([`PerStageGmresOptions::shipped_cadence`])
//! or leave a pass as soon as the projected residual of the Arnoldi relation
//! meets the threshold ([`PerStageGmresOptions::baseline`]); the shared
//! kernel always tests after every new basis vector.
//!
//! # Counters
//!
//! The driver charges `jacobian_builds` and `linear_solves`. The client
//! charges every JVP through [`rodas5p_core::apply_counted`] (Krylov
//! vectors and stopping-test residuals in the `Krylov` category, the final
//! residual of the shipped cadence in `Diagnostic`), `linear_iterations`
//! per Krylov vector, `preconditioner_apps` per Jacobi application and the
//! orthogonalization counters of its own GMRES. [`KrylovStats`] splits the
//! JVPs by purpose and by stage.
//!
//! # Allocation
//!
//! Every buffer is allocated at construction. `linearize`, `factor` and
//! `solve_in_place` do not allocate, except for the message of an error.
//!
//! # Independent residual check
//!
//! [`ResidualAuditClient`] wraps any client, saves `b` before each solve and
//! tests the original residual `||b - W x||` afterwards with its own JVP
//! operator and its own counters.
//!
//! # Step-tied tolerance (loop node V17)
//!
//! [`KrylovStageClient::with_step_tied_tolerance`] gives a client the
//! policy of [`StepTiedTolerance`]: every solve is then accepted at the
//! larger of the protected threshold and
//! `kappa sqrt(n) min_i (atol + rtol |y_i|) / (h gamma)`, with `y` the state
//! of the last linearization. Without the call nothing changes.
//! [`ResidualAuditClient::with_step_tied_tolerance`] makes the audit test
//! against the same threshold, computed from the state it is linearized at.

mod step_tied;

pub use step_tied::StepTiedTolerance;

use std::sync::{Arc, Mutex, PoisonError};

use rodas5p_core::{
    ApplyCategory, CoreError, CoreResult, LinearOperator, Preconditioner, WorkCounters,
    apply_counted, rodas5p_coefficients, safe_l2,
};
use rodas5p_krylov::shared_basis::{SharedBasis, SharedBasisConfig};

use crate::mol::{LineTridiagonalPreconditioner, MolOperator};
use crate::problem::JvpOperator;
use crate::rodas5p_matrix_free_fast::CurrentWProjection;
use crate::{OdeProblem, StageLinearSystem};

/// Slots of the per-stage tallies of [`KrylovStats`]: the stages of RODAS5P.
/// A solve beyond the eighth of an attempt is booked in the last slot.
pub const KRYLOV_STAGE_SLOTS: usize = 8;

/// The linear stopping test of the protected matrix-free driver in the
/// client's unscaled form; see the module documentation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageStoppingRule {
    rtol: f64,
    atol: f64,
    gamma: f64,
}

impl StageStoppingRule {
    /// Relative tolerance of the routed production matrix-free path
    /// (`routing.rs`, `RoutingOptions::default`).
    pub const PRODUCTION_RTOL: f64 = 1.0e-10;
    /// Absolute tolerance of the routed production matrix-free path.
    pub const PRODUCTION_ATOL: f64 = 1.0e-14;

    /// The test with linear tolerances `rtol` and `atol` (finite and
    /// nonnegative) and the method's `gamma`.
    pub fn new(rtol: f64, atol: f64) -> CoreResult<Self> {
        if !(rtol.is_finite() && rtol >= 0.0 && atol.is_finite() && atol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "stage stopping tolerances must be finite and nonnegative".into(),
            ));
        }
        Ok(Self {
            rtol,
            atol,
            gamma: rodas5p_coefficients()?.gamma,
        })
    }

    /// The test of the routed production matrix-free path.
    pub fn protected_production() -> CoreResult<Self> {
        Self::new(Self::PRODUCTION_RTOL, Self::PRODUCTION_ATOL)
    }

    /// The relative tolerance.
    pub fn rtol(&self) -> f64 {
        self.rtol
    }

    /// The absolute tolerance (of the scaled system, before `gamma`).
    pub fn atol(&self) -> f64 {
        self.atol
    }

    /// The residual bound `max(atol gamma / (h gamma), rtol ||b||)` for a
    /// right-hand side of 2-norm `rhs_norm` and `inv_h_gamma = 1/(h gamma)`.
    pub fn threshold(&self, inv_h_gamma: f64, rhs_norm: f64) -> CoreResult<f64> {
        if !rhs_norm.is_finite() {
            return Err(CoreError::NonFinite(
                "stage right-hand side norm is NaN/Inf".into(),
            ));
        }
        let threshold =
            (self.atol * self.gamma.abs() * inv_h_gamma.abs()).max(self.rtol * rhs_norm);
        if threshold.is_finite() {
            Ok(threshold)
        } else {
            Err(CoreError::InvalidInput(
                "stage residual threshold is not finite".into(),
            ))
        }
    }
}

/// Writes the diagonal of the Jacobian at `(t, y)` into its last argument.
pub type JacobianDiagonalFn = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

/// The preconditioner of a [`KrylovStageClient`], the same in both modes.
#[derive(Clone, Default)]
pub enum KrylovPreconditioner {
    /// No preconditioner (the only option of the protected matrix-free
    /// driver).
    #[default]
    None,
    /// Right preconditioning by `D = diag(W) = 1/(h gamma) - diag(J)`: the
    /// solver works on `W D^-1 u = b`, `x = D^-1 u`, so its residual is the
    /// original one. The callback supplies `diag(J)`.
    RightJacobi(JacobianDiagonalFn),
}

/// Options of the per-stage restarted GMRES.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PerStageGmresOptions {
    /// Arnoldi columns per restart pass.
    pub restart: usize,
    /// Arnoldi columns per solve; a solve that needs more is a
    /// [`CoreError::LinearSolve`].
    pub max_arnoldi: usize,
    /// Leave a pass when the projected residual meets the threshold.
    pub in_cycle_exit: bool,
    /// Form the true residual once more after the loop (`Diagnostic`), as
    /// the protected kernel's default accounting does.
    pub recompute_final: bool,
}

impl PerStageGmresOptions {
    /// Restart 40 and 200 vectors as the routed production path, leaving a
    /// pass on the projected residual.
    pub const fn baseline() -> Self {
        Self {
            restart: 40,
            max_arnoldi: 200,
            in_cycle_exit: true,
            recompute_final: false,
        }
    }

    /// The cadence of the protected kernel: full passes and a final
    /// diagnostic residual.
    pub const fn shipped_cadence() -> Self {
        Self {
            restart: 40,
            max_arnoldi: 200,
            in_cycle_exit: false,
            recompute_final: true,
        }
    }

    fn validate(&self) -> CoreResult<()> {
        if self.restart == 0 || self.max_arnoldi == 0 {
            return Err(CoreError::InvalidInput(
                "per-stage GMRES needs positive restart and max_arnoldi".into(),
            ));
        }
        Ok(())
    }
}

/// Options of the shared-basis mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SharedBasisOptions {
    /// Largest dimension of the shared basis.
    pub max_dim: usize,
    /// Keep the basis for the retry after an attempt rejected by the error
    /// estimate (same Jacobian, new `h`). Only without a preconditioner.
    pub keep_across_rejection: bool,
    /// How often the kernel is called again with a halved internal target
    /// when the confirming true residual misses the threshold.
    pub confirmation_retries: u32,
}

impl SharedBasisOptions {
    /// A basis of 200 vectors (the Arnoldi budget of one protected stage
    /// solve), reset at every attempt.
    pub const fn baseline() -> Self {
        Self {
            max_dim: 200,
            keep_across_rejection: false,
            confirmation_retries: 4,
        }
    }
}

/// Work of a [`KrylovStageClient`], split by purpose.
///
/// `krylov_vectors + residual_jvps` is the number of JVPs the client
/// charged to the driver's counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KrylovStats {
    pub linearizations: u64,
    /// Calls of `factor`, one per attempt.
    pub attempts: u64,
    pub solves: u64,
    /// Solves that returned an error.
    pub failed_solves: u64,
    /// JVPs that built a Krylov vector (Arnoldi columns of every GMRES
    /// solve, the fallback included, and vectors of the shared basis).
    pub krylov_vectors: u64,
    /// JVPs of stopping-test residuals.
    pub residual_jvps: u64,
    /// Restart passes of the per-stage GMRES (fallback solves included).
    pub restart_passes: u64,
    /// Most Krylov vectors one solve built.
    pub max_solve_vectors: u64,
    /// Solves accepted at the zero iterate without a JVP.
    pub zero_iterate_accepts: u64,
    /// Shared mode: true residuals above the threshold after the kernel
    /// reported convergence.
    pub confirmation_failures: u64,
    /// Krylov vectors by position of the solve in its attempt.
    pub stage_krylov_vectors: [u64; KRYLOV_STAGE_SLOTS],
    /// Solves by position in their attempt.
    pub stage_solves: [u64; KRYLOV_STAGE_SLOTS],
    /// Vectors appended to the shared basis.
    pub shared_vectors: u64,
    /// Solves accepted from the shared basis.
    pub shared_accepted_solves: u64,
    /// Solves that fell back to the per-stage GMRES.
    pub fallback_solves: u64,
    pub fallback_krylov_vectors: u64,
    pub fallback_residual_jvps: u64,
    /// Largest dimension of the shared basis.
    pub basis_dim_max: u64,
    /// Sum over attempts of the basis dimension after the attempt's last
    /// solve, and the number of attempts summed.
    pub basis_dim_sum: u64,
    pub basis_dim_attempts: u64,
    /// Attempts that started from the basis of the rejected one.
    pub basis_kept: u64,
    /// Bytes of the GMRES basis and Hessenberg storage.
    pub gmres_storage_bytes: u64,
    /// Bytes of the shared kernel's `Q`, `Z`, scratch matrix and vectors.
    pub shared_storage_bytes: u64,
    /// Solves whose threshold was the bound of a [`StepTiedTolerance`]
    /// (larger than the protected one); zero without the policy.
    pub policy_bound_solves: u64,
    /// Attempted CSC value evaluations for the source-owned line preconditioner.
    pub line_value_evaluations: u64,
    /// Attempted line factorizations, including rejected attempts.
    pub line_factorizations: u64,
    pub line_axis_attempts: [u64; 3],
    pub line_last_axis: Option<usize>,
    pub line_selections: u64,
    pub line_row_entries: u64,
    pub line_value_comparisons: u64,
    pub line_factor_requests: u64,
    pub line_factor_reuses: u64,
    pub line_direct_attempts: u64,
    pub line_direct_accepts: u64,
    pub line_direct_refusals: u64,
}

/// A reader of a client's [`KrylovStats`] that outlives the client's move
/// into the driver. The client publishes after every call.
#[derive(Clone, Debug)]
pub struct KrylovStatsHandle {
    shared: Arc<Mutex<KrylovStats>>,
}

impl KrylovStatsHandle {
    /// The statistics published so far.
    pub fn snapshot(&self) -> KrylovStats {
        *self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What one solve did; folded into [`KrylovStats`] whether it succeeded or
/// not.
#[derive(Clone, Copy, Debug, Default)]
struct SolveTally {
    krylov_vectors: u64,
    residual_jvps: u64,
    passes: u64,
    shared_vectors: u64,
    shared_accepted: bool,
    zero_accept: bool,
    confirmation_failures: u64,
    fallback: bool,
    fallback_krylov_vectors: u64,
    fallback_residual_jvps: u64,
    policy_bound: bool,
    line_direct_attempts: u64,
    line_direct_accepts: u64,
    line_direct_refusals: u64,
}

/// `residual = b - W x`, `W = inv_h_gamma I - J`, with one JVP charged to
/// `counters` in `category`; returns the 2-norm. The clients' confirming
/// residual and the audit's residual are this function.
fn stage_true_residual(
    jacobian: &dyn LinearOperator,
    inv_h_gamma: f64,
    b: &[f64],
    x: &[f64],
    residual: &mut [f64],
    counters: &mut WorkCounters,
    category: ApplyCategory,
) -> CoreResult<f64> {
    apply_counted(jacobian, x, residual, counters, category)?;
    for ((r, bi), xi) in residual.iter_mut().zip(b).zip(x) {
        *r = bi - (inv_h_gamma * xi - *r);
    }
    Ok(safe_l2(residual))
}

/// The operator of one attempt: `W = inv I - J` and, under Jacobi, the
/// inverse diagonal of `W`.
struct StageOperator<'a> {
    jacobian: &'a JvpOperator,
    inv: f64,
    inv_diag: Option<&'a [f64]>,
    line: Option<&'a LineTridiagonalPreconditioner>,
}

impl StageOperator<'_> {
    /// `out = W v` with one JVP in the `Krylov` category.
    fn apply_w(&self, v: &[f64], out: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        apply_counted(self.jacobian, v, out, counters, ApplyCategory::Krylov)?;
        for (o, vi) in out.iter_mut().zip(v) {
            *o = self.inv * vi - *o;
        }
        Ok(())
    }
}

/// Storage of the per-stage GMRES.
struct GmresWork {
    n: usize,
    /// Columns per pass the storage holds.
    m: usize,
    /// `(m + 1) n`, column-major Arnoldi basis.
    basis: Vec<f64>,
    /// One Hessenberg column (`m + 1`).
    hess: Vec<f64>,
    /// `m m`, column-major upper triangle after the Givens rotations.
    r: Vec<f64>,
    cs: Vec<f64>,
    sn: Vec<f64>,
    /// Rotated right-hand side (`m + 1`).
    g: Vec<f64>,
    y: Vec<f64>,
    x: Vec<f64>,
    res: Vec<f64>,
    work: Vec<f64>,
    pv: Vec<f64>,
}

impl GmresWork {
    fn new(n: usize, options: &PerStageGmresOptions) -> CoreResult<Self> {
        options.validate()?;
        let m = options.restart.min(options.max_arnoldi).min(n);
        let basis_len = (m + 1).checked_mul(n).ok_or_else(|| {
            CoreError::InvalidInput("per-stage GMRES basis size overflows".into())
        })?;
        Ok(Self {
            n,
            m,
            basis: vec![0.0; basis_len],
            hess: vec![0.0; m + 1],
            r: vec![0.0; m * m],
            cs: vec![0.0; m],
            sn: vec![0.0; m],
            g: vec![0.0; m + 1],
            y: vec![0.0; m],
            x: vec![0.0; n],
            res: vec![0.0; n],
            work: vec![0.0; n],
            pv: vec![0.0; n],
        })
    }

    fn storage_bytes(&self) -> u64 {
        let doubles = self.basis.len()
            + self.hess.len()
            + self.r.len()
            + self.cs.len()
            + self.sn.len()
            + self.g.len()
            + self.y.len()
            + self.x.len()
            + self.res.len()
            + self.work.len()
            + self.pv.len();
        (doubles * std::mem::size_of::<f64>()) as u64
    }
}

/// The rotation `[c s; -s c]` that maps `(a, b)` to `(r, 0)`.
fn givens(a: f64, b: f64) -> (f64, f64, f64) {
    if b == 0.0 {
        (1.0, 0.0, a)
    } else if a == 0.0 {
        (0.0, b.signum(), b.abs())
    } else {
        let r = a.hypot(b);
        (a / r, b / r, r)
    }
}

/// Opt-in configuration for zero-extra-JVP residual-derived projection start
/// (`W u = b - r`, referee loop RL-N4) on [`KrylovStageClient`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualProjectionConfig {
    /// Maximum number of `(u, W u = b - r)` pairs retained within one attempt.
    pub projection_dim: usize,
    /// Accept the zero-JVP projection start `x0 = V_k (C_k^T b)` when the predicted
    /// residual satisfies `||b - C_k (C_k^T b)||_2 <= reduction_gate * ||b||_2`.
    pub reduction_gate: f64,
    /// Conditioning amplification guard passed to `insert_known_image_guarded`.
    pub max_basis_amplification: f64,
}

impl Default for ResidualProjectionConfig {
    fn default() -> Self {
        Self {
            projection_dim: 8,
            reduction_gate: 0.90,
            max_basis_amplification: 500.0,
        }
    }
}

impl ResidualProjectionConfig {
    fn validate(self) -> CoreResult<()> {
        if self.projection_dim == 0 || self.projection_dim > 16 {
            return Err(CoreError::InvalidInput(
                "residual projection_dim must lie in 1..=16".into(),
            ));
        }
        if !(self.reduction_gate.is_finite()
            && self.reduction_gate > 0.0
            && self.reduction_gate < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "residual reduction_gate must lie in (0, 1)".into(),
            ));
        }
        if !(self.max_basis_amplification.is_finite() && self.max_basis_amplification >= 1.0) {
            return Err(CoreError::InvalidInput(
                "residual max_basis_amplification must be finite and >= 1.0".into(),
            ));
        }
        Ok(())
    }
}

/// Statistics of [`ResidualProjectionConfig`] on a [`KrylovStageClient`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ResidualProjectionStats {
    /// Number of converged `(u, b - r)` pairs inserted into the attempt's basis (0 extra JVPs).
    pub basis_inserts: u64,
    /// Number of solves that started GMRES from a zero-JVP projection warm start.
    pub projection_hits: u64,
    /// Number of solves accepted immediately by confirming the projection candidate (0 Arnoldi cols).
    pub exact_exits: u64,
    /// Number of solves that skipped projection and started from zero.
    pub projection_skips: u64,
}

struct ResidualProjectionState {
    config: ResidualProjectionConfig,
    basis: CurrentWProjection,
    wu_scratch: Vec<f64>,
    stats: ResidualProjectionStats,
}

/// Restarted GMRES for `W x = b`; when `start` is `None` this runs from the zero
/// start identically to the baseline loop, bit for bit. When `start` is
/// `Some((x0, r0_pred, r0_norm))`, pass 1 starts from `(x0, r0_pred)` (or skips
/// directly to the confirming live true residual when `r0_norm <= 0.5 * tau`),
/// spending zero extra operator applications while keeping the live true residual
/// as sole termination authority. On `Ok(exact_exit)`, `work.x` holds `u` and
/// `work.res` holds the true residual `b - W u` (before copying `work.x` into `b`).
#[allow(clippy::too_many_arguments)]
fn gmres_solve_core(
    work: &mut GmresWork,
    op: &StageOperator<'_>,
    tau: f64,
    b_norm: f64,
    b: &[f64],
    options: PerStageGmresOptions,
    start: Option<(&[f64], &[f64], f64)>,
    counters: &mut WorkCounters,
    tally: &mut SolveTally,
) -> CoreResult<bool> {
    let (n, m) = (work.n, work.m);
    let mut use_predicted_start = false;
    let mut predicted_norm = 0.0;
    let mut exact_candidate_check = false;
    match start {
        None => {
            work.x.fill(0.0);
        }
        Some((x0, r0_pred, r0_norm)) => {
            work.x.copy_from_slice(x0);
            if r0_norm <= 0.5 * tau {
                // Skip straight to the confirming live true residual (1 JVP, 0 Arnoldi cols).
                exact_candidate_check = true;
            } else {
                work.res.copy_from_slice(r0_pred);
                use_predicted_start = true;
                predicted_norm = r0_norm;
            }
        }
    }
    let mut total = 0usize;
    let mut exact_exit = false;
    loop {
        let residual_norm = if use_predicted_start {
            use_predicted_start = false;
            predicted_norm
        } else if !exact_candidate_check && work.x.iter().all(|value| *value == 0.0) {
            work.res.copy_from_slice(b);
            b_norm
        } else {
            tally.residual_jvps += 1;
            stage_true_residual(
                op.jacobian,
                op.inv,
                b,
                &work.x,
                &mut work.res,
                counters,
                ApplyCategory::Krylov,
            )?
        };
        if !residual_norm.is_finite() {
            return Err(CoreError::NonFinite(
                "per-stage GMRES residual is NaN/Inf".into(),
            ));
        }
        if residual_norm <= tau {
            if exact_candidate_check && total == 0 {
                exact_exit = true;
            }
            break;
        }
        exact_candidate_check = false;
        if total >= options.max_arnoldi {
            return Err(CoreError::LinearSolve(format!(
                "per-stage GMRES exhausted {} Arnoldi vectors",
                options.max_arnoldi
            )));
        }
        let beta = residual_norm;
        if beta <= f64::MIN_POSITIVE {
            return Err(CoreError::LinearSolve(
                "per-stage GMRES residual breakdown".into(),
            ));
        }
        let steps = options.restart.min(options.max_arnoldi - total).min(m);
        for (v, r) in work.basis[..n].iter_mut().zip(&work.res) {
            *v = r / beta;
        }
        work.g[0] = beta;
        let mut columns = 0usize;
        for j in 0..steps {
            let (previous, rest) = work.basis.split_at_mut((j + 1) * n);
            let vj = &previous[j * n..];
            let w = &mut rest[..n];
            if let Some(line) = op.line {
                // Charge the column and PC entry before the fallible application.
                counters.linear_iterations += 1;
                tally.krylov_vectors += 1;
                counters.preconditioner_apps += 1;
                counters.preconditioner_vectors += 1;
                line.apply(vj, &mut work.pv)?;
                op.apply_w(&work.pv, w, counters)?;
            } else {
                match op.inv_diag {
                    Some(inv_diag) => {
                        for ((p, v), d) in work.pv.iter_mut().zip(vj).zip(inv_diag) {
                            *p = v * d;
                        }
                        counters.preconditioner_apps += 1;
                        counters.preconditioner_vectors += 1;
                        op.apply_w(&work.pv, w, counters)?;
                    }
                    None => op.apply_w(vj, w, counters)?,
                }
                tally.krylov_vectors += 1;
            }
            // Two-pass modified Gram-Schmidt, as the protected kernel.
            work.hess[..=j].fill(0.0);
            for _pass in 0..2 {
                for (vi, h) in previous.chunks_exact(n).zip(work.hess.iter_mut()) {
                    let mut dot = 0.0;
                    for (a, c) in vi.iter().zip(w.iter()) {
                        dot += a * c;
                    }
                    *h += dot;
                    for (c, a) in w.iter_mut().zip(vi) {
                        *c -= dot * a;
                    }
                }
            }
            let projections = 2 * (j as u64 + 1);
            counters.orthogonalization_inner_products += projections;
            counters.orthogonalization_vector_updates += projections;
            let h_next = safe_l2(w);
            if !h_next.is_finite() {
                return Err(CoreError::NonFinite(
                    "per-stage GMRES Arnoldi vector is NaN/Inf".into(),
                ));
            }
            // The protected kernel's breakdown rule (`gmres.rs`,
            // `arnoldi_happy_breakdown_from_norm`).
            let column_scale = safe_l2(&work.hess[..=j]).hypot(h_next);
            let happy = column_scale == 0.0 || h_next <= 100.0 * f64::EPSILON * column_scale;
            columns = j + 1;
            for i in 0..j {
                let (c, s) = (work.cs[i], work.sn[i]);
                let (a, d) = (work.hess[i], work.hess[i + 1]);
                work.hess[i] = c * a + s * d;
                work.hess[i + 1] = -s * a + c * d;
            }
            let (c, s, diagonal) = givens(work.hess[j], h_next);
            work.cs[j] = c;
            work.sn[j] = s;
            work.hess[j] = diagonal;
            work.r[j * m..j * m + j + 1].copy_from_slice(&work.hess[..=j]);
            let gj = work.g[j];
            work.g[j] = c * gj;
            work.g[j + 1] = -s * gj;
            let projected = work.g[j + 1].abs();
            if !happy {
                for value in w.iter_mut() {
                    *value /= h_next;
                }
            }
            if happy || (options.in_cycle_exit && projected <= tau) {
                break;
            }
        }
        for i in (0..columns).rev() {
            let mut sum = work.g[i];
            for k in i + 1..columns {
                sum -= work.r[k * m + i] * work.y[k];
            }
            let diagonal = work.r[i * m + i];
            if diagonal == 0.0 || !diagonal.is_finite() {
                return Err(CoreError::LinearSolve(
                    "per-stage GMRES triangular factor is singular".into(),
                ));
            }
            work.y[i] = sum / diagonal;
        }
        work.work.fill(0.0);
        for (vk, yk) in work.basis.chunks_exact(n).zip(&work.y[..columns]) {
            for (c, v) in work.work.iter_mut().zip(vk) {
                *c += yk * v;
            }
        }
        if let Some(line) = op.line {
            counters.preconditioner_apps += 1;
            counters.preconditioner_vectors += 1;
            line.apply(&work.work, &mut work.pv)?;
            work.work.copy_from_slice(&work.pv);
        } else if let Some(inv_diag) = op.inv_diag {
            for (c, d) in work.work.iter_mut().zip(inv_diag) {
                *c *= d;
            }
            counters.preconditioner_apps += 1;
            counters.preconditioner_vectors += 1;
        }
        for (x, c) in work.x.iter_mut().zip(&work.work) {
            *x += c;
        }
        total += columns;
        tally.passes += 1;
        if op.line.is_none() {
            counters.linear_iterations += columns as u64;
        }
    }
    if options.recompute_final {
        tally.residual_jvps += 1;
        let residual_norm = stage_true_residual(
            op.jacobian,
            op.inv,
            b,
            &work.x,
            &mut work.res,
            counters,
            ApplyCategory::Diagnostic,
        )?;
        if !residual_norm.is_finite() || residual_norm > tau {
            return Err(CoreError::LinearSolve(format!(
                "per-stage GMRES true residual {residual_norm:.3e} exceeds {tau:.3e}"
            )));
        }
    }
    Ok(exact_exit)
}

#[allow(clippy::too_many_arguments)]
fn gmres_solve(
    work: &mut GmresWork,
    op: &StageOperator<'_>,
    tau: f64,
    b_norm: f64,
    b: &mut [f64],
    options: PerStageGmresOptions,
    counters: &mut WorkCounters,
    tally: &mut SolveTally,
) -> CoreResult<()> {
    let _ = gmres_solve_core(work, op, tau, b_norm, b, options, None, counters, tally)?;
    b.copy_from_slice(&work.x);
    Ok(())
}

/// The shared kernel and its buffers.
struct SharedState {
    basis: SharedBasis,
    options: SharedBasisOptions,
    /// The kernel's solution (the preconditioned variable under Jacobi).
    x: Vec<f64>,
    weights: Vec<f64>,
    /// Scratch of the Jacobi-wrapped JVP.
    pv: Vec<f64>,
    /// A linearization happened since the basis was last reset.
    stale: bool,
    /// Dimension after the last solve of the current attempt.
    last_dim: u64,
}

/// One attempt's stage solve through the shared basis: `Ok(true)` when `b`
/// holds an accepted solution, `Ok(false)` when the caller must fall back.
fn shared_solve(
    shared: &mut SharedState,
    residual: &mut [f64],
    op: &StageOperator<'_>,
    tau: f64,
    b: &mut [f64],
    counters: &mut WorkCounters,
    tally: &mut SolveTally,
) -> CoreResult<bool> {
    let SharedState {
        basis,
        options,
        x,
        weights,
        pv,
        ..
    } = shared;
    let n = b.len();
    // Without a preconditioner the kernel is called as the merged hook
    // calls it: shift `h gamma`, operator `J`. Under Jacobi it gets the
    // operator `W D^-1` as `I - J_k` with `J_k v = v - W D^-1 v` and the
    // unit shift, which avoids the cancellation of two terms of size
    // `1/(h gamma)`.
    let kernel_h_gamma = if op.inv_diag.is_some() {
        1.0
    } else {
        1.0 / op.inv
    };
    let mut target = tau;
    for _ in 0..=options.confirmation_retries {
        // `h_gamma ||r||_w <= 1` with these uniform weights is
        // `||r||_2 <= target`.
        let weight = (n as f64).sqrt() / (kernel_h_gamma * target);
        if !(weight.is_finite() && weight > 0.0) {
            return Ok(false);
        }
        weights.fill(weight);
        let stats = {
            let mut jvp = |v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                match op.inv_diag {
                    None => apply_counted(op.jacobian, v, out, counters, ApplyCategory::Krylov),
                    Some(inv_diag) => {
                        for ((p, vi), d) in pv.iter_mut().zip(v).zip(inv_diag) {
                            *p = vi * d;
                        }
                        counters.preconditioner_apps += 1;
                        counters.preconditioner_vectors += 1;
                        apply_counted(op.jacobian, pv, out, counters, ApplyCategory::Krylov)?;
                        for ((o, vi), p) in out.iter_mut().zip(v).zip(pv.iter()) {
                            *o = vi - (op.inv * p - *o);
                        }
                        Ok(())
                    }
                }
            };
            basis.solve_shifted(kernel_h_gamma, b, weights, &mut jvp, x)?
        };
        let new_vectors = stats.new_jvps as u64;
        tally.krylov_vectors += new_vectors;
        tally.shared_vectors += new_vectors;
        counters.linear_iterations += new_vectors;
        if !stats.converged {
            return Ok(false);
        }
        if let Some(inv_diag) = op.inv_diag {
            for (xi, d) in x.iter_mut().zip(inv_diag) {
                *xi *= d;
            }
            counters.preconditioner_apps += 1;
            counters.preconditioner_vectors += 1;
        }
        tally.residual_jvps += 1;
        let residual_norm = stage_true_residual(
            op.jacobian,
            op.inv,
            b,
            x,
            residual,
            counters,
            ApplyCategory::Krylov,
        )?;
        if residual_norm <= tau {
            b.copy_from_slice(x);
            tally.shared_accepted = true;
            return Ok(true);
        }
        tally.confirmation_failures += 1;
        target *= 0.5;
    }
    Ok(false)
}

struct LineProfile {
    kept: Vec<f64>,
    dropped: Vec<f64>,
    exact: bool,
}
struct MolLineState {
    op: Arc<dyn MolOperator>,
    pcs: Vec<LineTridiagonalPreconditioner>,
    values: Vec<f64>,
    scratch_values: Vec<f64>,
    profiles: Vec<LineProfile>,
    active: Option<usize>,
    selector: Option<LineAxisPolicy>,
    direct: bool,
    reuse: bool,
    // Only the most recently prepared factor is reusable. Source object and
    // full CSC pattern are fixed; every refresh compares the full value vector.
    key: Option<(usize, u64)>,
}
impl MolLineState {
    fn active_pc(&self) -> Option<&LineTridiagonalPreconditioner> {
        self.active.map(|a| &self.pcs[a])
    }
    fn refresh(&mut self, t: f64, y: &[f64], stats: &mut KrylovStats) -> CoreResult<()> {
        let old_key = self.key.take();
        for pc in &self.pcs {
            pc.validate_structure(self.op.structure())?;
        }
        stats.line_value_evaluations += 1;
        if self.reuse {
            self.op
                .jacobian_values_into(t, y, &mut self.scratch_values)?;
            let mut same = true;
            for (a, b) in self.values.iter().zip(&self.scratch_values) {
                stats.line_value_comparisons += 1;
                same &= a.to_bits() == b.to_bits();
            }
            std::mem::swap(&mut self.values, &mut self.scratch_values);
            if same {
                self.key = old_key;
            }
        } else {
            self.op.jacobian_values_into(t, y, &mut self.values)?;
        }
        if self.selector.is_some() {
            let pat = self.op.structure().pattern();
            for (pc, prof) in self.pcs.iter().zip(&mut self.profiles) {
                prof.kept.fill(0.);
                prof.dropped.fill(0.);
                prof.exact = true;
                for col in 0..pat.dimension() {
                    for pos in pat.col_ptr()[col]..pat.col_ptr()[col + 1] {
                        stats.line_row_entries += 1;
                        let row = pat.row_idx()[pos];
                        let x = self.values[pos];
                        if !x.is_finite() {
                            self.key = None;
                            return Err(CoreError::NonFinite(
                                "line selector CSC value is nonfinite".into(),
                            ));
                        }
                        if row == col {
                            continue;
                        }
                        if pc.retains_entry(row, pos) {
                            prof.kept[row] += x.abs();
                        } else {
                            prof.dropped[row] += x.abs();
                            prof.exact &= x == 0.;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn select(&mut self, shift: f64, stats: &mut KrylovStats) {
        let Some(policy) = self.selector else {
            self.active = Some(0);
            return;
        };
        stats.line_selections += 1;
        let diag = self.op.structure().pattern().diagonal_positions();
        let mut best: Option<(f64, usize, usize)> = None;
        for (i, (pc, p)) in self.pcs.iter().zip(&self.profiles).enumerate() {
            let mut q = 0.0_f64;
            let mut ok = true;
            for (row, &dp) in diag.iter().enumerate() {
                stats.line_row_entries += 1;
                let margin = (shift - self.values[dp]).abs() - p.kept[row];
                if !(margin.is_finite() && margin > 0.) {
                    ok = false;
                    continue;
                }
                let v = p.dropped[row] / margin;
                if !(v.is_finite() && v >= 0.) {
                    ok = false;
                } else {
                    q = q.max(v);
                }
            }
            if !ok || q >= 1. {
                continue;
            }
            let layout = pc.layout();
            let score = match policy {
                LineAxisPolicy::MinBound => q,
                LineAxisPolicy::CostAware => {
                    let m = if q == 0. {
                        1.
                    } else {
                        (1e-10_f64.ln() / q.ln()).ceil().clamp(1., 200.)
                    };
                    let pc_cost = 0.5
                        * (1.
                            + (if layout.stride > 1 { 1. } else { 0. })
                            + (if layout.periodic && layout.length >= 3 {
                                1.
                            } else {
                                0.
                            }));
                    8. * (m * (1. + pc_cost) + 0.05 * m * (m + 1.)) + (2. + pc_cost)
                }
            };
            if best.is_none_or(|(b, axis, _)| score < b || (score == b && layout.axis < axis)) {
                best = Some((score, layout.axis, i));
            }
        }
        self.active = best.map(|(_, _, i)| i);
    }
    fn exact_direct(&self) -> bool {
        self.direct
            && self
                .active
                .is_some_and(|i| self.pcs[i].layout().count == 1 && self.profiles[i].exact)
    }
}

/// Research-only rule for selecting the line axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineAxisPolicy {
    MinBound,
    CostAware,
}

/// A JVP-only stage client: per-stage GMRES or one shared basis per
/// attempt. See the module documentation.
pub struct KrylovStageClient {
    n: usize,
    rule: StageStoppingRule,
    gmres_options: PerStageGmresOptions,
    gmres: GmresWork,
    shared: Option<SharedState>,
    diagonal: Option<JacobianDiagonalFn>,
    line: Option<MolLineState>,
    /// `diag(J)` at the linearized state (Jacobi only).
    diag_j: Vec<f64>,
    /// `1 / diag(W)` of the current attempt (Jacobi only).
    inv_diag: Vec<f64>,
    jacobian: Option<Arc<JvpOperator>>,
    linearized: bool,
    factored: bool,
    inv: f64,
    /// Solves since the last `factor`.
    stage: usize,
    stats: KrylovStats,
    published: Arc<Mutex<KrylovStats>>,
    /// The step-tied tolerance, if the client was given one.
    policy: Option<StepTiedTolerance>,
    /// `min_i (atol + rtol |y_i|)` at the last linearization (policy only).
    weight_floor: f64,
    /// Opt-in zero-JVP residual-derived projection start (`W u = b - r`, RL-N4).
    residual_proj: Option<ResidualProjectionState>,
}

impl KrylovStageClient {
    /// The per-stage GMRES client of order `n`.
    pub fn per_stage(
        n: usize,
        rule: StageStoppingRule,
        options: PerStageGmresOptions,
        preconditioner: KrylovPreconditioner,
    ) -> CoreResult<Self> {
        Self::build(n, rule, options, None, preconditioner)
    }

    /// Per-stage right line-preconditioned GMRES research route.
    /// The supplied MOL source provides the approximate Jacobian values;
    /// the actual stage operator and residual always come from the driver's problem.
    /// The source must maintain its declared structure. Values are refreshed on
    /// linearization; the factors are refreshed at every attempt's shift.
    pub fn per_stage_line(
        op: Arc<dyn MolOperator>,
        axis: usize,
        rule: StageStoppingRule,
        options: PerStageGmresOptions,
    ) -> CoreResult<Self> {
        let pc = LineTridiagonalPreconditioner::new(op.structure(), axis)?;
        let values = vec![0.0; op.structure().pattern().nnz()];
        let mut client =
            Self::per_stage(op.dimension(), rule, options, KrylovPreconditioner::None)?;
        client.line = Some(MolLineState {
            op,
            pcs: vec![pc],
            values,
            scratch_values: Vec::new(),
            profiles: Vec::new(),
            active: Some(0),
            selector: None,
            direct: false,
            reuse: false,
            key: None,
        });
        Ok(client)
    }

    /// Research opt-in for source-aware line selection.
    pub fn per_stage_line_auto(
        op: Arc<dyn MolOperator>,
        rule: StageStoppingRule,
        options: PerStageGmresOptions,
        policy: LineAxisPolicy,
        direct: bool,
        reuse: bool,
    ) -> CoreResult<Self> {
        let n = op.dimension();
        let nnz = op.structure().pattern().nnz();
        let pcs: Vec<_> = op
            .structure()
            .lines()
            .iter()
            .map(|l| LineTridiagonalPreconditioner::new(op.structure(), l.axis))
            .collect::<CoreResult<_>>()?;
        if pcs.is_empty() {
            return Err(CoreError::InvalidInput("no line layout declared".into()));
        }
        let profiles = pcs
            .iter()
            .map(|_| LineProfile {
                kept: vec![0.; n],
                dropped: vec![0.; n],
                exact: false,
            })
            .collect();
        let mut client = Self::per_stage(n, rule, options, KrylovPreconditioner::None)?;
        client.line = Some(MolLineState {
            op,
            pcs,
            values: vec![0.; nnz],
            scratch_values: if reuse { vec![0.; nnz] } else { Vec::new() },
            profiles,
            active: None,
            selector: Some(policy),
            direct,
            reuse,
            key: None,
        });
        Ok(client)
    }

    /// The shared-basis client of order `n`; `fallback` configures the
    /// per-stage GMRES of the solves the kernel does not finish.
    pub fn shared_basis(
        n: usize,
        rule: StageStoppingRule,
        options: SharedBasisOptions,
        fallback: PerStageGmresOptions,
        preconditioner: KrylovPreconditioner,
    ) -> CoreResult<Self> {
        Self::build(n, rule, fallback, Some(options), preconditioner)
    }

    fn build(
        n: usize,
        rule: StageStoppingRule,
        gmres_options: PerStageGmresOptions,
        shared_options: Option<SharedBasisOptions>,
        preconditioner: KrylovPreconditioner,
    ) -> CoreResult<Self> {
        if n == 0 {
            return Err(CoreError::InvalidInput(
                "the Krylov stage client needs a positive order".into(),
            ));
        }
        let gmres = GmresWork::new(n, &gmres_options)?;
        let diagonal = match preconditioner {
            KrylovPreconditioner::None => None,
            KrylovPreconditioner::RightJacobi(diagonal) => Some(diagonal),
        };
        let jacobi_len = if diagonal.is_some() { n } else { 0 };
        let mut stats = KrylovStats {
            gmres_storage_bytes: gmres.storage_bytes(),
            ..KrylovStats::default()
        };
        let shared = match shared_options {
            None => None,
            Some(options) => {
                let basis = SharedBasis::new(
                    n,
                    SharedBasisConfig {
                        max_dim: options.max_dim,
                        theta: 1.0,
                    },
                )
                .map_err(CoreError::InvalidInput)?;
                // `SharedBasis::new` (shared_basis.rs): Q, Z and the scratch
                // matrix (n max_dim each), three vectors of n, one of
                // max_dim.
                let kernel_doubles = 3 * n * options.max_dim + 3 * n + options.max_dim;
                stats.shared_storage_bytes =
                    ((kernel_doubles + 2 * n + jacobi_len) * std::mem::size_of::<f64>()) as u64;
                Some(SharedState {
                    basis,
                    options,
                    x: vec![0.0; n],
                    weights: vec![0.0; n],
                    pv: vec![0.0; jacobi_len],
                    stale: true,
                    last_dim: 0,
                })
            }
        };
        Ok(Self {
            n,
            rule,
            gmres_options,
            gmres,
            shared,
            diagonal,
            line: None,
            diag_j: vec![0.0; jacobi_len],
            inv_diag: vec![0.0; jacobi_len],
            jacobian: None,
            linearized: false,
            factored: false,
            inv: 0.0,
            stage: 0,
            stats,
            published: Arc::new(Mutex::new(stats)),
            policy: None,
            weight_floor: 0.0,
            residual_proj: None,
        })
    }

    /// Opt in to the zero-extra-JVP residual-derived projection start (`W u = b - r`,
    /// referee loop RL-N4). Leaving this unset preserves existing arithmetic bit for bit.
    pub fn with_residual_projection(
        mut self,
        config: ResidualProjectionConfig,
    ) -> CoreResult<Self> {
        config.validate()?;
        self.residual_proj = Some(ResidualProjectionState {
            basis: CurrentWProjection::new(self.n, config.projection_dim, config.reduction_gate),
            wu_scratch: vec![0.0; self.n],
            stats: ResidualProjectionStats::default(),
            config,
        });
        Ok(self)
    }

    /// Statistics of [`Self::with_residual_projection`], or zeroes when disabled.
    pub fn residual_projection_stats(&self) -> ResidualProjectionStats {
        self.residual_proj
            .as_ref()
            .map_or_else(ResidualProjectionStats::default, |p| p.stats)
    }

    /// The same client accepting every solve at the larger of its stopping
    /// test's threshold and the bound of `policy` (loop node V17). The
    /// bound follows the state of the last linearization.
    pub fn with_step_tied_tolerance(mut self, policy: StepTiedTolerance) -> Self {
        self.policy = Some(policy);
        self
    }

    /// The step-tied tolerance, if the client has one.
    pub fn step_tied_tolerance(&self) -> Option<StepTiedTolerance> {
        self.policy
    }

    /// A reader of the statistics for after the client has been boxed and
    /// moved into the driver.
    pub fn stats_handle(&self) -> KrylovStatsHandle {
        KrylovStatsHandle {
            shared: Arc::clone(&self.published),
        }
    }

    /// The statistics so far.
    pub fn stats(&self) -> KrylovStats {
        self.snapshot()
    }

    /// The stopping test.
    pub fn rule(&self) -> StageStoppingRule {
        self.rule
    }

    /// The statistics with the basis dimension of the attempt in flight
    /// folded in.
    fn snapshot(&self) -> KrylovStats {
        let mut stats = self.stats;
        if let Some(shared) = &self.shared
            && self.stage > 0
        {
            stats.basis_dim_sum += shared.last_dim;
            stats.basis_dim_attempts += 1;
        }
        stats
    }

    fn publish(&self) {
        *self
            .published
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = self.snapshot();
    }

    fn fold(&mut self, tally: &SolveTally, failed: bool) {
        let slot = self.stage.min(KRYLOV_STAGE_SLOTS - 1);
        let stats = &mut self.stats;
        stats.solves += 1;
        stats.failed_solves += u64::from(failed);
        stats.krylov_vectors += tally.krylov_vectors;
        stats.residual_jvps += tally.residual_jvps;
        stats.restart_passes += tally.passes;
        stats.max_solve_vectors = stats.max_solve_vectors.max(tally.krylov_vectors);
        stats.zero_iterate_accepts += u64::from(tally.zero_accept);
        stats.confirmation_failures += tally.confirmation_failures;
        stats.stage_krylov_vectors[slot] += tally.krylov_vectors;
        stats.stage_solves[slot] += 1;
        stats.shared_vectors += tally.shared_vectors;
        stats.shared_accepted_solves += u64::from(tally.shared_accepted);
        stats.fallback_solves += u64::from(tally.fallback);
        stats.fallback_krylov_vectors += tally.fallback_krylov_vectors;
        stats.fallback_residual_jvps += tally.fallback_residual_jvps;
        stats.policy_bound_solves += u64::from(tally.policy_bound);
        stats.line_direct_attempts += tally.line_direct_attempts;
        stats.line_direct_accepts += tally.line_direct_accepts;
        stats.line_direct_refusals += tally.line_direct_refusals;
        if let Some(shared) = &mut self.shared {
            shared.last_dim = shared.basis.dim() as u64;
            stats.basis_dim_max = stats.basis_dim_max.max(shared.last_dim);
        }
        self.stage += 1;
    }

    fn solve(
        &mut self,
        b: &mut [f64],
        counters: &mut WorkCounters,
        tally: &mut SolveTally,
    ) -> CoreResult<()> {
        if b.len() != self.n {
            return Err(CoreError::Dimension(
                "Krylov stage solve shape mismatch".into(),
            ));
        }
        let Some(jacobian) = self.jacobian.as_deref().filter(|_| self.factored) else {
            return Err(CoreError::LinearSolve(
                "the Krylov stage client has no linearization or shift".into(),
            ));
        };
        let op = StageOperator {
            jacobian,
            inv: self.inv,
            inv_diag: self.diagonal.as_ref().map(|_| self.inv_diag.as_slice()),
            line: self.line.as_ref().and_then(MolLineState::active_pc),
        };
        let b_norm = safe_l2(b);
        let mut tau = self.rule.threshold(self.inv, b_norm)?;
        if let Some(policy) = &self.policy {
            let bound = policy.bound(self.n, self.weight_floor, self.inv)?;
            if bound > tau {
                tau = bound;
                tally.policy_bound = true;
            }
        }
        if self.line.as_ref().is_some_and(MolLineState::exact_direct) {
            if b_norm <= tau {
                b.fill(0.);
                tally.zero_accept = true;
                return Ok(());
            }
            let pc = op.line.expect("direct line factor");
            tally.line_direct_attempts += 1;
            counters.direct_solve_calls += 1;
            pc.apply(b, &mut self.gmres.x)?;
            tally.residual_jvps += 1;
            let r = stage_true_residual(
                jacobian,
                self.inv,
                b,
                &self.gmres.x,
                &mut self.gmres.res,
                counters,
                ApplyCategory::Diagnostic,
            )?;
            if r.is_finite() && r <= tau && self.gmres.x.iter().all(|x| x.is_finite()) {
                b.copy_from_slice(&self.gmres.x);
                tally.line_direct_accepts += 1;
                return Ok(());
            }
            tally.line_direct_refusals += 1;
            // Never commit a refused proposal; GMRES starts from zero.
        }
        if let Some(shared) = self.shared.as_mut() {
            // The zero iterate is accepted on the right-hand side itself,
            // as the per-stage loop does before its first pass.
            if b_norm <= tau {
                b.fill(0.0);
                tally.zero_accept = true;
                return Ok(());
            }
            if shared_solve(shared, &mut self.gmres.res, &op, tau, b, counters, tally)? {
                return Ok(());
            }
            tally.fallback = true;
            let before = *tally;
            let outcome = gmres_solve(
                &mut self.gmres,
                &op,
                tau,
                b_norm,
                b,
                self.gmres_options,
                counters,
                tally,
            );
            tally.fallback_krylov_vectors = tally.krylov_vectors - before.krylov_vectors;
            tally.fallback_residual_jvps = tally.residual_jvps - before.residual_jvps;
            return outcome;
        }
        let before_passes = tally.passes;
        if let Some(proj) = self.residual_proj.as_mut() {
            if b_norm <= tau {
                b.fill(0.0);
                tally.zero_accept = true;
                return Ok(());
            }
            let pred_norm = proj.basis.project_residual_derived(
                b,
                b_norm,
                proj.config.reduction_gate,
                counters,
            );
            let exact_exit = if let Some(r0_norm) = pred_norm {
                proj.stats.projection_hits += 1;
                let start = Some((proj.basis.candidate(), proj.basis.residual(), r0_norm));
                gmres_solve_core(
                    &mut self.gmres,
                    &op,
                    tau,
                    b_norm,
                    b,
                    self.gmres_options,
                    start,
                    counters,
                    tally,
                )?
            } else {
                if proj.basis.rank() > 0 {
                    proj.stats.projection_skips += 1;
                }
                gmres_solve_core(
                    &mut self.gmres,
                    &op,
                    tau,
                    b_norm,
                    b,
                    self.gmres_options,
                    None,
                    counters,
                    tally,
                )?
            };
            if exact_exit {
                proj.stats.exact_exits += 1;
            }
            // Zero-JVP image insertion: W u = b - r where r = self.gmres.res was already computed.
            for ((wu, &bi), &ri) in proj
                .wu_scratch
                .iter_mut()
                .zip(b.iter())
                .zip(&self.gmres.res)
            {
                *wu = bi - ri;
            }
            if proj.basis.insert_known_image_guarded(
                &self.gmres.x,
                &proj.wu_scratch,
                proj.config.max_basis_amplification,
                counters,
            ) {
                proj.stats.basis_inserts += 1;
            }
            b.copy_from_slice(&self.gmres.x);
            tally.zero_accept = !exact_exit && tally.passes == before_passes;
            return Ok(());
        }
        gmres_solve(
            &mut self.gmres,
            &op,
            tau,
            b_norm,
            b,
            self.gmres_options,
            counters,
            tally,
        )?;
        tally.zero_accept = tally.passes == before_passes;
        Ok(())
    }
}

impl StageLinearSystem for KrylovStageClient {
    fn dimension(&self) -> usize {
        self.n
    }

    /// The JVP operator at `(t, y)` (the problem must supply a JVP) and,
    /// under Jacobi, the diagonal of `J`. No JVP is evaluated here.
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        _counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.linearized = false;
        self.factored = false;
        if problem.dimension != self.n {
            return Err(CoreError::Dimension(
                "Krylov stage client and problem dimensions differ".into(),
            ));
        }
        // The returned handle is dropped at once: the stored operator stays
        // uniquely owned, so the next linearization updates it in place.
        drop(problem.linearize_matrix_free_into(t, y, &mut self.jacobian)?);
        if let Some(line) = self.line.as_mut() {
            let outcome = line.refresh(t, y, &mut self.stats);
            self.publish();
            outcome?;
        }
        if let Some(diagonal) = &self.diagonal {
            diagonal(t, y, &mut self.diag_j)?;
            if !self.diag_j.iter().all(|value| value.is_finite()) {
                return Err(CoreError::NonFinite(
                    "Jacobian diagonal contains NaN/Inf".into(),
                ));
            }
        }
        if let Some(shared) = self.shared.as_mut() {
            shared.stale = true;
        }
        if let Some(policy) = &self.policy {
            self.weight_floor = policy.weight_floor(y)?;
        }
        self.linearized = true;
        self.stats.linearizations += 1;
        self.publish();
        Ok(())
    }

    /// Stores the shift, forms `1/diag(W)` under Jacobi and resets the
    /// shared basis (unless it is kept across a rejection). A line client
    /// factors its cached CSC values once and charges the factorization.
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.factored = false;
        if !(inv_h_gamma.is_finite() && inv_h_gamma > 0.0) {
            return Err(CoreError::InvalidInput(
                "the Krylov stage client needs a finite positive 1/(h gamma)".into(),
            ));
        }
        if !self.linearized {
            return Err(CoreError::LinearSolve(
                "the Krylov stage client has no linearization".into(),
            ));
        }
        if let Some(line) = self.line.as_mut() {
            line.select(inv_h_gamma, &mut self.stats);
            self.stats.line_last_axis = line.active_pc().map(|pc| pc.layout().axis);
            if let Some(i) = line.active {
                let axis = line.pcs[i].layout().axis;
                if axis < self.stats.line_axis_attempts.len() {
                    self.stats.line_axis_attempts[axis] += 1;
                }
                self.stats.line_factor_requests += 1;
                let key = (i, inv_h_gamma.to_bits());
                if line.reuse && line.key == Some(key) {
                    self.stats.line_factor_reuses += 1;
                } else {
                    line.key = None;
                    self.stats.line_factorizations += 1;
                    counters.direct_factorizations += 1;
                    let outcome = line.pcs[i].update_from_values(&line.values, inv_h_gamma);
                    if outcome.is_ok() && line.reuse {
                        line.key = Some(key);
                    }
                    if let Err(error) = outcome {
                        self.publish();
                        return Err(error);
                    }
                }
            } else {
                line.key = None;
            }
            self.publish();
        }
        if self.diagonal.is_some() {
            for (inverse, dj) in self.inv_diag.iter_mut().zip(&self.diag_j) {
                let diagonal = inv_h_gamma - dj;
                if diagonal == 0.0 || !diagonal.is_finite() {
                    return Err(CoreError::LinearSolve(
                        "Jacobi preconditioner has a zero diagonal".into(),
                    ));
                }
                *inverse = 1.0 / diagonal;
            }
        }
        let had_solves = self.stage > 0;
        if let Some(shared) = self.shared.as_mut() {
            if had_solves {
                self.stats.basis_dim_sum += shared.last_dim;
                self.stats.basis_dim_attempts += 1;
            }
            let keep = shared.options.keep_across_rejection
                && self.diagonal.is_none()
                && !shared.stale
                && shared.basis.dim() > 0;
            if keep {
                self.stats.basis_kept += 1;
            } else {
                shared.basis.reset();
            }
            shared.stale = false;
            shared.last_dim = shared.basis.dim() as u64;
        }
        if let Some(proj) = self.residual_proj.as_mut() {
            proj.basis.reset();
        }
        self.inv = inv_h_gamma;
        self.stage = 0;
        self.factored = true;
        self.stats.attempts += 1;
        self.publish();
        Ok(())
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        let mut tally = SolveTally::default();
        let outcome = self.solve(b, counters, &mut tally);
        self.fold(&tally, outcome.is_err());
        self.publish();
        outcome
    }
}

/// What a [`ResidualAuditClient`] found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResidualAuditReport {
    /// Solves checked (every solve the inner client returned `Ok` for).
    pub checks: u64,
    /// Checks whose residual exceeded the threshold, was not finite or
    /// could not be formed.
    pub failures: u64,
    /// Largest `||b - W x|| / threshold` over the checks with a positive
    /// threshold (0 before the first).
    pub max_ratio: f64,
    /// Checks with a zero threshold and a nonzero residual.
    pub zero_threshold_failures: u64,
    /// 1-based index of the first failed check (0: none).
    pub first_failure: u64,
    /// JVPs of the audit itself; never part of the run's counters.
    pub jvp_calls: u64,
}

/// A reader of a [`ResidualAuditClient`]'s report that outlives its move
/// into the driver.
#[derive(Clone, Debug)]
pub struct ResidualAuditHandle {
    shared: Arc<Mutex<ResidualAuditReport>>,
}

impl ResidualAuditHandle {
    /// The report published so far.
    pub fn snapshot(&self) -> ResidualAuditReport {
        *self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Checks the original residual of every stage solve of an inner client.
///
/// Before a solve it saves `b`; after a successful solve it forms
/// `b - W x` with its own JVP operator (linearized by itself at the same
/// state) and its own [`WorkCounters`], and tests the 2-norm against
/// [`StageStoppingRule::threshold`] of the saved `b`. The inner client's
/// arguments, results and counters are untouched, so a run with the audit
/// is the run without it, bit for bit. A failed check is recorded, not
/// raised. The problem must supply a JVP.
pub struct ResidualAuditClient<C> {
    inner: C,
    rule: StageStoppingRule,
    jacobian: Option<Arc<JvpOperator>>,
    inv: f64,
    saved: Vec<f64>,
    residual: Vec<f64>,
    counters: WorkCounters,
    report: ResidualAuditReport,
    published: Arc<Mutex<ResidualAuditReport>>,
    /// The step-tied tolerance of the audited arm, if it has one.
    policy: Option<StepTiedTolerance>,
    /// The audit's own `min_i (atol + rtol |y_i|)` at the last
    /// linearization (policy only); NaN when it could not be formed, which
    /// fails every check until the next linearization.
    weight_floor: f64,
}

impl<C: StageLinearSystem> ResidualAuditClient<C> {
    /// Wrap `inner`, checking against `rule`.
    pub fn new(inner: C, rule: StageStoppingRule) -> Self {
        let n = inner.dimension();
        Self {
            inner,
            rule,
            jacobian: None,
            inv: 0.0,
            saved: vec![0.0; n],
            residual: vec![0.0; n],
            counters: WorkCounters::default(),
            report: ResidualAuditReport::default(),
            published: Arc::new(Mutex::new(ResidualAuditReport::default())),
            policy: None,
            weight_floor: 0.0,
        }
    }

    /// The same audit checking against the larger of `rule`'s threshold and
    /// the bound of `policy` (loop node V17), with the weight floor the
    /// audit computes itself from the state it is linearized at.
    pub fn with_step_tied_tolerance(mut self, policy: StepTiedTolerance) -> Self {
        self.policy = Some(policy);
        self
    }

    /// A reader of the report for after the wrapper has been boxed.
    pub fn handle(&self) -> ResidualAuditHandle {
        ResidualAuditHandle {
            shared: Arc::clone(&self.published),
        }
    }

    /// The report so far.
    pub fn report(&self) -> ResidualAuditReport {
        self.report
    }

    /// The wrapped client.
    pub fn inner(&self) -> &C {
        &self.inner
    }

    /// The residual norm of `x` against the saved right-hand side and the
    /// threshold of that right-hand side.
    fn residual_and_threshold(&mut self, x: &[f64]) -> CoreResult<(f64, f64)> {
        let jacobian = self.jacobian.as_deref().ok_or_else(|| {
            CoreError::LinearSolve("the residual audit has no linearization".into())
        })?;
        let residual_norm = stage_true_residual(
            jacobian,
            self.inv,
            &self.saved,
            x,
            &mut self.residual,
            &mut self.counters,
            ApplyCategory::Diagnostic,
        )?;
        let mut tau = self.rule.threshold(self.inv, safe_l2(&self.saved))?;
        if let Some(policy) = &self.policy {
            let bound = policy.bound(self.saved.len(), self.weight_floor, self.inv)?;
            if bound > tau {
                tau = bound;
            }
        }
        Ok((residual_norm, tau))
    }

    fn check(&mut self, x: &[f64]) {
        self.report.checks += 1;
        let verdict = self.residual_and_threshold(x);
        self.report.jvp_calls = self.counters.jvp_calls;
        let passed = match verdict {
            Ok((residual_norm, tau)) => {
                if tau > 0.0 {
                    let ratio = residual_norm / tau;
                    if ratio.is_finite() {
                        self.report.max_ratio = self.report.max_ratio.max(ratio);
                    }
                } else if residual_norm != 0.0 {
                    self.report.zero_threshold_failures += 1;
                }
                residual_norm <= tau
            }
            Err(_) => false,
        };
        if !passed {
            self.report.failures += 1;
            if self.report.first_failure == 0 {
                self.report.first_failure = self.report.checks;
            }
        }
        *self
            .published
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = self.report;
    }
}

impl<C: StageLinearSystem> StageLinearSystem for ResidualAuditClient<C> {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }

    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner.linearize(problem, t, y, counters)?;
        drop(problem.linearize_matrix_free_into(t, y, &mut self.jacobian)?);
        if let Some(policy) = &self.policy {
            self.weight_floor = policy.weight_floor(y).unwrap_or(f64::NAN);
        }
        Ok(())
    }

    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.inner.factor(inv_h_gamma, counters)?;
        self.inv = inv_h_gamma;
        Ok(())
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        if b.len() == self.saved.len() {
            self.saved.copy_from_slice(b);
        }
        self.inner.solve_in_place(b, counters)?;
        if b.len() == self.saved.len() {
            self.check(b);
        }
        Ok(())
    }
}
