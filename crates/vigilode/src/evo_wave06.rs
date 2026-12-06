#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(clippy::needless_range_loop)]
//! Opt-in VIGILODE-EVO-v1.0 wave06 composed native consumers (`W6-C1`, `W6-C2`, `W6-C3`).
//!
//! Composes the surviving compatible mechanisms from Waves 1–5 across all three VigilODE
//! derivative-permission tiers while preserving zero hot-loop heap allocations (`VG-1`),
//! outward `directed::Interval` arithmetic reconstruction widths, transactional rejection, and `R3-TIME-01`
//! clock guards:
//! - `W6-C1` (`ComposedPeriodicAffineImexWorkspace`): `SHIFTED_STRUCTURE #03`
//!   (`ShiftedStructureCheckedPeriodicLinear`, 1D/2D/3D Shewchuk TwoSum-verified periodic
//!   Fourier shift) composed with `W5 CAUSAL_CHART CC-02` (`CausalAffineChartWorkspace`,
//!   `2 apply_l/step`, `derivative_permission = "forbidden"`).
//! - `W6-C2` (`ComposedResidualQuinticWorkspace`): `RESIDUAL_LIFT #02` (2-sweep `omega = 1`
//!   original 8-stage RODAS5P state-unit residual lift over a time-independent `ImexStiffLinear`:
//!   `SparseDirect`, `#03` Fourier, or `#11` tridiagonal band) composed with `DENSE_DEFECT #12`
//!   lazy interior-only `W_0`-double-resolvent quintic lift (`0` extra factorizations, `0` extra
//!   `J_N` JVPs, `interior_control = "off"`, `derivative_permission = "split_L_plus_nonlinear_jvp"`).
//! - `W6-C3` (`ComposedJvpDiscreteQuinticWorkspace`): strict `full_jvp_only` (`jacobian_builds == 0`)
//!   raw-`U` RODAS5P (`BorrowedShiftedJvp` + `StagedGmresWorkspace`) composing `W5 GOAL_CONSTRAINT GC-06`
//!   (`8x8` discrete-stage adjoint Krylov tolerances + causal multi-stage `B_dual` fallback) with
//!   `DENSE_DEFECT #12` `W`-filtered midpoint control + lazy interior-only `E_{1/2}^{(2)}` quintic lift
//!   and a conditional solve-residual lift diagnostic `B_{lift,krylov}`.
//!
//! `B_dual` uses a supplied frozen-J majorant model. It omits the stage-Jacobian variation
//! `Df(t_i,Y_i) - J_0`; a resolvent norm bound alone cannot certify general nonlinear or
//! time-dependent stage-error transport. The allocation/fallback remains an experimental
//! policy. `B_{lift,krylov}` addresses the two lift solves conditional on the supplied gain
//! and residual bounds, not stage propagation, truncation error or the exact ODE trajectory.
//! The outward polynomial widths similarly enclose arithmetic evaluation only.
//!
//! Research opt-in only. Does not alter VigilODE production defaults or original G0 criteria.

use crate::evo_wave04::{CheckedPeriodicDeclaration, ShiftedStructureCheckedPeriodicLinear};
use crate::evo_wave05::{
    CausalAffineChartConfig, CausalAffineChartStats, CausalAffineChartWorkspace, QuinticLiftBasis,
};
use rodas5p_core::{
    CoreError, CoreResult, LinearOperator, OperatorApplicationWork, Rodas5pCoefficients,
    WorkCounters,
    directed::{Interval, add_up, check_binary64_environment, mul_up, sub_up},
    frg_imex_algebra::{ARK4_3_6L2SA_TABLEAU, allocate_transpose_stage_tolerances},
    rodas5p_coefficients, safe_l2, scaled_error_component,
};
use rodas5p_integrators::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, DriverPartial,
    DriverStopReason, ImexSplitProblem, ImexStiffLinear, OdeProblem, SparseLinearPart,
    evo_wave03::quartic_value_and_derivative_at, represented_adaptive_end_step,
    rodas_next_step_after_attempt,
};
use rodas5p_krylov::{StagedGmresConfig, StagedGmresWorkspace, solve_staged_gmres};
use serde::Serialize;
use std::time::Instant;

/// Per-phase nanosecond breakdown for diagnostic dense-row cache cost attribution.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct DenseCachePhaseNanos {
    /// Stage computation, residual sweeps / causal fallback, and endpoint error norm.
    pub stage_and_replay_ns: u128,
    /// Building the completed-stage `dense_rows` cache (`0` when `USE_ROW_CACHE == false`).
    pub row_formation_ns: u128,
    /// Midpoint probe evaluation and optional quintic lift linear solves.
    pub midpoint_lift_ns: u128,
    /// Phase A sample verification and outward interval evaluation over requested interior times.
    pub consumer_eval_load_ns: u128,
    /// Phase B verified sample commit into caller output slices.
    pub output_commit_ns: u128,
    /// Number of `refresh_dense_rows_*` calls executed.
    pub refresh_calls: u64,
    /// Number of per-component dense-row reads executed across midpoint/Phase A/Phase B.
    pub dense_row_reads: u64,
}

/// Driver identifier for `W6-C1` (`w6-ss03-cc02`).
pub const EVO_W6_C1_DRIVER_ID: &str = "evo-w6-ss03-cc02-periodic-affine";
/// Driver identifier for `W6-C1` ablation (`w6-ss03-only`).
pub const EVO_W6_C1_SS03_ONLY_DRIVER_ID: &str = "evo-w6-ss03-only-periodic-identity";
/// Driver identifier for `W6-C2` (`w6-rl02-dd12`).
pub const EVO_W6_C2_DRIVER_ID: &str = "evo-w6-rl02-dd12-residual-quintic";
/// Driver identifier for `W6-C2` seed (`rl-seed`).
pub const EVO_W6_C2_SEED_DRIVER_ID: &str = "evo-w6-rl-seed-quartic";
/// Driver identifier for `W6-C2` ablation (`w6-rl02-only`).
pub const EVO_W6_C2_RL02_ONLY_DRIVER_ID: &str = "evo-w6-rl02-only-quartic";
/// Driver identifier for `W6-C2` control (`w6-rl04-control`).
pub const EVO_W6_C2_RL06_CTRL_DRIVER_ID: &str = "evo-w6-rl06-one-sweep-quintic";
/// Driver identifier for `W6-C3` (`w6-dd12-gc06`).
pub const EVO_W6_C3_DRIVER_ID: &str = "evo-w6-dd12-gc06-jvp-discrete-quintic";
/// Driver identifier for `W6-C3` seed (`dd-seed-jvp`).
pub const EVO_W6_C3_SEED_DRIVER_ID: &str = "evo-w6-dd-seed-jvp-uniform-quartic";
/// Driver identifier for `W6-C3` ablation (`w6-dd12-jvp-uniform`).
pub const EVO_W6_C3_DD12_UNIFORM_DRIVER_ID: &str = "evo-w6-dd12-jvp-uniform-quintic";
/// Driver identifier for `W6-C3` ablation (`w6-ddseed-gc06`).
pub const EVO_W6_C3_DDSEED_GC06_DRIVER_ID: &str = "evo-w6-ddseed-gc06-jvp-quartic";

/// Safe outward upper bound for `max_{[0,1]} |2 * gamma * Q_stiff(theta)| = 0.57026888`.
pub const W6_C_Q_UPPER: f64 = 0.5703;
/// Safe outward upper bound for `max_{[0,1]} |B_5(theta)| = 16 / (25 * sqrt(5)) = 0.28621670`.
pub const W6_C_B5_UPPER: f64 = 0.2863;

/// Borrowed time-derivative callback signature `df/dt(t, y, out)` for split IMEX-Rosenbrock problems.
pub type SplitDfDtRef<'a> = &'a dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()>;

const RODAS_STAGES: usize = 8;

// ============================================================================
// Shared Zero-Alloc Attempt Errors, Clock Guards & Sound Outward Intervals
// ============================================================================

enum StepAttemptError {
    Retryable(AdaptiveFailureKind),
    FatalCallback,
    Fatal(CoreError),
}

impl From<CoreError> for StepAttemptError {
    #[inline(always)]
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::NonFinite(_) => Self::Retryable(AdaptiveFailureKind::NonFinite),
            CoreError::LinearSolve(_) => Self::Retryable(AdaptiveFailureKind::LinearSolve),
            CoreError::NonlinearSolve(_) => Self::Retryable(AdaptiveFailureKind::NonlinearSolve),
            CoreError::FatalCallback(_) => Self::FatalCallback,
            other => Self::Fatal(other),
        }
    }
}

type AttemptResult<T> = Result<T, StepAttemptError>;

#[inline(always)]
fn book_retryable_failure(kind: AdaptiveFailureKind, counters: &mut WorkCounters) {
    counters.rejected_steps += 1;
    match kind {
        AdaptiveFailureKind::LocalError => counters.local_error_failures += 1,
        AdaptiveFailureKind::LinearSolve => counters.linear_solve_failures += 1,
        AdaptiveFailureKind::NonlinearSolve => counters.nonlinear_solve_failures += 1,
        AdaptiveFailureKind::NonFinite => counters.nonfinite_step_failures += 1,
    }
}

fn validate_requested_times(t0: f64, tf: f64, requested_times: &[f64]) -> CoreResult<()> {
    if !t0.is_finite() || !tf.is_finite() || tf < t0 {
        return Err(CoreError::InvalidInput(
            "integration span (t0, tf) must be finite with tf >= t0".into(),
        ));
    }
    if requested_times.is_empty() {
        return Err(CoreError::InvalidInput(
            "requested_times must be non-empty".into(),
        ));
    }
    let mut prev = f64::NEG_INFINITY;
    for &tq in requested_times {
        if !tq.is_finite() || tq < t0 || tq > tf || tq < prev {
            return Err(CoreError::InvalidInput(
                "requested_times must be finite, sorted ascending, and within [t0, tf]".into(),
            ));
        }
        prev = tq;
    }
    if requested_times[0] != t0 {
        return Err(CoreError::InvalidInput(
            "requested_times[0] must match t0".into(),
        ));
    }
    if requested_times[requested_times.len() - 1] != tf {
        return Err(CoreError::InvalidInput(
            "requested_times[last] must match tf".into(),
        ));
    }
    Ok(())
}

fn validate_output_buffers(
    n: usize,
    m: usize,
    out_states: &[Vec<f64>],
    final_state_out: &[f64],
) -> CoreResult<()> {
    if out_states.len() != m {
        return Err(CoreError::Dimension(
            "out_states length must equal requested_times length".into(),
        ));
    }
    if final_state_out.len() != n {
        return Err(CoreError::Dimension(
            "final_state_out length must equal problem dimension".into(),
        ));
    }
    for row in out_states {
        if row.len() != n {
            return Err(CoreError::Dimension(
                "out_states row length must equal problem dimension".into(),
            ));
        }
    }
    Ok(())
}

#[inline(always)]
fn outward_theta_interval(tq: f64, t: f64, step_h: f64) -> AttemptResult<Interval> {
    let dt = Interval::point(tq)?.sub(Interval::point(t)?)?;
    let h_iv = Interval::point(step_h)?;
    let raw = dt.div(h_iv)?;
    let lo = raw.lo.clamp(0.0, 1.0);
    let hi = raw.hi.clamp(lo, 1.0);
    Ok(Interval::new(lo, hi)?)
}

#[inline(always)]
fn outward_quartic_interval(
    y_old: f64,
    y_new: f64,
    [d0, d1, d2]: [f64; 3],
    theta_iv: Interval,
) -> AttemptResult<Interval> {
    let one = Interval::point(1.0)?;
    let omt = one.sub(theta_iv)?;
    let inner = Interval::point(d1)?.add(theta_iv.mul(Interval::point(d2)?)?)?;
    let poly = Interval::point(d0)?.add(theta_iv.mul(inner)?)?;
    let term_new = Interval::point(y_new)?.add(omt.mul(poly)?)?;
    let res = omt
        .mul(Interval::point(y_old)?)?
        .add(theta_iv.mul(term_new)?)?;
    Ok(res)
}

#[inline(always)]
fn outward_quintic_width(
    basis: &QuinticLiftBasis,
    y_old: f64,
    y_new: f64,
    d: [f64; 3],
    e_half: f64,
    e_half_2: f64,
    theta_iv: Interval,
) -> AttemptResult<f64> {
    let p4_iv = outward_quartic_interval(y_old, y_new, d, theta_iv)?;
    let one = Interval::point(1.0)?;
    let omt = one.sub(theta_iv)?;
    let th2 = theta_iv.mul(theta_iv)?;
    let th4 = th2.mul(th2)?;
    let d_poly = basis.d_inf_iv[0]
        .add(theta_iv.mul(basis.d_inf_iv[1].add(theta_iv.mul(basis.d_inf_iv[2])?)?)?)?;
    let s4_iv = theta_iv
        .mul(omt)?
        .mul(d_poly)?
        .add(theta_iv.sub(th4)?.div(Interval::point(24.0)?)?)?;
    let q_iv = Interval::point(-2.0 * basis.gamma)?
        .mul(s4_iv)?
        .div(basis.s4_half_interval)?;
    let de_iv = Interval::point(e_half)?.sub(Interval::point(e_half_2)?)?;
    let b5_iv = Interval::point(32.0)?
        .mul(th2)?
        .mul(omt.mul(omt)?)?
        .mul(theta_iv.sub(Interval::point(0.5)?)?)?;
    let p5_iv = p4_iv
        .add(q_iv.mul(de_iv)?)?
        .sub(b5_iv.mul(Interval::point(e_half_2)?)?)?;
    let width = sub_up(p5_iv.hi, p5_iv.lo)?;
    if !width.is_finite() {
        return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
    }
    Ok(width.max(0.0))
}

#[inline(always)]
fn outward_quartic_width(
    y_old: f64,
    y_new: f64,
    d: [f64; 3],
    theta_iv: Interval,
) -> AttemptResult<f64> {
    let iv = outward_quartic_interval(y_old, y_new, d, theta_iv)?;
    let width = sub_up(iv.hi, iv.lo)?;
    if !width.is_finite() {
        return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
    }
    Ok(width.max(0.0))
}

#[inline(always)]
fn has_interior_sample(requested_times: &[f64], next_sample: usize, t: f64, t_next: f64) -> bool {
    let mut scan = next_sample;
    let upper = t_next;
    while scan < requested_times.len() {
        let tq = requested_times[scan];
        if tq > upper {
            break;
        }
        let is_end = tq == t_next;
        let is_start = tq <= t;
        if !is_end && !is_start {
            return true;
        }
        scan += 1;
    }
    false
}

#[inline(always)]
fn outward_krylov_lift_majorant(r1_norm: f64, r2_norm: f64, kappa: f64) -> AttemptResult<f64> {
    let cq = Interval::point(W6_C_Q_UPPER)?;
    let cb5 = Interval::point(W6_C_B5_UPPER)?;
    let k = Interval::point(kappa.max(1.0))?;
    let k2 = k.mul(k)?;
    let coeff1 = cq.mul(k.add(k2)?)?.add(cb5.mul(k2)?)?;
    let coeff2 = cq.add(cb5)?.mul(k)?;
    let t1 = mul_up(coeff1.hi.max(0.0), r1_norm.max(0.0))?;
    let t2 = mul_up(coeff2.hi.max(0.0), r2_norm.max(0.0))?;
    let total = add_up(t1, t2)?;
    if !total.is_finite() {
        return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
    }
    Ok(total.max(0.0))
}

// ============================================================================
// 1. W6-C1 (`w6-ss03-cc02`): Checked-Periodic Fourier #03 + Causal Affine CC-02
// ============================================================================

/// Configuration for `W6-C1` (`ComposedPeriodicAffineImexWorkspace`).
#[derive(Clone, Debug)]
pub struct ComposedPeriodicAffineImexConfig {
    /// Underlying `CAUSAL_CHART` configuration (`CC-02` affine or `CC-seed` identity).
    pub chart: CausalAffineChartConfig,
}

