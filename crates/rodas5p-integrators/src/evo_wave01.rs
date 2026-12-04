//! Opt-in VIGILODE-EVO-v1.0 wave01 native consumers:
//! - `RESIDUAL_LIFT` (`ResidualLiftWorkspace`): original 8-stage RODAS5P residual correction
//!   with split-L linear solver and matrix-free forward `J_N` JVP (`#02` `sweeps=2, omega=1`
//!   and `sweeps=0` seed ablation).
//! - `KRYLOV_TRANSPORT` (`KrylovTransportImexLinear`): explicit `solve_gmres` bypass for
//!   `recycle_dimension == 0` (`seed`, `#06`) and physical image transport `W_sigma U = U - sigma L U`
//!   for positive `recycle_dimension` (`#03`), with active ARK43 sensitivity-scaled `inner_fraction`.
//!
//! Research opt-in only. Does not alter VigilODE production defaults or original G0 criteria.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, IdentityPreconditioner, LinearOperator,
    OperatorApplicationWork, Rodas5pCoefficients, WorkCounters,
    frg_imex_algebra::ARK4_3_6L2SA_TABLEAU, rodas5p_coefficients, safe_l2, scaled_error_component,
};
use rodas5p_krylov::{GmresCapacity, GmresConfig, GmresWorkspace, solve_gmres, solve_gmres_into};
use serde::Serialize;

use crate::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, ImexRosenbrockConfig,
    ImexSplitProblem, ImexStiffLinear, LinearJvpFn, ObservedIntegrationResult, OutputSchedule,
    adaptive_next_step_after_attempt,
    raw_stage_target::{raw_coefficient_digest, raw_stage_allowance},
};

/// Driver identifier for wave01 RESIDUAL_LIFT consumer.
pub const EVO_WAVE01_RESIDUAL_LIFT_DRIVER_ID: &str = "evo-wave01-residual-lift-rodas5p-v1";

/// Driver identifier for wave01 KRYLOV_TRANSPORT consumer.
pub const EVO_WAVE01_KRYLOV_TRANSPORT_DRIVER_ID: &str = "evo-wave01-krylov-transport-ark43-v1";

const RODAS_STAGES: usize = 8;

static WAVE01_OP_TOKEN: AtomicU64 = AtomicU64::new(1);

fn next_wave01_token() -> u64 {
    WAVE01_OP_TOKEN.fetch_add(1, Ordering::Relaxed)
}

/// Optional nonautonomous time-derivative callback `out = df/dt(t, y)`.
pub type SplitTimeDerivativeFn =
    Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

/// Configuration for [`ResidualLiftWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ResidualLiftConfig {
    pub sweeps: usize,
    pub relaxation: f64,
    pub linear_rtol_factor: f64,
    pub max_residual_growth_factor: f64,
}

impl ResidualLiftConfig {
    /// Grammar seed (`273824dd...`): zero residual correction sweeps (`W0 = L` predictor only).
    pub fn seed() -> Self {
        Self {
            sweeps: 0,
            relaxation: 1.0,
            linear_rtol_factor: 0.005,
            max_residual_growth_factor: 100.0,
        }
    }

    /// Wave01 selected candidate `#02` (`af52aafa...`): `sweeps = 2`, `relaxation = 1`.
    pub fn candidate_02() -> Self {
        Self {
            sweeps: 2,
            relaxation: 1.0,
            linear_rtol_factor: 0.005,
            max_residual_growth_factor: 100.0,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.sweeps > 16 {
            return Err(CoreError::InvalidInput(
                "ResidualLiftConfig sweeps must be <= 16".into(),
            ));
        }
        if !(self.relaxation.is_finite() && self.relaxation > 0.0 && self.relaxation <= 2.0) {
            return Err(CoreError::InvalidInput(
                "ResidualLiftConfig relaxation must lie in (0, 2]".into(),
            ));
        }
        if !(self.linear_rtol_factor.is_finite()
            && self.linear_rtol_factor > 0.0
            && self.linear_rtol_factor < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "ResidualLiftConfig linear_rtol_factor must lie in (0, 1)".into(),
            ));
        }
        if !(self.max_residual_growth_factor.is_finite() && self.max_residual_growth_factor >= 1.0)
        {
            return Err(CoreError::InvalidInput(
                "ResidualLiftConfig max_residual_growth_factor must be >= 1.0".into(),
            ));
        }
        Ok(())
    }
}

/// Statistics emitted by [`ResidualLiftWorkspace`].
#[derive(Clone, Debug, Default, Serialize)]
pub struct ResidualLiftStats {
    pub sweeps_configured: usize,
    pub relaxation: f64,
    pub sweeps_executed: u64,
    pub divergence_rejections: u64,
    pub max_stage_residual_l2: f64,
    pub raw_stage_allowance_d_gamma_max: f64,
    pub raw_stage_allowance_d_alpha_max: f64,
    pub raw_stage_coefficient_sha256: String,
    pub emitted_samples: usize,
    pub retained_segments: usize,
}

