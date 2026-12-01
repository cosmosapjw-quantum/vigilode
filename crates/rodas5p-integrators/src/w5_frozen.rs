//! Frozen-matrix W-method driver on a stored factor (plan
//! VIGILODE-UC-20261201, node UC-W1). Opt-in; no existing entry point
//! changes.
//!
//! The method is the D6 table of
//! `docs/vigilode_vr3d_static_common_w_20261129` (16 stages in six levels of
//! 1 and five times 3 stages, order 5 with an embedded estimate of order 4
//! for *every* bounded matrix in place of the Jacobian), in the U form of the
//! fast drivers,
//!
//! `W U_i = f(y + sum_j A_ij U_j) + sum_j C_ij U_j / h`,
//! `W = I/(h gamma) - T`, `gamma = 1/3`.
//!
//! Because the order does not depend on `T`, the matrix is kept for many
//! steps and the factor of `I/(h_p gamma) - T` of an earlier step `h_p` is
//! kept when the step changes: it is `1/c` times the factor of
//! `I/(h gamma) - c T` with `c = h_p / h`, so one stored solve times `h / h_p`
//! is the exact stage solve of the W-method with the matrix `c T`
//! (`THEORY.md` 6.7 of the run). What a stale matrix costs is accuracy and
//! stability of the stiff components, not order, and nothing here bounds it:
//! the embedded estimate sees it and the step controller pays for it.
//!
//! # When the linear algebra is renewed
//!
//! * The matrix is linearized at the current accepted state before the first
//!   attempt, when it is [`W5_FROZEN_MAX_AGE`] accepted steps old, after a
//!   rejected attempt unless it already belongs to the current state, and by
//!   a probe of the step-ratio monitor. Every linearization is followed by a
//!   factorization at the step of the next attempt.
//! * The factor is renewed on the stored matrix when
//!   `|h - h_p| / (h + h_p) >` [`W5_FROZEN_KAPPA_MAX`].
//! * A failed linearization, factorization or solve leaves neither usable.
//! * Nothing else renews either.
//!
//! # Error estimate
//!
//! The stages of sweep `l` are, up to fixed weights, the correction of that
//! sweep to the collocation stages. The table's embedded difference reads the
//! fourth sweep only. When a stale matrix makes the sweeps diverge on a
//! nonlinear problem, the fifth sweep can be larger than everything before
//! it, and an estimate that does not read it accepts the step (seen on the
//! Brusselator at rtol 1e-4: a state of order 1e44 with an estimate of
//! 1e-25). The driver therefore applies the same weights to the fifth sweep
//! as well and controls the step with the larger of the two norms. Where the
//! sweeps converge this is the table's own estimate, bit for bit.
//!
//! # Step-ratio monitor
//!
//! The table needs several times the steps of RODAS5P on stiff nonlinear
//! kinetics (findings E3 and E7 of the run). The monitor compares the two
//! methods where it can be done at a bounded cost: at accepted step
//! [`W5_MONITOR_WINDOW`] and at every doubling of it, one RODAS5P trial step
//! (one linearization, one factorization, eight solves, eight right-hand
//! sides; all charged to the run's counters) from the accepted state gives
//! that method's embedded error at the step this driver is about to take, and
//! with the controller's own rule the step `h_R` it would take. After
//! [`W5_MONITOR_WINDOW`] more accepted steps over a time `L`, RODAS5P's count
//! is estimated as `max(L / h_R, 1)`; when the window is more than
//! [`W5_MONITOR_RATIO`] times that, the run ends with
//! [`W5FrozenStop::StepRatio`] and keeps its accepted prefix, so that a caller
//! can continue with RODAS5P. The estimate is local and is taken at the start
//! of the window: it is a heuristic, not a bound. The trial step never enters
//! the solution.
//!
//! # Scope
//!
//! Autonomous problems with the identity mass matrix. The linear algebra is
//! the caller's [`StageLinearSystem`] (dense, banded, sparse). Controller,
//! error scale, represented clock and output rules are those of
//! [`crate::integrate_rodas5p_fast_client_observed_with_atol`]; both embedded
//! estimates have order 4.
//!
//! Allocation: all vectors before the first step, apart from the output
//! record.