impl ComposedPeriodicAffineImexConfig {
    /// Candidate `W6-C1` (`w6-ss03-cc02`): checked-periodic Fourier `#03` + causal affine chart `CC-02`.
    pub fn candidate_w6_c1() -> Self {
        Self {
            chart: CausalAffineChartConfig::candidate_02_affine(),
        }
    }

    /// Ablation `w6-ss03-only`: checked-periodic Fourier `#03` + identity chart.
    pub fn ablation_ss03_only() -> Self {
        Self {
            chart: CausalAffineChartConfig::seed_identity(),
        }
    }
}

/// Statistics for `W6-C1` (`ComposedPeriodicAffineImexWorkspace`), stack-only (`Copy`-friendly).
#[derive(Clone, Debug, Default, Serialize)]
pub struct ComposedPeriodicAffineImexStats {
    /// Underlying causal affine chart statistics.
    pub chart: CausalAffineChartStats,
    /// Number of spatial axes (`1..=3`).
    pub periodic_dims: usize,
    /// Verified periodic grid cells along each axis (unused axes zeroed).
    pub periodic_cells: [usize; 3],
    /// Number of checked-periodic linear shift setups executed.
    pub periodic_shift_setups: usize,
}

/// Result for `W6-C1` (`ComposedPeriodicAffineImexWorkspace`).
#[derive(Clone, Debug)]
pub struct ComposedPeriodicAffineImexResult {
    /// Final reached time.
    pub final_time: f64,
    /// Final state vector.
    pub final_state: Vec<f64>,
    /// Deterministic work counters.
    pub counters: WorkCounters,
    /// Composed solver statistics.
    pub stats: ComposedPeriodicAffineImexStats,
    /// Partial driver termination metadata if stopped early.
    pub partial: Option<DriverPartial>,
    /// Driver identifier string.
    pub driver: &'static str,
}

/// Composed `W6-C1` (`#03` checked-periodic Fourier + `W5 CC-02` causal affine chart) workspace.
pub struct ComposedPeriodicAffineImexWorkspace {
    linear: ShiftedStructureCheckedPeriodicLinear,
    chart: CausalAffineChartWorkspace,
    periodic_dims: usize,
    periodic_cells: [usize; 3],
    is_affine: bool,
}

impl ComposedPeriodicAffineImexWorkspace {
    /// Construct a `W6-C1` workspace after verifying exact TwoSum periodic balance on `lp`.
    pub fn new(
        lp: &SparseLinearPart,
        decl: &CheckedPeriodicDeclaration,
        config: ComposedPeriodicAffineImexConfig,
    ) -> CoreResult<Self> {
        check_binary64_environment()?;
        if decl.cells.is_empty() || decl.cells.len() > 3 || decl.cells.len() != decl.rates.len() {
            return Err(CoreError::InvalidInput(
                "W6-C1 CheckedPeriodicDeclaration requires 1..=3 axes with matching rates".into(),
            ));
        }
        let linear = ShiftedStructureCheckedPeriodicLinear::new(lp, decl)?;
        let n = linear.dimension();
        let is_affine = matches!(
            config.chart.mode,
            crate::evo_wave05::CausalChartMode::AffineCausal
        );
        let chart = CausalAffineChartWorkspace::new(n, config.chart)?;
        let mut periodic_cells = [0_usize; 3];
        for (idx, &c) in decl.cells.iter().enumerate() {
            periodic_cells[idx] = c;
        }
        Ok(Self {
            linear,
            chart,
            periodic_dims: decl.cells.len(),
            periodic_cells,
            is_affine,
        })
    }

    /// Reset numeric state for reuse benchmarking without reallocating buffers or FFT plans.
    pub fn reset_for_reuse(&mut self) {
        self.linear.reset_numeric_state();
        self.chart.reset_for_reuse();
    }

    /// Integrate into preallocated output buffers with zero hot-loop heap allocations.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn integrate_sampled_into(
        &mut self,
        problem: &ImexSplitProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
    ) -> CoreResult<(
        f64,
        WorkCounters,
        ComposedPeriodicAffineImexStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        let (final_time, counters, chart_stats, partial, _inner_driver) =
            self.chart.integrate_sampled_into(
                problem,
                &mut self.linear,
                t_span,
                y0,
                requested_times,
                adaptive,
                out_states,
                final_state_out,
            )?;
        let driver = if self.is_affine {
            EVO_W6_C1_DRIVER_ID
        } else {
            EVO_W6_C1_SS03_ONLY_DRIVER_ID
        };
        let stats = ComposedPeriodicAffineImexStats {
            chart: chart_stats,
            periodic_dims: self.periodic_dims,
            periodic_cells: self.periodic_cells,
            periodic_shift_setups: counters.direct_factorizations as usize,
        };
        Ok((final_time, counters, stats, partial, driver))
    }

    /// Allocate output buffers and integrate on `requested_times`.
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
    ) -> CoreResult<(ComposedPeriodicAffineImexResult, Vec<Vec<f64>>)> {
        let n = self.linear.dimension();
        let mut out_states = vec![vec![0.0_f64; n]; requested_times.len()];
        let mut final_state = vec![0.0_f64; n];
        let (final_time, counters, stats, partial, driver) = self.integrate_sampled_into(
            problem,
            t_span,
            y0,
            requested_times,
            adaptive,
            &mut out_states,
            &mut final_state,
        )?;
        Ok((
            ComposedPeriodicAffineImexResult {
                final_time,
                final_state,
                counters,
                stats,
                partial,
                driver,
            },
            out_states,
        ))
    }
}

// ============================================================================
// 2. W6-C2 (`w6-rl02-dd12`): Residual Lift #02 + Lazy W_0 Quintic Lift #12
// ============================================================================

/// Configuration for `W6-C2` (`ComposedResidualQuinticWorkspace`).
#[derive(Clone, Debug, Serialize)]
pub struct ComposedResidualQuinticConfig {
    /// Number of original-stage residual correction sweeps (`0` = seed, `1` = `#06`, `2` = `#02`).
    pub sweeps: usize,
    /// Relaxation parameter (`1.0` for `#02`/`#06`).
    pub relaxation: f64,
    /// Enable lazy interior-only `W_0`-double-resolvent quintic lift (`#12`).
    pub enable_quintic_lift: bool,
    /// Linear solver tolerance factor relative to `rtol`.
    pub linear_rtol_factor: f64,
    /// Maximum allowed sweep residual growth before step rejection.
    pub max_residual_growth_factor: f64,
}

impl ComposedResidualQuinticConfig {
    /// Official seed `rl-seed` (`sweeps = 0`, quartic dense).
    pub fn seed_rl() -> Self {
        Self {
            sweeps: 0,
            relaxation: 1.0,
            enable_quintic_lift: false,
            linear_rtol_factor: 1.0e-3,
            max_residual_growth_factor: 10.0,
        }
    }

    /// Ablation `w6-rl02-only` (`sweeps = 2`, quartic dense).
    pub fn ablation_rl02_only() -> Self {
        Self {
            sweeps: 2,
            relaxation: 1.0,
            enable_quintic_lift: false,
            linear_rtol_factor: 1.0e-3,
            max_residual_growth_factor: 10.0,
        }
    }

    /// Control `w6-rl04-control` (`#06`, `sweeps = 1`, quintic lift on).
    pub fn control_rl06_quintic() -> Self {
        Self {
            sweeps: 1,
            relaxation: 1.0,
            enable_quintic_lift: true,
            linear_rtol_factor: 1.0e-3,
            max_residual_growth_factor: 10.0,
        }
    }

    /// Candidate `W6-C2` (`w6-rl02-dd12`, `sweeps = 2`, `omega = 1`, lazy `W_0`-quintic lift on).
    pub fn candidate_w6_c2() -> Self {
        Self {
            sweeps: 2,
            relaxation: 1.0,
            enable_quintic_lift: true,
            linear_rtol_factor: 1.0e-3,
            max_residual_growth_factor: 10.0,
        }
    }

    /// Validate configuration parameters before integration.
    pub fn validate(&self) -> CoreResult<()> {
        if !(self.relaxation.is_finite() && self.relaxation > 0.0 && self.relaxation <= 2.0) {
            return Err(CoreError::InvalidInput(
                "W6-C2 relaxation must be finite and in (0, 2]".into(),
            ));
        }
        if !(self.linear_rtol_factor.is_finite() && self.linear_rtol_factor > 0.0) {
            return Err(CoreError::InvalidInput(
                "W6-C2 linear_rtol_factor must be finite and positive".into(),
            ));
        }
        if !(self.max_residual_growth_factor.is_finite() && self.max_residual_growth_factor >= 1.0)
        {
            return Err(CoreError::InvalidInput(
                "W6-C2 max_residual_growth_factor must be >= 1.0".into(),
            ));
        }
        Ok(())
    }

    fn driver_id(&self) -> &'static str {
        match (self.sweeps, self.enable_quintic_lift) {
            (0, false) => EVO_W6_C2_SEED_DRIVER_ID,
            (2, false) => EVO_W6_C2_RL02_ONLY_DRIVER_ID,
            (1, true) => EVO_W6_C2_RL06_CTRL_DRIVER_ID,
            _ => EVO_W6_C2_DRIVER_ID,
        }
    }
}

/// Statistics for `W6-C2` (`ComposedResidualQuinticWorkspace`).
#[derive(Clone, Debug, Default, Serialize)]
pub struct ComposedResidualQuinticStats {
    /// Total residual correction sweeps completed across all attempts.
    pub total_sweeps_executed: usize,
    /// Number of accepted steps with interior requested output times where lazy `W_0`-quintic lift ran.
    pub lazy_interior_lift_steps: usize,
    /// Number of `W_0` back-solves used for interior quintic lift (`2 * lazy_interior_lift_steps`).
    pub lazy_interior_w0_solves: usize,
    /// Maximum outward arithmetic reconstruction width for emitted stored-polynomial samples.
    /// Does not enclose the exact ODE solution or include truncation error.
    pub max_outward_dense_width: f64,
    /// Number of sweep-divergence step rejections.
    pub sweep_divergence_rejections: usize,
    /// Total step attempts executed.
    pub attempts: usize,
    /// Total accepted steps.
    pub accepted_steps: usize,
    /// Total rejected steps.
    pub rejected_steps: usize,
    /// Total emitted requested output samples.
    pub emitted_samples: usize,
}

/// Result for `W6-C2` (`ComposedResidualQuinticWorkspace`).
#[derive(Clone, Debug)]
pub struct ComposedResidualQuinticResult {
    /// Final reached time.
    pub final_time: f64,
    /// Final state vector.
    pub final_state: Vec<f64>,
    /// Deterministic work counters.
    pub counters: WorkCounters,
    /// Composed solver statistics.
    pub stats: ComposedResidualQuinticStats,
    /// Partial termination metadata if stopped early.
    pub partial: Option<DriverPartial>,
    /// Driver identifier string.
    pub driver: &'static str,
}

/// Composed `W6-C2` (`#02` 2-sweep `RESIDUAL_LIFT` + `#12` lazy `W_0`-double-resolvent quintic lift) workspace.
pub struct ComposedResidualQuinticWorkspace {
    n: usize,
    config: ComposedResidualQuinticConfig,
    coeffs: &'static Rodas5pCoefficients,
    basis: QuinticLiftBasis,
    dense_d: [[f64; RODAS_STAGES]; 3],
    // Completed-stage rows only; rebuilt after the last correction/replay.
    dense_rows: Vec<[f64; 3]>,
    #[cfg(test)]
    dense_rows_reference: bool,
    #[cfg(test)]
    dense_rows_builds: usize,
    y_cur: Vec<f64>,
    y_trial: Vec<f64>,
    err_buf: Vec<f64>,
    ft0_buf: Vec<f64>,
    y_stage: Vec<f64>,
    gmix: Vec<f64>,
    fy_buf: Vec<f64>,
    ly_buf: Vec<f64>,
    jn_buf: Vec<f64>,
    rhs_buf: Vec<f64>,
    k_stages: [Vec<f64>; RODAS_STAGES],
    r_stages: [Vec<f64>; RODAS_STAGES],
    dk_stages: [Vec<f64>; RODAS_STAGES],
    probe_state: Vec<f64>,
    e_half: Vec<f64>,
    e_half_2: Vec<f64>,
}

impl ComposedResidualQuinticWorkspace {
    /// Construct a preallocated `W6-C2` workspace for state dimension `dimension`.
    pub fn new(dimension: usize, config: ComposedResidualQuinticConfig) -> CoreResult<Self> {
        Self::new_with_dense_rows(dimension, config, true)
    }

    /// Construct a `W6-C2` workspace for phase-decomposed cache probing, optionally omitting
    /// the `dense_rows` allocation to measure exact pre-cache fresh setup cost.
    #[doc(hidden)]
    pub fn new_for_phase_probe(
        dimension: usize,
        config: ComposedResidualQuinticConfig,
        allocate_dense_rows: bool,
    ) -> CoreResult<Self> {
        Self::new_with_dense_rows(dimension, config, allocate_dense_rows)
    }

    fn new_with_dense_rows(
        dimension: usize,
        config: ComposedResidualQuinticConfig,
        allocate_dense_rows: bool,
    ) -> CoreResult<Self> {
        check_binary64_environment()?;
        if dimension == 0 {
            return Err(CoreError::InvalidInput(
                "ComposedResidualQuinticWorkspace requires positive dimension".into(),
            ));
        }
        config.validate()?;
        let coeffs = rodas5p_coefficients()?;
        if coeffs.stages() != RODAS_STAGES {
            return Err(CoreError::Coefficients(
                "RODAS5P stage count mismatch".into(),
            ));
        }
        let basis = QuinticLiftBasis::from_rodas5p()?;
        let mut dense_d = [[0.0_f64; RODAS_STAGES]; 3];
        for r in 0..3 {
            for j in 0..RODAS_STAGES {
                dense_d[r][j] = coeffs.dense_d[(r, j)];
            }
        }
        Ok(Self {
            n: dimension,
            config,
            coeffs,
            basis,
            dense_d,
            dense_rows: if allocate_dense_rows {
                vec![[0.0; 3]; dimension]
            } else {
                Vec::new()
            },
            #[cfg(test)]
            dense_rows_reference: false,
            #[cfg(test)]
            dense_rows_builds: 0,
            y_cur: vec![0.0; dimension],
            y_trial: vec![0.0; dimension],
            err_buf: vec![0.0; dimension],
            ft0_buf: vec![0.0; dimension],
            y_stage: vec![0.0; dimension],
            gmix: vec![0.0; dimension],
            fy_buf: vec![0.0; dimension],
            ly_buf: vec![0.0; dimension],
            jn_buf: vec![0.0; dimension],
            rhs_buf: vec![0.0; dimension],
            k_stages: std::array::from_fn(|_| vec![0.0; dimension]),
            r_stages: std::array::from_fn(|_| vec![0.0; dimension]),
            dk_stages: std::array::from_fn(|_| vec![0.0; dimension]),
            probe_state: vec![0.0; dimension],
            e_half: vec![0.0; dimension],
            e_half_2: vec![0.0; dimension],
        })
    }

    /// Reset transient state for reuse benchmarking without heap allocations.
    pub fn reset_for_reuse(&mut self) {}

    fn refresh_dense_rows_k(&mut self) {
        for component in 0..self.n {
            self.dense_rows[component] = self.compute_dense_rows_k(component);
        }
        #[cfg(test)]
        {
            self.dense_rows_builds += 1;
        }
    }

    #[inline(always)]
    fn dense_rows_k(&self, q: usize) -> [f64; 3] {
        #[cfg(test)]
        if self.dense_rows_reference {
            return self.compute_dense_rows_k(q);
        }
        self.dense_rows[q]
    }

    #[inline(always)]
    fn dense_rows_k_mode<const USE_ROW_CACHE: bool>(&self, q: usize) -> [f64; 3] {
        if USE_ROW_CACHE {
            self.dense_rows_k(q)
        } else {
            self.compute_dense_rows_k(q)
        }
    }

