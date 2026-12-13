//! M40 Native Development G0 Rehearsal Harness (`generic`: 범용 G0 개발 판별).
//!
//! Un-instrumented (no global allocator hook, no callback atomics in timing loop),
//! compiled with `-C opt-level=3 -C panic=abort` via `rustc_link.sh`.
//!
//! Panel (development-only, OQ-6 LOCKED — zero holdout/confirmatory access):
//!   - Core 3x3 regular ODE panel across ALL 3 mandatory G0 regimes and n in {24, 64, 128}:
//!       1. Regular Stiff (non-autonomous nonlinear coupled reaction-diffusion, stiffness ~1e5)
//!       2. Oscillatory Stiff (coupled Duffing oscillators +/-i*omega + stiff real modes)
//!       3. Nonnormal (high-Peclet nonlinear convection-diffusion-reaction, strong Toeplitz nonnormality)
//!   - Expensive-PC stress sub-panel (n in {64, 128}):
//!       4. Regular Stiff with expensive preconditioner model (12 deterministic sweeps/apply)
//!
//! Candidates (exact 7 M30 shortlist candidates + Arm 8 no-PC ablation for exact 8-arm Williams balance):
//!   0. protected_jf_rodas5p                     (mandatory baseline denominator, no PC, depth 8)
//!   1. frg_default                              (FrgCurrentWConfig::default, PC + exact_exit=true, depth 8)
//!   2. frg_current_w_002a8c19                   (proj=16, poly=4, PC + exact_exit=true, diagnostic corner, depth 8)
//!   3. frg_current_w_projection_only_poly1      (proj=16, poly=1, PC + exact_exit=true, depth 8)
//!   4. low_depth_row_row54s6d5                  (LowDepthRowKind::Row54S6D5, exact-J JVP-only, depth 5)
//!   5. g3_composite_proj8_poly1                 (G3CurrentWConfig proj=8, poly=1, PC + exact_exit=false, depth 8)
//!   6. composite_portfolio_abstention           (live-probed composite portfolio + PC abstention + transactional fallback)
//!   7. frg_current_w_projection_only_poly1_no_pc (Arm 3 no-PC counterpart for cheap-PC vs no-PC comparison, depth 8)
//!
//! Modes:
//!   --check --out <PATH>           Verify analytical JVP, generate & dual-verify 1e-13 references
//!                                  (Radau IIA3 vs dense RODAS5P), measure observed global order
//!                                  across all 3 regimes, and record exact accuracy & work counters
//!                                  across rtol in {1e-4, 1e-6, 1e-8} (plus LowDepthRow no-PC check).
//!   --timing-cpu8 [--blocks N] [--out <PATH>]
//!                                  Un-instrumented serial `taskset -c 8` 8-arm Williams-rotated
//!                                  wall-clock timing across all problems and tolerances.
#![allow(dead_code)]
#![recursion_limit = "256"]

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, InitialGuess, LinearMethod, PreconditionerKind,
    WorkCounters,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, G3CurrentWConfig, LowDepthRowConfig,
    LowDepthRowFastWorkspace, LowDepthRowKind, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    PhysicalKrylovConfig, RadauConfig, Rodas5pMfFastWorkspace, RoutingOptions,
    StagePreconditioner, integrate_radau_adaptive_observed, integrate_rodas5p_fast_observed,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::fs;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

const RTOL_LADDER: [f64; 3] = [1.0e-4, 1.0e-6, 1.0e-8];
const ATOL_FACTOR: f64 = 1.0e-2; // atol = 1e-2 * rtol -> {1e-6, 1e-8, 1e-10}

/// Exact 8-arm Williams balanced Latin square (balances every ordered pair once in 8 blocks).
const WILLIAMS_8: [[usize; 8]; 8] = [
    [0, 1, 7, 2, 6, 3, 5, 4],
    [1, 2, 0, 3, 7, 4, 6, 5],
    [2, 3, 1, 4, 0, 5, 7, 6],
    [3, 4, 2, 5, 1, 6, 0, 7],
    [4, 5, 3, 6, 2, 7, 1, 0],
    [5, 6, 4, 7, 3, 0, 2, 1],
    [6, 7, 5, 0, 4, 1, 3, 2],
    [7, 0, 6, 1, 5, 2, 4, 3],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CandidateArm {
    ProtectedJfRodas5p,
    FrgDefault,
    FrgCurrentW002a8c19,
    FrgProj16Poly1,
    LowDepthRow54S6D5,
    G3CompositeProj8Poly1,
    CompositePortfolioAbstention,
    FrgProj16Poly1NoPc,
}

const ARMS: [CandidateArm; 8] = [
    CandidateArm::ProtectedJfRodas5p,
    CandidateArm::FrgDefault,
    CandidateArm::FrgCurrentW002a8c19,
    CandidateArm::FrgProj16Poly1,
    CandidateArm::LowDepthRow54S6D5,
    CandidateArm::G3CompositeProj8Poly1,
    CandidateArm::CompositePortfolioAbstention,
    CandidateArm::FrgProj16Poly1NoPc,
];

impl CandidateArm {
    fn name(self) -> &'static str {
        match self {
            Self::ProtectedJfRodas5p => "protected_jf_rodas5p",
            Self::FrgDefault => "frg_default",
            Self::FrgCurrentW002a8c19 => "frg_current_w_002a8c19",
            Self::FrgProj16Poly1 => "frg_current_w_projection_only_poly1",
            Self::LowDepthRow54S6D5 => "low_depth_row_row54s6d5",
            Self::G3CompositeProj8Poly1 => "g3_composite_proj8_poly1",
            Self::CompositePortfolioAbstention => "composite_portfolio_abstention",
            Self::FrgProj16Poly1NoPc => "frg_current_w_projection_only_poly1_no_pc",
        }
    }

    fn is_m30_shortlist(self) -> bool {
        !matches!(self, Self::FrgProj16Poly1NoPc)
    }

    fn static_critical_depth(self) -> usize {
        match self {
            Self::LowDepthRow54S6D5 => 5,
            _ => 8,
        }
    }
}

/// Zero-allocation frozen three-quarters diagonal preconditioner with optional deterministic
/// multi-sweep stencil work to model expensive preconditioners (e.g. ILU / line-Thomas / MG)
/// while preserving exact inverse action `x_i <- x_i / (shift - 0.75 * d_i)`.
#[derive(Clone)]
struct BenchDiagPc {
    j_diag: Vec<f64>,
    inv_buf: Vec<f64>,
    extra_work_iters: usize,
    scratch: Vec<f64>,
}

impl BenchDiagPc {
    fn new(j_diag: Vec<f64>, extra_work_iters: usize) -> Self {
        let n = j_diag.len();
        Self {
            j_diag,
            inv_buf: vec![1.0; n],
            extra_work_iters,
            scratch: vec![0.0; n],
        }
    }
}

impl StagePreconditioner for BenchDiagPc {
    fn dimension(&self) -> usize {
        self.j_diag.len()
    }

    fn id(&self) -> &'static str {
        if self.extra_work_iters == 0 {
            "declared-three-quarters-diagonal"
        } else {
            "declared-three-quarters-diagonal-expensive-model"
        }
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        for (dst, &d) in self.inv_buf.iter_mut().zip(&self.j_diag) {
            let denom = shift - 0.75 * d;
            *dst = if denom.abs() > 1.0e-12 {
                1.0 / denom
            } else {
                1.0 / shift
            };
        }
        Ok(())
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        let n = x.len();
        if self.extra_work_iters > 0 {
            self.scratch.copy_from_slice(x);
            let mut acc = 0.0_f64;
            for _ in 0..self.extra_work_iters {
                for i in 0..n {
                    let prev = if i > 0 { self.scratch[i - 1] } else { 0.0 };
                    let next = if i + 1 < n { self.scratch[i + 1] } else { 0.0 };
                    let v = 0.5 * self.scratch[i] + 0.25 * (prev + next);
                    self.scratch[i] = v;
                    acc += v;
                }
            }
            black_box(acc);
        }
        for (xi, &inv) in x.iter_mut().zip(&self.inv_buf) {
            *xi *= inv;
        }
        Ok(())
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

#[derive(Clone, Copy, Debug)]
struct ProbeTelemetry {
    alpha_hat: f64,
    eta_pc: f64,
    skew_ratio: f64,
    route: &'static str,
    fallback_triggered: bool,
    fallback_reason: &'static str,
    probe_rhs_calls: u64,
    probe_jvp_calls: u64,
    probe_pc_calls: u64,
    probe_pc_preps: u64,
    failed_fast_jvp_calls: u64,
    failed_fast_rhs_calls: u64,
    failed_fast_pc_calls: u64,
    fallback_accepted_steps: usize,
}

impl Default for ProbeTelemetry {
    fn default() -> Self {
        Self {
            alpha_hat: 0.0,
            eta_pc: 0.0,
            skew_ratio: 0.0,
            route: "unrun",
            fallback_triggered: false,
            fallback_reason: "none",
            probe_rhs_calls: 0,
            probe_jvp_calls: 0,
            probe_pc_calls: 0,
            probe_pc_preps: 0,
            failed_fast_jvp_calls: 0,
            failed_fast_rhs_calls: 0,
            failed_fast_pc_calls: 0,
            fallback_accepted_steps: 0,
        }
    }
}

struct UnifiedRun {
    t: Vec<f64>,
    y: Vec<Vec<f64>>,
    success: bool,
    message: String,
    counters: WorkCounters,
    attempts: usize,
    accepted_steps: usize,
    rejected_steps: usize,
    pc_preps: u64,
    pc_apps: u64,
    poly_steps: u64,
    projection_hits: u64,
    restarts: u64,
    krylov_workspace_growth: u64,
    workspace_bytes: usize,
    critical_depth_median: usize,
    critical_depth_p95: usize,
    fallback_steps: usize,
    probe: Option<ProbeTelemetry>,
}

/// Native composite portfolio + live initial-step spectral/cost probe + PC abstention
/// + transactional fallback to `protected_jf_rodas5p`.
///
/// Pre-allocates all sub-workspaces and probe scratch buffers so steady-state execution
/// avoids per-call setup allocation while charging 100% of probe + abstention + fallback
/// time and work counters into every run.
struct CompositePortfolioWorkspace {
    n: usize,
    frg_poly4_pc: Rodas5pMfFastWorkspace,
    frg_poly1_pc: Rodas5pMfFastWorkspace,
    frg_poly1_no_pc: Rodas5pMfFastWorkspace,
    protected_ws: Rodas5pMfFastWorkspace,
    probe_pc: BenchDiagPc,
    // Pre-allocated probe scratch (zero steady-state alloc)
    buf_f0: Vec<f64>,
    arnoldi_v: Vec<Vec<f64>>,
    buf_w: Vec<f64>,
    buf_z: Vec<f64>,
    buf_jz: Vec<f64>,
    last_probe: ProbeTelemetry,
}

impl CompositePortfolioWorkspace {
    fn new(ode: &OdeProblem, pc_diag: &[f64], extra_pc_work: usize) -> CoreResult<Self> {
        let n = ode.dimension;
        let frg_poly4_pc = build_mf_workspace(
            ode,
            CandidateArm::FrgCurrentW002a8c19,
            pc_diag,
            extra_pc_work,
        )?;
        let frg_poly1_pc = build_mf_workspace(
            ode,
            CandidateArm::FrgProj16Poly1,
            pc_diag,
            extra_pc_work,
        )?;
        let frg_poly1_no_pc = build_mf_workspace(
            ode,
            CandidateArm::FrgProj16Poly1NoPc,
            pc_diag,
            extra_pc_work,
        )?;
        let protected_ws = build_mf_workspace(
            ode,
            CandidateArm::ProtectedJfRodas5p,
            pc_diag,
            extra_pc_work,
        )?;

        Ok(Self {
            n,
            frg_poly4_pc,
            frg_poly1_pc,
            frg_poly1_no_pc,
            protected_ws,
            probe_pc: BenchDiagPc::new(pc_diag.to_vec(), extra_pc_work),
            buf_f0: vec![0.0; n],
            arnoldi_v: (0..5).map(|_| vec![0.0; n]).collect(),
            buf_w: vec![0.0; n],
            buf_z: vec![0.0; n],
            buf_jz: vec![0.0; n],
            last_probe: ProbeTelemetry::default(),
        })
    }

