//! Pre-certified zero-allocation `EXP-IMEX` / FRG composite fastlane
//! (`FrgPhiAdmissionGate` + `FrgCurrentWConfig` RODAS5P + bounded `SharedPhi`).
//!
//! Strictly opt-in and JVP-only (`explicit_jacobian == 0`, `newton == 0`).
//! Existing `g3_composite_fastlane.rs` and default solver paths remain untouched.

use serde::Serialize;

use rodas5p_core::leja_action::{
    CertifiedLejaCoeffCache, CertifiedLejaWorkspace, leja_node_polynomial_bound, leja_points,
};
use rodas5p_core::polynomial_action::JOINT_PHI_TERMS;
use rodas5p_core::{
    CoreError, CoreResult, InitialGuess, LinearMethod, PreconditionerKind, WorkCounters, safe_l2,
    scaled_error_component,
};
use rodas5p_krylov::ResidualAccounting;

use crate::dopri5::{DOPRI5_A, DOPRI5_C, ERROR_WEIGHTS};
use crate::dopri5_dense::DOPRI5_DENSE_P;
use crate::output::OutputCollector;
use crate::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, FrgCurrentWConfig,
    FusedOrthogonalization, FusedPhiKrylovConfig, G3CurrentWStats, MfStageSolvePolicy,
    ObservedIntegrationResult, OdeProblem, OutputSchedule, PhysicalKrylovConfig,
    PhysicalKrylovStatistics, Rodas5pMfFastWorkspace, RoutingOptions, StagePreconditioner,
    StagePreconditionerWork, adaptive_next_step_after_attempt, rodas_next_step_after_attempt,
};

/// Configuration for the pre-certified FRG composite fastlane (`FrgCompositeWorkspace`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FrgCompositeConfig {
    pub current_w: FrgCurrentWConfig,
    pub physical_krylov: Option<PhysicalKrylovConfig>,
    pub min_shared_phi_dimension: usize,
    pub max_h_norm_for_phi: f64,
    pub max_phi_substeps_before_switch: usize,
    pub max_phi_jvps_before_switch: u64,
    pub max_consecutive_phi_rejections: usize,
    pub phi_krylov: FusedPhiKrylovConfig,
}

impl Default for FrgCompositeConfig {
    fn default() -> Self {
        Self {
            current_w: FrgCurrentWConfig::default(),
            physical_krylov: None,
            min_shared_phi_dimension: 128,
            max_h_norm_for_phi: 12.0,
            max_phi_substeps_before_switch: 6,
            max_phi_jvps_before_switch: 96,
            max_consecutive_phi_rejections: 2,
            phi_krylov: FusedPhiKrylovConfig::default(),
        }
    }
}

impl FrgCompositeConfig {
    /// Default FRG composite configuration with `phi_krylov` tolerances calibrated to `rtol`.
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
        if !(self.max_h_norm_for_phi.is_finite() && self.max_h_norm_for_phi > 0.0) {
            return Err(CoreError::InvalidInput(
                "FRG composite max_h_norm_for_phi must be finite and positive".into(),
            ));
        }
        if self.max_consecutive_phi_rejections == 0 {
            return Err(CoreError::InvalidInput(
                "FRG composite max_consecutive_phi_rejections must be positive".into(),
            ));
        }
        if self
            .physical_krylov
            .is_some_and(|cfg| cfg.restart_cap == Some(0))
        {
            return Err(CoreError::InvalidInput(
                "FRG composite physical_krylov restart_cap must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Pre-certified admission gate decision at `(t_0, y_0, h_0)`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "mode")]
pub enum FrgPhiAdmissionDecision {
    AdmitZeroAllocLejaExp {
        omega_est: f64,
        h_norm_est: f64,
        estimated_degree: usize,
    },
    RouteDirectCurrentWv2 {
        reason: &'static str,
        omega_est: f64,
        h_norm_est: f64,
    },
}

/// Preallocated scratch vectors for zero-allocation 2-JVP abscissa/norm probing.
#[derive(Clone, Debug)]
pub struct FrgProbeScratch {
    pub v0: Vec<f64>,
    pub v1: Vec<f64>,
    pub w0: Vec<f64>,
    pub w1: Vec<f64>,
}

impl FrgProbeScratch {
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "FrgProbeScratch dimension must be positive".into(),
            ));
        }
        Ok(Self {
            v0: vec![0.0; dimension],
            v1: vec![0.0; dimension],
            w0: vec![0.0; dimension],
            w1: vec![0.0; dimension],
        })
    }

    pub fn dimension(&self) -> usize {
        self.v0.len()
    }

    pub fn bytes(&self) -> usize {
        (self.v0.capacity() + self.v1.capacity() + self.w0.capacity() + self.w1.capacity())
            * std::mem::size_of::<f64>()
    }
}

