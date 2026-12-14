//! Opt-in single-tree generic matrix-free composite portfolio (DAG node `J00`).
//!
//! Exposes the development candidates shortlisted by `M40` inside the same
//! source tree as the safe-mass `H30` solver without modifying production
//! defaults (`crates/vigilode/src/solve.rs`) or any Epoch v3 pinned files:
//!
//! - [`CompositePortfolioCandidate::FrgProjectionOnlyPoly1`]: `FrgCurrentW`
//!   (`projection_dim = 16`, `poly_degree = 1`, `exact_exit = true`, `restart = 16`).
//! - [`CompositePortfolioCandidate::G3CompositeProj8Poly1`]: `G3CurrentW`
//!   (`projection_dim = 8`, `poly_degree = 1`, `exact_exit = false`, `restart = 16`).
//! - [`CompositePortfolioCandidate::CompositePortfolioAbstention`]: live-probed
//!   composite portfolio combining 4-step Arnoldi nonnormality detection,
//!   contraction-benefit preconditioner abstention, and full-cost transactional
//!   fallback to `protected_jf_rodas5p`.
//!
//! All candidates are strictly opt-in development consumers (`original_G0_achieved = false`,
//! `0.3.0-exp.2 HOLD`).

use std::hint::black_box;
use std::time::Instant;

use rodas5p_core::{
    CoreError, CoreResult, InitialGuess, LinearMethod, PreconditionerKind, WorkCounters,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, G3CurrentWConfig, MfStageSolvePolicy, OdeProblem,
    OutputSchedule, PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions,
    StagePreconditioner,
};
use rodas5p_krylov::ResidualAccounting;
use serde::Serialize;

/// Opt-in matrix-free RODAS5P candidate family available in the integrated `J00` tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CompositePortfolioCandidate {
    /// Protected Jacobian-free RODAS5P comparator (`Shipped` policy, `restart = 40`, no PC).
    ProtectedJfRodas5p,
    /// `FrgCurrentW` projection-only (`projection_dim = 16`, `poly_degree = 1`, `exact_exit = true`).
    FrgProjectionOnlyPoly1,
    /// Zero-preconditioner ablation of [`Self::FrgProjectionOnlyPoly1`].
    FrgProjectionOnlyPoly1NoPc,
    /// `G3CurrentW` composite (`projection_dim = 8`, `poly_degree = 1`, `exact_exit = false`).
    G3CompositeProj8Poly1,
    /// Live-probed composite portfolio with contraction-benefit PC abstention and
    /// transactional fallback to [`Self::ProtectedJfRodas5p`].
    CompositePortfolioAbstention,
}

impl CompositePortfolioCandidate {
    /// Stable canonical identifier for evidence receipts and telemetry.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProtectedJfRodas5p => "protected_jf_rodas5p",
            Self::FrgProjectionOnlyPoly1 => "frg_current_w_projection_only_poly1",
            Self::FrgProjectionOnlyPoly1NoPc => "frg_current_w_projection_only_poly1_no_pc",
            Self::G3CompositeProj8Poly1 => "g3_composite_proj8_poly1",
            Self::CompositePortfolioAbstention => "composite_portfolio_abstention",
        }
    }
}

/// Configuration for [`CompositePortfolioWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompositePortfolioConfig {
    /// Relative GMRES tolerance forwarded to matrix-free workspaces.
    pub linear_rtol: f64,
    /// Absolute GMRES tolerance forwarded to matrix-free workspaces.
    pub linear_atol: f64,
    /// Maximum GMRES iterations per stage solve.
    pub maxiter: usize,
    /// Krylov restart cap for fast-lane FRG/G3 candidates.
    pub restart_cap: usize,
    /// Skew/nonnormality cutoff `||H - H^T||_F / ||H||_F` above which diagonal PC is abstained.
    pub abstention_skew_threshold: f64,
    /// Shifted-operator contraction cutoff `eta_pc` above which PC is considered non-contractive.
    pub abstention_contraction_threshold: f64,
    /// Safety factor mapping `1 / max(eta_pc, 0.05)` contraction benefit into the allowable
    /// `1 + alpha_hat` cost ratio (replaces M40's static `0.85` cutoff that over-abstained on
    /// ultra-stiff expensive-PC systems).
    pub contraction_benefit_margin: f64,
    /// Optional fixed cost ratio `alpha_hat = t_pc / t_jvp` override for deterministic replay
    /// tests; `None` measures live wall-clock ratio during the 4-step probe.
    pub deterministic_probe_alpha_hat: Option<f64>,
}