    fn run_probe(
        &mut self,
        ode: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        initial_step: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<ProbeTelemetry> {
        let n = self.n;
        let t0 = t_span.0;
        let span = (t_span.1 - t_span.0).max(initial_step);
        // Scale-free probe step representative of typical adaptive step scale
        let h_probe = (0.02 * span).max(initial_step);
        let gamma = 0.25_f64; // RODAS5P diagonal coefficient
        let hg = h_probe * gamma;
        let shift = 1.0 / hg;

        // 1. Evaluate f0 = f(t0, y0)
        ode.eval_rhs_into(t0, y0, &mut self.buf_f0, counters)?;
        let mut norm_f0 = l2_norm(&self.buf_f0);
        if norm_f0 < 1.0e-15 || !norm_f0.is_finite() {
            let inv = 1.0 / (n as f64).sqrt();
            for x in &mut self.arnoldi_v[0] {
                *x = inv;
            }
        } else {
            let inv = 1.0 / norm_f0;
            for (dst, &src) in self.arnoldi_v[0].iter_mut().zip(&self.buf_f0) {
                *dst = src * inv;
            }
        }
        norm_f0 = l2_norm(&self.arnoldi_v[0]);
        black_box(norm_f0);

        let jvp = ode
            .jvp_callback()
            .ok_or_else(|| CoreError::InvalidInput("composite portfolio requires JVP".into()))?;

        // 2. Measure live t_jvp cleanly over m_arn=4 pure JVP calls + build 4-step Arnoldi H_4
        let m_arn = 4usize.min(n);
        let mut h_mat = [[0.0_f64; 4]; 4];
        let mut probe_jvp_calls = 0u64;
        let mut t_jvp_ns_sum = 0u128;
        for k in 0..m_arn {
            let t_s = Instant::now();
            jvp(t0, y0, &self.arnoldi_v[k], &mut self.buf_w)?;
            t_jvp_ns_sum += t_s.elapsed().as_nanos();
            probe_jvp_calls += 1;
            counters.jvp_calls += 1;
            counters.jvp_vectors += 1;
            // Modified Gram-Schmidt for small m_arn=4 (outside t_jvp timing)
            for j in 0..=k {
                let hij = dot(&self.arnoldi_v[j], &self.buf_w);
                h_mat[j][k] = hij;
                let vj = &self.arnoldi_v[j];
                for (wi, &vji) in self.buf_w.iter_mut().zip(vj) {
                    *wi -= hij * vji;
                }
            }
            let h_next = l2_norm(&self.buf_w);
            if k + 1 < m_arn {
                h_mat[k + 1][k] = h_next;
                if h_next > 1.0e-14 {
                    let inv = 1.0 / h_next;
                    for (dst, &src) in self.arnoldi_v[k + 1].iter_mut().zip(&self.buf_w) {
                        *dst = src * inv;
                    }
                } else {
                    self.arnoldi_v[k + 1].fill(0.0);
                    self.arnoldi_v[k + 1][(k + 1) % n] = 1.0;
                }
            }
        }
        let t_jvp_ns = (t_jvp_ns_sum as f64).max(1.0);

        // Compute skew/nonnormal ratio ||H - H^T||_F / (||H||_F + eps)
        let mut h_frob_sq = 0.0_f64;
        let mut skew_sq = 0.0_f64;
        for i in 0..m_arn {
            for j in 0..m_arn {
                h_frob_sq += h_mat[i][j] * h_mat[i][j];
                let diff = h_mat[i][j] - h_mat[j][i];
                skew_sq += diff * diff;
            }
        }
        let skew_ratio = (skew_sq / (h_frob_sq + 1.0e-30)).sqrt();

        // 3. Prepare PC and measure live t_pc cleanly over m_arn=4 pure PC applications
        self.probe_pc.prepare(shift)?;
        let mut probe_pc_calls = 0u64;
        let mut t_pc_ns_sum = 0u128;
        for k in 0..m_arn {
            self.buf_z.copy_from_slice(&self.arnoldi_v[k]);
            let t_s = Instant::now();
            self.probe_pc.apply(&mut self.buf_z)?;
            t_pc_ns_sum += t_s.elapsed().as_nanos();
            black_box(&self.buf_z);
            probe_pc_calls += 1;
            counters.preconditioner_apps += 1;
            counters.preconditioner_vectors += 1;
        }
        let t_pc_ns = (t_pc_ns_sum as f64).max(1.0);
        let alpha_hat = t_pc_ns / t_jvp_ns;

        // 4. Shifted-operator PC contraction test: eta_pc = || (I - h*gamma*J)(shift * P v0) - v0 ||_2
        self.buf_z.copy_from_slice(&self.arnoldi_v[0]);
        self.probe_pc.apply(&mut self.buf_z)?;
        probe_pc_calls += 1;
        counters.preconditioner_apps += 1;
        counters.preconditioner_vectors += 1;
        for zi in &mut self.buf_z {
            *zi *= shift;
        }
        jvp(t0, y0, &self.buf_z, &mut self.buf_jz)?;
        probe_jvp_calls += 1;
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        let mut resid_sq = 0.0_f64;
        for i in 0..n {
            let ri = (self.buf_z[i] - hg * self.buf_jz[i]) - self.arnoldi_v[0][i];
            resid_sq += ri * ri;
        }
        let eta_pc = resid_sq.sqrt();

        // 5. Non-leaky routing decision (strictly from live measured observables):
        //    - Expensive PC (alpha_hat >= 0.85): abstain from PC -> frg_poly1_no_pc
        //    - Non-contractive PC (eta_pc >= 0.85): abstain from PC -> frg_poly1_no_pc
        //    - Strongly nonnormal / skew (skew_ratio >= 0.45): scalar/diagonal PC cannot capture
        //      off-diagonal shift -> abstain from PC -> frg_poly1_no_pc
        //    - Otherwise (cheap, contractive, non-skewed PC):
        //      conservative dominant arm -> frg_poly1_pc (poly_degree=1 avoids poly4 bloat)
        let route = if alpha_hat >= 0.85 {
            "abstain_pc_expensive_to_frg_poly1_no_pc"
        } else if eta_pc >= 0.85 {
            "abstain_pc_noncontractive_to_frg_poly1_no_pc"
        } else if skew_ratio >= 0.45 {
            "abstain_pc_nonnormal_to_frg_poly1_no_pc"
        } else {
            "default_cheap_pc_frg_poly1_pc"
        };

        Ok(ProbeTelemetry {
            alpha_hat,
            eta_pc,
            skew_ratio,
            route,
            fallback_triggered: false,
            fallback_reason: "none",
            probe_rhs_calls: 1,
            probe_jvp_calls,
            probe_pc_calls,
            probe_pc_preps: 1,
            failed_fast_jvp_calls: 0,
            failed_fast_rhs_calls: 0,
            failed_fast_pc_calls: 0,
            fallback_accepted_steps: 0,
        })
    }

    fn integrate_observed(
        &mut self,
        ode: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        opt: &AdaptiveStepConfig,
        sched: &OutputSchedule,
    ) -> CoreResult<UnifiedRun> {
        let mut probe_counters = WorkCounters::default();
        let mut probe = self.run_probe(ode, t_span, y0, opt.initial_step, &mut probe_counters)?;

        let ws = match probe.route {
            "optin_cheap_pc_frg_poly4_pc" => &mut self.frg_poly4_pc,
            "default_cheap_pc_frg_poly1_pc" => &mut self.frg_poly1_pc,
            _ => &mut self.frg_poly1_no_pc,
        };

        let fast_res = ws.integrate_observed(ode, t_span, y0, opt, sched)?;
        let fast_g3 = ws.g3_current_w_statistics();
        let fast_pc = ws.stage_preconditioner_work();
        let fast_pol = ws.stage_solve_policy_statistics();
        let fast_restarts = fast_pol.cycles.saturating_sub(fast_pol.completed_solves);
        let fast_growth = sum_growth(ws);
        let fast_bytes = ws.krylov_workspace_bytes().total() + ws.current_w_projection_bytes();

        let all_finite = fast_res
            .observed
            .y
            .iter()
            .all(|row| row.iter().all(|v| v.is_finite()));

        // Transactional fallback trigger ONLY on genuine failure / non-finite / linear-solve failure
        let need_fallback = !fast_res.observed.success
            || !all_finite
            || fast_res.observed.counters.linear_solve_failures > 0;

        if !need_fallback {
            let mut total_counters = probe_counters;
            total_counters.accumulate(fast_res.observed.counters);
            self.last_probe = probe;
            return Ok(UnifiedRun {
                t: fast_res.observed.t,
                y: fast_res.observed.y,
                success: fast_res.observed.success,
                message: fast_res.observed.message,
                counters: total_counters,
                attempts: fast_res.attempts,
                accepted_steps: fast_res.accepted_steps,
                rejected_steps: fast_res.rejected_steps,
                pc_preps: probe.probe_pc_preps + fast_pc.preparations,
                pc_apps: probe.probe_pc_calls + fast_pc.applications,
                poly_steps: fast_g3.poly_steps,
                projection_hits: fast_g3.projection_exact_exits + fast_g3.projection_warm_starts,
                restarts: fast_restarts,
                krylov_workspace_growth: fast_growth,
                workspace_bytes: fast_bytes,
                critical_depth_median: 8,
                critical_depth_p95: 8,
                fallback_steps: 0,
                probe: Some(probe),
            });
        }

        // Transactional rollback & full-cost protected fallback to protected_jf_rodas5p
        probe.fallback_triggered = true;
        probe.fallback_reason = if !fast_res.observed.success {
            "fast_lane_incomplete"
        } else if !all_finite {
            "fast_lane_nonfinite"
        } else {
            "fast_lane_linear_solve_failure"
        };
        probe.failed_fast_jvp_calls = fast_res.observed.counters.jvp_calls;
        probe.failed_fast_rhs_calls = fast_res.observed.counters.rhs_calls;
        probe.failed_fast_pc_calls = fast_pc.applications;

        let fb_res = self
            .protected_ws
            .integrate_observed(ode, t_span, y0, opt, sched)?;
        let fb_pol = self.protected_ws.stage_solve_policy_statistics();
        let fb_restarts = fb_pol.cycles.saturating_sub(fb_pol.completed_solves);
        let fb_growth = sum_growth(&self.protected_ws);
        let fb_bytes = self.protected_ws.krylov_workspace_bytes().total()
            + self.protected_ws.current_w_projection_bytes();

        probe.fallback_accepted_steps = fb_res.accepted_steps;
        let mut total_counters = probe_counters;
        total_counters.accumulate(fast_res.observed.counters);
        total_counters.accumulate(fb_res.observed.counters);
        total_counters.fallback_steps = total_counters
            .fallback_steps
            .saturating_add(fb_res.accepted_steps as u64);

        self.last_probe = probe;
        Ok(UnifiedRun {
            t: fb_res.observed.t,
            y: fb_res.observed.y,
            success: fb_res.observed.success,
            message: fb_res.observed.message,
            counters: total_counters,
            attempts: fast_res.attempts + fb_res.attempts,
            accepted_steps: fb_res.accepted_steps,
            rejected_steps: fast_res.rejected_steps + fb_res.rejected_steps,
            pc_preps: probe.probe_pc_preps + fast_pc.preparations,
            pc_apps: probe.probe_pc_calls + fast_pc.applications,
            poly_steps: fast_g3.poly_steps,
            projection_hits: fast_g3.projection_exact_exits + fast_g3.projection_warm_starts,
            restarts: fast_restarts + fb_restarts,
            krylov_workspace_growth: fast_growth + fb_growth,
            workspace_bytes: fast_bytes.max(fb_bytes),
            critical_depth_median: 8,
            critical_depth_p95: 8,
            fallback_steps: fb_res.accepted_steps,
            probe: Some(probe),
        })
    }

    fn integrate_fixed_steps(
        &mut self,
        ode: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
    ) -> CoreResult<Vec<f64>> {
        let h = (t_span.1 - t_span.0) / (n_steps as f64);
        let mut probe_counters = WorkCounters::default();
        let probe = self.run_probe(ode, t_span, y0, h, &mut probe_counters)?;
        let ws = match probe.route {
            "optin_cheap_pc_frg_poly4_pc" => &mut self.frg_poly4_pc,
            "default_cheap_pc_frg_poly1_pc" => &mut self.frg_poly1_pc,
            _ => &mut self.frg_poly1_no_pc,
        };
        rodas_mf_fixed_steps(ws, ode, t_span, y0, n_steps)
    }
}

enum ArmWorkspace {
    RodasMf(Rodas5pMfFastWorkspace),
    LowDepthRow(LowDepthRowFastWorkspace),
    Composite(Box<CompositePortfolioWorkspace>),
}

impl ArmWorkspace {
    fn integrate_observed(
        &mut self,
        arm: CandidateArm,
        ode: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        opt: &AdaptiveStepConfig,
        sched: &OutputSchedule,
    ) -> CoreResult<UnifiedRun> {
        match self {
            ArmWorkspace::RodasMf(ws) => {
                let res = ws.integrate_observed(ode, t_span, y0, opt, sched)?;
                let g3 = ws.g3_current_w_statistics();
                let pc_w = ws.stage_preconditioner_work();
                let pol = ws.stage_solve_policy_statistics();
                let restarts = pol.cycles.saturating_sub(pol.completed_solves);
                let growth = sum_growth(ws);
                let bytes = ws.krylov_workspace_bytes().total() + ws.current_w_projection_bytes();
                let depth = arm.static_critical_depth();
                Ok(UnifiedRun {
                    t: res.observed.t,
                    y: res.observed.y,
                    success: res.observed.success,
                    message: res.observed.message,
                    counters: res.observed.counters,
                    attempts: res.attempts,
                    accepted_steps: res.accepted_steps,
                    rejected_steps: res.rejected_steps,
                    pc_preps: pc_w.preparations,
                    pc_apps: pc_w.applications,
                    poly_steps: g3.poly_steps,
                    projection_hits: g3.projection_exact_exits + g3.projection_warm_starts,
                    restarts,
                    krylov_workspace_growth: growth,
                    workspace_bytes: bytes,
                    critical_depth_median: depth,
                    critical_depth_p95: depth,
                    fallback_steps: res.observed.counters.fallback_steps as usize,
                    probe: None,
                })
            }
            ArmWorkspace::LowDepthRow(ws) => {
                let res = ws.integrate_observed(ode, t_span, y0, opt, sched)?;
                let ds = res.depth_stats;
                let depth = if ds.attempts_executed > 0 {
                    ((ds.total_executed_levels as f64) / (ds.attempts_executed as f64)).round()
                        as usize
                } else {
                    ds.theoretical_critical_depth
                };
                Ok(UnifiedRun {
                    t: res.observed.t,
                    y: res.observed.y,
                    success: res.observed.success,
                    message: res.observed.message,
                    counters: res.observed.counters,
                    attempts: res.attempts,
                    accepted_steps: res.accepted_steps,
                    rejected_steps: res.rejected_steps,
                    pc_preps: res.pc_work.preparations,
                    pc_apps: res.pc_work.applications,
                    poly_steps: 0,
                    projection_hits: ds.exact_exit_stages,
                    restarts: 0,
                    krylov_workspace_growth: 0,
                    workspace_bytes: res.workspace_bytes,
                    critical_depth_median: depth,
                    critical_depth_p95: ds.max_executed_depth_per_attempt.max(depth),
                    fallback_steps: ds.fallback_attempts as usize,
                    probe: None,
                })
            }
            ArmWorkspace::Composite(ws) => ws.integrate_observed(ode, t_span, y0, opt, sched),
        }
    }