use rodas5p_core::{
    CoreError, CoreResult, Rodas5pCoefficients, WorkCounters, rodas5p_coefficients,
    scaled_error_component,
};
use serde::Serialize;

use crate::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, ObservedIntegrationResult,
    OdeProblem, OutputSchedule, StageLinearSystem,
    output::OutputCollector,
    rodas_next_step_after_attempt,
    rodas5p_fast::{failure_kind, require_atol_vector},
};

/// Identifier of this driver in benchmark and research records.
pub const W5_FROZEN_DRIVER_ID: &str = "w5-d6-frozen-stale-step-v1";

/// Stages of the D6 table; exactly one stage solve each per attempt.
pub const W5_D6_STAGES: usize = 16;

/// `gamma` of the D6 table.
pub const W5_D6_GAMMA: f64 = f64::from_bits(0x3fd5_5555_5555_5555);

/// Accepted steps after which the matrix is renewed.
pub const W5_FROZEN_MAX_AGE: usize = 50;

/// The largest `|h - h_p| / (h + h_p)` served by a stored factor.
pub const W5_FROZEN_KAPPA_MAX: f64 = 0.5;

/// Accepted steps of a monitor window, and the first accepted step probed.
pub const W5_MONITOR_WINDOW: usize = 16;

/// The step ratio to the RODAS5P estimate above which the monitor stops.
pub const W5_MONITOR_RATIO: f64 = 3.0;

/// Floor of the embedded error of a RODAS5P trial step: the estimated step is
/// at most `100 safety` times the trial step.
const PROBE_ERROR_FLOOR: f64 = 1.0e-10;

/// The three nodes of a level and the five levels after the first stage.
const NODES: usize = 3;
const SWEEPS: usize = 5;
/// The sweep whose stages carry the embedded difference.
const ERROR_SWEEP: usize = 3;

// The D6 table in its block form (a contract test rebuilds the 16 x 16 table
// and compares every bit): with `S_j` the sum of the earlier sweeps' stages
// at node `j`, stage `i` of a sweep has the argument
// `y + START_i U_0 + sum_j Q_ij S_j` and the coupling `-(U_0 + S_i)/(h gamma)`.
const START: [f64; NODES] = [
    f64::from_bits(0x3fd5_a383_2341_a929),
    1.5,
    f64::from_bits(0x4005_4b8f_9b97_cadb),
];
const Q: [[f64; NODES]; NODES] = [
    [
        f64::from_bits(0x3fda_aaaa_aaaa_aaab),
        f64::from_bits(0xbfbb_a14c_f750_e793),
        f64::from_bits(0x3f9e_12bb_66b3_862f),
    ],
    [
        f64::from_bits(0x3fec_d344_adfc_fcc2),
        f64::from_bits(0x3fe5_5555_5555_5555),
        f64::from_bits(0xbfb1_44d0_1a92_90bc),
    ],
    [
        f64::from_bits(0x3fe9_ba14_cf75_0e79),
        f64::from_bits(0x3ff7_0f6a_24ca_63cf),
        f64::from_bits(0x3fda_aaaa_aaaa_aaab),
    ],
];
const B_START: f64 = 3.0;
const B_SWEEP: [f64; NODES] = [
    f64::from_bits(0x3fea_aaaa_aaaa_aaab),
    f64::from_bits(0x3ff5_5555_5555_5555),
    f64::from_bits(0x3fea_aaaa_aaaa_aaab),
];
const B_LAST: [f64; NODES] = [
    f64::from_bits(0x3fea_47ba_be74_404f),
    f64::from_bits(0x3ff5_062e_fec3_66a6),
    f64::from_bits(0x3fea_47ba_be74_404f),
];
const E_SWEEP: [f64; NODES] = [
    f64::from_bits(0xbfda_aaaa_aaaa_aaab),
    f64::from_bits(0xbfe5_5555_5555_5555),
    f64::from_bits(0xbfda_aaaa_aaaa_aaab),
];