    #[inline(always)]
    fn compute_dense_rows_k(&self, q: usize) -> [f64; 3] {
        let mut d0 = 0.0_f64;
        let mut d1 = 0.0_f64;
        let mut d2 = 0.0_f64;
        for j in 0..RODAS_STAGES {
            let kj = self.k_stages[j][q];
            d0 += self.dense_d[0][j] * kj;
            d1 += self.dense_d[1][j] * kj;
            d2 += self.dense_d[2][j] * kj;
        }
        [d0, d1, d2]
    }

    #[allow(clippy::too_many_arguments)]
    fn try_step_internal(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<SplitDfDtRef<'_>>,
        t: f64,
        h: f64,
        rtol: f64,
        atol: f64,
        counters: &mut WorkCounters,
        stats: &mut ComposedResidualQuinticStats,
    ) -> AttemptResult<(f64, f64)> {
        let n = self.n;
        let c = self.coeffs;
        let shift = h * c.gamma;
        if !(shift.is_finite() && shift > 0.0) {
            return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
        }
        if let Some(ft_cb) = df_dt {
            counters.ft_calls += 1;
            ft_cb(t, &self.y_cur, &mut self.ft0_buf)?;
            if !self.ft0_buf.iter().all(|v| v.is_finite()) {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
        } else {
            self.ft0_buf.fill(0.0);
        }
        // The admitted fixed-L backend owns its preparation/cache identity across calls.
        // Always delegate, including backend swaps and retries after a failed prepare.
        linear.prepare_shifted(t, shift, counters)?;
        let tol_factor = (self.config.linear_rtol_factor * rtol).clamp(1.0e-13, 1.0e-6);

        // Predictor K^(0) using W_0 = I - h * gamma * L only (exact match to evo_wave01).
        for i in 0..RODAS_STAGES {
            self.y_stage.copy_from_slice(&self.y_cur);
            self.gmix.fill(0.0);
            for j in 0..i {
                let al_ij = c.alpha[(i, j)];
                let ga_ij = c.gamma_matrix[(i, j)];
                let kj = &self.k_stages[j];
                if al_ij != 0.0 {
                    for q in 0..n {
                        self.y_stage[q] += al_ij * kj[q];
                    }
                }
                if ga_ij != 0.0 {
                    for q in 0..n {
                        self.gmix[q] += ga_ij * kj[q];
                    }
                }
            }
            let ti = t + c.c[i] * h;
            problem.eval_nonlinear_into(ti, &self.y_stage, &mut self.fy_buf, counters)?;
            linear.apply_l(ti, &self.y_stage, &mut self.ly_buf, counters)?;
            for q in 0..n {
                self.rhs_buf[q] = h * (self.fy_buf[q] + self.ly_buf[q]);
            }
            if i > 0 {
                linear.apply_l(t, &self.gmix, &mut self.ly_buf, counters)?;
                for q in 0..n {
                    self.rhs_buf[q] += h * self.ly_buf[q];
                }
            }
            if df_dt.is_some() {
                let h2g = h * h * c.gamma_rows[i];
                for q in 0..n {
                    self.rhs_buf[q] += h2g * self.ft0_buf[q];
                }
            }
            let tol = tol_factor * safe_l2(&self.rhs_buf).max(atol);
            linear.solve_shifted_into(&self.rhs_buf, &mut self.k_stages[i], tol, counters)?;
            if !self.k_stages[i].iter().all(|v| v.is_finite()) {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
        }

        // Residual correction sweeps on the exact original 8-stage RODAS5P target A(K*) = b.
        let mut prev_res_norm = f64::INFINITY;
        for sweep in 0..self.config.sweeps {
            let mut max_res_i = 0.0_f64;
            for i in 0..RODAS_STAGES {
                self.y_stage.copy_from_slice(&self.y_cur);
                self.gmix.fill(0.0);
                for j in 0..i {
                    let al_ij = c.alpha[(i, j)];
                    let ga_ij = c.gamma_matrix[(i, j)];
                    let kj = &self.k_stages[j];
                    if al_ij != 0.0 {
                        for q in 0..n {
                            self.y_stage[q] += al_ij * kj[q];
                        }
                    }
                    if ga_ij != 0.0 {
                        for q in 0..n {
                            self.gmix[q] += ga_ij * kj[q];
                        }
                    }
                }
                let ti = t + c.c[i] * h;
                problem.eval_nonlinear_into(ti, &self.y_stage, &mut self.fy_buf, counters)?;
                linear.apply_l(ti, &self.y_stage, &mut self.ly_buf, counters)?;
                let r_i = &mut self.r_stages[i];
                for q in 0..n {
                    r_i[q] = h * (self.fy_buf[q] + self.ly_buf[q]);
                }
                if i > 0 {
                    linear.apply_l(t, &self.gmix, &mut self.ly_buf, counters)?;
                    problem.eval_nonlinear_jvp_into(
                        t,
                        &self.y_cur,
                        &self.gmix,
                        &mut self.jn_buf,
                        counters,
                    )?;
                    for q in 0..n {
                        r_i[q] += h * (self.ly_buf[q] + self.jn_buf[q]);
                    }
                }
                if df_dt.is_some() {
                    let h2g = h * h * c.gamma_rows[i];
                    for q in 0..n {
                        r_i[q] += h2g * self.ft0_buf[q];
                    }
                }
                linear.apply_l(t, &self.k_stages[i], &mut self.ly_buf, counters)?;
                problem.eval_nonlinear_jvp_into(
                    t,
                    &self.y_cur,
                    &self.k_stages[i],
                    &mut self.jn_buf,
                    counters,
                )?;
                let ki = &self.k_stages[i];
                for q in 0..n {
                    r_i[q] -= ki[q] - shift * (self.ly_buf[q] + self.jn_buf[q]);
                }
                let rn = safe_l2(r_i);
                if !rn.is_finite() {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
                max_res_i = max_res_i.max(rn);
            }

            let res_floor = 1.0e-10 * safe_l2(&self.y_cur).max(atol).max(1.0);
            if sweep > 0
                && prev_res_norm > 0.0
                && max_res_i > res_floor
                && max_res_i > self.config.max_residual_growth_factor * prev_res_norm
            {
                stats.sweep_divergence_rejections += 1;
                return Err(StepAttemptError::Retryable(
                    AdaptiveFailureKind::NonlinearSolve,
                ));
            }
            prev_res_norm = max_res_i;

            for i in 0..RODAS_STAGES {
                self.rhs_buf.copy_from_slice(&self.r_stages[i]);
                if i > 0 {
                    self.gmix.fill(0.0);
                    for j in 0..i {
                        let coeff = c.alpha[(i, j)] + c.gamma_matrix[(i, j)];
                        if coeff != 0.0 {
                            let dkj = &self.dk_stages[j];
                            for q in 0..n {
                                self.gmix[q] += coeff * dkj[q];
                            }
                        }
                    }
                    linear.apply_l(t, &self.gmix, &mut self.ly_buf, counters)?;
                    for q in 0..n {
                        self.rhs_buf[q] += h * self.ly_buf[q];
                    }
                }
                let tol = tol_factor * safe_l2(&self.rhs_buf).max(atol);
                linear.solve_shifted_into(&self.rhs_buf, &mut self.dk_stages[i], tol, counters)?;
                if !self.dk_stages[i].iter().all(|v| v.is_finite()) {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
            }

            let omega = self.config.relaxation;
            for i in 0..RODAS_STAGES {
                let ki = &mut self.k_stages[i];
                let dki = &self.dk_stages[i];
                for q in 0..n {
                    ki[q] += omega * dki[q];
                }
            }
            stats.total_sweeps_executed += 1;
        }

        // Distinct RODAS5P main (`b`) and embedded (`btilde`) readouts.
        self.y_trial.copy_from_slice(&self.y_cur);
        self.err_buf.fill(0.0);
        for i in 0..RODAS_STAGES {
            let bi = c.b[i];
            let bti = c.btilde[i];
            let ki = &self.k_stages[i];
            for q in 0..n {
                self.y_trial[q] += bi * ki[q];
                self.err_buf[q] += bti * ki[q];
            }
        }
        if !self.y_trial.iter().all(|v| v.is_finite()) {
            return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
        }

        let mut sum_sq = 0.0_f64;
        for q in 0..n {
            let scale = atol + rtol * self.y_cur[q].abs().max(self.y_trial[q].abs());
            let z = scaled_error_component(self.err_buf[q], scale);
            sum_sq += z * z;
        }
        let err = (sum_sq / (n as f64)).sqrt();
        Ok((err, tol_factor))
    }

    /// Execute a single fixed-`h` `RESIDUAL_LIFT` step (verifies bit-identity against `evo_wave01::ResidualLiftWorkspace`).
    #[allow(clippy::too_many_arguments)]
    pub fn single_step_for_parity(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<SplitDfDtRef<'_>>,
        t: f64,
        h: f64,
        y: &[f64],
        rtol: f64,
        atol: f64,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        let n = self.n;
        if problem.dimension != n || linear.dimension() != n || y.len() != n || y_out.len() != n {
            return Err(CoreError::Dimension(
                "ComposedResidualQuinticWorkspace::single_step_for_parity dimension mismatch"
                    .into(),
            ));
        }
        if !linear.is_time_independent() {
            return Err(CoreError::InvalidInput(
                "ComposedResidualQuinticWorkspace requires a time-independent linear operator"
                    .into(),
            ));
        }
        if self.config.sweeps > 0 && problem.nonlinear_jvp.is_none() {
            return Err(CoreError::InvalidInput(
                "W6-C2 with sweeps > 0 requires nonlinear JVP callback".into(),
            ));
        }
        if !problem.autonomous && df_dt.is_none() {
            return Err(CoreError::InvalidInput(
                "W6-C2 requires df_dt callback for nonautonomous problems".into(),
            ));
        }
        self.y_cur.copy_from_slice(y);
        let mut dummy_stats = ComposedResidualQuinticStats::default();
        let (err, _) = self
            .try_step_internal(
                problem,
                linear,
                df_dt,
                t,
                h,
                rtol,
                atol,
                counters,
                &mut dummy_stats,
            )
            .map_err(|e| match e {
                StepAttemptError::Fatal(ce) => ce,
                StepAttemptError::FatalCallback => {
                    CoreError::FatalCallback("fatal callback during single_step_for_parity".into())
                }
                StepAttemptError::Retryable(AdaptiveFailureKind::NonlinearSolve) => {
                    CoreError::NonlinearSolve("W6-C2 sweep residual diverged".into())
                }
                StepAttemptError::Retryable(AdaptiveFailureKind::LinearSolve) => {
                    CoreError::LinearSolve("W6-C2 linear solve failed".into())
                }
                StepAttemptError::Retryable(_) => {
                    CoreError::NonFinite("W6-C2 single step nonfinite".into())
                }
            })?;
        y_out.copy_from_slice(&self.y_trial);
        Ok(err)
    }

    /// Integrate into preallocated output buffers with zero hot-loop heap allocations.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn integrate_sampled_into(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<SplitDfDtRef<'_>>,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
    ) -> CoreResult<(
        f64,
        WorkCounters,
        ComposedResidualQuinticStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        self.integrate_sampled_core::<true, false>(
            problem,
            linear,
            df_dt,
            t_span,
            y0,
            requested_times,
            adaptive,
            out_states,
            final_state_out,
            None,
        )
    }

    /// Monomorphized diagnostic entry point comparing recompute (`USE_ROW_CACHE = false`) against
    /// completed-stage cached rows (`USE_ROW_CACHE = true`), with compile-time optional phase timing.
    #[doc(hidden)]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "diagnostic entry point mirrors integrate_sampled_into flat caller-owned buffers"
    )]
    pub fn integrate_sampled_into_phase_probe<
        const USE_ROW_CACHE: bool,
        const MEASURE_PHASES: bool,
    >(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<SplitDfDtRef<'_>>,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
        phase_ns: Option<&mut DenseCachePhaseNanos>,
    ) -> CoreResult<(
        f64,
        WorkCounters,
        ComposedResidualQuinticStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        self.integrate_sampled_core::<USE_ROW_CACHE, MEASURE_PHASES>(
            problem,
            linear,
            df_dt,
            t_span,
            y0,
            requested_times,
            adaptive,
            out_states,
            final_state_out,
            phase_ns,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal monomorphized core shares flat caller-owned slices with integrate_sampled_into"
    )]
    fn integrate_sampled_core<const USE_ROW_CACHE: bool, const MEASURE_PHASES: bool>(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<SplitDfDtRef<'_>>,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
        mut phase_ns: Option<&mut DenseCachePhaseNanos>,
    ) -> CoreResult<(
        f64,
        WorkCounters,
        ComposedResidualQuinticStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        adaptive.validate()?;
        self.config.validate()?;
        let (t0, tf) = t_span;
        let n = self.n;
        if USE_ROW_CACHE && self.dense_rows.len() != n {
            return Err(CoreError::InvalidInput(
                "dense row cache not allocated for cached mode".into(),
            ));
        }
        if problem.dimension != n || linear.dimension() != n || y0.len() != n {
            return Err(CoreError::Dimension(
                "ComposedResidualQuinticWorkspace dimension mismatch".into(),
            ));
        }
        if !linear.is_time_independent() {
            return Err(CoreError::InvalidInput(
                "ComposedResidualQuinticWorkspace requires a time-independent linear operator"
                    .into(),
            ));
        }
        if self.config.sweeps > 0 && problem.nonlinear_jvp.is_none() {
            return Err(CoreError::InvalidInput(
                "W6-C2 with sweeps > 0 requires supplied nonlinear JVP callback".into(),
            ));
        }
        if !problem.autonomous && df_dt.is_none() {
            return Err(CoreError::InvalidInput(
                "W6-C2 requires df_dt callback for nonautonomous problems".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "initial state y0 contains NaN/Inf".into(),
            ));
        }
        validate_requested_times(t0, tf, requested_times)?;
        validate_output_buffers(n, requested_times.len(), out_states, final_state_out)?;

        let driver = self.config.driver_id();
        let mut counters = WorkCounters::default();
        let mut stats = ComposedResidualQuinticStats::default();
        let mut controller = AdaptiveControllerState::default();

        self.y_cur.copy_from_slice(y0);
        let span = tf - t0;
        let mut next_sample = 0_usize;
        while next_sample < requested_times.len() && requested_times[next_sample] == t0 {
            out_states[next_sample].copy_from_slice(&self.y_cur);
            next_sample += 1;
            stats.emitted_samples += 1;
        }

        let mut t = t0;
        let h_max = adaptive.max_step;
        let h_min = adaptive.min_step;
        let mut h = if span > 0.0 {
            adaptive.initial_step.min(span).min(h_max)
        } else {
            0.0
        };
        let mut last_rejected_step = None;
        let mut stop_reason: Option<DriverStopReason> = None;
        let mut last_failure: Option<AdaptiveFailureKind> = None;

        while t < tf && stats.attempts < adaptive.max_attempts {
            let step_h = match represented_adaptive_end_step(t, h, tf, adaptive, last_rejected_step)
            {
                Ok(Some(step)) => step,
                Err(CoreError::InvalidInput(_)) if stats.attempts > 0 => {
                    // Clock exhaustion after charged work is a preserved partial result.
                    stop_reason = Some(DriverStopReason::MinimumStep);
                    break;
                }
                Ok(None) => {
                    stop_reason = Some(DriverStopReason::MinimumStep);
                    break;
                }
                Err(error) => return Err(error),
            };
            let t_next = t + step_h;
            last_rejected_step = Some(step_h);
            stats.attempts += 1;

            let t_stage = if MEASURE_PHASES {
                Some(Instant::now())
            } else {
                None
            };
            let attempt = self.try_step_internal(
                problem,
                linear,
                df_dt,
                t,
                step_h,
                adaptive.rtol,
                adaptive.atol,
                &mut counters,
                &mut stats,
            );
            if MEASURE_PHASES && let (Some(t0_stage), Some(p)) = (t_stage, phase_ns.as_deref_mut())
            {
                p.stage_and_replay_ns += t0_stage.elapsed().as_nanos();
            }

            let (err, tol_factor) = match attempt {
                Ok(v) => v,
                Err(StepAttemptError::Retryable(kind)) => {
                    last_failure = Some(kind);
                    stats.rejected_steps += 1;
                    book_retryable_failure(kind, &mut counters);
                    if step_h <= h_min {
                        stop_reason = Some(DriverStopReason::MinimumStep);
                        break;
                    }
                    h = (step_h * 0.25).clamp(h_min, h_max);
                    continue;
                }
                Err(StepAttemptError::FatalCallback) => {
                    stop_reason = Some(DriverStopReason::FatalCallback);
                    break;
                }
                Err(StepAttemptError::Fatal(e)) => return Err(e),
            };

            if err.is_finite() && err <= 1.0 {
                // Lazy interior-only W_0-double-resolvent quintic lift + two-phase transactional output commit.
                let has_int = has_interior_sample(requested_times, next_sample, t, t_next);
                let do_lift = self.config.enable_quintic_lift && has_int;
                if USE_ROW_CACHE && has_int {
                    // All residual sweeps are complete. Keep endpoint-only output lazy.
                    let t_row = if MEASURE_PHASES {
                        Some(Instant::now())
                    } else {
                        None
                    };
                    self.refresh_dense_rows_k();
                    if MEASURE_PHASES
                        && let (Some(t0_row), Some(p)) = (t_row, phase_ns.as_deref_mut())
                    {
                        p.row_formation_ns += t0_row.elapsed().as_nanos();
                        p.refresh_calls += 1;
                    }
                }
                let mut p_lift_ns = 0_u128;
                let mut p_eval_ns = 0_u128;
                let mut p_commit_ns = 0_u128;
                let mut p_reads = 0_u64;
                let emit_res: AttemptResult<(usize, f64, bool)> = (|| {
                    if do_lift {
                        let t_lift = if MEASURE_PHASES {
                            Some(Instant::now())
                        } else {
                            None
                        };
                        for q in 0..n {
                            let d = self.dense_rows_k_mode::<USE_ROW_CACHE>(q);
                            if MEASURE_PHASES {
                                p_reads += 1;
                            }
                            let (val, dp) = quartic_value_and_derivative_at(
                                self.y_cur[q],
                                self.y_trial[q],
                                d,
                                0.5,
                                step_h,
                            );
                            if !val.is_finite() || !dp.is_finite() {
                                return Err(StepAttemptError::Retryable(
                                    AdaptiveFailureKind::NonFinite,
                                ));
                            }
                            self.probe_state[q] = val;
                            self.rhs_buf[q] = dp;
                        }
                        let t_mid = t + 0.5 * step_h;
                        problem.eval_nonlinear_into(
                            t_mid,
                            &self.probe_state,
                            &mut self.fy_buf,
                            &mut counters,
                        )?;
                        linear.apply_l(
                            t_mid,
                            &self.probe_state,
                            &mut self.ly_buf,
                            &mut counters,
                        )?;
                        for q in 0..n {
                            let d_half = self.rhs_buf[q] - (self.fy_buf[q] + self.ly_buf[q]);
                            let scaled = 0.5 * step_h * d_half;
                            if !scaled.is_finite() {
                                return Err(StepAttemptError::Retryable(
                                    AdaptiveFailureKind::NonFinite,
                                ));
                            }
                            self.rhs_buf[q] = scaled;
                        }
                        let tol1 = tol_factor * safe_l2(&self.rhs_buf).max(adaptive.atol);
                        linear.solve_shifted_into(
                            &self.rhs_buf,
                            &mut self.e_half,
                            tol1,
                            &mut counters,
                        )?;
                        if !self.e_half.iter().all(|v| v.is_finite()) {
                            return Err(StepAttemptError::Retryable(
                                AdaptiveFailureKind::LinearSolve,
                            ));
                        }
                        let tol2 = tol_factor * safe_l2(&self.e_half).max(adaptive.atol);
                        linear.solve_shifted_into(
                            &self.e_half,
                            &mut self.e_half_2,
                            tol2,
                            &mut counters,
                        )?;
                        if !self.e_half_2.iter().all(|v| v.is_finite()) {
                            return Err(StepAttemptError::Retryable(
                                AdaptiveFailureKind::LinearSolve,
                            ));
                        }
                        if MEASURE_PHASES && let Some(t0_lift) = t_lift {
                            p_lift_ns += t0_lift.elapsed().as_nanos();
                        }
                    }

                    // Phase A: verify every sample and outward interval width before mutating out_states.
                    let t_eval = if MEASURE_PHASES {
                        Some(Instant::now())
                    } else {
                        None
                    };
                    let mut count = 0_usize;
                    let mut step_max_width = 0.0_f64;
                    let upper = t_next;
                    while next_sample + count < requested_times.len() {
                        let idx = next_sample + count;
                        let tq = requested_times[idx];
                        if tq > upper {
                            break;
                        }
                        let is_end = tq == t_next;
                        let is_start = tq <= t;
                        if !is_end && !is_start {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            let theta_iv = outward_theta_interval(tq, t, step_h)?;
                            let omt = 1.0 - theta;
                            let q_coeff = if do_lift {
                                2.0 * self.coeffs.gamma * self.basis.q_stiff(theta)
                            } else {
                                0.0
                            };
                            let b5_coeff = if do_lift {
                                QuinticLiftBasis::b5(theta)
                            } else {
                                0.0
                            };
                            for q in 0..n {
                                let d = self.dense_rows_k_mode::<USE_ROW_CACHE>(q);
                                if MEASURE_PHASES {
                                    p_reads += 1;
                                }
                                let p4 = omt * self.y_cur[q]
                                    + theta
                                        * (self.y_trial[q]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                                let val = if do_lift {
                                    p4 + q_coeff * (self.e_half[q] - self.e_half_2[q])
                                        - b5_coeff * self.e_half_2[q]
                                } else {
                                    p4
                                };
                                if !val.is_finite() {
                                    return Err(StepAttemptError::Retryable(
                                        AdaptiveFailureKind::NonFinite,
                                    ));
                                }
                                let w = if do_lift {
                                    outward_quintic_width(
                                        &self.basis,
                                        self.y_cur[q],
                                        self.y_trial[q],
                                        d,
                                        self.e_half[q],
                                        self.e_half_2[q],
                                        theta_iv,
                                    )?
                                } else {
                                    outward_quartic_width(
                                        self.y_cur[q],
                                        self.y_trial[q],
                                        d,
                                        theta_iv,
                                    )?
                                };
                                step_max_width = step_max_width.max(w);
                            }
                        }
                        count += 1;
                    }
                    if MEASURE_PHASES && let Some(t0_eval) = t_eval {
                        p_eval_ns += t0_eval.elapsed().as_nanos();
                    }

                    // Phase B: commit verified samples.
                    let t_commit = if MEASURE_PHASES {
                        Some(Instant::now())
                    } else {
                        None
                    };
                    for offset in 0..count {
                        let idx = next_sample + offset;
                        let tq = requested_times[idx];
                        let is_end = tq == t_next;
                        let is_start = tq <= t;
                        if is_end {
                            out_states[idx].copy_from_slice(&self.y_trial);
                        } else if is_start {
                            out_states[idx].copy_from_slice(&self.y_cur);
                        } else {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            let omt = 1.0 - theta;
                            let q_coeff = if do_lift {
                                2.0 * self.coeffs.gamma * self.basis.q_stiff(theta)
                            } else {
                                0.0
                            };
                            let b5_coeff = if do_lift {
                                QuinticLiftBasis::b5(theta)
                            } else {
                                0.0
                            };
                            for (q, out_q) in out_states[idx].iter_mut().enumerate().take(n) {
                                let d = self.dense_rows_k_mode::<USE_ROW_CACHE>(q);
                                if MEASURE_PHASES {
                                    p_reads += 1;
                                }
                                let p4 = omt * self.y_cur[q]
                                    + theta
                                        * (self.y_trial[q]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                                *out_q = if do_lift {
                                    p4 + q_coeff * (self.e_half[q] - self.e_half_2[q])
                                        - b5_coeff * self.e_half_2[q]
                                } else {
                                    p4
                                };
                            }
                        }
                    }
                    if MEASURE_PHASES && let Some(t0_commit) = t_commit {
                        p_commit_ns += t0_commit.elapsed().as_nanos();
                    }
                    Ok((count, step_max_width, do_lift))
                })();
                if MEASURE_PHASES && let Some(p) = phase_ns.as_deref_mut() {
                    p.midpoint_lift_ns += p_lift_ns;
                    p.consumer_eval_load_ns += p_eval_ns;
                    p.output_commit_ns += p_commit_ns;
                    p.dense_row_reads += p_reads;
                }

                let (staged_count, step_max_width, lifted) = match emit_res {
                    Ok(v) => v,
                    Err(StepAttemptError::Retryable(kind)) => {
                        last_failure = Some(kind);
                        stats.rejected_steps += 1;
                        book_retryable_failure(kind, &mut counters);
                        if step_h <= h_min {
                            stop_reason = Some(DriverStopReason::MinimumStep);
                            break;
                        }
                        h = (step_h * 0.25).clamp(h_min, h_max);
                        continue;
                    }
                    Err(StepAttemptError::FatalCallback) => {
                        stop_reason = Some(DriverStopReason::FatalCallback);
                        break;
                    }
                    Err(StepAttemptError::Fatal(e)) => return Err(e),
                };

                self.y_cur.copy_from_slice(&self.y_trial);
                t = t_next;
                last_rejected_step = None;
                last_failure = None;
                next_sample += staged_count;
                stats.emitted_samples += staged_count;
                stats.accepted_steps += 1;
                counters.accepted_steps += 1;
                if lifted {
                    stats.lazy_interior_lift_steps += 1;
                    stats.lazy_interior_w0_solves += 2;
                }
                stats.max_outward_dense_width = stats.max_outward_dense_width.max(step_max_width);
                h = rodas_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    step_h,
                    err,
                    true,
                    false,
                )?
                .clamp(h_min, h_max);
            } else {
                let kind = if err.is_finite() {
                    AdaptiveFailureKind::LocalError
                } else {
                    AdaptiveFailureKind::NonFinite
                };
                last_failure = Some(kind);
                stats.rejected_steps += 1;
                book_retryable_failure(kind, &mut counters);
                if step_h <= h_min {
                    stop_reason = Some(DriverStopReason::MinimumStep);
                    break;
                }
                h = rodas_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    step_h,
                    err,
                    false,
                    false,
                )?
                .clamp(h_min, h_max);
            }
        }

        final_state_out.copy_from_slice(&self.y_cur);
        let partial = if t < tf {
            let reason = stop_reason.unwrap_or(DriverStopReason::AttemptBudget);
            Some(DriverPartial {
                t,
                y: final_state_out.to_vec(),
                reason,
                last_failure,
                h_next: None,
            })
        } else {
            None
        };
        Ok((t, counters, stats, partial, driver))
    }

    /// Allocate output buffers and integrate on `requested_times`.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<SplitDfDtRef<'_>>,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
    ) -> CoreResult<(ComposedResidualQuinticResult, Vec<Vec<f64>>)> {
        let mut out_states = vec![vec![0.0_f64; self.n]; requested_times.len()];
        let mut final_state = vec![0.0_f64; self.n];
        let (final_time, counters, stats, partial, driver) = self.integrate_sampled_into(
            problem,
            linear,
            df_dt,
            t_span,
            y0,
            requested_times,
            adaptive,
            &mut out_states,
            &mut final_state,
        )?;
        Ok((
            ComposedResidualQuinticResult {
                final_time,
                final_state,
                counters,
                stats,
                partial,
                driver,
            },
            out_states,
        ))
    }
}