    fn integrate_fixed_steps(
        &mut self,
        ode: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
    ) -> CoreResult<Vec<f64>> {
        match self {
            ArmWorkspace::RodasMf(ws) => rodas_mf_fixed_steps(ws, ode, t_span, y0, n_steps),
            ArmWorkspace::LowDepthRow(ws) => {
                let (y_end, _, _, _) = ws.integrate_fixed_steps(ode, t_span, y0, n_steps)?;
                Ok(y_end)
            }
            ArmWorkspace::Composite(ws) => ws.integrate_fixed_steps(ode, t_span, y0, n_steps),
        }
    }
}

fn rodas_mf_fixed_steps(
    ws: &mut Rodas5pMfFastWorkspace,
    ode: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    n_steps: usize,
) -> CoreResult<Vec<f64>> {
    let (t0, tf) = t_span;
    let h = (tf - t0) / (n_steps as f64);
    let mut y = y0.to_vec();
    let mut counters = WorkCounters::default();
    for step in 0..n_steps {
        let t = t0 + (step as f64) * h;
        let step_h = if step + 1 == n_steps { tf - t } else { h };
        let _ = ws.attempt(ode, t, &y, step_h, true, None, 1.0e-12, 1.0e-12, &mut counters)?;
        y.copy_from_slice(ws.y_new());
    }
    Ok(y)
}

fn sum_growth(ws: &Rodas5pMfFastWorkspace) -> u64 {
    let g = ws.krylov_workspace_growth();
    g.gmres_growth
        + g.least_squares_growth
        + g.lgmres_into_inner_growth
        + g.lgmres_into_snapshot_growth
        + g.lgmres_into_pool_growth
        + g.attempt_snapshot_growth
}

fn build_mf_workspace_with_lin_tol(
    ode: &OdeProblem,
    arm: CandidateArm,
    pc_diag: &[f64],
    extra_pc_work: usize,
    lin_rtol: f64,
    lin_atol: f64,
) -> CoreResult<Rodas5pMfFastWorkspace> {
    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;
    lin.rtol = lin_rtol;
    lin.atol = lin_atol;
    lin.maxiter = 240;
    lin.restart = match arm {
        CandidateArm::ProtectedJfRodas5p => 40,
        _ => 16,
    };

    let mut w = Rodas5pMfFastWorkspace::new(ode, &lin)?;
    w.set_gmres_into(true);

    let cand_002a_cfg = FrgCurrentWConfig {
        projection_dim: 16,
        min_projection_cosine: 0.1,
        max_basis_amplification: 1000.0,
        transpose_adaptive_tol: false,
        stage_safety: 0.001,
        poly_degree: 4,
        contraction_gate: 0.5,
    };

    match arm {
        CandidateArm::ProtectedJfRodas5p => {
            w.set_stage_solve_policy(MfStageSolvePolicy::Shipped)?;
        }
        CandidateArm::FrgDefault => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                pc_diag.to_vec(),
                extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(FrgCurrentWConfig::default()))?;
        }
        CandidateArm::FrgCurrentW002a8c19 => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                pc_diag.to_vec(),
                extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(cand_002a_cfg))?;
        }
        CandidateArm::FrgProj16Poly1 => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                pc_diag.to_vec(),
                extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            let mut cfg = cand_002a_cfg;
            cfg.poly_degree = 1;
            w.set_frg_current_w(Some(cfg))?;
        }
        CandidateArm::FrgProj16Poly1NoPc => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            let mut cfg = cand_002a_cfg;
            cfg.poly_degree = 1;
            w.set_frg_current_w(Some(cfg))?;
        }
        CandidateArm::G3CompositeProj8Poly1 => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                pc_diag.to_vec(),
                extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: false,
                restart_cap: Some(16),
            }))?;
            w.set_g3_current_w(Some(G3CurrentWConfig {
                projection_dim: 8,
                min_projection_cosine: 0.25,
                poly_degree: 1,
                contraction_gate: 0.5,
            }))?;
        }
        CandidateArm::LowDepthRow54S6D5 | CandidateArm::CompositePortfolioAbstention => {
            unreachable!("handled by build_arm_workspace");
        }
    }

    w.preallocate_krylov_basis();
    Ok(w)
}

fn build_mf_workspace(
    ode: &OdeProblem,
    arm: CandidateArm,
    pc_diag: &[f64],
    extra_pc_work: usize,
) -> CoreResult<Rodas5pMfFastWorkspace> {
    let def = RoutingOptions::default().matrix_free;
    build_mf_workspace_with_lin_tol(ode, arm, pc_diag, extra_pc_work, def.rtol, def.atol)
}

