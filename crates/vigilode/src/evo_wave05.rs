//! Opt-in VIGILODE-EVO-v1.0 wave05 native consumers (`CAUSAL_CHART`, `DENSE_DEFECT`, `GOAL_CONSTRAINT`).
//!
//! Implements the three selected `W5` candidates (zero hot-loop heap allocations, strict
//! permission enforcement, sound outward `directed::Interval` enclosures, transactional rejection,
//! unified clock/short-span/fatal-callback guards) plus module-port verification witnesses:
//! - `#02` `CC-02` (`CausalAffineChartWorkspace`): step-local causal affine chart over
//!   `ARK4(3)6L[2]SA` with cancellation-free scaled increments (`H_gz[i] = 4 (z_i - prev_sum)`,
//!   `2 apply_l/step` vs `6` for `CC-seed`, optional declared [`ExponentialCofactor`]).
//! - `#04` `DD-04` (`DenseDefectQuinticRunner`): requested-only non-clipping RODAS5P sparse-LU
//!   runner with lazy double-resolvent quintic lift `p_5(theta)` lifting stiff dense local order
//!   from `O(h^4)` to `O(h^5)` while preserving exact endpoints and L-stability.
//! - `#06` `GC-06` (`GoalConstraintDiscreteStageWorkspace`): strict matrix-free JVP-only raw-`U`
//!   RODAS5P (`jacobian_builds == 0`) with 8x8 discrete-stage adjoint tolerance allocation
//!   (`allocate_transpose_stage_tolerances`) and linearized `kappa`-parameterized outward residual
//!   transport diagnostic `B_dual` with causal multi-stage fallback re-solve.
//!
//! `B_dual` is conditional on the supplied frozen-J majorant model and resolvent gain.
//! It omits stage-Jacobian variation `Df(t_i,Y_i) - J_0`, so it is not a certificate for
//! general nonlinear or time-dependent residual transport. Outward reconstruction widths
//! enclose arithmetic evaluation of the stored polynomial, not the exact ODE trajectory.
//!
//! Research opt-in only. Does not alter VigilODE production defaults or original G0 criteria.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, LinearMethod, LinearOperator, LinearSolverConfig,
    OperatorApplicationWork, PreconditionerKind, Rodas5pCoefficients, WorkCounters,
    directed::{Interval, add_up, check_binary64_environment, mul_up, sub_up},
    frg_imex_algebra::{ARK4_3_6L2SA_TABLEAU, allocate_transpose_stage_tolerances},
    invariant_module::{InvariantModuleConfig, InvariantModulePlan},
    laguerre_adjoint::laguerre_adjoint_envelopes_counted,
    rodas5p_coefficients, safe_l2, scaled_error_component,
};
use rodas5p_integrators::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, DriverPartial,
    DriverStopReason, ImexSplitProblem, ImexStiffLinear, ObservedIntegrationResult, OdeProblem,
    StageLinearSystem,
    evo_wave03::quartic_value_and_derivative_at,
    frg_discrete_goal::{
        Boundary as FrgGoalBoundary, LocalMode as FrgGoalLocalMode,
        OperatorPolicy as FrgGoalOpPolicy, Options as FrgGoalOptions, Quadratic as FrgGoalQuad,
        Reference as FrgGoalReference, native_decay,
    },
    represented_adaptive_end_step, rodas_next_step_after_attempt,
};
use rodas5p_krylov::{StagedGmresConfig, StagedGmresWorkspace, solve_staged_gmres};
use serde::Serialize;

use crate::{
    ExponentialCofactor,
    spatial::{DiffusionGrid, SpatialAdjointRoute, SpatialAdjointWorkspace, SpatialRows},
};

/// Driver identifier for wave05 `CAUSAL_CHART` candidate `#02` (`CC-02`).
pub const EVO_W5_CC_02_DRIVER_ID: &str = "evo-w5-causal-affine-cc02-v1";
/// Driver identifier for wave05 `CAUSAL_CHART` seed (`CC-seed`).
pub const EVO_W5_CC_SEED_DRIVER_ID: &str = "evo-w5-causal-identity-seed-v1";
/// Driver identifier for wave05 `DENSE_DEFECT` candidate `#04` (`DD-04`).
pub const EVO_W5_DD_04_DRIVER_ID: &str = "evo-w5-dense-defect-quintic-dd04-v1";
/// Driver identifier for wave05 `DENSE_DEFECT` seed (`DD-seed`).
pub const EVO_W5_DD_SEED_DRIVER_ID: &str = "evo-w5-dense-defect-quartic-seed-v1";
/// Driver identifier for wave05 `GOAL_CONSTRAINT` candidate `#06` (`GC-06`).
pub const EVO_W5_GC_06_DRIVER_ID: &str = "evo-w5-goal-constraint-discrete-stage-gc06-v1";
/// Driver identifier for wave05 `GOAL_CONSTRAINT` seed (`GC-seed`).
pub const EVO_W5_GC_SEED_DRIVER_ID: &str = "evo-w5-goal-constraint-uniform-seed-v1";

const ARK_STAGES: usize = 6;
const RODAS_STAGES: usize = 8;

// ============================================================================
// Shared Zero-Alloc Attempt Errors, Guards, Clock & Sound Outward Intervals
// ============================================================================

/// Zero-allocation internal error classification for step attempts (C9 B-2 fix).
///
/// Locally detected retryable failures (`NonFinite`, `LinearSolve`, `NonlinearSolve`)
/// return `Retryable(AdaptiveFailureKind)` without allocating a `String`.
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
            "requested_times must start at t0".into(),
        ));
    }
    if requested_times[requested_times.len() - 1] != tf {
        return Err(CoreError::InvalidInput(
            "requested_times must end at tf".into(),
        ));
    }
    Ok(())
}

fn validate_output_buffers(
    n: usize,
    req_len: usize,
    out_states: &[Vec<f64>],
    final_out: &[f64],
) -> CoreResult<()> {
    if out_states.len() != req_len || final_out.len() != n {
        return Err(CoreError::Dimension(
            "preallocated output slice dimensions do not match requested_times or state dimension"
                .into(),
        ));
    }
    for row in out_states {
        if row.len() != n {
            return Err(CoreError::Dimension(
                "preallocated sample row length differs from system dimension".into(),
            ));
        }
    }
    Ok(())
}

#[inline(always)]
fn propose_ark4_step(h: f64, err: f64, accepted: bool, h_min: f64, h_max: f64) -> f64 {
    let fac = if !err.is_finite() {
        0.25
    } else if err <= 1.0e-15 {
        if accepted { 4.0 } else { 0.5 }
    } else {
        let raw = 0.9 * err.powf(-0.25);
        if accepted {
            raw.clamp(0.5, 4.0)
        } else {
            raw.clamp(0.1, 0.5)
        }
    };
    (h * fac).clamp(h_min, h_max)
}

#[inline(always)]
fn outward_theta_interval(tq: f64, t: f64, step_h: f64) -> AttemptResult<Interval> {
    let num = Interval::point(tq)?.sub(Interval::point(t)?)?;
    let raw = num.div(Interval::point(step_h)?)?;
    Ok(Interval::new(
        raw.lo.clamp(0.0, 1.0),
        raw.hi.clamp(0.0, 1.0),
    )?)
}

#[inline(always)]
fn outward_affine_cubic_width(
    y0: f64,
    dv: f64,
    zd1: f64,
    zd2: f64,
    zd3: f64,
    theta_iv: Interval,
    cof_prim: f64,
) -> AttemptResult<f64> {
    let iy0 = Interval::point(y0)?;
    let idv = Interval::point(dv)?;
    let i1 = Interval::point(zd1)?;
    let i2 = Interval::point(zd2)?;
    let i3 = Interval::point(zd3)?;
    let lift = iy0.add(theta_iv.mul(idv)?)?;
    let poly = theta_iv.mul(i1.add(theta_iv.mul(i2.add(theta_iv.mul(i3)?)?)?)?)?;
    let mut total = lift.add(poly)?;
    if cof_prim != 0.0 {
        total = total.add(Interval::point(cof_prim)?)?;
    }
    Ok(sub_up(total.hi, total.lo)?.max(f64::MIN_POSITIVE))
}

#[inline(always)]
fn outward_quartic_interval(
    y_old: f64,
    y_new: f64,
    [d0, d1, d2]: [f64; 3],
    theta_iv: Interval,
) -> AttemptResult<Interval> {
    let omt = Interval::point(1.0)?.sub(theta_iv)?;
    let iy0 = Interval::point(y_old)?;
    let iy1 = Interval::point(y_new)?;
    let id0 = Interval::point(d0)?;
    let id1 = Interval::point(d1)?;
    let id2 = Interval::point(d2)?;
    let inner = id0.add(theta_iv.mul(id1.add(theta_iv.mul(id2)?)?)?)?;
    Ok(omt
        .mul(iy0)?
        .add(theta_iv.mul(iy1.add(omt.mul(inner)?)?)?)?)
}

#[inline(always)]
fn outward_quartic_width(
    y_old: f64,
    y_new: f64,
    d: [f64; 3],
    theta_iv: Interval,
) -> AttemptResult<f64> {
    let val = outward_quartic_interval(y_old, y_new, d, theta_iv)?;
    Ok(sub_up(val.hi, val.lo)?.max(f64::MIN_POSITIVE))
}

#[inline(always)]
fn dense_rows_u(dense_h: &[[f64; RODAS_STAGES]; 3], u: &[f64], n: usize, c: usize) -> [f64; 3] {
    let mut d = [0.0; 3];
    for r in 0..3 {
        let mut sum = 0.0;
        let row = &dense_h[r];
        for (j, &h_rj) in row.iter().enumerate() {
            sum += h_rj * u[j * n + c];
        }
        d[r] = sum;
    }
    d
}

type JvpCallbackRef = dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync;

/// Zero-allocation stack-resident `I - h gamma J(t, y)` operator for matrix-free JVP-only GMRES.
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

// ============================================================================
// 1. CAUSAL_CHART (`#02 CC-02` & `CC-seed`)
// ============================================================================

/// Chart selection for [`CausalAffineChartWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum CausalChartMode {
    /// Identity chart (`chart = "identity"`, official `CC-seed`).
    IdentitySeed,
    /// Step-local causal affine chart (`chart = "affine"`, candidate `#02` `CC-02`).
    AffineCausal,
}

/// Configuration for [`CausalAffineChartWorkspace`].
#[derive(Clone, Copy, Debug)]
pub struct CausalAffineChartConfig {
    /// Active chart mode.
    pub mode: CausalChartMode,
    /// Optional declared scalar exponential cofactor carrier (`cofactor_chart.rs`).
    pub cofactor: Option<ExponentialCofactor>,
    /// Target state component index for the declared cofactor carrier.
    pub cofactor_component: Option<usize>,
}

impl CausalAffineChartConfig {
    /// Official `CAUSAL_CHART` seed (`chart = "identity", window = 1, degree = 3`).
    pub fn seed_identity() -> Self {
        Self {
            mode: CausalChartMode::IdentitySeed,
            cofactor: None,
            cofactor_component: None,
        }
    }

    /// Selected wave05 candidate `#02` (`chart = "affine", window = 1, degree = 3`).
    pub fn candidate_02_affine() -> Self {
        Self {
            mode: CausalChartMode::AffineCausal,
            cofactor: None,
            cofactor_component: None,
        }
    }