// ============================================================================
// 3. W6-C3 (`w6-dd12-gc06`): JVP-Only Discrete-Stage Budget + Quintic Lift #12
// ============================================================================

type JvpCallbackRef = dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync;

struct BorrowedShiftedJvp<'a> {
    n: usize,
    t: f64,
    y: &'a [f64],
    hg: f64,
    jvp: &'a JvpCallbackRef,
    token: u64,
}

impl LinearOperator for BorrowedShiftedJvp<'_> {
    fn dimension(&self) -> usize {
        self.n
    }

    fn apply(&self, x: &[f64], out: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.n || out.len() != self.n {
            return Err(CoreError::Dimension(
                "BorrowedShiftedJvp vector dimension mismatch".into(),
            ));
        }
        (self.jvp)(self.t, self.y, x, out)?;
        for (o, &xi) in out.iter_mut().zip(x.iter()) {
            let v = xi - self.hg * *o;
            if !v.is_finite() {
                return Err(CoreError::NonFinite(
                    "BorrowedShiftedJvp produced non-finite value".into(),
                ));
            }
            *o = v;
        }
        Ok(())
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

/// Configuration for `W6-C3` (`ComposedJvpDiscreteQuinticWorkspace`).
#[derive(Clone, Debug, Serialize)]
pub struct ComposedJvpDiscreteQuinticConfig {
    /// Enable `GC-06` `8x8` discrete-stage adjoint Krylov tolerances (false = uniform seed).
    pub use_discrete_stage_budget: bool,
    /// Enable lazy interior-only `#12` quintic lift (false = quartic `dd-seed-jvp`).
    pub enable_quintic_lift: bool,
    /// Base GMRES relative tolerance factor (`eta_base * rtol`).
    pub base_gmres_factor: f64,
    /// Maximum Krylov basis size per GMRES restart.
    pub gmres_restart: usize,
    /// Maximum GMRES iterations per linear solve.
    pub gmres_max_iters: usize,
    /// Caller-supplied resolvent gain `kappa >= ||W^{-1}||_2` for the frozen-J diagnostics.
    /// Not verified here; it does not bound stage-Jacobian variation or certify nonlinear transport.
    pub resolvent_kappa: f64,
    /// Dual-budget safety factor `theta_dual`.
    pub dual_budget_fraction: f64,
}

impl ComposedJvpDiscreteQuinticConfig {
    /// Official seed `dd-seed-jvp`: uniform GMRES tolerances + `W`-filtered midpoint control + quartic dense.
    pub fn seed_dd_jvp() -> Self {
        Self {
            use_discrete_stage_budget: false,
            enable_quintic_lift: false,
            base_gmres_factor: 1.0e-3,
            gmres_restart: 40,
            gmres_max_iters: 160,
            resolvent_kappa: 1.0,
            dual_budget_fraction: 0.1,
        }
    }

    /// Ablation `w6-dd12-jvp-uniform`: uniform GMRES tolerances + `#12` quintic lift.
    pub fn ablation_dd12_uniform() -> Self {
        Self {
            use_discrete_stage_budget: false,
            enable_quintic_lift: true,
            base_gmres_factor: 1.0e-3,
            gmres_restart: 40,
            gmres_max_iters: 160,
            resolvent_kappa: 1.0,
            dual_budget_fraction: 0.1,
        }
    }

    /// Ablation `w6-ddseed-gc06`: `GC-06` discrete-stage budget + quartic dense.
    pub fn ablation_ddseed_gc06() -> Self {
        Self {
            use_discrete_stage_budget: true,
            enable_quintic_lift: false,
            base_gmres_factor: 1.0e-3,
            gmres_restart: 40,
            gmres_max_iters: 160,
            resolvent_kappa: 1.0,
            dual_budget_fraction: 0.1,
        }
    }

    /// Candidate `W6-C3` (`w6-dd12-gc06`): `GC-06` discrete-stage adjoint budget + `#12` lazy quintic lift.
    pub fn candidate_w6_c3() -> Self {
        Self {
            use_discrete_stage_budget: true,
            enable_quintic_lift: true,
            base_gmres_factor: 1.0e-3,
            gmres_restart: 40,
            gmres_max_iters: 160,
            resolvent_kappa: 1.0,
            dual_budget_fraction: 0.1,
        }
    }

    /// Validate configuration parameters.
    pub fn validate(&self) -> CoreResult<()> {
        if !(self.base_gmres_factor.is_finite() && self.base_gmres_factor > 0.0) {
            return Err(CoreError::InvalidInput(
                "W6-C3 base_gmres_factor must be finite and positive".into(),
            ));
        }
        if self.gmres_restart == 0 || self.gmres_max_iters < self.gmres_restart {
            return Err(CoreError::InvalidInput(
                "W6-C3 requires gmres_max_iters >= gmres_restart >= 1".into(),
            ));
        }
        if !(self.resolvent_kappa.is_finite() && self.resolvent_kappa >= 1.0) {
            return Err(CoreError::InvalidInput(
                "W6-C3 resolvent_kappa must be finite and >= 1.0".into(),
            ));
        }
        if !(self.dual_budget_fraction.is_finite()
            && self.dual_budget_fraction > 0.0
            && self.dual_budget_fraction <= 1.0)
        {
            return Err(CoreError::InvalidInput(
                "W6-C3 dual_budget_fraction must be in (0, 1]".into(),
            ));
        }
        Ok(())
    }

    fn driver_id(&self) -> &'static str {
        match (self.use_discrete_stage_budget, self.enable_quintic_lift) {
            (false, false) => EVO_W6_C3_SEED_DRIVER_ID,
            (false, true) => EVO_W6_C3_DD12_UNIFORM_DRIVER_ID,
            (true, false) => EVO_W6_C3_DDSEED_GC06_DRIVER_ID,
            (true, true) => EVO_W6_C3_DRIVER_ID,
        }
    }
}