/// Result returned by [`ResidualLiftWorkspace::integrate_sampled_observed`] and
/// [`ResidualLiftWorkspace::integrate_fixed_steps_observed`].
#[derive(Clone, Debug)]
pub struct ResidualLiftResult {
    pub observed: ObservedIntegrationResult,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub attempts: usize,
    pub stats: ResidualLiftStats,
    pub driver: &'static str,
}

/// Reusable zero-hot-loop-allocation workspace for wave01 `RESIDUAL_LIFT`.
///
/// Target equation is the original 8-stage RODAS5P state-unit stage system:
/// `(I - h*gamma*J0) K_i - h*J0*sum_{j<i} Gamma_{ij} K_j = h*f(t + c_i*h, Y_i) + h^2*gamma_i*f_t`,
/// where `f(t, y) = L y + N(t, y)` and `J0 v = L v + J_N(t, y) v` is applied matrix-free.
/// All scratch vectors are allocated once in [`Self::new`]; [`Self::step_into`] allocates zero heap bytes.
pub struct ResidualLiftWorkspace {
    dimension: usize,
    coeffs: &'static Rodas5pCoefficients,
    allowance_d_gamma_max: f64,
    allowance_d_alpha_max: f64,
    coeff_digest: String,
    k_stages: [Vec<f64>; RODAS_STAGES],
    dk_stages: [Vec<f64>; RODAS_STAGES],
    r_stages: [Vec<f64>; RODAS_STAGES],
    y_stage: Vec<f64>,
    gmix: Vec<f64>,
    rhs_buf: Vec<f64>,
    fy_buf: Vec<f64>,
    ly_buf: Vec<f64>,
    jn_buf: Vec<f64>,
    ft0_buf: Vec<f64>,
    y_trial: Vec<f64>,
    err_buf: Vec<f64>,
    d_dense: [Vec<f64>; 3],
    last_attempt_sweeps: u64,
    last_max_residual_l2: f64,
}

