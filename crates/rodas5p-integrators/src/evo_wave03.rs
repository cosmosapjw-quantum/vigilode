//! Opt-in VIGILODE-EVO-v1.0 wave03 native consumers:
//! - `DENSE_DEFECT` (`DenseDefectRunner` + `RequestedDenseDefectSink`): requested-only RODAS5P
//!   quartic dense readout (`retained_segments == 0`, `output_can_clip_steps == false`) with
//!   W-filtered interior defect probes at `{1/3, 2/3}` (`#08 DD-08`) vs `{1/2}` (`DD-seed`) vs
//!   off (`DD-off`) over a reusable `StageLinearSystem`.
//! - `PHI_SOURCE` (`PhiSourceW3Workspace`): 2-stage strong-stiff-order-2 VoC ETD2RK on `c=(0,1)`
//!   (`#03 PS-03`, `action="leja", degree=8, source_order=2`, 2 phi actions/step) vs order-1
//!   `PS-seed`, reusing wave02's certified symmetric Gershgorin & stack-Opitz primitives.
//! - `RESIDUAL_LIFT` (`ResidualLiftW3Workspace`): 1-sweep full-relaxation (`omega=1`) split-L
//!   RODAS5P residual lift (`#04 RL-04`) over `evo_wave01::ResidualLiftWorkspace`, completing
//!   the `sweeps in {0, 1, 2}` Pareto frontier.
//!
//! Research opt-in only. Does not alter VigilODE production defaults or original G0 criteria.

use std::sync::{Arc, Mutex, PoisonError};

use rodas5p_core::{
    CoreError, CoreResult, WorkCounters,
    directed::{
        Interval, add_down, add_up, div_down, div_up, exp_interval, mul_down, mul_up, sqrt_up,
        sub_down, sub_up,
    },
    leja_action::{
        LEJA_RANGE_LIMIT, leja_node_bounds_with_setup_work, leja_points_with_setup_work,
    },
    leja_setup_work::LejaSetupWork,
    polynomial_action::JOINT_PHI_TERMS,
    rodas5p_coefficients, safe_l2, scaled_error_component,
};
use serde::Serialize;

use crate::{
    AdaptiveStepConfig, DriverPartial, ImexSplitProblem, ImexStiffLinear,
    ObservedIntegrationResult, OdeProblem, OutputSchedule, SparseLinearPart, StageLinearSystem,
    evo_wave01::{
        ResidualLiftConfig, ResidualLiftResult, ResidualLiftWorkspace, SplitTimeDerivativeFn,
    },
    evo_wave02::{
        PhiSourceResult, PhiSourceStats, PhiStepOutcome, SymmetricSparseSpectrum,
        stack_opitz_divided_differences_certified, validate_symmetric_nonpositive_sparse,
    },
    rodas5p_fast::{StepSink, Workspace, integrate_client},
};

/// Driver identifier for wave03 `DENSE_DEFECT`.
pub const EVO_WAVE03_DENSE_DEFECT_DRIVER_ID: &str = "evo-wave03-dense-defect-rodas5p-v1";
/// Driver identifier for wave03 `PHI_SOURCE` (`PS-03` ETD2RK).
pub const EVO_WAVE03_PHI_SOURCE_DRIVER_ID: &str = "evo-wave03-phi-source-etd2rk-v1";
/// Driver identifier for wave03 `RESIDUAL_LIFT` (`RL-04` 1-sweep).
pub const EVO_WAVE03_RESIDUAL_LIFT_DRIVER_ID: &str = "evo-wave03-residual-lift-1sweep-v1";

pub const MAX_DENSE_PROBES: usize = 3;
const RODAS_STAGES: usize = 8;
const MAX_PHI_DEGREE_CAP: usize = 8;
const PHI_CACHE_SLOTS: usize = 8;

// ============================================================================
// 1. DENSE_DEFECT (`DD-08`, `DD-seed`, `DD-off`)
// ============================================================================

/// Configuration for [`DenseDefectRunner`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DenseDefectConfig {
    pub probe_count: usize,
    pub probe_nodes: [f64; MAX_DENSE_PROBES],
    pub probe_weights: [f64; MAX_DENSE_PROBES],
    pub filter_w: bool,
}

impl DenseDefectConfig {
    /// Ablation control (`DD-off`): zero interior defect probes, identical requested-only quartic storage.
    pub fn ablation_off() -> Self {
        Self {
            probe_count: 0,
            probe_nodes: [0.0; MAX_DENSE_PROBES],
            probe_weights: [0.0; MAX_DENSE_PROBES],
            filter_w: true,
        }
    }

    /// Declared SSOT seed (`6534940c...`): 1 W-filtered probe at `theta = 1/2`, `omega = 1/2`.
    pub fn seed_midpoint_w() -> Self {
        Self {
            probe_count: 1,
            probe_nodes: [0.5, 0.0, 0.0],
            probe_weights: [0.5, 0.0, 0.0],
            filter_w: true,
        }
    }

    /// Wave03 selected candidate `#08` (`b7652010...`): 2 W-filtered probes at `{1/3, 2/3}`, `omega = 1/2`.
    pub fn candidate_08_two_node_w() -> Self {
        Self {
            probe_count: 2,
            probe_nodes: [1.0 / 3.0, 2.0 / 3.0, 0.0],
            probe_weights: [0.5, 0.5, 0.0],
            filter_w: true,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if !self.filter_w {
            return Err(CoreError::InvalidInput(
                "DENSE_DEFECT refuses unfiltered probe mode (diverges O(|z|) in stiff limit)"
                    .into(),
            ));
        }
        if self.probe_count > MAX_DENSE_PROBES {
            return Err(CoreError::InvalidInput(format!(
                "DENSE_DEFECT probe_count {} exceeds MAX_DENSE_PROBES={MAX_DENSE_PROBES}",
                self.probe_count
            )));
        }
        for k in 0..self.probe_count {
            let th = self.probe_nodes[k];
            let om = self.probe_weights[k];
            if !(th.is_finite() && th > 0.0 && th < 1.0) {
                return Err(CoreError::InvalidInput(format!(
                    "DENSE_DEFECT probe node[{k}]={th} must lie strictly in (0, 1)"
                )));
            }
            if !(om.is_finite() && om > 0.0 && om <= 1.0) {
                return Err(CoreError::InvalidInput(format!(
                    "DENSE_DEFECT probe weight[{k}]={om} must lie in (0, 1]"
                )));
            }
        }
        Ok(())
    }
}

/// Telemetry emitted by [`DenseDefectRunner`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct DenseDefectStats {
    pub probe_count: usize,
    pub probe_evaluations: u64,
    pub interior_rhs_calls: u64,
    pub interior_back_solves: u64,
    pub interior_rejections: u64,
    pub max_interior_wrms: f64,
    pub max_defect_l2_majorant: f64,
    pub emitted_samples: usize,
    pub retained_segments: usize,
}

/// Result returned by [`DenseDefectRunner::integrate_sampled_observed`].
#[derive(Clone, Debug)]
pub struct DenseDefectResult {
    pub observed: ObservedIntegrationResult,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub attempts: usize,
    pub stats: DenseDefectStats,
    pub partial: Option<DriverPartial>,
    pub driver: &'static str,
}

/// Evaluate RODAS5P's quartic continuous extension value `p(theta)` and exact time derivative
/// `p'_t(theta)` for `theta in [0, 1]` and `h > 0`.
///
/// Exact identity:
/// `p(theta) = (1 - theta) y_old + theta (y_new + (1 - theta)(d0 + theta(d1 + theta d2)))`
/// `h p'_t(theta) = (y_new - y_old) + (1 - 2 theta) d0 + (2 theta - 3 theta^2) d1 + (3 theta^2 - 4 theta^3) d2`.
#[inline(always)]
pub fn quartic_value_and_derivative_at(
    y_old: f64,
    y_new: f64,
    [d0, d1, d2]: [f64; 3],
    theta: f64,
    h: f64,
) -> (f64, f64) {
    let omt = 1.0 - theta;
    let val = omt * y_old + theta * (y_new + omt * (d0 + theta * (d1 + theta * d2)));
    let delta = y_new - y_old;
    let th2 = theta * theta;
    let th3 = th2 * theta;
    let dp = delta
        + (1.0 - 2.0 * theta) * d0
        + (2.0 * theta - 3.0 * th2) * d1
        + (3.0 * th2 - 4.0 * th3) * d2;
    (val, dp / h)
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

#[inline(always)]
fn eval_quartic_into(
    dense_h: &[[f64; RODAS_STAGES]; 3],
    y_old: &[f64],
    y_new: &[f64],
    u: &[f64],
    theta: f64,
    out: &mut [f64],
) {
    let n = y_old.len();
    let omt = 1.0 - theta;
    for c in 0..n {
        let [d0, d1, d2] = dense_rows_u(dense_h, u, n, c);
        out[c] = omt * y_old[c] + theta * (y_new[c] + omt * (d0 + theta * (d1 + theta * d2)));
    }
}

struct RequestedDenseDefectSink<'a> {
    n: usize,
    dense_h: [[f64; RODAS_STAGES]; 3],
    config: DenseDefectConfig,
    req_times: &'a [f64],
    next_sample: usize,
    last_t: f64,
    last_y: &'a mut [f64],
    probe_state: &'a mut [f64],
    probe_defect: &'a mut [f64],
    out_times: Vec<f64>,
    out_states: Vec<Vec<f64>>,
    stats: DenseDefectStats,
}