/// Statistics for `W6-C3` (`ComposedJvpDiscreteQuinticWorkspace`).
#[derive(Clone, Debug, Default, Serialize)]
pub struct ComposedJvpDiscreteQuinticStats {
    /// Total midpoint `W`-filtered interior probe evaluations.
    pub midpoint_probe_evals: usize,
    /// Number of accepted steps with interior requested output times where lazy `E_{1/2}^{(2)}` ran.
    pub lazy_quintic_second_solves: usize,
    /// Number of steps rejected due to interior midpoint defect `eta_mid > 1`.
    pub interior_control_rejections: usize,
    /// Number of causal multi-stage `B_dual` fallback tightenings triggered.
    pub dual_fallback_triggers: usize,
    /// Conditional two-solve residual-lift diagnostic `B_{lift,krylov}`.
    /// Requires valid supplied resolvent/residual bounds; excludes stage and ODE truncation error.
    pub max_krylov_lift_majorant: f64,
    /// Maximum model-conditional frozen-J residual-transport diagnostic `B_dual`.
    /// Omits nonlinear/time-dependent stage-Jacobian variation; not a general certificate.
    pub max_dual_transport_bound: f64,
    /// Maximum outward arithmetic reconstruction width for emitted stored-polynomial samples.
    /// Does not enclose the exact ODE solution or include truncation error.
    pub max_outward_dense_width: f64,
    /// Total stage GMRES solves executed.
    pub stage_solves: usize,
    /// Total step attempts executed.
    pub attempts: usize,
    /// Total accepted steps.
    pub accepted_steps: usize,
    /// Total rejected steps.
    pub rejected_steps: usize,
    /// Total emitted requested output samples.
    pub emitted_samples: usize,
}

/// Result for `W6-C3` (`ComposedJvpDiscreteQuinticWorkspace`).
#[derive(Clone, Debug)]
pub struct ComposedJvpDiscreteQuinticResult {
    /// Final reached time.
    pub final_time: f64,
    /// Final state vector.
    pub final_state: Vec<f64>,
    /// Deterministic work counters.
    pub counters: WorkCounters,
    /// Composed solver statistics.
    pub stats: ComposedJvpDiscreteQuinticStats,
    /// Partial termination metadata if stopped early.
    pub partial: Option<DriverPartial>,
    /// Driver identifier string.
    pub driver: &'static str,
}

/// Composed `W6-C3` (`#12` `DENSE_DEFECT` quintic lift + `GC-06` discrete-stage JVP-only budget) workspace.
pub struct ComposedJvpDiscreteQuinticWorkspace {
    n: usize,
    config: ComposedJvpDiscreteQuinticConfig,
    gamma: f64,
    c: [f64; RODAS_STAGES],
    gamma_rows: [f64; RODAS_STAGES],
    a: [[f64; RODAS_STAGES]; RODAS_STAGES],
    c_mat: [[f64; RODAS_STAGES]; RODAS_STAGES],
    b_code: [f64; RODAS_STAGES],
    dense_h: [[f64; RODAS_STAGES]; 3],
    // Completed-stage rows only; rebuilt after the last correction/replay.
    dense_rows: Vec<[f64; 3]>,
    #[cfg(test)]
    dense_rows_reference: bool,
    #[cfg(test)]
    dense_rows_builds: usize,
    #[cfg(test)]
    force_dense_cache_replay_once: bool,
    basis: QuinticLiftBasis,
    stage_omega: [f64; RODAS_STAGES],
    stage_eta: [f64; RODAS_STAGES],
    op_token_seq: u64,
    y_cur: Vec<f64>,
    y_new: Vec<f64>,
    f0: Vec<f64>,
    ft: Vec<f64>,
    u: Vec<f64>,
    stage_state: Vec<f64>,
    stage_rhs: Vec<f64>,
    stage_sol: Vec<f64>,
    probe_state: Vec<f64>,
    probe_rhs: Vec<f64>,
    e_half: Vec<f64>,
    e_half_2: Vec<f64>,
    staged_gmres: StagedGmresWorkspace,
}

impl ComposedJvpDiscreteQuinticWorkspace {
    /// Construct a preallocated strict JVP-only `W6-C3` workspace for dimension `dimension`.
    pub fn new(dimension: usize, config: ComposedJvpDiscreteQuinticConfig) -> CoreResult<Self> {
        Self::new_with_dense_rows(dimension, config, true)
    }

    /// Construct a `W6-C3` workspace for phase-decomposed cache probing, optionally omitting
    /// the `dense_rows` allocation to measure exact pre-cache fresh setup cost.
    #[doc(hidden)]
    pub fn new_for_phase_probe(
        dimension: usize,
        config: ComposedJvpDiscreteQuinticConfig,
        allocate_dense_rows: bool,
    ) -> CoreResult<Self> {
        Self::new_with_dense_rows(dimension, config, allocate_dense_rows)
    }

    fn new_with_dense_rows(
        dimension: usize,
        config: ComposedJvpDiscreteQuinticConfig,
        allocate_dense_rows: bool,
    ) -> CoreResult<Self> {
        check_binary64_environment()?;
        if dimension == 0 {
            return Err(CoreError::InvalidInput(
                "ComposedJvpDiscreteQuinticWorkspace requires positive dimension".into(),
            ));
        }
        config.validate()?;
        let coeffs = rodas5p_coefficients()?;
        if coeffs.stages() != RODAS_STAGES {
            return Err(CoreError::Coefficients(
                "RODAS5P stage count mismatch".into(),
            ));
        }
        let basis = QuinticLiftBasis::from_rodas5p()?;
        let mut c = [0.0_f64; RODAS_STAGES];
        let mut gamma_rows = [0.0_f64; RODAS_STAGES];
        let mut a = [[0.0_f64; RODAS_STAGES]; RODAS_STAGES];
        let mut c_mat = [[0.0_f64; RODAS_STAGES]; RODAS_STAGES];
        let mut b_code = [0.0_f64; RODAS_STAGES];
        let mut dense_h = [[0.0_f64; RODAS_STAGES]; 3];
        for i in 0..RODAS_STAGES {
            c[i] = coeffs.c[i];
            gamma_rows[i] = coeffs.gamma_rows[i];
            b_code[i] = coeffs.b_code[i];
            for j in 0..RODAS_STAGES {
                a[i][j] = coeffs.a[(i, j)];
                c_mat[i][j] = coeffs.c_matrix[(i, j)];
            }
            for r in 0..3 {
                dense_h[r][i] = coeffs.dense_h[(r, i)];
            }
        }
        let a_kappa_scale = if config.resolvent_kappa > 1.0 {
            1.0 + 1.0 / config.resolvent_kappa
        } else {
            1.0
        };
        let mut beta = [[0.0_f64; RODAS_STAGES]; RODAS_STAGES];
        for i in 1..RODAS_STAGES {
            for j in 0..i {
                beta[i][j] = a[i][j].abs() * a_kappa_scale + (c_mat[i][j] * coeffs.gamma).abs();
            }
        }
        let mut b_main = [0.0_f64; RODAS_STAGES];
        let mut b_err = [0.0_f64; RODAS_STAGES];
        for i in 0..RODAS_STAGES {
            b_main[i] = b_code[i].abs()
                + 0.25 * (dense_h[0][i].abs() + dense_h[1][i].abs() + dense_h[2][i].abs());
        }
        b_err[RODAS_STAGES - 1] = 1.0;
        let sens = allocate_transpose_stage_tolerances(
            &beta,
            &b_main,
            &b_err,
            config.resolvent_kappa,
            &[1.0; RODAS_STAGES],
            1.0,
            1.0e-12,
            1.0,
        )?;
        let mut staged_gmres = StagedGmresWorkspace::default();
        let cols = config.gmres_restart.min(dimension).max(1);
        staged_gmres.prepare(dimension, cols);

        Ok(Self {
            n: dimension,
            config,
            gamma: coeffs.gamma,
            c,
            gamma_rows,
            a,
            c_mat,
            b_code,
            dense_h,
            dense_rows: if allocate_dense_rows {
                vec![[0.0; 3]; dimension]
            } else {
                Vec::new()
            },
            #[cfg(test)]
            dense_rows_reference: false,
            #[cfg(test)]
            dense_rows_builds: 0,
            #[cfg(test)]
            force_dense_cache_replay_once: false,
            basis,
            stage_omega: sens.omega,
            stage_eta: sens.eta,
            op_token_seq: 1,
            y_cur: vec![0.0; dimension],
            y_new: vec![0.0; dimension],
            f0: vec![0.0; dimension],
            ft: vec![0.0; dimension],
            u: vec![0.0; RODAS_STAGES * dimension],
            stage_state: vec![0.0; dimension],
            stage_rhs: vec![0.0; dimension],
            stage_sol: vec![0.0; dimension],
            probe_state: vec![0.0; dimension],
            probe_rhs: vec![0.0; dimension],
            e_half: vec![0.0; dimension],
            e_half_2: vec![0.0; dimension],
            staged_gmres,
        })
    }

    /// Reset transient state for reuse benchmarking without heap allocations.
    pub fn reset_for_reuse(&mut self) {}

    fn refresh_dense_rows_u(&mut self) {
        for component in 0..self.n {
            self.dense_rows[component] = self.compute_dense_rows_u(component);
        }
        #[cfg(test)]
        {
            self.dense_rows_builds += 1;
        }
    }

    #[inline(always)]
    fn dense_rows_u(&self, c_idx: usize) -> [f64; 3] {
        #[cfg(test)]
        if self.dense_rows_reference {
            return self.compute_dense_rows_u(c_idx);
        }
        self.dense_rows[c_idx]
    }

    #[inline(always)]
    fn dense_rows_u_mode<const USE_ROW_CACHE: bool>(&self, c_idx: usize) -> [f64; 3] {
        if USE_ROW_CACHE {
            self.dense_rows_u(c_idx)
        } else {
            self.compute_dense_rows_u(c_idx)
        }
    }

    #[inline(always)]
    fn compute_dense_rows_u(&self, c_idx: usize) -> [f64; 3] {
        let n = self.n;
        let mut d0 = 0.0_f64;
        let mut d1 = 0.0_f64;
        let mut d2 = 0.0_f64;
        for i in 0..RODAS_STAGES {
            let ui = self.u[i * n + c_idx];
            d0 += self.dense_h[0][i] * ui;
            d1 += self.dense_h[1][i] * ui;
            d2 += self.dense_h[2][i] * ui;
        }
        [d0, d1, d2]
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn assemble_stage_rhs(
        &mut self,
        problem: &OdeProblem,
        i: usize,
        t: f64,
        step_h: f64,
        hg: f64,
        counters: &mut WorkCounters,
    ) -> AttemptResult<f64> {
        let n = self.n;
        if i == 0 {
            for c in 0..n {
                self.stage_rhs[c] =
                    hg * self.f0[c] + (step_h * hg * self.gamma_rows[0]) * self.ft[c];
            }
        } else {
            self.stage_state.copy_from_slice(&self.y_cur);
            for j in 0..i {
                let aij = self.a[i][j];
                if aij != 0.0 {
                    let off = j * n;
                    for c in 0..n {
                        self.stage_state[c] += aij * self.u[off + c];
                    }
                }
            }
            problem.eval_rhs_into(
                t + self.c[i] * step_h,
                &self.stage_state,
                &mut self.stage_rhs,
                counters,
            )?;
            for c in 0..n {
                self.stage_rhs[c] *= hg;
            }
            for j in 0..i {
                let cij = self.c_mat[i][j];
                if cij != 0.0 {
                    let factor = self.gamma * cij;
                    let off = j * n;
                    for c in 0..n {
                        self.stage_rhs[c] += factor * self.u[off + c];
                    }
                }
            }
            let ft_scale = step_h * hg * self.gamma_rows[i];
            if ft_scale != 0.0 {
                for c in 0..n {
                    self.stage_rhs[c] += ft_scale * self.ft[c];
                }
            }
        }
        let rhs_norm = safe_l2(&self.stage_rhs);
        if !rhs_norm.is_finite() {
            return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
        }
        Ok(rhs_norm)
    }

    /// Integrate into preallocated output buffers with zero hot-loop heap allocations.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn integrate_sampled_into(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
    ) -> CoreResult<(
        f64,
        WorkCounters,
        ComposedJvpDiscreteQuinticStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        self.integrate_sampled_core::<true, false>(
            problem,
            t_span,
            y0,
            requested_times,
            adaptive,
            out_states,
            final_state_out,
            None,
        )
    }

