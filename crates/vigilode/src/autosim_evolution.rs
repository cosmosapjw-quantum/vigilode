#![allow(missing_docs)]
//! Strictly opt-in research solvers, unified stage algebra, and zero-allocation
//! numerical optimizations developed under `VIGILODE-AUTOSIM-EVOLUTION-v1.0`.
//!
//! Governance invariants:
//! - Strictly opt-in (`crates/vigilode/src/solve.rs`, all 120 Epoch v3 pinned files,
//!   and all 6 frozen `r=1` MOL files remain untouched with `0` diff).
//! - Official release remains `0.3.0-exp.2 HOLD`, `OQ-6` remains `LOCKED`,
//!   `original_G0_achieved = false`, `production_default_changed = false`.
//! - Every candidate explicitly separates exact mathematical properties,
//!   numerical validation, and development-only `diagnostic_only` timings.
//!
//! Implemented families:
//! - **F01 (`G3FrgHybridCurrentW`)**: Conditioned physical-basis hybrid bridging
//!   `G3CurrentW` and `FrgCurrentW` with full ablation toggles.
//! - **F02 (`Kutta38RosW43L`)**: Exact-rational 4-stage L-stable W-method (`gamma = 1/2`,
//!   all `Gamma_ij`, `d_i`, `b_i`, `bhat_i` exact dyadic rationals) that reduces
//!   identically to classical 4th-order Kutta 3/8 RK4 at `J = 0`, holds exact order 3
//!   for any arbitrary linear operator `W`, and has exact proved A+L stability
//!   (`R(inf) = 0`, `|Q(iy)|^2 - |P(iy)|^2 = y^4/24 + 5 y^6/144 + y^8/256 >= 0`).
//! - **F03 (`RosImex43LStableSA`)**: Partitioned linearly-implicit Rosenbrock–IMEX
//!   with `W = M - h gamma J_I` satisfying all 2-colored noncommuting order-3 trees
//!   plus optional stiffly-accurate DAE constraint projection, paired with deliberate
//!   negative control `ScalarSplitBrokenImex`.
//! - **F04 (`UnifiedRdiStageEngine`)**: General stage-increment algebra embedding
//!   DOPRI5, ROW / Rosenbrock-W, and Rosenbrock–IMEX as exact specializations.
//! - **F05 (`StructuredDeterministicPortfolioV3`)**: Wall-clock-free (`0` timer reads,
//!   `0` route flips) deterministic structural + spectral portfolio selector with
//!   transactional fallback to `protected_jf_rodas5p`.
//! - **F06 (`PreallocatedBandDenseWorkspace`, `SupportAwareMassWorkspace`)**:
//!   Zero-steady-allocation band-to-dense scratch workspace (`O(n * bw)` clear,
//!   bitwise identical to `band_as_dense`) and safety-preserving `H30` Mass wrapper.
//! - **F07 (`OptInR2SpatiotemporalRunner`)**: Opt-in `mol::v2_r2` (`CartesianSbp4`,
//!   `ReactionSbp4`, `SphereFv4`) coupled with `ProtectedJfRodas5p`, `G3CompositeProj8Poly1`,
//!   `F01 G3FrgHybridCurrentW`, and `F03 RosImex43LStableSA`, preserving frozen `r=1`.

use std::sync::Arc;

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, InitialGuess, LinearMethod, PreconditionerKind,
    WorkCounters,
};
use rodas5p_integrators::mol::v2_r2::{
    CartesianLaplacian4Sbp, LineLowOrderSpdPreconditioner, MolLineStagePreconditioner,
    SphereLaplacian4Fv, WeightedCgOptions, WeightedCgWorkspace, certify_weighted_self_adjoint_nsd,
};
use rodas5p_integrators::mol::{Boundary, MolOperator, SphereGrid};
use rodas5p_integrators::stage_clients::MassDenseLuClient;
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, G3CurrentWConfig, MfStageSolvePolicy, OdeProblem,
    OutputSchedule, PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions,
    StageLinearSystem, StagePreconditioner,
};
use rodas5p_krylov::ResidualAccounting;
use serde::{Deserialize, Serialize};

use crate::composite_portfolio::{
    CompositePortfolioCandidate, CompositePortfolioConfig, CompositePortfolioRun,
    CompositePortfolioWorkspace, DiagonalShiftPreconditioner,
};
use crate::{Atol, CallbackError, Dopri5, InteriorError, Jacobian, Options, Problem, Rodas5p};

/// Exact rational representation of `F02` / `F03` `Kutta38-RosW43L` coefficients.
pub const KUTTA38_ROSW43L_GAMMA: f64 = 0.5;
pub const KUTTA38_ROSW43L_C: [f64; 4] = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
pub const KUTTA38_ROSW43L_D: [f64; 4] = [0.5, -0.5, 0.5, -0.5];
pub const KUTTA38_ROSW43L_A: [[f64; 4]; 4] = [
    [0.0, 0.0, 0.0, 0.0],
    [1.0 / 3.0, 0.0, 0.0, 0.0],
    [-1.0 / 3.0, 1.0, 0.0, 0.0],
    [1.0, -1.0, 1.0, 0.0],
];
pub const KUTTA38_ROSW43L_GAMMA_MAT: [[f64; 4]; 4] = [
    [0.0, 0.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0, 0.0],
    [0.75, -0.75, 0.0, 0.0],
    [0.75, 0.25, -2.0, 0.0],
];
pub const KUTTA38_ROSW43L_B: [f64; 4] = [0.125, 0.375, 0.375, 0.125];
pub const KUTTA38_ROSW43L_BHAT: [f64; 4] = [0.0, 0.5, 0.5, 0.0];

// ============================================================================
// F01: G3–FRG Hybrid Current-W Solver
// ============================================================================

/// Selector between pure G3, pure FRG, and the F01 G3–FRG conditioned hybrid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurrentWFamily {
    G3,
    Frg,
    HybridG3Frg,
}

/// Typed configuration for `F01` G3–FRG hybrid matrix-free RODAS5P.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct F01G3FrgHybridConfig {
    pub family: CurrentWFamily,
    pub projection_dim: usize,
    pub min_projection_cosine: f64,
    pub max_basis_amplification: f64,
    pub transpose_adaptive_tol: bool,
    pub stage_safety: f64,
    pub poly_degree: usize,
    pub contraction_gate: f64,
    pub exact_exit: bool,
    pub restart_cap: usize,
    pub use_preconditioner: bool,
    pub strict_residual_accounting: bool,
    pub linear_rtol: f64,
    pub linear_atol: f64,
    pub maxiter: usize,
    /// When `family == HybridG3Frg` and `rtol <= tight_g3_rtol_guard`, switch to G3's
    /// strict projection kernel with `exact_exit = false` to guarantee zero residual floor
    /// while using conditioned FRG-style physical Krylov at moderate tolerances.
    pub tight_g3_rtol_guard: f64,
}

impl Default for F01G3FrgHybridConfig {
    fn default() -> Self {
        Self::hybrid_balanced()
    }
}

impl F01G3FrgHybridConfig {
    /// Default F01 balanced G3–FRG hybrid: G3-tight cosine (`0.25`) + FRG bounded basis
    /// amplification (`128.0`) + tight stage safety (`1e-4`) + `poly_degree = 1` +
    /// `exact_exit = false` + `projection_dim = 10` + `restart_cap = 16`.
    pub fn hybrid_balanced() -> Self {
        Self {
            family: CurrentWFamily::HybridG3Frg,
            projection_dim: 10,
            min_projection_cosine: 0.25,
            max_basis_amplification: 128.0,
            transpose_adaptive_tol: false,
            stage_safety: 1.0e-4,
            poly_degree: 1,
            contraction_gate: 0.5,
            exact_exit: false,
            restart_cap: 16,
            use_preconditioner: true,
            strict_residual_accounting: false,
            linear_rtol: 1.0e-9,
            linear_atol: 1.0e-12,
            maxiter: 400,
            tight_g3_rtol_guard: 1.0e-7,
        }
    }

    /// Reference `g3_composite_proj8_poly1` configuration for clean same-codebase ablation.
    pub fn g3_reference() -> Self {
        Self {
            family: CurrentWFamily::G3,
            projection_dim: 8,
            min_projection_cosine: 0.25,
            max_basis_amplification: 500.0,
            transpose_adaptive_tol: false,
            stage_safety: 5.0e-4,
            poly_degree: 1,
            contraction_gate: 0.5,
            exact_exit: false,
            restart_cap: 16,
            use_preconditioner: true,
            strict_residual_accounting: false,
            linear_rtol: 1.0e-9,
            linear_atol: 1.0e-12,
            maxiter: 400,
            tight_g3_rtol_guard: 0.0,
        }
    }

    /// Reference `frg_default` configuration (`transpose_adaptive_tol = true`, `exact_exit = true`).
    pub fn frg_reference() -> Self {
        Self {
            family: CurrentWFamily::Frg,
            projection_dim: 8,
            min_projection_cosine: 0.20,
            max_basis_amplification: 500.0,
            transpose_adaptive_tol: true,
            stage_safety: 5.0e-4,
            poly_degree: 2,
            contraction_gate: 0.5,
            exact_exit: true,
            restart_cap: 16,
            use_preconditioner: true,
            strict_residual_accounting: false,
            linear_rtol: 1.0e-9,
            linear_atol: 1.0e-12,
            maxiter: 400,
            tight_g3_rtol_guard: 0.0,
        }
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.projection_dim > 16 || self.restart_cap == 0 || self.maxiter == 0 {
            return Err(CoreError::InvalidInput(
                "F01 config requires projection_dim <= 16, restart_cap > 0, maxiter > 0".into(),
            ));
        }
        if !(self.min_projection_cosine.is_finite()
            && (0.0..=1.0).contains(&self.min_projection_cosine))
        {
            return Err(CoreError::InvalidInput(
                "F01 min_projection_cosine must lie in [0, 1]".into(),
            ));
        }
        if !(self.max_basis_amplification.is_finite() && self.max_basis_amplification >= 1.0) {
            return Err(CoreError::InvalidInput(
                "F01 max_basis_amplification must be >= 1".into(),
            ));
        }
        if !(self.stage_safety.is_finite() && self.stage_safety > 0.0 && self.stage_safety < 1.0) {
            return Err(CoreError::InvalidInput(
                "F01 stage_safety must lie in (0, 1)".into(),
            ));
        }
        if !(1..=4).contains(&self.poly_degree) {
            return Err(CoreError::InvalidInput(
                "F01 poly_degree must lie in 1..=4".into(),
            ));
        }
        if !(self.contraction_gate.is_finite()
            && self.contraction_gate > 0.0
            && self.contraction_gate < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "F01 contraction_gate must lie in (0, 1)".into(),
            ));
        }
        Ok(())
    }
}

