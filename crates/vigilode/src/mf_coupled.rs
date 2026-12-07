//! Matrix-free RODAS5P with a tolerance-coupled inner solve and the
//! reassociated Krylov kernels (referee loop 2026-12-07, nodes RL-C6/RL-C7).
//!
//! The routed matrix-free path of [`crate::Rodas5p::solve`] solves every
//! stage system to a relative residual of `1e-10` whatever the integration
//! tolerance is, runs the full restart length of every GMRES cycle (the
//! shipped stage-solve policy) and orthogonalizes with strict-order kernels.
//! On the adversarial benchmark of 2026-12-06 (case D7, `n = 4096`,
//! `rtol = 1e-6`) that is 40 Arnoldi columns per stage solve and about one
//! second per run; a profile attributed 54% of a column-tested run to the
//! Gram-Schmidt kernel and 14% to the scaled norm.
//!
//! This module is the opt-in alternative. It runs the same protected
//! matrix-free driver (`integrate_rodas5p_mf_fast_observed_with_stage_solve_policy`)
//! with three explicit choices, recorded in the run:
//!
//! * the column-tested stage-solve policy (a cycle ends at the first column
//!   whose projected residual meets the threshold, confirmed on the true
//!   residual);
//! * the inner relative tolerance `factor * rtol`, clamped to
//!   `[1e-10, 1e-3]` ([`MfCoupledOptions::inner_rtol_factor`], default
//!   `0.01`). A Rosenbrock method has no Newton iteration to absorb an
//!   inexact stage solve: the residual enters the step directly, so the
//!   factor must keep the algebraic error below the truncation error the
//!   run actually achieves, which on many problems is far below `rtol`. In
//!   the sweep of seven benchmark cases at three tolerances
//!   (`research/referee_loop_20261207/data/inner_tolerance_sweep.jsonl`) the
//!   factor `0.01` kept the end-point error within 1.2 times the routed
//!   run's at `rtol <= 1e-6` and within 2.7 times at `rtol = 1e-4`, with
//!   about 20 to 25% fewer Arnoldi columns at those two tolerances (none at
//!   `1e-8`, where the product clamps to the routed `1e-10`); `0.1` saved
//!   about 30% and moved the error by up to 6.6 times at `rtol = 1e-4`;
//!   `1` moved it by up to 35 times.
//!   A relative residual is the wrong scale for this decision in general;
//!   the transported (preconditioned, WRMS) residual is the right one
//!   (`THEORY.md`, T5) and is a driver-level change;
//! * the reassociated Krylov kernels
//!   ([`rodas5p_krylov::FastKernelScope`]) for the duration of the call.
//!
//! Nothing here is selected by default and no default arithmetic changes.
//! Scope: a JVP declaration (a non-banded sparse-JVP declaration lowers to
//! its JVP), identity mass, no events, endpoint output.

use std::sync::Arc;

use rodas5p_core::WorkCounters;
use rodas5p_integrators::{
    AdaptiveFailureKind, AdaptiveStepConfig, DriverStopReason, MfStageSolvePolicy, OutputSchedule,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};

use crate::{
    error::SolveError,
    fd::Guard,
    options::{Atol, Options, Tier},
    problem::{Jacobian, Problem},
    solution::{
        DriverWork, FailureReason, KrylovStartRecord, RouteRecord, Solution, Status, StopRecord,
    },
};

/// Entry point recorded for a coupled matrix-free run.
pub const ENTRY_MF_COUPLED: &str = "integrate_rodas5p_mf_fast_observed_with_stage_solve_policy";
/// Smallest inner relative tolerance: the routed path's own value.
pub const MF_COUPLED_INNER_RTOL_MIN: f64 = 1.0e-10;
/// Largest inner relative tolerance the entry will set.
pub const MF_COUPLED_INNER_RTOL_MAX: f64 = 1.0e-3;