impl ResidualLiftWorkspace {
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "ResidualLiftWorkspace dimension must be positive".into(),
            ));
        }
        let coeffs = rodas5p_coefficients()?;
        if coeffs.stages() != RODAS_STAGES {
            return Err(CoreError::Coefficients(
                "expected 8-stage RODAS5P tableau".into(),
            ));
        }
        let allowance = raw_stage_allowance(coeffs)?;
        let coeff_digest = raw_coefficient_digest(coeffs);
        Ok(Self {
            dimension,
            coeffs,
            allowance_d_gamma_max: allowance.d_gamma_max(),
            allowance_d_alpha_max: allowance.d_alpha_max(),
            coeff_digest,
            k_stages: std::array::from_fn(|_| vec![0.0; dimension]),
            dk_stages: std::array::from_fn(|_| vec![0.0; dimension]),
            r_stages: std::array::from_fn(|_| vec![0.0; dimension]),
            y_stage: vec![0.0; dimension],
            gmix: vec![0.0; dimension],
            rhs_buf: vec![0.0; dimension],
            fy_buf: vec![0.0; dimension],
            ly_buf: vec![0.0; dimension],
            jn_buf: vec![0.0; dimension],
            ft0_buf: vec![0.0; dimension],
            y_trial: vec![0.0; dimension],
            err_buf: vec![0.0; dimension],
            d_dense: std::array::from_fn(|_| vec![0.0; dimension]),
            last_attempt_sweeps: 0,
            last_max_residual_l2: 0.0,
        })
    }

    pub fn dimension(&self) -> usize {
        self.dimension
    }

    /// Execute one complete `RESIDUAL_LIFT` trial step in-place with zero heap allocations.
    ///
    /// On success, writes the main endpoint into `y_out` and returns the RODAS5P embedded WRMS
    /// error estimate (`<= 1.0` for acceptance). On failure, `y_out` is not modified and all
    /// expended work remains recorded in `counters`.
    #[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
    pub fn step_into(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<&SplitTimeDerivativeFn>,
        t: f64,
        y: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        config: &ResidualLiftConfig,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        let n = self.dimension;
        if problem.dimension != n || linear.dimension() != n || y.len() != n || y_out.len() != n {
            return Err(CoreError::Dimension(
                "ResidualLiftWorkspace dimension mismatch".into(),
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
                "ResidualLiftWorkspace requires finite forward step and valid tolerances".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "ResidualLiftWorkspace input state contains NaN/Inf".into(),
            ));
        }
        config.validate()?;
        if config.sweeps > 0 && problem.nonlinear_jvp.is_none() {
            return Err(CoreError::InvalidInput(
                "RESIDUAL_LIFT with sweeps > 0 requires supplied nonlinear JVP callback".into(),
            ));
        }

        self.last_attempt_sweeps = 0;
        self.last_max_residual_l2 = 0.0;

        let c = self.coeffs;
        let gamma = c.gamma;
        let shift = h * gamma;
        if !(shift.is_finite() && shift > 0.0) {
            return Err(CoreError::InvalidInput(
                "ResidualLiftWorkspace requires finite positive h*gamma".into(),
            ));
        }

        if !problem.autonomous && df_dt.is_none() {
            return Err(CoreError::InvalidInput(
                "ResidualLiftWorkspace requires df_dt callback for nonautonomous problems".into(),
            ));
        }
        if let Some(ft_cb) = df_dt {
            counters.ft_calls += 1;
            ft_cb(t, y, &mut self.ft0_buf)?;
            if !self.ft0_buf.iter().all(|v| v.is_finite()) {
                return Err(CoreError::NonFinite(
                    "ResidualLiftWorkspace df_dt returned NaN/Inf".into(),
                ));
            }
        } else {
            self.ft0_buf.fill(0.0);
        }

        linear.prepare_shifted(t, shift, counters)?;
        let tol_factor = (config.linear_rtol_factor * rtol).clamp(1.0e-13, 1.0e-6);

        // Predictor K^(0) using W0 = L only (seed sweeps=0).
        for i in 0..RODAS_STAGES {
            self.y_stage.copy_from_slice(y);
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
        }

        // Residual correction sweeps on the exact original 8-stage RODAS5P target A(K*) = b.
        let mut prev_res_norm = f64::INFINITY;
        for sweep in 0..config.sweeps {
            let mut max_res_i = 0.0_f64;
            for i in 0..RODAS_STAGES {
                self.y_stage.copy_from_slice(y);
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
                        y,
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
                // Subtract (I - h * gamma * J0) K_i where J0 = L + J_N(t, y)
                linear.apply_l(t, &self.k_stages[i], &mut self.ly_buf, counters)?;
                problem.eval_nonlinear_jvp_into(
                    t,
                    y,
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
                    return Err(CoreError::NonFinite(
                        "RESIDUAL_LIFT original stage residual is nonfinite".into(),
                    ));
                }
                max_res_i = max_res_i.max(rn);
            }

            let res_floor = 1.0e-10 * safe_l2(y).max(atol).max(1.0);
            if sweep > 0
                && prev_res_norm > 0.0
                && max_res_i > res_floor
                && max_res_i > config.max_residual_growth_factor * prev_res_norm
            {
                return Err(CoreError::NonlinearSolve(
                    "RESIDUAL_LIFT sweep residual diverged beyond growth guard".into(),
                ));
            }
            prev_res_norm = max_res_i;
            self.last_max_residual_l2 = max_res_i;

            // Solve lower-triangular linearized split-L operator:
            // (I - h*gamma*L) dK_i - h*L*sum_{j<i}(alpha_{ij} + Gamma_{ij}) dK_j = R_i(K)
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
            }

            let omega = config.relaxation;
            for i in 0..RODAS_STAGES {
                let ki = &mut self.k_stages[i];
                let dki = &self.dk_stages[i];
                for q in 0..n {
                    ki[q] += omega * dki[q];
                }
            }
            self.last_attempt_sweeps += 1;
        }

        // Distinct RODAS5P main (`b`) and embedded (`btilde`) readouts.
        self.y_trial.copy_from_slice(y);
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
            return Err(CoreError::NonFinite(
                "ResidualLiftWorkspace trial state is nonfinite".into(),
            ));
        }

        let mut sum_sq = 0.0_f64;
        for q in 0..n {
            let scale = atol + rtol * y[q].abs().max(self.y_trial[q].abs());
            if !(scale.is_finite() && scale >= 0.0) {
                return Err(CoreError::InvalidInput(
                    "ResidualLiftWorkspace invalid error scale".into(),
                ));
            }
            let z = scaled_error_component(self.err_buf[q], scale);
            sum_sq += z * z;
        }
        let wrms_err = (sum_sq / n as f64).sqrt();
        if !wrms_err.is_finite() {
            return Ok(f64::INFINITY);
        }
        y_out.copy_from_slice(&self.y_trial);
        Ok(wrms_err)
    }

    /// Evaluate the RODAS5P quartic continuous extension from the last accepted step into `out`.
    fn eval_quartic_dense_into(
        &mut self,
        y_old: &[f64],
        y_new: &[f64],
        theta: f64,
        out: &mut [f64],
    ) -> CoreResult<()> {
        let n = self.dimension;
        if theta == 0.0 {
            out.copy_from_slice(y_old);
            return Ok(());
        }
        if theta == 1.0 {
            out.copy_from_slice(y_new);
            return Ok(());
        }
        let c = self.coeffs;
        for r in 0..3 {
            self.d_dense[r].fill(0.0);
            for j in 0..RODAS_STAGES {
                let d_rj = c.dense_d[(r, j)];
                let kj = &self.k_stages[j];
                for (dst, &kjq) in self.d_dense[r].iter_mut().zip(kj) {
                    *dst += d_rj * kjq;
                }
            }
        }
        let omt = 1.0 - theta;
        for q in 0..n {
            let poly =
                self.d_dense[0][q] + theta * (self.d_dense[1][q] + theta * self.d_dense[2][q]);
            out[q] = omt * y_old[q] + theta * (y_new[q] + omt * poly);
        }
        if out.iter().all(|v| v.is_finite()) {
            Ok(())
        } else {
            Err(CoreError::NonFinite(
                "ResidualLiftWorkspace quartic dense output produced NaN/Inf".into(),
            ))
        }
    }

    /// Fixed-step integration returning initial and endpoint states (used for convergence ladders).
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<&SplitTimeDerivativeFn>,
        span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
        atol: f64,
        rtol: f64,
        config: &ResidualLiftConfig,
    ) -> CoreResult<ResidualLiftResult> {
        let (t0, tf) = span;
        if n_steps == 0 || !t0.is_finite() || !tf.is_finite() || tf <= t0 {
            return Err(CoreError::InvalidInput(
                "fixed-step integration requires n_steps > 0 and tf > t0".into(),
            ));
        }
        if y0.len() != self.dimension {
            return Err(CoreError::Dimension("y0 length mismatch".into()));
        }
        config.validate()?;
        let h = (tf - t0) / (n_steps as f64);
        let mut y_state = y0.to_vec();
        let mut y_next = vec![0.0; self.dimension];
        let mut counters = WorkCounters::default();
        let mut stats = ResidualLiftStats {
            sweeps_configured: config.sweeps,
            relaxation: config.relaxation,
            raw_stage_allowance_d_gamma_max: self.allowance_d_gamma_max,
            raw_stage_allowance_d_alpha_max: self.allowance_d_alpha_max,
            raw_stage_coefficient_sha256: self.coeff_digest.clone(),
            ..Default::default()
        };
        for step in 0..n_steps {
            let t_cur = t0 + (step as f64) * h;
            let step_h = if step + 1 == n_steps { tf - t_cur } else { h };
            self.step_into(
                problem,
                linear,
                df_dt,
                t_cur,
                &y_state,
                step_h,
                atol,
                rtol,
                config,
                &mut y_next,
                &mut counters,
            )?;
            y_state.copy_from_slice(&y_next);
            counters.accepted_steps += 1;
            stats.sweeps_executed += self.last_attempt_sweeps;
            stats.max_stage_residual_l2 =
                stats.max_stage_residual_l2.max(self.last_max_residual_l2);
        }
        stats.emitted_samples = 2;
        stats.retained_segments = 0;
        let observed = ObservedIntegrationResult {
            t: vec![t0, tf],
            y: vec![y0.to_vec(), y_state],
            counters,
            success: true,
            message: "fixed-step RESIDUAL_LIFT completed".into(),
            output_clipped_steps: 0,
            internal_steps: n_steps,
        };
        Ok(ResidualLiftResult {
            observed,
            accepted_steps: n_steps,
            rejected_steps: 0,
            attempts: n_steps,
            stats,
            driver: EVO_WAVE01_RESIDUAL_LIFT_DRIVER_ID,
        })
    }

    /// Adaptive integration emitting exact requested-time samples via RODAS5P quartic dense
    /// output with zero retained history segments and transactional step commit.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<&SplitTimeDerivativeFn>,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &ResidualLiftConfig,
        schedule: &OutputSchedule,
    ) -> CoreResult<ResidualLiftResult> {
        adaptive.validate()?;
        config.validate()?;
        schedule.validate_span(span.0, span.1)?;
        let (mut t, tf) = span;
        let n = self.dimension;
        if tf < t || y0.len() != n || problem.dimension != n || linear.dimension() != n {
            return Err(CoreError::InvalidInput(
                "invalid RESIDUAL_LIFT integration inputs".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "RESIDUAL_LIFT initial state contains NaN/Inf".into(),
            ));
        }

        let req_times = schedule.times();
        let q_len = req_times.len();
        let mut out_times = Vec::with_capacity(q_len);
        let mut out_states: Vec<Vec<f64>> = (0..q_len).map(|_| vec![0.0; n]).collect();
        out_times.push(req_times[0]);
        out_states[0].copy_from_slice(y0);
        let mut next_sample = 1usize;

        let mut y_cur = y0.to_vec();
        let mut y_step_out = vec![0.0; n];
        let mut counters = WorkCounters::default();
        let mut controller = AdaptiveControllerState::default();
        let mut h = if t < tf {
            adaptive.initial_step.min(tf - t)
        } else {
            0.0
        };
        let mut attempts = 0usize;
        let mut accepted_steps = 0usize;
        let mut rejected_steps = 0usize;
        let mut stats = ResidualLiftStats {
            sweeps_configured: config.sweeps,
            relaxation: config.relaxation,
            raw_stage_allowance_d_gamma_max: self.allowance_d_gamma_max,
            raw_stage_allowance_d_alpha_max: self.allowance_d_alpha_max,
            raw_stage_coefficient_sha256: self.coeff_digest.clone(),
            ..Default::default()
        };
        // Estimator order: 4 for sweeps>=2 (#02, omega=1), 3 for sweeps==1 (omega=1),
        // 2 for sweeps==0 (seed) or under-relaxed sweeps (embedded leading power = 2 per R7).
        let estimator_order = if config.sweeps >= 2 && (config.relaxation - 1.0).abs() <= 1e-12 {
            4
        } else if config.sweeps == 1 && (config.relaxation - 1.0).abs() <= 1e-12 {
            3
        } else {
            2
        };

        let mut message = String::from("integration completed");
        let mut success = false;
        while t < tf && attempts < adaptive.max_attempts {
            let rem = tf - t;
            let trial_h = h.min(rem).min(adaptive.max_step);
            if !(trial_h.is_finite() && trial_h > 0.0) || t + trial_h == t {
                message = "step size underflow".into();
                break;
            }
            if trial_h < adaptive.min_step && t + trial_h < tf {
                message = "step size below min_step".into();
                break;
            }
            attempts += 1;

            let outcome = self.step_into(
                problem,
                linear,
                df_dt,
                t,
                &y_cur,
                trial_h,
                adaptive.atol,
                adaptive.rtol,
                config,
                &mut y_step_out,
                &mut counters,
            );

            match outcome {
                Ok(err) if err <= 1.0 => {
                    let t_old = t;
                    let t_new = if (tf - (t + trial_h)).abs()
                        <= 4.0 * f64::EPSILON * tf.abs().max(1.0)
                        || t + trial_h >= tf
                    {
                        tf
                    } else {
                        t + trial_h
                    };
                    // Prepare all due samples before committing (transactional)
                    let mut end_idx = next_sample;
                    while let Some(&ts) = req_times.get(end_idx) {
                        if ts > t_new {
                            break;
                        }
                        if ts == t_new {
                            out_states[end_idx].copy_from_slice(&y_step_out);
                        } else {
                            let theta = (ts - t_old) / (t_new - t_old);
                            self.eval_quartic_dense_into(
                                &y_cur,
                                &y_step_out,
                                theta,
                                &mut out_states[end_idx],
                            )?;
                        }
                        end_idx += 1;
                    }
                    // Commit accepted step and due samples atomically
                    out_times.extend_from_slice(&req_times[next_sample..end_idx]);
                    next_sample = end_idx;
                    y_cur.copy_from_slice(&y_step_out);
                    t = t_new;
                    accepted_steps += 1;
                    counters.accepted_steps += 1;
                    stats.sweeps_executed += self.last_attempt_sweeps;
                    stats.max_stage_residual_l2 =
                        stats.max_stage_residual_l2.max(self.last_max_residual_l2);
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        err,
                        estimator_order,
                        true,
                        false,
                    )?;
                }
                Ok(err) => {
                    rejected_steps += 1;
                    counters.rejected_steps += 1;
                    counters.local_error_failures += 1;
                    stats.sweeps_executed += self.last_attempt_sweeps;
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        err,
                        estimator_order,
                        false,
                        false,
                    )?;
                }
                Err(CoreError::FatalCallback(msg)) => {
                    stats.sweeps_executed += self.last_attempt_sweeps;
                    message = format!("fatal callback: {msg}");
                    success = false;
                    break;
                }
                Err(CoreError::NonlinearSolve(_)) => {
                    rejected_steps += 1;
                    counters.rejected_steps += 1;
                    counters.nonlinear_solve_failures += 1;
                    stats.divergence_rejections += 1;
                    stats.sweeps_executed += self.last_attempt_sweeps;
                    if trial_h <= adaptive.min_step && t + trial_h < tf {
                        message = "step size reached min_step after nonlinear divergence".into();
                        break;
                    }
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        10.0,
                        estimator_order,
                        false,
                        true,
                    )?;
                }
                Err(CoreError::LinearSolve(_)) => {
                    rejected_steps += 1;
                    counters.rejected_steps += 1;
                    counters.linear_solve_failures += 1;
                    stats.sweeps_executed += self.last_attempt_sweeps;
                    if trial_h <= adaptive.min_step && t + trial_h < tf {
                        message = "step size reached min_step after linear solve failure".into();
                        break;
                    }
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        10.0,
                        estimator_order,
                        false,
                        true,
                    )?;
                }
                Err(CoreError::NonFinite(_)) => {
                    rejected_steps += 1;
                    counters.rejected_steps += 1;
                    counters.nonfinite_step_failures += 1;
                    stats.sweeps_executed += self.last_attempt_sweeps;
                    if trial_h <= adaptive.min_step && t + trial_h < tf {
                        message = "step size reached min_step after nonfinite state".into();
                        break;
                    }
                    h = adaptive_next_step_after_attempt(
                        &mut controller,
                        adaptive,
                        h,
                        trial_h,
                        10.0,
                        estimator_order,
                        false,
                        true,
                    )?;
                }
                Err(other) => return Err(other),
            }
        }

        if t >= tf && next_sample == q_len {
            success = true;
        } else if attempts >= adaptive.max_attempts {
            message = format!("max_attempts ({}) exhausted", adaptive.max_attempts);
        }
        out_states.truncate(next_sample);
        stats.emitted_samples = next_sample;
        stats.retained_segments = 0;

        let _ = AdaptiveFailureKind::LocalError;
        let observed = ObservedIntegrationResult {
            t: out_times,
            y: out_states,
            counters,
            success,
            message,
            output_clipped_steps: 0,
            internal_steps: accepted_steps,
        };
        Ok(ResidualLiftResult {
            observed,
            accepted_steps,
            rejected_steps,
            attempts,
            stats,
            driver: EVO_WAVE01_RESIDUAL_LIFT_DRIVER_ID,
        })
    }
}