/// Telemetry and output of an `F01` G3–FRG hybrid run.
#[derive(Clone, Debug, Serialize)]
pub struct F01RunResult {
    pub t: Vec<f64>,
    pub y: Vec<Vec<f64>>,
    pub success: bool,
    pub message: String,
    pub active_kernel: &'static str,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub attempts: usize,
    pub counters: WorkCounters,
    pub pc_preps: u64,
    pub pc_apps: u64,
    pub projection_hits: u64,
    pub poly_steps: u64,
    pub restarts: u64,
}

/// Execute `F01` G3–FRG hybrid on an `OdeProblem` with optional `StagePreconditioner`.
pub fn solve_f01_g3_frg_hybrid(
    ode: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    adaptive: AdaptiveStepConfig,
    schedule: OutputSchedule,
    pc: Option<Box<dyn StagePreconditioner>>,
    cfg: &F01G3FrgHybridConfig,
) -> CoreResult<F01RunResult> {
    cfg.validate()?;
    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;
    lin.rtol = cfg.linear_rtol.min(adaptive.rtol * 1.0e-3).max(1.0e-13);
    lin.atol = cfg.linear_atol.min(adaptive.atol * 1.0e-2).max(1.0e-15);
    lin.maxiter = cfg.maxiter;
    lin.restart = cfg.restart_cap;

    let mut ws = Rodas5pMfFastWorkspace::new(ode, &lin)?;
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
    ws.set_residual_accounting(if cfg.strict_residual_accounting {
        ResidualAccounting::RecomputeFinal
    } else {
        ResidualAccounting::ReuseConfirmed
    });

    let tight_g3_lane = matches!(cfg.family, CurrentWFamily::HybridG3Frg)
        && adaptive.rtol <= cfg.tight_g3_rtol_guard;

    if cfg.use_preconditioner
        && let Some(p) = pc
    {
        ws.set_stage_preconditioner(Some(p))?;
        ws.set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit: if tight_g3_lane { false } else { cfg.exact_exit },
            restart_cap: Some(cfg.restart_cap),
        }))?;
    }

    let active_kernel = match cfg.family {
        CurrentWFamily::G3 => {
            ws.set_g3_current_w(Some(G3CurrentWConfig {
                projection_dim: cfg.projection_dim,
                min_projection_cosine: cfg.min_projection_cosine,
                poly_degree: cfg.poly_degree,
                contraction_gate: cfg.contraction_gate,
            }))?;
            "g3_current_w"
        }
        CurrentWFamily::Frg => {
            ws.set_frg_current_w(Some(FrgCurrentWConfig {
                projection_dim: cfg.projection_dim,
                min_projection_cosine: cfg.min_projection_cosine,
                max_basis_amplification: cfg.max_basis_amplification,
                transpose_adaptive_tol: cfg.transpose_adaptive_tol,
                stage_safety: cfg.stage_safety,
                poly_degree: cfg.poly_degree,
                contraction_gate: cfg.contraction_gate,
            }))?;
            "frg_current_w"
        }
        CurrentWFamily::HybridG3Frg => {
            if tight_g3_lane {
                // Tight-tolerance stiff/oscillatory regime: use G3 current-W kernel
                // with exact_exit = false (guaranteed zero oscillatory residual floor).
                ws.set_g3_current_w(Some(G3CurrentWConfig {
                    projection_dim: cfg.projection_dim.min(12),
                    min_projection_cosine: cfg.min_projection_cosine.max(0.25),
                    poly_degree: cfg.poly_degree,
                    contraction_gate: cfg.contraction_gate,
                }))?;
                "f01_hybrid_g3_tight_lane"
            } else {
                // Moderate-tolerance regime: conditioned FRG basis amplification guard
                // with G3-tight cosine and disabled risky transpose relaxation by default.
                ws.set_frg_current_w(Some(FrgCurrentWConfig {
                    projection_dim: cfg.projection_dim,
                    min_projection_cosine: cfg.min_projection_cosine,
                    max_basis_amplification: cfg.max_basis_amplification,
                    transpose_adaptive_tol: cfg.transpose_adaptive_tol,
                    stage_safety: cfg.stage_safety,
                    poly_degree: cfg.poly_degree,
                    contraction_gate: cfg.contraction_gate,
                }))?;
                "f01_hybrid_frg_conditioned_lane"
            }
        }
    };

    let out = ws.integrate_observed(ode, t_span, y0, &adaptive, &schedule)?;
    let cw = ws.g3_current_w_statistics();
    let pc_stats = ws.stage_preconditioner_work();
    let pol = ws.stage_solve_policy_statistics();
    let restarts = pol.cycles.saturating_sub(pol.completed_solves);
    Ok(F01RunResult {
        t: out.observed.t,
        y: out.observed.y,
        success: out.observed.success,
        message: out.observed.message,
        active_kernel,
        accepted_steps: out.accepted_steps,
        rejected_steps: out.rejected_steps,
        attempts: out.attempts,
        counters: out.observed.counters,
        pc_preps: pc_stats.preparations,
        pc_apps: pc_stats.applications,
        projection_hits: cw.projection_exact_exits + cw.projection_warm_starts,
        poly_steps: cw.poly_steps,
        restarts,
    })
}

// ============================================================================
// Small Dense Pivoted LU helper (exact finite/singular checking, zero heap
// inside solve loop via reusable workspace)
// ============================================================================

#[derive(Clone, Debug)]
struct SmallLuWorkspace {
    cap: usize,
    n: usize,
    lu: Vec<f64>,
    piv: Vec<usize>,
    res: Vec<f64>,
    corr: Vec<f64>,
}

impl SmallLuWorkspace {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            n: cap,
            lu: vec![0.0; cap * cap],
            piv: vec![0; cap],
            res: vec![0.0; cap],
            corr: vec![0.0; cap],
        }
    }

    fn factor(&mut self, mat: &[f64]) -> CoreResult<()> {
        let cap = self.cap;
        self.factor_dim(cap, mat)
    }

    fn factor_dim(&mut self, n: usize, mat: &[f64]) -> CoreResult<()> {
        if n > self.cap || mat.len() < n * n {
            return Err(CoreError::Dimension("LU matrix dimension mismatch".into()));
        }
        self.n = n;
        let mat_slice = &mat[..n * n];
        if !mat_slice.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "LU matrix contains non-finite entry".into(),
            ));
        }
        self.lu[..n * n].copy_from_slice(mat_slice);
        for (i, slot) in self.piv.iter_mut().enumerate().take(n) {
            *slot = i;
        }
        for k in 0..n {
            let mut max_row = k;
            let mut max_val = self.lu[k * n + k].abs();
            for i in (k + 1)..n {
                let v = self.lu[i * n + k].abs();
                if v > max_val {
                    max_val = v;
                    max_row = i;
                }
            }
            if !max_val.is_finite() || max_val == 0.0 {
                return Err(CoreError::LinearSolve(
                    "zero or non-finite pivot in stage LU".into(),
                ));
            }
            if max_row != k {
                self.piv.swap(k, max_row);
                for j in 0..n {
                    self.lu.swap(k * n + j, max_row * n + j);
                }
            }
            let piv_val = self.lu[k * n + k];
            for i in (k + 1)..n {
                let mult = self.lu[i * n + k] / piv_val;
                if !mult.is_finite() {
                    return Err(CoreError::NonFinite(
                        "non-finite elimination multiplier in stage LU".into(),
                    ));
                }
                self.lu[i * n + k] = mult;
                for j in (k + 1)..n {
                    self.lu[i * n + j] -= mult * self.lu[k * n + j];
                }
            }
        }
        Ok(())
    }

    fn solve_into(&self, rhs: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.n;
        if rhs.len() < n || out.len() < n {
            return Err(CoreError::Dimension("LU solve dimension mismatch".into()));
        }
        if !rhs[..n].iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "LU solve RHS contains non-finite entry".into(),
            ));
        }
        for i in 0..n {
            out[i] = rhs[self.piv[i]];
        }
        for i in 0..n {
            let mut sum = out[i];
            for j in 0..i {
                sum -= self.lu[i * n + j] * out[j];
            }
            out[i] = sum;
        }
        for i in (0..n).rev() {
            let mut sum = out[i];
            for j in (i + 1)..n {
                sum -= self.lu[i * n + j] * out[j];
            }
            let x = sum / self.lu[i * n + i];
            if !x.is_finite() {
                return Err(CoreError::NonFinite(
                    "non-finite back-substitution output in stage LU".into(),
                ));
            }
            out[i] = x;
        }
        Ok(())
    }

    /// Componentwise backward-error guard `max_i |b_i - (W x)_i| / (|b_i| + sum_j |W_ij x_j|)`.
    fn componentwise_backward_error(&self, orig_w: &[f64], rhs: &[f64], x: &[f64]) -> f64 {
        let n = self.n;
        let mut worst = 0.0_f64;
        for i in 0..n {
            let mut wx = 0.0_f64;
            let mut denom = rhs[i].abs();
            let row = &orig_w[i * n..(i + 1) * n];
            for j in 0..n {
                let prod = row[j] * x[j];
                wx += prod;
                denom += prod.abs();
            }
            let resid = (rhs[i] - wx).abs();
            let eta = if denom == 0.0 {
                if resid == 0.0 { 0.0 } else { f64::INFINITY }
            } else {
                resid / denom
            };
            if eta > worst || !eta.is_finite() {
                worst = eta;
            }
        }
        worst
    }

    /// Solve with one step of iterative refinement when residual > 1e-12, rejecting
    /// solutions whose componentwise backward error remains > 1e-6. Zero heap allocations.
    fn solve_verified_into(
        &mut self,
        orig_w: &[f64],
        rhs: &[f64],
        out: &mut [f64],
    ) -> CoreResult<()> {
        let n = self.n;
        self.solve_into(rhs, out)?;
        let eta0 = self.componentwise_backward_error(orig_w, rhs, out);
        if eta0 > 1.0e-12 {
            for i in 0..n {
                let mut wx = 0.0_f64;
                let row = &orig_w[i * n..(i + 1) * n];
                for j in 0..n {
                    wx += row[j] * out[j];
                }
                self.res[i] = rhs[i] - wx;
            }
            if Self::solve_into_raw(n, &self.lu, &self.piv, &self.res, &mut self.corr).is_ok() {
                for i in 0..n {
                    out[i] += self.corr[i];
                }
            }
        }
        let eta = self.componentwise_backward_error(orig_w, rhs, out);
        if !eta.is_finite() || eta > 1.0e-6 {
            return Err(CoreError::NonFinite(format!(
                "stage LU componentwise backward error {eta:.3e} exceeded safety threshold"
            )));
        }
        Ok(())
    }

    fn solve_into_raw(
        n: usize,
        lu: &[f64],
        piv: &[usize],
        rhs: &[f64],
        out: &mut [f64],
    ) -> CoreResult<()> {
        if !rhs[..n].iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "LU refinement RHS contains non-finite entry".into(),
            ));
        }
        for i in 0..n {
            out[i] = rhs[piv[i]];
        }
        for i in 0..n {
            let mut sum = out[i];
            for j in 0..i {
                sum -= lu[i * n + j] * out[j];
            }
            out[i] = sum;
        }
        for i in (0..n).rev() {
            let mut sum = out[i];
            for j in (i + 1)..n {
                sum -= lu[i * n + j] * out[j];
            }
            let x = sum / lu[i * n + i];
            if !x.is_finite() {
                return Err(CoreError::NonFinite(
                    "non-finite refinement output in stage LU".into(),
                ));
            }
            out[i] = x;
        }
        Ok(())
    }
}