    /// Monomorphized diagnostic entry point comparing recompute (`USE_ROW_CACHE = false`) against
    /// completed-stage cached rows (`USE_ROW_CACHE = true`), with compile-time optional phase timing.
    #[doc(hidden)]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "diagnostic entry point mirrors integrate_sampled_into flat caller-owned buffers"
    )]
    pub fn integrate_sampled_into_phase_probe<
        const USE_ROW_CACHE: bool,
        const MEASURE_PHASES: bool,
    >(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
        phase_ns: Option<&mut DenseCachePhaseNanos>,
    ) -> CoreResult<(
        f64,
        WorkCounters,
        ComposedJvpDiscreteQuinticStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        self.integrate_sampled_core::<USE_ROW_CACHE, MEASURE_PHASES>(
            problem,
            t_span,
            y0,
            requested_times,
            adaptive,
            out_states,
            final_state_out,
            phase_ns,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal monomorphized core shares flat caller-owned slices with integrate_sampled_into"
    )]
    fn integrate_sampled_core<const USE_ROW_CACHE: bool, const MEASURE_PHASES: bool>(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
        mut phase_ns: Option<&mut DenseCachePhaseNanos>,
    ) -> CoreResult<(
        f64,
        WorkCounters,
        ComposedJvpDiscreteQuinticStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        adaptive.validate()?;
        self.config.validate()?;
        let (t0, tf) = t_span;
        let n = self.n;
        if USE_ROW_CACHE && self.dense_rows.len() != n {
            return Err(CoreError::InvalidInput(
                "dense row cache not allocated for cached mode".into(),
            ));
        }
        if problem.dimension != n || y0.len() != n {
            return Err(CoreError::Dimension(
                "ComposedJvpDiscreteQuinticWorkspace dimension mismatch".into(),
            ));
        }
        let jvp_cb = problem.jvp_callback().ok_or_else(|| {
            CoreError::InvalidInput(
                "W6-C3 requires a matrix-free JVP callback (jacobian_builds == 0)".into(),
            )
        })?;
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "initial state y0 contains NaN/Inf".into(),
            ));
        }
        validate_requested_times(t0, tf, requested_times)?;
        validate_output_buffers(n, requested_times.len(), out_states, final_state_out)?;

        let driver = self.config.driver_id();
        let mut counters = WorkCounters::default();
        let mut stats = ComposedJvpDiscreteQuinticStats::default();
        let mut controller = AdaptiveControllerState::default();

        self.y_cur.copy_from_slice(y0);
        let span = tf - t0;
        let mut next_sample = 0_usize;
        while next_sample < requested_times.len() && requested_times[next_sample] == t0 {
            out_states[next_sample].copy_from_slice(&self.y_cur);
            next_sample += 1;
            stats.emitted_samples += 1;
        }

        let mut t = t0;
        let h_max = adaptive.max_step;
        let h_min = adaptive.min_step;
        let mut h = if span > 0.0 {
            adaptive.initial_step.min(span).min(h_max)
        } else {
            0.0
        };
        let mut fresh_state = false;
        let mut last_rejected_step = None;
        let mut stop_reason: Option<DriverStopReason> = None;
        let mut last_failure: Option<AdaptiveFailureKind> = None;
        let sqrt_n = (n as f64).sqrt();
        let cols = self.config.gmres_restart.min(n).max(1);
        let max_cols = self.config.gmres_max_iters.max(cols);

        while t < tf && stats.attempts < adaptive.max_attempts {
            let step_h = match represented_adaptive_end_step(t, h, tf, adaptive, last_rejected_step)
            {
                Ok(Some(step)) => step,
                Err(CoreError::InvalidInput(_)) if stats.attempts > 0 => {
                    // Clock exhaustion after charged work is a preserved partial result.
                    stop_reason = Some(DriverStopReason::MinimumStep);
                    break;
                }
                Ok(None) => {
                    stop_reason = Some(DriverStopReason::MinimumStep);
                    break;
                }
                Err(error) => return Err(error),
            };
            let t_next = t + step_h;
            last_rejected_step = Some(step_h);
            stats.attempts += 1;
            let has_int = has_interior_sample(requested_times, next_sample, t, t_next);

            let mut p_stage_ns = 0_u128;
            let mut p_row_ns = 0_u128;
            let mut p_mid1_ns = 0_u128;
            let mut p_refresh = 0_u64;
            let mut p_mid_reads = 0_u64;
            let step_res: AttemptResult<(f64, f64, f64, f64, f64, u64)> = (|| {
                let t_stage = if MEASURE_PHASES {
                    Some(Instant::now())
                } else {
                    None
                };
                if !fresh_state {
                    problem.eval_rhs_into(t, &self.y_cur, &mut self.f0, &mut counters)?;
                    if problem.autonomous {
                        self.ft.fill(0.0);
                    } else {
                        problem.eval_partial_t_into(t, &self.y_cur, &mut self.ft, &mut counters)?;
                    }
                    fresh_state = true;
                }
                let hg = step_h * self.gamma;
                self.op_token_seq = self.op_token_seq.wrapping_add(1).max(1);
                let token = self.op_token_seq;
                let y_scale = safe_l2(&self.y_cur).max(1.0);
                let outer_tol = adaptive.atol * sqrt_n + adaptive.rtol * y_scale;

                let mut stage_res_norms = [0.0_f64; RODAS_STAGES];
                let mut stage_tols = [0.0_f64; RODAS_STAGES];
                for i in 0..RODAS_STAGES {
                    let rhs_norm =
                        self.assemble_stage_rhs(problem, i, t, step_h, hg, &mut counters)?;
                    let roundoff_floor = (16.0 * f64::EPSILON * rhs_norm).max(f64::MIN_POSITIVE);
                    let tol_i = if self.config.use_discrete_stage_budget {
                        let dual_target =
                            self.stage_eta[i] * self.config.dual_budget_fraction * outer_tol;
                        let cap = 0.05 * rhs_norm;
                        dual_target.min(cap).max(roundoff_floor)
                    } else {
                        let r_lin = (self.config.base_gmres_factor * adaptive.rtol).min(1.0e-10);
                        let a_lin =
                            self.gamma.abs() * self.config.base_gmres_factor * adaptive.atol;
                        a_lin.max(r_lin * rhs_norm).max(roundoff_floor)
                    };
                    stage_tols[i] = tol_i;
                    let gmres_cfg = StagedGmresConfig::new(cols, max_cols, 0.0, tol_i);
                    let shifted = BorrowedShiftedJvp {
                        n,
                        t,
                        y: &self.y_cur,
                        hg,
                        jvp: jvp_cb.as_ref(),
                        token,
                    };
                    let rep = solve_staged_gmres(
                        &shifted,
                        &self.stage_rhs,
                        &gmres_cfg,
                        None,
                        &mut self.stage_sol,
                        &mut self.staged_gmres,
                        &mut counters,
                    )?;
                    stats.stage_solves += 1;
                    if !rep.accepted()
                        || !rep.residual_norm.is_finite()
                        || !self.stage_sol.iter().all(|v| v.is_finite())
                    {
                        return Err(StepAttemptError::Retryable(
                            AdaptiveFailureKind::LinearSolve,
                        ));
                    }
                    stage_res_norms[i] = rep.residual_norm.max(0.0);
                    self.u[i * n..(i + 1) * n].copy_from_slice(&self.stage_sol);
                }

                // Frozen-J model diagnostic B_dual + causal fallback; no general nonlinear certificate.
                let mut b_dual = 0.0_f64;
                for (&om_i, &rn_i) in self.stage_omega.iter().zip(stage_res_norms.iter()) {
                    let term = mul_up(om_i, rn_i)?;
                    b_dual = add_up(b_dual, term)?;
                }
                let majorant_limit = (2.5 * self.config.dual_budget_fraction) * outer_tol;
                // Only unit tests may force this branch; production retains the numerical condition.
                #[cfg(test)]
                let force_replay = std::mem::take(&mut self.force_dense_cache_replay_once);
                #[cfg(not(test))]
                let force_replay = false;
                if self.config.use_discrete_stage_budget
                    && (b_dual > majorant_limit || force_replay)
                {
                    let mut worst_stage = 0_usize;
                    let mut worst_contrib = -1.0_f64;
                    for (i, (&om_i, &rn_i)) in self
                        .stage_omega
                        .iter()
                        .zip(stage_res_norms.iter())
                        .enumerate()
                    {
                        let c_i = om_i * rn_i;
                        if c_i > worst_contrib {
                            worst_contrib = c_i;
                            worst_stage = i;
                        }
                    }
                    stats.dual_fallback_triggers += 1;
                    for k in worst_stage..RODAS_STAGES {
                        let rhs_norm =
                            self.assemble_stage_rhs(problem, k, t, step_h, hg, &mut counters)?;
                        let roundoff_floor =
                            (16.0 * f64::EPSILON * rhs_norm).max(f64::MIN_POSITIVE);
                        let tight_tol = if k == worst_stage {
                            (0.1 * stage_res_norms[k]).min(0.1 * stage_tols[k])
                        } else {
                            (0.25 * stage_tols[k])
                                .min(0.25 * stage_res_norms[k].max(roundoff_floor))
                        }
                        .max(roundoff_floor);
                        let gmres_cfg = StagedGmresConfig::new(cols, max_cols, 0.0, tight_tol);
                        let shifted = BorrowedShiftedJvp {
                            n,
                            t,
                            y: &self.y_cur,
                            hg,
                            jvp: jvp_cb.as_ref(),
                            token,
                        };
                        let rep = solve_staged_gmres(
                            &shifted,
                            &self.stage_rhs,
                            &gmres_cfg,
                            None,
                            &mut self.stage_sol,
                            &mut self.staged_gmres,
                            &mut counters,
                        )?;
                        stats.stage_solves += 1;
                        if !rep.accepted()
                            || !rep.residual_norm.is_finite()
                            || !self.stage_sol.iter().all(|v| v.is_finite())
                        {
                            return Err(StepAttemptError::Retryable(
                                AdaptiveFailureKind::LinearSolve,
                            ));
                        }
                        stage_res_norms[k] = rep.residual_norm.max(0.0);
                        self.u[k * n..(k + 1) * n].copy_from_slice(&self.stage_sol);
                    }
                    b_dual = 0.0;
                    for (&om_k, &rn_k) in self.stage_omega.iter().zip(stage_res_norms.iter()) {
                        let term = mul_up(om_k, rn_k)?;
                        b_dual = add_up(b_dual, term)?;
                    }
                    if !b_dual.is_finite() || b_dual > majorant_limit {
                        return Err(StepAttemptError::Retryable(
                            AdaptiveFailureKind::LinearSolve,
                        ));
                    }
                }

                let mut err_sq = 0.0_f64;
                let u7_off = (RODAS_STAGES - 1) * n;
                for c in 0..n {
                    let mut sum = self.y_cur[c];
                    for i in 0..RODAS_STAGES {
                        let bi = self.b_code[i];
                        if bi != 0.0 {
                            sum += bi * self.u[i * n + c];
                        }
                    }
                    if !sum.is_finite() {
                        return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                    }
                    self.y_new[c] = sum;
                    let sc = adaptive.atol + adaptive.rtol * self.y_cur[c].abs().max(sum.abs());
                    let z = scaled_error_component(self.u[u7_off + c], sc);
                    err_sq += z * z;
                }
                let err_end = (err_sq / (n as f64)).sqrt();
                if MEASURE_PHASES && let Some(t0_stage) = t_stage {
                    p_stage_ns += t0_stage.elapsed().as_nanos();
                }

                // No U mutation follows the final causal fallback/replay above.
                if USE_ROW_CACHE {
                    let t_row = if MEASURE_PHASES {
                        Some(Instant::now())
                    } else {
                        None
                    };
                    self.refresh_dense_rows_u();
                    if MEASURE_PHASES {
                        if let Some(t0_row) = t_row {
                            p_row_ns += t0_row.elapsed().as_nanos();
                        }
                        p_refresh += 1;
                    }
                }

                // W-filtered midpoint interior control probe: W * E_{1/2} = 0.5 * h * d_4(1/2).
                let t_mid1 = if MEASURE_PHASES {
                    Some(Instant::now())
                } else {
                    None
                };
                for c in 0..n {
                    let d = self.dense_rows_u_mode::<USE_ROW_CACHE>(c);
                    if MEASURE_PHASES {
                        p_mid_reads += 1;
                    }
                    let (val, dp) = quartic_value_and_derivative_at(
                        self.y_cur[c],
                        self.y_new[c],
                        d,
                        0.5,
                        step_h,
                    );
                    if !val.is_finite() || !dp.is_finite() {
                        return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                    }
                    self.probe_state[c] = val;
                    self.probe_rhs[c] = dp;
                }
                problem.eval_rhs_into(
                    t + 0.5 * step_h,
                    &self.probe_state,
                    &mut self.stage_rhs,
                    &mut counters,
                )?;
                for c in 0..n {
                    let v = 0.5 * step_h * (self.probe_rhs[c] - self.stage_rhs[c]);
                    if !v.is_finite() {
                        return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                    }
                    self.probe_rhs[c] = v;
                }
                let probe_rhs_norm = safe_l2(&self.probe_rhs);
                let roundoff_p = (16.0 * f64::EPSILON * probe_rhs_norm).max(f64::MIN_POSITIVE);
                let tol_e1 = if has_int && self.config.enable_quintic_lift {
                    (0.05 * outer_tol)
                        .min(1.0e-3 * probe_rhs_norm)
                        .max(roundoff_p)
                } else {
                    (0.05 * outer_tol)
                        .min(0.05 * probe_rhs_norm)
                        .max(roundoff_p)
                };
                let gmres_p1 = StagedGmresConfig::new(cols, max_cols, 0.0, tol_e1);
                let shifted_p1 = BorrowedShiftedJvp {
                    n,
                    t,
                    y: &self.y_cur,
                    hg,
                    jvp: jvp_cb.as_ref(),
                    token,
                };
                let rep_p1 = solve_staged_gmres(
                    &shifted_p1,
                    &self.probe_rhs,
                    &gmres_p1,
                    None,
                    &mut self.e_half,
                    &mut self.staged_gmres,
                    &mut counters,
                )?;
                stats.midpoint_probe_evals += 1;
                if !rep_p1.accepted()
                    || !rep_p1.residual_norm.is_finite()
                    || !self.e_half.iter().all(|v| v.is_finite())
                {
                    return Err(StepAttemptError::Retryable(
                        AdaptiveFailureKind::LinearSolve,
                    ));
                }
                let r1_norm = rep_p1.residual_norm.max(0.0);

                let mut int_sq = 0.0_f64;
                for c in 0..n {
                    let sc = adaptive.atol
                        + adaptive.rtol * self.y_cur[c].abs().max(self.y_new[c].abs());
                    let z = scaled_error_component(self.e_half[c], sc);
                    int_sq += z * z;
                }
                let eta_mid = (int_sq / (n as f64)).sqrt();
                if MEASURE_PHASES && let Some(t0_mid1) = t_mid1 {
                    p_mid1_ns += t0_mid1.elapsed().as_nanos();
                }
                Ok((err_end, eta_mid, b_dual, r1_norm, outer_tol, token))
            })();
            if MEASURE_PHASES && let Some(p) = phase_ns.as_deref_mut() {
                p.stage_and_replay_ns += p_stage_ns;
                p.row_formation_ns += p_row_ns;
                p.midpoint_lift_ns += p_mid1_ns;
                p.refresh_calls += p_refresh;
                p.dense_row_reads += p_mid_reads;
            }

            let (err_end, eta_mid, b_dual, r1_norm, outer_tol, token) = match step_res {
                Ok(v) => v,
                Err(StepAttemptError::Retryable(kind)) => {
                    last_failure = Some(kind);
                    stats.rejected_steps += 1;
                    book_retryable_failure(kind, &mut counters);
                    if step_h <= h_min {
                        stop_reason = Some(DriverStopReason::MinimumStep);
                        break;
                    }
                    h = (step_h * 0.25).clamp(h_min, h_max);
                    continue;
                }
                Err(StepAttemptError::FatalCallback) => {
                    stop_reason = Some(DriverStopReason::FatalCallback);
                    break;
                }
                Err(StepAttemptError::Fatal(e)) => return Err(e),
            };

            let combined_err = if err_end.is_finite() && eta_mid.is_finite() {
                err_end.max(eta_mid)
            } else {
                f64::NAN
            };
            if combined_err.is_finite() && combined_err <= 1.0 {
                let do_lift = self.config.enable_quintic_lift && has_int;
                let hg = step_h * self.gamma;
                let mut p_lift2_ns = 0_u128;
                let mut p_eval_ns = 0_u128;
                let mut p_commit_ns = 0_u128;
                let mut p_emit_reads = 0_u64;
                let emit_res: AttemptResult<(usize, f64, f64, bool)> = (|| {
                    let mut lift_majorant = 0.0_f64;
                    if do_lift {
                        let t_lift2 = if MEASURE_PHASES {
                            Some(Instant::now())
                        } else {
                            None
                        };
                        let e1_norm = safe_l2(&self.e_half);
                        let roundoff_p2 = (16.0 * f64::EPSILON * e1_norm).max(f64::MIN_POSITIVE);
                        let tol_e2 = (0.05 * outer_tol).min(1.0e-3 * e1_norm).max(roundoff_p2);
                        let gmres_p2 = StagedGmresConfig::new(cols, max_cols, 0.0, tol_e2);
                        let shifted_p2 = BorrowedShiftedJvp {
                            n,
                            t,
                            y: &self.y_cur,
                            hg,
                            jvp: jvp_cb.as_ref(),
                            token,
                        };
                        let rep_p2 = solve_staged_gmres(
                            &shifted_p2,
                            &self.e_half,
                            &gmres_p2,
                            None,
                            &mut self.e_half_2,
                            &mut self.staged_gmres,
                            &mut counters,
                        )?;
                        if !rep_p2.accepted()
                            || !rep_p2.residual_norm.is_finite()
                            || !self.e_half_2.iter().all(|v| v.is_finite())
                        {
                            return Err(StepAttemptError::Retryable(
                                AdaptiveFailureKind::LinearSolve,
                            ));
                        }
                        let r2_norm = rep_p2.residual_norm.max(0.0);
                        lift_majorant = outward_krylov_lift_majorant(
                            r1_norm,
                            r2_norm,
                            self.config.resolvent_kappa,
                        )?;
                        if MEASURE_PHASES && let Some(t0_lift2) = t_lift2 {
                            p_lift2_ns += t0_lift2.elapsed().as_nanos();
                        }
                    }

                    // Phase A: verify every sample and outward interval width before mutating out_states.
                    let t_eval = if MEASURE_PHASES {
                        Some(Instant::now())
                    } else {
                        None
                    };
                    let mut count = 0_usize;
                    let mut step_max_width = 0.0_f64;
                    let upper = t_next;
                    while next_sample + count < requested_times.len() {
                        let idx = next_sample + count;
                        let tq = requested_times[idx];
                        if tq > upper {
                            break;
                        }
                        let is_end = tq == t_next;
                        let is_start = tq <= t;
                        if !is_end && !is_start {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            let theta_iv = outward_theta_interval(tq, t, step_h)?;
                            let omt = 1.0 - theta;
                            let q_coeff = if do_lift {
                                2.0 * self.gamma * self.basis.q_stiff(theta)
                            } else {
                                0.0
                            };
                            let b5_coeff = if do_lift {
                                QuinticLiftBasis::b5(theta)
                            } else {
                                0.0
                            };
                            for c in 0..n {
                                let d = self.dense_rows_u_mode::<USE_ROW_CACHE>(c);
                                if MEASURE_PHASES {
                                    p_emit_reads += 1;
                                }
                                let p4 = omt * self.y_cur[c]
                                    + theta
                                        * (self.y_new[c]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                                let val = if do_lift {
                                    p4 + q_coeff * (self.e_half[c] - self.e_half_2[c])
                                        - b5_coeff * self.e_half_2[c]
                                } else {
                                    p4
                                };
                                if !val.is_finite() {
                                    return Err(StepAttemptError::Retryable(
                                        AdaptiveFailureKind::NonFinite,
                                    ));
                                }
                                let w = if do_lift {
                                    outward_quintic_width(
                                        &self.basis,
                                        self.y_cur[c],
                                        self.y_new[c],
                                        d,
                                        self.e_half[c],
                                        self.e_half_2[c],
                                        theta_iv,
                                    )?
                                } else {
                                    outward_quartic_width(
                                        self.y_cur[c],
                                        self.y_new[c],
                                        d,
                                        theta_iv,
                                    )?
                                };
                                step_max_width = step_max_width.max(w);
                            }
                        }
                        count += 1;
                    }
                    if MEASURE_PHASES && let Some(t0_eval) = t_eval {
                        p_eval_ns += t0_eval.elapsed().as_nanos();
                    }

                    // Phase B: commit verified samples.
                    let t_commit = if MEASURE_PHASES {
                        Some(Instant::now())
                    } else {
                        None
                    };
                    for offset in 0..count {
                        let idx = next_sample + offset;
                        let tq = requested_times[idx];
                        let is_end = tq == t_next;
                        let is_start = tq <= t;
                        if is_end {
                            out_states[idx].copy_from_slice(&self.y_new);
                        } else if is_start {
                            out_states[idx].copy_from_slice(&self.y_cur);
                        } else {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            let omt = 1.0 - theta;
                            let q_coeff = if do_lift {
                                2.0 * self.gamma * self.basis.q_stiff(theta)
                            } else {
                                0.0
                            };
                            let b5_coeff = if do_lift {
                                QuinticLiftBasis::b5(theta)
                            } else {
                                0.0
                            };
                            for (c, out_c) in out_states[idx].iter_mut().enumerate().take(n) {
                                let d = self.dense_rows_u_mode::<USE_ROW_CACHE>(c);
                                if MEASURE_PHASES {
                                    p_emit_reads += 1;
                                }
                                let p4 = omt * self.y_cur[c]
                                    + theta
                                        * (self.y_new[c]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                                *out_c = if do_lift {
                                    p4 + q_coeff * (self.e_half[c] - self.e_half_2[c])
                                        - b5_coeff * self.e_half_2[c]
                                } else {
                                    p4
                                };
                            }
                        }
                    }
                    if MEASURE_PHASES && let Some(t0_commit) = t_commit {
                        p_commit_ns += t0_commit.elapsed().as_nanos();
                    }
                    Ok((count, step_max_width, lift_majorant, do_lift))
                })();
                if MEASURE_PHASES && let Some(p) = phase_ns.as_deref_mut() {
                    p.midpoint_lift_ns += p_lift2_ns;
                    p.consumer_eval_load_ns += p_eval_ns;
                    p.output_commit_ns += p_commit_ns;
                    p.dense_row_reads += p_emit_reads;
                }

                let (staged_count, step_max_width, lift_majorant, lifted) = match emit_res {
                    Ok(v) => v,
                    Err(StepAttemptError::Retryable(kind)) => {
                        last_failure = Some(kind);
                        stats.rejected_steps += 1;
                        book_retryable_failure(kind, &mut counters);
                        if step_h <= h_min {
                            stop_reason = Some(DriverStopReason::MinimumStep);
                            break;
                        }
                        h = (step_h * 0.25).clamp(h_min, h_max);
                        continue;
                    }
                    Err(StepAttemptError::FatalCallback) => {
                        stop_reason = Some(DriverStopReason::FatalCallback);
                        break;
                    }
                    Err(StepAttemptError::Fatal(e)) => return Err(e),
                };

                self.y_cur.copy_from_slice(&self.y_new);
                t = t_next;
                last_rejected_step = None;
                fresh_state = false;
                last_failure = None;
                next_sample += staged_count;
                stats.emitted_samples += staged_count;
                stats.accepted_steps += 1;
                counters.accepted_steps += 1;
                if lifted {
                    stats.lazy_quintic_second_solves += 1;
                }
                stats.max_dual_transport_bound = stats.max_dual_transport_bound.max(b_dual);
                stats.max_krylov_lift_majorant = stats.max_krylov_lift_majorant.max(lift_majorant);
                stats.max_outward_dense_width = stats.max_outward_dense_width.max(step_max_width);
                h = rodas_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    step_h,
                    combined_err,
                    true,
                    false,
                )?
                .clamp(h_min, h_max);
            } else {
                let kind = if combined_err.is_finite() {
                    if err_end <= 1.0 && eta_mid > 1.0 {
                        stats.interior_control_rejections += 1;
                    }
                    AdaptiveFailureKind::LocalError
                } else {
                    AdaptiveFailureKind::NonFinite
                };
                last_failure = Some(kind);
                stats.rejected_steps += 1;
                book_retryable_failure(kind, &mut counters);
                if step_h <= h_min {
                    stop_reason = Some(DriverStopReason::MinimumStep);
                    break;
                }
                h = rodas_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    step_h,
                    combined_err,
                    false,
                    false,
                )?
                .clamp(h_min, h_max);
            }
        }

        final_state_out.copy_from_slice(&self.y_cur);
        let partial = if t < tf {
            let reason = stop_reason.unwrap_or(DriverStopReason::AttemptBudget);
            Some(DriverPartial {
                t,
                y: final_state_out.to_vec(),
                reason,
                last_failure,
                h_next: None,
            })
        } else {
            None
        };
        Ok((t, counters, stats, partial, driver))
    }

    /// Allocate output buffers and integrate on `requested_times`.
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
    ) -> CoreResult<(ComposedJvpDiscreteQuinticResult, Vec<Vec<f64>>)> {
        let mut out_states = vec![vec![0.0_f64; self.n]; requested_times.len()];
        let mut final_state = vec![0.0_f64; self.n];
        let (final_time, counters, stats, partial, driver) = self.integrate_sampled_into(
            problem,
            t_span,
            y0,
            requested_times,
            adaptive,
            &mut out_states,
            &mut final_state,
        )?;
        Ok((
            ComposedJvpDiscreteQuinticResult {
                final_time,
                final_state,
                counters,
                stats,
                partial,
                driver,
            },
            out_states,
        ))
    }
}