fn build_low_depth_workspace_with_lin_tol(
    ode: &OdeProblem,
    pc_diag: &[f64],
    extra_pc_work: usize,
    with_pc: bool,
    lin_rtol: f64,
    lin_atol: f64,
) -> CoreResult<LowDepthRowFastWorkspace> {
    let mut cfg = LowDepthRowConfig::default();
    cfg.linear.method = LinearMethod::Gmres;
    cfg.linear.preconditioner = PreconditionerKind::None;
    cfg.linear.x0_strategy = InitialGuess::Zero;
    cfg.linear.rtol = lin_rtol;
    cfg.linear.atol = lin_atol;
    cfg.linear.restart = if with_pc { 16 } else { 40 };
    cfg.linear.maxiter = 240;
    cfg.stage_policy = MfStageSolvePolicy::ColumnTestedDoubling;
    cfg.residual_accounting = ResidualAccounting::ReuseConfirmed;
    if with_pc {
        cfg.physical_krylov = Some(PhysicalKrylovConfig {
            exact_exit: true,
            restart_cap: Some(16),
        });
    } else {
        cfg.physical_krylov = None;
    }
    let mut ws = LowDepthRowFastWorkspace::new(ode, LowDepthRowKind::Row54S6D5, &cfg)?;
    if with_pc {
        ws.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
            pc_diag.to_vec(),
            extra_pc_work,
        ))))?;
    }
    Ok(ws)
}

fn build_low_depth_workspace(
    ode: &OdeProblem,
    pc_diag: &[f64],
    extra_pc_work: usize,
    with_pc: bool,
) -> CoreResult<LowDepthRowFastWorkspace> {
    let def = RoutingOptions::default().matrix_free;
    build_low_depth_workspace_with_lin_tol(ode, pc_diag, extra_pc_work, with_pc, def.rtol, def.atol)
}

fn build_arm_workspace_for_order(case: &ProblemSpec, arm: CandidateArm) -> CoreResult<ArmWorkspace> {
    let (lr, la) = (1.0e-13, 1.0e-15);
    match arm {
        CandidateArm::LowDepthRow54S6D5 => Ok(ArmWorkspace::LowDepthRow(
            build_low_depth_workspace_with_lin_tol(&case.ode_mf, &case.pc_diag, case.extra_pc_work, true, lr, la)?,
        )),
        CandidateArm::CompositePortfolioAbstention => {
            let mut cp = CompositePortfolioWorkspace::new(&case.ode_mf, &case.pc_diag, case.extra_pc_work)?;
            cp.frg_poly4_pc = build_mf_workspace_with_lin_tol(&case.ode_mf, CandidateArm::FrgCurrentW002a8c19, &case.pc_diag, case.extra_pc_work, lr, la)?;
            cp.frg_poly1_pc = build_mf_workspace_with_lin_tol(&case.ode_mf, CandidateArm::FrgProj16Poly1, &case.pc_diag, case.extra_pc_work, lr, la)?;
            cp.frg_poly1_no_pc = build_mf_workspace_with_lin_tol(&case.ode_mf, CandidateArm::FrgProj16Poly1NoPc, &case.pc_diag, case.extra_pc_work, lr, la)?;
            cp.protected_ws = build_mf_workspace_with_lin_tol(&case.ode_mf, CandidateArm::ProtectedJfRodas5p, &case.pc_diag, case.extra_pc_work, lr, la)?;
            Ok(ArmWorkspace::Composite(Box::new(cp)))
        }
        _ => Ok(ArmWorkspace::RodasMf(build_mf_workspace_with_lin_tol(
            &case.ode_mf,
            arm,
            &case.pc_diag,
            case.extra_pc_work,
            lr,
            la,
        )?)),
    }
}

fn build_arm_workspace(case: &ProblemSpec, arm: CandidateArm) -> CoreResult<ArmWorkspace> {
    match arm {
        CandidateArm::LowDepthRow54S6D5 => Ok(ArmWorkspace::LowDepthRow(
            build_low_depth_workspace(&case.ode_mf, &case.pc_diag, case.extra_pc_work, true)?,
        )),
        CandidateArm::CompositePortfolioAbstention => Ok(ArmWorkspace::Composite(Box::new(
            CompositePortfolioWorkspace::new(&case.ode_mf, &case.pc_diag, case.extra_pc_work)?,
        ))),
        _ => Ok(ArmWorkspace::RodasMf(build_mf_workspace(
            &case.ode_mf,
            arm,
            &case.pc_diag,
            case.extra_pc_work,
        )?)),
    }
}

struct ProblemSpec {
    name: &'static str,
    regime: &'static str,
    in_core_3x3_panel: bool,
    n: usize,
    extra_pc_work: usize,
    stiffness_ratio_est: f64,
    nonnormality_desc: &'static str,
    description: &'static str,
    t_span: (f64, f64),
    clock: Vec<f64>,
    y0: Vec<f64>,
    ode_ref: OdeProblem,
    ode_mf: OdeProblem,
    pc_diag: Vec<f64>,
    order_steps: [usize; 4],
}

fn make_uniform_clock(t0: f64, tf: f64, segments: usize) -> Vec<f64> {
    (0..=segments)
        .map(|k| t0 + (tf - t0) * (k as f64) / (segments as f64))
        .collect()
}

/// Regime 1: Non-autonomous nonlinear stiff reaction-diffusion / coupled slow-fast decay
/// (stiffness ratio ~ 1.25e5, smooth nonlinear slow dynamics + initial stiff transient).
fn make_regular_stiff_case_with_scale(
    name: &'static str,
    n: usize,
    stiff_base: f64,
    extra_pc_work: usize,
    in_core: bool,
    desc: &'static str,
) -> CoreResult<ProblemSpec> {
    assert!(n % 2 == 0);
    let m = n / 2;
    let d_u = 2.0_f64;
    let d_v = 6.0_f64;
    let a_vec: Vec<f64> = (0..m)
        .map(|k| {
            let x = (k as f64 + 0.5) / (m as f64);
            1.5 + 2.5 * x
        })
        .collect();
    let s_vec: Vec<f64> = (0..m)
        .map(|k| {
            let x = (k as f64 + 0.5) / (m as f64);
            stiff_base * (1.0 + 9.0 * x * x)
        })
        .collect();
    let cos_x: Vec<f64> = (0..m)
        .map(|k| {
            let x = (k as f64 + 0.5) / (m as f64);
            (PI * x).cos()
        })
        .collect();

    let g_fn = |u: f64| -> f64 { 0.6 + 0.35 * u / (1.0 + 0.25 * u * u) };
    let gp_fn = |u: f64| -> f64 {
        let den = 1.0 + 0.25 * u * u;
        0.35 * (1.0 - 0.25 * u * u) / (den * den)
    };

    let a_r = Arc::new(a_vec.clone());
    let s_r = Arc::new(s_vec.clone());
    let cx_r = Arc::new(cos_x.clone());
    let a_j = a_r.clone();
    let s_j = s_r.clone();
    let a_v = a_r.clone();
    let s_v = s_r.clone();
    let cx_t = cx_r.clone();

    let rhs = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        let force_t = 0.80 * (6.0 * PI * t).sin();
        for k in 0..m {
            let u = y[2 * k];
            let v = y[2 * k + 1];
            let u_l = if k > 0 { y[2 * (k - 1)] } else { u };
            let u_r = if k + 1 < m { y[2 * (k + 1)] } else { u };
            let v_l = if k > 0 { y[2 * (k - 1) + 1] } else { v };
            let v_r = if k + 1 < m { y[2 * (k + 1) + 1] } else { v };
            out[2 * k] = -a_r[k] * (u - 1.0)
                + 1.80 * (v * v - 0.5)
                + d_u * (u_l - 2.0 * u + u_r)
                + force_t * cx_r[k];
            out[2 * k + 1] = -s_r[k] * (v - g_fn(u)) + d_v * (v_l - 2.0 * v + v_r);
        }
        Ok(())
    });

    let jac = Arc::new(move |_t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
        let mut mat = DenseMatrix::zeros(n, n);
        for k in 0..m {
            let u = y[2 * k];
            let v = y[2 * k + 1];
            let i0 = 2 * k;
            let i1 = 2 * k + 1;
            let mut du_diag = -a_j[k];
            let mut dv_diag = -s_j[k];
            if k > 0 {
                mat[(i0, i0 - 2)] = d_u;
                du_diag -= d_u;
                mat[(i1, i1 - 2)] = d_v;
                dv_diag -= d_v;
            }
            if k + 1 < m {
                mat[(i0, i0 + 2)] = d_u;
                du_diag -= d_u;
                mat[(i1, i1 + 2)] = d_v;
                dv_diag -= d_v;
            }
            mat[(i0, i0)] = du_diag;
            mat[(i0, i1)] = 3.60 * v;
            mat[(i1, i0)] = s_j[k] * gp_fn(u);
            mat[(i1, i1)] = dv_diag;
        }
        Ok(mat)
    });

    let jvp = Arc::new(
        move |_t: f64, y: &[f64], w: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for k in 0..m {
                let u = y[2 * k];
                let v = y[2 * k + 1];
                let wu = w[2 * k];
                let wv = w[2 * k + 1];
                let wu_l = if k > 0 { w[2 * (k - 1)] } else { wu };
                let wu_r = if k + 1 < m { w[2 * (k + 1)] } else { wu };
                let wv_l = if k > 0 { w[2 * (k - 1) + 1] } else { wv };
                let wv_r = if k + 1 < m { w[2 * (k + 1) + 1] } else { wv };
                out[2 * k] = -a_v[k] * wu + 3.60 * v * wv + d_u * (wu_l - 2.0 * wu + wu_r);
                out[2 * k + 1] =
                    s_v[k] * gp_fn(u) * wu - s_v[k] * wv + d_v * (wv_l - 2.0 * wv + wv_r);
            }
            Ok(())
        },
    );

    let partial_t = Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        let df_dt = 4.80 * PI * (6.0 * PI * t).cos();
        for k in 0..m {
            out[2 * k] = df_dt * cx_t[k];
            out[2 * k + 1] = 0.0;
        }
        Ok(())
    });

    let mut y0 = vec![0.0_f64; n];
    let mut pc_diag = vec![0.0_f64; n];
    for k in 0..m {
        let x = (k as f64 + 0.5) / (m as f64);
        let u0 = 1.0 + 0.45 * (PI * x).cos() + 0.15 * (2.0 * PI * x).sin();
        let v0 = g_fn(u0) + 0.04 * (2.0 * PI * x).cos();
        y0[2 * k] = u0;
        y0[2 * k + 1] = v0;
        let deg = (if k > 0 { 1.0 } else { 0.0 }) + (if k + 1 < m { 1.0 } else { 0.0 });
        pc_diag[2 * k] = -a_vec[k] - deg * d_u;
        pc_diag[2 * k + 1] = -s_vec[k] - deg * d_v;
    }

    let ode_ref = OdeProblem::new(
        name,
        n,
        rhs,
        None,
        Some(jac),
        Some(jvp),
        Some(partial_t),
        false,
        None,
        None,
    )?;
    let ode_mf = ode_ref.jvp_only_clone()?;

    Ok(ProblemSpec {
        name,
        regime: "regular_stiff",
        in_core_3x3_panel: in_core,
        n,
        extra_pc_work,
        stiffness_ratio_est: (10.0 * stiff_base) / 1.5,
        nonnormality_desc: "near-normal slow-fast nonlinear coupling (stiff real spectrum)",
        description: desc,
        t_span: (0.0, 0.40),
        clock: make_uniform_clock(0.0, 0.40, 8),
        y0,
        ode_ref,
        ode_mf,
        pc_diag,
        order_steps: [8, 16, 32, 64],
    })
}