impl StepSink for RequestedDenseDefectSink<'_> {
    fn after_attempt(
        &mut self,
        problem: &OdeProblem,
        work: &mut Workspace,
        t: f64,
        y: &[f64],
        h: f64,
        error: f64,
        atol: f64,
        rtol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        if self.config.probe_count == 0 {
            return Ok(error);
        }
        let n = self.n;
        let shift = h * work.gamma;
        let mut worst_eta = 0.0_f64;
        let mut max_raw_defect_l2 = 0.0_f64;

        for k in 0..self.config.probe_count {
            let theta = self.config.probe_nodes[k];
            let omega = self.config.probe_weights[k];
            for (c, &yc) in y.iter().enumerate().take(n) {
                let d = dense_rows_u(&self.dense_h, &work.u, n, c);
                let (val, dp) = quartic_value_and_derivative_at(yc, work.y_new[c], d, theta, h);
                self.probe_state[c] = val;
                self.probe_defect[c] = dp;
            }
            self.stats.interior_rhs_calls += 1;
            problem.eval_rhs_into(
                t + theta * h,
                self.probe_state,
                &mut work.stage_rhs,
                counters,
            )?;
            for (pd, &sr) in self.probe_defect[..n]
                .iter_mut()
                .zip(work.stage_rhs[..n].iter())
            {
                *pd -= sr;
            }
            let raw_l2 = safe_l2(self.probe_defect);
            if raw_l2.is_finite() {
                max_raw_defect_l2 = max_raw_defect_l2.max(omega * h * raw_l2);
            }
            let scale_rhs = omega * h;
            for v in self.probe_defect.iter_mut() {
                *v *= scale_rhs;
            }
            self.stats.interior_back_solves += 1;
            work.solve_auxiliary_into(self.probe_defect, counters)?;

            let mut sum_sq = 0.0_f64;
            for (c, &yc) in y.iter().enumerate().take(n) {
                let atol_c = if work.atol_vector.is_empty() {
                    atol
                } else {
                    work.atol_vector[c]
                };
                let sc = atol_c + rtol * yc.abs().max(work.y_new[c].abs());
                let z = scaled_error_component(self.probe_defect[c] / shift, sc);
                sum_sq += z * z;
            }
            let eta_k = (sum_sq / (n as f64)).sqrt();
            self.stats.probe_evaluations += 1;
            if !eta_k.is_finite() {
                worst_eta = f64::INFINITY;
            } else {
                worst_eta = worst_eta.max(eta_k);
            }
        }

        let seen = error.max(worst_eta);
        if seen <= 1.0 {
            self.stats.max_interior_wrms = self.stats.max_interior_wrms.max(worst_eta);
            self.stats.max_defect_l2_majorant =
                self.stats.max_defect_l2_majorant.max(max_raw_defect_l2);
        } else {
            self.stats.interior_rejections += 1;
        }
        Ok(seen)
    }

    fn accepted(&mut self, work: &Workspace, t_new: f64) {
        let step_h = t_new - self.last_t;
        while self.next_sample < self.req_times.len() {
            let tq = self.req_times[self.next_sample];
            if tq > t_new {
                break;
            }
            let dst = &mut self.out_states[self.next_sample];
            if tq == t_new || step_h <= 0.0 {
                dst.copy_from_slice(&work.y_new);
            } else if tq == self.last_t {
                dst.copy_from_slice(self.last_y);
            } else {
                let theta = ((tq - self.last_t) / step_h).clamp(0.0, 1.0);
                eval_quartic_into(&self.dense_h, self.last_y, &work.y_new, &work.u, theta, dst);
            }
            self.out_times.push(tq);
            self.next_sample += 1;
        }
        self.last_y.copy_from_slice(&work.y_new);
        self.last_t = t_new;
    }
}

/// Reusable runner for wave03 `DENSE_DEFECT` owning preallocated scratch buffers and a
/// recoverable `StageLinearSystem` client (`SparseLuStageClient`).
pub struct DenseDefectRunner {
    dimension: usize,
    gamma: f64,
    dense_h: [[f64; RODAS_STAGES]; 3],
    client: Option<Box<dyn StageLinearSystem>>,
    probe_state: Vec<f64>,
    probe_defect: Vec<f64>,
    probe_rhs: Vec<f64>,
    last_y: Vec<f64>,
    atol_buf: Vec<f64>,
    stats: DenseDefectStats,
}

impl DenseDefectRunner {
    pub fn new(dimension: usize, client: Box<dyn StageLinearSystem>) -> CoreResult<Self> {
        if dimension == 0 || client.dimension() != dimension {
            return Err(CoreError::Dimension(
                "DenseDefectRunner requires positive matching client dimension".into(),
            ));
        }
        let coeffs = rodas5p_coefficients()?;
        let h_mat = &coeffs.dense_h;
        if coeffs.stages() != RODAS_STAGES || h_mat.nrows() != 3 || h_mat.ncols() != RODAS_STAGES {
            return Err(CoreError::Coefficients(
                "RODAS5P dense_h shape mismatch".into(),
            ));
        }
        let mut dense_h = [[0.0; RODAS_STAGES]; 3];
        for (r, row) in dense_h.iter_mut().enumerate() {
            for (j, slot) in row.iter_mut().enumerate() {
                *slot = h_mat[(r, j)];
            }
        }
        Ok(Self {
            dimension,
            gamma: coeffs.gamma,
            dense_h,
            client: Some(client),
            probe_state: vec![0.0; dimension],
            probe_defect: vec![0.0; dimension],
            probe_rhs: vec![0.0; dimension],
            last_y: vec![0.0; dimension],
            atol_buf: vec![0.0; dimension],
            stats: DenseDefectStats::default(),
        })
    }

    pub fn reset_stats(&mut self) {
        self.stats = DenseDefectStats::default();
    }

    pub fn stats(&self) -> DenseDefectStats {
        self.stats
    }