// ============================================================================
// F04 (and F02, F03): Unified DOPRI–ROW–IMEX Stage Algebra Engine
// ============================================================================

/// Unified partitioned DOPRI–ROW–IMEX stage tableau in increment form:
///
/// ```text
/// Y_i^E = y_n + sum_{j<i} a_exp[i][j] * K_j
/// Y_i^I = y_n + sum_{j<i} a_imp[i][j] * K_j
/// (M - h * gamma * J_I) K_i = h * f_E(t_n + c_exp[i]*h, Y_i^E)
///                           + h * f_I(t_n + c_imp[i]*h, Y_i^I)
///                           + h * J_I * sum_{j<i} gamma_mat[i][j] * K_j
///                           + h^2 * d_t[i] * f_t(t_n, y_n)
/// y_{n+1}   = y_n + sum_i b[i] * K_i
/// y_hat_{n+1} = y_n + sum_i b_hat[i] * K_i
/// ```
///
/// Special cases verified by exact regression tests:
/// - `gamma == 0`, `gamma_mat == 0`, `f_I == 0`, `M == I` => exact explicit RK (`DOPRI5`, `Kutta38 RK4`).
/// - `f_E == 0`, `gamma > 0`, `M` possibly singular => exact Rosenbrock / Rosenbrock-W (`F02 Kutta38-RosW43L`, `RODAS`).
/// - Both `f_E` and `f_I` nonzero with `W = M - h * gamma * J_I` => partitioned Rosenbrock-IMEX (`F03 RosImex43LStableSA`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnifiedRdiTableau {
    pub name: String,
    pub stages: usize,
    pub main_order: usize,
    pub embedded_order: usize,
    pub gamma: f64,
    pub a_exp: Vec<Vec<f64>>,
    pub a_imp: Vec<Vec<f64>>,
    pub gamma_mat: Vec<Vec<f64>>,
    pub c_exp: Vec<f64>,
    pub c_imp: Vec<f64>,
    pub d_t: Vec<f64>,
    pub b: Vec<f64>,
    pub b_hat: Vec<f64>,
    /// Optional stiffly-accurate linear constraint projection step using the already-factored `W`
    /// matrix after accumulating `y_{n+1}` (exact on linear index-1 DAEs).
    pub stiffly_accurate_dae_projection: bool,
}

