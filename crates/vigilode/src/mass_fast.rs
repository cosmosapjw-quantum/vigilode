//! Mass-matrix problems on the protected fast client driver (referee loop
//! 2026-12-07, nodes RL-C2/RL-C3).
//!
//! [`crate::Rodas5p::solve`] routes admitted constant-mass requests (explicit,
//! banded, banded sparse-JVP, or finite-difference Jacobian, scalar `atol`,
//! no events, no declared band on a dense Jacobian, and interior control
//! other than [`InteriorError::Enforce`]) to the fast client / client-dense
//! driver with [`rodas5p_integrators::stage_clients::MassDenseLuClient`],
//! which owns `W = M/(h gamma) - J`. Requests outside that scope (events,
//! `InteriorError::Enforce`, or general non-banded `SparseJvp` with mass)
//! stay on the sequential research driver (`rodas5p-sequential-dense-v2`).
//!
//! [`crate::VigilODE::solve_mass_fast`] remains the strict explicit entry
//! (also supporting [`Atol::Vector`] and reporting [`Tier::Performance`]) and
//! [`crate::VigilODE::solve_mass`] remains the typed-fallback entry returning
//! any [`MassFastRefusal`] alongside the protected solution.
//!
//! Scope of the fast route: a mass matrix, a dense or finite-difference
//! Jacobian (any declaration that lowers to an explicit matrix), no events,
//! and with dense output an interior control of
//! [`InteriorError::WFilteredEnforce`] or [`InteriorError::Off`]. The states
//! agree with the sequential route to the tolerance, not bit for bit: the
//! two drivers order their floating-point operations differently and their
//! controllers see errors that differ in rounding.

use std::sync::Arc;

use rodas5p_core::WorkCounters;
use rodas5p_integrators::{
    AdaptiveFailureKind, AdaptiveStepConfig, DriverPartial, DriverStopReason, FastInteriorControl,
    OutputSchedule, integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_client_observed_with_atol, stage_clients::MassDenseLuClient,
};

/// Re-exported Candidate A arithmetic safety types for [`MassDenseLuClient`].
pub use rodas5p_integrators::stage_clients::{
    MassArithmeticDefect, MassArithmeticDefectKind, MassSafetyMode,
};

/// Re-exported Candidate B opt-in pre-assembly row-scaling types.
pub use crate::mass_scaling::{MassScaleError, RowScalePlan, RowScaledMassWorkspace};

use crate::{
    error::SolveError,
    fd::Guard,
    options::{Atol, InteriorError, Options, Tier},
    problem::Problem,
    records::LuRecord,
    solution::{DriverWork, Extension, FailureReason, RouteRecord, Solution, Status, StopRecord},
};

/// Entry point recorded for an endpoint run.
pub const ENTRY_MASS_FAST_ENDPOINT: &str = "integrate_rodas5p_fast_client_observed_with_atol";
/// Entry point recorded for a dense run without interior control.
pub const ENTRY_MASS_FAST_DENSE: &str = "integrate_rodas5p_fast_client_dense_observed";
/// Entry point recorded for a dense run with the W-filtered interior control.
pub const ENTRY_MASS_FAST_DENSE_INTERIOR: &str =
    "integrate_rodas5p_fast_client_dense_observed_with_interior";

/// Why the fast mass route does not take a request. Every reason is decided
/// before any callback of the problem runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MassFastRefusal {
    /// The problem has no mass matrix: the default route is already the
    /// fast driver.
    NoMassMatrix,
    /// The Jacobian declaration lowers to products only (a JVP or a
    /// non-banded sparse pattern); the dense mass client needs a matrix.
    NeedsExplicitJacobian,
    /// The problem declares events; they are located by the protected route.
    Events,
    /// Dense output under [`InteriorError::Enforce`] is the sequential
    /// driver's control.
    InteriorEnforce,
}

impl std::fmt::Display for MassFastRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl MassFastRefusal {
    /// A stable identifier for run records and messages.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoMassMatrix => "no-mass-matrix",
            Self::NeedsExplicitJacobian => "needs-explicit-jacobian",
            Self::Events => "events",
            Self::InteriorEnforce => "interior-enforce",
        }
    }
}