    /// Borrow the owned [`StageLinearSystem`] mutably between runs (e.g. to reset numeric state
    /// on a reused client without dropping symbolic analysis).
    pub fn with_client_mut<R>(
        &mut self,
        f: impl FnOnce(&mut dyn StageLinearSystem) -> R,
    ) -> CoreResult<R> {
        let client = self.client.as_deref_mut().ok_or_else(|| {
            CoreError::InvalidInput("DenseDefectRunner stage client unavailable".into())
        })?;
        Ok(f(client))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &OdeProblem,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &DenseDefectConfig,
        schedule: &OutputSchedule,
    ) -> CoreResult<DenseDefectResult> {
        let n = self.dimension;
        if problem.dimension != n || y0.len() != n {
            return Err(CoreError::Dimension(
                "DenseDefectRunner input dimension mismatch".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "DenseDefectRunner initial state contains NaN/Inf".into(),
            ));
        }
        config.validate()?;
        adaptive.validate()?;
        schedule.validate_span(span.0, span.1)?;
        if !(span.0.is_finite() && span.1.is_finite() && span.1 >= span.0) {
            return Err(CoreError::InvalidInput(
                "DenseDefectRunner requires finite forward span".into(),
            ));
        }

        let req_times = schedule.times();
        let q_len = req_times.len();
        if span.1 == span.0 {
            let stats = DenseDefectStats {
                probe_count: config.probe_count,
                emitted_samples: q_len,
                retained_segments: 0,
                ..Default::default()
            };
            self.stats = stats;
            return Ok(DenseDefectResult {
                observed: ObservedIntegrationResult {
                    t: req_times.to_vec(),
                    y: vec![y0.to_vec(); q_len],
                    counters: WorkCounters::default(),
                    success: true,
                    message: "empty span".into(),
                    output_clipped_steps: 0,
                    internal_steps: 0,
                },
                accepted_steps: 0,
                rejected_steps: 0,
                attempts: 0,
                stats,
                partial: None,
                driver: EVO_WAVE03_DENSE_DEFECT_DRIVER_ID,
            });
        }

        let client = self.client.take().ok_or_else(|| {
            CoreError::InvalidInput("DenseDefectRunner stage client unavailable".into())
        })?;

        self.atol_buf.fill(adaptive.atol);
        self.last_y.copy_from_slice(y0);

        let mut out_times = Vec::with_capacity(q_len);
        let mut out_states: Vec<Vec<f64>> = (0..q_len).map(|_| vec![0.0; n]).collect();
        let mut next_sample = 0usize;
        if q_len > 0 && req_times[0] == span.0 {
            out_times.push(req_times[0]);
            out_states[0].copy_from_slice(y0);
            next_sample = 1;
        }

        let span_sched = OutputSchedule::new(vec![span.0, span.1])?;
        let mut sink = RequestedDenseDefectSink {
            n,
            dense_h: self.dense_h,
            config: *config,
            req_times,
            next_sample,
            last_t: span.0,
            last_y: &mut self.last_y,
            probe_state: &mut self.probe_state,
            probe_defect: &mut self.probe_defect,
            out_times,
            out_states,
            stats: DenseDefectStats {
                probe_count: config.probe_count,
                retained_segments: 0,
                ..Default::default()
            },
        };

        struct ReturningStageClient {
            inner: Option<Box<dyn StageLinearSystem>>,
            slot: Arc<Mutex<Option<Box<dyn StageLinearSystem>>>>,
        }
        impl Drop for ReturningStageClient {
            fn drop(&mut self) {
                if let Some(c) = self.inner.take() {
                    *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(c);
                }
            }
        }
        impl StageLinearSystem for ReturningStageClient {
            fn dimension(&self) -> usize {
                self.inner
                    .as_ref()
                    .expect("stage client present")
                    .dimension()
            }
            fn linearize(
                &mut self,
                problem: &OdeProblem,
                t: f64,
                y: &[f64],
                counters: &mut WorkCounters,
            ) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("stage client present")
                    .linearize(problem, t, y, counters)
            }
            fn begin_attempt(&mut self, t: f64, y: &[f64], h: f64) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("stage client present")
                    .begin_attempt(t, y, h)
            }
            fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("stage client present")
                    .factor(inv_h_gamma, counters)
            }
            fn solve_in_place(
                &mut self,
                b: &mut [f64],
                counters: &mut WorkCounters,
            ) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("stage client present")
                    .solve_in_place(b, counters)
            }
        }

        let slot: Arc<Mutex<Option<Box<dyn StageLinearSystem>>>> = Arc::new(Mutex::new(None));
        let wrapped = Box::new(ReturningStageClient {
            inner: Some(client),
            slot: slot.clone(),
        });

        let res = integrate_client(
            problem,
            wrapped,
            span,
            y0,
            adaptive,
            &span_sched,
            &self.atol_buf,
            &mut sink,
        );
        match res {
            Ok((fast, partial, returned_wrapper)) => {
                drop(returned_wrapper);
                self.client = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
                let emitted = sink.out_times.len();
                sink.out_states.truncate(emitted);
                sink.stats.emitted_samples = emitted;
                sink.stats.retained_segments = 0;
                self.stats = sink.stats;
                let complete = fast.observed.success && emitted == q_len;
                let observed = ObservedIntegrationResult {
                    t: sink.out_times,
                    y: sink.out_states,
                    counters: fast.observed.counters,
                    success: complete,
                    message: fast.observed.message,
                    output_clipped_steps: fast.observed.output_clipped_steps,
                    internal_steps: fast.observed.internal_steps,
                };
                Ok(DenseDefectResult {
                    observed,
                    accepted_steps: fast.accepted_steps,
                    rejected_steps: fast.rejected_steps,
                    attempts: fast.attempts,
                    stats: sink.stats,
                    partial,
                    driver: EVO_WAVE03_DENSE_DEFECT_DRIVER_ID,
                })
            }
            Err(err) => {
                self.client = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
                Err(err)
            }
        }
    }

    /// Execute one hot-loop linearize + factor + probe + requested-output pass directly on the
    /// preallocated runner buffers (zero heap allocations after 1 warmup refactorization).
    #[allow(clippy::too_many_arguments)]
    pub fn probe_and_emit_hot_loop_for_vg1(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y_old: &[f64],
        y_new: &[f64],
        u_stages: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        config: &DenseDefectConfig,
        theta_emit: f64,
        out_emit: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        let n = self.dimension;
        if !(h.is_finite() && h > 0.0) {
            return Err(CoreError::InvalidInput(
                "vg1 probe requires finite positive h".into(),
            ));
        }
        if y_old.len() != n
            || y_new.len() != n
            || u_stages.len() != RODAS_STAGES * n
            || out_emit.len() != n
        {
            return Err(CoreError::Dimension("vg1 probe shape mismatch".into()));
        }
        config.validate()?;
        let client = self.client.as_mut().ok_or_else(|| {
            CoreError::InvalidInput("DenseDefectRunner stage client unavailable".into())
        })?;
        let shift = h * self.gamma;
        client.linearize(problem, t, y_old, counters)?;
        client.factor(1.0 / shift, counters)?;

        let mut worst_eta = 0.0_f64;
        for k in 0..config.probe_count {
            let theta = config.probe_nodes[k];
            let omega = config.probe_weights[k];
            for c in 0..n {
                let d = dense_rows_u(&self.dense_h, u_stages, n, c);
                let (val, dp) = quartic_value_and_derivative_at(y_old[c], y_new[c], d, theta, h);
                self.probe_state[c] = val;
                self.probe_defect[c] = dp;
            }
            problem.eval_rhs_into(
                t + theta * h,
                &self.probe_state,
                &mut self.probe_rhs,
                counters,
            )?;
            let scale_rhs = omega * h;
            for c in 0..n {
                self.probe_defect[c] = scale_rhs * (self.probe_defect[c] - self.probe_rhs[c]);
            }
            client.solve_in_place(&mut self.probe_defect, counters)?;
            let mut sum_sq = 0.0_f64;
            for c in 0..n {
                let sc = atol + rtol * y_old[c].abs().max(y_new[c].abs());
                let z = scaled_error_component(self.probe_defect[c] / shift, sc);
                sum_sq += z * z;
            }
            let eta_k = (sum_sq / (n as f64)).sqrt();
            worst_eta = worst_eta.max(eta_k);
        }
        eval_quartic_into(&self.dense_h, y_old, y_new, u_stages, theta_emit, out_emit);
        Ok(worst_eta)
    }
}

// ============================================================================
// 2. PHI_SOURCE (`PS-03` Strong-Stiff-Order-2 VoC ETD2RK vs `PS-seed`)
// ============================================================================

/// Configuration for [`PhiSourceW3Workspace`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PhiSourceW3Config {
    pub degree_cap: usize,
    pub source_order: usize,
    pub phi_budget_fraction: f64,
}

impl PhiSourceW3Config {
    /// Declared SSOT seed (`e82d46af...`): `action="leja", degree=8, source_order=1`.
    pub fn seed_order1() -> Self {
        Self {
            degree_cap: 8,
            source_order: 1,
            phi_budget_fraction: 0.25,
        }
    }