impl Default for CompositePortfolioConfig {
    fn default() -> Self {
        let def = RoutingOptions::default().matrix_free;
        Self {
            linear_rtol: def.rtol,
            linear_atol: def.atol,
            maxiter: 240,
            restart_cap: 16,
            abstention_skew_threshold: 0.45,
            abstention_contraction_threshold: 0.85,
            contraction_benefit_margin: 0.65,
            deterministic_probe_alpha_hat: None,
        }
    }
}

/// Telemetry and full-cost accounting receipt from a [`CompositePortfolioWorkspace`] solve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PortfolioProbeReceipt {
    /// Requested candidate identifier.
    pub candidate: &'static str,
    /// Concrete route chosen for the solve.
    pub selected_route: &'static str,
    /// Measured (or overridden) PC-to-JVP cost ratio `alpha_hat = t_pc / t_jvp`.
    pub alpha_hat: f64,
    /// Shifted-operator PC contraction residual `||(I - h gamma J)(shift P v0) - v0||_2`.
    pub eta_pc: f64,
    /// 4-step Arnoldi skew ratio `||H_4 - H_4^T||_F / (||H_4||_F + 1e-30)`.
    pub skew_ratio: f64,
    /// Estimated Krylov contraction benefit `1 / max(eta_pc, 0.05)`.
    pub pc_contraction_benefit: f64,
    /// Whether the live probe abstained from applying the preconditioner.
    pub pc_abstained: bool,
    /// Whether transactional fallback to `protected_jf_rodas5p` executed.
    pub fallback_triggered: bool,
    /// Typed fallback reason (`"none"` if no fallback occurred).
    pub fallback_reason: &'static str,
    /// RHS evaluations charged to the live probe.
    pub probe_rhs_calls: u64,
    /// JVP evaluations charged to the live probe.
    pub probe_jvp_calls: u64,
    /// Preconditioner applications charged to the live probe.
    pub probe_pc_calls: u64,
    /// Preconditioner preparations charged to the live probe.
    pub probe_pc_preps: u64,
    /// JVP calls consumed by a failed fast lane before transactional rollback.
    pub failed_fast_jvp_calls: u64,
    /// RHS calls consumed by a failed fast lane before transactional rollback.
    pub failed_fast_rhs_calls: u64,
    /// Preconditioner applications consumed by a failed fast lane before rollback.
    pub failed_fast_pc_calls: u64,
    /// Accepted steps completed by the protected fallback lane.
    pub fallback_accepted_steps: usize,
}