/// The explicit choices of [`crate::VigilODE::solve_matrix_free_coupled`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MfCoupledOptions {
    /// Inner relative tolerance as a multiple of [`Options::rtol`]; the
    /// product is clamped to
    /// [[`MF_COUPLED_INNER_RTOL_MIN`], [`MF_COUPLED_INNER_RTOL_MAX`]].
    /// Must be positive and finite.
    pub inner_rtol_factor: f64,
    /// The stage-solve policy of the restart cycle.
    pub policy: MfStageSolvePolicy,
    /// Run under [`rodas5p_krylov::FastKernelScope`].
    pub fast_kernels: bool,
}

impl Default for MfCoupledOptions {
    fn default() -> Self {
        Self {
            inner_rtol_factor: 0.01,
            policy: MfStageSolvePolicy::ColumnTested,
            fast_kernels: true,
        }
    }
}

impl MfCoupledOptions {
    /// The inner relative tolerance for the integration tolerance `rtol`.
    pub fn inner_rtol(&self, rtol: f64) -> f64 {
        (self.inner_rtol_factor * rtol).clamp(MF_COUPLED_INNER_RTOL_MIN, MF_COUPLED_INNER_RTOL_MAX)
    }
}

fn invalid(message: impl Into<String>) -> SolveError {
    SolveError::InvalidInput(message.into())
}