    /// Wave03 selected candidate `#03` (`257cca5a...`): `action="leja", degree=8, source_order=2`.
    pub fn candidate_03_order2() -> Self {
        Self {
            degree_cap: 8,
            source_order: 2,
            phi_budget_fraction: 0.25,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.degree_cap == 0 || self.degree_cap > MAX_PHI_DEGREE_CAP {
            return Err(CoreError::InvalidInput(format!(
                "PhiSourceW3Config degree_cap must lie in 1..={MAX_PHI_DEGREE_CAP}"
            )));
        }
        if self.source_order != 1 && self.source_order != 2 {
            return Err(CoreError::InvalidInput(
                "PhiSourceW3Config source_order must be 1 (PS-seed) or 2 (PS-03)".into(),
            ));
        }
        if !(self.phi_budget_fraction.is_finite()
            && self.phi_budget_fraction > 0.0
            && self.phi_budget_fraction <= 1.0)
        {
            return Err(CoreError::InvalidInput(
                "PhiSourceW3Config phi_budget_fraction must lie in (0, 1]".into(),
            ));
        }
        Ok(())
    }
}

// Post-C9 subnormal-product-safe inline directed arithmetic helpers (matching directed.rs & evo_wave02.rs).
const EXACT_FMA_FLOOR: f64 = 1.0e-289;

#[inline(always)]
fn two_sum_err(a: f64, b: f64, s: f64) -> f64 {
    let bb = s - a;
    (a - (s - bb)) + (b - bb)
}

#[inline(always)]
fn add_up_inl(a: f64, b: f64) -> f64 {
    let s = a + b;
    if two_sum_err(a, b, s) > 0.0 {
        s.next_up()
    } else {
        s
    }
}

#[inline(always)]
fn add_down_inl(a: f64, b: f64) -> f64 {
    let s = a + b;
    if two_sum_err(a, b, s) < 0.0 {
        s.next_down()
    } else {
        s
    }
}

#[inline(always)]
fn sub_up_inl(a: f64, b: f64) -> f64 {
    add_up_inl(a, -b)
}

#[inline(always)]
fn sub_down_inl(a: f64, b: f64) -> f64 {
    add_down_inl(a, -b)
}

#[inline(always)]
fn mul_up_inl(a: f64, b: f64) -> f64 {
    let p = a * b;
    if p == 0.0 && (a == 0.0 || b == 0.0) {
        return 0.0;
    }
    if p.abs() < EXACT_FMA_FLOOR {
        return p.next_up();
    }
    if a.mul_add(b, -p) > 0.0 {
        p.next_up()
    } else {
        p
    }
}

#[inline(always)]
fn mul_down_inl(a: f64, b: f64) -> f64 {
    let p = a * b;
    if p == 0.0 && (a == 0.0 || b == 0.0) {
        return 0.0;
    }
    if p.abs() < EXACT_FMA_FLOOR {
        return p.next_down();
    }
    if a.mul_add(b, -p) < 0.0 {
        p.next_down()
    } else {
        p
    }
}

#[inline(always)]
fn div_up_inl(a: f64, b: f64) -> f64 {
    let q = a / b;
    if q == 0.0 && a == 0.0 {
        return 0.0;
    }
    if q.abs() < EXACT_FMA_FLOOR || (q * b).abs() < EXACT_FMA_FLOOR {
        return q.next_up();
    }
    let r = (-q).mul_add(b, a);
    if (b > 0.0 && r > 0.0) || (b < 0.0 && r < 0.0) {
        q.next_up()
    } else {
        q
    }
}

#[inline(always)]
fn div_down_inl(a: f64, b: f64) -> f64 {
    let q = a / b;
    if q == 0.0 && a == 0.0 {
        return 0.0;
    }
    if q.abs() < EXACT_FMA_FLOOR || (q * b).abs() < EXACT_FMA_FLOOR {
        return q.next_down();
    }
    let r = (-q).mul_add(b, a);
    if (b > 0.0 && r < 0.0) || (b < 0.0 && r > 0.0) {
        q.next_down()
    } else {
        q
    }
}

#[inline(always)]
fn cert_l2_upper(v: &[f64]) -> CoreResult<f64> {
    let mut acc = 0.0_f64;
    for &x in v {
        let ax = x.abs();
        acc = add_up_inl(acc, mul_up_inl(ax, ax));
    }
    if !acc.is_finite() {
        return Err(CoreError::NonFinite("cert_l2_upper overflow".into()));
    }
    sqrt_up(acc)
}

#[inline(always)]
fn interval_distance_upper(point: f64, enc: Interval) -> CoreResult<f64> {
    if !(point.is_finite() && enc.lo.is_finite() && enc.hi.is_finite()) {
        return Err(CoreError::NonFinite(
            "interval_distance_upper received NaN/Inf".into(),
        ));
    }
    let d = sub_up_inl(enc.hi, point)
        .max(0.0)
        .max(sub_up_inl(point, enc.lo).max(0.0));
    if !d.is_finite() {
        return Err(CoreError::NonFinite(
            "interval_distance_upper overflow".into(),
        ));
    }
    Ok(d)
}

#[inline(always)]
fn enlarge_scale_for_support(a: f64, b: f64, center: f64, mut scale: f64) -> CoreResult<f64> {
    if scale > 0.0 {
        while sub_down(center, mul_up(2.0, scale)?)? > a || add_up(center, mul_up(2.0, scale)?)? < b
        {
            scale = scale.next_up();
        }
        loop {
            let half_lo = div_down(sub_down(a, center)?, scale)?;
            let half_hi = div_up(sub_up(b, center)?, scale)?;
            if half_lo >= -2.0 && half_hi <= 2.0 {
                break;
            }
            scale = scale.next_up();
            if !scale.is_finite() {
                return Err(CoreError::NonFinite("Leja scale overflow".into()));
            }
        }
    }
    Ok(scale)
}

#[inline(always)]
fn csc_matvec_unchecked(
    n: usize,
    col_ptr: &[usize],
    row_idx: &[usize],
    values: &[f64],
    x: &[f64],
    out: &mut [f64],
) {
    out[..n].fill(0.0);
    for (j, &xj) in x.iter().enumerate().take(n) {
        if xj == 0.0 {
            continue;
        }
        for k in col_ptr[j]..col_ptr[j + 1] {
            out[row_idx[k]] += values[k] * xj;
        }
    }
}

#[inline(always)]
fn csc_matvec_interval_into(
    n: usize,
    col_ptr: &[usize],
    row_idx: &[usize],
    values: &[f64],
    x: &[f64],
    out_lo: &mut [f64],
    out_hi: &mut [f64],
) -> CoreResult<()> {
    out_lo[..n].fill(0.0);
    out_hi[..n].fill(0.0);
    for (j, &xj) in x.iter().enumerate().take(n) {
        if xj == 0.0 {
            continue;
        }
        for k in col_ptr[j]..col_ptr[j + 1] {
            let i = row_idx[k];
            let v = values[k];
            out_lo[i] = add_down_inl(out_lo[i], mul_down_inl(v, xj));
            out_hi[i] = add_up_inl(out_hi[i], mul_up_inl(v, xj));
        }
    }
    if !out_lo[..n].iter().all(|v| v.is_finite()) || !out_hi[..n].iter().all(|v| v.is_finite()) {
        return Err(CoreError::NonFinite(
            "sparse CSC interval matvec overflow".into(),
        ));
    }
    Ok(())
}

#[inline(always)]
fn scalar_phi_exact_interval(z: f64) -> CoreResult<([f64; 4], [f64; 4])> {
    if z == 0.0 {
        return Ok(([1.0, 1.0, 0.5, 1.0 / 6.0], [0.0, 0.0, 0.0, 1.0e-16]));
    }
    let (d, dr) = stack_opitz_divided_differences_certified(z, 0.0, 0)?;
    Ok((
        [d[0][0], d[0][1], d[0][2], d[0][3]],
        [dr[0][0], dr[0][1], dr[0][2], dr[0][3]],
    ))
}

#[derive(Clone, Copy)]
struct StackLejaSlotW3 {
    valid: bool,
    h_bits: u64,
    center: f64,
    scale: f64,
    derivative_exp: f64,
    d: [[f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
    d_rad: [[f64; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
}

impl Default for StackLejaSlotW3 {
    fn default() -> Self {
        Self {
            valid: false,
            h_bits: 0,
            center: 0.0,
            scale: 0.0,
            derivative_exp: 1.0,
            d: [[0.0; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
            d_rad: [[0.0; JOINT_PHI_TERMS]; MAX_PHI_DEGREE_CAP + 1],
        }
    }
}

/// Zero-hot-loop-allocation workspace for wave03 `PHI_SOURCE` (`PS-03` ETD2RK vs `PS-seed` ETD1).
pub struct PhiSourceW3Workspace {
    dimension: usize,
    config: PhiSourceW3Config,
    spectrum: SymmetricSparseSpectrum,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
    xi: [f64; MAX_PHI_DEGREE_CAP + 1],
    node_bounds: [f64; MAX_PHI_DEGREE_CAP + 1],
    suffix_bounds: [[f64; MAX_PHI_DEGREE_CAP + 1]; MAX_PHI_DEGREE_CAP + 1],
    cache: [StackLejaSlotW3; PHI_CACHE_SLOTS],
    cache_next: usize,
    cur: [Vec<f64>; 3],
    prod: [Vec<f64>; 3],
    prod_lo: [Vec<f64>; 3],
    prod_hi: [Vec<f64>; 3],
    sums: [Vec<f64>; 3],
    sums_lo: [Vec<f64>; 3],
    sums_hi: [Vec<f64>; 3],
    out_lo: Vec<f64>,
    out_hi: Vec<f64>,
    local_defect: Vec<f64>,
    y_old_step: Vec<f64>,
    y2: Vec<f64>,
    n1: Vec<f64>,
    n2: Vec<f64>,
    diff_buf: Vec<f64>,
    err_buf: Vec<f64>,
    y_dense: Vec<f64>,
    stats: PhiSourceStats,
}

impl PhiSourceW3Workspace {
    pub fn new(lp: &SparseLinearPart, config: PhiSourceW3Config) -> CoreResult<Self> {
        config.validate()?;
        let spectrum = validate_symmetric_nonpositive_sparse(lp)?;
        let n = spectrum.dimension;
        let mut setup = LejaSetupWork::default();
        let pts = leja_points_with_setup_work(&mut setup);
        let nb = leja_node_bounds_with_setup_work(&mut setup);
        let mut xi = [0.0_f64; MAX_PHI_DEGREE_CAP + 1];
        let mut node_bounds = [0.0_f64; MAX_PHI_DEGREE_CAP + 1];
        xi.copy_from_slice(&pts[..=MAX_PHI_DEGREE_CAP]);
        node_bounds.copy_from_slice(&nb[..=MAX_PHI_DEGREE_CAP]);
        let mut suffix_bounds = [[0.0_f64; MAX_PHI_DEGREE_CAP + 1]; MAX_PHI_DEGREE_CAP + 1];
        for (start, row) in suffix_bounds.iter_mut().enumerate() {
            let mut prod = 1.0_f64;
            row[start] = 1.0;
            for j in (start + 1)..=MAX_PHI_DEGREE_CAP {
                let factor = add_up(2.0, xi[j - 1].abs())?;
                prod = mul_up(prod, factor)?;
                row[j] = prod;
            }
        }
        let stats = PhiSourceStats {
            degree_cap: config.degree_cap,
            source_order: config.source_order,
            spectral_lambda: spectrum.lambda_min_neg,
            spectral_rho: spectrum.rho_max_neg,
            ..Default::default()
        };
        Ok(Self {
            dimension: n,
            config,
            spectrum,
            col_ptr: lp.col_ptr.clone(),
            row_idx: lp.row_idx.clone(),
            values: lp.values.clone(),
            xi,
            node_bounds,
            suffix_bounds,
            cache: [StackLejaSlotW3::default(); PHI_CACHE_SLOTS],
            cache_next: 0,
            cur: std::array::from_fn(|_| vec![0.0; n]),
            prod: std::array::from_fn(|_| vec![0.0; n]),
            prod_lo: std::array::from_fn(|_| vec![0.0; n]),
            prod_hi: std::array::from_fn(|_| vec![0.0; n]),
            sums: std::array::from_fn(|_| vec![0.0; n]),
            sums_lo: std::array::from_fn(|_| vec![0.0; n]),
            sums_hi: std::array::from_fn(|_| vec![0.0; n]),
            out_lo: vec![0.0; n],
            out_hi: vec![0.0; n],
            local_defect: vec![0.0; n],
            y_old_step: vec![0.0; n],
            y2: vec![0.0; n],
            n1: vec![0.0; n],
            n2: vec![0.0; n],
            diff_buf: vec![0.0; n],
            err_buf: vec![0.0; n],
            y_dense: vec![0.0; n],
            stats,
        })
    }

    pub fn spectrum(&self) -> SymmetricSparseSpectrum {
        self.spectrum
    }

    pub fn reset_stats(&mut self) {
        self.stats = PhiSourceStats {
            degree_cap: self.config.degree_cap,
            source_order: self.config.source_order,
            spectral_lambda: self.spectrum.lambda_min_neg,
            spectral_rho: self.spectrum.rho_max_neg,
            ..Default::default()
        };
    }

    pub fn stats(&self) -> PhiSourceStats {
        self.stats
    }

    fn get_or_compute_leja_slot(
        &mut self,
        h: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<usize> {
        let bits = h.to_bits();
        for (idx, slot) in self.cache.iter().enumerate() {
            if slot.valid && slot.h_bits == bits {
                self.stats.phi_cache_hits += 1;
                return Ok(idx);
            }
        }
        let a = -mul_up(h, self.spectrum.rho_max_neg)?;
        let b = -mul_down(h, self.spectrum.lambda_min_neg)?;
        if -a > LEJA_RANGE_LIMIT {
            return Err(CoreError::InvalidInput(format!(
                "PHI_SOURCE h*rho = {:e} exceeds LEJA_RANGE_LIMIT={LEJA_RANGE_LIMIT}",
                -a
            )));
        }
        let center = (0.5 * (a + b)).min(0.0);
        let raw_scale = div_up(sub_up(b, a)?, 4.0)?;
        let scale = enlarge_scale_for_support(a, b, center, raw_scale)?;
        let support_hi = add_up(center, mul_up(2.0, scale)?)?;
        let derivative_exp = exp_interval(b.max(support_hi).max(0.0))?.hi;
        let (d, d_rad) =
            stack_opitz_divided_differences_certified(center, scale, self.config.degree_cap)?;
        counters.poly_coefficient_setups += 1;
        self.stats.phi_coeff_setups += 1;
        let idx = self.cache_next;
        self.cache_next = (self.cache_next + 1) % PHI_CACHE_SLOTS;
        self.cache[idx] = StackLejaSlotW3 {
            valid: true,
            h_bits: bits,
            center,
            scale,
            derivative_exp,
            d,
            d_rad,
        };
        Ok(idx)
    }

    fn record_bounds(&mut self, b: [f64; 4]) -> CoreResult<f64> {
        let total = add_up(b[0], add_up(b[1], add_up(b[2], b[3])?)?)?;
        self.stats.max_truncation_bound = self.stats.max_truncation_bound.max(b[0]);
        self.stats.max_divided_difference_bound = self.stats.max_divided_difference_bound.max(b[1]);
        self.stats.max_recurrence_bound = self.stats.max_recurrence_bound.max(b[2]);
        self.stats.max_summation_bound = self.stats.max_summation_bound.max(b[3]);
        self.stats.max_total_phi_bound = self.stats.max_total_phi_bound.max(total);
        Ok(total)
    }

    #[allow(clippy::needless_range_loop)]
    fn run_preloaded_phi(
        &mut self,
        h: f64,
        present: [bool; 3],
        scales: [f64; 3],
        same_vec: bool,
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.stats.phi_actions += 1;
        let mut active_cols = [false; 3];
        let mut active_count = 0usize;
        if same_vec {
            if present[0]
                && scales.iter().any(|&s| s != 0.0)
                && self.cur[0][..n].iter().any(|&x| x != 0.0)
            {
                active_cols[0] = true;
                active_count = 1;
            }
        } else {
            for k in 0..3 {
                if present[k] && scales[k] != 0.0 && self.cur[k][..n].iter().any(|&x| x != 0.0) {
                    active_cols[k] = true;
                    active_count += 1;
                }
            }
        }
        if active_count == 0 {
            out[..n].fill(0.0);
            return Ok([0.0; 4]);
        }

        let is_scalar = h == 0.0
            || self.spectrum.rho_max_neg == 0.0
            || self.spectrum.lambda_min_neg == self.spectrum.rho_max_neg;
        if is_scalar {
            let a = -mul_up(h, self.spectrum.rho_max_neg)?;
            let b = -mul_down(h, self.spectrum.lambda_min_neg)?;
            let z = if h == 0.0 || self.spectrum.rho_max_neg == 0.0 {
                0.0
            } else {
                b
            };
            let (phi_s, phi_rad) = scalar_phi_exact_interval(z)?;
            let interval_width = sub_up(b, a)?;
            let derivative_exp = exp_interval(b.max(0.0))?.hi;
            let scalar_facts = [1.0_f64, 2.0, 6.0];
            counters.poly_coefficient_setups += 1;
            out[..n].fill(0.0);
            self.out_lo[..n].fill(0.0);
            self.out_hi[..n].fill(0.0);
            let mut t2 = 0.0_f64;
            for k in 0..3 {
                let col = if same_vec { 0 } else { k };
                if scales[k] == 0.0 || !active_cols[col] {
                    continue;
                }
                let coeff = scales[k] * phi_s[k];
                let c_lo = mul_down(scales[k], phi_s[k])?;
                let c_hi = mul_up(scales[k], phi_s[k])?;
                let w_norm = cert_l2_upper(&self.cur[col][..n])?;
                let d_err = mul_up(phi_rad[k], w_norm)?;
                let width_err = mul_up(
                    derivative_exp,
                    mul_up(div_up(interval_width, scalar_facts[k])?, w_norm)?,
                )?;
                t2 = add_up(t2, mul_up(scales[k].abs(), add_up(d_err, width_err)?)?)?;
                for i in 0..n {
                    let x = self.cur[col][i];
                    out[i] += coeff * x;
                    let p_lo = mul_down(c_lo, x)?.min(mul_down(c_hi, x)?);
                    let p_hi = mul_up(c_lo, x)?.max(mul_up(c_hi, x)?);
                    self.out_lo[i] = add_down(self.out_lo[i], p_lo)?;
                    self.out_hi[i] = add_up(self.out_hi[i], p_hi)?;
                }
            }
            for i in 0..n {
                self.local_defect[i] = interval_distance_upper(
                    out[i],
                    Interval::new(self.out_lo[i], self.out_hi[i])?,
                )?;
            }
            let t4 = cert_l2_upper(&self.local_defect[..n])?;
            return Ok([0.0, t2, 0.0, t4]);
        }

        let deg_cap = self.config.degree_cap;
        let slot_idx = self.get_or_compute_leja_slot(h, counters)?;
        let slot = self.cache[slot_idx];
        let center = slot.center;
        let scale = slot.scale;
        let derivative_exp = slot.derivative_exp;

        for k in 0..3 {
            self.sums[k][..n].fill(0.0);
            self.sums_lo[k][..n].fill(0.0);
            self.sums_hi[k][..n].fill(0.0);
        }

        let mut r0_norms = [0.0_f64; 3];
        let mut r_cur_norms = [0.0_f64; 3];
        for col in 0..3 {
            if active_cols[col] {
                let rn = cert_l2_upper(&self.cur[col][..n])?;
                r0_norms[col] = rn;
                r_cur_norms[col] = rn;
            }
        }

        let mut coeff_rad_sums = [0.0_f64; 3];
        let factorials = [1.0_f64, 2.0, 6.0];
        let mut rem_coeffs = [0.0_f64; 3];
        for k in 0..3 {
            let col = if same_vec { 0 } else { k };
            if scales[k] == 0.0 || !active_cols[col] {
                continue;
            }
            rem_coeffs[k] = div_up(scale, factorials[k])?;
            coeff_rad_sums[k] = mul_up(slot.d_rad[0][k], r0_norms[col])?;
            let dj = slot.d[0][k];
            for i in 0..n {
                let x = self.cur[col][i];
                self.sums[k][i] += dj * x;
                self.sums_lo[k][i] = add_down_inl(self.sums_lo[k][i], mul_down_inl(dj, x));
                self.sums_hi[k][i] = add_up_inl(self.sums_hi[k][i], mul_up_inl(dj, x));
            }
        }

        let mut step_residuals = [[0.0_f64; 3]; MAX_PHI_DEGREE_CAP];
        let mut tail_bounds = [[0.0_f64; 3]; MAX_PHI_DEGREE_CAP];
        let mut t1 = 0.0_f64;
        let mut t2 = 0.0_f64;
        let mut t3 = 0.0_f64;

        for j in 1..=deg_cap {
            counters.poly_block_products += 1;
            let node = self.xi[j - 1];
            for col in 0..3 {
                if !active_cols[col] {
                    continue;
                }
                counters.poly_vector_products += 1;
                counters.linear_matvecs += 1;
                counters.linear_matvec_vectors += 1;
                csc_matvec_unchecked(
                    n,
                    &self.col_ptr,
                    &self.row_idx,
                    &self.values,
                    &self.cur[col],
                    &mut self.prod[col],
                );
                csc_matvec_interval_into(
                    n,
                    &self.col_ptr,
                    &self.row_idx,
                    &self.values,
                    &self.cur[col],
                    &mut self.prod_lo[col],
                    &mut self.prod_hi[col],
                )?;

                for i in 0..n {
                    let old = self.cur[col][i];
                    let p = self.prod[col][i];
                    let next = (h * p - center * old) / scale - node * old;
                    self.cur[col][i] = next;

                    let hp_lo = mul_down_inl(h, self.prod_lo[col][i]);
                    let hp_hi = mul_up_inl(h, self.prod_hi[col][i]);
                    let c_lo = mul_down_inl(center, old);
                    let c_hi = mul_up_inl(center, old);
                    let num_lo = sub_down_inl(hp_lo, c_hi);
                    let num_hi = sub_up_inl(hp_hi, c_lo);
                    let q_lo = div_down_inl(num_lo, scale);
                    let q_hi = div_up_inl(num_hi, scale);
                    let n_lo = mul_down_inl(node, old);
                    let n_hi = mul_up_inl(node, old);
                    let ex_lo = sub_down_inl(q_lo, n_hi);
                    let ex_hi = sub_up_inl(q_hi, n_lo);
                    if !(ex_lo.is_finite() && ex_hi.is_finite() && next.is_finite()) {
                        return Err(CoreError::NonFinite(
                            "sparse Newton-Leja recurrence enclosure NaN/Inf".into(),
                        ));
                    }
                    let d1 = sub_up_inl(ex_hi, next).max(0.0);
                    let d2 = sub_up_inl(next, ex_lo).max(0.0);
                    self.local_defect[i] = d1.max(d2);
                }
                if !self.cur[col][..n].iter().all(|x| x.is_finite())
                    || !self.local_defect[..n].iter().all(|x| x.is_finite())
                {
                    return Err(CoreError::NonFinite(
                        "sparse Newton-Leja recurrence produced NaN/Inf".into(),
                    ));
                }
                step_residuals[j - 1][col] = cert_l2_upper(&self.local_defect[..n])?;
                r_cur_norms[col] = cert_l2_upper(&self.cur[col][..n])?;
            }

            let m_val = self.node_bounds[j];
            let mut cur_t1 = 0.0_f64;
            let mut cur_t2 = 0.0_f64;
            let mut cur_t3 = 0.0_f64;
            for k in 0..3 {
                let col = if same_vec { 0 } else { k };
                if scales[k] == 0.0 || !active_cols[col] {
                    continue;
                }
                let dj = slot.d[j][k];
                for i in 0..n {
                    let x = self.cur[col][i];
                    self.sums[k][i] += dj * x;
                    self.sums_lo[k][i] = add_down_inl(self.sums_lo[k][i], mul_down_inl(dj, x));
                    self.sums_hi[k][i] = add_up_inl(self.sums_hi[k][i], mul_up_inl(dj, x));
                }
                rem_coeffs[k] = div_up(mul_up(rem_coeffs[k], scale)?, (j + 1 + k) as f64)?;
                let t1_k = mul_up(
                    scales[k].abs(),
                    mul_up(
                        derivative_exp,
                        mul_up(r0_norms[col], mul_up(m_val, rem_coeffs[k])?)?,
                    )?,
                )?;
                cur_t1 = add_up(cur_t1, t1_k)?;

                coeff_rad_sums[k] = add_up(
                    coeff_rad_sums[k],
                    mul_up(slot.d_rad[j][k], r_cur_norms[col])?,
                )?;
                cur_t2 = add_up(cur_t2, mul_up(scales[k].abs(), coeff_rad_sums[k])?)?;

                let d_mag = add_up(dj.abs(), slot.d_rad[j][k])?;
                let mut col_sum = 0.0_f64;
                for step_i in 0..j {
                    tail_bounds[step_i][k] = add_up(
                        tail_bounds[step_i][k],
                        mul_up(d_mag, self.suffix_bounds[step_i + 1][j])?,
                    )?;
                    col_sum = add_up(
                        col_sum,
                        mul_up(tail_bounds[step_i][k], step_residuals[step_i][col])?,
                    )?;
                }
                cur_t3 = add_up(cur_t3, mul_up(scales[k].abs(), col_sum)?)?;
            }
            t1 = cur_t1;
            t2 = cur_t2;
            t3 = cur_t3;
        }

        out[..n].fill(0.0);
        self.out_lo[..n].fill(0.0);
        self.out_hi[..n].fill(0.0);
        for k in 0..3 {
            let col = if same_vec { 0 } else { k };
            let sc = scales[k];
            if sc == 0.0 || !active_cols[col] {
                continue;
            }
            for i in 0..n {
                out[i] += sc * self.sums[k][i];
                let (lo_i, hi_i) = if sc >= 0.0 {
                    (
                        mul_down(sc, self.sums_lo[k][i])?,
                        mul_up(sc, self.sums_hi[k][i])?,
                    )
                } else {
                    (
                        mul_down(sc, self.sums_hi[k][i])?,
                        mul_up(sc, self.sums_lo[k][i])?,
                    )
                };
                self.out_lo[i] = add_down(self.out_lo[i], lo_i)?;
                self.out_hi[i] = add_up(self.out_hi[i], hi_i)?;
            }
        }
        for i in 0..n {
            self.local_defect[i] =
                interval_distance_upper(out[i], Interval::new(self.out_lo[i], self.out_hi[i])?)?;
        }
        let t4 = cert_l2_upper(&self.local_defect[..n])?;
        Ok([t1, t2, t3, t4])
    }

    fn apply_phi_y_n1_into_y2(
        &mut self,
        h: f64,
        scales: [f64; 3],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.cur[0][..n].copy_from_slice(&self.y_old_step);
        self.cur[1][..n].copy_from_slice(&self.n1);
        let mut out = std::mem::take(&mut self.y2);
        let res = self.run_preloaded_phi(h, [true, true, false], scales, false, &mut out, counters);
        self.y2 = out;
        res
    }

    fn apply_phi_diff_into_err(
        &mut self,
        h: f64,
        scales: [f64; 3],
        counters: &mut WorkCounters,
    ) -> CoreResult<[f64; 4]> {
        let n = self.dimension;
        self.cur[0][..n].copy_from_slice(&self.diff_buf);
        let mut out = std::mem::take(&mut self.err_buf);
        let res = self.run_preloaded_phi(h, [true, false, false], scales, true, &mut out, counters);
        self.err_buf = out;
        res
    }

    /// Evaluate the continuous VoC dense readout of the last completed [`Self::step_into`] at
    /// normalized coordinate `theta in [0, 1]` directly into caller buffer `out` (zero allocations).
    pub fn eval_last_step_dense_into(
        &mut self,
        h: f64,
        theta: f64,
        y_new: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if out.len() != self.dimension || y_new.len() != self.dimension {
            return Err(CoreError::Dimension(
                "PHI_SOURCE dense output buffer dimension mismatch".into(),
            ));
        }
        self.eval_voc_dense_into(h, theta, y_new, counters)?;
        out.copy_from_slice(&self.y_dense);
        Ok(())
    }

    fn eval_voc_dense_into(
        &mut self,
        h: f64,
        theta: f64,
        y_end: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let n = self.dimension;
        if theta <= 0.0 {
            self.y_dense[..n].copy_from_slice(&self.y_old_step);
            return Ok(());
        }
        if theta >= 1.0 {
            self.y_dense[..n].copy_from_slice(y_end);
            return Ok(());
        }
        let th_h = theta * h;
        self.cur[0][..n].copy_from_slice(&self.y_old_step);
        self.cur[1][..n].copy_from_slice(&self.n1);
        let (present, scales) = if self.config.source_order == 1 {
            ([true, true, false], [1.0, th_h, 0.0])
        } else {
            self.cur[2][..n].copy_from_slice(&self.diff_buf);
            ([true, true, true], [1.0, th_h, theta * th_h])
        };
        let mut out = std::mem::take(&mut self.y_dense);
        let res = self.run_preloaded_phi(th_h, present, scales, false, &mut out, counters);
        self.y_dense = out;
        let bounds = res?;
        let _ = self.record_bounds(bounds)?;
        Ok(())
    }

    /// Execute one trial step of `PS-seed` (`source_order=1`) or `PS-03` (`source_order=2`
    /// strong-stiff-order-2 VoC ETD2RK on `c=(0, 1)`) with zero heap allocations.
    ///
    /// Both `PS-seed` and `PS-03` perform **exactly 2 certified `phi` actions and 2 `N` evals**:
    /// - `Y_2 = phi_0(h L) y + h phi_1(h L) N_1`
    /// - `e_2 = h phi_2(h L) (N(t + h, Y_2) - N_1)`
    /// - `PS-seed` outputs `Y_2` (order 1); `PS-03` outputs `Y_2 + e_2` (strong stiff order 2),
    ///   using `e_2` as the distinct embedded error estimate!
    #[allow(clippy::too_many_arguments)]
    pub fn step_into(
        &mut self,
        problem: &ImexSplitProblem,
        t: f64,
        y: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<PhiStepOutcome> {
        let n = self.dimension;
        if problem.dimension != n || y.len() != n || y_out.len() != n {
            return Err(CoreError::Dimension(
                "PhiSourceW3Workspace::step_into dimension mismatch".into(),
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
                "PhiSourceW3Workspace requires valid finite forward step and tolerances".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "PhiSourceW3Workspace input state contains NaN/Inf".into(),
            ));
        }

        let h_rho = mul_up(h, self.spectrum.rho_max_neg)?;
        if h_rho > LEJA_RANGE_LIMIT {
            let h_sug = (0.85 * LEJA_RANGE_LIMIT / self.spectrum.rho_max_neg).min(0.5 * h);
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: h_sug,
                ..Default::default()
            });
        }

        let y_norm = safe_l2(y);
        let phi_budget = self.config.phi_budget_fraction * (atol + rtol * y_norm.max(1.0));
        self.y_old_step[..n].copy_from_slice(y);

        // Stage 1: N_1 = N(t, y)
        problem.eval_nonlinear_into(t, y, &mut self.n1, counters)?;
        if !self.n1.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite("N(t, y) produced NaN/Inf".into()));
        }

        let deg_pow = 1.0 / (self.config.degree_cap as f64 + 1.0);
        let suggest_phi_h = |bound: f64, budget: f64, h_cur: f64| -> f64 {
            let ratio = if bound > 0.0 && budget > 0.0 {
                (0.8 * budget / bound).powf(deg_pow).clamp(0.1, 0.5)
            } else {
                0.25
            };
            h_cur * ratio
        };

        let mut step_b = [0.0_f64; 4];
        let mut accum_b = |b: [f64; 4]| -> CoreResult<f64> {
            for k in 0..4 {
                step_b[k] = add_up(step_b[k], b[k])?;
            }
            add_up(step_b[0], add_up(step_b[1], add_up(step_b[2], step_b[3])?)?)
        };

        // Stage 2 (exact order-1 predictor Y_2): Y_2 = phi_0(h L) y + h phi_1(h L) N_1
        let b_main = self.apply_phi_y_n1_into_y2(h, [1.0, h, 0.0], counters)?;
        let tot_main = accum_b(b_main)?;
        if tot_main > phi_budget {
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: suggest_phi_h(tot_main, phi_budget, h),
                truncation_bound: step_b[0],
                divided_difference_bound: step_b[1],
                recurrence_bound: step_b[2],
                summation_bound: step_b[3],
                source_defect_l2: 0.0,
            });
        }

        // Stage 2 RHS: N_2 = N(t + h, Y_2)
        problem.eval_nonlinear_into(t + h, &self.y2, &mut self.n2, counters)?;
        if !self.n2.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "N(t + h, Y_2) produced NaN/Inf".into(),
            ));
        }
        for i in 0..n {
            self.diff_buf[i] = self.n2[i] - self.n1[i];
        }