/// The D6 table as the driver uses it, in the row layout of
/// `docs/vigilode_vr3d_static_common_w_20261129/D6_TABLE.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct W5D6Table {
    /// `gamma`.
    pub gamma: f64,
    /// `raw_A`: stage arguments in the U form.
    pub a: [[f64; W5_D6_STAGES]; W5_D6_STAGES],
    /// `Cscaled`: the coupling, in units of `1/(h gamma)`.
    pub c_scaled: [[f64; W5_D6_STAGES]; W5_D6_STAGES],
    /// `raw_b`: the weights of the new state.
    pub b: [f64; W5_D6_STAGES],
    /// `raw_e`: the weights of the embedded difference.
    pub e: [f64; W5_D6_STAGES],
}

/// Rebuild the 16-stage table from the block form the driver evaluates.
pub fn w5_d6_table() -> W5D6Table {
    let mut table = W5D6Table {
        gamma: W5_D6_GAMMA,
        a: [[0.0; W5_D6_STAGES]; W5_D6_STAGES],
        c_scaled: [[0.0; W5_D6_STAGES]; W5_D6_STAGES],
        b: [0.0; W5_D6_STAGES],
        e: [0.0; W5_D6_STAGES],
    };
    table.b[0] = B_START;
    for sweep in 0..SWEEPS {
        for node in 0..NODES {
            let stage = 1 + NODES * sweep + node;
            table.a[stage][0] = START[node];
            table.c_scaled[stage][0] = -1.0;
            for earlier in 0..sweep {
                let first = 1 + NODES * earlier;
                table.a[stage][first..first + NODES].copy_from_slice(&Q[node]);
                table.c_scaled[stage][first + node] = -1.0;
            }
            table.b[stage] = if sweep + 1 < SWEEPS {
                B_SWEEP[node]
            } else {
                B_LAST[node]
            };
            if sweep == ERROR_SWEEP {
                table.e[stage] = E_SWEEP[node];
            }
        }
    }
    table
}

/// The step-ratio monitor of [`integrate_w5_frozen_observed`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum W5StepMonitor {
    /// The RODAS5P trial steps of the module documentation.
    #[default]
    Rodas5pProbe,
    /// No trial step and no stop.
    Off,
}

/// Why a frozen W-method run stopped before `tf`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum W5FrozenStop {
    /// The step-ratio monitor: RODAS5P is estimated to need fewer steps by
    /// more than [`W5_MONITOR_RATIO`].
    StepRatio {
        /// Accepted steps of the window over RODAS5P's estimate.
        ratio: f64,
        /// The step RODAS5P was estimated to take at the start of the window.
        rodas5p_step: f64,
    },
    /// A callback requested immediate termination.
    FatalCallback,
    /// `AdaptiveStepConfig::max_attempts` was used up.
    AttemptBudget,
    /// The next step fell below `AdaptiveStepConfig::min_step`, or no longer
    /// advanced `t`.
    MinimumStep,
}

/// Counted work of the frozen linear algebra. The factorizations and solves
/// are also in the run's [`WorkCounters`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct W5FrozenWork {
    /// Linearizations of the W-method, of any reason below.
    pub matrix_refreshes: u64,
    /// Before the first step, and after a failure left no usable matrix.
    pub initial_refreshes: u64,
    /// The matrix was [`W5_FROZEN_MAX_AGE`] accepted steps old.
    pub age_refreshes: u64,
    /// After a rejected attempt on an older matrix.
    pub rejection_refreshes: u64,
    /// Factorizations that follow a linearization.
    pub refresh_factorizations: u64,
    /// Factorizations of a stored matrix because the step changed by more
    /// than [`W5_FROZEN_KAPPA_MAX`].
    pub step_factorizations: u64,
    /// Attempts on a factor of their own step.
    pub exact_step_attempts: u64,
    /// Attempts on a factor of another step.
    pub scaled_attempts: u64,
    /// Attempts that the table's own estimate would have accepted and the
    /// correction of the last sweep rejected.
    pub last_sweep_rejections: u64,
    /// RODAS5P trial steps begun by the monitor. Each charges one
    /// linearization and one factorization in addition to the counts above.
    pub monitor_probes: u64,
    /// Trial steps that failed and gave no estimate.
    pub monitor_probe_failures: u64,
    /// The step RODAS5P was estimated to take at the last trial step that gave
    /// an estimate (0 when there was none).
    pub monitor_last_step: f64,
    /// Windows compared.
    pub monitor_windows: u64,
    /// The largest step ratio of a compared window (0 when there was none).
    pub monitor_max_ratio: f64,
}