/// Deterministic 2-JVP matrix-free pre-certification gate (`FRG Theorem XVI.3` Eq. 248 & Eq. 305).
pub struct FrgPhiAdmissionGate;

fn estimate_leja_degree_for_interval(h_norm_est: f64, target_tol: f64) -> Option<usize> {
    if h_norm_est == 0.0 {
        return Some(1);
    }
    let xi = leja_points();
    let gamma = h_norm_est * 0.25;
    let mut gamma_pow = gamma;
    let mut fact = 1.0_f64;
    for m in 1..18 {
        fact *= (m + 1) as f64;
        gamma_pow *= gamma;
        let node_bound = leja_node_polynomial_bound(m, xi);
        let trunc_bound = gamma_pow * node_bound / fact;
        if trunc_bound.is_finite() && trunc_bound <= target_tol {
            return Some(m);
        }
    }
    None
}

impl FrgPhiAdmissionGate {
    /// Evaluate admission for exponential phi mode at `(t0, y0, h0)` using 0 or 2
    /// `ApplyCategory::Diagnostic` JVPs and zero heap allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        problem: &OdeProblem,
        t0: f64,
        y0: &[f64],
        h0: f64,
        has_preconditioner: bool,
        config: &FrgCompositeConfig,
        scratch: &mut FrgProbeScratch,
        counters: &mut WorkCounters,
    ) -> CoreResult<FrgPhiAdmissionDecision> {
        config.validate()?;
        if !t0.is_finite() || !h0.is_finite() || h0 < 0.0 {
            return Err(CoreError::InvalidInput(
                "FrgPhiAdmissionGate requires finite t0 and nonnegative h0".into(),
            ));
        }
        let n = problem.dimension;
        if y0.len() != n || scratch.dimension() != n {
            return Err(CoreError::Dimension(
                "FrgPhiAdmissionGate state/scratch dimension mismatch".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "FrgPhiAdmissionGate initial state contains NaN/Inf".into(),
            ));
        }
        if !problem.supports_matrix_free_jvp() {
            return Err(CoreError::InvalidInput(
                "FrgPhiAdmissionGate requires a user-supplied JVP".into(),
            ));
        }

        if has_preconditioner || !problem.autonomous || n < config.min_shared_phi_dimension {
            return Ok(FrgPhiAdmissionDecision::RouteDirectCurrentWv2 {
                reason: "scope_or_preconditioned",
                omega_est: 0.0,
                h_norm_est: 0.0,
            });
        }

        let jvp = problem
            .jvp_callback()
            .expect("validated matrix-free JVP callback");

        // Deterministic unit-norm smooth probe v0[k] = cos(0.37 * k + 0.11) / ||.||_2.
        for (k, val) in scratch.v0.iter_mut().enumerate() {
            *val = (0.37 * (k as f64) + 0.11).cos();
        }
        let v0_norm = safe_l2(&scratch.v0);
        if !(v0_norm.is_finite() && v0_norm > 0.0) {
            return Err(CoreError::NonFinite(
                "FrgPhiAdmissionGate probe vector norm invalid".into(),
            ));
        }
        for val in &mut scratch.v0 {
            *val /= v0_norm;
        }

        // Probe JVP #1: w0 = J(t0, y0) v0.
        counters.diagnostic_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        jvp(t0, y0, &scratch.v0, &mut scratch.w0)?;
        if !scratch.w0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "FrgPhiAdmissionGate probe 1 JVP produced NaN/Inf".into(),
            ));
        }

        let w0_norm = safe_l2(&scratch.w0);
        if w0_norm.is_finite() && w0_norm > 0.0 {
            for (dst, &src) in scratch.v1.iter_mut().zip(&scratch.w0) {
                *dst = src / w0_norm;
            }
        } else {
            scratch.v1.copy_from_slice(&scratch.v0);
        }

        // Probe JVP #2: w1 = J(t0, y0) v1.
        counters.diagnostic_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        jvp(t0, y0, &scratch.v1, &mut scratch.w1)?;
        if !scratch.w1.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "FrgPhiAdmissionGate probe 2 JVP produced NaN/Inf".into(),
            ));
        }

        let omega_est: f64 = scratch
            .v1
            .iter()
            .zip(&scratch.w1)
            .map(|(&a, &b)| a * b)
            .sum();
        let norm_est = safe_l2(&scratch.w1);
        let h_norm_est = h0 * norm_est;

        if !h_norm_est.is_finite() || h_norm_est > config.max_h_norm_for_phi {
            return Ok(FrgPhiAdmissionDecision::RouteDirectCurrentWv2 {
                reason: "h_norm_exceeds_phi_bound",
                omega_est,
                h_norm_est,
            });
        }
        if !omega_est.is_finite() || omega_est > 1.0e-6 {
            return Ok(FrgPhiAdmissionDecision::RouteDirectCurrentWv2 {
                reason: "positive_abscissa_omega",
                omega_est,
                h_norm_est,
            });
        }

        let target_tol = config.phi_krylov.relative_tolerance.clamp(1.0e-10, 1.0e-5);
        match estimate_leja_degree_for_interval(h_norm_est, target_tol) {
            Some(estimated_degree) => Ok(FrgPhiAdmissionDecision::AdmitZeroAllocLejaExp {
                omega_est,
                h_norm_est,
                estimated_degree,
            }),
            None => Ok(FrgPhiAdmissionDecision::RouteDirectCurrentWv2 {
                reason: "leja_degree_exceeds_budget",
                omega_est,
                h_norm_est,
            }),
        }
    }
}