impl UnifiedRdiTableau {
    /// Exact Dormand–Prince 5(4) explicit Runge–Kutta (`gamma = 0`, 7 stages).
    pub fn dopri5() -> Self {
        let a = vec![
            vec![0.0; 7],
            vec![1.0 / 5.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            vec![3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            vec![44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0, 0.0],
            vec![
                19372.0 / 6561.0,
                -25360.0 / 2187.0,
                64448.0 / 6561.0,
                -212.0 / 729.0,
                0.0,
                0.0,
                0.0,
            ],
            vec![
                9017.0 / 3168.0,
                -355.0 / 33.0,
                46732.0 / 5247.0,
                49.0 / 176.0,
                -5103.0 / 18656.0,
                0.0,
                0.0,
            ],
            vec![
                35.0 / 384.0,
                0.0,
                500.0 / 1113.0,
                125.0 / 192.0,
                -2187.0 / 6784.0,
                11.0 / 84.0,
                0.0,
            ],
        ];
        let c = vec![0.0, 1.0 / 5.0, 3.0 / 10.0, 4.0 / 5.0, 8.0 / 9.0, 1.0, 1.0];
        let b = vec![
            35.0 / 384.0,
            0.0,
            500.0 / 1113.0,
            125.0 / 192.0,
            -2187.0 / 6784.0,
            11.0 / 84.0,
            0.0,
        ];
        let b_hat = vec![
            5179.0 / 57600.0,
            0.0,
            7571.0 / 16695.0,
            393.0 / 640.0,
            -92097.0 / 339200.0,
            187.0 / 2100.0,
            1.0 / 40.0,
        ];
        Self {
            name: "unified_dopri5".into(),
            stages: 7,
            main_order: 5,
            embedded_order: 4,
            gamma: 0.0,
            a_exp: a.clone(),
            a_imp: a,
            gamma_mat: vec![vec![0.0; 7]; 7],
            c_exp: c.clone(),
            c_imp: c,
            d_t: vec![0.0; 7],
            b,
            b_hat,
            stiffly_accurate_dae_projection: false,
        }
    }

    /// **F02 (`Kutta38-RosW43L`)**: Exact-rational 4-stage L-stable W-method (`gamma = 1/2`).
    /// Reduces identically to classical 4th-order Kutta 3/8 RK4 when `J = 0`; satisfies all 8
    /// exact W-method order-3 conditions for any arbitrary `W`; exact proved A+L stability.
    pub fn f02_kutta38_rosw43l() -> Self {
        let a: Vec<Vec<f64>> = KUTTA38_ROSW43L_A.iter().map(|r| r.to_vec()).collect();
        let g: Vec<Vec<f64>> = KUTTA38_ROSW43L_GAMMA_MAT
            .iter()
            .map(|r| r.to_vec())
            .collect();
        Self {
            name: "f02_kutta38_rosw43l".into(),
            stages: 4,
            main_order: 3,
            embedded_order: 2,
            gamma: KUTTA38_ROSW43L_GAMMA,
            a_exp: a.clone(),
            a_imp: a,
            gamma_mat: g,
            c_exp: KUTTA38_ROSW43L_C.to_vec(),
            c_imp: KUTTA38_ROSW43L_C.to_vec(),
            d_t: KUTTA38_ROSW43L_D.to_vec(),
            b: KUTTA38_ROSW43L_B.to_vec(),
            b_hat: KUTTA38_ROSW43L_BHAT.to_vec(),
            stiffly_accurate_dae_projection: false,
        }
    }

    /// **F03 (`RosImex43LStableSA`)**: Partitioned linearly-implicit Rosenbrock–IMEX
    /// satisfying all 2-colored noncommuting order-3 trees (`W = M - h gamma J_I`) with
    /// optional stiffly-accurate DAE constraint projection.
    pub fn f03_rosimex_lstable_sa(stiffly_accurate_dae_projection: bool) -> Self {
        let mut t = Self::f02_kutta38_rosw43l();
        t.name = if stiffly_accurate_dae_projection {
            "f03_rosimex43_lstable_sa".into()
        } else {
            "f03_rosimex43_lstable".into()
        };
        t.stiffly_accurate_dae_projection = stiffly_accurate_dae_projection;
        t
    }

    /// Deliberate negative control: matches scalar split order-3 (`c_exp != c_imp` shifted
    /// asymmetrically while keeping scalar sum `b^T (A_E + A_I) e` matching) but VIOLATES
    /// noncommuting matrix cross-order condition `b^T A_E c_I != b^T A_I c_E` on `(E_H0, L_H0)`.
    pub fn negative_control_scalar_split_broken_imex() -> Self {
        let mut t = Self::f03_rosimex_lstable_sa(false);
        t.name = "negctrl_scalar_split_broken_imex".into();
        // Perturb explicit abscissae / stage weights so scalar E=eI, L=lI fails cross-coupling
        t.a_exp = vec![
            vec![0.0, 0.0, 0.0, 0.0],
            vec![0.5, 0.0, 0.0, 0.0],
            vec![0.0, 0.5, 0.0, 0.0],
            vec![0.0, 0.0, 1.0, 0.0],
        ];
        t.c_exp = vec![0.0, 0.5, 0.5, 1.0];
        t
    }

    pub fn validate(&self) -> CoreResult<()> {
        let s = self.stages;
        if s == 0 || s > 16 || !self.gamma.is_finite() || self.gamma < 0.0 {
            return Err(CoreError::InvalidInput(
                "invalid stage count or gamma in UnifiedRdiTableau".into(),
            ));
        }
        if self.a_exp.len() != s
            || self.a_imp.len() != s
            || self.gamma_mat.len() != s
            || self.c_exp.len() != s
            || self.c_imp.len() != s
            || self.d_t.len() != s
            || self.b.len() != s
            || self.b_hat.len() != s
        {
            return Err(CoreError::Dimension(
                "tableau vector length mismatch in UnifiedRdiTableau".into(),
            ));
        }
        for i in 0..s {
            for mat in [&self.a_exp, &self.a_imp, &self.gamma_mat] {
                if mat[i].len() != s {
                    return Err(CoreError::Dimension("tableau row length mismatch".into()));
                }
                for &val in mat[i].iter().take(s).skip(i) {
                    if val != 0.0 {
                        return Err(CoreError::InvalidInput(
                            "stage matrix must be strictly lower triangular".into(),
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Shared callback signature for `UnifiedRdiProblem`.
pub type RdiFieldFn<'a> = &'a dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()>;

/// Partitioned ODE/DAE callbacks for `UnifiedRdiStageEngine`.
pub struct UnifiedRdiProblem<'a> {
    pub dim: usize,
    /// Optional dense row-major mass matrix `M` (`None` => identity `I`).
    pub mass: Option<&'a [f64]>,
    /// Explicit part `f_E(t, y, out)`.
    pub f_exp: RdiFieldFn<'a>,
    /// Implicit/stiff part `f_I(t, y, out)`.
    pub f_imp: RdiFieldFn<'a>,
    /// Optional dense row-major Jacobian `J_I(t, y, out)` of `f_I` (when `None` or `gamma == 0`,
    /// runs zero-matrix-factorization explicit limit `W = M = I`).
    pub jac_imp: Option<RdiFieldFn<'a>>,
    /// Optional time derivative `f_t(t, y, out) = df_E/dt + df_I/dt`.
    pub df_dt: Option<RdiFieldFn<'a>>,
}

/// Output of `UnifiedRdiStageEngine::integrate_adaptive` or `integrate_fixed`.
#[derive(Clone, Debug, Serialize)]
pub struct UnifiedRdiRun {
    pub tableau: String,
    pub t: Vec<f64>,
    pub y: Vec<Vec<f64>>,
    pub dense_midpoints: Vec<(f64, Vec<f64>)>,
    pub success: bool,
    pub message: String,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub rhs_exp_evals: u64,
    pub rhs_imp_evals: u64,
    pub jac_evals: u64,
    pub factorizations: u64,
    pub linear_solves: u64,
}

/// Reusable, zero-steady-allocation workspace for `UnifiedRdiStageEngine`.
pub struct UnifiedRdiWorkspace {
    n: usize,
    stages: usize,
    k: Vec<Vec<f64>>,
    y_e: Vec<f64>,
    y_i: Vec<f64>,
    fe_buf: Vec<f64>,
    fi_buf: Vec<f64>,
    ft_buf: Vec<f64>,
    gsum_buf: Vec<f64>,
    jgsum_buf: Vec<f64>,
    rhs_buf: Vec<f64>,
    j_mat: Vec<f64>,
    w_mat: Vec<f64>,
    y_next: Vec<f64>,
    y_hat: Vec<f64>,
    f0_tot: Vec<f64>,
    f1_tot: Vec<f64>,
    lu: SmallLuWorkspace,
    alg_rows_buf: Vec<usize>,
    j_aa_buf: Vec<f64>,
    rhs_a_buf: Vec<f64>,
    delta_a_buf: Vec<f64>,
    lu_alg: SmallLuWorkspace,
}

impl UnifiedRdiWorkspace {
    pub fn new(n: usize, stages: usize) -> Self {
        Self {
            n,
            stages,
            k: vec![vec![0.0; n]; stages],
            y_e: vec![0.0; n],
            y_i: vec![0.0; n],
            fe_buf: vec![0.0; n],
            fi_buf: vec![0.0; n],
            ft_buf: vec![0.0; n],
            gsum_buf: vec![0.0; n],
            jgsum_buf: vec![0.0; n],
            rhs_buf: vec![0.0; n],
            j_mat: vec![0.0; n * n],
            w_mat: vec![0.0; n * n],
            y_next: vec![0.0; n],
            y_hat: vec![0.0; n],
            f0_tot: vec![0.0; n],
            f1_tot: vec![0.0; n],
            lu: SmallLuWorkspace::new(n),
            alg_rows_buf: Vec::with_capacity(n),
            j_aa_buf: vec![0.0; n * n],
            rhs_a_buf: vec![0.0; n],
            delta_a_buf: vec![0.0; n],
            lu_alg: SmallLuWorkspace::new(n),
        }
    }

    /// Execute one steady-state step in place (`y_in_out` updated) with zero heap allocations.
    pub fn step_in_place(
        &mut self,
        tab: &UnifiedRdiTableau,
        prob: &UnifiedRdiProblem<'_>,
        t: f64,
        y_in_out: &mut [f64],
        h: f64,
    ) -> CoreResult<()> {
        let (mut re, mut ri, mut je, mut fa, mut ls) = (0, 0, 0, 0, 0);
        self.try_step(
            tab, prob, t, y_in_out, h, &mut re, &mut ri, &mut je, &mut fa, &mut ls,
        )?;
        y_in_out.copy_from_slice(&self.y_next);
        Ok(())
    }

    /// Evaluate C1 cubic Hermite dense midpoint at `theta = 0.5` from `(y0, f0, y1, f1, h)`.
    fn eval_hermite_midpoint(y0: &[f64], f0: &[f64], y1: &[f64], f1: &[f64], h: f64) -> Vec<f64> {
        let mut mid = Vec::with_capacity(y0.len());
        for i in 0..y0.len() {
            // H(0.5) = 0.5*(y0 + y1) + (h/8)*(f0 - f1)
            mid.push(0.5 * (y0[i] + y1[i]) + 0.125 * h * (f0[i] - f1[i]));
        }
        mid
    }

    /// Perform a single step `(t, y) -> (y_next, y_hat)` without allocating on the heap.
    #[allow(clippy::too_many_arguments)]
    fn try_step(
        &mut self,
        tab: &UnifiedRdiTableau,
        prob: &UnifiedRdiProblem<'_>,
        t: f64,
        y: &[f64],
        h: f64,
        rhs_exp_evals: &mut u64,
        rhs_imp_evals: &mut u64,
        jac_evals: &mut u64,
        factorizations: &mut u64,
        linear_solves: &mut u64,
    ) -> CoreResult<()> {
        let n = self.n;
        let s = self.stages;
        let use_implicit = tab.gamma > 0.0 && (prob.jac_imp.is_some() || prob.mass.is_some());

        if use_implicit {
            if let Some(jac_fn) = prob.jac_imp {
                jac_fn(t, y, &mut self.j_mat)?;
                *jac_evals += 1;
            } else {
                self.j_mat.fill(0.0);
            }
            if let Some(m) = prob.mass {
                for idx in 0..(n * n) {
                    self.w_mat[idx] = m[idx] - h * tab.gamma * self.j_mat[idx];
                }
            } else {
                for i in 0..n {
                    for j in 0..n {
                        let diag = if i == j { 1.0 } else { 0.0 };
                        self.w_mat[i * n + j] = diag - h * tab.gamma * self.j_mat[i * n + j];
                    }
                }
            }
            self.lu.factor(&self.w_mat)?;
            *factorizations += 1;
        }

        if let Some(ft_fn) = prob.df_dt {
            ft_fn(t, y, &mut self.ft_buf)?;
        } else {
            self.ft_buf.fill(0.0);
        }

        for i in 0..s {
            self.y_e.copy_from_slice(y);
            self.y_i.copy_from_slice(y);
            for j in 0..i {
                let ae = tab.a_exp[i][j];
                let ai = tab.a_imp[i][j];
                if ae != 0.0 {
                    for m in 0..n {
                        self.y_e[m] += ae * self.k[j][m];
                    }
                }
                if ai != 0.0 {
                    for m in 0..n {
                        self.y_i[m] += ai * self.k[j][m];
                    }
                }
            }

            (prob.f_exp)(t + tab.c_exp[i] * h, &self.y_e, &mut self.fe_buf)?;
            *rhs_exp_evals += 1;
            (prob.f_imp)(t + tab.c_imp[i] * h, &self.y_i, &mut self.fi_buf)?;
            *rhs_imp_evals += 1;

            if i == 0 {
                for m in 0..n {
                    self.f0_tot[m] = self.fe_buf[m] + self.fi_buf[m];
                }
            }

            // Gate h^2 * d_t * f_t on `use_implicit`: in the pure explicit W = 0 limit
            // (`use_implicit == false`), classical RK4/DOPRI5 evaluates f(t + c_i h, Y_i)
            // directly with no Rosenbrock autonomization term, preserving full order 4/5
            // on nonautonomous ODEs even when `df_dt` is supplied.
            let dt_scale = if use_implicit {
                (h * h) * tab.d_t[i]
            } else {
                0.0
            };
            for m in 0..n {
                self.rhs_buf[m] = h * (self.fe_buf[m] + self.fi_buf[m]) + dt_scale * self.ft_buf[m];
            }

            if use_implicit && i > 0 {
                self.gsum_buf.fill(0.0);
                let mut any_g = false;
                for j in 0..i {
                    let gij = tab.gamma_mat[i][j];
                    if gij != 0.0 {
                        any_g = true;
                        for m in 0..n {
                            self.gsum_buf[m] += gij * self.k[j][m];
                        }
                    }
                }
                if any_g {
                    for r in 0..n {
                        let mut acc = 0.0;
                        let row = &self.j_mat[r * n..(r + 1) * n];
                        for c in 0..n {
                            acc += row[c] * self.gsum_buf[c];
                        }
                        self.jgsum_buf[r] = acc;
                        self.rhs_buf[r] += h * acc;
                    }
                }
            }

            if use_implicit {
                self.lu
                    .solve_verified_into(&self.w_mat, &self.rhs_buf, &mut self.k[i])?;
                *linear_solves += 1;
            } else {
                if !self.rhs_buf.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::NonFinite(
                        "non-finite explicit stage RHS in UnifiedRdiWorkspace".into(),
                    ));
                }
                self.k[i].copy_from_slice(&self.rhs_buf);
            }
        }

        self.y_next.copy_from_slice(y);
        self.y_hat.copy_from_slice(y);
        for i in 0..s {
            let bi = tab.b[i];
            let bhi = tab.b_hat[i];
            if bi != 0.0 {
                for m in 0..n {
                    self.y_next[m] += bi * self.k[i][m];
                }
            }
            if bhi != 0.0 {
                for m in 0..n {
                    self.y_hat[m] += bhi * self.k[i][m];
                }
            }
        }

        // Optional index-1 algebraic-block Newton projection for semi-explicit zero-row
        // singular mass DAEs. Holding differential components y_d fixed and solving
        //   J_{aa} * delta_a = -g_A(t + h, y_next)
        // using preallocated scratch achieves 0 heap allocations per step, eliminates the
        // O(h^2) non-stiffly-accurate algebraic defect to machine precision on linear
        // constraints, and preserves global order 3 on BOTH y_d and y_a.
        if tab.stiffly_accurate_dae_projection
            && use_implicit
            && let Some(m_mat) = prob.mass
        {
            self.alg_rows_buf.clear();
            for r in 0..n {
                if m_mat[r * n..(r + 1) * n].iter().all(|&v| v == 0.0) {
                    self.alg_rows_buf.push(r);
                }
            }
            let na = self.alg_rows_buf.len();
            if na > 0 {
                (prob.f_exp)(t + h, &self.y_next, &mut self.fe_buf)?;
                *rhs_exp_evals += 1;
                (prob.f_imp)(t + h, &self.y_next, &mut self.fi_buf)?;
                *rhs_imp_evals += 1;
                for ia in 0..na {
                    let r = self.alg_rows_buf[ia];
                    self.rhs_a_buf[ia] = -(self.fe_buf[r] + self.fi_buf[r]);
                    for ja in 0..na {
                        let c = self.alg_rows_buf[ja];
                        self.j_aa_buf[ia * na + ja] = self.j_mat[r * n + c];
                    }
                }
                self.lu_alg.factor_dim(na, &self.j_aa_buf[..na * na])?;
                self.lu_alg.solve_verified_into(
                    &self.j_aa_buf[..na * na],
                    &self.rhs_a_buf[..na],
                    &mut self.delta_a_buf[..na],
                )?;
                *linear_solves += 1;
                for ia in 0..na {
                    let r = self.alg_rows_buf[ia];
                    self.y_next[r] += self.delta_a_buf[ia];
                }
            }
        }

        if !self.y_next.iter().all(|v| v.is_finite()) || !self.y_hat.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "non-finite step state in UnifiedRdiWorkspace".into(),
            ));
        }
        Ok(())
    }

    /// Fixed-step integration (ideal for classical/stiff order verification).
    pub fn integrate_fixed(
        &mut self,
        tab: &UnifiedRdiTableau,
        prob: &UnifiedRdiProblem<'_>,
        t_span: (f64, f64),
        y0: &[f64],
        steps: usize,
        record_dense_midpoints: bool,
    ) -> CoreResult<UnifiedRdiRun> {
        tab.validate()?;
        if steps == 0 || y0.len() != self.n || tab.stages != self.stages {
            return Err(CoreError::InvalidInput(
                "invalid fixed-step parameters for UnifiedRdiWorkspace".into(),
            ));
        }
        let (t0, t1) = t_span;
        let h = (t1 - t0) / (steps as f64);
        let mut t = t0;
        let mut y = y0.to_vec();
        let mut t_out = vec![t0];
        let mut y_out = vec![y.clone()];
        let mut mids = Vec::new();
        let mut rhs_exp_evals = 0u64;
        let mut rhs_imp_evals = 0u64;
        let mut jac_evals = 0u64;
        let mut factorizations = 0u64;
        let mut linear_solves = 0u64;

        for step_idx in 0..steps {
            let h_cur = if step_idx + 1 == steps { t1 - t } else { h };
            self.try_step(
                tab,
                prob,
                t,
                &y,
                h_cur,
                &mut rhs_exp_evals,
                &mut rhs_imp_evals,
                &mut jac_evals,
                &mut factorizations,
                &mut linear_solves,
            )?;
            if record_dense_midpoints && prob.mass.is_none() {
                (prob.f_exp)(t + h_cur, &self.y_next, &mut self.fe_buf)?;
                rhs_exp_evals += 1;
                (prob.f_imp)(t + h_cur, &self.y_next, &mut self.fi_buf)?;
                rhs_imp_evals += 1;
                for m in 0..self.n {
                    self.f1_tot[m] = self.fe_buf[m] + self.fi_buf[m];
                }
                let mid = Self::eval_hermite_midpoint(
                    &y,
                    &self.f0_tot,
                    &self.y_next,
                    &self.f1_tot,
                    h_cur,
                );
                if !mid.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::NonFinite(
                        "non-finite dense midpoint in UnifiedRdiWorkspace".into(),
                    ));
                }
                mids.push((t + 0.5 * h_cur, mid));
            }
            y.copy_from_slice(&self.y_next);
            t += h_cur;
        }
        t_out.push(t1);
        y_out.push(y);
        Ok(UnifiedRdiRun {
            tableau: tab.name.clone(),
            t: t_out,
            y: y_out,
            dense_midpoints: mids,
            success: true,
            message: "ok".into(),
            accepted_steps: steps,
            rejected_steps: 0,
            rhs_exp_evals,
            rhs_imp_evals,
            jac_evals,
            factorizations,
            linear_solves,
        })
    }

    /// Adaptive step-size integration using WRMS embedded error control `(b - b_hat)`.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_adaptive(
        &mut self,
        tab: &UnifiedRdiTableau,
        prob: &UnifiedRdiProblem<'_>,
        t_span: (f64, f64),
        y0: &[f64],
        rtol: f64,
        atol: f64,
        max_steps: usize,
        record_dense_midpoints: bool,
    ) -> CoreResult<UnifiedRdiRun> {
        tab.validate()?;
        if y0.len() != self.n || tab.stages != self.stages || rtol <= 0.0 || atol <= 0.0 {
            return Err(CoreError::InvalidInput(
                "invalid adaptive parameters for UnifiedRdiWorkspace".into(),
            ));
        }
        let (t0, t1) = t_span;
        let dir = if t1 >= t0 { 1.0 } else { -1.0 };
        let span = (t1 - t0).abs();
        let mut t = t0;
        let mut y = y0.to_vec();
        let mut h = dir * (span * 1.0e-3).clamp(1.0e-9, 0.05 * span.max(1.0e-6));
        let h_min = 1.0e-14 * span.max(1.0);
        let ord_exp = 1.0 / (tab.embedded_order as f64 + 1.0);

        let mut accepted = 0usize;
        let mut rejected = 0usize;
        let mut rhs_exp_evals = 0u64;
        let mut rhs_imp_evals = 0u64;
        let mut jac_evals = 0u64;
        let mut factorizations = 0u64;
        let mut linear_solves = 0u64;
        let mut mids = Vec::new();

        while (t1 - t) * dir > 1.0e-14 * span.max(1.0) {
            if accepted + rejected >= max_steps {
                return Ok(UnifiedRdiRun {
                    tableau: tab.name.clone(),
                    t: vec![t0, t],
                    y: vec![y0.to_vec(), y],
                    dense_midpoints: mids,
                    success: false,
                    message: "max_steps exceeded".into(),
                    accepted_steps: accepted,
                    rejected_steps: rejected,
                    rhs_exp_evals,
                    rhs_imp_evals,
                    jac_evals,
                    factorizations,
                    linear_solves,
                });
            }
            if (t + h - t1) * dir > 0.0 {
                h = t1 - t;
            }
            match self.try_step(
                tab,
                prob,
                t,
                &y,
                h,
                &mut rhs_exp_evals,
                &mut rhs_imp_evals,
                &mut jac_evals,
                &mut factorizations,
                &mut linear_solves,
            ) {
                Ok(()) => {
                    let mut sum_sq = 0.0_f64;
                    for i in 0..self.n {
                        let sc = atol + rtol * y[i].abs().max(self.y_next[i].abs());
                        let err = (self.y_next[i] - self.y_hat[i]) / sc;
                        sum_sq += err * err;
                    }
                    let err_norm = (sum_sq / (self.n as f64)).sqrt();
                    if err_norm.is_finite() && err_norm <= 1.0 {
                        if record_dense_midpoints && prob.mass.is_none() {
                            (prob.f_exp)(t + h, &self.y_next, &mut self.fe_buf)?;
                            rhs_exp_evals += 1;
                            (prob.f_imp)(t + h, &self.y_next, &mut self.fi_buf)?;
                            rhs_imp_evals += 1;
                            for m in 0..self.n {
                                self.f1_tot[m] = self.fe_buf[m] + self.fi_buf[m];
                            }
                            let mid = Self::eval_hermite_midpoint(
                                &y,
                                &self.f0_tot,
                                &self.y_next,
                                &self.f1_tot,
                                h,
                            );
                            if !mid.iter().all(|v| v.is_finite()) {
                                return Err(CoreError::NonFinite(
                                    "non-finite dense midpoint".into(),
                                ));
                            }
                            mids.push((t + 0.5 * h, mid));
                        }
                        y.copy_from_slice(&self.y_next);
                        t += h;
                        accepted += 1;
                        let fac = if err_norm == 0.0 {
                            5.0
                        } else {
                            (0.9 * err_norm.powf(-ord_exp)).clamp(0.2, 5.0)
                        };
                        h *= fac;
                    } else {
                        rejected += 1;
                        let fac = if err_norm.is_finite() {
                            (0.8 * err_norm.powf(-ord_exp)).clamp(0.1, 0.5)
                        } else {
                            0.25
                        };
                        h *= fac;
                        if h.abs() < h_min {
                            return Ok(UnifiedRdiRun {
                                tableau: tab.name.clone(),
                                t: vec![t0, t],
                                y: vec![y0.to_vec(), y],
                                dense_midpoints: mids,
                                success: false,
                                message: "minimum step size reached".into(),
                                accepted_steps: accepted,
                                rejected_steps: rejected,
                                rhs_exp_evals,
                                rhs_imp_evals,
                                jac_evals,
                                factorizations,
                                linear_solves,
                            });
                        }
                    }
                }
                Err(_) => {
                    rejected += 1;
                    h *= 0.25;
                    if h.abs() < h_min {
                        return Ok(UnifiedRdiRun {
                            tableau: tab.name.clone(),
                            t: vec![t0, t],
                            y: vec![y0.to_vec(), y],
                            dense_midpoints: mids,
                            success: false,
                            message: "linear solve or finite guard rejected at min step".into(),
                            accepted_steps: accepted,
                            rejected_steps: rejected,
                            rhs_exp_evals,
                            rhs_imp_evals,
                            jac_evals,
                            factorizations,
                            linear_solves,
                        });
                    }
                }
            }
        }

        Ok(UnifiedRdiRun {
            tableau: tab.name.clone(),
            t: vec![t0, t1],
            y: vec![y0.to_vec(), y],
            dense_midpoints: mids,
            success: true,
            message: "ok".into(),
            accepted_steps: accepted,
            rejected_steps: rejected,
            rhs_exp_evals,
            rhs_imp_evals,
            jac_evals,
            factorizations,
            linear_solves,
        })
    }
}

// ============================================================================
// F05: Adaptive Structured Deterministic Portfolio (Zero Wall-Clock Jitter)
// ============================================================================

/// Structural and spectral features extracted deterministically (zero timers)
/// prior to route selection in `F05`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProblemStructureProfile {
    pub dimension: usize,
    pub bandwidth: Option<(usize, usize)>,
    pub has_mass: bool,
    pub mass_singular: bool,
    pub has_preconditioner: bool,
    pub has_dense_output: bool,
    pub has_events: bool,
    pub rtol: f64,
    pub stiffness_quotient: f64,
    pub nonnormality_indicator: f64,
    pub pc_contraction_benefit: f64,
}