// ============================================================================
// 4. TRI_GARK5 Refutation Witness (#01, #05, #09)
// ============================================================================

/// Machine-checked algebraic refutation witness for `TRI_GARK5` `#01/#05/#09`.
#[derive(Clone, Debug, Serialize)]
pub struct TriGark5RefutationWitness {
    /// Exact order-2 `E-R` coupling defect for `#05` (`-419/1536`).
    pub proposal_05_defect: f64,
    /// Exact order-2 `E-R` coupling defect for `#09` (`-35/768`).
    pub proposal_09_defect: f64,
    /// Exact order-2 `R-I` coupling defect for `#01`.
    pub proposal_01_defect: f64,
    /// Exact pure-`I` `ARK43` order-5 quadrature defect (`!= 0`).
    pub pure_i_order5_defect: f64,
}

/// Verify the `TRI_GARK5` `#01/#05/#09` order-2 coupling and pure-`I` order-4 refutation witness.
pub fn verify_tri_gark5_refutation_witness() -> CoreResult<TriGark5RefutationWitness> {
    let coeffs = rodas5p_coefficients()?;
    let b_e_0 = 35.0_f64 / 384.0_f64;
    let proposal_05_defect = 0.25 * (1.0 - b_e_0) - 0.5;
    let proposal_09_defect = 0.50 * (1.0 - b_e_0) - 0.5;
    let b_r_sum_tail: f64 = coeffs.b[1..].iter().sum();
    let proposal_01_defect = 0.50 * b_r_sum_tail - 0.5;

    let tab = &ARK4_3_6L2SA_TABLEAU;
    let mut quad5 = 0.0_f64;
    for i in 0..tab.b.len() {
        let ci = tab.c[i];
        quad5 += tab.b[i] * ci * ci * ci * ci;
    }
    let pure_i_order5_defect = quad5 - 0.2;

    if proposal_05_defect.abs() <= 0.2
        || proposal_09_defect.abs() <= 0.04
        || proposal_01_defect.abs() <= 0.05
        || pure_i_order5_defect.abs() <= 1.0e-6
    {
        return Err(CoreError::InvalidInput(
            "TRI_GARK5 refutation witness unexpectedly vanished".into(),
        ));
    }
    Ok(TriGark5RefutationWitness {
        proposal_05_defect,
        proposal_09_defect,
        proposal_01_defect,
        pure_i_order5_defect,
    })
}

#[cfg(test)]
mod dense_cache_regressions {
    use super::*;
    use rodas5p_integrators::SparseLinearPart;
    use rodas5p_integrators::evo_wave02::ShiftedStructureBandLinear;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    const TEST_H: f64 = 1.0 / 32.0;