/// Exact ARK4(3)6L[2]SA stage-to-endpoint sensitivity factor `c_sens = gamma / ||b||_1`.
///
/// From `delta y_{n+1} = (1/gamma) sum_i b_i W_sigma^{-1} r_i`, for dissipative `L`
/// (`||W_sigma^{-1}||_2 <= 1`) enforcing `||r_i||_2 <= inner_fraction * c_sens * rtol`
/// bounds the inner linear residual contribution to `<= inner_fraction * rtol`.
pub fn ark43_stage_sensitivity_factor() -> f64 {
    let b_l1: f64 = ARK4_3_6L2SA_TABLEAU.b.iter().map(|v| v.abs()).sum();
    ARK4_3_6L2SA_TABLEAU.gamma / b_l1
}

/// Build an [`ImexRosenbrockConfig`] whose `linear_rtol_factor` equals
/// `inner_fraction * ark43_stage_sensitivity_factor()`.
pub fn imex_config_for_inner_fraction(inner_fraction: f64) -> CoreResult<ImexRosenbrockConfig> {
    if !(inner_fraction.is_finite() && inner_fraction > 0.0 && inner_fraction < 1.0) {
        return Err(CoreError::InvalidInput(
            "inner_fraction must be finite and lie in (0, 1)".into(),
        ));
    }
    let factor = inner_fraction * ark43_stage_sensitivity_factor();
    let cfg = ImexRosenbrockConfig {
        linear_rtol_factor: factor,
        enable_ros_defect_sweep: false,
    };
    cfg.validate()?;
    Ok(cfg)
}