        // Quadrature lift / embedded error: e_2 = h phi_2(h L) (N_2 - N_1)
        let b_err = self.apply_phi_diff_into_err(h, [0.0, 0.0, h], counters)?;
        let tot_all = accum_b(b_err)?;
        if tot_all > phi_budget {
            return Ok(PhiStepOutcome {
                wrms_error: f64::INFINITY,
                phi_rejected: true,
                h_phi_suggested: suggest_phi_h(tot_all, phi_budget, h),
                truncation_bound: step_b[0],
                divided_difference_bound: step_b[1],
                recurrence_bound: step_b[2],
                summation_bound: step_b[3],
                source_defect_l2: 0.0,
            });
        }

        let _ = self.record_bounds(step_b)?;
        let mut sum_sq = 0.0_f64;
        if self.config.source_order == 1 {
            for i in 0..n {
                let y_next = self.y2[i];
                if !y_next.is_finite() {
                    return Err(CoreError::NonFinite("PS-seed readout NaN/Inf".into()));
                }
                let sc = atol + rtol * y[i].abs().max(y_next.abs());
                if !(sc.is_finite() && sc >= 0.0) {
                    return Err(CoreError::NonFinite("PS-seed error scale NaN/Inf".into()));
                }
                let r = scaled_error_component(self.err_buf[i], sc);
                sum_sq += r * r;
                y_out[i] = y_next;
            }
        } else {
            for i in 0..n {
                let y_next = self.y2[i] + self.err_buf[i];
                if !y_next.is_finite() {
                    return Err(CoreError::NonFinite("PS-03 readout NaN/Inf".into()));
                }
                let sc = atol + rtol * y[i].abs().max(y_next.abs());
                if !(sc.is_finite() && sc >= 0.0) {
                    return Err(CoreError::NonFinite("PS-03 error scale NaN/Inf".into()));
                }
                let r = scaled_error_component(self.err_buf[i], sc);
                sum_sq += r * r;
                y_out[i] = y_next;
            }
        }
        let wrms_err = (sum_sq / (n as f64)).sqrt();
        let def_l2 = safe_l2(&self.err_buf);
        self.stats.max_source_interpolation_defect =
            self.stats.max_source_interpolation_defect.max(def_l2);
        Ok(PhiStepOutcome {
            wrms_error: wrms_err,
            phi_rejected: false,
            h_phi_suggested: h,
            truncation_bound: step_b[0],
            divided_difference_bound: step_b[1],
            recurrence_bound: step_b[2],
            summation_bound: step_b[3],
            source_defect_l2: def_l2,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_observed(
        &mut self,
        problem: &ImexSplitProblem,
        span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
        atol: f64,
        rtol: f64,
    ) -> CoreResult<PhiSourceResult> {
        let (t0, tf) = span;
        if n_steps == 0 || !t0.is_finite() || !tf.is_finite() || tf <= t0 {
            return Err(CoreError::InvalidInput(
                "fixed-step PHI_SOURCE requires n_steps > 0 and tf > t0".into(),
            ));
        }
        if y0.len() != self.dimension {
            return Err(CoreError::Dimension("y0 length mismatch".into()));
        }
        self.reset_stats();
        let h = (tf - t0) / (n_steps as f64);
        let mut y_cur = y0.to_vec();
        let mut y_next = vec![0.0; self.dimension];
        let mut counters = WorkCounters::default();
        for step in 0..n_steps {
            let t_cur = t0 + (step as f64) * h;
            let step_h = if step + 1 == n_steps { tf - t_cur } else { h };
            let out = self.step_into(
                problem,
                t_cur,
                &y_cur,
                step_h,
                atol,
                rtol,
                &mut y_next,
                &mut counters,
            )?;
            if out.phi_rejected {
                return Err(CoreError::InvalidInput(
                    "fixed-step PHI_SOURCE exceeded phi action budget".into(),
                ));
            }
            y_cur.copy_from_slice(&y_next);
            counters.accepted_steps += 1;
        }
        self.stats.emitted_samples = 2;
        self.stats.retained_segments = 0;
        Ok(PhiSourceResult {
            observed: ObservedIntegrationResult {
                t: vec![t0, tf],
                y: vec![y0.to_vec(), y_cur],
                counters,
                success: true,
                message: "fixed-step PHI_SOURCE wave03 completed".into(),
                output_clipped_steps: 0,
                internal_steps: n_steps,
            },
            accepted_steps: n_steps,
            rejected_steps: 0,
            attempts: n_steps,
            stats: self.stats,
            driver: EVO_WAVE03_PHI_SOURCE_DRIVER_ID,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        schedule: &OutputSchedule,
    ) -> CoreResult<PhiSourceResult> {
        adaptive.validate()?;
        schedule.validate_span(span.0, span.1)?;
        let (mut t, tf) = span;
        let n = self.dimension;
        if tf < t || y0.len() != n || problem.dimension != n {
            return Err(CoreError::InvalidInput(
                "invalid PHI_SOURCE wave03 integration inputs".into(),
            ));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "PHI_SOURCE wave03 initial state contains NaN/Inf".into(),
            ));
        }
        self.reset_stats();
        let req_times = schedule.times();
        let q_len = req_times.len();
        let mut out_times = Vec::with_capacity(q_len);
        let mut out_states: Vec<Vec<f64>> = (0..q_len).map(|_| vec![0.0; n]).collect();
        let mut next_sample = 0usize;
        if q_len > 0 && req_times[0] == t {
            out_times.push(req_times[0]);
            out_states[0].copy_from_slice(y0);
            next_sample = 1;
        }
        if tf == t {
            self.stats.emitted_samples = out_times.len();
            return Ok(PhiSourceResult {
                observed: ObservedIntegrationResult {
                    t: out_times,
                    y: out_states,
                    counters: WorkCounters::default(),
                    success: true,
                    message: "empty span".into(),
                    output_clipped_steps: 0,
                    internal_steps: 0,
                },
                accepted_steps: 0,
                rejected_steps: 0,
                attempts: 0,
                stats: self.stats,
                driver: EVO_WAVE03_PHI_SOURCE_DRIVER_ID,
            });
        }

        let mut y_cur = y0.to_vec();
        let mut y_next = vec![0.0; n];
        let mut counters = WorkCounters::default();
        let h_max = adaptive.max_step.min(tf - t);
        let h_min = adaptive.min_step.min(h_max);
        let mut h = adaptive.initial_step.clamp(h_min, h_max);
        let mut h_phi_cap = h_max;
        let mut accepted = 0usize;
        let mut rejected = 0usize;
        let mut attempts = 0usize;
        let mut success = false;
        let mut message = "maximum attempts reached".to_string();

        while t < tf && attempts < adaptive.max_attempts {
            let rem = tf - t;
            let mut step_h = h.min(h_phi_cap).min(rem);
            let landed = rem - step_h <= 1.0e-12 * step_h || t + step_h >= tf;
            if landed {
                step_h = rem;
            }
            if !landed && step_h < adaptive.min_step {
                message = "step size fell below min_step".into();
                break;
            }
            attempts += 1;
            let outcome = match self.step_into(
                problem,
                t,
                &y_cur,
                step_h,
                adaptive.atol,
                adaptive.rtol,
                &mut y_next,
                &mut counters,
            ) {
                Ok(o) => o,
                Err(CoreError::FatalCallback(msg)) => {
                    rejected += 1;
                    counters.rejected_steps += 1;
                    message = format!("fatal callback: {msg}");
                    break;
                }
                Err(CoreError::NonFinite(_)) => {
                    rejected += 1;
                    counters.rejected_steps += 1;
                    counters.nonfinite_step_failures += 1;
                    let next_h = 0.25 * step_h;
                    if next_h < adaptive.min_step {
                        message = "non-finite step reached min_step".into();
                        break;
                    }
                    h = next_h;
                    continue;
                }
                Err(err) => return Err(err),
            };

            if outcome.phi_rejected {
                rejected += 1;
                counters.rejected_steps += 1;
                self.stats.phi_truncation_rejections += 1;
                let h_sug = outcome.h_phi_suggested.min(0.5 * step_h);
                if h_sug < adaptive.min_step {
                    message = "phi truncation step size fell below min_step".into();
                    break;
                }
                h_phi_cap = h_phi_cap.min(h_sug);
                h = h_sug;
                continue;
            }

            if outcome.wrms_error <= 1.0 {
                let t_old = t;
                let t_new = if landed { tf } else { t + step_h };
                // Evaluate and stage all due requested samples atomically before committing
                // any of them to `out_times` (transactional multi-sample dense safety).
                let start_sample = next_sample;
                let mut end_sample = start_sample;
                let mut dense_err: Option<CoreError> = None;
                while end_sample < q_len && req_times[end_sample] <= t_new {
                    let tq = req_times[end_sample];
                    let theta = if tq == t_new {
                        1.0
                    } else if tq == t_old {
                        0.0
                    } else {
                        ((tq - t_old) / (t_new - t_old)).clamp(0.0, 1.0)
                    };
                    if let Err(e) = self.eval_voc_dense_into(step_h, theta, &y_next, &mut counters)
                    {
                        dense_err = Some(e);
                        break;
                    }
                    out_states[end_sample].copy_from_slice(&self.y_dense);
                    end_sample += 1;
                }
                if let Some(e) = dense_err {
                    rejected += 1;
                    counters.rejected_steps += 1;
                    message = format!("VoC dense evaluation error: {e}");
                    self.stats.emitted_samples = out_times.len();
                    out_states.truncate(out_times.len());
                    return Ok(PhiSourceResult {
                        observed: ObservedIntegrationResult {
                            t: out_times,
                            y: out_states,
                            counters,
                            success: false,
                            message,
                            output_clipped_steps: 0,
                            internal_steps: accepted,
                        },
                        accepted_steps: accepted,
                        rejected_steps: rejected,
                        attempts,
                        stats: self.stats,
                        driver: EVO_WAVE03_PHI_SOURCE_DRIVER_ID,
                    });
                }
                for &tq in &req_times[start_sample..end_sample] {
                    out_times.push(tq);
                }
                next_sample = end_sample;
                y_cur.copy_from_slice(&y_next);
                t = t_new;
                accepted += 1;
                counters.accepted_steps += 1;
                if t >= tf {
                    success = next_sample == q_len;
                    message = "success".into();
                    break;
                }
                // Gentle phi-cap relaxation to prevent rejection chatter while letting h adapt
                if h_phi_cap < h_max {
                    h_phi_cap = (h_phi_cap * 1.01).min(h_max);
                }
                // Embedded error e_2 = O(h^2) (order-1 embedded estimator for both ETD1 and ETD2RK)
                let fac = if outcome.wrms_error > 0.0 {
                    (adaptive.safety * (1.0 / outcome.wrms_error).sqrt()).clamp(0.2, 2.5)
                } else {
                    2.5
                };
                h = (step_h * fac).clamp(h_min, h_max);
            } else {
                rejected += 1;
                counters.rejected_steps += 1;
                counters.local_error_failures += 1;
                self.stats.ode_error_rejections += 1;
                let fac = (adaptive.safety * (1.0 / outcome.wrms_error).sqrt()).clamp(0.1, 0.5);
                let next_h = step_h * fac;
                if next_h < adaptive.min_step {
                    message = "ODE error rejection reached min_step".into();
                    break;
                }
                h = next_h;
            }
        }

        out_states.truncate(out_times.len());
        self.stats.emitted_samples = out_times.len();
        self.stats.retained_segments = 0;
        Ok(PhiSourceResult {
            observed: ObservedIntegrationResult {
                t: out_times,
                y: out_states,
                counters,
                success,
                message,
                output_clipped_steps: 0,
                internal_steps: accepted,
            },
            accepted_steps: accepted,
            rejected_steps: rejected,
            attempts,
            stats: self.stats,
            driver: EVO_WAVE03_PHI_SOURCE_DRIVER_ID,
        })
    }
}

// ============================================================================
// 3. RESIDUAL_LIFT (`RL-04` 1-sweep full-relaxation vs `RL-seed` & `RL-02`)
// ============================================================================

/// Configuration for wave03 `RESIDUAL_LIFT` (`RL-04`: `sweeps=1, omega=1`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ResidualLiftW3Config {
    pub inner: ResidualLiftConfig,
    pub require_full_relaxation: bool,
}

impl ResidualLiftW3Config {
    /// Declared SSOT seed (`273824dd...`): `sweeps = 0`.
    pub fn seed() -> Self {
        Self {
            inner: ResidualLiftConfig::seed(),
            require_full_relaxation: true,
        }
    }