    fn problems(
        fail_midpoint: Arc<AtomicBool>,
    ) -> (ImexSplitProblem, OdeProblem, SparseLinearPart) {
        let fail_split = fail_midpoint.clone();
        let split = ImexSplitProblem::new(
            "dense-cache-unit",
            4,
            true,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                if fail_split.load(Ordering::Relaxed) && t.to_bits() == (0.5 * TEST_H).to_bits() {
                    return Err(CoreError::FatalCallback(
                        "midpoint after cache build".into(),
                    ));
                }
                for (o, &v) in out.iter_mut().zip(y) {
                    *o = -0.1 * v * v;
                }
                Ok(())
            }),
        )
        .unwrap()
        .with_nonlinear_jvp(Arc::new(|_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for ((o, &yi), &vi) in out.iter_mut().zip(y).zip(v) {
                *o = -0.2 * yi * vi;
            }
            Ok(())
        }));
        let full = OdeProblem::new(
            "dense-cache-unit",
            4,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                if fail_midpoint.load(Ordering::Relaxed) && t.to_bits() == (0.5 * TEST_H).to_bits()
                {
                    return Err(CoreError::FatalCallback(
                        "midpoint after cache build".into(),
                    ));
                }
                for (i, (o, &v)) in out.iter_mut().zip(y).enumerate() {
                    *o = -(4.0 + i as f64) * v - 0.1 * v * v;
                }
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(|_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                for (i, ((o, &yi), &vi)) in out.iter_mut().zip(y).zip(v).enumerate() {
                    *o = (-(4.0 + i as f64) - 0.2 * yi) * vi;
                }
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let linear = SparseLinearPart::new(
            4,
            4,
            vec![0, 1, 2, 3, 4],
            vec![0, 1, 2, 3],
            vec![-4.0, -5.0, -6.0, -7.0],
        )
        .unwrap();
        (split, full, linear)
    }

    fn config(h: f64, adaptive: bool) -> AdaptiveStepConfig {
        AdaptiveStepConfig {
            rtol: if adaptive { 1e-9 } else { 1.0 },
            atol: if adaptive { 1e-12 } else { 1.0 },
            initial_step: h,
            min_step: if adaptive { 1e-10 } else { h },
            max_step: h,
            max_attempts: 2000,
            ..AdaptiveStepConfig::default()
        }
    }

    fn queries(m: usize, h: f64) -> Vec<f64> {
        (0..=m + 1).map(|i| h * i as f64 / (m + 1) as f64).collect()
    }

    fn assert_bits(left: &[f64], right: &[f64]) {
        assert_eq!(
            left.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            right.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn c2_completed_cache_matches_reference_and_m0_stays_lazy_across_reuse() {
        let (split, _, linear) = problems(Arc::new(AtomicBool::new(false)));
        for lifted in [false, true] {
            let mut cfg = ComposedResidualQuinticConfig::candidate_w6_c2();
            cfg.enable_quintic_lift = lifted;
            let mut cached = ComposedResidualQuinticWorkspace::new(4, cfg.clone()).unwrap();
            let mut reference = ComposedResidualQuinticWorkspace::new(4, cfg).unwrap();
            reference.dense_rows_reference = true;
            let mut backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
            let mut backend_ref =
                ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
            for (epoch, m) in [16, 0, 1, 16].into_iter().enumerate() {
                let initial = [1.0 + 0.1 * epoch as f64, 1.2, 0.7, 0.4];
                let times = queries(m, TEST_H);
                let before = cached.dense_rows_builds;
                let (a, sa) = cached
                    .integrate_sampled_observed(
                        &split,
                        &mut backend,
                        None,
                        (0.0, TEST_H),
                        &initial,
                        &times,
                        &config(TEST_H, false),
                    )
                    .unwrap();
                let (b, sb) = reference
                    .integrate_sampled_observed(
                        &split,
                        &mut backend_ref,
                        None,
                        (0.0, TEST_H),
                        &initial,
                        &times,
                        &config(TEST_H, false),
                    )
                    .unwrap();
                assert!(a.partial.is_none() && b.partial.is_none());
                assert_eq!(a.stats.accepted_steps, 1);
                assert_bits(&a.final_state, &b.final_state);
                assert_eq!(sa.len(), sb.len());
                for (x, y) in sa.iter().zip(&sb) {
                    assert_bits(x, y);
                }
                assert_eq!(format!("{:?}", a.counters), format!("{:?}", b.counters));
                assert_eq!(format!("{:?}", a.stats), format!("{:?}", b.stats));
                assert_eq!(cached.dense_rows_builds - before, usize::from(m > 0));
                assert_eq!(
                    a.stats.lazy_interior_lift_steps,
                    usize::from(lifted && m > 0)
                );
                if m > 0 {
                    for q in 0..4 {
                        assert_bits(&cached.dense_rows[q], &cached.compute_dense_rows_k(q));
                    }
                }
            }
        }
    }

    #[test]
    fn c3_completed_cache_matches_reference_after_real_suffix_replay() {
        let (_, full, _) = problems(Arc::new(AtomicBool::new(false)));
        for lifted in [false, true] {
            let mut cfg = ComposedJvpDiscreteQuinticConfig::candidate_w6_c3();
            cfg.enable_quintic_lift = lifted;
            let mut cached = ComposedJvpDiscreteQuinticWorkspace::new(4, cfg.clone()).unwrap();
            let mut reference = ComposedJvpDiscreteQuinticWorkspace::new(4, cfg).unwrap();
            reference.dense_rows_reference = true;
            for (epoch, m) in [16, 0, 1, 16].into_iter().enumerate() {
                // This private test hook forces the existing real causal suffix-replay code,
                // even when its diagnostic threshold would already accept this easy model.
                cached.force_dense_cache_replay_once = true;
                reference.force_dense_cache_replay_once = true;
                let initial = [1.0 + 0.1 * epoch as f64, 1.2, 0.7, 0.4];
                let times = queries(m, TEST_H);
                let before = cached.dense_rows_builds;
                let (a, sa) = cached
                    .integrate_sampled_observed(
                        &full,
                        (0.0, TEST_H),
                        &initial,
                        &times,
                        &config(TEST_H, false),
                    )
                    .unwrap();
                let (b, sb) = reference
                    .integrate_sampled_observed(
                        &full,
                        (0.0, TEST_H),
                        &initial,
                        &times,
                        &config(TEST_H, false),
                    )
                    .unwrap();
                assert!(a.partial.is_none() && b.partial.is_none());
                assert_eq!(a.stats.accepted_steps, 1);
                assert_eq!(a.stats.dual_fallback_triggers, 1);
                assert!(a.stats.stage_solves > 8);
                assert_eq!(cached.dense_rows_builds - before, 1);
                assert_bits(&a.final_state, &b.final_state);
                assert_eq!(sa.len(), sb.len());
                for (x, y) in sa.iter().zip(&sb) {
                    assert_bits(x, y);
                }
                assert_eq!(format!("{:?}", a.counters), format!("{:?}", b.counters));
                assert_eq!(format!("{:?}", a.stats), format!("{:?}", b.stats));
                for q in 0..4 {
                    assert_bits(&cached.dense_rows[q], &cached.compute_dense_rows_u(q));
                }
            }
        }
    }

    #[test]
    fn dense_cache_matches_reference_through_rejected_attempts() {
        let (split, full, linear) = problems(Arc::new(AtomicBool::new(false)));
        let initial = [1.0, 1.2, 0.7, 0.4];
        let h = 0.5;
        let times = queries(16, h);
        let mut c2 = ComposedResidualQuinticWorkspace::new(
            4,
            ComposedResidualQuinticConfig::candidate_w6_c2(),
        )
        .unwrap();
        let mut r2 = ComposedResidualQuinticWorkspace::new(
            4,
            ComposedResidualQuinticConfig::candidate_w6_c2(),
        )
        .unwrap();
        r2.dense_rows_reference = true;
        let mut l2 = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
        let mut lr2 = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
        let (a, sa) = c2
            .integrate_sampled_observed(
                &split,
                &mut l2,
                None,
                (0.0, h),
                &initial,
                &times,
                &config(h, true),
            )
            .unwrap();
        let (b, sb) = r2
            .integrate_sampled_observed(
                &split,
                &mut lr2,
                None,
                (0.0, h),
                &initial,
                &times,
                &config(h, true),
            )
            .unwrap();
        assert!(a.partial.is_none() && b.partial.is_none());
        assert!(a.stats.rejected_steps > 0);
        assert_bits(&a.final_state, &b.final_state);
        assert_eq!(sa.len(), sb.len());
        for (x, y) in sa.iter().zip(&sb) {
            assert_bits(x, y);
        }
        assert_eq!(format!("{:?}", a.stats), format!("{:?}", b.stats));
        assert_eq!(format!("{:?}", a.counters), format!("{:?}", b.counters));
        let mut c3 = ComposedJvpDiscreteQuinticWorkspace::new(
            4,
            ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
        )
        .unwrap();
        let mut r3 = ComposedJvpDiscreteQuinticWorkspace::new(
            4,
            ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
        )
        .unwrap();
        r3.dense_rows_reference = true;
        let (a, sa) = c3
            .integrate_sampled_observed(&full, (0.0, h), &initial, &times, &config(h, true))
            .unwrap();
        let (b, sb) = r3
            .integrate_sampled_observed(&full, (0.0, h), &initial, &times, &config(h, true))
            .unwrap();
        assert!(a.partial.is_none() && b.partial.is_none());
        assert!(a.stats.rejected_steps > 0);
        assert_bits(&a.final_state, &b.final_state);
        assert_eq!(sa.len(), sb.len());
        for (x, y) in sa.iter().zip(&sb) {
            assert_bits(x, y);
        }
        assert_eq!(format!("{:?}", a.stats), format!("{:?}", b.stats));
        assert_eq!(format!("{:?}", a.counters), format!("{:?}", b.counters));
    }

    #[test]
    fn dense_cache_midpoint_failure_preserves_outputs_and_next_call_rebuilds() {
        let fail = Arc::new(AtomicBool::new(true));
        let (split, full, linear) = problems(fail.clone());
        let initial = [1.0, 1.2, 0.7, 0.4];
        let times = queries(3, TEST_H);
        let mut output = vec![vec![42.0; 4]; times.len()];
        let mut final_state = vec![42.0; 4];
        let mut c2 = ComposedResidualQuinticWorkspace::new(
            4,
            ComposedResidualQuinticConfig::candidate_w6_c2(),
        )
        .unwrap();
        let mut backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
        let (_, _, stats, partial, _) = c2
            .integrate_sampled_into(
                &split,
                &mut backend,
                None,
                (0.0, TEST_H),
                &initial,
                &times,
                &config(TEST_H, false),
                &mut output,
                &mut final_state,
            )
            .unwrap();
        assert!(partial.is_some());
        assert_eq!(stats.accepted_steps, 0);
        assert_eq!(c2.dense_rows_builds, 1);
        assert_bits(&output[0], &initial);
        assert!(output[1..].iter().flatten().all(|&v| v == 42.0));
        assert_bits(&final_state, &initial);
        fail.store(false, Ordering::Relaxed);
        let (a, _) = c2
            .integrate_sampled_observed(
                &split,
                &mut backend,
                None,
                (0.0, TEST_H),
                &initial,
                &times,
                &config(TEST_H, false),
            )
            .unwrap();
        assert!(a.partial.is_none());
        assert_eq!(c2.dense_rows_builds, 2);
        fail.store(true, Ordering::Relaxed);
        output.iter_mut().for_each(|row| row.fill(42.0));
        let mut c3 = ComposedJvpDiscreteQuinticWorkspace::new(
            4,
            ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
        )
        .unwrap();
        let (_, _, stats, partial, _) = c3
            .integrate_sampled_into(
                &full,
                (0.0, TEST_H),
                &initial,
                &times,
                &config(TEST_H, false),
                &mut output,
                &mut final_state,
            )
            .unwrap();
        assert!(partial.is_some());
        assert_eq!(stats.accepted_steps, 0);
        assert_eq!(c3.dense_rows_builds, 1);
        assert_bits(&output[0], &initial);
        assert!(output[1..].iter().flatten().all(|&v| v == 42.0));
        assert_bits(&final_state, &initial);
        fail.store(false, Ordering::Relaxed);
        let (a, _) = c3
            .integrate_sampled_observed(
                &full,
                (0.0, TEST_H),
                &initial,
                &times,
                &config(TEST_H, false),
            )
            .unwrap();
        assert!(a.partial.is_none());
        assert_eq!(c3.dense_rows_builds, 2);
    }

    #[test]
    fn phase_probe_arms_match_production_across_all_12_cells() {
        let h = TEST_H;
        let fixed_cfg = config(h, false);
        let lambda = |i: usize| 4.0 + (i % 13) as f64 * 0.25;
        let build_diag_model = |n: usize| {
            let split = ImexSplitProblem::new(
                "phase-probe-parity",
                n,
                true,
                Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
                    for (o, &v) in out.iter_mut().zip(y) {
                        *o = -0.1 * v * v;
                    }
                    Ok(())
                }),
            )
            .unwrap()
            .with_nonlinear_jvp(Arc::new(
                move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    for ((o, &yi), &vi) in out.iter_mut().zip(y).zip(v) {
                        *o = -0.2 * yi * vi;
                    }
                    Ok(())
                },
            ));
            let full = OdeProblem::new(
                "phase-probe-parity",
                n,
                Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
                    for (i, (o, &v)) in out.iter_mut().zip(y).enumerate() {
                        *o = -lambda(i) * v - 0.1 * v * v;
                    }
                    Ok(())
                }),
                None,
                None,
                Some(Arc::new(
                    move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                        for (i, ((o, &yi), &vi)) in out.iter_mut().zip(y).zip(v).enumerate() {
                            *o = (-lambda(i) - 0.2 * yi) * vi;
                        }
                        Ok(())
                    },
                )),
                None,
                true,
                None,
                None,
            )
            .unwrap();
            let linear = SparseLinearPart::new(
                n,
                n,
                (0..=n).collect(),
                (0..n).collect(),
                (0..n).map(lambda).map(|v| -v).collect(),
            )
            .unwrap();
            let y0: Vec<f64> = (0..n).map(|i| 1.0 + i as f64 / (2 * n) as f64).collect();
            (split, full, linear, y0)
        };

        let c2_cells = [
            (32_usize, 16_usize, false),
            (32, 16, true),
            (32, 0, false),
            (512, 16, false),
        ];
        for (n, m, lift) in c2_cells {
            let (split, _, linear, y0) = build_diag_model(n);
            let ts = queries(m, h);
            let mut cfg = ComposedResidualQuinticConfig::candidate_w6_c2();
            cfg.enable_quintic_lift = lift;
            let mut ws_prod = ComposedResidualQuinticWorkspace::new(n, cfg.clone()).unwrap();
            let mut ws_off =
                ComposedResidualQuinticWorkspace::new_for_phase_probe(n, cfg.clone(), false)
                    .unwrap();
            let mut ws_on =
                ComposedResidualQuinticWorkspace::new_for_phase_probe(n, cfg, true).unwrap();
            let mut b_prod = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
            let mut out_prod = vec![vec![0.0; n]; ts.len()];
            let mut fy_prod = vec![0.0; n];
            let (t_p, c_p, s_p, part_p, _) = ws_prod
                .integrate_sampled_into(
                    &split,
                    &mut b_prod,
                    None,
                    (0.0, h),
                    &y0,
                    &ts,
                    &fixed_cfg,
                    &mut out_prod,
                    &mut fy_prod,
                )
                .unwrap();
            assert!(part_p.is_none());

            for measure in [false, true] {
                let mut b_off =
                    ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
                let mut b_on =
                    ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
                let mut out_off = vec![vec![0.0; n]; ts.len()];
                let mut fy_off = vec![0.0; n];
                let mut ph_off = DenseCachePhaseNanos::default();
                let (t_o, c_o, s_o, part_o, _) = if measure {
                    ws_off.integrate_sampled_into_phase_probe::<false, true>(
                        &split,
                        &mut b_off,
                        None,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_off,
                        &mut fy_off,
                        Some(&mut ph_off),
                    )
                } else {
                    ws_off.integrate_sampled_into_phase_probe::<false, false>(
                        &split,
                        &mut b_off,
                        None,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_off,
                        &mut fy_off,
                        None,
                    )
                }
                .unwrap();
                let mut out_on = vec![vec![0.0; n]; ts.len()];
                let mut fy_on = vec![0.0; n];
                let mut ph_on = DenseCachePhaseNanos::default();
                let (t_n, c_n, s_n, part_n, _) = if measure {
                    ws_on.integrate_sampled_into_phase_probe::<true, true>(
                        &split,
                        &mut b_on,
                        None,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_on,
                        &mut fy_on,
                        Some(&mut ph_on),
                    )
                } else {
                    ws_on.integrate_sampled_into_phase_probe::<true, false>(
                        &split,
                        &mut b_on,
                        None,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_on,
                        &mut fy_on,
                        None,
                    )
                }
                .unwrap();
                assert!(part_o.is_none() && part_n.is_none());
                assert_eq!(t_o.to_bits(), t_p.to_bits());
                assert_eq!(t_n.to_bits(), t_p.to_bits());
                assert_bits(&fy_off, &fy_prod);
                assert_bits(&fy_on, &fy_prod);
                for idx in 0..ts.len() {
                    assert_bits(&out_off[idx], &out_prod[idx]);
                    assert_bits(&out_on[idx], &out_prod[idx]);
                }
                assert_eq!(format!("{c_o:?}"), format!("{c_p:?}"));
                assert_eq!(format!("{c_n:?}"), format!("{c_p:?}"));
                assert_eq!(format!("{s_o:?}"), format!("{s_p:?}"));
                assert_eq!(format!("{s_n:?}"), format!("{s_p:?}"));
                if measure {
                    assert_eq!(ph_off.refresh_calls, 0);
                    assert_eq!(ph_on.refresh_calls, u64::from(m > 0));
                    let expected_reads = (n as u64) * (2 * m as u64 + u64::from(lift && m > 0));
                    assert_eq!(ph_off.dense_row_reads, expected_reads);
                    assert_eq!(ph_on.dense_row_reads, expected_reads);
                }
            }
        }

        let c3_cells = [
            (32_usize, 1_usize, true),
            (32, 1, false),
            (32, 16, true),
            (512, 1, true),
            (512, 16, true),
        ];
        for (n, m, lift) in c3_cells {
            let (_, full, _, y0) = build_diag_model(n);
            let ts = queries(m, h);
            let mut cfg = ComposedJvpDiscreteQuinticConfig::candidate_w6_c3();
            cfg.enable_quintic_lift = lift;
            let mut ws_prod = ComposedJvpDiscreteQuinticWorkspace::new(n, cfg.clone()).unwrap();
            let mut ws_off =
                ComposedJvpDiscreteQuinticWorkspace::new_for_phase_probe(n, cfg.clone(), false)
                    .unwrap();
            let mut ws_on =
                ComposedJvpDiscreteQuinticWorkspace::new_for_phase_probe(n, cfg, true).unwrap();
            let mut out_prod = vec![vec![0.0; n]; ts.len()];
            let mut fy_prod = vec![0.0; n];
            let (t_p, c_p, s_p, part_p, _) = ws_prod
                .integrate_sampled_into(
                    &full,
                    (0.0, h),
                    &y0,
                    &ts,
                    &fixed_cfg,
                    &mut out_prod,
                    &mut fy_prod,
                )
                .unwrap();
            assert!(part_p.is_none());

            for measure in [false, true] {
                let mut out_off = vec![vec![0.0; n]; ts.len()];
                let mut fy_off = vec![0.0; n];
                let mut ph_off = DenseCachePhaseNanos::default();
                let (t_o, c_o, s_o, part_o, _) = if measure {
                    ws_off.integrate_sampled_into_phase_probe::<false, true>(
                        &full,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_off,
                        &mut fy_off,
                        Some(&mut ph_off),
                    )
                } else {
                    ws_off.integrate_sampled_into_phase_probe::<false, false>(
                        &full,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_off,
                        &mut fy_off,
                        None,
                    )
                }
                .unwrap();
                let mut out_on = vec![vec![0.0; n]; ts.len()];
                let mut fy_on = vec![0.0; n];
                let mut ph_on = DenseCachePhaseNanos::default();
                let (t_n, c_n, s_n, part_n, _) = if measure {
                    ws_on.integrate_sampled_into_phase_probe::<true, true>(
                        &full,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_on,
                        &mut fy_on,
                        Some(&mut ph_on),
                    )
                } else {
                    ws_on.integrate_sampled_into_phase_probe::<true, false>(
                        &full,
                        (0.0, h),
                        &y0,
                        &ts,
                        &fixed_cfg,
                        &mut out_on,
                        &mut fy_on,
                        None,
                    )
                }
                .unwrap();
                assert!(part_o.is_none() && part_n.is_none());
                assert_eq!(t_o.to_bits(), t_p.to_bits());
                assert_eq!(t_n.to_bits(), t_p.to_bits());
                assert_bits(&fy_off, &fy_prod);
                assert_bits(&fy_on, &fy_prod);
                for idx in 0..ts.len() {
                    assert_bits(&out_off[idx], &out_prod[idx]);
                    assert_bits(&out_on[idx], &out_prod[idx]);
                }
                assert_eq!(format!("{c_o:?}"), format!("{c_p:?}"));
                assert_eq!(format!("{c_n:?}"), format!("{c_p:?}"));
                assert_eq!(format!("{s_o:?}"), format!("{s_p:?}"));
                assert_eq!(format!("{s_n:?}"), format!("{s_p:?}"));
                if measure {
                    assert_eq!(ph_off.refresh_calls, 0);
                    assert_eq!(ph_on.refresh_calls, 1);
                    let expected_reads = (n as u64) * (1 + 2 * m as u64);
                    assert_eq!(ph_off.dense_row_reads, expected_reads);
                    assert_eq!(ph_on.dense_row_reads, expected_reads);
                }
            }
        }
    }
}