/// Configuration for [`KrylovTransportImexLinear`].
#[derive(Clone, Debug, Serialize)]
pub struct KrylovTransportConfig {
    pub recycle_dimension: usize,
    pub inner_fraction: f64,
    pub gmres: GmresConfig,
    pub max_basis_amplification: f64,
    pub min_projection_cosine: f64,
}

impl KrylovTransportConfig {
    /// Declared seed (`5f4315ba...`): `recycle_dimension = 0` explicit `solve_gmres` bypass,
    /// `inner_fraction = 1/10`, `refresh = every-shift` (inactive at dimension 0).
    pub fn seed_bypass() -> Self {
        Self {
            recycle_dimension: 0,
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

    /// Wave01 selected candidate `#06` (`321a6a52...`): `recycle_dimension = 0` explicit
    /// `solve_gmres` bypass with `inner_fraction = 1/5`.
    pub fn candidate_06_bypass() -> Self {
        Self {
            inner_fraction: 0.2,
            ..Self::seed_bypass()
        }
    }

    /// Wave01 selected candidate `#03` (`3031cf0c...`): `recycle_dimension = 2`,
    /// `refresh = every-shift`, `inner_fraction = 1/10`.
    pub fn candidate_03_transport() -> Self {
        Self {
            recycle_dimension: 2,
            ..Self::seed_bypass()
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.recycle_dimension > 16 {
            return Err(CoreError::InvalidInput(
                "KrylovTransportConfig recycle_dimension must be <= 16".into(),
            ));
        }
        if !(self.inner_fraction.is_finite()
            && self.inner_fraction > 0.0
            && self.inner_fraction < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "KrylovTransportConfig inner_fraction must lie in (0, 1)".into(),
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

/// Telemetry emitted by [`KrylovTransportImexLinear`].
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct KrylovTransportStats {
    pub recycle_dimension: usize,
    pub inner_fraction: f64,
    pub prepares: u64,
    pub refreshes: u64,
    pub gmres_bypass_calls: u64,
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

struct Wave01ShiftedOp<'a> {
    dimension: usize,
    t: f64,
    shift: f64,
    apply_l: ApplyLFnRef<'a>,
    token: u64,
}

impl LinearOperator for Wave01ShiftedOp<'_> {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.dimension || y.len() != self.dimension {
            return Err(CoreError::Dimension(
                "Wave01ShiftedOp shape mismatch".into(),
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

/// Carried physical basis `U` and exact fixed-L images `V = L U` for positive `recycle_dimension`.
/// Completely absent (`Option::None`, 0 bytes) when `recycle_dimension == 0`.
struct TransportCarry {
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
    gmres_ws: GmresWorkspace,
}

impl TransportCarry {
    fn new(n: usize, cap: usize, gmres_restart: usize) -> CoreResult<Self> {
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
        Ok(Self {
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
            gmres_ws,
        })
    }

    fn bytes(&self) -> usize {
        let n = self.x0.len();
        (4 * self.cap * n + self.cap * self.cap + 6 * n) * size_of::<f64>()
    }

    fn reset(&mut self) {
        self.rank = 0;
        self.next_slot = 0;
        self.active_cols.clear();
        self.qr_valid = false;
    }

    /// Rebuild `C_j = U_j - shift * V_j` and MGS-QR `C = Q R` on every shift prepare.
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

/// Wave01 `KRYLOV_TRANSPORT` linear backend implementing [`ImexStiffLinear`].
///
/// - `recycle_dimension == 0` (`seed`, `#06`): explicit non-recycling `solve_gmres` bypass
///   with permanently zero carried basis/image (`carried_bytes == 0`, `refreshes == 0`).
/// - `recycle_dimension > 0` (`#03`): physical basis/image transport `W_sigma U = U - sigma L U`
///   with `every-shift` QR refresh and live operator residual verification.
pub struct KrylovTransportImexLinear {
    dimension: usize,
    time_independent: bool,
    apply_l_fn: LinearJvpFn,
    config: KrylovTransportConfig,
    prepared_t: f64,
    prepared_shift: f64,
    prepared_token: u64,
    prepared_ready: bool,
    first_solve_after_prepare: bool,
    carry: Option<TransportCarry>,
    stats: KrylovTransportStats,
}

impl KrylovTransportImexLinear {
    pub fn new(
        dimension: usize,
        time_independent: bool,
        apply_l_fn: LinearJvpFn,
        config: KrylovTransportConfig,
    ) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "KrylovTransportImexLinear dimension must be positive".into(),
            ));
        }
        config.validate()?;
        if !time_independent || dimension > 8192 {
            return Err(CoreError::InvalidInput(
                "KRYLOV_TRANSPORT requires immutable time-independent L and dimension <= 8192"
                    .into(),
            ));
        }
        let carry = if config.recycle_dimension > 0 {
            Some(TransportCarry::new(
                dimension,
                config.recycle_dimension,
                config.gmres.restart,
            )?)
        } else {
            None
        };
        let carried_bytes = carry.as_ref().map_or(0, TransportCarry::bytes);
        let workspace_bytes = carry.as_ref().map_or(0, |c| c.gmres_ws.retained_bytes());
        Ok(Self {
            dimension,
            time_independent,
            apply_l_fn,
            prepared_t: 0.0,
            prepared_shift: 0.0,
            prepared_token: next_wave01_token(),
            prepared_ready: false,
            first_solve_after_prepare: false,
            stats: KrylovTransportStats {
                recycle_dimension: config.recycle_dimension,
                inner_fraction: config.inner_fraction,
                carried_bytes,
                workspace_bytes,
                ..Default::default()
            },
            config,
            carry,
        })
    }

    /// Drop carried basis/images and shift readiness when the caller changes operator epoch.
    pub fn invalidate_operator_epoch(&mut self) {
        if let Some(carry) = self.carry.as_mut() {
            carry.reset();
        }
        self.prepared_ready = false;
        self.first_solve_after_prepare = false;
        self.stats.carried_rank = 0;
        self.stats.invalidations += 1;
    }

    /// Reset operational telemetry counters while preserving carried basis/images and workspace.
    pub fn reset_stats(&mut self) {
        self.stats = KrylovTransportStats {
            recycle_dimension: self.config.recycle_dimension,
            inner_fraction: self.config.inner_fraction,
            carried_rank: self.carry.as_ref().map_or(0, |c| c.rank),
            carried_bytes: self.carry.as_ref().map_or(0, TransportCarry::bytes),
            workspace_bytes: self
                .carry
                .as_ref()
                .map_or(0, |c| c.gmres_ws.retained_bytes()),
            ..Default::default()
        };
    }

    pub fn stats(&self) -> KrylovTransportStats {
        self.stats
    }

    pub fn config(&self) -> &KrylovTransportConfig {
        &self.config
    }
}

impl ImexStiffLinear for KrylovTransportImexLinear {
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
                "KrylovTransportImexLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "KrylovTransportImexLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        counters.linear_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        (self.apply_l_fn)(t, y, out)?;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "KrylovTransportImexLinear::apply_l output contains NaN/Inf".into(),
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
                "KrylovTransportImexLinear::prepare_shifted requires finite t and shift >= 0"
                    .into(),
            ));
        }
        self.prepared_t = t;
        self.prepared_shift = shift;
        self.prepared_token = next_wave01_token();
        self.prepared_ready = true;
        self.first_solve_after_prepare = true;
        self.stats.prepares += 1;

        // Strictly inactive at recycle_dimension == 0 (no carry, no refresh/probe).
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
                "KrylovTransportImexLinear::solve_shifted_into called before prepare_shifted"
                    .into(),
            ));
        }
        if rhs.len() != self.dimension || u.len() != self.dimension {
            return Err(CoreError::Dimension(
                "KrylovTransportImexLinear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "KrylovTransportImexLinear::solve_shifted_into RHS contains NaN/Inf".into(),
            ));
        }

        let op = Wave01ShiftedOp {
            dimension: self.dimension,
            t: self.prepared_t,
            shift: self.prepared_shift,
            apply_l: &*self.apply_l_fn,
            token: self.prepared_token,
        };
        let identity = IdentityPreconditioner::new(self.dimension);
        let stage_cfg = GmresConfig {
            atol: tol,
            rtol: 0.0,
            ..self.config.gmres.clone()
        };

        // Explicit non-recycling solve_gmres bypass for recycle_dimension == 0 (seed and #06).
        let Some(carry) = self.carry.as_mut() else {
            self.stats.gmres_bypass_calls += 1;
            let report = solve_gmres(&op, &identity, rhs, None, &stage_cfg, counters)?;
            if !(report.residual_norm.is_finite() && report.residual_norm <= tol) {
                return Err(CoreError::LinearSolve(format!(
                    "KrylovTransport bypass GMRES residual {:.3e} exceeds tolerance {:.3e}",
                    report.residual_norm, tol
                )));
            }
            u.copy_from_slice(&report.x);
            return Ok(());
        };

        // Positive recycle_dimension path: physical image transport W_sigma U = U - sigma L U.
        self.stats.transport_solves += 1;
        let first_after_prepare = std::mem::take(&mut self.first_solve_after_prepare);
        let n = self.dimension;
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
                        // Live operator residual integrity check on first solve of each shift.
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
                            // Use live W_sigma x0 on first solve after prepare; transported estimate
                            // only as a pre-screen on later stages before live true-residual GMRES.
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
                                // Already verified against exact live operator W_sigma x0.
                                self.stats.projection_exact_exits += 1;
                                counters.recycle_projection_calls += 1;
                                counters.linear_solves += 1;
                                u.copy_from_slice(&carry.x0);
                                self.stats.workspace_bytes = carry.gmres_ws.retained_bytes();
                                return Ok(());
                            }
                            if r0_norm.is_finite() && r0_norm < rhs_norm {
                                // Pass x0 directly into solve_gmres_into so GMRES computes the
                                // exact live true residual rhs - W_sigma x0 (exiting in 0 iters
                                // if live ||rhs - W_sigma x0||_2 <= tol) and certifies final live
                                // ||rhs - W_sigma u||_2 <= tol before returning.
                                let report = solve_gmres_into(
                                    &op,
                                    &identity,
                                    rhs,
                                    Some(&carry.x0),
                                    &stage_cfg,
                                    None,
                                    u,
                                    &mut carry.gmres_ws,
                                    GmresCapacity::unbounded(),
                                    counters,
                                )?;
                                if !(report.residual_norm.is_finite()
                                    && report.residual_norm <= tol)
                                {
                                    return Err(CoreError::LinearSolve(format!(
                                        "KrylovTransport warmstart GMRES residual {:.3e} exceeds {:.3e}",
                                        report.residual_norm, tol
                                    )));
                                }
                                counters.recycle_projection_calls += 1;
                                self.stats.workspace_bytes = carry.gmres_ws.retained_bytes();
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
                &mut carry.gmres_ws,
                GmresCapacity::unbounded(),
                counters,
            )?;
            if !(report.residual_norm.is_finite() && report.residual_norm <= tol) {
                return Err(CoreError::LinearSolve(format!(
                    "KrylovTransport GMRES residual {:.3e} exceeds {:.3e}",
                    report.residual_norm, tol
                )));
            }
            self.stats.workspace_bytes = carry.gmres_ws.retained_bytes();
        }

        // Update physical orthonormal basis U and exact image V = L U when filling capacity
        // or refreshing after a shift change (never immediately after detecting a mutated-L fault).
        if !operator_mismatch_invalidated && (carry.rank < carry.cap || first_after_prepare) {
            carry.cand.copy_from_slice(u);
            let u_norm = safe_l2(&carry.cand);
            if u_norm.is_finite() && u_norm > 1e-14 {
                let slot = if carry.rank < carry.cap {
                    carry.rank
                } else {
                    carry.next_slot % carry.cap
                };
                // Orthogonalize against retained columns (excluding the slot being overwritten).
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