/// Deterministic route decision emitted by `F05`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeterministicPortfolioRoute {
    ExplicitDopri5,
    SafeMassFastH30,
    BandedZeroAllocF06,
    F01G3FrgHybrid,
    G3CompositeProj8Poly1,
    ProtectedJfRodas5p,
}

/// Decision receipt proving zero wall-clock dependency and exact confidence score.
#[derive(Clone, Debug, Serialize)]
pub struct F05PortfolioDecision {
    pub route: DeterministicPortfolioRoute,
    pub confidence: f64,
    pub wall_clock_used: bool,
    pub reason: &'static str,
    pub profile: ProblemStructureProfile,
}

/// Deterministically select a route strictly from algebraic/structural features (zero timers).
pub fn select_f05_deterministic_route(profile: &ProblemStructureProfile) -> F05PortfolioDecision {
    if profile.has_mass || profile.mass_singular {
        return F05PortfolioDecision {
            route: DeterministicPortfolioRoute::SafeMassFastH30,
            confidence: 1.0,
            wall_clock_used: false,
            reason: "mass_or_dae_requires_h30_safe_mass_fast",
            profile: profile.clone(),
        };
    }
    if let Some((ml, mu)) = profile.bandwidth {
        let bw = ml + mu + 1;
        if bw * 4 <= profile.dimension && profile.dimension >= 16 {
            return F05PortfolioDecision {
                route: DeterministicPortfolioRoute::BandedZeroAllocF06,
                confidence: 0.95,
                wall_clock_used: false,
                reason: "narrow_band_structure_favors_f06_banded_direct",
                profile: profile.clone(),
            };
        }
    }
    if profile.stiffness_quotient < 20.0 && !profile.has_events {
        return F05PortfolioDecision {
            route: DeterministicPortfolioRoute::ExplicitDopri5,
            confidence: 0.92,
            wall_clock_used: false,
            reason: "nonstiff_low_spectral_radius_favors_dopri5",
            profile: profile.clone(),
        };
    }
    if profile.has_preconditioner {
        if profile.pc_contraction_benefit < 0.05 || profile.nonnormality_indicator > 50.0 {
            return F05PortfolioDecision {
                route: DeterministicPortfolioRoute::ProtectedJfRodas5p,
                confidence: 0.85,
                wall_clock_used: false,
                reason: "low_pc_benefit_or_extreme_nonnormality_falls_back_to_protected",
                profile: profile.clone(),
            };
        }
        if profile.rtol <= 1.0e-7 {
            return F05PortfolioDecision {
                route: DeterministicPortfolioRoute::G3CompositeProj8Poly1,
                confidence: 0.94,
                wall_clock_used: false,
                reason: "tight_rtol_stiff_routes_to_g3_composite_proj8_poly1",
                profile: profile.clone(),
            };
        }
        return F05PortfolioDecision {
            route: DeterministicPortfolioRoute::F01G3FrgHybrid,
            confidence: 0.90,
            wall_clock_used: false,
            reason: "moderate_rtol_pc_beneficial_routes_to_f01_g3_frg_hybrid",
            profile: profile.clone(),
        };
    }
    F05PortfolioDecision {
        route: DeterministicPortfolioRoute::ProtectedJfRodas5p,
        confidence: 0.80,
        wall_clock_used: false,
        reason: "default_unpreconditioned_protected_fallback",
        profile: profile.clone(),
    }
}