/// A frozen W-method run.
#[derive(Clone, Debug)]
pub struct W5FrozenResult {
    /// The run's observation record; `success` is false after a stop.
    pub observed: ObservedIntegrationResult,
    /// Attempts begun.
    pub attempts: usize,
    /// Accepted steps.
    pub accepted_steps: usize,
    /// Rejected steps.
    pub rejected_steps: usize,
    /// Work of the frozen linear algebra.
    pub work: W5FrozenWork,
    /// Why the run stopped before `tf`, if it did.
    pub stop: Option<W5FrozenStop>,
    /// The last accepted time.
    pub t: f64,
    /// The state at [`Self::t`].
    pub y: Vec<f64>,
    /// The controller's next step at [`Self::t`].
    pub h_next: f64,
    /// [`W5_FROZEN_DRIVER_ID`].
    pub driver: &'static str,
}

/// Step control of [`integrate_w5_frozen_observed`].
#[derive(Clone, Copy, Debug)]
pub struct W5FrozenControl<'a> {
    /// The controller's configuration; its scalar `atol` is validated and
    /// otherwise unused.
    pub adaptive: &'a AdaptiveStepConfig,
    /// The absolute tolerance, one entry per component.
    pub atol: &'a [f64],
    /// The step-ratio monitor.
    pub monitor: W5StepMonitor,
}