fn make_regular_stiff_case(
    name: &'static str,
    n: usize,
    extra_pc_work: usize,
    in_core: bool,
    desc: &'static str,
) -> CoreResult<ProblemSpec> {
    make_regular_stiff_case_with_scale(name, n, 1.0e4, extra_pc_work, in_core, desc)
}

/// Regime 2: Coupled Nonlinear Oscillatory Stiff System
/// (large imaginary eigenvalues +/-i*omega with omega in [40, 120] + stiff real modes).
fn make_oscillatory_stiff_case_with_mu(
    name: &'static str,
    n: usize,
    mu_base: f64,
    desc: &'static str,
) -> CoreResult<ProblemSpec> {
    assert!(n % 4 == 0);
    let m = n / 4;
    let kappa = 4.0_f64;
    let d_r = 2.0_f64;

    let omega: Vec<f64> = (0..m)
        .map(|k| {
            let x = (k as f64 + 0.5) / (m as f64);
            40.0 + 80.0 * x
        })
        .collect();
    let zeta: Vec<f64> = (0..m)
        .map(|k| {
            let x = (k as f64 + 0.5) / (m as f64);
            0.4 + 0.6 * x
        })
        .collect();
    let mu: Vec<f64> = (0..m)
        .map(|k| {
            let x = (k as f64 + 0.5) / (m as f64);
            mu_base * (1.0 + 2.3333333333333335 * x)
        })
        .collect();
    let nu: Vec<f64> = (0..m)
        .map(|k| {
            let x = (k as f64 + 0.5) / (m as f64);
            0.7 + 0.8 * x
        })
        .collect();

    let phi_fn = |q: f64| -> f64 { 0.2 * q * q / (1.0 + q * q) };
    let phip_fn = |q: f64| -> f64 {
        let den = 1.0 + q * q;
        0.4 * q / (den * den)
    };

    let om_r = Arc::new(omega.clone());
    let ze_r = Arc::new(zeta.clone());
    let mu_r = Arc::new(mu.clone());
    let nu_r = Arc::new(nu.clone());

    let om_j = om_r.clone();
    let ze_j = ze_r.clone();
    let mu_j = mu_r.clone();
    let nu_j = nu_r.clone();

    let om_v = om_r.clone();
    let ze_v = ze_r.clone();
    let mu_v = mu_r.clone();
    let nu_v = nu_r.clone();

    let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        for k in 0..m {
            let b = 4 * k;
            let (q, p, r, s) = (y[b], y[b + 1], y[b + 2], y[b + 3]);
            let q_l = if k > 0 { y[4 * (k - 1)] } else { q };
            let q_r = if k + 1 < m { y[4 * (k + 1)] } else { q };
            let r_l = if k > 0 { y[4 * (k - 1) + 2] } else { r };
            let r_r = if k + 1 < m { y[4 * (k + 1) + 2] } else { r };

            out[b] = -ze_r[k] * q + om_r[k] * p + 0.25 * r;
            out[b + 1] = -om_r[k] * q - ze_r[k] * p - 0.6 * q * q * q
                + kappa * (q_l - 2.0 * q + q_r)
                + 0.30 * s;
            out[b + 2] = -mu_r[k] * (r - phi_fn(q)) + d_r * (r_l - 2.0 * r + r_r);
            out[b + 3] = -nu_r[k] * (s - 0.5) + 0.35 * p * q - 0.15 * s * s * s;
        }
        Ok(())
    });

    let jac = Arc::new(move |_t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
        let mut mat = DenseMatrix::zeros(n, n);
        for k in 0..m {
            let b = 4 * k;
            let (q, p, _r, s) = (y[b], y[b + 1], y[b + 2], y[b + 3]);

            // Row q
            mat[(b, b)] = -ze_j[k];
            mat[(b, b + 1)] = om_j[k];
            mat[(b, b + 2)] = 0.25;

            // Row p
            let mut dp_dq = -om_j[k] - 1.8 * q * q;
            if k > 0 {
                mat[(b + 1, 4 * (k - 1))] = kappa;
                dp_dq -= kappa;
            }
            if k + 1 < m {
                mat[(b + 1, 4 * (k + 1))] = kappa;
                dp_dq -= kappa;
            }
            mat[(b + 1, b)] = dp_dq;
            mat[(b + 1, b + 1)] = -ze_j[k];
            mat[(b + 1, b + 3)] = 0.30;

            // Row r
            let mut dr_dr = -mu_j[k];
            if k > 0 {
                mat[(b + 2, 4 * (k - 1) + 2)] = d_r;
                dr_dr -= d_r;
            }
            if k + 1 < m {
                mat[(b + 2, 4 * (k + 1) + 2)] = d_r;
                dr_dr -= d_r;
            }
            mat[(b + 2, b)] = mu_j[k] * phip_fn(q);
            mat[(b + 2, b + 2)] = dr_dr;

            // Row s
            mat[(b + 3, b)] = 0.35 * p;
            mat[(b + 3, b + 1)] = 0.35 * q;
            mat[(b + 3, b + 3)] = -nu_j[k] - 0.45 * s * s;
        }
        Ok(mat)
    });

    let jvp = Arc::new(
        move |_t: f64, y: &[f64], w: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for k in 0..m {
                let b = 4 * k;
                let (q, p, _r, s) = (y[b], y[b + 1], y[b + 2], y[b + 3]);
                let (wq, wp, wr, ws) = (w[b], w[b + 1], w[b + 2], w[b + 3]);
                let wq_l = if k > 0 { w[4 * (k - 1)] } else { wq };
                let wq_r = if k + 1 < m { w[4 * (k + 1)] } else { wq };
                let wr_l = if k > 0 { w[4 * (k - 1) + 2] } else { wr };
                let wr_r = if k + 1 < m { w[4 * (k + 1) + 2] } else { wr };

                out[b] = -ze_v[k] * wq + om_v[k] * wp + 0.25 * wr;
                out[b + 1] = (-om_v[k] - 1.8 * q * q) * wq - ze_v[k] * wp
                    + kappa * (wq_l - 2.0 * wq + wq_r)
                    + 0.30 * ws;
                out[b + 2] =
                    mu_v[k] * phip_fn(q) * wq - mu_v[k] * wr + d_r * (wr_l - 2.0 * wr + wr_r);
                out[b + 3] = 0.35 * p * wq + 0.35 * q * wp + (-nu_v[k] - 0.45 * s * s) * ws;
            }
            Ok(())
        },
    );

    let mut y0 = vec![0.0_f64; n];
    let mut pc_diag = vec![0.0_f64; n];
    for k in 0..m {
        let x = (k as f64 + 0.5) / (m as f64);
        let b = 4 * k;
        let q0 = 0.6 * (PI * x).cos();
        let p0 = 0.5 * (PI * x).sin();
        let r0 = phi_fn(q0) + 0.02;
        let s0 = 0.4 + 0.2 * (2.0 * PI * x).cos();
        y0[b] = q0;
        y0[b + 1] = p0;
        y0[b + 2] = r0;
        y0[b + 3] = s0;
        let deg = (if k > 0 { 1.0 } else { 0.0 }) + (if k + 1 < m { 1.0 } else { 0.0 });
        pc_diag[b] = -zeta[k];
        pc_diag[b + 1] = -zeta[k];
        pc_diag[b + 2] = -mu[k] - deg * d_r;
        pc_diag[b + 3] = -nu[k] - 0.45 * s0 * s0;
    }

    let ode_ref = OdeProblem::new(
        name,
        n,
        rhs,
        None,
        Some(jac),
        Some(jvp),
        None,
        true,
        None,
        None,
    )?;
    let ode_mf = ode_ref.jvp_only_clone()?;

    Ok(ProblemSpec {
        name,
        regime: "oscillatory_stiff",
        in_core_3x3_panel: true,
        n,
        extra_pc_work: 0,
        stiffness_ratio_est: (mu_base * 3.3333333333333335) / 0.4,
        nonnormality_desc: "skew-symmetric +/-i*omega (40..120) + stiff real modes",
        description: desc,
        t_span: (0.0, 0.16),
        clock: make_uniform_clock(0.0, 0.16, 8),
        y0,
        ode_ref,
        ode_mf,
        pc_diag,
        order_steps: [16, 32, 64, 128],
    })
}

fn make_oscillatory_stiff_case(
    name: &'static str,
    n: usize,
    desc: &'static str,
) -> CoreResult<ProblemSpec> {
    make_oscillatory_stiff_case_with_mu(name, n, 1.5e3, desc)
}

/// Regime 3: Strongly Nonnormal Nonlinear High-Peclet Convection-Diffusion-Reaction
/// (cell Peclet = 12, sub/sup = 13 -> massive eigenvector nonnormality & transient growth).
fn make_nonnormal_convdiff_case(
    name: &'static str,
    n: usize,
    desc: &'static str,
) -> CoreResult<ProblemSpec> {
    let dx = 1.0 / (n as f64);
    let c_phys = 6.0_f64;
    let adv_c = c_phys / dx;
    let diff_c = adv_c / 12.0; // Pe_cell = 12 -> sub/sup = 13 across all n!
    let diag_val = -2.0 * diff_c - adv_c;
    let sub_val = diff_c + adv_c;
    let sup_val = diff_c;
    let beta_dx = 0.30 / dx;
    let react_c = 0.80_f64;

    let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        for i in 0..n {
            let yi = y[i];
            let yl = if i > 0 { y[i - 1] } else { 0.0 };
            let yr = if i + 1 < n { y[i + 1] } else { 0.0 };
            let lin = diag_val * yi + sub_val * yl + sup_val * yr;
            let burgers = -beta_dx * yi * (yi - yl);
            let react = react_c * yi * (1.0 - yi);
            out[i] = lin + burgers + react;
        }
        Ok(())
    });

    let jac = Arc::new(move |_t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
        let mut mat = DenseMatrix::zeros(n, n);
        for i in 0..n {
            let yi = y[i];
            let yl = if i > 0 { y[i - 1] } else { 0.0 };
            mat[(i, i)] = diag_val - beta_dx * (2.0 * yi - yl) + react_c * (1.0 - 2.0 * yi);
            if i > 0 {
                mat[(i, i - 1)] = sub_val + beta_dx * yi;
            }
            if i + 1 < n {
                mat[(i, i + 1)] = sup_val;
            }
        }
        Ok(mat)
    });

    let jvp = Arc::new(
        move |_t: f64, y: &[f64], w: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let yi = y[i];
                let yl = if i > 0 { y[i - 1] } else { 0.0 };
                let wi = w[i];
                let wl = if i > 0 { w[i - 1] } else { 0.0 };
                let wr = if i + 1 < n { w[i + 1] } else { 0.0 };
                let d_ii = diag_val - beta_dx * (2.0 * yi - yl) + react_c * (1.0 - 2.0 * yi);
                let d_im1 = sub_val + beta_dx * yi;
                out[i] = d_ii * wi + d_im1 * wl + sup_val * wr;
            }
            Ok(())
        },
    );

    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = (i as f64 + 0.5) * dx;
            (-((x - 0.25) * (x - 0.25)) / 0.015).exp()
        })
        .collect();
    let pc_diag = vec![diag_val; n];

    let ode_ref = OdeProblem::new(
        name,
        n,
        rhs,
        None,
        Some(jac),
        Some(jvp),
        None,
        true,
        None,
        None,
    )?;
    let ode_mf = ode_ref.jvp_only_clone()?;

    Ok(ProblemSpec {
        name,
        regime: "nonnormal",
        in_core_3x3_panel: true,
        n,
        extra_pc_work: 0,
        stiffness_ratio_est: diag_val.abs(),
        nonnormality_desc: "high-Peclet Toeplitz upwind shift (sub/sup=13, kappa(V)=13^((n-1)/2)) + Burgers nonlinearity",
        description: desc,
        t_span: (0.0, 0.08),
        clock: make_uniform_clock(0.0, 0.08, 8),
        y0,
        ode_ref,
        ode_mf,
        pc_diag,
        order_steps: [8, 16, 32, 64],
    })
}