/// Probe a local Jacobian for the opt-in F05 matrix-free route.
///
/// First measure the off-diagonal action on constant and alternating unit vectors.
/// With an explicit diagonal, if both responses look diagonal to roundoff, test
/// additional binary column partitions. For a hidden pair K(e_j - e_k) in one
/// row, some partition separates j and k and gives a residual of magnitude 2|K|.
/// This is a routing heuristic: a small score does not certify normality or
/// exclude transient growth. Return stiffness, risk score, PC benefit and the
/// actual JVP count (zero if unavailable, otherwise 2 plus the extra partitions).
pub fn probe_f05_matrix_free_structure(
    ode: &OdeProblem,
    t0: f64,
    y0: &[f64],
    j_diag: Option<&[f64]>,
) -> CoreResult<(f64, f64, f64, u64)> {
    let n = ode.dimension;
    if n == 0 || y0.len() != n || j_diag.is_some_and(|d| d.len() != n) {
        return Err(CoreError::Dimension("invalid probe dimension".into()));
    }
    if !t0.is_finite()
        || y0
            .iter()
            .chain(j_diag.unwrap_or_default())
            .any(|x| !x.is_finite())
    {
        return Err(CoreError::NonFinite("invalid F05 probe input".into()));
    }
    let inv_sqrt_n = 1.0 / (n as f64).sqrt();
    let v_const = vec![inv_sqrt_n; n];
    let mut v_alt: Vec<f64> = (0..n)
        .map(|i| {
            if i.is_multiple_of(2) {
                inv_sqrt_n
            } else {
                -inv_sqrt_n
            }
        })
        .collect();
    let mut w_const = vec![0.0; n];
    let mut w_alt = vec![0.0; n];

    let Some(jvp) = ode.jvp_callback() else {
        // Without a JVP callback, conservatively flag unknown structure for protected fallback
        return Ok((1.0e4, 100.0, 0.0, 0));
    };
    (jvp)(t0, y0, &v_const, &mut w_const)?;
    (jvp)(t0, y0, &v_alt, &mut w_alt)?;
    let mut probe_jvp_calls = 2u64;
    let mut residual_max = 0.0_f64;

    // Diagonal spectrum & off-diagonal action r = J v - D v
    let mut max_abs_d = 0.0_f64;
    let mut min_abs_d = f64::INFINITY;
    let mut sum_abs_d = 0.0_f64;
    let mut q_const = 0.0_f64;
    let mut q_alt = 0.0_f64;
    let mut off_norm_sq = 0.0_f64;

    for i in 0..n {
        let d_i = match j_diag {
            Some(d) => d[i],
            None => 0.5 * (w_const[i] / v_const[i] + w_alt[i] / v_alt[i]),
        };
        let ad = d_i.abs();
        if ad > max_abs_d {
            max_abs_d = ad;
        }
        if ad < min_abs_d {
            min_abs_d = ad;
        }
        sum_abs_d += ad;

        let rc = w_const[i] - d_i * v_const[i];
        let ra = w_alt[i] - d_i * v_alt[i];
        if !rc.is_finite() || !ra.is_finite() {
            return Err(CoreError::NonFinite("invalid F05 JVP".into()));
        }
        residual_max = residual_max.max(rc.abs()).max(ra.abs());
        q_const += v_const[i] * rc;
        q_alt += v_alt[i] * ra;
        off_norm_sq += rc * rc;
    }

    let stiffness_quotient = if max_abs_d > 0.0 {
        (max_abs_d / min_abs_d.max(1.0e-3)).max(max_abs_d)
    } else {
        1.0
    };
    let directed_spread = (q_const - q_alt).abs();
    if !directed_spread.is_finite() || !sum_abs_d.is_finite() || !off_norm_sq.is_finite() {
        return Err(CoreError::NonFinite("F05 probe reduction overflow".into()));
    }
    let mut nonnormality_indicator = 2.0 * directed_spread;
    let mut sampled_action = off_norm_sq.sqrt();
    if let Some(diag) = j_diag
        && n > 2
        && residual_max <= f64::EPSILON * (max_abs_d * inv_sqrt_n)
    {
        // Bit 0 already appeared in v_alt. The remaining signs have unit
        // infinity norm. Reuse the same two buffers for all column cuts.
        let bits = usize::BITS - (n - 1).leading_zeros();
        for bit in 1..bits {
            for (i, x) in v_alt.iter_mut().enumerate() {
                *x = if (i >> bit) & 1 == 0 { 1.0 } else { -1.0 };
            }
            w_alt.fill(0.0);
            (jvp)(t0, y0, &v_alt, &mut w_alt)?;
            probe_jvp_calls += 1;
            for i in 0..n {
                let action = (w_alt[i] - diag[i] * v_alt[i]).abs();
                if !action.is_finite() {
                    return Err(CoreError::NonFinite("invalid F05 partition JVP".into()));
                }
                // Observed lower bound on ||J-D||_inf in exact arithmetic.
                nonnormality_indicator = nonnormality_indicator.max(action);
                sampled_action = sampled_action.max(action);
            }
        }
    }
    if !stiffness_quotient.is_finite() || !nonnormality_indicator.is_finite() {
        return Err(CoreError::NonFinite("F05 score overflow".into()));
    }
    let avg_abs_d = (sum_abs_d / (n as f64)).max(1.0);
    let pc_contraction_benefit = if j_diag.is_some() {
        1.0 / (1.0 + sampled_action / avg_abs_d)
    } else {
        0.0
    };
    Ok((
        stiffness_quotient,
        nonnormality_indicator,
        pc_contraction_benefit,
        probe_jvp_calls,
    ))
}

/// Execute `F05` deterministic portfolio on a matrix-free `OdeProblem` using the real
/// adaptive JVP structure probe (`probe_f05_matrix_free_structure`), charging probe
/// JVP work honestly into `counters.jvp_calls` and `receipt.probe_jvp_calls`.
pub fn run_f05_matrix_free_portfolio_probed(
    ode: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    adaptive: AdaptiveStepConfig,
    schedule: OutputSchedule,
    j_diag: Option<&[f64]>,
    theta_pc: f64,
) -> CoreResult<(F05PortfolioDecision, CompositePortfolioRun)> {
    let (stiff_q, nonnorm, pc_benefit, probe_jvps) =
        probe_f05_matrix_free_structure(ode, t_span.0, y0, j_diag)?;
    let (dec, mut run) = run_f05_matrix_free_portfolio(
        ode, t_span, y0, adaptive, schedule, j_diag, theta_pc, stiff_q, nonnorm, pc_benefit,
    )?;
    run.counters.jvp_calls += probe_jvps;
    run.receipt.probe_jvp_calls += probe_jvps;
    run.receipt.skew_ratio = nonnorm;
    run.receipt.pc_contraction_benefit = pc_benefit;
    Ok((dec, run))
}