impl PortfolioProbeReceipt {
    fn direct(candidate: CompositePortfolioCandidate, route: &'static str) -> Self {
        Self {
            candidate: candidate.as_str(),
            selected_route: route,
            alpha_hat: 0.0,
            eta_pc: 0.0,
            skew_ratio: 0.0,
            pc_contraction_benefit: 0.0,
            pc_abstained: false,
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

/// Result of an observed opt-in composite portfolio integration with full work accounting.
#[derive(Clone, Debug)]
pub struct CompositePortfolioRun {
    /// Observed output times.
    pub t: Vec<f64>,
    /// Observed state vectors at [`Self::t`].
    pub y: Vec<Vec<f64>>,
    /// Whether the target endpoint was reached cleanly.
    pub success: bool,
    /// Driver status message.
    pub message: String,
    /// Complete work counters including 100% of probe, abstention, and fallback work.
    pub counters: WorkCounters,
    /// Total step attempts across primary and fallback lanes.
    pub attempts: usize,
    /// Accepted steps of the committed solution.
    pub accepted_steps: usize,
    /// Rejected steps across primary and fallback lanes.
    pub rejected_steps: usize,
    /// Total preconditioner preparations (probe + solve).
    pub pc_preps: u64,
    /// Total preconditioner applications (probe + solve).
    pub pc_apps: u64,
    /// Polynomial-acceleration steps taken inside Current-W Krylov.
    pub poly_steps: u64,
    /// Current-W projection exact exits + warm starts.
    pub projection_hits: u64,
    /// Krylov restart cycles beyond completed solves.
    pub restarts: u64,
    /// Median critical-path stage depth (8 for RODAS5P-family routes).
    pub critical_depth_median: usize,
    /// Number of accepted steps served by the protected fallback lane.
    pub fallback_steps: usize,
    /// Probe, abstention, and fallback telemetry receipt.
    pub receipt: PortfolioProbeReceipt,
}

/// Zero-allocation frozen diagonal shifted preconditioner `x_i <- x_i / (shift - theta * d_i)`.
#[derive(Clone, Debug)]
pub struct DiagonalShiftPreconditioner {
    j_diag: Vec<f64>,
    inv_buf: Vec<f64>,
    theta: f64,
}

impl DiagonalShiftPreconditioner {
    /// Construct a frozen diagonal shifted preconditioner using weight `theta` (e.g. `0.75`).
    pub fn new(j_diag: Vec<f64>, theta: f64) -> CoreResult<Self> {
        if j_diag.is_empty() || !theta.is_finite() || !j_diag.iter().all(|v| v.is_finite()) {
            return Err(CoreError::InvalidInput(
                "diagonal shift preconditioner requires non-empty finite diagonal and weight"
                    .into(),
            ));
        }
        let n = j_diag.len();
        Ok(Self {
            j_diag,
            inv_buf: vec![1.0; n],
            theta,
        })
    }
}

impl StagePreconditioner for DiagonalShiftPreconditioner {
    fn dimension(&self) -> usize {
        self.j_diag.len()
    }

    fn id(&self) -> &'static str {
        "j00-diagonal-shift-preconditioner"
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite() || shift == 0.0 {
            return Err(CoreError::NonFinite(
                "diagonal shift preconditioner received non-finite or zero shift".into(),
            ));
        }
        for (dst, &d) in self.inv_buf.iter_mut().zip(&self.j_diag) {
            let denom = shift - self.theta * d;
            *dst = if denom.abs() > 1.0e-12 {
                1.0 / denom
            } else {
                1.0 / shift
            };
        }
        Ok(())
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.inv_buf.len() {
            return Err(CoreError::Dimension(
                "diagonal shift preconditioner dimension mismatch".into(),
            ));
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

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn l2_norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

fn build_sub_workspace(
    ode: &OdeProblem,
    arm: CompositePortfolioCandidate,
    pc: Option<Box<dyn StagePreconditioner>>,
    cfg: &CompositePortfolioConfig,
) -> CoreResult<Rodas5pMfFastWorkspace> {
    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;
    lin.rtol = cfg.linear_rtol;
    lin.atol = cfg.linear_atol;
    lin.maxiter = cfg.maxiter;
    lin.restart = match arm {
        CompositePortfolioCandidate::ProtectedJfRodas5p => 40,
        _ => cfg.restart_cap,
    };

    let mut w = Rodas5pMfFastWorkspace::new(ode, &lin)?;
    w.set_gmres_into(true);

    let frg_poly1_cfg = FrgCurrentWConfig {
        projection_dim: 16,
        min_projection_cosine: 0.1,
        max_basis_amplification: 1000.0,
        transpose_adaptive_tol: false,
        stage_safety: 0.001,
        poly_degree: 1,
        contraction_gate: 0.5,
    };

    match arm {
        CompositePortfolioCandidate::ProtectedJfRodas5p => {
            w.set_stage_solve_policy(MfStageSolvePolicy::Shipped)?;
        }
        CompositePortfolioCandidate::FrgProjectionOnlyPoly1 => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            if let Some(p) = pc {
                w.set_stage_preconditioner(Some(p))?;
                w.set_physical_krylov(Some(PhysicalKrylovConfig {
                    exact_exit: true,
                    restart_cap: Some(cfg.restart_cap),
                }))?;
            }
            w.set_frg_current_w(Some(frg_poly1_cfg))?;
        }
        CompositePortfolioCandidate::FrgProjectionOnlyPoly1NoPc => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_frg_current_w(Some(frg_poly1_cfg))?;
        }
        CompositePortfolioCandidate::G3CompositeProj8Poly1 => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            if let Some(p) = pc {
                w.set_stage_preconditioner(Some(p))?;
                w.set_physical_krylov(Some(PhysicalKrylovConfig {
                    exact_exit: false,
                    restart_cap: Some(cfg.restart_cap),
                }))?;
            }
            w.set_g3_current_w(Some(G3CurrentWConfig {
                projection_dim: 8,
                min_projection_cosine: 0.25,
                poly_degree: 1,
                contraction_gate: 0.5,
            }))?;
        }
        CompositePortfolioCandidate::CompositePortfolioAbstention => {
            unreachable!("CompositePortfolioAbstention composes sub-workspaces explicitly");
        }
    }

    w.preallocate_krylov_basis();
    Ok(w)
}

/// Failure-safe reusable workspace for opt-in `J00` generic matrix-free portfolio integration.
pub struct CompositePortfolioWorkspace {
    n: usize,
    candidate: CompositePortfolioCandidate,
    config: CompositePortfolioConfig,
    primary_pc: Option<Rodas5pMfFastWorkspace>,
    primary_no_pc: Option<Rodas5pMfFastWorkspace>,
    protected_ws: Rodas5pMfFastWorkspace,
    probe_pc: Option<Box<dyn StagePreconditioner>>,
    buf_f0: Vec<f64>,
    arnoldi_v: Vec<Vec<f64>>,
    buf_w: Vec<f64>,
    buf_z: Vec<f64>,
    buf_jz: Vec<f64>,
    last_receipt: Option<PortfolioProbeReceipt>,
}

impl CompositePortfolioWorkspace {
    /// Allocate a reusable opt-in workspace for `candidate` over `ode`.
    pub fn new(
        ode: &OdeProblem,
        candidate: CompositePortfolioCandidate,
        preconditioner: Option<Box<dyn StagePreconditioner>>,
        config: CompositePortfolioConfig,
    ) -> CoreResult<Self> {
        let n = ode.dimension;
        if n == 0 {
            return Err(CoreError::InvalidInput(
                "composite portfolio requires positive problem dimension".into(),
            ));
        }
        if let Some(ref pc) = preconditioner
            && pc.dimension() != n
        {
            return Err(CoreError::Dimension(format!(
                "preconditioner dimension {} does not match problem dimension {n}",
                pc.dimension()
            )));
        }

        let protected_ws = build_sub_workspace(
            ode,
            CompositePortfolioCandidate::ProtectedJfRodas5p,
            None,
            &config,
        )?;

        let (primary_pc, primary_no_pc, probe_pc) = match candidate {
            CompositePortfolioCandidate::ProtectedJfRodas5p => (None, None, None),
            CompositePortfolioCandidate::FrgProjectionOnlyPoly1NoPc => (
                None,
                Some(build_sub_workspace(
                    ode,
                    CompositePortfolioCandidate::FrgProjectionOnlyPoly1NoPc,
                    None,
                    &config,
                )?),
                None,
            ),
            CompositePortfolioCandidate::FrgProjectionOnlyPoly1
            | CompositePortfolioCandidate::G3CompositeProj8Poly1 => {
                let pc_for_primary = preconditioner.as_ref().map(|p| p.fork());
                (
                    Some(build_sub_workspace(
                        ode,
                        candidate,
                        pc_for_primary,
                        &config,
                    )?),
                    None,
                    None,
                )
            }
            CompositePortfolioCandidate::CompositePortfolioAbstention => {
                let pc_for_primary = preconditioner.as_ref().map(|p| p.fork());
                let pc_for_probe = preconditioner;
                (
                    pc_for_primary
                        .map(|p| {
                            build_sub_workspace(
                                ode,
                                CompositePortfolioCandidate::FrgProjectionOnlyPoly1,
                                Some(p),
                                &config,
                            )
                        })
                        .transpose()?,
                    Some(build_sub_workspace(
                        ode,
                        CompositePortfolioCandidate::FrgProjectionOnlyPoly1NoPc,
                        None,
                        &config,
                    )?),
                    pc_for_probe,
                )
            }
        };

        Ok(Self {
            n,
            candidate,
            config,
            primary_pc,
            primary_no_pc,
            protected_ws,
            probe_pc,
            buf_f0: vec![0.0; n],
            arnoldi_v: (0..5).map(|_| vec![0.0; n]).collect(),
            buf_w: vec![0.0; n],
            buf_z: vec![0.0; n],
            buf_jz: vec![0.0; n],
            last_receipt: None,
        })
    }

    /// Clear transient probe buffers and last receipt (ensuring failure-safe reuse).
    pub fn reset(&mut self) {
        self.buf_f0.fill(0.0);
        for v in &mut self.arnoldi_v {
            v.fill(0.0);
        }
        self.buf_w.fill(0.0);
        self.buf_z.fill(0.0);
        self.buf_jz.fill(0.0);
        self.last_receipt = None;
    }

    /// Most recent probe/routing receipt recorded by [`Self::integrate_observed`].
    pub fn last_receipt(&self) -> Option<&PortfolioProbeReceipt> {
        self.last_receipt.as_ref()
    }

    fn run_live_probe(
        &mut self,
        ode: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        initial_step: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<PortfolioProbeReceipt> {
        let Some(probe_pc) = self.probe_pc.as_mut() else {
            return Ok(PortfolioProbeReceipt {
                candidate: self.candidate.as_str(),
                selected_route: "no_pc_declared_frg_poly1_no_pc",
                alpha_hat: 0.0,
                eta_pc: 1.0,
                skew_ratio: 0.0,
                pc_contraction_benefit: 1.0,
                pc_abstained: true,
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
            });
        };

        let n = self.n;
        let t0 = t_span.0;
        let span = (t_span.1 - t_span.0).abs().max(initial_step);
        let h_probe = (0.02 * span).max(initial_step);
        let gamma = 0.25_f64;
        let hg = h_probe * gamma;
        let shift = 1.0 / hg;

        ode.eval_rhs_into(t0, y0, &mut self.buf_f0, counters)?;
        let norm_f0 = l2_norm(&self.buf_f0);
        if norm_f0 < 1.0e-15 || !norm_f0.is_finite() {
            let inv = 1.0 / (n as f64).sqrt();
            self.arnoldi_v[0].fill(inv);
        } else {
            let inv = 1.0 / norm_f0;
            for (dst, &src) in self.arnoldi_v[0].iter_mut().zip(&self.buf_f0) {
                *dst = src * inv;
            }
        }

        let jvp = ode
            .jvp_callback()
            .ok_or_else(|| CoreError::InvalidInput("composite portfolio requires JVP".into()))?;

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
            for (j, h_row) in h_mat.iter_mut().enumerate().take(k + 1) {
                let hij = dot(&self.arnoldi_v[j], &self.buf_w);
                h_row[k] = hij;
                let vj = &self.arnoldi_v[j];
                for (wi, &vji) in self.buf_w.iter_mut().zip(vj) {
                    *wi -= hij * vji;
                }
            }
            let h_next = l2_norm(&self.buf_w);
            if k + 1 < m_arn {
                h_mat[k + 1][k] = h_next;
                if h_next > 1.0e-14 && h_next.is_finite() {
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

        let mut h_frob_sq = 0.0_f64;
        let mut skew_sq = 0.0_f64;
        for (i, row) in h_mat.iter().enumerate().take(m_arn) {
            for (j, &hij) in row.iter().enumerate().take(m_arn) {
                h_frob_sq += hij * hij;
                let diff = hij - h_mat[j][i];
                skew_sq += diff * diff;
            }
        }
        let skew_ratio = (skew_sq / (h_frob_sq + 1.0e-30)).sqrt();

        probe_pc.prepare(shift)?;
        let mut probe_pc_calls = 0u64;
        let mut t_pc_ns_sum = 0u128;
        for k in 0..m_arn {
            self.buf_z.copy_from_slice(&self.arnoldi_v[k]);
            let t_s = Instant::now();
            probe_pc.apply(&mut self.buf_z)?;
            t_pc_ns_sum += t_s.elapsed().as_nanos();
            black_box(&self.buf_z);
            probe_pc_calls += 1;
            counters.preconditioner_apps += 1;
        }
        let alpha_hat = self
            .config
            .deterministic_probe_alpha_hat
            .unwrap_or_else(|| (t_pc_ns_sum as f64).max(1.0) / t_jvp_ns);

        // Shifted-operator contraction check: eta_pc = ||(I - h*gamma*J)(shift * P v0) - v0||_2
        self.buf_z.copy_from_slice(&self.arnoldi_v[0]);
        probe_pc.apply(&mut self.buf_z)?;
        probe_pc_calls += 1;
        counters.preconditioner_apps += 1;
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
        let pc_contraction_benefit = if eta_pc.is_finite() {
            1.0 / eta_pc.max(0.05)
        } else {
            0.0
        };

        // Contraction-benefit PC abstention (J00 refinement over M40's static 0.85 cutoff):
        // abstain when PC is non-contractive, problem is strongly skew/nonnormal, OR
        // measured per-iteration cost multiplier `(1 + alpha_hat)` exceeds the estimated
        // Krylov contraction benefit `margin * (1 / max(eta_pc, 0.05))`.
        let max_beneficial_cost_ratio =
            (self.config.contraction_benefit_margin * pc_contraction_benefit).max(1.0);
        let (selected_route, pc_abstained) = if !eta_pc.is_finite()
            || eta_pc >= self.config.abstention_contraction_threshold
        {
            ("abstain_pc_noncontractive_to_frg_poly1_no_pc", true)
        } else if !skew_ratio.is_finite() || skew_ratio >= self.config.abstention_skew_threshold {
            ("abstain_pc_nonnormal_to_frg_poly1_no_pc", true)
        } else if 1.0 + alpha_hat > max_beneficial_cost_ratio {
            ("abstain_pc_cost_exceeds_contraction_benefit", true)
        } else {
            ("contraction_beneficial_pc_frg_poly1_pc", false)
        };

        Ok(PortfolioProbeReceipt {
            candidate: self.candidate.as_str(),
            selected_route,
            alpha_hat,
            eta_pc,
            skew_ratio,
            pc_contraction_benefit,
            pc_abstained,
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

    /// Execute one observed integration using this workspace's configured opt-in candidate.
    ///
    /// Resets transient probe scratch on entry so a prior failed call never contaminates
    /// subsequent integrations.
    pub fn integrate_observed(
        &mut self,
        ode: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        schedule: &OutputSchedule,
    ) -> CoreResult<CompositePortfolioRun> {
        self.reset();
        if ode.dimension != self.n || y0.len() != self.n {
            return Err(CoreError::Dimension(
                "composite portfolio dimension mismatch".into(),
            ));
        }
        if !(t_span.0.is_finite() && t_span.1.is_finite() && y0.iter().all(|v| v.is_finite())) {
            return Err(CoreError::NonFinite(
                "composite portfolio requires finite t_span and y0".into(),
            ));
        }

        if self.candidate == CompositePortfolioCandidate::ProtectedJfRodas5p {
            let res = self
                .protected_ws
                .integrate_observed(ode, t_span, y0, adaptive, schedule)?;
            let pol = self.protected_ws.stage_solve_policy_statistics();
            let restarts = pol.cycles.saturating_sub(pol.completed_solves);
            let receipt = PortfolioProbeReceipt::direct(self.candidate, "protected_jf_rodas5p");
            self.last_receipt = Some(receipt);
            return Ok(CompositePortfolioRun {
                t: res.observed.t,
                y: res.observed.y,
                success: res.observed.success,
                message: res.observed.message,
                counters: res.observed.counters,
                attempts: res.attempts,
                accepted_steps: res.accepted_steps,
                rejected_steps: res.rejected_steps,
                pc_preps: 0,
                pc_apps: 0,
                poly_steps: 0,
                projection_hits: 0,
                restarts,
                critical_depth_median: 8,
                fallback_steps: 0,
                receipt,
            });
        }

        let mut probe_counters = WorkCounters::default();
        let mut receipt =
            if self.candidate == CompositePortfolioCandidate::CompositePortfolioAbstention {
                self.run_live_probe(ode, t_span, y0, adaptive.initial_step, &mut probe_counters)?
            } else {
                PortfolioProbeReceipt::direct(self.candidate, self.candidate.as_str())
            };

        let use_no_pc = matches!(
            self.candidate,
            CompositePortfolioCandidate::FrgProjectionOnlyPoly1NoPc
        ) || receipt.pc_abstained
            || self.primary_pc.is_none();

        let fast_ws = if use_no_pc {
            self.primary_no_pc
                .as_mut()
                .expect("no-pc workspace configured")
        } else {
            self.primary_pc
                .as_mut()
                .expect("preconditioned workspace configured")
        };

        let fast_outcome = fast_ws.integrate_observed(ode, t_span, y0, adaptive, schedule);
        let (fast_ok, fast_res_opt, fast_err_opt) = match fast_outcome {
            Ok(res) => {
                let all_finite = res
                    .observed
                    .y
                    .iter()
                    .all(|row| row.iter().all(|v| v.is_finite()));
                let clean = res.observed.success
                    && all_finite
                    && res.observed.counters.linear_solve_failures == 0;
                (clean, Some((res, all_finite)), None)
            }
            Err(err) => (false, None, Some(err)),
        };

        let fast_g3 = fast_ws.g3_current_w_statistics();
        let fast_pc = fast_ws.stage_preconditioner_work();
        let fast_pol = fast_ws.stage_solve_policy_statistics();
        let fast_restarts = fast_pol.cycles.saturating_sub(fast_pol.completed_solves);

        if fast_ok || self.candidate != CompositePortfolioCandidate::CompositePortfolioAbstention {
            if let Some(err) = fast_err_opt {
                return Err(err);
            }
            let (fast_res, _) = fast_res_opt.expect("fast result present");
            let mut total_counters = probe_counters;
            total_counters.accumulate(fast_res.observed.counters);
            self.last_receipt = Some(receipt);
            return Ok(CompositePortfolioRun {
                t: fast_res.observed.t,
                y: fast_res.observed.y,
                success: fast_res.observed.success,
                message: fast_res.observed.message,
                counters: total_counters,
                attempts: fast_res.attempts,
                accepted_steps: fast_res.accepted_steps,
                rejected_steps: fast_res.rejected_steps,
                pc_preps: receipt.probe_pc_preps + fast_pc.preparations,
                pc_apps: receipt.probe_pc_calls + fast_pc.applications,
                poly_steps: fast_g3.poly_steps,
                projection_hits: fast_g3.projection_exact_exits + fast_g3.projection_warm_starts,
                restarts: fast_restarts,
                critical_depth_median: 8,
                fallback_steps: 0,
                receipt,
            });
        }

        // Transactional rollback & full-cost fallback to protected_jf_rodas5p
        receipt.fallback_triggered = true;
        let (fast_counters, fast_attempts, fast_rejected) = match fast_res_opt {
            Some((res, all_finite)) => {
                receipt.fallback_reason = if !res.observed.success {
                    "fast_lane_incomplete"
                } else if !all_finite {
                    "fast_lane_nonfinite"
                } else {
                    "fast_lane_linear_solve_failure"
                };
                receipt.failed_fast_jvp_calls = res.observed.counters.jvp_calls;
                receipt.failed_fast_rhs_calls = res.observed.counters.rhs_calls;
                receipt.failed_fast_pc_calls = fast_pc.applications;
                (res.observed.counters, res.attempts, res.rejected_steps)
            }
            None => {
                receipt.fallback_reason = "fast_lane_driver_error";
                receipt.failed_fast_pc_calls = fast_pc.applications;
                (WorkCounters::default(), 0, 0)
            }
        };

        let fb_res = self
            .protected_ws
            .integrate_observed(ode, t_span, y0, adaptive, schedule)?;
        let fb_pol = self.protected_ws.stage_solve_policy_statistics();
        let fb_restarts = fb_pol.cycles.saturating_sub(fb_pol.completed_solves);

        receipt.fallback_accepted_steps = fb_res.accepted_steps;
        let mut total_counters = probe_counters;
        total_counters.accumulate(fast_counters);
        total_counters.accumulate(fb_res.observed.counters);
        total_counters.fallback_steps = total_counters
            .fallback_steps
            .saturating_add(fb_res.accepted_steps as u64);

        self.last_receipt = Some(receipt);
        Ok(CompositePortfolioRun {
            t: fb_res.observed.t,
            y: fb_res.observed.y,
            success: fb_res.observed.success,
            message: fb_res.observed.message,
            counters: total_counters,
            attempts: fast_attempts + fb_res.attempts,
            accepted_steps: fb_res.accepted_steps,
            rejected_steps: fast_rejected + fb_res.rejected_steps,
            pc_preps: receipt.probe_pc_preps + fast_pc.preparations,
            pc_apps: receipt.probe_pc_calls + fast_pc.applications,
            poly_steps: fast_g3.poly_steps,
            projection_hits: fast_g3.projection_exact_exits + fast_g3.projection_warm_starts,
            restarts: fast_restarts + fb_restarts,
            critical_depth_median: 8,
            fallback_steps: fb_res.accepted_steps,
            receipt,
        })
    }
}