    /// Selected wave05 candidate `#02` coupled with a declared scalar [`ExponentialCofactor`].
    pub fn candidate_02_with_cofactor(cofactor: ExponentialCofactor, component: usize) -> Self {
        Self {
            mode: CausalChartMode::AffineCausal,
            cofactor: Some(cofactor),
            cofactor_component: Some(component),
        }
    }
}

/// Telemetry emitted by [`CausalAffineChartWorkspace`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct CausalAffineChartStats {
    /// Accepted adaptive steps.
    pub accepted_steps: usize,
    /// Rejected step attempts.
    pub rejected_steps: usize,
    /// Total step attempts.
    pub attempts: usize,
    /// Initial causal forward Euler probes executed when no prior accepted step existed.
    pub initial_causal_probes: u64,
    /// Accepted steps that reused prior causal source slope with zero extra RHS/solve calls.
    pub reuse_slope_steps: u64,
    /// Emitted requested-time samples.
    pub emitted_samples: usize,
    /// Outward `directed::Interval` Horner reconstruction roundoff bound.
    pub max_chart_lift_roundoff_bound: f64,
    /// Whether an explicit scalar cofactor carrier was active.
    pub cofactor_active: bool,
}

/// Result returned by [`CausalAffineChartWorkspace::integrate_sampled_observed`].
#[derive(Clone, Debug)]
pub struct CausalAffineChartResult {
    /// Final reached time.
    pub final_time: f64,
    /// Final state vector.
    pub final_state: Vec<f64>,
    /// Full cumulative work counters.
    pub counters: WorkCounters,
    /// Candidate statistics.
    pub stats: CausalAffineChartStats,
    /// Partial failure diagnostic when `final_time < tf`.
    pub partial: Option<DriverPartial>,
    /// Stable driver identifier.
    pub driver: &'static str,
}

#[derive(Clone, Copy, Debug)]
struct CofactorRuntime {
    cof: ExponentialCofactor,
    comp: usize,
    v0: f64,
    c_prime_0: f64,
}

impl CofactorRuntime {
    /// Derive `c_prime_0 = C'(t0)` accurately even for `t0 > initial_time`, stiff decay rates,
    /// or large epochs `t0` (C9 M-2 fix), without touching frozen `cofactor_chart.rs`.
    fn calibrate(cof: ExponentialCofactor, comp: usize, t0: f64, tf: f64) -> CoreResult<Self> {
        let v0 = cof
            .value(t0)
            .map_err(|m| CoreError::InvalidInput(m.into()))?;
        let p0 = cof
            .primitive(t0)
            .map_err(|m| CoreError::InvalidInput(m.into()))?;
        if v0 == 0.0 {
            return Ok(Self {
                cof,
                comp,
                v0,
                c_prime_0: 0.0,
            });
        }
        let min_dt = (64.0 * f64::EPSILON * t0.abs().max(1.0)).max(f64::MIN_POSITIVE);
        // A large epoch can make the representable-probe floor exceed 1e-3.
        // Keep ordered bounds; unresolved probes return a typed failure below.
        let max_dt = 1.0e-3_f64.max(min_dt);
        let mut dt = (tf - t0).clamp(min_dt, max_dt);
        let mut resolved = None;
        for _ in 0..80 {
            let t_probe = t0 + dt;
            if t_probe <= t0 || !t_probe.is_finite() {
                dt *= 2.0;
                continue;
            }
            let actual_dt = t_probe - t0;
            let v1 = cof
                .value(t_probe)
                .map_err(|m| CoreError::InvalidInput(m.into()))?;
            let ratio = v1 / v0;
            if !ratio.is_finite() || ratio <= 0.0 {
                // Decay too fast over `dt` (underflowed to 0): halve `dt`
                let next_dt = dt * 0.5;
                if next_dt <= 0.0 || t0 + next_dt <= t0 {
                    break;
                }
                dt = next_dt;
            } else if ratio >= 1.0 - 1.0e-12 {
                // Decay too slow over `dt` to resolve `ln(ratio)`: double `dt`
                dt *= 2.0;
                if !dt.is_finite() {
                    break;
                }
            } else {
                let p1 = cof
                    .primitive(t_probe)
                    .map_err(|m| CoreError::InvalidInput(m.into()))?;
                let dp = p1 - p0;
                let rate = -ratio.ln() / actual_dt;
                let denom = -(-rate * actual_dt).exp_m1();
                if rate.is_finite() && denom.is_finite() && denom > 0.0 && dp.is_finite() {
                    let cp0 = rate * (dp / denom);
                    if cp0.is_finite() {
                        resolved = Some(cp0);
                        break;
                    }
                }
                break;
            }
        }
        let c_prime_0 = resolved.ok_or_else(|| {
            CoreError::InvalidInput(
                "unable to resolve ExponentialCofactor derivative C'(t0) within binary64 range"
                    .into(),
            )
        })?;
        Ok(Self {
            cof,
            comp,
            v0,
            c_prime_0,
        })
    }
}

/// Zero-allocation workspace for wave05 `CAUSAL_CHART` (`CC-02` and `CC-seed`).
/// Requires a time-independent linear backend; declared `L(t)` is refused before mutation.
pub struct CausalAffineChartWorkspace {
    n: usize,
    config: CausalAffineChartConfig,
    prepared: bool,
    y_cur: Vec<f64>,
    y_trial: Vec<f64>,
    y_err: Vec<f64>,
    l0: Vec<f64>,
    n0: Vec<f64>,
    prev_n0: Vec<f64>,
    prev_h: f64,
    has_prev_step: bool,
    h2_sig1: Vec<f64>,
    dv: Vec<f64>,
    l_dv: Vec<f64>,
    h_r_slope: Vec<f64>,
    h_gz: Vec<f64>,
    h_fz: Vec<f64>,
    z_stage: Vec<f64>,
    prev_sum: Vec<f64>,
    u_phys: Vec<f64>,
    n_stage: Vec<f64>,
    zd1: Vec<f64>,
    zd2: Vec<f64>,
    zd3: Vec<f64>,
    cof_l_col: Vec<f64>,
    cof_unit: Vec<f64>,
}