/// Execute `F05` deterministic portfolio on a matrix-free `OdeProblem` with full probe
/// accounting and transactional fallback to `protected_jf_rodas5p`.
///
/// Any route outside the matrix-free set (`F01G3FrgHybrid`, `G3CompositeProj8Poly1`,
/// `ProtectedJfRodas5p`) is explicitly clamped to `ProtectedJfRodas5p` in the returned
/// `F05PortfolioDecision` so `decision.route` ALWAYS matches the actually executed solver.
#[allow(clippy::too_many_arguments)]
pub fn run_f05_matrix_free_portfolio(
    ode: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    adaptive: AdaptiveStepConfig,
    schedule: OutputSchedule,
    j_diag: Option<&[f64]>,
    theta_pc: f64,
    stiffness_quotient: f64,
    nonnormality_indicator: f64,
    pc_contraction_benefit: f64,
) -> CoreResult<(F05PortfolioDecision, CompositePortfolioRun)> {
    if ode.dimension == 0
        || y0.len() != ode.dimension
        || j_diag.is_some_and(|d| d.len() != ode.dimension)
    {
        return Err(CoreError::Dimension(
            "invalid F05 portfolio dimension".into(),
        ));
    }
    let profile = ProblemStructureProfile {
        dimension: ode.dimension,
        bandwidth: None,
        has_mass: false,
        mass_singular: false,
        has_preconditioner: j_diag.is_some(),
        has_dense_output: false,
        has_events: false,
        rtol: adaptive.rtol,
        stiffness_quotient,
        nonnormality_indicator,
        pc_contraction_benefit,
    };
    let mut decision = select_f05_deterministic_route(&profile);
    if !matches!(
        decision.route,
        DeterministicPortfolioRoute::F01G3FrgHybrid
            | DeterministicPortfolioRoute::G3CompositeProj8Poly1
            | DeterministicPortfolioRoute::ProtectedJfRodas5p
    ) {
        decision.route = DeterministicPortfolioRoute::ProtectedJfRodas5p;
        decision.reason = "clamped_to_matrix_free_protected_jf_rodas5p";
    }
    let make_pc = || -> CoreResult<Option<Box<dyn StagePreconditioner>>> {
        match j_diag {
            Some(d) => Ok(Some(Box::new(DiagonalShiftPreconditioner::new(
                d.to_vec(),
                theta_pc,
            )?))),
            None => Ok(None),
        }
    };
    let cfg = CompositePortfolioConfig::default();

    let run = match decision.route {
        DeterministicPortfolioRoute::F01G3FrgHybrid => {
            let f01_cfg = F01G3FrgHybridConfig::hybrid_balanced();
            let f01_res = solve_f01_g3_frg_hybrid(
                ode,
                t_span,
                y0,
                adaptive.clone(),
                schedule.clone(),
                make_pc()?,
                &f01_cfg,
            )?;
            if f01_res.success {
                CompositePortfolioRun {
                    t: f01_res.t,
                    y: f01_res.y,
                    success: true,
                    message: format!("f05_via_{}", f01_res.active_kernel),
                    counters: f01_res.counters,
                    attempts: f01_res.attempts,
                    accepted_steps: f01_res.accepted_steps,
                    rejected_steps: f01_res.rejected_steps,
                    pc_preps: f01_res.pc_preps,
                    pc_apps: f01_res.pc_apps,
                    poly_steps: f01_res.poly_steps,
                    projection_hits: f01_res.projection_hits,
                    restarts: f01_res.restarts,
                    critical_depth_median: 8,
                    fallback_steps: 0,
                    receipt: crate::composite_portfolio::PortfolioProbeReceipt {
                        candidate: "f05_structured_deterministic_portfolio_v3",
                        selected_route: f01_res.active_kernel,
                        alpha_hat: 0.0,
                        eta_pc: 0.0,
                        skew_ratio: nonnormality_indicator,
                        pc_contraction_benefit,
                        pc_abstained: false,
                        deterministic_routing: true,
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
                    },
                }
            } else {
                // Transactional fallback to protected_jf_rodas5p preserving full failed-fast work
                decision.route = DeterministicPortfolioRoute::ProtectedJfRodas5p;
                decision.reason = "f01_lane_failed_transactional_fallback";
                let mut fb_ws = CompositePortfolioWorkspace::new(
                    ode,
                    CompositePortfolioCandidate::ProtectedJfRodas5p,
                    None,
                    cfg,
                )?;
                let mut fb = fb_ws.integrate_observed(ode, t_span, y0, &adaptive, &schedule)?;
                fb.counters.rhs_evaluations += f01_res.counters.rhs_evaluations;
                fb.counters.jvp_calls += f01_res.counters.jvp_calls;
                fb.pc_apps += f01_res.pc_apps;
                fb.pc_preps += f01_res.pc_preps;
                fb.fallback_steps = fb.accepted_steps;
                fb.receipt.fallback_triggered = true;
                fb.receipt.fallback_reason = "f01_lane_failed_transactional_fallback";
                fb.receipt.failed_fast_jvp_calls = f01_res.counters.jvp_calls;
                fb.receipt.failed_fast_rhs_calls = f01_res.counters.rhs_evaluations;
                fb.receipt.failed_fast_pc_calls = f01_res.pc_apps;
                fb
            }
        }
        DeterministicPortfolioRoute::G3CompositeProj8Poly1 => {
            let mut ws = CompositePortfolioWorkspace::new(
                ode,
                CompositePortfolioCandidate::G3CompositeProj8Poly1,
                make_pc()?,
                cfg,
            )?;
            ws.integrate_observed(ode, t_span, y0, &adaptive, &schedule)?
        }
        _ => {
            let mut ws = CompositePortfolioWorkspace::new(
                ode,
                CompositePortfolioCandidate::ProtectedJfRodas5p,
                None,
                cfg,
            )?;
            ws.integrate_observed(ode, t_span, y0, &adaptive, &schedule)?
        }
    };
    Ok((decision, run))
}

// ============================================================================
// F06: Zero-Allocation Band-to-Dense Scratch Workspace & Support-Aware Mass
// ============================================================================

/// Opt-in scratch with two explicitly distinct layouts. The scratch is cleared
/// on every fill. Only the active entries of the dense output are overwritten.
/// The consumer may still allocate or copy the returned slice.
pub struct PreallocatedBandDenseWorkspace {
    n: usize,
    lower: usize,
    upper: usize,
    band_scratch: Vec<f64>,
    dense_data: Vec<f64>,
}

impl PreallocatedBandDenseWorkspace {
    pub fn new(n: usize, lower: usize, upper: usize) -> CoreResult<Self> {
        if n == 0 || lower >= n || upper >= n {
            return Err(CoreError::InvalidInput(
                "invalid band geometry for PreallocatedBandDenseWorkspace".into(),
            ));
        }
        let (band_len, dense_len) = Self::lengths(n, lower, upper)?;
        Ok(Self {
            n,
            lower,
            upper,
            band_scratch: vec![0.0; band_len],
            dense_data: vec![0.0; dense_len],
        })
    }

    fn lengths(n: usize, lower: usize, upper: usize) -> CoreResult<(usize, usize)> {
        let invalid = || CoreError::InvalidInput("invalid band workspace dimensions".into());
        if n == 0 || lower >= n || upper >= n {
            return Err(invalid());
        }
        let width = lower
            .checked_add(upper)
            .and_then(|w| w.checked_add(1))
            .ok_or_else(invalid)?;
        let size = |w| {
            n.checked_mul(w)
                .filter(|&k| k <= isize::MAX as usize / size_of::<f64>())
                .ok_or_else(invalid)
        };
        Ok((size(width)?, size(n)?))
    }

    /// Public Jacobian::banded row layout. Padding is never consumed.
    /// Missing entries inside the band are zero, including after a failed fill.
    pub fn assemble_from_facade_band<F>(
        &mut self,
        t: f64,
        y: &[f64],
        mut fill: F,
    ) -> CoreResult<&[f64]>
    where
        F: FnMut(f64, &[f64], &mut [f64]) -> CoreResult<()>,
    {
        let n = self.n;
        if !t.is_finite() || y.len() != n || !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::InvalidInput("invalid band input".into()));
        }
        let width = self.lower + self.upper + 1;
        self.band_scratch.fill(0.0);
        fill(t, y, &mut self.band_scratch)?;
        for i in 0..n {
            let lo = i.saturating_sub(self.lower);
            let hi = (i + self.upper + 1).min(n);
            let start = i * width + (lo + self.lower - i);
            let row = &self.band_scratch[start..start + (hi - lo)];
            if !row.iter().all(|v| v.is_finite()) {
                return Err(CoreError::NonFinite("nonfinite active band entry".into()));
            }
            self.dense_data[i * n + lo..i * n + hi].copy_from_slice(row);
        }
        Ok(&self.dense_data)
    }

    /// Historical diagonal-major packed layout. Index (upper + i - j) * n + j.
    /// For the public band callback use Self::assemble_from_facade_band.
    pub fn assemble_from_band_fill<F>(
        &mut self,
        t: f64,
        y: &[f64],
        mut fill: F,
    ) -> CoreResult<&[f64]>
    where
        F: FnMut(f64, &[f64], &mut [f64]) -> CoreResult<()>,
    {
        let n = self.n;
        let lower = self.lower;
        let upper = self.upper;
        self.band_scratch.fill(0.0);
        fill(t, y, &mut self.band_scratch)?;
        if !self.band_scratch.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "banded Jacobian fill produced non-finite value".into(),
            ));
        }
        for j in 0..n {
            let i_start = j.saturating_sub(upper);
            let i_end = (j + lower + 1).min(n);
            for i in i_start..i_end {
                let band_row = upper + i - j;
                self.dense_data[i * n + j] = self.band_scratch[band_row * n + j];
            }
        }
        Ok(&self.dense_data)
    }

    /// Historical packed-layout allocating reference for bitwise parity
    /// and allocation regression benchmarking.
    pub fn reference_allocating_band_as_dense<F>(
        n: usize,
        lower: usize,
        upper: usize,
        t: f64,
        y: &[f64],
        mut fill: F,
    ) -> CoreResult<Vec<f64>>
    where
        F: FnMut(f64, &[f64], &mut [f64]) -> CoreResult<()>,
    {
        let (band_len, _) = Self::lengths(n, lower, upper)?;
        let mut values = vec![0.0; band_len];
        fill(t, y, &mut values)?;
        let mut dense = vec![0.0; n * n];
        for j in 0..n {
            let i_start = j.saturating_sub(upper);
            let i_end = (j + lower + 1).min(n);
            for i in i_start..i_end {
                let band_row = upper + i - j;
                dense[i * n + j] = values[band_row * n + j];
            }
        }
        Ok(dense)
    }

    pub fn dense_slice(&self) -> &[f64] {
        &self.dense_data
    }
}

/// Safety-preserving `H30` Mass multi-RHS wrapper: delegates factorization and verified
/// solving directly to `MassDenseLuClient` so 100% of `H20/H21/H22/H30` nonfinite,
/// cancellation, row-span, and Schur iterative-refinement guards remain intact while
/// avoiding per-step scratch reallocation across repeated RHS solves.
pub struct SupportAwareMassWorkspace {
    client: MassDenseLuClient,
    n: usize,
}

impl SupportAwareMassWorkspace {
    pub fn new(mass: &DenseMatrix) -> CoreResult<Self> {
        let n = mass.nrows();
        let client = MassDenseLuClient::new(n, mass.as_slice())?;
        Ok(Self { client, n })
    }

    pub fn linearize_and_factor(
        &mut self,
        ode: &OdeProblem,
        t: f64,
        y: &[f64],
        inv_h_gamma: f64,
    ) -> CoreResult<WorkCounters> {
        let mut counters = WorkCounters::default();
        self.client.linearize(ode, t, y, &mut counters)?;
        self.client.factor(inv_h_gamma, &mut counters)?;
        Ok(counters)
    }

    pub fn solve_batch_in_place(
        &mut self,
        rhs_batch: &mut [&mut [f64]],
    ) -> CoreResult<WorkCounters> {
        let mut counters = WorkCounters::default();
        for rhs in rhs_batch {
            if rhs.len() != self.n {
                return Err(CoreError::Dimension(
                    "SupportAwareMassWorkspace RHS length mismatch".into(),
                ));
            }
            self.client.solve_in_place(rhs, &mut counters)?;
        }
        Ok(counters)
    }
}