/// The structural admission of the fast mass route, without any callback.
pub(crate) fn admit(problem: &Problem, opts: &Options) -> Result<(), MassFastRefusal> {
    use crate::problem::Jacobian;
    if problem.mass.is_none() {
        return Err(MassFastRefusal::NoMassMatrix);
    }
    let explicit = match &problem.jacobian {
        Jacobian::Dense(_) | Jacobian::Banded { .. } | Jacobian::FiniteDifference => true,
        Jacobian::SparseJvp { pattern, .. } => pattern.is_banded(),
        Jacobian::Jvp(_) => false,
    };
    if !explicit {
        return Err(MassFastRefusal::NeedsExplicitJacobian);
    }
    if !problem.events.is_empty() {
        return Err(MassFastRefusal::Events);
    }
    if opts.dense_output && opts.interior_error == InteriorError::Enforce {
        return Err(MassFastRefusal::InteriorEnforce);
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> SolveError {
    SolveError::InvalidInput(message.into())
}

fn failure_reason(
    partial: Option<&DriverPartial>,
    attempts: usize,
    adaptive: &AdaptiveStepConfig,
) -> FailureReason {
    let min_step = adaptive.min_step;
    let budget = FailureReason::MaxStepsReached {
        max_steps: adaptive.max_attempts,
    };
    match partial {
        Some(partial) if partial.reason == DriverStopReason::AttemptBudget => budget,
        Some(partial) => match partial.last_failure {
            Some(AdaptiveFailureKind::LinearSolve) => FailureReason::LinearSolveFailed { min_step },
            Some(AdaptiveFailureKind::NonFinite) => FailureReason::NonFinite { min_step },
            Some(AdaptiveFailureKind::NonlinearSolve) => {
                FailureReason::NonlinearSolveFailed { min_step }
            }
            Some(AdaptiveFailureKind::LocalError) | None => {
                FailureReason::StepSizeTooSmall { min_step }
            }
        },
        None if attempts >= adaptive.max_attempts => budget,
        None => FailureReason::StepSizeTooSmall { min_step },
    }
}

/// The fast mass route. See the module documentation; a request outside the
/// scope is [`SolveError::InvalidInput`] naming the [`MassFastRefusal`].
pub(crate) fn solve_mass_fast(
    problem: &Problem,
    t_span: (f64, f64),
    y0: &[f64],
    opts: &Options,
) -> Result<Solution, SolveError> {
    admit(problem, opts).map_err(|refusal| {
        invalid(format!(
            "the fast mass route does not take this request: {}",
            refusal.as_str()
        ))
    })?;
    let n = problem.dimension;
    if n == 0 || y0.len() != n || !y0.iter().all(|v| v.is_finite()) {
        return Err(invalid(
            "the initial state must be finite with one entry per component",
        ));
    }
    if !(t_span.0.is_finite() && t_span.1.is_finite()) || t_span.1 < t_span.0 {
        return Err(invalid("the time span must be finite and ordered"));
    }
    let component_atol = match &opts.atol {
        Atol::Scalar(value) => vec![*value; n],
        Atol::Vector(values) => {
            if values.len() != n {
                return Err(invalid(
                    "the absolute tolerance vector needs one entry per component",
                ));
            }
            values.clone()
        }
    };
    let adaptive = AdaptiveStepConfig {
        rtol: opts.rtol,
        atol: component_atol.iter().copied().fold(0.0, f64::max),
        initial_step: opts.h0,
        max_attempts: opts.max_steps,
        ..AdaptiveStepConfig::default()
    };
    adaptive
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    let mass = problem
        .mass
        .as_deref()
        .expect("admitted with a mass matrix");
    let client = MassDenseLuClient::new(n, mass).map_err(|error| invalid(error.to_string()))?;

    // The driver-level problem keeps no mass: the client owns M.
    let stripped = Problem {
        mass: None,
        ..problem.clone()
    };
    let guard = Arc::new(Guard::default());
    let ode = crate::solve::lowered_driver_problem(&stripped, &guard)?;
    if !ode.has_explicit_jacobian() {
        return Err(invalid(
            "the fast mass route does not take this request: needs-explicit-jacobian",
        ));
    }
    let driver_error = |error: rodas5p_core::CoreError| match guard.fatal() {
        Some(fatal) => SolveError::Driver(format!(
            "{error}; first fatal {:?} callback error at t = {:e}: {}",
            fatal.callback, fatal.t, fatal.message
        )),
        None => SolveError::Driver(error.to_string()),
    };

    let (entry_point, fast, partial, segments, driver_work) = if opts.dense_output {
        let (entry_point, result) = match opts.interior_error {
            InteriorError::Off => (
                ENTRY_MASS_FAST_DENSE,
                integrate_rodas5p_fast_client_dense_observed(
                    &ode,
                    Box::new(client),
                    t_span,
                    y0,
                    &adaptive,
                    &component_atol,
                ),
            ),
            InteriorError::WFilteredEnforce => (
                ENTRY_MASS_FAST_DENSE_INTERIOR,
                integrate_rodas5p_fast_client_dense_observed_with_interior(
                    &ode,
                    Box::new(client),
                    t_span,
                    y0,
                    &adaptive,
                    &component_atol,
                    FastInteriorControl::WFilteredEnforce,
                ),
            ),
            InteriorError::Enforce => unreachable!("refused by the admission"),
        };
        let result = result.map_err(driver_error)?;
        let work = DriverWork::FastDense {
            banded: false,
            jacobian_reuses: result.fast.jacobian_reuses,
            lu: LuRecord::Client,
            band_work: None,
            interior: (&result.interior).into(),
            segments: result.segments.len(),
        };
        (
            entry_point,
            result.fast,
            result.partial,
            Some(Extension::Fast(result.segments)),
            work,
        )
    } else {
        let mut times = vec![t_span.0];
        if t_span.1 > t_span.0 {
            times.push(t_span.1);
        }
        let schedule = OutputSchedule::new(times).map_err(|error| invalid(error.to_string()))?;
        let (fast, partial, _client) = integrate_rodas5p_fast_client_observed_with_atol(
            &ode,
            Box::new(client),
            t_span,
            y0,
            &adaptive,
            &schedule,
            &component_atol,
        )
        .map_err(driver_error)?;
        let work = DriverWork::Dense {
            jacobian_reuses: fast.jacobian_reuses,
            lu: LuRecord::Client,
        };
        (ENTRY_MASS_FAST_ENDPOINT, fast, partial, None, work)
    };

    let fd = guard.fd_work();
    let driver_counters = fast.observed.counters;
    let mut counters: WorkCounters = driver_counters;
    counters.rhs_calls += fd.rhs_calls;
    counters.rhs_evaluations += fd.rhs_calls;
    counters.jvp_vectors += guard.compressed_jvp_vectors();

    let status = match (guard.fatal(), guard.ceiling_hit()) {
        (Some(fatal), _) => Status::Failed(FailureReason::CallbackFailed {
            callback: fatal.callback,
            t: fatal.t,
            message: fatal.message,
        }),
        (None, Some((ceiling, charged))) => {
            Status::Failed(FailureReason::WorkCeilingReached { ceiling, charged })
        }
        (None, None) if fast.observed.success => Status::Success,
        (None, None) => Status::Failed(failure_reason(partial.as_ref(), fast.attempts, &adaptive)),
    };
    let stop = partial.as_ref().map(|partial| StopRecord {
        t: partial.t,
        reason: (&partial.reason).into(),
        last_failure: partial.last_failure.as_ref().map(Into::into),
    });
    let (t, y) = match &segments {
        Some(Extension::Fast(segs)) => (
            segs.times().to_vec(),
            (0..=segs.len()).map(|k| segs.state(k).to_vec()).collect(),
        ),
        _ => {
            let (mut t, mut y) = (fast.observed.t, fast.observed.y);
            if let Some(partial) = partial
                && t.last().is_none_or(|&last| last < partial.t)
            {
                t.push(partial.t);
                y.push(partial.y);
            }
            (t, y)
        }
    };
    // The record of the problem as the caller declared it (mass included in
    // nothing: `Stats` has no mass field; the route names the client driver).
    let mut stats = crate::Rodas5p::empty_stats(&stripped, opts, t_span.0, y0);
    stats.t_span = t_span;
    stats.tier_executed = Tier::Performance;
    stats.route = RouteRecord {
        entry_point,
        driver_id: fast.driver,
        routing: None,
    };
    stats.attempts = fast.attempts;
    stats.accepted_steps = fast.accepted_steps;
    stats.rejected_steps = fast.rejected_steps;
    stats.internal_steps = fast.observed.internal_steps;
    stats.output_clipped_steps = fast.observed.output_clipped_steps;
    stats.counters = (&counters).into();
    stats.driver_counters = (&driver_counters).into();
    stats.driver_work = driver_work;
    stats.finite_difference = fd;
    stats.callbacks = guard.callback_work();
    stats.stop = stop;
    stats.driver_message = fast.observed.message;
    Ok(Solution {
        t,
        y,
        stats,
        status,
        events: Vec::new(),
        splices: Vec::new(),
        extension: segments,
    })
}

/// The mass frontend: the fast route when [`admit`] takes the request, the
/// protected route ([`crate::Rodas5p::solve`]) otherwise. The second value is
/// the refusal that sent the request to the protected route, if any.
pub(crate) fn solve_mass(
    problem: &Problem,
    t_span: (f64, f64),
    y0: &[f64],
    opts: &Options,
) -> Result<(Solution, Option<MassFastRefusal>), SolveError> {
    match admit(problem, opts) {
        Ok(()) => solve_mass_fast(problem, t_span, y0, opts).map(|solution| (solution, None)),
        Err(refusal) => crate::Rodas5p::solve(problem, t_span, y0, opts)
            .map(|solution| (solution, Some(refusal))),
    }
}
