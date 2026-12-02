//! Dual-Track G3 causal composite fastlane (`SharedPhi` + `CurrentW` RODAS5P).
//!
//! Strictly opt-in and JVP-only (`explicit_jacobian == 0`, `newton == 0`).
//! Default solver paths are completely untouched.

use rodas5p_core::{
    CoreError, CoreResult, InitialGuess, LinearMethod, PreconditionerKind, WorkCounters,
    error_scale, wrms,
};
use rodas5p_krylov::ResidualAccounting;
use serde::Serialize;

use crate::adaptive_exponential::phi_error_proxy;
use crate::output::OutputCollector;
use crate::{
    AdaptiveControllerState, AdaptiveStepConfig, EarlyFlowDefectTelemetryMode,
    FusedOrthogonalization, FusedPhiKrylovConfig, G3CurrentWConfig, G3CurrentWStats,
    MfStageSolvePolicy, ObservedIntegrationResult, OdeProblem, OutputSchedule, ParallelExecution,
    PhysicalKrylovConfig, PhysicalKrylovStatistics, Rodas5pMfFastWorkspace, RoutingOptions,
    StagePreconditioner, StagePreconditionerWork, adaptive_next_step_after_attempt,
    exponential::pexprb54s4_fused_step_charged,
};

/// Configuration for the Dual-Track G3 causal composite fastlane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct G3CompositeConfig {
    pub current_w: G3CurrentWConfig,
    pub physical_krylov: Option<PhysicalKrylovConfig>,
    pub min_shared_phi_dimension: usize,
    pub max_phi_substeps_before_switch: usize,
    pub max_phi_jvps_before_switch: u64,
    pub max_consecutive_phi_rejections: usize,
    pub phi_krylov: FusedPhiKrylovConfig,
}

impl Default for G3CompositeConfig {
    fn default() -> Self {
        Self {
            current_w: G3CurrentWConfig::default(),
            physical_krylov: None,
            min_shared_phi_dimension: 128,
            max_phi_substeps_before_switch: 6,
            max_phi_jvps_before_switch: 96,
            max_consecutive_phi_rejections: 2,
            phi_krylov: FusedPhiKrylovConfig::default(),
        }
    }
}