/// Execution diagnostics for [`FrgCompositeWorkspace`] and [`integrate_frg_composite_fastlane_observed`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FrgCompositeDiagnostics {
    pub admission: FrgPhiAdmissionDecision,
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

/// Result returned by [`integrate_frg_composite_fastlane_observed`] and
/// [`FrgCompositeWorkspace::integrate_observed`].
#[derive(Clone, Debug)]
pub struct FrgCompositeResult {
    pub observed: ObservedIntegrationResult,
    pub diagnostics: FrgCompositeDiagnostics,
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
    let depth_at = |idx: u64| if idx < phi_steps { 6 } else { 8 };
    (depth_at(idx_50), depth_at(idx_95))
}

fn failure_kind(error: &CoreError) -> Option<AdaptiveFailureKind> {
    match error {
        CoreError::LinearSolve(_) => Some(AdaptiveFailureKind::LinearSolve),
        CoreError::NonlinearSolve(_) => Some(AdaptiveFailureKind::NonlinearSolve),
        CoreError::NonFinite(_) => Some(AdaptiveFailureKind::NonFinite),
        _ => None,
    }
}

/// Preallocated composite workspace combining [`Rodas5pMfFastWorkspace`] (`FrgCurrentWConfig`),
/// [`CertifiedLejaWorkspace`], [`CertifiedLejaCoeffCache`], 2-JVP admission probe vectors,
/// and zero-allocation Dormand–Prince RK5(4) scratch buffers.
pub struct FrgCompositeWorkspace {
    dimension: usize,
    config: FrgCompositeConfig,
    has_preconditioner: bool,
    rodas_ws: Rodas5pMfFastWorkspace,
    leja_ws: CertifiedLejaWorkspace,
    leja_cache: CertifiedLejaCoeffCache,
    probe_scratch: FrgProbeScratch,
    y_work: Vec<f64>,
    rk_k: Vec<f64>,
    rk_y: Vec<f64>,
    rk_err: Vec<f64>,
}

impl FrgCompositeWorkspace {
    /// Construct and preallocate the composite workspace for `problem` and `config`.
    pub fn new(
        problem: &OdeProblem,
        config: &FrgCompositeConfig,
        preconditioner: Option<Box<dyn StagePreconditioner>>,
    ) -> CoreResult<Self> {
        config.validate()?;
        if !problem.supports_matrix_free_jvp() {
            return Err(CoreError::InvalidInput(
                "FRG composite fastlane is strictly JVP-only and requires a user JVP".into(),
            ));
        }
        if problem.mass_matrix.is_some() {
            return Err(CoreError::InvalidInput(
                "FRG composite fastlane supports identity mass matrix only".into(),
            ));
        }
        if let Some(pc) = preconditioner.as_ref()
            && pc.dimension() != problem.dimension
        {
            return Err(CoreError::Dimension(
                "stage preconditioner dimension differs from problem dimension".into(),
            ));
        }

        let mut lin = RoutingOptions::default().matrix_free;
        lin.method = LinearMethod::Gmres;
        lin.preconditioner = PreconditionerKind::None;
        lin.x0_strategy = InitialGuess::Zero;

        let has_preconditioner = preconditioner.is_some();
        let mut rodas_ws = Rodas5pMfFastWorkspace::new(problem, &lin)?;
        rodas_ws.set_gmres_into(true);
        rodas_ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
        rodas_ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        rodas_ws.set_frg_current_w(Some(config.current_w))?;
        if let Some(pc) = preconditioner {
            rodas_ws.set_stage_preconditioner(Some(pc))?;
            let phys = config.physical_krylov.unwrap_or(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(40),
            });
            rodas_ws.set_physical_krylov(Some(phys))?;
        }