    /// Wave03 selected candidate `#04` (`e26bcf5a...`): `sweeps = 1, relaxation = 1`.
    pub fn candidate_04_one_sweep() -> Self {
        Self {
            inner: ResidualLiftConfig {
                sweeps: 1,
                relaxation: 1.0,
                linear_rtol_factor: 0.005,
                max_residual_growth_factor: 100.0,
            },
            require_full_relaxation: true,
        }
    }

    /// Wave01 live Pareto control `#01` (`af52aafa...`): `sweeps = 2, relaxation = 1`.
    pub fn control_02_two_sweeps() -> Self {
        Self {
            inner: ResidualLiftConfig::candidate_02(),
            require_full_relaxation: true,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        self.inner.validate()?;
        if self.require_full_relaxation
            && self.inner.sweeps > 0
            && (self.inner.relaxation - 1.0).abs() > 1.0e-15
        {
            return Err(CoreError::InvalidInput(format!(
                "RESIDUAL_LIFT wave03 refuses under/over-relaxed omega={} (leaves (1-omega)^m predictor defect)",
                self.inner.relaxation
            )));
        }
        Ok(())
    }
}

/// Zero-overhead reusable workspace for wave03 `RESIDUAL_LIFT` (`RL-04` / `RL-seed` / `RL-02`).
pub struct ResidualLiftW3Workspace {
    inner: ResidualLiftWorkspace,
}

impl ResidualLiftW3Workspace {
    pub fn new(dimension: usize) -> CoreResult<Self> {
        Ok(Self {
            inner: ResidualLiftWorkspace::new(dimension)?,
        })
    }