/// Integrate `problem` with the D6 W-method on a frozen matrix and a stored
/// factor owned by `client`. See the module documentation. The client is
/// returned.
///
/// Refuses, before any callback: a nonautonomous problem, a mass matrix, a
/// client or tolerance vector of another dimension, and an invalid
/// controller configuration.
pub fn integrate_w5_frozen_observed(
    problem: &OdeProblem,
    client: Box<dyn StageLinearSystem>,
    t_span: (f64, f64),
    y0: &[f64],
    control: W5FrozenControl<'_>,
    output: &OutputSchedule,
) -> CoreResult<(W5FrozenResult, Box<dyn StageLinearSystem>)> {
    let W5FrozenControl {
        adaptive,
        atol,
        monitor,
    } = control;
    adaptive.validate()?;
    require_atol_vector(problem.dimension, atol)?;
    let (t0, tf) = t_span;
    let n = problem.dimension;
    if tf < t0 || y0.len() != n || client.dimension() != n {
        return Err(CoreError::InvalidInput(
            "invalid frozen W-method integration input".into(),
        ));
    }
    if !problem.autonomous {
        return Err(CoreError::InvalidInput(
            "the frozen W-method driver supports autonomous problems only".into(),
        ));
    }
    if problem.mass_matrix.is_some() {
        return Err(CoreError::InvalidInput(
            "the frozen W-method driver supports the identity mass matrix only".into(),
        ));
    }
    let mut work = Workspace::new(client, adaptive.rtol, atol, monitor)?;
    let mut t = t0;
    let mut y = y0.to_vec();
    let mut h = adaptive.initial_step.min(crate::output::step_to(t, tf)?);
    let mut controller = AdaptiveControllerState::default();
    let mut counters = WorkCounters::default();
    let mut collector =
        OutputCollector::new(output, t_span, y0)?.with_max_step(adaptive.step_cap());
    let (mut attempts, mut accepted_steps, mut rejected_steps) = (0, 0, 0);
    let mut watch = Watch::new(monitor);
    let mut stop = None;
    while t < tf && attempts < adaptive.max_attempts {
        let Some(next_h) =
            crate::output::adaptive_end_step(t, h, tf, adaptive.step_cap(), &controller)?
        else {
            break;
        };
        h = next_h;
        if (crate::output::below_min_step(t, h, adaptive.min_step) && t + h < tf) || t + h == t {
            break;
        }
        let (trial_h, clipped) = collector.limit_step(t, h, tf)?;
        if watch.probe_due(accepted_steps) {
            match work.probe(problem, t, &y, trial_h, adaptive.safety, &mut counters) {
                Ok(rodas5p_step) => {
                    work.work.monitor_last_step = rodas5p_step;
                    watch.open(accepted_steps, t, rodas5p_step);
                }
                Err(CoreError::FatalCallback(_)) => {
                    stop = Some(W5FrozenStop::FatalCallback);
                    break;
                }
                Err(error) if failure_kind(&error).is_some() => {
                    work.work.monitor_probe_failures += 1;
                    work.discard();
                }
                Err(error) => return Err(error),
            }
        }
        attempts += 1;
        let outcome = work.attempt(problem, t, &y, trial_h, &mut counters);
        let (error, failure) = match outcome {
            Ok(error) if error <= 1.0 => (error, None),
            Ok(error) => (error, Some(AdaptiveFailureKind::LocalError)),
            Err(CoreError::FatalCallback(_)) => {
                stop = Some(W5FrozenStop::FatalCallback);
                (f64::INFINITY, Some(AdaptiveFailureKind::NonFinite))
            }
            Err(error) => match failure_kind(&error) {
                Some(kind) => {
                    work.discard();
                    (f64::INFINITY, Some(kind))
                }
                None => return Err(error),
            },
        };
        match failure {
            None => {
                counters.accepted_steps += 1;
                accepted_steps += 1;
                t += trial_h;
                y.copy_from_slice(&work.y_new);
                collector.accept(t, &y, clipped)?;
                work.accepted();
            }
            Some(kind) => {
                counters.rejected_steps += 1;
                rejected_steps += 1;
                match kind {
                    AdaptiveFailureKind::LocalError => counters.local_error_failures += 1,
                    AdaptiveFailureKind::LinearSolve => counters.linear_solve_failures += 1,
                    AdaptiveFailureKind::NonlinearSolve => counters.nonlinear_solve_failures += 1,
                    AdaptiveFailureKind::NonFinite => counters.nonfinite_step_failures += 1,
                }
                work.rejected();
            }
        }
        if stop.is_some() {
            break;
        }
        h = rodas_next_step_after_attempt(
            &mut controller,
            adaptive,
            h,
            trial_h,
            error,
            failure.is_none(),
            clipped,
        )?;
        if failure.is_none()
            && let Some((ratio, rodas5p_step)) = watch.close(accepted_steps, t)
        {
            work.work.monitor_windows += 1;
            work.work.monitor_max_ratio = work.work.monitor_max_ratio.max(ratio);
            if ratio > W5_MONITOR_RATIO && t < tf {
                stop = Some(W5FrozenStop::StepRatio {
                    ratio,
                    rodas5p_step,
                });
                break;
            }
        }
    }
    let success = t >= tf;
    if !success && stop.is_none() {
        stop = Some(if attempts >= adaptive.max_attempts {
            W5FrozenStop::AttemptBudget
        } else {
            W5FrozenStop::MinimumStep
        });
    }
    if success && !collector.is_complete() {
        return Err(CoreError::InvalidInput(
            "integration ended before all requested outputs were recorded".into(),
        ));
    }
    let (times, states, output_clipped_steps) = if success {
        collector.finish()?
    } else {
        collector.finish_partial()
    };
    let message = match stop {
        None => "success",
        Some(W5FrozenStop::StepRatio { .. }) => {
            "stopped by the step-ratio monitor; accepted prefix retained"
        }
        Some(W5FrozenStop::FatalCallback) => "fatal callback; accepted prefix retained",
        Some(W5FrozenStop::AttemptBudget | W5FrozenStop::MinimumStep) => {
            "maximum step count or minimum step reached"
        }
    };
    let result = W5FrozenResult {
        observed: ObservedIntegrationResult {
            t: times,
            y: states,
            success,
            message: message.into(),
            counters,
            internal_steps: accepted_steps,
            output_clipped_steps,
        },
        attempts,
        accepted_steps,
        rejected_steps,
        work: work.work,
        stop,
        t,
        y,
        h_next: h.min(adaptive.max_step),
        driver: W5_FROZEN_DRIVER_ID,
    };
    Ok((result, work.client))
}

/// The schedule of the step-ratio monitor.
struct Watch {
    /// The accepted step of the next probe; `None` with the monitor off.
    next: Option<usize>,
    /// Accepted step, time and RODAS5P step at the start of an open window.
    window: Option<(usize, f64, f64)>,
}

impl Watch {
    fn new(monitor: W5StepMonitor) -> Self {
        Self {
            next: (monitor == W5StepMonitor::Rodas5pProbe).then_some(W5_MONITOR_WINDOW),
            window: None,
        }
    }