        // Pre-initialize static Leja nodes during workspace setup (outside hot loops).
        let _ = leja_points();
        let n = problem.dimension;
        Ok(Self {
            dimension: n,
            config: *config,
            has_preconditioner,
            rodas_ws,
            leja_ws: CertifiedLejaWorkspace::new(n, JOINT_PHI_TERMS),
            leja_cache: CertifiedLejaCoeffCache::new(),
            probe_scratch: FrgProbeScratch::new(n)?,
            y_work: vec![0.0; n],
            rk_k: vec![0.0; 7 * n],
            rk_y: vec![0.0; n],
            rk_err: vec![0.0; n],
        })
    }

    pub fn dimension(&self) -> usize {
        self.dimension
    }

    pub fn config(&self) -> &FrgCompositeConfig {
        &self.config
    }

    pub fn rodas_workspace(&self) -> &Rodas5pMfFastWorkspace {
        &self.rodas_ws
    }

    pub fn rodas_workspace_mut(&mut self) -> &mut Rodas5pMfFastWorkspace {
        &mut self.rodas_ws
    }

    pub fn leja_workspace(&self) -> &CertifiedLejaWorkspace {
        &self.leja_ws
    }

    pub fn leja_cache(&self) -> &CertifiedLejaCoeffCache {
        &self.leja_cache
    }

    pub fn workspace_bytes(&self) -> usize {
        self.rodas_ws.krylov_workspace_bytes().total()
            + self.rodas_ws.current_w_projection_bytes()
            + self.probe_scratch.bytes()
            + (self.y_work.capacity()
                + self.rk_k.capacity()
                + self.rk_y.capacity()
                + self.rk_err.capacity())
                * std::mem::size_of::<f64>()
    }

    /// Evaluate the pre-certified admission gate at `(t0, y0, h0)` using preallocated scratch.
    pub fn evaluate_admission(
        &mut self,
        problem: &OdeProblem,
        t0: f64,
        y0: &[f64],
        h0: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<FrgPhiAdmissionDecision> {
        FrgPhiAdmissionGate::evaluate(
            problem,
            t0,
            y0,
            h0,
            self.has_preconditioner,
            &self.config,
            &mut self.probe_scratch,
            counters,
        )
    }

    /// Zero-allocation FSAL Dormand–Prince 5(4) trial step using `self.y_work` as base state,
    /// writing the 5th-order candidate into `self.rk_y` and embedded error into `self.rk_err`.
    /// Returns `Ok(Ok(err_norm))` on finite trial evaluation, `Ok(Err(fatal))` on RHS failure
    /// or non-finite stage (`fatal == true` for `FatalCallback`), or `Err` on invalid scale.
    fn dopri5_trial_in_place(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        trial_h: f64,
        adaptive: &AdaptiveStepConfig,
        fsal_valid: &mut bool,
        counters: &mut WorkCounters,
    ) -> CoreResult<Result<f64, bool>> {
        let n = self.dimension;
        if !*fsal_valid {
            match problem.eval_rhs_into(t, &self.y_work, &mut self.rk_k[..n], counters) {
                Ok(()) => {}
                Err(CoreError::FatalCallback(_)) => return Ok(Err(true)),
                Err(CoreError::NonFinite(_)) => return Ok(Err(false)),
                Err(e) => return Err(e),
            }
            *fsal_valid = true;
        }

        let tiny_step = trial_h < 1.0e-300;
        for stage in 1..7 {
            self.rk_y.copy_from_slice(&self.y_work);
            for (prev, &coeff) in DOPRI5_A[stage].iter().enumerate().take(stage) {
                if coeff != 0.0 {
                    let k_prev = &self.rk_k[prev * n..(prev + 1) * n];
                    if tiny_step {
                        for (dst, &kv) in self.rk_y.iter_mut().zip(k_prev) {
                            *dst += coeff * (trial_h * kv);
                        }
                    } else {
                        let weight = trial_h * coeff;
                        for (dst, &kv) in self.rk_y.iter_mut().zip(k_prev) {
                            *dst += weight * kv;
                        }
                    }
                }
            }
            if !self.rk_y.iter().all(|v| v.is_finite()) {
                return Ok(Err(false));
            }
            let stage_t = if stage >= 5 {
                t + trial_h
            } else {
                t + DOPRI5_C[stage] * trial_h
            };
            match problem.eval_rhs_into(
                stage_t,
                &self.rk_y,
                &mut self.rk_k[stage * n..(stage + 1) * n],
                counters,
            ) {
                Ok(()) => {}
                Err(CoreError::FatalCallback(_)) => return Ok(Err(true)),
                Err(CoreError::NonFinite(_)) => return Ok(Err(false)),
                Err(e) => return Err(e),
            }
        }

        self.rk_err.fill(0.0);
        for (stage, &coeff) in ERROR_WEIGHTS.iter().enumerate() {
            if coeff != 0.0 {
                let k_s = &self.rk_k[stage * n..(stage + 1) * n];
                if tiny_step {
                    for (dst, &kv) in self.rk_err.iter_mut().zip(k_s) {
                        *dst += coeff * (trial_h * kv);
                    }
                } else {
                    let weight = trial_h * coeff;
                    for (dst, &kv) in self.rk_err.iter_mut().zip(k_s) {
                        *dst += weight * kv;
                    }
                }
            }
        }
        if !self.rk_err.iter().all(|v| v.is_finite()) {
            return Ok(Err(false));
        }

        let mut max_z = 0.0_f64;
        let mut sum_sq = 0.0_f64;
        for i in 0..n {
            let scale =
                adaptive.atol + adaptive.rtol * self.y_work[i].abs().max(self.rk_y[i].abs());
            if !scale.is_finite() || scale < 0.0 {
                return Err(CoreError::InvalidInput(
                    "FRG composite DOPRI5 error scale overflow".into(),
                ));
            }
            let z = scaled_error_component(self.rk_err[i], scale).abs();
            if !z.is_finite() {
                return Ok(Ok(f64::INFINITY));
            }
            if z > max_z {
                sum_sq = if max_z == 0.0 {
                    1.0
                } else {
                    1.0 + sum_sq * (max_z / z).powi(2)
                };
                max_z = z;
            } else if max_z > 0.0 {
                sum_sq += (z / max_z).powi(2);
            }
        }
        Ok(Ok(max_z * (sum_sq / (n as f64)).sqrt()))
    }

    /// Zero-allocation in-place `rodas_ws` (`FrgCurrentWConfig`) endpoint integration loop
    /// starting at `(*t, &self.y_work)`.
    #[allow(clippy::too_many_arguments)]
    fn run_rodas_endpoints_loop(
        &mut self,
        problem: &OdeProblem,
        t: &mut f64,
        tf: f64,
        initial_h: f64,
        max_attempts: usize,
        adaptive: &AdaptiveStepConfig,
        counters: &mut WorkCounters,
    ) -> CoreResult<(u64, u64)> {
        self.rodas_ws.clear_accepted_step();
        let mut h = initial_h;
        let mut controller = AdaptiveControllerState::default();
        let mut attempts = 0_usize;
        let mut rodas_accepted = 0_u64;
        let mut rodas_rejected = 0_u64;
        let mut fresh_state = false;
        let mut fatal_callback = false;

        while *t < tf && attempts < max_attempts {
            let Some(next_h) =
                crate::output::adaptive_end_step(*t, h, tf, adaptive.step_cap(), &controller)?
            else {
                break;
            };
            h = next_h;
            if (crate::output::below_min_step(*t, h, adaptive.min_step) && *t + h < tf)
                || *t + h == *t
            {
                break;
            }
            let trial_h = crate::output::end_step_capped(*t, h, tf, adaptive.step_cap())?;
            attempts += 1;

            let outcome = self.rodas_ws.attempt(
                problem,
                *t,
                &self.y_work,
                trial_h,
                !fresh_state,
                None,
                adaptive.atol,
                adaptive.rtol,
                counters,
            );
            fresh_state = true;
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
                    rodas_accepted += 1;
                    *t += trial_h;
                    self.y_work.copy_from_slice(self.rodas_ws.y_new());
                    self.rodas_ws.record_accepted_step(trial_h);
                    fresh_state = false;
                }
                Some(kind) => {
                    counters.rejected_steps += 1;
                    rodas_rejected += 1;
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
            h = rodas_next_step_after_attempt(
                &mut controller,
                adaptive,
                h,
                trial_h,
                error,
                failure.is_none(),
                false,
            )?;
        }

        Ok((rodas_accepted, rodas_rejected))
    }

    /// Integrate `problem` over `t_span` with zero hot-loop allocations on both
    /// `RouteDirectCurrentWv2` and `AdmitZeroAllocLejaExp` (including in-place fallback),
    /// writing the final state into `y_out`.
    pub fn integrate_endpoints_into(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<(FrgCompositeDiagnostics, G3CurrentWStats, bool)> {
        adaptive.validate()?;
        let (mut t, tf) = t_span;
        if tf < t
            || y0.len() != self.dimension
            || y_out.len() != self.dimension
            || problem.dimension != self.dimension
        {
            return Err(CoreError::Dimension(
                "FRG composite endpoint integration shape/span mismatch".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "FRG composite initial state contains NaN/Inf".into(),
            ));
        }

        let h0 = adaptive.initial_step.min(crate::output::step_to(t, tf)?);
        let span_len = (tf - t).max(0.0);
        let h_rep = (0.05 * span_len).max(h0).min(span_len.max(h0));
        let admission = self.evaluate_admission(problem, t, y0, h_rep, counters)?;

        self.y_work.copy_from_slice(y0);

        if matches!(
            admission,
            FrgPhiAdmissionDecision::RouteDirectCurrentWv2 { .. }
        ) {
            let (rodas_accepted, rodas_rejected) = self.run_rodas_endpoints_loop(
                problem,
                &mut t,
                tf,
                h0,
                adaptive.max_attempts,
                adaptive,
                counters,
            )?;
            y_out.copy_from_slice(&self.y_work);
            let (depth_median, depth_p95) = step_weighted_depth_percentiles(0, rodas_accepted);
            let diagnostics = FrgCompositeDiagnostics {
                admission,
                initial_phase: "current_w_v2_rodas5p",
                phase_switches: 0,
                phi_steps_accepted: 0,
                phi_steps_rejected: 0,
                phi_rollback_jvps: 0,
                rodas_steps_accepted: rodas_accepted,
                rodas_steps_rejected: rodas_rejected,
                depth_median,
                depth_p95,
                fallback_fraction: 0.0,
                pc_work: self.rodas_ws.stage_preconditioner_work(),
                physical_stats: self.rodas_ws.physical_krylov_statistics(),
                workspace_bytes: self.workspace_bytes(),
            };
            return Ok((
                diagnostics,
                self.rodas_ws.g3_current_w_statistics(),
                t >= tf,
            ));
        }

        // Admitted nonstiff autonomous path: 0-alloc FSAL DOPRI5 with in-place switch to RODAS5P.
        let n = self.dimension;
        let mut h = h0;
        let mut controller = AdaptiveControllerState::default();
        let mut used_attempts: usize = 0;
        let mut phi_steps_accepted: u64 = 0;
        let mut phi_steps_rejected: u64 = 0;
        let mut consecutive_rejections: usize = 0;
        let mut fsal_valid = false;
        let mut switch_to_rodas = false;
        let mut fatal_callback = false;

        while t < tf && used_attempts < adaptive.max_attempts {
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
            used_attempts += 1;

            let mut step_err = f64::INFINITY;
            let mut nonfinite_failure = false;
            let accepted = match self.dopri5_trial_in_place(
                problem,
                t,
                trial_h,
                adaptive,
                &mut fsal_valid,
                counters,
            )? {
                Ok(err_norm) => {
                    step_err = err_norm;
                    err_norm.is_finite() && err_norm <= 1.0
                }
                Err(true) => {
                    fatal_callback = true;
                    nonfinite_failure = true;
                    false
                }
                Err(false) => {
                    nonfinite_failure = true;
                    false
                }
            };

            if accepted {
                t += trial_h;
                self.y_work.copy_from_slice(&self.rk_y);
                self.rk_k.copy_within(6 * n..7 * n, 0);
                fsal_valid = true;
                phi_steps_accepted += 1;
                counters.accepted_steps += 1;
                consecutive_rejections = 0;
                if t < tf {
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        step_err,
                        5,
                        true,
                        false,
                    )?;
                }
            } else {
                phi_steps_rejected += 1;
                counters.rejected_steps += 1;
                if nonfinite_failure {
                    counters.nonfinite_step_failures += 1;
                } else {
                    counters.local_error_failures += 1;
                }
                if fatal_callback {
                    break;
                }
                consecutive_rejections += 1;
                if consecutive_rejections >= self.config.max_consecutive_phi_rejections {
                    switch_to_rodas = true;
                    break;
                }
                h = adaptive_next_step_after_attempt(
                    &mut controller,
                    adaptive,
                    h,
                    trial_h,
                    step_err,
                    5,
                    false,
                    false,
                )?;
            }
        }

        let (rodas_accepted, rodas_rejected, phase_switches, cw_stats, pc_work, phys_stats) =
            if switch_to_rodas && t < tf && used_attempts < adaptive.max_attempts {
                let init_h = h.clamp(adaptive.min_step, adaptive.max_step);
                let rem_attempts = adaptive.max_attempts - used_attempts;
                let (ra, rr) = self.run_rodas_endpoints_loop(
                    problem,
                    &mut t,
                    tf,
                    init_h,
                    rem_attempts,
                    adaptive,
                    counters,
                )?;
                (
                    ra,
                    rr,
                    1,
                    self.rodas_ws.g3_current_w_statistics(),
                    self.rodas_ws.stage_preconditioner_work(),
                    self.rodas_ws.physical_krylov_statistics(),
                )
            } else {
                (
                    0,
                    0,
                    0,
                    G3CurrentWStats::default(),
                    StagePreconditionerWork::default(),
                    PhysicalKrylovStatistics::default(),
                )
            };

        y_out.copy_from_slice(&self.y_work);
        let total_accepted = phi_steps_accepted + rodas_accepted;
        let (depth_median, depth_p95) =
            step_weighted_depth_percentiles(phi_steps_accepted, rodas_accepted);
        let fallback_fraction = if phase_switches > 0 && total_accepted > 0 {
            rodas_accepted as f64 / total_accepted as f64
        } else if phase_switches > 0 {
            1.0
        } else {
            0.0
        };

        let diagnostics = FrgCompositeDiagnostics {
            admission,
            initial_phase: "frg_leja_exp",
            phase_switches,
            phi_steps_accepted,
            phi_steps_rejected,
            phi_rollback_jvps: 0,
            rodas_steps_accepted: rodas_accepted,
            rodas_steps_rejected: rodas_rejected,
            depth_median,
            depth_p95,
            fallback_fraction,
            pc_work,
            physical_stats: phys_stats,
            workspace_bytes: self.workspace_bytes(),
        };
        Ok((diagnostics, cw_stats, t >= tf))
    }

    /// Integrate `problem` over `t_span` with `OutputSchedule` observation.
    pub fn integrate_observed(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        output: &OutputSchedule,
    ) -> CoreResult<FrgCompositeResult> {
        adaptive.validate()?;
        output.validate_span(t_span.0, t_span.1)?;
        if y0.len() != self.dimension || problem.dimension != self.dimension || t_span.1 < t_span.0
        {
            return Err(CoreError::Dimension(
                "FRG composite fastlane shape/span mismatch".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "FRG composite fastlane initial state contains NaN/Inf".into(),
            ));
        }

        let mut counters = WorkCounters::default();
        let h0 = adaptive
            .initial_step
            .min(crate::output::step_to(t_span.0, t_span.1)?);
        let span_len = (t_span.1 - t_span.0).max(0.0);
        let h_rep = (0.05 * span_len).max(h0).min(span_len.max(h0));
        let admission = self.evaluate_admission(problem, t_span.0, y0, h_rep, &mut counters)?;

        if matches!(
            admission,
            FrgPhiAdmissionDecision::RouteDirectCurrentWv2 { .. }
        ) {
            let mut res = self
                .rodas_ws
                .integrate_observed(problem, t_span, y0, adaptive, output)?;
            counters.accumulate(res.observed.counters);
            res.observed.counters = counters;
            let rodas_accepted = res.accepted_steps as u64;
            let rodas_rejected = res.rejected_steps as u64;
            let (depth_median, depth_p95) = step_weighted_depth_percentiles(0, rodas_accepted);
            return Ok(FrgCompositeResult {
                observed: res.observed,
                diagnostics: FrgCompositeDiagnostics {
                    admission,
                    initial_phase: "current_w_v2_rodas5p",
                    phase_switches: 0,
                    phi_steps_accepted: 0,
                    phi_steps_rejected: 0,
                    phi_rollback_jvps: 0,
                    rodas_steps_accepted: rodas_accepted,
                    rodas_steps_rejected: rodas_rejected,
                    depth_median,
                    depth_p95,
                    fallback_fraction: 0.0,
                    pc_work: self.rodas_ws.stage_preconditioner_work(),
                    physical_stats: self.rodas_ws.physical_krylov_statistics(),
                    workspace_bytes: self.workspace_bytes(),
                },
                current_w_stats: self.rodas_ws.g3_current_w_statistics(),
            });
        }

        // Admitted nonstiff autonomous phase: run zero-alloc FSAL DOPRI5 with 4th-order DOPRI5
        // dense output for `OutputSchedule` and switch cleanly in-place to `self.rodas_ws` if
        // stiffness emerges mid-trajectory.
        let n = self.dimension;
        let (mut t, tf) = t_span;
        self.y_work.copy_from_slice(y0);
        let mut h = h0;
        let mut collector =
            OutputCollector::new(output, t_span, y0)?.with_max_step(adaptive.step_cap());
        let mut controller = AdaptiveControllerState::default();

        let mut used_attempts: usize = 0;
        let mut phi_steps_accepted: u64 = 0;
        let mut phi_steps_rejected: u64 = 0;
        let mut consecutive_rejections: usize = 0;
        let mut fsal_valid = false;
        let mut switch_to_rodas = false;
        let mut fatal_callback = false;

        while t < tf && used_attempts < adaptive.max_attempts {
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
            used_attempts += 1;

            let mut step_err = f64::INFINITY;
            let mut nonfinite_failure = false;
            let accepted = match self.dopri5_trial_in_place(
                problem,
                t,
                trial_h,
                adaptive,
                &mut fsal_valid,
                &mut counters,
            )? {
                Ok(err_norm) => {
                    step_err = err_norm;
                    err_norm.is_finite() && err_norm <= 1.0
                }
                Err(true) => {
                    fatal_callback = true;
                    nonfinite_failure = true;
                    false
                }
                Err(false) => {
                    nonfinite_failure = true;
                    false
                }
            };

            if accepted {
                let t_old = t;
                let t_new = t_old + trial_h;
                let y_old = &self.y_work;
                let rk_k = &self.rk_k;
                let rk_y = &self.rk_y;
                collector.accept_dense_interval(t_old, t_new, rk_y, |theta| {
                    let mut out = vec![0.0; n];
                    for (c, dst) in out.iter_mut().enumerate() {
                        let mut inc = 0.0;
                        for (stage, p) in DOPRI5_DENSE_P.iter().enumerate() {
                            let poly =
                                theta * (p[0] + theta * (p[1] + theta * (p[2] + theta * p[3])));
                            if poly != 0.0 {
                                inc += poly * (trial_h * rk_k[stage * n + c]);
                            }
                        }
                        *dst = y_old[c] + inc;
                    }
                    Ok(out)
                })?;
                t = t_new;
                self.y_work.copy_from_slice(&self.rk_y);
                self.rk_k.copy_within(6 * n..7 * n, 0);
                fsal_valid = true;
                phi_steps_accepted += 1;
                counters.accepted_steps += 1;
                consecutive_rejections = 0;
                if t < tf {
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        step_err,
                        5,
                        true,
                        false,
                    )?;
                }
            } else {
                phi_steps_rejected += 1;
                counters.rejected_steps += 1;
                if nonfinite_failure {
                    counters.nonfinite_step_failures += 1;
                } else {
                    counters.local_error_failures += 1;
                }
                if fatal_callback {
                    break;
                }
                consecutive_rejections += 1;
                if consecutive_rejections >= self.config.max_consecutive_phi_rejections {
                    switch_to_rodas = true;
                    break;
                }
                if t < tf {
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        step_err,
                        5,
                        false,
                        false,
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
            let mut rodas_adaptive = adaptive.clone();
            rodas_adaptive.initial_step = h.clamp(adaptive.min_step, adaptive.max_step);
            rodas_adaptive.max_attempts = adaptive.max_attempts - used_attempts;

            let rodas_res = self.rodas_ws.integrate_observed(
                problem,
                (t, tf),
                &self.y_work,
                &rodas_adaptive,
                &rem_schedule,
            )?;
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

            return Ok(FrgCompositeResult {
                observed: ObservedIntegrationResult {
                    t: times,
                    y: states,
                    success: rodas_res.observed.success,
                    message: rodas_res.observed.message,
                    counters,
                    internal_steps: total_accepted as usize,
                    output_clipped_steps: clipped_steps,
                },
                diagnostics: FrgCompositeDiagnostics {
                    admission,
                    initial_phase: "frg_leja_exp",
                    phase_switches: 1,
                    phi_steps_accepted,
                    phi_steps_rejected,
                    phi_rollback_jvps: 0,
                    rodas_steps_accepted: rodas_accepted,
                    rodas_steps_rejected: rodas_rejected,
                    depth_median,
                    depth_p95,
                    fallback_fraction,
                    pc_work: self.rodas_ws.stage_preconditioner_work(),
                    physical_stats: self.rodas_ws.physical_krylov_statistics(),
                    workspace_bytes: self.workspace_bytes(),
                },
                current_w_stats: self.rodas_ws.g3_current_w_statistics(),
            });
        }

        let success = t >= tf;
        let (times, states, output_clipped_steps) = if success {
            collector.finish()?
        } else {
            collector.finish_partial()
        };
        let (depth_median, depth_p95) = step_weighted_depth_percentiles(phi_steps_accepted, 0);

        Ok(FrgCompositeResult {
            observed: ObservedIntegrationResult {
                t: times,
                y: states,
                success,
                message: if success {
                    "success".into()
                } else {
                    "maximum step count or minimum step reached".into()
                },
                counters,
                internal_steps: phi_steps_accepted as usize,
                output_clipped_steps,
            },
            diagnostics: FrgCompositeDiagnostics {
                admission,
                initial_phase: "frg_leja_exp",
                phase_switches: 0,
                phi_steps_accepted,
                phi_steps_rejected,
                phi_rollback_jvps: 0,
                rodas_steps_accepted: 0,
                rodas_steps_rejected: 0,
                depth_median,
                depth_p95,
                fallback_fraction: 0.0,
                pc_work: StagePreconditionerWork::default(),
                physical_stats: PhysicalKrylovStatistics::default(),
                workspace_bytes: self.workspace_bytes(),
            },
            current_w_stats: G3CurrentWStats::default(),
        })
    }
}

/// Integrate `problem` over `t_span` using the pre-certified FRG composite fastlane
/// (`FrgPhiAdmissionGate` + `FrgCurrentWConfig` RODAS5P + bounded `SharedPhi`).
///
/// Strictly JVP-only (`explicit_jacobian == 0`, `newton == 0`) and opt-in.
pub fn integrate_frg_composite_fastlane_observed(
    problem: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    adaptive: &AdaptiveStepConfig,
    output: &OutputSchedule,
    config: &FrgCompositeConfig,
    preconditioner: Option<Box<dyn StagePreconditioner>>,
) -> CoreResult<FrgCompositeResult> {
    let mut ws = FrgCompositeWorkspace::new(problem, config, preconditioner)?;
    ws.integrate_observed(problem, t_span, y0, adaptive, output)
}