// ============================================================================
// F07: Spatial–Temporal Opt-In r=2 Co-Design Runner (Frozen r=1 Untouched)
// ============================================================================

/// Summary receipt for `F07` opt-in `mol::v2_r2` spatial–temporal co-design experiments.
#[derive(Clone, Debug, Serialize)]
pub struct F07SpatiotemporalReport {
    pub problem_id: String,
    pub spatial_operator: &'static str,
    pub radius: usize,
    pub temporal_method: String,
    pub dimension: usize,
    pub nsd_certified: bool,
    pub weighted_l2_error: f64,
    pub mass_conservation_drift: f64,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub rhs_evals: u64,
    pub jvp_evals: u64,
    pub pc_apps: u64,
    pub success: bool,
}

/// Run `F07` opt-in `r=2` 1D periodic `CartesianLaplacian4Sbp` heat diffusion (`u_t = nu u_xx`)
/// coupled with `ProtectedJfRodas5p`, `G3CompositeProj8Poly1`, `F01 G3FrgHybridCurrentW`,
/// or `F03 RosImex43LStableSA` (with `LinePentadiagonalPreconditioner` and NSD certification).
pub fn run_f07_r2_cartesian_codesign(
    nx: usize,
    nu: f64,
    t_end: f64,
    rtol: f64,
    method: &str,
) -> CoreResult<F07SpatiotemporalReport> {
    let op = CartesianLaplacian4Sbp::line(nx, 1.0, nu, Boundary::Periodic)?;
    let nsd_ok = certify_weighted_self_adjoint_nsd(&op).is_ok();
    let weights = op.structure().weights().to_vec();
    let n = op.dimension();
    let dx = 1.0 / (nx as f64);
    let k = 2.0 * std::f64::consts::PI;
    // Exact discrete eigenvalue of periodic 4th-order central SBP Laplacian (M1 - M1^2/12):
    // M1 eigenvalue for mode k is -4 sin^2(k dx / 2) / dx^2
    let s = (0.5 * k * dx).sin();
    let lam1 = -4.0 * s * s / (dx * dx);
    let lam_discrete = nu * (lam1 - (dx * dx / 12.0) * lam1 * lam1);

    let y0: Vec<f64> = (0..n)
        .map(|i| 1.0 + (k * (i as f64 + 0.5) * dx).cos())
        .collect();
    let y_exact: Vec<f64> = (0..n)
        .map(|i| 1.0 + (lam_discrete * t_end).exp() * (k * (i as f64 + 0.5) * dx).cos())
        .collect();
    let init_mass: f64 = y0.iter().zip(&weights).map(|(u, w)| u * w).sum();

    let op_arc = Arc::new(op);
    let op_dyn: Arc<dyn MolOperator> = op_arc.clone();
    let ode = rodas5p_integrators::mol::ode_problem(op_dyn)?;
    let sched = OutputSchedule::new(vec![0.0, t_end])?;

    let adaptive = AdaptiveStepConfig {
        rtol,
        atol: rtol * 1.0e-3,
        ..Default::default()
    };

    let (yf, ok, acc, rej, rhs_c, jvp_c, pc_c) = match method {
        "protected_jf_rodas5p" => {
            let mut ws = CompositePortfolioWorkspace::new(
                &ode,
                CompositePortfolioCandidate::ProtectedJfRodas5p,
                None,
                CompositePortfolioConfig::default(),
            )?;
            let res = ws.integrate_observed(&ode, (0.0, t_end), &y0, &adaptive, &sched)?;
            (
                res.y.last().cloned().unwrap_or_default(),
                res.success,
                res.accepted_steps,
                res.rejected_steps,
                res.counters.rhs_evaluations,
                res.counters.jvp_calls,
                res.pc_apps,
            )
        }
        "g3_composite_proj8_poly1_line_penta" => {
            let pc = Box::new(MolLineStagePreconditioner::pentadiagonal_linear(
                op_arc.as_ref(),
                0,
            )?);
            let mut ws = CompositePortfolioWorkspace::new(
                &ode,
                CompositePortfolioCandidate::G3CompositeProj8Poly1,
                Some(pc),
                CompositePortfolioConfig::default(),
            )?;
            let res = ws.integrate_observed(&ode, (0.0, t_end), &y0, &adaptive, &sched)?;
            (
                res.y.last().cloned().unwrap_or_default(),
                res.success,
                res.accepted_steps,
                res.rejected_steps,
                res.counters.rhs_evaluations,
                res.counters.jvp_calls,
                res.pc_apps,
            )
        }
        "f01_g3_frg_hybrid_line_penta" => {
            let pc = Box::new(MolLineStagePreconditioner::pentadiagonal_linear(
                op_arc.as_ref(),
                0,
            )?);
            let res = solve_f01_g3_frg_hybrid(
                &ode,
                (0.0, t_end),
                &y0,
                adaptive,
                sched,
                Some(pc),
                &F01G3FrgHybridConfig::hybrid_balanced(),
            )?;
            (
                res.y.last().cloned().unwrap_or_default(),
                res.success,
                res.accepted_steps,
                res.rejected_steps,
                res.counters.rhs_evaluations,
                res.counters.jvp_calls,
                res.pc_apps,
            )
        }
        "f01_g3_frg_hybrid_line_spd" => {
            let pre = LineLowOrderSpdPreconditioner::for_cartesian_op(op_arc.as_ref(), 0)?;
            let pc = Box::new(MolLineStagePreconditioner::low_order_spd(pre));
            let res = solve_f01_g3_frg_hybrid(
                &ode,
                (0.0, t_end),
                &y0,
                adaptive,
                sched,
                Some(pc),
                &F01G3FrgHybridConfig::hybrid_balanced(),
            )?;
            (
                res.y.last().cloned().unwrap_or_default(),
                res.success,
                res.accepted_steps,
                res.rejected_steps,
                res.counters.rhs_evaluations,
                res.counters.jvp_calls,
                res.pc_apps,
            )
        }
        "wcg_direct_probe" => {
            let mut wcg = WeightedCgWorkspace::for_operator(op_arc.as_ref())?;
            let mut x = vec![0.0_f64; n];
            let shift = 10.0;
            let report = wcg.solve(
                op_arc.as_ref(),
                shift,
                &y0,
                &mut x,
                WeightedCgOptions::new(1.0e-12, 2000),
                None,
            )?;
            let mut err_sq = 0.0_f64;
            for i in 0..n {
                let x_ex = 1.0 / shift + (k * (i as f64 + 0.5) * dx).cos() / (shift - lam_discrete);
                let d = x[i] - x_ex;
                err_sq += weights[i] * d * d;
            }
            return Ok(F07SpatiotemporalReport {
                problem_id: format!("r2_cartesian_sbp4_wcg_n{nx}"),
                spatial_operator: "CartesianLaplacian4Sbp(r=2)+WeightedCg",
                radius: 2,
                temporal_method: method.into(),
                dimension: n,
                nsd_certified: nsd_ok,
                weighted_l2_error: err_sq.sqrt(),
                mass_conservation_drift: 0.0,
                accepted_steps: report.iterations,
                rejected_steps: 0,
                rhs_evals: report.iterations as u64 + 1,
                jvp_evals: 0,
                pc_apps: 0,
                success: report.converged,
            });
        }
        _ => {
            return Err(CoreError::InvalidInput(format!(
                "unknown F07 temporal method: {method}"
            )));
        }
    };

    let mut err_sq = 0.0_f64;
    let mut final_mass = 0.0_f64;
    for i in 0..n {
        let d = yf[i] - y_exact[i];
        err_sq += weights[i] * d * d;
        final_mass += weights[i] * yf[i];
    }
    Ok(F07SpatiotemporalReport {
        problem_id: format!("r2_cartesian_sbp4_heat_n{nx}"),
        spatial_operator: "CartesianLaplacian4Sbp(r=2)",
        radius: 2,
        temporal_method: method.into(),
        dimension: n,
        nsd_certified: nsd_ok,
        weighted_l2_error: err_sq.sqrt(),
        mass_conservation_drift: (final_mass - init_mass).abs(),
        accepted_steps: acc,
        rejected_steps: rej,
        rhs_evals: rhs_c,
        jvp_evals: jvp_c,
        pc_apps: pc_c,
        success: ok,
    })
}

/// Touchpoint smoke helper verifying `SphereLaplacian4Fv` (`r=2`) NSD certification and
/// constant nullspace preservation without altering frozen `r=1` operators.
pub fn verify_f07_r2_sphere_nsd(n_lat: usize, n_lon: usize) -> CoreResult<(usize, bool, f64)> {
    let grid = SphereGrid::new(n_lat, n_lon, 1.0)?;
    let op = SphereLaplacian4Fv::new(grid, 0.05)?;
    let nsd_ok = certify_weighted_self_adjoint_nsd(&op).is_ok();
    let n = op.dimension();
    let ones = vec![1.0_f64; n];
    let mut out = vec![0.0_f64; n];
    op.apply_into(0.0, &ones, &mut out)?;
    let const_null_defect = out.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    Ok((n, nsd_ok, const_null_defect))
}

/// Helper verifying `Dopri5::solve` compatibility for `F05` non-stiff baselines without
/// altering `solve.rs`.
pub fn solve_explicit_dopri5_baseline(
    n: usize,
    rhs: impl Fn(f64, &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync + 'static,
    t_span: (f64, f64),
    y0: &[f64],
    rtol: f64,
    atol: f64,
) -> Result<crate::ExplicitSolution, crate::ExplicitSolveError> {
    let problem = Problem::new(n, rhs);
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        ..Default::default()
    };
    Dopri5::solve(&problem, t_span, y0, &opts)
}

/// Helper verifying `Rodas5p::solve` with `WFilteredEnforce` dense output for baseline parity.
#[allow(clippy::too_many_arguments)]
pub fn solve_rodas5p_dense_baseline(
    n: usize,
    rhs: impl Fn(f64, &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync + 'static,
    jac: impl Fn(f64, &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync + 'static,
    t_span: (f64, f64),
    y0: &[f64],
    rtol: f64,
    atol: f64,
    dense_output: bool,
) -> Result<crate::Solution, crate::SolveError> {
    let problem = Problem::new(n, rhs).jacobian(Jacobian::dense(jac));
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        dense_output,
        interior_error: if dense_output {
            InteriorError::WFilteredEnforce
        } else {
            InteriorError::Off
        },
        ..Default::default()
    };
    Rodas5p::solve(&problem, t_span, y0, &opts)
}