fn build_panel() -> CoreResult<Vec<ProblemSpec>> {
    Ok(vec![
        // Core 3x3 regular ODE panel (all 3 mandatory G0 regimes x n in {24, 64, 128})
        make_regular_stiff_case(
            "stiff_nl_coupled_24",
            24,
            0,
            true,
            "24D non-autonomous nonlinear stiff reaction-diffusion (stiffness ~1.25e5, cheap PC)",
        )?,
        make_regular_stiff_case(
            "stiff_nl_coupled_64",
            64,
            0,
            true,
            "64D non-autonomous nonlinear stiff reaction-diffusion (stiffness ~1.25e5, cheap PC)",
        )?,
        make_regular_stiff_case(
            "stiff_nl_coupled_128",
            128,
            0,
            true,
            "128D non-autonomous nonlinear stiff reaction-diffusion (stiffness ~1.25e5, cheap PC)",
        )?,
        make_oscillatory_stiff_case(
            "osc_stiff_coupled_24",
            24,
            "24D coupled Duffing stiff oscillators (+/-i*40..120 + real -1.5e3..-5e3)",
        )?,
        make_oscillatory_stiff_case(
            "osc_stiff_coupled_64",
            64,
            "64D coupled Duffing stiff oscillators (+/-i*40..120 + real -1.5e3..-5e3)",
        )?,
        make_oscillatory_stiff_case(
            "osc_stiff_coupled_128",
            128,
            "128D coupled Duffing stiff oscillators (+/-i*40..120 + real -1.5e3..-5e3)",
        )?,
        make_nonnormal_convdiff_case(
            "nonnormal_convdiff_24",
            24,
            "24D nonlinear high-Peclet convection-diffusion-reaction (Pe_cell=12, sub/sup=13)",
        )?,
        make_nonnormal_convdiff_case(
            "nonnormal_convdiff_64",
            64,
            "64D nonlinear high-Peclet convection-diffusion-reaction (Pe_cell=12, sub/sup=13)",
        )?,
        make_nonnormal_convdiff_case(
            "nonnormal_convdiff_128",
            128,
            "128D nonlinear high-Peclet convection-diffusion-reaction (Pe_cell=12, sub/sup=13)",
        )?,
        // Expensive-PC stress sub-panel (non-trivial PC cost c_PC > c_JVP)
        make_regular_stiff_case(
            "stiff_expensive_pc_64",
            64,
            12,
            false,
            "64D regular stiff with expensive PC model (12 sweeps/apply, c_PC > c_JVP)",
        )?,
        make_regular_stiff_case(
            "stiff_expensive_pc_128",
            128,
            12,
            false,
            "128D regular stiff with expensive PC model (12 sweeps/apply, c_PC > c_JVP)",
        )?,
    ])
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn l2_norm(v: &[f64]) -> f64 {
    dot(v, v).sqrt()
}

fn rel_l2_err(y: &[f64], y_ref: &[f64]) -> f64 {
    let mut num_sq = 0.0_f64;
    let mut den_sq = 0.0_f64;
    for (&a, &b) in y.iter().zip(y_ref) {
        let d = a - b;
        num_sq += d * d;
        den_sq += b * b;
    }
    num_sq.sqrt() / (1.0 + den_sq.sqrt())
}

fn peak_and_end_rel_l2_err(traj: &[Vec<f64>], ref_traj: &[Vec<f64>]) -> (f64, f64) {
    if traj.len() != ref_traj.len() || traj.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    let mut peak = 0.0_f64;
    for (a, b) in traj.iter().zip(ref_traj) {
        let e = rel_l2_err(a, b);
        if !e.is_finite() {
            return (f64::NAN, f64::NAN);
        }
        peak = peak.max(e);
    }
    let end = rel_l2_err(traj.last().unwrap(), ref_traj.last().unwrap());
    (peak, end)
}

fn median_f64(vals: &mut [f64]) -> f64 {
    vals.sort_by(|a, b| a.total_cmp(b));
    let m = vals.len();
    if m % 2 == 1 {
        vals[m / 2]
    } else {
        0.5 * (vals[m / 2 - 1] + vals[m / 2])
    }
}

fn read_cpus_allowed() -> String {
    if let Ok(text) = fs::read_to_string("/proc/self/status") {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("Cpus_allowed_list:") {
                return rest.trim().to_string();
            }
        }
    }
    "unknown".to_string()
}

/// Verify analytical JVP == J * v to machine precision and matches finite-difference RHS derivative.
fn verify_jvp_consistency(case: &ProblemSpec) -> CoreResult<(f64, f64)> {
    let n = case.n;
    let t = 0.5 * (case.t_span.0 + case.t_span.1);
    let mut v = vec![0.0_f64; n];
    for (i, vi) in v.iter_mut().enumerate() {
        *vi = ((i as f64 + 1.0) * 1.61803398875).sin();
    }
    let vn = l2_norm(&v);
    for vi in &mut v {
        *vi /= vn;
    }

    let jvp = case.ode_ref.jvp_callback().unwrap();
    let mut jvp_out = vec![0.0_f64; n];
    jvp(t, &case.y0, &v, &mut jvp_out)?;

    let mut counters = WorkCounters::default();
    let jmat = case.ode_ref.dense_jacobian(t, &case.y0, &mut counters)?;
    let mut mv_out = vec![0.0_f64; n];
    for i in 0..n {
        let mut s = 0.0;
        for j in 0..n {
            s += jmat[(i, j)] * v[j];
        }
        mv_out[i] = s;
    }
    let exact_diff = rel_l2_err(&jvp_out, &mv_out);

    let eps = 1.0e-7;
    let mut yp = case.y0.clone();
    let mut ym = case.y0.clone();
    for i in 0..n {
        yp[i] += eps * v[i];
        ym[i] -= eps * v[i];
    }
    let mut fp = vec![0.0_f64; n];
    let mut fm = vec![0.0_f64; n];
    case.ode_ref.eval_rhs_into(t, &yp, &mut fp, &mut counters)?;
    case.ode_ref.eval_rhs_into(t, &ym, &mut fm, &mut counters)?;
    let fd: Vec<f64> = fp
        .iter()
        .zip(&fm)
        .map(|(a, b)| (a - b) / (2.0 * eps))
        .collect();
    let fd_diff = rel_l2_err(&jvp_out, &fd);
    Ok((exact_diff, fd_diff))
}

/// Generate dual-family tight-tolerance external reference trajectory on the exact common clock:
/// Primary: Radau IIA3 (`rtol = 1e-13, atol = 1e-15`).
/// Independent cross-check: Dense LU RODAS5P (`rtol = 1e-13, atol = 1e-15`).
fn generate_dual_verified_reference(
    case: &ProblemSpec,
) -> CoreResult<(Vec<Vec<f64>>, f64, usize, usize)> {
    let sched = OutputSchedule::new(case.clock.clone())?;
    let ref_opt = AdaptiveStepConfig {
        rtol: 1.0e-13,
        atol: 1.0e-15,
        initial_step: 1.0e-5,
        max_attempts: 40_000,
        ..Default::default()
    };

    let radau_res = integrate_radau_adaptive_observed(
        &case.ode_ref,
        case.t_span,
        &case.y0,
        &RadauConfig::default(),
        &ref_opt,
        &sched,
    )?;
    if !radau_res.observed.success {
        return Err(CoreError::InvalidInput(format!(
            "Radau IIA3 reference failed on {}: {}",
            case.name, radau_res.observed.message
        )));
    }

    let rodas_res =
        integrate_rodas5p_fast_observed(&case.ode_ref, case.t_span, &case.y0, &ref_opt, &sched)?;
    if !rodas_res.observed.success {
        return Err(CoreError::InvalidInput(format!(
            "Dense RODAS5P reference cross-check failed on {}: {}",
            case.name, rodas_res.observed.message
        )));
    }

    let (dual_peak_diff, _) =
        peak_and_end_rel_l2_err(&radau_res.observed.y, &rodas_res.observed.y);
    Ok((
        radau_res.observed.y,
        dual_peak_diff,
        radau_res.observed.internal_steps,
        rodas_res.accepted_steps,
    ))
}

fn adaptive_config_for_rtol(rtol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol,
        atol: rtol * ATOL_FACTOR,
        initial_step: 1.0e-3,
        max_attempts: 4096,
        ..Default::default()
    }
}