    /// Whether a probe is due, at most once per scheduled step (a rejected
    /// attempt or a failed probe does not repeat it).
    fn probe_due(&mut self, accepted: usize) -> bool {
        match self.next {
            Some(next) if accepted >= next => {
                self.next = next.checked_mul(2);
                true
            }
            _ => false,
        }
    }

    fn open(&mut self, accepted: usize, t: f64, rodas5p_step: f64) {
        self.window = Some((accepted, t, rodas5p_step));
    }

    /// The step ratio and the RODAS5P step of a window that `accepted` closes.
    fn close(&mut self, accepted: usize, t: f64) -> Option<(f64, f64)> {
        let (start, t_start, rodas5p_step) = self.window?;
        if accepted < start + W5_MONITOR_WINDOW {
            return None;
        }
        self.window = None;
        let estimate = ((t - t_start) / rodas5p_step).max(1.0);
        Some((W5_MONITOR_WINDOW as f64 / estimate, rodas5p_step))
    }
}

/// The stage arithmetic and the frozen linear algebra of one run.
struct Workspace<'a> {
    n: usize,
    client: Box<dyn StageLinearSystem>,
    rtol: f64,
    atol: &'a [f64],
    rodas5p: &'static Rodas5pCoefficients,
    /// Whether the client holds a matrix that may be factored.
    linearized: bool,
    /// The step of the client's factor.
    stored_step: Option<f64>,
    /// Accepted steps since the matrix was linearized.
    age: usize,
    /// A rejected attempt asked for a new matrix.
    refresh_due: bool,
    /// Whether `f0` is `f(y)` at the current accepted state.
    f0_current: bool,
    f0: Vec<f64>,
    u0: Vec<f64>,
    /// Sums of the earlier sweeps' stages, one block per node.
    sums: Vec<f64>,
    /// Stages of the current sweep, one block per node.
    sweep: Vec<f64>,
    state: Vec<f64>,
    error: Vec<f64>,
    y_new: Vec<f64>,
    /// Stages of a RODAS5P trial step (empty with the monitor off).
    probe_stages: Vec<f64>,
    work: W5FrozenWork,
}

/// One client solve in place. The driver charges `linear_solves`; a solution
/// with a NaN or infinite entry is a `LinearSolve` failure.
fn solve(
    client: &mut dyn StageLinearSystem,
    b: &mut [f64],
    counters: &mut WorkCounters,
) -> CoreResult<()> {
    counters.linear_solves += 1;
    client.solve_in_place(b, counters)?;
    if b.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(CoreError::LinearSolve(
            "the stage linear system returned NaN/Inf".into(),
        ))
    }
}

/// WRMS norm of `error` in the fast drivers' end-of-step scale.
fn error_norm(error: &[f64], y: &[f64], y_new: &[f64], atol: &[f64], rtol: f64) -> CoreResult<f64> {
    let mut sum = 0.0;
    for (((e, a), b), atol_i) in error.iter().zip(y).zip(y_new).zip(atol) {
        let scale = atol_i + rtol * a.abs().max(b.abs());
        if !(scale >= 0.0 && scale.is_finite()) {
            return Err(CoreError::InvalidInput(
                "frozen W-method error scale overflow".into(),
            ));
        }
        let z = scaled_error_component(*e, scale);
        sum += z * z;
    }
    let norm = (sum / error.len() as f64).sqrt();
    Ok(if norm.is_finite() {
        norm
    } else {
        f64::INFINITY
    })
}

/// The embedded weights applied to the three stages of one sweep.
fn weighted_correction(sweep: &[f64], out: &mut [f64]) {
    let n = out.len();
    let (first, rest) = sweep.split_at(n);
    let (second, third) = rest.split_at(n);
    let stages = first.iter().zip(second).zip(third);
    for (x, ((a, b), c)) in out.iter_mut().zip(stages) {
        *x = E_SWEEP[0] * a + E_SWEEP[1] * b + E_SWEEP[2] * c;
    }
}