    #[allow(clippy::too_many_arguments)]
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
        config: &ResidualLiftW3Config,
        y_out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        config.validate()?;
        self.inner.step_into(
            problem,
            linear,
            df_dt,
            t,
            y,
            h,
            atol,
            rtol,
            &config.inner,
            y_out,
            counters,
        )
    }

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
        config: &ResidualLiftW3Config,
    ) -> CoreResult<ResidualLiftResult> {
        config.validate()?;
        let mut res = self.inner.integrate_fixed_steps_observed(
            problem,
            linear,
            df_dt,
            span,
            y0,
            n_steps,
            atol,
            rtol,
            &config.inner,
        )?;
        res.driver = EVO_WAVE03_RESIDUAL_LIFT_DRIVER_ID;
        Ok(res)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        df_dt: Option<&SplitTimeDerivativeFn>,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &ResidualLiftW3Config,
        schedule: &OutputSchedule,
    ) -> CoreResult<ResidualLiftResult> {
        config.validate()?;
        let mut res = self.inner.integrate_sampled_observed(
            problem,
            linear,
            df_dt,
            span,
            y0,
            adaptive,
            &config.inner,
            schedule,
        )?;
        res.driver = EVO_WAVE03_RESIDUAL_LIFT_DRIVER_ID;
        Ok(res)
    }
}