fn run_check_mode(cases: &[ProblemSpec], out_path: Option<String>) -> CoreResult<()> {
    let mut ref_reports = Vec::new();
    let mut panel_results = Vec::new();
    let mut order_results = Vec::new();
    let mut low_depth_no_pc_diag = Vec::new();

    // Generate & dual-verify references for all problems first (cache for expensive-PC duplicates).
    let mut references: Vec<Vec<Vec<f64>>> = Vec::with_capacity(cases.len());
    for case in cases {
        let (jvp_exact_diff, jvp_fd_diff) = verify_jvp_consistency(case)?;
        let (ref_y, dual_diff, radau_steps, rodas_steps) = generate_dual_verified_reference(case)?;
        eprintln!(
            "[ref] {:<24} n={:<3} dual_peak_diff={:.3e} jvp_vs_J={:.3e} jvp_vs_fd={:.3e} radau_steps={} rodas_steps={}",
            case.name, case.n, dual_diff, jvp_exact_diff, jvp_fd_diff, radau_steps, rodas_steps
        );
        ref_reports.push(json!({
            "case": case.name,
            "regime": case.regime,
            "n": case.n,
            "in_core_3x3_panel": case.in_core_3x3_panel,
            "extra_pc_work": case.extra_pc_work,
            "stiffness_ratio_est": case.stiffness_ratio_est,
            "nonnormality_desc": case.nonnormality_desc,
            "description": case.description,
            "t_span": [case.t_span.0, case.t_span.1],
            "clock_points": case.clock.len(),
            "jvp_vs_dense_J_rel_err": jvp_exact_diff,
            "jvp_vs_fd_rel_err": jvp_fd_diff,
            "primary_reference": "radau_iia3_rtol1e-13_atol1e-15",
            "secondary_cross_check": "dense_rodas5p_rtol1e-13_atol1e-15",
            "dual_reference_peak_rel_l2_diff": dual_diff,
            "dual_reference_agreed_lt_1e10": dual_diff < 1.0e-10,
            "radau_ref_steps": radau_steps,
            "rodas_ref_steps": rodas_steps,
        }));
        references.push(ref_y);
    }

    // 1. Observed global order via fixed-step refinement across all 3 regimes:
    //    (a) Slow-manifold fixed-step order on [clock[1], tf] for all 3 regimes at n=24 and n=64
    //        (eliminates initial exponential layer O(exp(-1e5 t)) while preserving full stiffness
    //         so stiff Prothero-Robinson order vs classical order is cleanly exposed!).
    //    (b) Classical asymptotic order on moderate-stiffness regular ODE (stiff_base=20) so
    //        true classical order 5.0 is verified in Regime 1 alongside Regime 2 & Regime 3.
    let order_case_indices: Vec<usize> = cases
        .iter()
        .enumerate()
        .filter(|(_, c)| c.in_core_3x3_panel && (c.n == 24 || c.n == 64))
        .map(|(i, _)| i)
        .collect();

    for &idx in &order_case_indices {
        let case = &cases[idx];
        let smooth_span = (case.clock[1], case.t_span.1);
        let y_smooth_start = &references[idx][1];
        let y_ref_end = references[idx].last().unwrap();
        let mut arm_orders = Vec::new();
        for &arm in &ARMS {
            let mut ws = build_arm_workspace_for_order(case, arm)?;
            let mut step_errs = Vec::new();
            let mut slopes = Vec::new();
            let mut ok_all = true;
            for &n_steps in &case.order_steps {
                match ws.integrate_fixed_steps(&case.ode_mf, smooth_span, y_smooth_start, n_steps) {
                    Ok(y_end) => {
                        let err = rel_l2_err(&y_end, y_ref_end);
                        if !err.is_finite() {
                            ok_all = false;
                        }
                        step_errs.push(err);
                    }
                    Err(_) => {
                        ok_all = false;
                        step_errs.push(f64::NAN);
                    }
                }
            }
            for w in step_errs.windows(2) {
                if w[0].is_finite() && w[1].is_finite() && w[0] > 1.0e-12 && w[1] > 1.0e-12 {
                    slopes.push((w[0] / w[1]).log2());
                } else {
                    slopes.push(f64::NAN);
                }
            }
            let valid_slopes: Vec<f64> = slopes
                .iter()
                .copied()
                .filter(|v| v.is_finite())
                .collect();
            let best_asymp_slope = valid_slopes.last().copied();
            arm_orders.push(json!({
                "arm": arm.name(),
                "ok": ok_all,
                "n_steps": case.order_steps,
                "end_rel_l2_errors": step_errs.iter().map(|&e| if e.is_finite() { json!(e) } else { Value::Null }).collect::<Vec<_>>(),
                "pairwise_orders": slopes.iter().map(|&p| if p.is_finite() { json!(p) } else { Value::Null }).collect::<Vec<_>>(),
                "asymptotic_order": best_asymp_slope.map(|v| json!(v)).unwrap_or(Value::Null),
            }));
        }
        order_results.push(json!({
            "case": case.name,
            "order_kind": "slow_manifold_panel_fixed_step",
            "regime": case.regime,
            "n": case.n,
            "t_span_used": [smooth_span.0, smooth_span.1],
            "n_steps_ladder": case.order_steps,
            "arms": arm_orders,
        }));
    }

    // Classical-regime asymptotic order verification across Regular Stiff (resolved h*|lambda|)
    // and Oscillatory Stiff (resolved h*mu) alongside Nonnormal (which already resolves at n=24/64)
    let classical_probes: Vec<(ProblemSpec, [usize; 4])> = vec![
        (
            make_regular_stiff_case_with_scale(
                "regular_stiff_classical_order_64",
                64,
                2.0,
                0,
                false,
                "64D non-autonomous nonlinear reaction-diffusion in classical asymptotic regime (h*|lambda| < 1)",
            )?,
            [8, 16, 32, 64],
        ),
        (
            make_oscillatory_stiff_case_with_mu(
                "osc_stiff_classical_order_64",
                64,
                5.0,
                "64D coupled Duffing oscillators +/-i*40..120 in classical asymptotic regime (h*mu < 1)",
            )?,
            [16, 32, 64, 128],
        ),
    ];

    for (probe_case, steps_ladder) in &classical_probes {
        let (mod_ref, mod_dual_diff, _, _) = generate_dual_verified_reference(probe_case)?;
        let smooth_span = (probe_case.clock[1], probe_case.t_span.1);
        let y_smooth_start = &mod_ref[1];
        let y_ref_end = mod_ref.last().unwrap();
        let mut arm_orders = Vec::new();
        for &arm in &ARMS {
            let mut ws = build_arm_workspace_for_order(probe_case, arm)?;
            let mut step_errs = Vec::new();
            let mut slopes = Vec::new();
            let mut ok_all = true;
            for &n_steps in steps_ladder {
                match ws.integrate_fixed_steps(&probe_case.ode_mf, smooth_span, y_smooth_start, n_steps) {
                    Ok(y_end) => {
                        let err = rel_l2_err(&y_end, y_ref_end);
                        if !err.is_finite() {
                            ok_all = false;
                        }
                        step_errs.push(err);
                    }
                    Err(_) => {
                        ok_all = false;
                        step_errs.push(f64::NAN);
                    }
                }
            }
            for w in step_errs.windows(2) {
                if w[0].is_finite() && w[1].is_finite() && w[0] > 1.0e-12 && w[1] > 1.0e-12 {
                    slopes.push((w[0] / w[1]).log2());
                } else {
                    slopes.push(f64::NAN);
                }
            }
            let valid_slopes: Vec<f64> = slopes.iter().copied().filter(|v| v.is_finite()).collect();
            let best_asymp_slope = valid_slopes.last().copied();
            arm_orders.push(json!({
                "arm": arm.name(),
                "ok": ok_all,
                "n_steps": steps_ladder,
                "end_rel_l2_errors": step_errs.iter().map(|&e| if e.is_finite() { json!(e) } else { Value::Null }).collect::<Vec<_>>(),
                "pairwise_orders": slopes.iter().map(|&p| if p.is_finite() { json!(p) } else { Value::Null }).collect::<Vec<_>>(),
                "asymptotic_order": best_asymp_slope.map(|v| json!(v)).unwrap_or(Value::Null),
            }));
        }
        order_results.push(json!({
            "case": probe_case.name,
            "order_kind": "classical_asymptotic_order_probe",
            "regime": probe_case.regime,
            "n": probe_case.n,
            "dual_reference_peak_rel_l2_diff": mod_dual_diff,
            "t_span_used": [smooth_span.0, smooth_span.1],
            "n_steps_ladder": steps_ladder,
            "arms": arm_orders,
        }));
    }

    // 2. Full tolerance-ladder check across all 11 cases x 3 rtol x 8 arms
    for (idx, case) in cases.iter().enumerate() {
        let sched = OutputSchedule::new(case.clock.clone())?;
        let ref_y = &references[idx];
        let mut tol_rows = Vec::new();

        for &rtol in &RTOL_LADDER {
            let opt = adaptive_config_for_rtol(rtol);
            let mut arm_rows = Vec::new();
            for &arm in &ARMS {
                let mut ws = build_arm_workspace(case, arm)?;
                // Warmup once so lazy buffers settle, then capture steady-state deterministic run
                let _ = ws.integrate_observed(arm, &case.ode_mf, case.t_span, &case.y0, &opt, &sched)?;
                let run = ws.integrate_observed(arm, &case.ode_mf, case.t_span, &case.y0, &opt, &sched)?;
                let (peak_err, end_err) = peak_and_end_rel_l2_err(&run.y, ref_y);
                let ok = run.success
                    && run.t.len() == case.clock.len()
                    && peak_err.is_finite()
                    && end_err.is_finite();
                let fallback_fraction = if run.accepted_steps > 0 {
                    (run.fallback_steps as f64) / (run.accepted_steps as f64)
                } else {
                    1.0
                };
                arm_rows.push(json!({
                    "arm": arm.name(),
                    "is_m30_shortlist": arm.is_m30_shortlist(),
                    "ok": ok,
                    "message": run.message,
                    "peak_rel_l2_err": if peak_err.is_finite() { json!(peak_err) } else { Value::Null },
                    "end_rel_l2_err": if end_err.is_finite() { json!(end_err) } else { Value::Null },
                    "attempts": run.attempts,
                    "accepted_steps": run.accepted_steps,
                    "rejected_steps": run.rejected_steps,
                    "explicit_jacobian_builds": run.counters.jacobian_builds,
                    "newton_iterations": run.counters.nonlinear_iterations,
                    "jvp_calls": run.counters.jvp_calls,
                    "rhs_calls": run.counters.rhs_calls,
                    "ft_calls": run.counters.ft_calls,
                    "preconditioner_apps": run.pc_apps,
                    "preconditioner_preps": run.pc_preps,
                    "poly_steps": run.poly_steps,
                    "projection_hits": run.projection_hits,
                    "restarts": run.restarts,
                    "linear_solve_failures": run.counters.linear_solve_failures,
                    "critical_depth_median": run.critical_depth_median,
                    "critical_depth_p95": run.critical_depth_p95,
                    "fallback_steps": run.fallback_steps,
                    "fallback_fraction": fallback_fraction,
                    "krylov_workspace_growth": run.krylov_workspace_growth,
                    "workspace_bytes": run.workspace_bytes,
                    "y_end_bits_head": run.y.last().and_then(|v| v.first()).map(|x| x.to_bits()),
                    "probe": run.probe.map(|p| json!({
                        "alpha_hat": p.alpha_hat,
                        "eta_pc": p.eta_pc,
                        "skew_ratio": p.skew_ratio,
                        "route": p.route,
                        "fallback_triggered": p.fallback_triggered,
                        "fallback_reason": p.fallback_reason,
                        "probe_rhs_calls": p.probe_rhs_calls,
                        "probe_jvp_calls": p.probe_jvp_calls,
                        "probe_pc_calls": p.probe_pc_calls,
                        "probe_pc_preps": p.probe_pc_preps,
                        "failed_fast_jvp_calls": p.failed_fast_jvp_calls,
                        "failed_fast_rhs_calls": p.failed_fast_rhs_calls,
                        "failed_fast_pc_calls": p.failed_fast_pc_calls,
                        "fallback_accepted_steps": p.fallback_accepted_steps,
                    })),
                }));
            }
            tol_rows.push(json!({
                "rtol": rtol,
                "atol": opt.atol,
                "arms": arm_rows,
            }));
        }

        // Also record LowDepthRow54S6D5 unpreconditioned diagnostic at rtol=1e-6
        let opt6 = adaptive_config_for_rtol(1.0e-6);
        let mut ldr_no_pc = build_low_depth_workspace(&case.ode_mf, &case.pc_diag, 0, false)?;
        let ldr_res = ldr_no_pc.integrate_observed(&case.ode_mf, case.t_span, &case.y0, &opt6, &sched)?;
        let (ldr_peak, ldr_end) = peak_and_end_rel_l2_err(&ldr_res.observed.y, ref_y);
        low_depth_no_pc_diag.push(json!({
            "case": case.name,
            "regime": case.regime,
            "n": case.n,
            "rtol": 1.0e-6,
            "ok": ldr_res.observed.success && ldr_peak.is_finite(),
            "peak_rel_l2_err": if ldr_peak.is_finite() { json!(ldr_peak) } else { Value::Null },
            "end_rel_l2_err": if ldr_end.is_finite() { json!(ldr_end) } else { Value::Null },
            "accepted_steps": ldr_res.accepted_steps,
            "rejected_steps": ldr_res.rejected_steps,
            "jvp_calls": ldr_res.observed.counters.jvp_calls,
            "rhs_calls": ldr_res.observed.counters.rhs_calls,
            "critical_depth": ldr_res.depth_stats.theoretical_critical_depth,
            "explicit_jacobian_builds": ldr_res.observed.counters.jacobian_builds,
            "newton_iterations": ldr_res.observed.counters.nonlinear_iterations,
        }));

        panel_results.push(json!({
            "case": case.name,
            "regime": case.regime,
            "n": case.n,
            "in_core_3x3_panel": case.in_core_3x3_panel,
            "extra_pc_work": case.extra_pc_work,
            "tolerances": tol_rows,
        }));
    }

    let report = json!({
        "schema": "vigilode.rc.dag_exec.m40_generic_g0_check.v1",
        "mode": "check_deterministic_accuracy_order_counters",
        "oq6_holdout_accessed": false,
        "arms": ARMS.iter().map(|a| a.name()).collect::<Vec<_>>(),
        "rtol_ladder": RTOL_LADDER,
        "references": ref_reports,
        "fixed_step_global_order": order_results,
        "panel_accuracy_and_work": panel_results,
        "low_depth_row_no_pc_diagnostic": low_depth_no_pc_diag,
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    if let Some(path) = out_path {
        fs::write(&path, format!("{text}\n"))
            .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
        eprintln!("Wrote M40 check JSON to {path}");
    } else {
        println!("{text}");
    }
    Ok(())
}

fn run_timing_cpu8_mode(
    cases: &[ProblemSpec],
    blocks: usize,
    out_path: Option<String>,
) -> CoreResult<()> {
    let cpus_allowed = read_cpus_allowed();
    let reps_per_block = 3usize;
    let warmups = 2usize;

    let mut timed_cases = Vec::new();
    for case in cases {
        let sched = OutputSchedule::new(case.clock.clone())?;
        let mut tol_timings = Vec::new();

        for &rtol in &RTOL_LADDER {
            let opt = adaptive_config_for_rtol(rtol);
            let mut workspaces: Vec<ArmWorkspace> = ARMS
                .iter()
                .map(|&arm| build_arm_workspace(case, arm))
                .collect::<CoreResult<Vec<_>>>()?;

            // Warmups outside timing window + capture deterministic output witnesses
            let mut witnesses: Vec<(bool, u64, usize, Vec<u64>, Option<&'static str>)> =
                Vec::with_capacity(ARMS.len());
            for (idx, ws) in workspaces.iter_mut().enumerate() {
                let mut last_run = None;
                for _ in 0..warmups {
                    last_run = Some(ws.integrate_observed(
                        ARMS[idx],
                        &case.ode_mf,
                        case.t_span,
                        &case.y0,
                        &opt,
                        &sched,
                    )?);
                }
                let run = last_run.unwrap();
                let bits: Vec<u64> = run.y.iter().flatten().map(|v| v.to_bits()).collect();
                let route = run.probe.map(|p| p.route);
                witnesses.push((
                    run.success,
                    run.counters.jvp_calls,
                    run.accepted_steps,
                    bits,
                    route,
                ));
            }

            let mut block_medians = vec![vec![0.0_f64; blocks]; ARMS.len()];
            let mut raw_blocks = Vec::with_capacity(blocks);
            let mut witness_mismatches = 0u64;
            let mut composite_route_flips = 0u64;

            for b in 0..blocks {
                let order = WILLIAMS_8[b % 8];
                let mut order_names = Vec::with_capacity(ARMS.len());
                for &arm_idx in &order {
                    let arm = ARMS[arm_idx];
                    order_names.push(arm.name());
                    let ws = &mut workspaces[arm_idx];
                    let mut rep_ns = [0.0_f64; 3];
                    for rep in 0..reps_per_block {
                        let t0 = Instant::now();
                        let run = ws.integrate_observed(
                            arm,
                            &case.ode_mf,
                            case.t_span,
                            &case.y0,
                            &opt,
                            &sched,
                        )?;
                        let elapsed = t0.elapsed().as_nanos() as f64;
                        black_box(&run.y);
                        // Witness parity check OUTSIDE timing window
                        let bits: Vec<u64> =
                            run.y.iter().flatten().map(|v| v.to_bits()).collect();
                        if bits != witnesses[arm_idx].3
                            || run.counters.jvp_calls != witnesses[arm_idx].1
                        {
                            if arm == CandidateArm::CompositePortfolioAbstention {
                                composite_route_flips += 1;
                            } else {
                                witness_mismatches += 1;
                            }
                        }
                        rep_ns[rep] = elapsed;
                    }
                    block_medians[arm_idx][b] = median_f64(&mut rep_ns);
                }

                let mut med_map = serde_json::Map::new();
                for (i, arm) in ARMS.iter().enumerate() {
                    med_map.insert(arm.name().to_string(), json!(block_medians[i][b]));
                }
                raw_blocks.push(json!({
                    "block": b,
                    "order": order_names,
                    "medians_ns": med_map,
                }));
            }

            let mut arm_summary = serde_json::Map::new();
            for (i, arm) in ARMS.iter().enumerate() {
                let mut med_vec = block_medians[i].clone();
                let med_ns = median_f64(&mut med_vec);
                let mut speedups: Vec<f64> = (0..blocks)
                    .map(|b| block_medians[0][b] / block_medians[i][b])
                    .collect();
                let worst_speedup = speedups.iter().copied().fold(f64::INFINITY, f64::min);
                let best_speedup = speedups.iter().copied().fold(0.0_f64, f64::max);
                let med_speedup = median_f64(&mut speedups);
                arm_summary.insert(
                    arm.name().to_string(),
                    json!({
                        "median_ns": med_ns,
                        "ok": witnesses[i].0,
                        "jvp_calls": witnesses[i].1,
                        "accepted_steps": witnesses[i].2,
                        "composite_route": witnesses[i].4,
                        "raw_tol_median_speedup_vs_protected": med_speedup,
                        "raw_tol_worst_block_speedup_vs_protected": worst_speedup,
                        "raw_tol_best_block_speedup_vs_protected": best_speedup,
                        "block_medians_ns": block_medians[i],
                    }),
                );
            }

            eprintln!(
                "[cpu8] {:<24} rtol={:.0e} prot={:.0}us frg_p1={:.0}us ldr={:.0}us comp={:.0}us mismatches={} flips={}",
                case.name,
                rtol,
                median_f64(&mut block_medians[0].clone()) / 1e3,
                median_f64(&mut block_medians[3].clone()) / 1e3,
                median_f64(&mut block_medians[4].clone()) / 1e3,
                median_f64(&mut block_medians[6].clone()) / 1e3,
                witness_mismatches,
                composite_route_flips,
            );

            tol_timings.push(json!({
                "rtol": rtol,
                "atol": opt.atol,
                "witness_mismatches": witness_mismatches,
                "composite_route_flips": composite_route_flips,
                "arms": arm_summary,
                "blocks": raw_blocks,
            }));
        }

        timed_cases.push(json!({
            "case": case.name,
            "regime": case.regime,
            "n": case.n,
            "in_core_3x3_panel": case.in_core_3x3_panel,
            "extra_pc_work": case.extra_pc_work,
            "tolerances": tol_timings,
        }));
    }

    let report = json!({
        "schema": "vigilode.rc.dag_exec.m40_cpu8_timing.v1",
        "mode": "timing_cpu8_williams_serial_uninstrumented",
        "oq6_holdout_accessed": false,
        "cpus_allowed_list": cpus_allowed,
        "williams_design": "8-arm exact balanced Williams Latin square",
        "williams_blocks": blocks,
        "reps_per_block": reps_per_block,
        "warmups": warmups,
        "arms": ARMS.iter().map(|a| a.name()).collect::<Vec<_>>(),
        "rtol_ladder": RTOL_LADDER,
        "timing_authority": "diagnostic_only",
        "timing_authority_note": "Un-instrumented serial CPU-8 Williams-rotated development rehearsal; timing_authority_registry remains HOLD (L-0007/L-0010/L-0025).",
        "cases": timed_cases,
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    let dest = out_path.unwrap_or_else(|| {
        "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M40/m40_cpu8_timing.json"
            .to_string()
    });
    fs::write(&dest, format!("{text}\n"))
        .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
    eprintln!(
        "Wrote M40 serial CPU-8 timing JSON to {dest} (cpus_allowed_list={cpus_allowed}, blocks={blocks})"
    );
    Ok(())
}

fn main() -> CoreResult<()> {
    let args: Vec<String> = std::env::args().collect();
    let mode_check = args.iter().any(|a| a == "--check");
    let mode_timing = args.iter().any(|a| a == "--timing-cpu8");
    if !mode_check && !mode_timing {
        eprintln!(
            "Usage: m40_generic_g0 (--check | --timing-cpu8) [--blocks N] [--out PATH]"
        );
        std::process::exit(2);
    }
    let blocks: usize = args
        .windows(2)
        .find(|w| w[0] == "--blocks")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(8);
    let out_path: Option<String> = args
        .windows(2)
        .find(|w| w[0] == "--out")
        .map(|w| w[1].clone());

    let cases = build_panel()?;
    if mode_check {
        run_check_mode(&cases, out_path)?;
    } else {
        run_timing_cpu8_mode(&cases, blocks, out_path)?;
    }
    Ok(())
}