impl<'a> Workspace<'a> {
    fn new(
        client: Box<dyn StageLinearSystem>,
        rtol: f64,
        atol: &'a [f64],
        monitor: W5StepMonitor,
    ) -> CoreResult<Self> {
        let n = atol.len();
        let rodas5p = rodas5p_coefficients()?;
        let probe = match monitor {
            W5StepMonitor::Rodas5pProbe => rodas5p.stages() * n,
            W5StepMonitor::Off => 0,
        };
        Ok(Self {
            n,
            client,
            rtol,
            atol,
            rodas5p,
            linearized: false,
            stored_step: None,
            age: 0,
            refresh_due: false,
            f0_current: false,
            f0: vec![0.0; n],
            u0: vec![0.0; n],
            sums: vec![0.0; NODES * n],
            sweep: vec![0.0; NODES * n],
            state: vec![0.0; n],
            error: vec![0.0; n],
            y_new: vec![0.0; n],
            probe_stages: vec![0.0; probe],
            work: W5FrozenWork::default(),
        })
    }

    /// The last attempt became the accepted state.
    fn accepted(&mut self) {
        self.age += 1;
        self.f0_current = false;
    }

    /// The last attempt was rejected: a matrix of an older state is the first
    /// suspect.
    fn rejected(&mut self) {
        if self.age > 0 {
            self.refresh_due = true;
        }
    }

    /// A failed evaluation, linearization, factorization or solve: neither
    /// the matrix nor the factor nor `f0` is used again.
    fn discard(&mut self) {
        self.linearized = false;
        self.stored_step = None;
        self.f0_current = false;
    }