/// See the module documentation.
pub(crate) fn solve_matrix_free_coupled(
    problem: &Problem,
    t_span: (f64, f64),
    y0: &[f64],
    opts: &Options,
    coupled: MfCoupledOptions,
) -> Result<Solution, SolveError> {
    if !(coupled.inner_rtol_factor.is_finite() && coupled.inner_rtol_factor > 0.0) {
        return Err(invalid(
            "the inner tolerance factor must be positive and finite",
        ));
    }
    let lowered = match &problem.jacobian {
        Jacobian::Jvp(_) => None,
        Jacobian::SparseJvp { pattern, jvp } if !pattern.is_banded() => Some(Problem {
            jacobian: Jacobian::Jvp(jvp.clone()),
            ..problem.clone()
        }),
        _ => {
            return Err(SolveError::Unsupported(
                crate::Unsupported::MatrixFreePolicyRequiresJvpRoute,
            ));
        }
    };
    if problem.mass.is_some() || !problem.events.is_empty() || opts.dense_output {
        return Err(SolveError::Unsupported(
            crate::Unsupported::MatrixFreePolicyRequiresJvpRoute,
        ));
    }
    let atol = match &opts.atol {
        Atol::Scalar(value) => *value,
        Atol::Vector(_) => {
            return Err(SolveError::Unsupported(
                crate::Unsupported::MatrixFreePolicyRequiresJvpRoute,
            ));
        }
    };
    let n = problem.dimension;
    if n == 0 || y0.len() != n || !y0.iter().all(|v| v.is_finite()) {
        return Err(invalid(
            "the initial state must be finite with one entry per component",
        ));
    }
    if !(t_span.0.is_finite() && t_span.1.is_finite()) || t_span.1 < t_span.0 {
        return Err(invalid("the time span must be finite and ordered"));
    }
    let adaptive = AdaptiveStepConfig {
        rtol: opts.rtol,
        atol,
        initial_step: opts.h0,
        max_attempts: opts.max_steps,
        ..AdaptiveStepConfig::default()
    };
    adaptive
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    let mut times = vec![t_span.0];
    if t_span.1 > t_span.0 {
        times.push(t_span.1);
    }
    let schedule = OutputSchedule::new(times).map_err(|error| invalid(error.to_string()))?;
    let mut linear = RoutingOptions::default().matrix_free;
    linear.rtol = coupled.inner_rtol(opts.rtol);

    let source = lowered.as_ref().unwrap_or(problem);
    let guard = Arc::new(Guard::default());
    let ode = crate::solve::lowered_driver_problem(source, &guard)?;
    let run = {
        let _kernels = coupled
            .fast_kernels
            .then(rodas5p_krylov::FastKernelScope::enter);
        integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
            &ode,
            t_span,
            y0,
            &linear,
            &adaptive,
            &schedule,
            coupled.policy,
            true,
        )
    }
    .map_err(|error| match guard.fatal() {
        Some(fatal) => SolveError::Driver(format!(
            "{error}; first fatal {:?} callback error at t = {:e}: {}",
            fatal.callback, fatal.t, fatal.message
        )),
        None => SolveError::Driver(error.to_string()),
    })?;

    let fd = guard.fd_work();
    let driver_counters = run.observed.counters;
    let mut counters: WorkCounters = driver_counters;
    counters.rhs_calls += fd.rhs_calls;
    counters.rhs_evaluations += fd.rhs_calls;
    counters.jvp_vectors += guard.compressed_jvp_vectors();
    let min_step = adaptive.min_step;
    let budget = FailureReason::MaxStepsReached {
        max_steps: adaptive.max_attempts,
    };
    let status = match (guard.fatal(), guard.ceiling_hit()) {
        (Some(fatal), _) => Status::Failed(FailureReason::CallbackFailed {
            callback: fatal.callback,
            t: fatal.t,
            message: fatal.message,
        }),
        (None, Some((ceiling, charged))) => {
            Status::Failed(FailureReason::WorkCeilingReached { ceiling, charged })
        }
        (None, None) if run.observed.success => Status::Success,
        (None, None) => Status::Failed(match run.partial.as_ref() {
            Some(partial) if partial.reason == DriverStopReason::AttemptBudget => budget,
            Some(partial) => match partial.last_failure {
                Some(AdaptiveFailureKind::LinearSolve) => {
                    FailureReason::LinearSolveFailed { min_step }
                }
                Some(AdaptiveFailureKind::NonFinite) => FailureReason::NonFinite { min_step },
                Some(AdaptiveFailureKind::NonlinearSolve) => {
                    FailureReason::NonlinearSolveFailed { min_step }
                }
                Some(AdaptiveFailureKind::LocalError) | None => {
                    FailureReason::StepSizeTooSmall { min_step }
                }
            },
            None if run.attempts >= adaptive.max_attempts => budget,
            None => FailureReason::StepSizeTooSmall { min_step },
        }),
    };
    let stop = run.partial.as_ref().map(|partial| StopRecord {
        t: partial.t,
        reason: (&partial.reason).into(),
        last_failure: partial.last_failure.as_ref().map(Into::into),
    });
    let (mut t, mut y) = (run.observed.t, run.observed.y);
    if let Some(partial) = run.partial
        && t.last().is_none_or(|&last| last < partial.t)
    {
        t.push(partial.t);
        y.push(partial.y);
    }
    let mut stats = crate::Rodas5p::empty_stats(source, opts, t_span.0, y0);
    stats.t_span = t_span;
    stats.matrix_free_linear = Some((&linear).into());
    stats.tier_executed = Tier::Performance;
    stats.route = RouteRecord {
        entry_point: ENTRY_MF_COUPLED,
        driver_id: run.driver,
        routing: None,
    };
    stats.attempts = run.attempts;
    stats.accepted_steps = run.accepted_steps;
    stats.rejected_steps = run.rejected_steps;
    stats.internal_steps = run.observed.internal_steps;
    stats.output_clipped_steps = run.observed.output_clipped_steps;
    stats.counters = (&counters).into();
    stats.driver_counters = (&driver_counters).into();
    stats.driver_work = DriverWork::MatrixFree {
        state_reuses: run.state_reuses,
        gcrodr_policy: run.gcrodr_policy,
        krylov_workspace: run.krylov_workspace,
        start_policy: run.start_policy,
        recycle_scope: run.recycle_scope,
        start_telemetry: run.start_telemetry.as_ref().map(|t| KrylovStartRecord {
            zero_starts: t.zero_starts,
            previous_stage_starts: t.previous_stage_starts,
            previous_step_starts: t.previous_step_starts,
            solver_carried_starts: t.solver_carried_starts,
            cross_system_basis_starts: t.cross_system_basis_starts,
        }),
    };
    stats.finite_difference = fd;
    stats.callbacks = guard.callback_work();
    stats.stop = stop;
    stats.driver_message = run.observed.message;
    Ok(Solution {
        t,
        y,
        stats,
        status,
        events: Vec::new(),
        splices: Vec::new(),
        extension: None,
    })
}