impl CausalAffineChartWorkspace {
    /// Allocate reusable buffers for system dimension `dimension`.
    pub fn new(dimension: usize, config: CausalAffineChartConfig) -> CoreResult<Self> {
        check_binary64_environment()?;
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "CausalAffineChartWorkspace requires positive dimension".into(),
            ));
        }
        if config.cofactor.is_some() != config.cofactor_component.is_some() {
            return Err(CoreError::InvalidInput(
                "cofactor and cofactor_component must both be Some or both be None".into(),
            ));
        }
        if let Some(comp) = config.cofactor_component
            && comp >= dimension
        {
            return Err(CoreError::InvalidInput(
                "cofactor_component out of range for system dimension".into(),
            ));
        }
        Ok(Self {
            n: dimension,
            config,
            prepared: false,
            y_cur: vec![0.0; dimension],
            y_trial: vec![0.0; dimension],
            y_err: vec![0.0; dimension],
            l0: vec![0.0; dimension],
            n0: vec![0.0; dimension],
            prev_n0: vec![0.0; dimension],
            prev_h: 0.0,
            has_prev_step: false,
            h2_sig1: vec![0.0; dimension],
            dv: vec![0.0; dimension],
            l_dv: vec![0.0; dimension],
            h_r_slope: vec![0.0; dimension],
            h_gz: vec![0.0; ARK_STAGES * dimension],
            h_fz: vec![0.0; ARK_STAGES * dimension],
            z_stage: vec![0.0; dimension],
            prev_sum: vec![0.0; dimension],
            u_phys: vec![0.0; dimension],
            n_stage: vec![0.0; dimension],
            zd1: vec![0.0; dimension],
            zd2: vec![0.0; dimension],
            zd3: vec![0.0; dimension],
            cof_l_col: vec![0.0; dimension],
            cof_unit: vec![0.0; dimension],
        })
    }

    /// Clear carried causal history and prepared shift state before a reuse call.
    pub fn reset_for_reuse(&mut self) {
        self.prepared = false;
        self.prev_h = 0.0;
        self.has_prev_step = false;
    }

    /// Whether this workspace's most recent shifted prepare succeeded since reset.
    /// The caller-supplied backend owns the factors; this flag never suppresses preparation.
    pub fn is_prepared(&self) -> bool {
        self.prepared
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn eval_nonlinear_chart(
        problem: &ImexSplitProblem,
        t: f64,
        state_reduced: &[f64],
        phys_scratch: &mut [f64],
        out: &mut [f64],
        cof_rt: Option<CofactorRuntime>,
        cof_l_col: &[f64],
        counters: &mut WorkCounters,
    ) -> AttemptResult<()> {
        if let Some(rt) = cof_rt {
            let prim = rt
                .cof
                .primitive(t)
                .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?;
            let val = rt
                .cof
                .value(t)
                .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?;
            let c_prime = if rt.v0 != 0.0 {
                rt.c_prime_0 * (val / rt.v0)
            } else {
                0.0
            };
            phys_scratch.copy_from_slice(state_reduced);
            phys_scratch[rt.comp] = rt
                .cof
                .physical_slow(t, state_reduced[rt.comp])
                .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?;
            problem.eval_nonlinear_into(t, phys_scratch, out, counters)?;
            for (o, &lc) in out.iter_mut().zip(cof_l_col.iter()) {
                *o += prim * lc;
            }
            out[rt.comp] -= c_prime;
            Ok(())
        } else {
            problem.eval_nonlinear_into(t, state_reduced, out, counters)?;
            Ok(())
        }
    }

    #[inline(always)]
    fn write_physical_state(
        t: f64,
        reduced: &[f64],
        dst: &mut [f64],
        cof_rt: Option<CofactorRuntime>,
    ) -> AttemptResult<()> {
        if let Some(rt) = cof_rt {
            let phys_c = rt
                .cof
                .physical_slow(t, reduced[rt.comp])
                .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?;
            if !phys_c.is_finite() {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            if !reduced.iter().all(|v| v.is_finite()) {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            dst.copy_from_slice(reduced);
            dst[rt.comp] = phys_c;
            Ok(())
        } else {
            if !reduced.iter().all(|v| v.is_finite()) {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            dst.copy_from_slice(reduced);
            Ok(())
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn try_step_identity(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t: f64,
        h: f64,
        atol: f64,
        rtol: f64,
        cof_rt: Option<CofactorRuntime>,
        counters: &mut WorkCounters,
    ) -> AttemptResult<f64> {
        let n = self.n;
        let tab = &ARK4_3_6L2SA_TABLEAU;
        let shift = h * tab.gamma;
        let lin_tol = (1.0e-12 * rtol.min(1.0)).max(16.0 * f64::EPSILON);
        // The supplied backend owns its factorization and cache identity across calls.
        self.prepared = false;
        linear.prepare_shifted(t, shift, counters)?;
        self.prepared = true;
        linear.apply_l(t, &self.y_cur, &mut self.l0, counters)?;
        Self::eval_nonlinear_chart(
            problem,
            t,
            &self.y_cur,
            &mut self.u_phys,
            &mut self.n0,
            cof_rt,
            &self.cof_l_col,
            counters,
        )?;
        for c in 0..n {
            self.h_gz[c] = h * self.l0[c];
            self.h_fz[c] = h * self.n0[c];
        }
        for i in 1..ARK_STAGES {
            self.z_stage.copy_from_slice(&self.y_cur);
            for j in 0..i {
                let ai = tab.a_imp[i][j];
                let ae = tab.a_exp[i][j];
                let off = j * n;
                for c in 0..n {
                    self.z_stage[c] += ai * self.h_gz[off + c] + ae * self.h_fz[off + c];
                }
            }
            linear.solve_shifted_into(&self.z_stage, &mut self.prev_sum, lin_tol, counters)?;
            if !self.prev_sum.iter().all(|v| v.is_finite()) {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            let off_i = i * n;
            let ti = t + tab.c[i] * h;
            linear.apply_l(ti, &self.prev_sum, &mut self.l_dv, counters)?;
            Self::eval_nonlinear_chart(
                problem,
                ti,
                &self.prev_sum,
                &mut self.u_phys,
                &mut self.n_stage,
                cof_rt,
                &self.cof_l_col,
                counters,
            )?;
            for c in 0..n {
                let hg = h * self.l_dv[c];
                let hf = h * self.n_stage[c];
                if !hg.is_finite() || !hf.is_finite() {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
                self.h_gz[off_i + c] = hg;
                self.h_fz[off_i + c] = hf;
            }
        }
        self.dv.fill(0.0);
        let (cof_p_old, cof_p_new) = if let Some(rt) = cof_rt {
            (
                rt.cof
                    .primitive(t)
                    .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?,
                rt.cof
                    .primitive(t + h)
                    .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?,
            )
        } else {
            (0.0, 0.0)
        };
        let mut sum_sq = 0.0_f64;
        for c in 0..n {
            let mut inc = 0.0;
            let mut err_c = 0.0;
            let mut d1 = 0.0;
            let mut d2 = 0.0;
            let mut d3 = 0.0;
            for i in 0..ARK_STAGES {
                let tot = self.h_gz[i * n + c] + self.h_fz[i * n + c];
                inc += tab.b[i] * tot;
                err_c += (tab.b[i] - tab.b_hat[i]) * tot;
                d1 += tab.dense_d1[i] * tot;
                d2 += tab.dense_d2[i] * tot;
                d3 += tab.dense_d3[i] * tot;
            }
            let yn = self.y_cur[c] + inc;
            if !yn.is_finite()
                || !err_c.is_finite()
                || !d1.is_finite()
                || !d2.is_finite()
                || !d3.is_finite()
            {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            self.y_trial[c] = yn;
            self.y_err[c] = err_c;
            self.zd1[c] = d1;
            self.zd2[c] = d2;
            self.zd3[c] = d3;
            let (mag_old, mag_new) = if let Some(rt) = cof_rt
                && c == rt.comp
            {
                ((self.y_cur[c] + cof_p_old).abs(), (yn + cof_p_new).abs())
            } else {
                (self.y_cur[c].abs(), yn.abs())
            };
            let sc = atol + rtol * mag_old.max(mag_new);
            let z = scaled_error_component(err_c, sc);
            sum_sq += z * z;
        }
        Ok((sum_sq / (n as f64)).sqrt())
    }

    #[allow(clippy::too_many_arguments)]
    fn try_step_affine(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t: f64,
        h: f64,
        atol: f64,
        rtol: f64,
        cof_rt: Option<CofactorRuntime>,
        counters: &mut WorkCounters,
        stats: &mut CausalAffineChartStats,
    ) -> AttemptResult<f64> {
        let n = self.n;
        let tab = &ARK4_3_6L2SA_TABLEAU;
        let gamma = tab.gamma;
        let inv_gamma = 1.0 / gamma;
        let shift = h * gamma;
        let lin_tol = (1.0e-12 * rtol.min(1.0)).max(16.0 * f64::EPSILON);
        // The supplied backend owns its factorization and cache identity across calls.
        self.prepared = false;
        linear.prepare_shifted(t, shift, counters)?;
        self.prepared = true;
        linear.apply_l(t, &self.y_cur, &mut self.l0, counters)?;
        Self::eval_nonlinear_chart(
            problem,
            t,
            &self.y_cur,
            &mut self.u_phys,
            &mut self.n0,
            cof_rt,
            &self.cof_l_col,
            counters,
        )?;

        if self.has_prev_step && self.prev_h > 0.0 {
            let ratio = h / self.prev_h;
            for c in 0..n {
                let s1 = ratio * (h * (self.n0[c] - self.prev_n0[c]));
                if !s1.is_finite() {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
                self.h2_sig1[c] = s1;
            }
        } else {
            for c in 0..n {
                self.prev_sum[c] = self.y_cur[c] + shift * self.n0[c];
            }
            linear.solve_shifted_into(&self.prev_sum, &mut self.z_stage, lin_tol, counters)?;
            if !self.z_stage.iter().all(|v| v.is_finite()) {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            Self::eval_nonlinear_chart(
                problem,
                t + shift,
                &self.z_stage,
                &mut self.u_phys,
                &mut self.n_stage,
                cof_rt,
                &self.cof_l_col,
                counters,
            )?;
            for c in 0..n {
                let s1 = (h * inv_gamma) * (self.n_stage[c] - self.n0[c]);
                if !s1.is_finite() {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
                self.h2_sig1[c] = s1;
            }
            stats.initial_causal_probes += 1;
        }

        for c in 0..n {
            let rhs_c = h * (self.l0[c] + self.n0[c]) + gamma * self.h2_sig1[c];
            if !rhs_c.is_finite() {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            self.prev_sum[c] = rhs_c;
        }
        linear.solve_shifted_into(&self.prev_sum, &mut self.dv, lin_tol, counters)?;
        if !self.dv.iter().all(|v| v.is_finite()) {
            return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
        }

        linear.apply_l(t, &self.dv, &mut self.l_dv, counters)?;
        for c in 0..n {
            let slope = h * self.l_dv[c] + self.h2_sig1[c];
            if !slope.is_finite() {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            self.h_r_slope[c] = slope;
            self.h_gz[c] = -gamma * slope;
            self.h_fz[c] = 0.0;
        }

        for i in 1..ARK_STAGES {
            let ci = tab.c[i];
            let ci_minus_g = ci - gamma;
            self.prev_sum.fill(0.0);
            for j in 0..i {
                let ai = tab.a_imp[i][j];
                let ae = tab.a_exp[i][j];
                let off = j * n;
                for c in 0..n {
                    self.prev_sum[c] += ai * self.h_gz[off + c] + ae * self.h_fz[off + c];
                }
            }
            for c in 0..n {
                let h_ri = ci_minus_g * self.h_r_slope[c];
                self.n_stage[c] = gamma * h_ri + self.prev_sum[c];
            }
            linear.solve_shifted_into(&self.n_stage, &mut self.z_stage, lin_tol, counters)?;
            let off_i = i * n;
            for c in 0..n {
                let zi = self.z_stage[c];
                let hgz = (zi - self.prev_sum[c]) * inv_gamma;
                let up = self.y_cur[c] + ci * self.dv[c] + zi;
                if !zi.is_finite() || !hgz.is_finite() || !up.is_finite() {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
                self.h_gz[off_i + c] = hgz;
                self.n_stage[c] = up;
            }
            Self::eval_nonlinear_chart(
                problem,
                t + ci * h,
                &self.n_stage,
                &mut self.u_phys,
                &mut self.z_stage,
                cof_rt,
                &self.cof_l_col,
                counters,
            )?;
            for c in 0..n {
                let hfz = h * (self.z_stage[c] - self.n0[c]) - ci * self.h2_sig1[c];
                if !hfz.is_finite() {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
                self.h_fz[off_i + c] = hfz;
            }
        }

        let (cof_p_old, cof_p_new) = if let Some(rt) = cof_rt {
            (
                rt.cof
                    .primitive(t)
                    .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?,
                rt.cof
                    .primitive(t + h)
                    .map_err(|_| StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite))?,
            )
        } else {
            (0.0, 0.0)
        };

        let mut sum_sq = 0.0_f64;
        for c in 0..n {
            let mut z_end = 0.0;
            let mut err_c = 0.0;
            let mut d1 = 0.0;
            let mut d2 = 0.0;
            let mut d3 = 0.0;
            for i in 0..ARK_STAGES {
                let tot = self.h_gz[i * n + c] + self.h_fz[i * n + c];
                z_end += tab.b[i] * tot;
                err_c += (tab.b[i] - tab.b_hat[i]) * tot;
                d1 += tab.dense_d1[i] * tot;
                d2 += tab.dense_d2[i] * tot;
                d3 += tab.dense_d3[i] * tot;
            }
            let yn = (self.y_cur[c] + self.dv[c]) + z_end;
            if !yn.is_finite()
                || !err_c.is_finite()
                || !d1.is_finite()
                || !d2.is_finite()
                || !d3.is_finite()
            {
                return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
            }
            self.y_trial[c] = yn;
            self.y_err[c] = err_c;
            self.zd1[c] = d1;
            self.zd2[c] = d2;
            self.zd3[c] = d3;
            let (mag_old, mag_new) = if let Some(rt) = cof_rt
                && c == rt.comp
            {
                ((self.y_cur[c] + cof_p_old).abs(), (yn + cof_p_new).abs())
            } else {
                (self.y_cur[c].abs(), yn.abs())
            };
            let sc = atol + rtol * mag_old.max(mag_new);
            let z = scaled_error_component(err_c, sc);
            sum_sq += z * z;
        }
        Ok((sum_sq / (n as f64)).sqrt())
    }

    /// Integrate into caller-owned preallocated output buffers with zero hot-loop heap allocations.
    /// Samples use their exact binary64 times; represented steps honor `max_step_policy`.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn integrate_sampled_into(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
    ) -> CoreResult<(
        f64,
        WorkCounters,
        CausalAffineChartStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        adaptive.validate()?;
        let (t0, tf) = t_span;
        let n = self.n;
        if problem.dimension != n || linear.dimension() != n || y0.len() != n {
            return Err(CoreError::Dimension(
                "CausalAffineChartWorkspace dimension mismatch".into(),
            ));
        }
        if !linear.is_time_independent() {
            return Err(CoreError::InvalidInput(
                "CausalAffineChartWorkspace requires a time-independent linear operator".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "initial state y0 contains NaN/Inf".into(),
            ));
        }
        validate_requested_times(t0, tf, requested_times)?;
        validate_output_buffers(n, requested_times.len(), out_states, final_state_out)?;

        let driver = match self.config.mode {
            CausalChartMode::IdentitySeed => EVO_W5_CC_SEED_DRIVER_ID,
            CausalChartMode::AffineCausal => EVO_W5_CC_02_DRIVER_ID,
        };
        let mut counters = WorkCounters::default();
        let mut stats = CausalAffineChartStats {
            cofactor_active: self.config.cofactor.is_some(),
            ..CausalAffineChartStats::default()
        };

        if t0 == tf {
            self.y_cur.copy_from_slice(y0);
            self.has_prev_step = false;
            self.prev_h = 0.0;
            for row in out_states.iter_mut() {
                row.copy_from_slice(y0);
            }
            final_state_out.copy_from_slice(y0);
            stats.emitted_samples = requested_times.len();
            return Ok((t0, counters, stats, None, driver));
        }

        let cof_rt = if let (Some(cof), Some(comp)) =
            (self.config.cofactor, self.config.cofactor_component)
        {
            let rt = CofactorRuntime::calibrate(cof, comp, t0, tf)?;
            self.cof_unit.fill(0.0);
            self.cof_unit[comp] = 1.0;
            linear.apply_l(t0, &self.cof_unit, &mut self.cof_l_col, &mut counters)?;
            Some(rt)
        } else {
            None
        };

        self.y_cur.copy_from_slice(y0);
        if let Some(rt) = cof_rt {
            let p0 = rt
                .cof
                .primitive(t0)
                .map_err(|m| CoreError::InvalidInput(m.into()))?;
            self.y_cur[rt.comp] = y0[rt.comp] - p0;
        }
        self.has_prev_step = false;
        self.prev_h = 0.0;

        let span = tf - t0;
        let mut next_sample = 0_usize;
        while next_sample < requested_times.len() && requested_times[next_sample] == t0 {
            Self::write_physical_state(t0, &self.y_cur, &mut out_states[next_sample], cof_rt)
                .map_err(|_| CoreError::NonFinite("initial physical state non-finite".into()))?;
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
            let step_res = match self.config.mode {
                CausalChartMode::IdentitySeed => self.try_step_identity(
                    problem,
                    linear,
                    t,
                    step_h,
                    adaptive.atol,
                    adaptive.rtol,
                    cof_rt,
                    &mut counters,
                ),
                CausalChartMode::AffineCausal => self.try_step_affine(
                    problem,
                    linear,
                    t,
                    step_h,
                    adaptive.atol,
                    adaptive.rtol,
                    cof_rt,
                    &mut counters,
                    &mut stats,
                ),
            };
            let err = match step_res {
                Ok(e) => e,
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
                // Transactional two-phase dense validation + emission (C9 M-1 & M-4 fix)
                let emit_res: AttemptResult<(usize, f64)> = (|| {
                    // Phase A: verify every requested sample & interval bound before writing `out_states`
                    let mut count = 0_usize;
                    let mut step_max_bound = 0.0_f64;
                    while next_sample + count < requested_times.len() {
                        let idx = next_sample + count;
                        let tq = requested_times[idx];
                        if tq > t_next {
                            break;
                        }
                        if tq == t_next {
                            if let Some(rt) = cof_rt {
                                let pv = rt
                                    .cof
                                    .physical_slow(t_next, self.y_trial[rt.comp])
                                    .map_err(|_| {
                                        StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite)
                                    })?;
                                if !pv.is_finite() {
                                    return Err(StepAttemptError::Retryable(
                                        AdaptiveFailureKind::NonFinite,
                                    ));
                                }
                            }
                        } else if tq > t {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            let theta_iv = outward_theta_interval(tq, t, step_h)?;
                            let cof_prim = if let Some(rt) = cof_rt {
                                rt.cof.primitive(tq).map_err(|_| {
                                    StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite)
                                })?
                            } else {
                                0.0
                            };
                            for c in 0..n {
                                let val = (self.y_cur[c] + theta * self.dv[c])
                                    + theta
                                        * (self.zd1[c]
                                            + theta * (self.zd2[c] + theta * self.zd3[c]));
                                if !val.is_finite() {
                                    return Err(StepAttemptError::Retryable(
                                        AdaptiveFailureKind::NonFinite,
                                    ));
                                }
                                let c_prim = if let Some(rt) = cof_rt
                                    && c == rt.comp
                                {
                                    let pv = rt.cof.physical_slow(tq, val).map_err(|_| {
                                        StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite)
                                    })?;
                                    if !pv.is_finite() {
                                        return Err(StepAttemptError::Retryable(
                                            AdaptiveFailureKind::NonFinite,
                                        ));
                                    }
                                    cof_prim
                                } else {
                                    0.0
                                };
                                let w = outward_affine_cubic_width(
                                    self.y_cur[c],
                                    self.dv[c],
                                    self.zd1[c],
                                    self.zd2[c],
                                    self.zd3[c],
                                    theta_iv,
                                    c_prim,
                                )?;
                                step_max_bound = step_max_bound.max(w);
                            }
                        }
                        count += 1;
                    }
                    // Phase B: write validated samples into `out_states` (infallible)
                    for offset in 0..count {
                        let idx = next_sample + offset;
                        let tq = requested_times[idx];
                        if tq == t_next {
                            Self::write_physical_state(
                                t_next,
                                &self.y_trial,
                                &mut out_states[idx],
                                cof_rt,
                            )?;
                        } else if tq <= t {
                            Self::write_physical_state(
                                t,
                                &self.y_cur,
                                &mut out_states[idx],
                                cof_rt,
                            )?;
                        } else {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            for c in 0..n {
                                self.u_phys[c] = (self.y_cur[c] + theta * self.dv[c])
                                    + theta
                                        * (self.zd1[c]
                                            + theta * (self.zd2[c] + theta * self.zd3[c]));
                            }
                            Self::write_physical_state(
                                tq,
                                &self.u_phys,
                                &mut out_states[idx],
                                cof_rt,
                            )?;
                        }
                    }
                    Ok((count, step_max_bound))
                })();

                let (staged_count, step_max_bound) = match emit_res {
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

                if self.config.mode == CausalChartMode::AffineCausal && self.has_prev_step {
                    stats.reuse_slope_steps += 1;
                }
                self.prev_n0.copy_from_slice(&self.n0);
                self.prev_h = step_h;
                self.has_prev_step = true;
                self.y_cur.copy_from_slice(&self.y_trial);
                t = t_next;
                last_rejected_step = None;
                last_failure = None;
                next_sample += staged_count;
                stats.emitted_samples += staged_count;
                stats.accepted_steps += 1;
                counters.accepted_steps += 1;
                stats.max_chart_lift_roundoff_bound = stats
                    .max_chart_lift_roundoff_bound
                    .max(step_max_bound.max(f64::MIN_POSITIVE));
                h = propose_ark4_step(step_h, err, true, h_min, h_max);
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
                h = propose_ark4_step(step_h, err, false, h_min, h_max);
            }
        }

        // Write physical state first so DriverPartial.y is always physical (C9 M-3 fix)
        Self::write_physical_state(t, &self.y_cur, final_state_out, cof_rt)
            .map_err(|_| CoreError::NonFinite("final physical state non-finite".into()))?;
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

    /// Convenience wrapper allocating output sample buffers once before integration.
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
    ) -> CoreResult<(CausalAffineChartResult, Vec<Vec<f64>>)> {
        let mut out_states = vec![vec![0.0; self.n]; requested_times.len()];
        let mut final_state = vec![0.0; self.n];
        let (final_time, counters, stats, partial, driver) = self.integrate_sampled_into(
            problem,
            linear,
            t_span,
            y0,
            requested_times,
            adaptive,
            &mut out_states,
            &mut final_state,
        )?;
        Ok((
            CausalAffineChartResult {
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
// 2. DENSE_DEFECT (`#04 DD-04` & `DD-seed`)
// ============================================================================

/// RODAS5P dense residual basis used by the DD-04 stiff Prothero-Robinson correction.
/// This algebraic basis is not a general stiff/nonstiff order certificate.
#[derive(Clone, Copy, Debug)]
pub struct QuinticLiftBasis {
    /// RODAS5P diagonal shift coefficient `gamma`.
    pub gamma: f64,
    /// Stiff-limit quartic dense coefficients `d_inf = H * (I + A)^{-1} (c^4 / 24)`.
    pub d_inf: [f64; 3],
    /// Certified outward interval enclosures of `d_inf`.
    pub d_inf_iv: [Interval; 3],
    /// Midpoint value `S_4(1/2)` of the universal stiff-order-4 dense residual polynomial.
    pub s4_half: f64,
    /// Outward interval enclosure of `S_4(1/2)`.
    pub s4_half_interval: Interval,
}

impl QuinticLiftBasis {
    /// Derive the universal stiff-order-4 residual basis directly from `rodas5p_coefficients()`.
    pub fn from_rodas5p() -> CoreResult<Self> {
        check_binary64_environment()?;
        let coeffs = rodas5p_coefficients()?;
        if coeffs.stages() != RODAS_STAGES {
            return Err(CoreError::Coefficients(
                "RODAS5P stage count must be 8".into(),
            ));
        }
        let iv_24 = Interval::point(24.0)?;
        let mut u_iv = [Interval::point(0.0)?; RODAS_STAGES];
        for i in 0..RODAS_STAGES {
            let ci = Interval::point(coeffs.c[i])?;
            let ci2 = ci.mul(ci)?;
            let mut rhs = ci2.mul(ci2)?.div(iv_24)?;
            for (j, &uj) in u_iv.iter().enumerate().take(i) {
                let aij = Interval::point(coeffs.a[(i, j)])?;
                rhs = rhs.sub(aij.mul(uj)?)?;
            }
            u_iv[i] = rhs;
        }
        let mut d_inf_iv = [Interval::point(0.0)?; 3];
        let mut d_inf = [0.0; 3];
        for r in 0..3 {
            let mut acc = Interval::point(0.0)?;
            for (j, &uj) in u_iv.iter().enumerate() {
                let hrj = Interval::point(coeffs.dense_h[(r, j)])?;
                acc = acc.add(hrj.mul(uj)?)?;
            }
            d_inf_iv[r] = acc;
            d_inf[r] = 0.5 * (acc.lo + acc.hi);
        }
        let half = Interval::point(0.5)?;
        let quarter = Interval::point(0.25)?;
        let tail = Interval::point(7.0)?.div(Interval::point(384.0)?)?;
        let s4_half_interval = quarter
            .mul(d_inf_iv[0].add(half.mul(d_inf_iv[1].add(half.mul(d_inf_iv[2])?)?)?)?)?
            .add(tail)?;
        if s4_half_interval.lo <= 0.0 && s4_half_interval.hi >= 0.0 {
            return Err(CoreError::Coefficients(
                "S_4(1/2) interval encloses zero; stiff lift singular".into(),
            ));
        }
        let s4_half = 0.25 * (d_inf[0] + 0.5 * (d_inf[1] + 0.5 * d_inf[2])) + 7.0 / 384.0;
        Ok(Self {
            gamma: coeffs.gamma,
            d_inf,
            d_inf_iv,
            s4_half,
            s4_half_interval,
        })
    }

    /// Evaluate `S_4(theta)`.
    #[inline(always)]
    pub fn s4(&self, theta: f64) -> f64 {
        let omt = 1.0 - theta;
        let th2 = theta * theta;
        theta * omt * (self.d_inf[0] + theta * (self.d_inf[1] + theta * self.d_inf[2]))
            + (theta - th2 * th2) / 24.0
    }

    /// Evaluate `Q_stiff(theta) = -S_4(theta) / S_4(1/2)`.
    #[inline(always)]
    pub fn q_stiff(&self, theta: f64) -> f64 {
        -self.s4(theta) / self.s4_half
    }

    /// Evaluate the degree-5 midpoint-collocation bubble `B_5(theta) = 32 theta^2 (1 - theta)^2 (theta - 1/2)`.
    #[inline(always)]
    pub fn b5(theta: f64) -> f64 {
        let omt = 1.0 - theta;
        32.0 * (theta * theta) * (omt * omt) * (theta - 0.5)
    }

    #[inline(always)]
    fn outward_lift_width(
        &self,
        y_old: f64,
        y_new: f64,
        d: [f64; 3],
        e_half: f64,
        e_half_2: f64,
        theta_iv: Interval,
    ) -> AttemptResult<f64> {
        let p4_iv = outward_quartic_interval(y_old, y_new, d, theta_iv)?;
        let omt = Interval::point(1.0)?.sub(theta_iv)?;
        let th2 = theta_iv.mul(theta_iv)?;
        let th4 = th2.mul(th2)?;
        let s4_poly =
            theta_iv
                .mul(omt)?
                .mul(self.d_inf_iv[0].add(
                    theta_iv.mul(self.d_inf_iv[1].add(theta_iv.mul(self.d_inf_iv[2])?)?)?,
                )?)?;
        let s4_tail = theta_iv.sub(th4)?.div(Interval::point(24.0)?)?;
        let s4_iv = s4_poly.add(s4_tail)?;
        let neg_s4 = Interval::point(0.0)?.sub(s4_iv)?;
        let q_iv = neg_s4.div(self.s4_half_interval)?;
        let omt2 = omt.mul(omt)?;
        let b5_iv = Interval::point(32.0)?
            .mul(th2)?
            .mul(omt2)?
            .mul(theta_iv.sub(Interval::point(0.5)?)?)?;
        let two_g = Interval::point(2.0)?.mul(Interval::point(self.gamma)?)?;
        let ie1 = Interval::point(e_half)?;
        let ie2 = Interval::point(e_half_2)?;
        let term1 = two_g.mul(q_iv)?.mul(ie1.sub(ie2)?)?;
        let term2 = b5_iv.mul(ie2)?;
        let p5_iv = p4_iv.add(term1.sub(term2)?)?;
        Ok(sub_up(p5_iv.hi, p5_iv.lo)?.max(f64::MIN_POSITIVE))
    }
}

/// Configuration for [`DenseDefectQuinticRunner`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DenseDefectQuinticConfig {
    /// Enable lazy double-resolvent quintic lift (`DD-04` when true, `DD-seed` when false).
    pub enable_quintic_lift: bool,
    /// Must remain `true` (refuses unfiltered probes that diverge `O(|z|)` in the stiff limit).
    pub filter_w: bool,
    /// Midpoint defect probe location (`0.5`).
    pub probe_theta: f64,
    /// Midpoint defect probe weight (`0.5` required when `enable_quintic_lift == true`).
    pub probe_weight: f64,
}

impl DenseDefectQuinticConfig {
    /// Official `DENSE_DEFECT` seed (`probe_nodes = ["1/2"], filter = "W", degree = 4`).
    pub fn seed_quartic_midpoint() -> Self {
        Self {
            enable_quintic_lift: false,
            filter_w: true,
            probe_theta: 0.5,
            probe_weight: 0.5,
        }
    }

    /// Selected wave05 candidate `#04` (`probe_nodes = ["1/2"], filter = "W", degree = 5`).
    pub fn candidate_04_quintic_midpoint() -> Self {
        Self {
            enable_quintic_lift: true,
            filter_w: true,
            probe_theta: 0.5,
            probe_weight: 0.5,
        }
    }

    fn validate(&self) -> CoreResult<()> {
        if !self.filter_w {
            return Err(CoreError::InvalidInput(
                "DENSE_DEFECT refuses unfiltered probe mode (diverges O(|z|) in stiff limit)"
                    .into(),
            ));
        }
        if !(self.probe_theta.is_finite() && (self.probe_theta - 0.5).abs() <= 1.0e-12) {
            return Err(CoreError::InvalidInput(
                "DD-04 quintic lift requires midpoint probe_theta = 0.5".into(),
            ));
        }
        if self.enable_quintic_lift {
            if !(self.probe_weight.is_finite() && (self.probe_weight - 0.5).abs() <= 1.0e-12) {
                return Err(CoreError::InvalidInput(
                    "DD-04 quintic lift requires probe_weight = 0.5".into(),
                ));
            }
        } else if !(self.probe_weight.is_finite()
            && self.probe_weight > 0.0
            && self.probe_weight <= 1.0)
        {
            return Err(CoreError::InvalidInput(
                "DD-seed probe_weight must lie in (0, 1]".into(),
            ));
        }
        Ok(())
    }
}

/// Telemetry emitted by [`DenseDefectQuinticRunner`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct DenseDefectQuinticStats {
    /// Midpoint defect probe evaluations.
    pub probe_evaluations: u64,
    /// Interior midpoint RHS evaluations.
    pub interior_rhs_calls: u64,
    /// Reused LU backsolves for `E_{1/2}` and lazy `E_{1/2}^{(2)}`.
    pub interior_back_solves: u64,
    /// Lazy second resolvent backsolves executed on steps containing interior requested samples.
    pub lazy_quintic_second_solves: u64,
    /// Accepted steps with no interior requested sample where `E_{1/2}^{(2)}` was skipped.
    pub lazy_quintic_skipped_steps: u64,
    /// Steps rejected by the W-filtered midpoint defect gate.
    pub interior_rejections: u64,
    /// Maximum observed W-filtered midpoint WRMS norm.
    pub max_interior_wrms: f64,
    /// Maximum outward interval quintic lift & reconstruction bound.
    pub max_quintic_lift_bound: f64,
    /// Emitted requested-time samples.
    pub emitted_samples: usize,
    /// Retained dense trajectory segments (always `0` under requested-only storage).
    pub retained_segments: usize,
}

/// Result returned by [`DenseDefectQuinticRunner::integrate_sampled_observed`].
#[derive(Clone, Debug)]
pub struct DenseDefectQuinticResult {
    /// Observed integration summary.
    pub observed: ObservedIntegrationResult,
    /// Accepted steps.
    pub accepted_steps: usize,
    /// Rejected steps.
    pub rejected_steps: usize,
    /// Total attempts.
    pub attempts: usize,
    /// Dense-defect quintic telemetry.
    pub stats: DenseDefectQuinticStats,
    /// Partial failure diagnostic when incomplete.
    pub partial: Option<DriverPartial>,
    /// Stable driver identifier.
    pub driver: &'static str,
}

/// Zero-allocation runner for wave05 `DENSE_DEFECT` (`DD-04` and `DD-seed`).
pub struct DenseDefectQuinticRunner {
    n: usize,
    gamma: f64,
    c: [f64; RODAS_STAGES],
    gamma_rows: [f64; RODAS_STAGES],
    a: [[f64; RODAS_STAGES]; RODAS_STAGES],
    c_mat: [[f64; RODAS_STAGES]; RODAS_STAGES],
    b_code: [f64; RODAS_STAGES],
    dense_h: [[f64; RODAS_STAGES]; 3],
    basis: QuinticLiftBasis,
    client: Box<dyn StageLinearSystem>,
    prepared: bool,
    y_cur: Vec<f64>,
    y_new: Vec<f64>,
    f0: Vec<f64>,
    ft: Vec<f64>,
    u: Vec<f64>,
    stage_state: Vec<f64>,
    stage_rhs: Vec<f64>,
    probe_state: Vec<f64>,
    e_half: Vec<f64>,
    e_half_2: Vec<f64>,
}

#[allow(clippy::type_complexity)]
fn copy_rodas_arrays(
    coeffs: &Rodas5pCoefficients,
) -> CoreResult<(
    [f64; RODAS_STAGES],
    [f64; RODAS_STAGES],
    [[f64; RODAS_STAGES]; RODAS_STAGES],
    [[f64; RODAS_STAGES]; RODAS_STAGES],
    [f64; RODAS_STAGES],
    [[f64; RODAS_STAGES]; 3],
)> {
    if coeffs.stages() != RODAS_STAGES {
        return Err(CoreError::Coefficients("expected 8 RODAS5P stages".into()));
    }
    let mut c = [0.0; RODAS_STAGES];
    let mut gr = [0.0; RODAS_STAGES];
    let mut a = [[0.0; RODAS_STAGES]; RODAS_STAGES];
    let mut cm = [[0.0; RODAS_STAGES]; RODAS_STAGES];
    let mut b_code = [0.0; RODAS_STAGES];
    let mut dense_h = [[0.0; RODAS_STAGES]; 3];
    for i in 0..RODAS_STAGES {
        c[i] = coeffs.c[i];
        gr[i] = coeffs.gamma_rows[i];
        b_code[i] = coeffs.b_code[i];
        for j in 0..RODAS_STAGES {
            a[i][j] = coeffs.a[(i, j)];
            cm[i][j] = coeffs.c_matrix[(i, j)];
        }
    }
    for (r, row) in dense_h.iter_mut().enumerate() {
        for (j, slot) in row.iter_mut().enumerate() {
            *slot = coeffs.dense_h[(r, j)];
        }
    }
    Ok((c, gr, a, cm, b_code, dense_h))
}

impl DenseDefectQuinticRunner {
    /// Allocate reusable buffers wrapping a `StageLinearSystem`.
    pub fn new(dimension: usize, client: Box<dyn StageLinearSystem>) -> CoreResult<Self> {
        if dimension == 0 || client.dimension() != dimension {
            return Err(CoreError::Dimension(
                "DenseDefectQuinticRunner requires positive matching client dimension".into(),
            ));
        }
        let coeffs = rodas5p_coefficients()?;
        let (c, gamma_rows, a, c_mat, b_code, dense_h) = copy_rodas_arrays(coeffs)?;
        let basis = QuinticLiftBasis::from_rodas5p()?;
        Ok(Self {
            n: dimension,
            gamma: coeffs.gamma,
            c,
            gamma_rows,
            a,
            c_mat,
            b_code,
            dense_h,
            basis,
            client,
            prepared: false,
            y_cur: vec![0.0; dimension],
            y_new: vec![0.0; dimension],
            f0: vec![0.0; dimension],
            ft: vec![0.0; dimension],
            u: vec![0.0; RODAS_STAGES * dimension],
            stage_state: vec![0.0; dimension],
            stage_rhs: vec![0.0; dimension],
            probe_state: vec![0.0; dimension],
            e_half: vec![0.0; dimension],
            e_half_2: vec![0.0; dimension],
        })
    }

    /// Clear cached step state and prepared flag before reuse.
    pub fn reset_for_reuse(&mut self) {
        self.prepared = false;
    }

    /// Whether the underlying workspace holds a prepared step factorization.
    pub fn is_prepared(&self) -> bool {
        self.prepared
    }

    /// Integrate into caller-owned preallocated output buffers with zero hot-loop heap allocations.
    /// Samples use their exact binary64 times; represented steps honor `max_step_policy`.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn integrate_sampled_into(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: DenseDefectQuinticConfig,
        out_states: &mut [Vec<f64>],
        final_state_out: &mut [f64],
    ) -> CoreResult<(
        f64,
        WorkCounters,
        usize,
        usize,
        usize,
        DenseDefectQuinticStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        adaptive.validate()?;
        config.validate()?;
        let (t0, tf) = t_span;
        let n = self.n;
        if problem.dimension != n || y0.len() != n {
            return Err(CoreError::Dimension(
                "DenseDefectQuinticRunner dimension mismatch".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "initial state y0 contains NaN/Inf".into(),
            ));
        }
        validate_requested_times(t0, tf, requested_times)?;
        validate_output_buffers(n, requested_times.len(), out_states, final_state_out)?;

        let driver = if config.enable_quintic_lift {
            EVO_W5_DD_04_DRIVER_ID
        } else {
            EVO_W5_DD_SEED_DRIVER_ID
        };

        self.y_cur.copy_from_slice(y0);
        let mut counters = WorkCounters::default();
        let mut stats = DenseDefectQuinticStats::default();
        let mut controller = AdaptiveControllerState::default();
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
        let mut attempts = 0_usize;
        let mut accepted_steps = 0_usize;
        let mut rejected_steps = 0_usize;
        let mut last_rejected_step = None;
        let mut stop_reason: Option<DriverStopReason> = None;
        let mut last_failure: Option<AdaptiveFailureKind> = None;

        while t < tf && attempts < adaptive.max_attempts {
            let step_h = match represented_adaptive_end_step(t, h, tf, adaptive, last_rejected_step)
            {
                Ok(Some(step)) => step,
                Err(CoreError::InvalidInput(_)) if attempts > 0 => {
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
            attempts += 1;

            let attempt_res: AttemptResult<(f64, f64, f64)> = (|| {
                if !fresh_state {
                    problem.eval_rhs_into(t, &self.y_cur, &mut self.f0, &mut counters)?;
                    if problem.autonomous {
                        self.ft.fill(0.0);
                    } else {
                        problem.eval_partial_t_into(t, &self.y_cur, &mut self.ft, &mut counters)?;
                    }
                    counters.jacobian_builds += 1;
                    self.client
                        .linearize(problem, t, &self.y_cur, &mut counters)?;
                    fresh_state = true;
                }
                self.client.begin_attempt(t, &self.y_cur, step_h)?;
                let shift = step_h * self.gamma;
                let inv_h_gamma = 1.0 / shift;
                if !inv_h_gamma.is_finite() {
                    return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                }
                self.client.factor(inv_h_gamma, &mut counters)?;
                self.prepared = true;

                let inv_h = 1.0 / step_h;
                for i in 0..RODAS_STAGES {
                    if i == 0 {
                        for c in 0..n {
                            self.stage_rhs[c] =
                                self.f0[c] + step_h * self.gamma_rows[0] * self.ft[c];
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
                            &mut counters,
                        )?;
                        for j in 0..i {
                            let cij = self.c_mat[i][j];
                            if cij != 0.0 {
                                let factor = cij * inv_h;
                                let off = j * n;
                                for c in 0..n {
                                    self.stage_rhs[c] += factor * self.u[off + c];
                                }
                            }
                        }
                        let ft_scale = step_h * self.gamma_rows[i];
                        if ft_scale != 0.0 {
                            for c in 0..n {
                                self.stage_rhs[c] += ft_scale * self.ft[c];
                            }
                        }
                    }
                    counters.linear_solves += 1;
                    self.client
                        .solve_in_place(&mut self.stage_rhs, &mut counters)?;
                    if !self.stage_rhs.iter().all(|v| v.is_finite()) {
                        return Err(StepAttemptError::Retryable(
                            AdaptiveFailureKind::LinearSolve,
                        ));
                    }
                    self.u[i * n..(i + 1) * n].copy_from_slice(&self.stage_rhs);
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

                for c in 0..n {
                    let d = dense_rows_u(&self.dense_h, &self.u, n, c);
                    let (val, dp) = quartic_value_and_derivative_at(
                        self.y_cur[c],
                        self.y_new[c],
                        d,
                        config.probe_theta,
                        step_h,
                    );
                    self.probe_state[c] = val;
                    self.e_half[c] = dp;
                }
                stats.interior_rhs_calls += 1;
                problem.eval_rhs_into(
                    t + config.probe_theta * step_h,
                    &self.probe_state,
                    &mut self.stage_rhs,
                    &mut counters,
                )?;
                let scale_unscaled = config.probe_weight / self.gamma;
                for c in 0..n {
                    let v = (self.e_half[c] - self.stage_rhs[c]) * scale_unscaled;
                    if !v.is_finite() {
                        return Err(StepAttemptError::Retryable(AdaptiveFailureKind::NonFinite));
                    }
                    self.e_half[c] = v;
                }
                stats.interior_back_solves += 1;
                counters.linear_solves += 1;
                self.client
                    .solve_in_place(&mut self.e_half, &mut counters)?;
                if !self.e_half.iter().all(|v| v.is_finite()) {
                    return Err(StepAttemptError::Retryable(
                        AdaptiveFailureKind::LinearSolve,
                    ));
                }
                let mut int_sq = 0.0_f64;
                for c in 0..n {
                    let sc = adaptive.atol
                        + adaptive.rtol * self.y_cur[c].abs().max(self.y_new[c].abs());
                    let z = scaled_error_component(self.e_half[c], sc);
                    int_sq += z * z;
                }
                let eta_mid = (int_sq / (n as f64)).sqrt();
                stats.probe_evaluations += 1;
                Ok((err_end, eta_mid, inv_h_gamma))
            })();

            let (err_end, eta_mid, inv_h_gamma) = match attempt_res {
                Ok(v) => v,
                Err(StepAttemptError::Retryable(kind)) => {
                    last_failure = Some(kind);
                    rejected_steps += 1;
                    book_retryable_failure(kind, &mut counters);
                    fresh_state = false;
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

            let err_seen = err_end.max(eta_mid);
            let accepted = err_seen.is_finite() && err_seen <= 1.0;
            if accepted {
                // Transactional lazy quintic solve + dense validation BEFORE committing state/stats (C9 M-1 & M-4 fix)
                let emit_res: AttemptResult<(usize, f64, bool)> = (|| {
                    let mut has_interior = false;
                    let mut scan = next_sample;
                    while scan < requested_times.len() {
                        let tq = requested_times[scan];
                        if tq > t_next {
                            break;
                        }
                        let is_end = tq == t_next;
                        let is_start = tq <= t;
                        if !is_end && !is_start {
                            has_interior = true;
                            break;
                        }
                        scan += 1;
                    }

                    if config.enable_quintic_lift && has_interior {
                        for c in 0..n {
                            let scaled = self.e_half[c] * inv_h_gamma;
                            if !scaled.is_finite() {
                                return Err(StepAttemptError::Retryable(
                                    AdaptiveFailureKind::NonFinite,
                                ));
                            }
                            self.e_half_2[c] = scaled;
                        }
                        stats.interior_back_solves += 1;
                        stats.lazy_quintic_second_solves += 1;
                        counters.linear_solves += 1;
                        self.client
                            .solve_in_place(&mut self.e_half_2, &mut counters)?;
                        if !self.e_half_2.iter().all(|v| v.is_finite()) {
                            return Err(StepAttemptError::Retryable(
                                AdaptiveFailureKind::LinearSolve,
                            ));
                        }
                    }

                    // Phase A: verify every requested sample & sound outward interval bound before mutating `out_states`
                    let mut count = 0_usize;
                    let mut step_max_bound = 0.0_f64;
                    while next_sample + count < requested_times.len() {
                        let idx = next_sample + count;
                        let tq = requested_times[idx];
                        if tq > t_next {
                            break;
                        }
                        let is_end = tq == t_next;
                        let is_start = tq <= t;
                        if !is_end && !is_start {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            let theta_iv = outward_theta_interval(tq, t, step_h)?;
                            let omt = 1.0 - theta;
                            let q_val = if config.enable_quintic_lift {
                                2.0 * self.gamma * self.basis.q_stiff(theta)
                            } else {
                                0.0
                            };
                            let b5_val = if config.enable_quintic_lift {
                                QuinticLiftBasis::b5(theta)
                            } else {
                                0.0
                            };
                            for c in 0..n {
                                let d = dense_rows_u(&self.dense_h, &self.u, n, c);
                                let p4 = omt * self.y_cur[c]
                                    + theta
                                        * (self.y_new[c]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                                let val = if config.enable_quintic_lift {
                                    p4 + q_val * (self.e_half[c] - self.e_half_2[c])
                                        - b5_val * self.e_half_2[c]
                                } else {
                                    p4
                                };
                                if !val.is_finite() {
                                    return Err(StepAttemptError::Retryable(
                                        AdaptiveFailureKind::NonFinite,
                                    ));
                                }
                                let w = if config.enable_quintic_lift {
                                    self.basis.outward_lift_width(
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
                                step_max_bound = step_max_bound.max(w);
                            }
                        }
                        count += 1;
                    }

                    // Phase B: write verified samples into `out_states`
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
                            let q_val = if config.enable_quintic_lift {
                                2.0 * self.gamma * self.basis.q_stiff(theta)
                            } else {
                                0.0
                            };
                            let b5_val = if config.enable_quintic_lift {
                                QuinticLiftBasis::b5(theta)
                            } else {
                                0.0
                            };
                            for (c, out_c) in out_states[idx].iter_mut().enumerate().take(n) {
                                let d = dense_rows_u(&self.dense_h, &self.u, n, c);
                                let p4 = omt * self.y_cur[c]
                                    + theta
                                        * (self.y_new[c]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                                *out_c = if config.enable_quintic_lift {
                                    p4 + q_val * (self.e_half[c] - self.e_half_2[c])
                                        - b5_val * self.e_half_2[c]
                                } else {
                                    p4
                                };
                            }
                        }
                    }
                    Ok((count, step_max_bound, has_interior))
                })();

                let (staged_count, step_max_bound, has_interior) = match emit_res {
                    Ok(v) => v,
                    Err(StepAttemptError::Retryable(kind)) => {
                        last_failure = Some(kind);
                        rejected_steps += 1;
                        book_retryable_failure(kind, &mut counters);
                        fresh_state = false;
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

                if config.enable_quintic_lift && !has_interior {
                    stats.lazy_quintic_skipped_steps += 1;
                }
                stats.max_interior_wrms = stats.max_interior_wrms.max(eta_mid);
                self.y_cur.copy_from_slice(&self.y_new);
                t = t_next;
                last_rejected_step = None;
                fresh_state = false;
                last_failure = None;
                next_sample += staged_count;
                stats.emitted_samples += staged_count;
                accepted_steps += 1;
                counters.accepted_steps += 1;
                stats.max_quintic_lift_bound = stats
                    .max_quintic_lift_bound
                    .max(step_max_bound.max(f64::MIN_POSITIVE));
                h = rodas_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    step_h,
                    err_seen,
                    true,
                    false,
                )?
                .clamp(h_min, h_max);
            } else {
                if eta_mid > 1.0 && err_end <= 1.0 {
                    stats.interior_rejections += 1;
                }
                let kind = if err_seen.is_finite() {
                    AdaptiveFailureKind::LocalError
                } else {
                    AdaptiveFailureKind::NonFinite
                };
                last_failure = Some(kind);
                rejected_steps += 1;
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
                    err_seen,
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
        Ok((
            t,
            counters,
            accepted_steps,
            rejected_steps,
            attempts,
            stats,
            partial,
            driver,
        ))
    }

    /// Convenience wrapper allocating output buffers once before integration.
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: DenseDefectQuinticConfig,
    ) -> CoreResult<(DenseDefectQuinticResult, Vec<Vec<f64>>)> {
        let mut out_states = vec![vec![0.0; self.n]; requested_times.len()];
        let mut final_state = vec![0.0; self.n];
        let (
            _final_time,
            counters,
            accepted_steps,
            rejected_steps,
            attempts,
            stats,
            partial,
            driver,
        ) = self.integrate_sampled_into(
            problem,
            t_span,
            y0,
            requested_times,
            adaptive,
            config,
            &mut out_states,
            &mut final_state,
        )?;
        let observed = ObservedIntegrationResult {
            t: requested_times.to_vec(),
            y: out_states.clone(),
            success: partial.is_none(),
            message: String::new(),
            counters,
            internal_steps: accepted_steps,
            output_clipped_steps: 0,
        };
        Ok((
            DenseDefectQuinticResult {
                observed,
                accepted_steps,
                rejected_steps,
                attempts,
                stats,
                partial,
                driver,
            },
            out_states,
        ))
    }
}

// ============================================================================
// 3. GOAL_CONSTRAINT (`#06 GC-06` & `GC-seed`)
// ============================================================================

/// Inner Krylov budget mode for [`GoalConstraintDiscreteStageWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum DualBudgetMode {
    /// Stage-blind uniform GMRES tolerance (`dual_budget = "off"`, official `GC-seed`).
    OffUniform,
    /// Exact 8x8 discrete-stage adjoint allocation (`dual_budget = "discrete-stage"`, candidate `#06` `GC-06`).
    DiscreteStageAdjoint,
}

/// Configuration for [`GoalConstraintDiscreteStageWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct GoalConstraintDiscreteStageConfig {
    /// Dual budget allocation mode.
    pub mode: DualBudgetMode,
    /// Staged GMRES Arnoldi restart length.
    pub gmres_restart: usize,
    /// Maximum Arnoldi columns per stage solve.
    pub gmres_max_columns: usize,
    /// Fraction of outer local tolerance allocated to discrete-stage linear residuals.
    pub dual_safety: f64,
    /// Threshold for the model-conditional `B_dual` diagnostic before causal fallback.
    /// This is an allocation policy, not a certified nonlinear error budget.
    pub dual_majorant_cap: f64,
    /// Caller-supplied frozen-J resolvent gain `kappa >= 1.0` for allocation.
    /// It alone does not bound stage-Jacobian variation or certify nonlinear transport.
    pub resolvent_kappa: f64,
}

impl GoalConstraintDiscreteStageConfig {
    /// Official `GOAL_CONSTRAINT` seed (`goal = "full-state", dual_budget = "off", constraint = "none"`).
    pub fn seed_uniform() -> Self {
        Self {
            mode: DualBudgetMode::OffUniform,
            gmres_restart: 40,
            gmres_max_columns: 200,
            dual_safety: 0.05,
            dual_majorant_cap: 0.25,
            resolvent_kappa: 1.0,
        }
    }

    /// Selected wave05 candidate `#06` (`goal = "full-state", dual_budget = "discrete-stage", constraint = "none"`).
    pub fn candidate_06_discrete_stage() -> Self {
        Self {
            mode: DualBudgetMode::DiscreteStageAdjoint,
            gmres_restart: 40,
            gmres_max_columns: 200,
            dual_safety: 0.05,
            dual_majorant_cap: 0.25,
            resolvent_kappa: 1.0,
        }
    }

    fn validate(&self) -> CoreResult<()> {
        if self.gmres_restart == 0 || self.gmres_max_columns < self.gmres_restart {
            return Err(CoreError::InvalidInput(
                "invalid GMRES restart/max_columns in GoalConstraintDiscreteStageConfig".into(),
            ));
        }
        if !(self.dual_safety.is_finite() && self.dual_safety > 0.0 && self.dual_safety <= 0.5) {
            return Err(CoreError::InvalidInput(
                "dual_safety must lie in (0, 0.5]".into(),
            ));
        }
        if !(self.dual_majorant_cap.is_finite()
            && self.dual_majorant_cap > 0.0
            && self.dual_majorant_cap <= 1.0)
        {
            return Err(CoreError::InvalidInput(
                "dual_majorant_cap must lie in (0.0, 1.0]".into(),
            ));
        }
        if !(self.resolvent_kappa.is_finite() && self.resolvent_kappa >= 1.0) {
            return Err(CoreError::InvalidInput(
                "resolvent_kappa must be finite and >= 1.0".into(),
            ));
        }
        Ok(())
    }
}

/// Telemetry emitted by [`GoalConstraintDiscreteStageWorkspace`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct GoalConstraintDiscreteStageStats {
    /// Accepted steps.
    pub accepted_steps: usize,
    /// Rejected steps.
    pub rejected_steps: usize,
    /// Total attempts.
    pub attempts: usize,
    /// Completed staged GMRES stage solves.
    pub stage_solves: u64,
    /// Number of causal multi-stage fallback tighten sweeps triggered when `B_dual` exceeded cap.
    pub dual_fallback_tightens: u64,
    /// Maximum model-conditional frozen-J residual-transport diagnostic `B_dual`.
    /// General nonlinear/time-dependent stage variation is not included.
    pub max_dual_transport_bound: f64,
    /// Maximum outward interval dense reconstruction roundoff bound.
    pub max_dense_roundoff_bound: f64,
    /// Backward transpose sensitivities of the chosen 8-stage frozen-J majorant model.
    pub stage_omega: [f64; RODAS_STAGES],
    /// Lagrange-optimal normalized per-stage tolerance weights `eta_0..eta_7`.
    pub stage_eta: [f64; RODAS_STAGES],
    /// Emitted requested-time samples.
    pub emitted_samples: usize,
    /// Retained dense trajectory segments (always `0`).
    pub retained_segments: usize,
}

/// Result returned by [`GoalConstraintDiscreteStageWorkspace::integrate_sampled_observed`].
#[derive(Clone, Debug)]
pub struct GoalConstraintDiscreteStageResult {
    /// Final reached time.
    pub final_time: f64,
    /// Final state vector.
    pub final_state: Vec<f64>,
    /// Full cumulative work counters (`jacobian_builds == 0`).
    pub counters: WorkCounters,
    /// Discrete-stage dual budget telemetry.
    pub stats: GoalConstraintDiscreteStageStats,
    /// Partial failure diagnostic when incomplete.
    pub partial: Option<DriverPartial>,
    /// Stable driver identifier.
    pub driver: &'static str,
}

/// Zero-allocation strict JVP-only workspace for wave05 `GOAL_CONSTRAINT` (`GC-06` and `GC-seed`).
pub struct GoalConstraintDiscreteStageWorkspace {
    n: usize,
    config: GoalConstraintDiscreteStageConfig,
    gamma: f64,
    c: [f64; RODAS_STAGES],
    gamma_rows: [f64; RODAS_STAGES],
    a: [[f64; RODAS_STAGES]; RODAS_STAGES],
    c_mat: [[f64; RODAS_STAGES]; RODAS_STAGES],
    b_code: [f64; RODAS_STAGES],
    dense_h: [[f64; RODAS_STAGES]; 3],
    stage_omega: [f64; RODAS_STAGES],
    stage_eta: [f64; RODAS_STAGES],
    prepared: bool,
    op_token_seq: u64,
    y_cur: Vec<f64>,
    y_new: Vec<f64>,
    f0: Vec<f64>,
    ft: Vec<f64>,
    u: Vec<f64>,
    stage_state: Vec<f64>,
    stage_rhs: Vec<f64>,
    stage_sol: Vec<f64>,
    staged_gmres: StagedGmresWorkspace,
}

impl GoalConstraintDiscreteStageWorkspace {
    /// Preallocate all stage vectors and `StagedGmresWorkspace` buffers for dimension `dimension`.
    pub fn new(dimension: usize, config: GoalConstraintDiscreteStageConfig) -> CoreResult<Self> {
        config.validate()?;
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "GoalConstraintDiscreteStageWorkspace requires positive dimension".into(),
            ));
        }
        let coeffs = rodas5p_coefficients()?;
        let (c, gamma_rows, a, c_mat, b_code, dense_h) = copy_rodas_arrays(coeffs)?;

        // Linearized kappa-parameterized stage coupling: for kappa > 1, ||W^{-1}(h gamma J_0)|| <= 1 + kappa
        // (so dividing by kappa inside `allocate_transpose_stage_tolerances` scales |A_ij| by 1 + 1/kappa).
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
            stage_omega: sens.omega,
            stage_eta: sens.eta,
            prepared: false,
            op_token_seq: 1,
            y_cur: vec![0.0; dimension],
            y_new: vec![0.0; dimension],
            f0: vec![0.0; dimension],
            ft: vec![0.0; dimension],
            u: vec![0.0; RODAS_STAGES * dimension],
            stage_state: vec![0.0; dimension],
            stage_rhs: vec![0.0; dimension],
            stage_sol: vec![0.0; dimension],
            staged_gmres,
        })
    }

    /// Reset carried prepared state before a reuse call.
    pub fn reset_for_reuse(&mut self) {
        self.prepared = false;
    }

    /// Whether the workspace holds prepared JVP state from an active solve.
    pub fn is_prepared(&self) -> bool {
        self.prepared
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

    /// Integrate into caller-owned preallocated output buffers with zero hot-loop heap allocations.
    /// Samples use their exact binary64 times; represented steps honor `max_step_policy`.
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
        GoalConstraintDiscreteStageStats,
        Option<DriverPartial>,
        &'static str,
    )> {
        adaptive.validate()?;
        let (t0, tf) = t_span;
        let n = self.n;
        if problem.dimension != n || y0.len() != n {
            return Err(CoreError::Dimension(
                "GoalConstraintDiscreteStageWorkspace dimension mismatch".into(),
            ));
        }
        let jvp_cb = problem.jvp_callback().ok_or_else(|| {
            CoreError::InvalidInput(
                "GC-06/GC-seed requires a matrix-free JVP callback (jacobian_builds == 0)".into(),
            )
        })?;
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "initial state y0 contains NaN/Inf".into(),
            ));
        }
        validate_requested_times(t0, tf, requested_times)?;
        validate_output_buffers(n, requested_times.len(), out_states, final_state_out)?;

        let driver = match self.config.mode {
            DualBudgetMode::OffUniform => EVO_W5_GC_SEED_DRIVER_ID,
            DualBudgetMode::DiscreteStageAdjoint => EVO_W5_GC_06_DRIVER_ID,
        };
        let mut counters = WorkCounters::default();
        let mut stats = GoalConstraintDiscreteStageStats {
            stage_omega: self.stage_omega,
            stage_eta: self.stage_eta,
            ..GoalConstraintDiscreteStageStats::default()
        };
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

            let step_res: AttemptResult<(f64, f64)> = (|| {
                if !fresh_state {
                    problem.eval_rhs_into(t, &self.y_cur, &mut self.f0, &mut counters)?;
                    if problem.autonomous {
                        self.ft.fill(0.0);
                    } else {
                        problem.eval_partial_t_into(t, &self.y_cur, &mut self.ft, &mut counters)?;
                    }
                    fresh_state = true;
                    self.prepared = true;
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
                    let tol_i = match self.config.mode {
                        DualBudgetMode::OffUniform => {
                            let r_lin = (1.0e-3 * adaptive.rtol).min(1.0e-10);
                            let a_lin = self.gamma.abs() * 1.0e-3 * adaptive.atol;
                            a_lin.max(r_lin * rhs_norm).max(roundoff_floor)
                        }
                        DualBudgetMode::DiscreteStageAdjoint => {
                            let dual_target =
                                self.stage_eta[i] * self.config.dual_safety * outer_tol;
                            let cap = 0.05 * rhs_norm;
                            dual_target.min(cap).max(roundoff_floor)
                        }
                    };
                    stage_tols[i] = tol_i;
                    let gmres_cfg =
                        StagedGmresConfig::new(cols, self.config.gmres_max_columns, 0.0, tol_i);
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
                    if !rep.accepted() || !self.stage_sol.iter().all(|v| v.is_finite()) {
                        return Err(StepAttemptError::Retryable(
                            AdaptiveFailureKind::LinearSolve,
                        ));
                    }
                    stage_res_norms[i] = rep.residual_norm.max(0.0);
                    self.u[i * n..(i + 1) * n].copy_from_slice(&self.stage_sol);
                }

                // Linearized kappa-parameterized outward discrete-stage dual residual transport majorant B_dual
                let mut b_dual = 0.0_f64;
                for (&om_i, &rn_i) in self.stage_omega.iter().zip(stage_res_norms.iter()) {
                    let term = mul_up(om_i, rn_i)?;
                    b_dual = add_up(b_dual, term)?;
                }
                let majorant_limit = self.config.dual_majorant_cap * outer_tol;
                if self.config.mode == DualBudgetMode::DiscreteStageAdjoint
                    && b_dual > majorant_limit
                {
                    // Causal multi-stage fallback (C9 B-1 fix): tighten worst_stage and causally
                    // re-solve EVERY downstream stage k = worst_stage..RODAS_STAGES with updated u[..k],
                    // failing closed (retryable LinearSolve rejection) if any solve fails or B_dual
                    // still exceeds majorant_limit.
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
                    stats.dual_fallback_tightens += 1;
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
                        let gmres_cfg = StagedGmresConfig::new(
                            cols,
                            self.config.gmres_max_columns,
                            0.0,
                            tight_tol,
                        );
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
                        if !rep.accepted() || !self.stage_sol.iter().all(|v| v.is_finite()) {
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
                Ok(((err_sq / (n as f64)).sqrt(), b_dual))
            })();

            let (err, b_dual) = match step_res {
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
                // Transactional two-phase dense validation + emission (C9 M-1 & M-4 fix)
                let emit_res: AttemptResult<(usize, f64)> = (|| {
                    let mut count = 0_usize;
                    let mut step_max_bound = 0.0_f64;
                    while next_sample + count < requested_times.len() {
                        let idx = next_sample + count;
                        let tq = requested_times[idx];
                        if tq > t_next {
                            break;
                        }
                        let is_end = tq == t_next;
                        let is_start = tq <= t;
                        if !is_end && !is_start {
                            let theta = ((tq - t) / step_h).clamp(0.0, 1.0);
                            let theta_iv = outward_theta_interval(tq, t, step_h)?;
                            let omt = 1.0 - theta;
                            for c in 0..n {
                                let d = dense_rows_u(&self.dense_h, &self.u, n, c);
                                let val = omt * self.y_cur[c]
                                    + theta
                                        * (self.y_new[c]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                                if !val.is_finite() {
                                    return Err(StepAttemptError::Retryable(
                                        AdaptiveFailureKind::NonFinite,
                                    ));
                                }
                                let w = outward_quartic_width(
                                    self.y_cur[c],
                                    self.y_new[c],
                                    d,
                                    theta_iv,
                                )?;
                                step_max_bound = step_max_bound.max(w);
                            }
                        }
                        count += 1;
                    }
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
                            for (c, out_c) in out_states[idx].iter_mut().enumerate().take(n) {
                                let d = dense_rows_u(&self.dense_h, &self.u, n, c);
                                *out_c = omt * self.y_cur[c]
                                    + theta
                                        * (self.y_new[c]
                                            + omt * (d[0] + theta * (d[1] + theta * d[2])));
                            }
                        }
                    }
                    Ok((count, step_max_bound))
                })();

                let (staged_count, step_max_bound) = match emit_res {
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
                stats.max_dual_transport_bound = stats
                    .max_dual_transport_bound
                    .max(b_dual.max(f64::MIN_POSITIVE));
                stats.max_dense_roundoff_bound = stats
                    .max_dense_roundoff_bound
                    .max(step_max_bound.max(f64::MIN_POSITIVE));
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

    /// Convenience wrapper allocating output buffers once before integration.
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        requested_times: &[f64],
        adaptive: &AdaptiveStepConfig,
    ) -> CoreResult<(GoalConstraintDiscreteStageResult, Vec<Vec<f64>>)> {
        let mut out_states = vec![vec![0.0; self.n]; requested_times.len()];
        let mut final_state = vec![0.0; self.n];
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
            GoalConstraintDiscreteStageResult {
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
// 4. Module-Port Verification Witnesses (`spatial/adjoint`, `invariant_module`,
//    `frg_discrete_goal`, `laguerre_adjoint`)
// ============================================================================

/// Witness report for `crates/vigilode/src/spatial/adjoint.rs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialAdjointWitness {
    /// Relative adjoint transpose identity error `|<c, L u> - <L^T c, u>| / max(1, |<c, L u>|)`.
    pub pairing_err: f64,
    /// Certified outward interval for the terminal linear observable error.
    pub certified_goal_interval: Interval,
    /// Adjoint actions charged in `SpatialAdjointWork`.
    pub adjoint_actions: u64,
}

/// Verify exact discrete transpose pairing and certified terminal observable transport on `DiffusionGrid`.
pub fn verify_spatial_adjoint_witness(
    nx: usize,
    duration: f64,
) -> CoreResult<SpatialAdjointWitness> {
    if nx < 4 || !duration.is_finite() || duration <= 0.0 {
        return Err(CoreError::InvalidInput(
            "verify_spatial_adjoint_witness requires nx >= 4 and duration > 0".into(),
        ));
    }
    let side = ((nx as f64).sqrt().round() as usize).max(2);
    let grid = DiffusionGrid::periodic_box([side, side], [1.0, 1.0], [0.05, 0.05])
        .map_err(|e| CoreError::InvalidInput(format!("{e}")))?;
    let dim = grid.dimension();
    let u: Vec<f64> = (0..dim)
        .map(|i| (((i + 1) as f64) * std::f64::consts::PI / ((dim + 1) as f64)).sin())
        .collect();
    let c: Vec<f64> = (0..dim).map(|i| 0.5 + 0.1 * ((i as f64).cos())).collect();
    let mut lu = vec![0.0; dim];
    let mut ltc = vec![0.0; dim];
    grid.apply(&u, &mut lu, SpatialRows::Serial)
        .map_err(|e| CoreError::InvalidInput(format!("{e}")))?;
    grid.apply_transpose(&c, &mut ltc)
        .map_err(|e| CoreError::InvalidInput(format!("{e}")))?;
    let lhs: f64 = c.iter().zip(lu.iter()).map(|(&a, &b)| a * b).sum();
    let rhs: f64 = ltc.iter().zip(u.iter()).map(|(&a, &b)| a * b).sum();
    let pairing_err = (lhs - rhs).abs() / lhs.abs().max(1.0);

    let mut ws = SpatialAdjointWorkspace::new(&grid)?;
    let mut grad_iv = vec![Interval::point(0.0)?; dim];
    let endpoint: Vec<f64> = u
        .iter()
        .zip(lu.iter())
        .map(|(&ui, &lui)| ui + duration * lui)
        .collect();
    let work = ws.certify_into(
        &c,
        &u,
        &endpoint,
        duration,
        SpatialAdjointRoute::Taylor18,
        &mut grad_iv,
    )?;
    let mut goal_iv = Interval::point(0.0)?;
    for (&ui, &gi) in u.iter().zip(grad_iv.iter()) {
        goal_iv = goal_iv.add(gi.mul(Interval::point(ui)?)?)?;
    }
    Ok(SpatialAdjointWitness {
        pairing_err,
        certified_goal_interval: goal_iv,
        adjoint_actions: work.actions as u64,
    })
}

/// Witness report for `crates/rodas5p-core/src/invariant_module.rs` (`#03` declared-invariant boundary).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvariantContractWitness {
    /// Whether an exact invariant linear subspace was admitted by `InvariantModulePlan`.
    pub conservative_admitted: bool,
    /// Certified invariance residual on the admitted subspace.
    pub conservative_residual: f64,
    /// Whether a forced non-conservative perturbation was rejected fail-closed.
    pub forced_nonconservative_refused: bool,
}

/// Verify `InvariantModulePlan` admission on an exact invariant subspace vs fail-closed refusal on forced systems.
pub fn verify_declared_invariant_witness() -> CoreResult<InvariantContractWitness> {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let b_cons = DenseMatrix::new(2, 2, vec![-1.0, 1.0, 1.0, -1.0])?;
    let v = DenseMatrix::new(2, 1, vec![s, s])?;
    let w = DenseMatrix::new(1, 2, vec![s, s])?;
    let h = DenseMatrix::new(1, 1, vec![0.0])?;
    let cfg = InvariantModuleConfig::default();
    let plan = InvariantModulePlan::new(1, b_cons, v.clone(), w.clone(), h.clone(), cfg)?;
    let conservative_residual = plan.evidence().invariance_defect_inf_upper;

    let b_forced = DenseMatrix::new(2, 2, vec![-400.0, 20.0, 0.0, -1600.0])?;
    let refused = InvariantModulePlan::new(2, b_forced, v, w, h, cfg).is_err();
    Ok(InvariantContractWitness {
        conservative_admitted: true,
        conservative_residual,
        forced_nonconservative_refused: refused,
    })
}

/// Witness report for `#09` (`frg_discrete_goal.rs` + `laguerre_adjoint.rs` + hidden-mode nullspace).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObservableNullspaceWitness {
    /// Local unweighted observable error `|c^T e|` on hidden-mode perturbation (identically `0.0`).
    pub unweighted_local_observable_err: f64,
    /// Propagated terminal observable error `|c^T dy(T)|` caused by the hidden mode.
    pub propagated_observable_err: f64,
    /// Discrete adjoint pairing `|z(0)^T e|` matching the propagated observable error.
    pub adjoint_detected_err: f64,
    /// Whether `frg_discrete_goal::native_decay` certified the discrete scalar goal enclosure.
    pub frg_native_goal_certified: bool,
    /// Counted interval operations from `laguerre_adjoint_envelopes_counted`.
    pub laguerre_envelope_ops: u64,
}

/// Verify observable nullspace blindness (`#09`), `frg_discrete_goal`, and `laguerre_adjoint` envelopes.
pub fn verify_observable_nullspace_and_laguerre_witness() -> CoreResult<ObservableNullspaceWitness>
{
    let c_obs = [1.0_f64, 0.0_f64];
    let e_hidden = [0.0_f64, 1.0_f64];
    let unweighted_local_observable_err = (c_obs[0] * e_hidden[0] + c_obs[1] * e_hidden[1]).abs();
    let prop_01 = -(-0.1_f64).exp_m1() / 0.1;
    let propagated_observable_err = (c_obs[0] * (prop_01 * e_hidden[1])).abs();
    let z_adj = [1.0_f64, prop_01];
    let adjoint_detected_err = (z_adj[0] * e_hidden[0] + z_adj[1] * e_hidden[1]).abs();

    let opts = FrgGoalOptions {
        reference: FrgGoalReference::ExactOde,
        operator: FrgGoalOpPolicy::FixedIdentityMass,
        boundary: FrgGoalBoundary::Identity,
        domain: Interval::new(-2.0, 2.0)?,
        tangent_shift: 0.0,
        dual_perturbation: 0.0,
        local_mode: FrgGoalLocalMode::Forward,
    };
    let lin_cfg = LinearSolverConfig {
        method: LinearMethod::Gmres,
        preconditioner: PreconditionerKind::None,
        ..LinearSolverConfig::default()
    };
    let quad = FrgGoalQuad {
        a: 0.0,
        b: 1.0,
        c: 0.0,
    };
    let native_ok = native_decay(opts, -1.0, 0.0625, 4, 1.0, 1.0, quad, &lin_cfg).is_ok();

    let (_envelopes, laguerre_envelope_ops) =
        laguerre_adjoint_envelopes_counted(&[1.0, -0.5, 0.25, -0.1], 2.0, 3)?;

    Ok(ObservableNullspaceWitness {
        unweighted_local_observable_err,
        propagated_observable_err,
        adjoint_detected_err,
        frg_native_goal_certified: native_ok,
        laguerre_envelope_ops,
    })
}