    /// `f(y)` at the accepted state, evaluated once per state.
    fn start_rhs(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !self.f0_current {
            problem.eval_rhs_into(t, y, &mut self.f0, counters)?;
            self.f0_current = true;
        }
        Ok(())
    }

    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.linearized = false;
        self.stored_step = None;
        counters.jacobian_builds += 1;
        self.client.linearize(problem, t, y, counters)?;
        self.linearized = true;
        self.age = 0;
        self.refresh_due = false;
        Ok(())
    }

    /// Make a factor that serves the step `h` available and return the factor
    /// `h / h_p` of its solves.
    fn prepare(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        h: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        let reason = if !self.linearized {
            Some(&mut self.work.initial_refreshes)
        } else if self.refresh_due {
            Some(&mut self.work.rejection_refreshes)
        } else if self.age >= W5_FROZEN_MAX_AGE {
            Some(&mut self.work.age_refreshes)
        } else {
            None
        };
        if let Some(reason) = reason {
            *reason += 1;
            self.work.matrix_refreshes += 1;
            self.linearize(problem, t, y, counters)?;
        }
        self.client.begin_attempt(t, y, h)?;
        let stored = match self.stored_step {
            None => {
                self.work.refresh_factorizations += 1;
                None
            }
            Some(h_p) if (h - h_p).abs() > W5_FROZEN_KAPPA_MAX * (h + h_p) => {
                self.work.step_factorizations += 1;
                None
            }
            Some(h_p) => Some(h_p),
        };
        let ratio = match stored {
            Some(h_p) => h / h_p,
            None => {
                self.stored_step = None;
                self.client.factor(1.0 / (h * W5_D6_GAMMA), counters)?;
                self.stored_step = Some(h);
                1.0
            }
        };
        if ratio == 1.0 {
            self.work.exact_step_attempts += 1;
        } else {
            self.work.scaled_attempts += 1;
        }
        Ok(ratio)
    }

    /// One attempt of step `h` from `(t, y)`: the new state in `y_new` and
    /// the error of the module documentation.
    fn attempt(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        h: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        self.start_rhs(problem, t, y, counters)?;
        let ratio = self.prepare(problem, t, y, h, counters)?;
        let n = self.n;
        let inv_h_gamma = 1.0 / (h * W5_D6_GAMMA);
        let scale = |v: &mut [f64]| {
            if ratio != 1.0 {
                for x in v {
                    *x *= ratio;
                }
            }
        };
        self.u0.copy_from_slice(&self.f0);
        solve(self.client.as_mut(), &mut self.u0, counters)?;
        scale(&mut self.u0);
        self.sums.fill(0.0);
        for sweep in 0..SWEEPS {
            for node in 0..NODES {
                let u0 = &self.u0[..n];
                let (s0, rest) = self.sums.split_at(n);
                let (s1, s2) = rest.split_at(n);
                let (start, q) = (START[node], &Q[node]);
                let sums = s0.iter().zip(s1).zip(s2);
                let known = y.iter().zip(u0).zip(sums);
                for (x, ((y, u), ((a, b), c))) in self.state.iter_mut().zip(known) {
                    *x = y + start * u + (q[0] * a + q[1] * b + q[2] * c);
                }
                let stage = &mut self.sweep[node * n..(node + 1) * n];
                problem.eval_rhs_into(t, &self.state, stage, counters)?;
                for ((x, u), s) in stage.iter_mut().zip(u0).zip(&self.sums[node * n..]) {
                    *x -= inv_h_gamma * (u + s);
                }
                solve(self.client.as_mut(), stage, counters)?;
                scale(stage);
            }
            if sweep == ERROR_SWEEP {
                weighted_correction(&self.sweep, &mut self.error);
            }
            if sweep + 1 < SWEEPS {
                for (s, u) in self.sums.iter_mut().zip(&self.sweep) {
                    *s += u;
                }
            }
        }
        for ((x, y), u) in self.y_new.iter_mut().zip(y).zip(&self.u0) {
            *x = y + B_START * u;
        }
        for node in 0..NODES {
            let block = node * n..(node + 1) * n;
            let stages = self.sums[block.clone()].iter().zip(&self.sweep[block]);
            for (x, (s, u)) in self.y_new.iter_mut().zip(stages) {
                *x += B_SWEEP[node] * s + B_LAST[node] * u;
            }
        }
        if !self.y_new.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "frozen W-method step produced NaN/Inf".into(),
            ));
        }
        let embedded = error_norm(&self.error, y, &self.y_new, self.atol, self.rtol)?;
        weighted_correction(&self.sweep, &mut self.error);
        let last = error_norm(&self.error, y, &self.y_new, self.atol, self.rtol)?;
        if embedded <= 1.0 && last > 1.0 {
            self.work.last_sweep_rejections += 1;
        }
        Ok(embedded.max(last))
    }

    /// One RODAS5P trial step of size `h` from the accepted state, on a new
    /// linearization there: the step that method's controller would take
    /// next, `h safety err^(-1/5)`. The linearization stays with the W-method
    /// (it belongs to the current state); the factor does not.
    fn probe(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        h: f64,
        safety: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        self.work.monitor_probes += 1;
        self.start_rhs(problem, t, y, counters)?;
        self.linearize(problem, t, y, counters)?;
        let (n, table) = (self.n, self.rodas5p);
        let stages = table.stages();
        self.client.begin_attempt(t, y, h)?;
        self.client.factor(1.0 / (h * table.gamma), counters)?;
        for i in 0..stages {
            let (done, stage) = self.probe_stages.split_at_mut(i * n);
            let stage = &mut stage[..n];
            if i == 0 {
                stage.copy_from_slice(&self.f0);
            } else {
                self.state.copy_from_slice(y);
                for (j, u) in done.chunks_exact(n).enumerate() {
                    let a = table.a[(i, j)];
                    if a != 0.0 {
                        for (x, v) in self.state.iter_mut().zip(u) {
                            *x += a * v;
                        }
                    }
                }
                problem.eval_rhs_into(t, &self.state, stage, counters)?;
                for (j, u) in done.chunks_exact(n).enumerate() {
                    let c = table.c_matrix[(i, j)] / h;
                    if c != 0.0 {
                        for (x, v) in stage.iter_mut().zip(u) {
                            *x += c * v;
                        }
                    }
                }
            }
            solve(self.client.as_mut(), stage, counters)?;
        }
        self.state.copy_from_slice(y);
        for (j, u) in self.probe_stages.chunks_exact(n).enumerate() {
            let b = table.b_code[j];
            if b != 0.0 {
                for (x, v) in self.state.iter_mut().zip(u) {
                    *x += b * v;
                }
            }
        }
        if !self.state.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "RODAS5P trial step produced NaN/Inf".into(),
            ));
        }
        let last = &self.probe_stages[(stages - 1) * n..];
        let error = error_norm(last, y, &self.state, self.atol, self.rtol)?;
        if !error.is_finite() {
            return Err(CoreError::NonFinite(
                "RODAS5P trial step has no finite error".into(),
            ));
        }
        Ok(h * safety * error.max(PROBE_ERROR_FLOOR).powf(-0.2))
    }
}