impl G3CompositeConfig {
    /// Default composite configuration with `phi_krylov` tolerances calibrated
    /// to an adaptive `rtol`.
    pub fn for_rtol(rtol: f64) -> Self {
        Self {
            phi_krylov: FusedPhiKrylovConfig {
                minimum_dimension: 2,
                maximum_dimension: 24,
                dimension_increment: 2,
                relative_tolerance: (0.03 * rtol).max(1.0e-12),
                absolute_tolerance: (3.0e-4 * rtol).max(1.0e-14),
                orthogonalization: FusedOrthogonalization::FullMgs,
                maximum_substeps: 16,
            },
            ..Self::default()
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        self.current_w.validate()?;
        if self.max_consecutive_phi_rejections == 0 {
            return Err(CoreError::InvalidInput(
                "G3 composite max_consecutive_phi_rejections must be positive".into(),
            ));
        }
        if self
            .physical_krylov
            .is_some_and(|cfg| cfg.restart_cap == Some(0))
        {
            return Err(CoreError::InvalidInput(
                "G3 composite physical_krylov restart_cap must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Execution diagnostics for [`integrate_g3_composite_fastlane_observed`].
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct G3CompositeDiagnostics {
    pub initial_phase: &'static str,
    pub phase_switches: u64,
    pub phi_steps_accepted: u64,
    pub phi_steps_rejected: u64,
    pub phi_rollback_jvps: u64,
    pub rodas_steps_accepted: u64,
    pub rodas_steps_rejected: u64,
    pub depth_median: usize,
    pub depth_p95: usize,
    pub fallback_fraction: f64,
    pub pc_work: StagePreconditionerWork,
    pub physical_stats: PhysicalKrylovStatistics,
    pub workspace_bytes: usize,
}

/// Result returned by [`integrate_g3_composite_fastlane_observed`].
#[derive(Clone, Debug)]
pub struct G3CompositeResult {
    pub observed: ObservedIntegrationResult,
    pub diagnostics: G3CompositeDiagnostics,
    pub current_w_stats: G3CurrentWStats,
}

fn step_weighted_depth_percentiles(phi_steps: u64, rodas_steps: u64) -> (usize, usize) {
    let total = phi_steps.saturating_add(rodas_steps);
    if total == 0 {
        return (0, 0);
    }
    let idx_50 = (total - 1) / 2;
    let idx_95 = ((0.95 * total as f64).ceil() as u64)
        .saturating_sub(1)
        .min(total - 1);
    let depth_at = |idx: u64| if idx < phi_steps { 3 } else { 8 };
    (depth_at(idx_50), depth_at(idx_95))
}

fn configure_current_w_workspace(
    problem: &OdeProblem,
    config: &G3CompositeConfig,
    preconditioner: Option<Box<dyn StagePreconditioner>>,
) -> CoreResult<Rodas5pMfFastWorkspace> {
    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;

    let mut ws = Rodas5pMfFastWorkspace::new(problem, &lin)?;
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_g3_current_w(Some(config.current_w))?;
    if let Some(pc) = preconditioner {
        ws.set_stage_preconditioner(Some(pc))?;
        let phys = config.physical_krylov.unwrap_or(PhysicalKrylovConfig {
            exact_exit: true,
            restart_cap: Some(40),
        });
        ws.set_physical_krylov(Some(phys))?;
    }
    Ok(ws)
}

/// Integrate `problem` over `t_span` using the Dual-Track G3 causal composite
/// fastlane (`SharedPhi` + `CurrentW` RODAS5P).
///
/// Strictly JVP-only (`explicit_jacobian == 0`, `newton == 0`) and opt-in.
pub fn integrate_g3_composite_fastlane_observed(
    problem: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    adaptive: &AdaptiveStepConfig,
    output: &OutputSchedule,
    config: &G3CompositeConfig,
    preconditioner: Option<Box<dyn StagePreconditioner>>,
) -> CoreResult<G3CompositeResult> {
    adaptive.validate()?;
    config.validate()?;
    output.validate_span(t_span.0, t_span.1)?;
    if y0.len() != problem.dimension || t_span.1 < t_span.0 {
        return Err(CoreError::Dimension(
            "G3 composite fastlane shape/span mismatch".into(),
        ));
    }
    if !y0.iter().all(|v| v.is_finite()) {
        return Err(CoreError::NonFinite(
            "G3 composite fastlane initial state contains NaN/Inf".into(),
        ));
    }
    if !problem.supports_matrix_free_jvp() {
        return Err(CoreError::InvalidInput(
            "G3 composite fastlane is strictly JVP-only and requires a user JVP".into(),
        ));
    }
    if problem.mass_matrix.is_some() {
        return Err(CoreError::InvalidInput(
            "G3 composite fastlane supports identity mass matrix only".into(),
        ));
    }
    if let Some(pc) = preconditioner.as_ref()
        && pc.dimension() != problem.dimension
    {
        return Err(CoreError::Dimension(
            "stage preconditioner dimension differs from problem dimension".into(),
        ));
    }

    if preconditioner.is_some()
        || !problem.autonomous
        || problem.dimension < config.min_shared_phi_dimension
    {
        let mut ws = configure_current_w_workspace(problem, config, preconditioner)?;
        let res = ws.integrate_observed(problem, t_span, y0, adaptive, output)?;
        let rodas_accepted = res.accepted_steps as u64;
        let rodas_rejected = res.rejected_steps as u64;
        let (depth_median, depth_p95) = step_weighted_depth_percentiles(0, rodas_accepted);
        let workspace_bytes = ws.krylov_workspace_bytes().total() + ws.current_w_projection_bytes();
        return Ok(G3CompositeResult {
            observed: res.observed,
            diagnostics: G3CompositeDiagnostics {
                initial_phase: "current_w_rodas5p",
                phase_switches: 0,
                phi_steps_accepted: 0,
                phi_steps_rejected: 0,
                phi_rollback_jvps: 0,
                rodas_steps_accepted: rodas_accepted,
                rodas_steps_rejected: rodas_rejected,
                depth_median,
                depth_p95,
                fallback_fraction: 0.0,
                pc_work: ws.stage_preconditioner_work(),
                physical_stats: ws.physical_krylov_statistics(),
                workspace_bytes,
            },
            current_w_stats: ws.g3_current_w_statistics(),
        });
    }

    // Autonomous unpreconditioned large-n regime: start in SharedPhi (d = 3)
    // and switch causally to CurrentW RODAS5P (d = 8) on stiffness/rejection triggers.
    let (mut t, tf) = t_span;
    let mut y = y0.to_vec();
    let mut h = adaptive.initial_step.min(crate::output::step_to(t, tf)?);
    let mut collector =
        OutputCollector::new(output, t_span, y0)?.with_max_step(adaptive.step_cap());
    let mut controller = AdaptiveControllerState::default();
    let mut counters = WorkCounters::default();
    let execution = ParallelExecution::sequential();

    let mut phi_cfg = config.phi_krylov;
    phi_cfg.maximum_dimension = phi_cfg
        .maximum_dimension
        .max((problem.dimension + 6).clamp(12, 48))
        .max(phi_cfg.minimum_dimension);

    let mut used_attempts: usize = 0;
    let mut phi_steps_accepted: u64 = 0;
    let mut phi_steps_rejected: u64 = 0;
    let mut phi_rollback_jvps: u64 = 0;
    let mut consecutive_phi_rejections: usize = 0;
    let mut switch_to_rodas = false;

    while t < tf && used_attempts < adaptive.max_attempts {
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
        used_attempts += 1;

        let mut trial_work = WorkCounters::default();
        let trial = pexprb54s4_fused_step_charged(
            problem,
            t,
            &y,
            trial_h,
            phi_cfg,
            &execution,
            EarlyFlowDefectTelemetryMode::Disabled,
            None,
            &mut trial_work,
        );

        let report = match trial {
            Ok(report) => report,
            Err(CoreError::NonFinite(_) | CoreError::LinearSolve(_)) => {
                counters.accumulate(trial_work);
                phi_rollback_jvps += trial_work.jvp_calls;
                phi_steps_rejected += 1;
                counters.rejected_steps += 1;
                switch_to_rodas = true;
                break;
            }
            Err(error) => return Err(error),
        };

        counters.accumulate(report.work);
        let error_vector = report.error_estimate.as_ref().ok_or_else(|| {
            CoreError::InvalidInput("pexprb54s4 fused step omitted embedded error".into())
        })?;
        let scale = error_scale(&y, &report.y_new, &[adaptive.atol], adaptive.rtol)?;
        let time_error = wrms(error_vector, &scale)?;
        let phi_error = phi_error_proxy(&report.fused_phi_reports, trial_h, &scale);
        let total_error = time_error.max(phi_error);
        let substeps: usize = report
            .fused_phi_reports
            .iter()
            .map(|entry| entry.substeps)
            .sum();
        let trial_jvps = report.work.jvp_calls;
        let candidate_finite = report.y_new.iter().all(|value| value.is_finite());
        let accepted = total_error.is_finite() && total_error <= 1.0 && candidate_finite;

        if accepted {
            t += trial_h;
            y = report.y_new;
            collector.accept(t, &y, clipped)?;
            phi_steps_accepted += 1;
            counters.accepted_steps += 1;
            consecutive_phi_rejections = 0;
            if (substeps > config.max_phi_substeps_before_switch
                || trial_jvps > config.max_phi_jvps_before_switch)
                && t < tf
            {
                switch_to_rodas = true;
                break;
            }
            if t < tf {
                h = adaptive_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    trial_h,
                    total_error,
                    5,
                    true,
                    clipped,
                )?;
            }
        } else {
            phi_rollback_jvps += report.work.jvp_calls;
            phi_steps_rejected += 1;
            counters.rejected_steps += 1;
            consecutive_phi_rejections += 1;
            if consecutive_phi_rejections >= config.max_consecutive_phi_rejections
                || substeps > config.max_phi_substeps_before_switch
                || trial_jvps > config.max_phi_jvps_before_switch
            {
                switch_to_rodas = true;
                break;
            }
            if t < tf {
                h = adaptive_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    trial_h,
                    total_error,
                    5,
                    false,
                    clipped,
                )?;
            }
        }
    }

    if switch_to_rodas && t < tf && used_attempts < adaptive.max_attempts {
        let next_idx = collector.frg_output_cursor();
        let orig_times = output.times();
        let mut rem_times = Vec::with_capacity(orig_times.len().saturating_sub(next_idx) + 1);
        rem_times.push(t);
        rem_times.extend_from_slice(&orig_times[next_idx..]);
        let rem_schedule = OutputSchedule::new(rem_times)?;

        let (mut times, mut states, mut clipped_steps) = collector.finish_partial();
        let mut ws = configure_current_w_workspace(problem, config, None)?;
        let mut rodas_adaptive = adaptive.clone();
        rodas_adaptive.initial_step = h.clamp(adaptive.min_step, adaptive.max_step);
        rodas_adaptive.max_attempts = adaptive.max_attempts - used_attempts;

        let rodas_res =
            ws.integrate_observed(problem, (t, tf), &y, &rodas_adaptive, &rem_schedule)?;
        let rodas_accepted = rodas_res.accepted_steps as u64;
        let rodas_rejected = rodas_res.rejected_steps as u64;
        counters.accumulate(rodas_res.observed.counters);
        times.extend(rodas_res.observed.t.iter().skip(1).copied());
        states.extend(rodas_res.observed.y.iter().skip(1).cloned());
        clipped_steps += rodas_res.observed.output_clipped_steps;

        let total_accepted = phi_steps_accepted + rodas_accepted;
        let (depth_median, depth_p95) =
            step_weighted_depth_percentiles(phi_steps_accepted, rodas_accepted);
        let fallback_fraction = if total_accepted > 0 {
            rodas_accepted as f64 / total_accepted as f64
        } else {
            1.0
        };
        let workspace_bytes = ws.krylov_workspace_bytes().total() + ws.current_w_projection_bytes();

        return Ok(G3CompositeResult {
            observed: ObservedIntegrationResult {
                t: times,
                y: states,
                success: rodas_res.observed.success,
                message: rodas_res.observed.message,
                counters,
                internal_steps: total_accepted as usize,
                output_clipped_steps: clipped_steps,
            },
            diagnostics: G3CompositeDiagnostics {
                initial_phase: "shared_phi",
                phase_switches: 1,
                phi_steps_accepted,
                phi_steps_rejected,
                phi_rollback_jvps,
                rodas_steps_accepted: rodas_accepted,
                rodas_steps_rejected: rodas_rejected,
                depth_median,
                depth_p95,
                fallback_fraction,
                pc_work: ws.stage_preconditioner_work(),
                physical_stats: ws.physical_krylov_statistics(),
                workspace_bytes,
            },
            current_w_stats: ws.g3_current_w_statistics(),
        });
    }

    let success = t >= tf;
    let (times, states, clipped_steps) = if success {
        collector.finish()?
    } else {
        collector.finish_partial()
    };
    let (depth_median, depth_p95) = step_weighted_depth_percentiles(phi_steps_accepted, 0);
    Ok(G3CompositeResult {
        observed: ObservedIntegrationResult {
            t: times,
            y: states,
            success,
            message: if success {
                "success".into()
            } else {
                "maximum attempts or minimum step reached".into()
            },
            counters,
            internal_steps: phi_steps_accepted as usize,
            output_clipped_steps: clipped_steps,
        },
        diagnostics: G3CompositeDiagnostics {
            initial_phase: "shared_phi",
            phase_switches: 0,
            phi_steps_accepted,
            phi_steps_rejected,
            phi_rollback_jvps,
            rodas_steps_accepted: 0,
            rodas_steps_rejected: 0,
            depth_median,
            depth_p95,
            fallback_fraction: 0.0,
            pc_work: StagePreconditionerWork::default(),
            physical_stats: PhysicalKrylovStatistics::default(),
            workspace_bytes: 0,
        },
        current_w_stats: G3CurrentWStats::default(),
    })
}
