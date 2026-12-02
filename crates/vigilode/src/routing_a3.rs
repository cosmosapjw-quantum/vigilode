//! Opt-in explicit causal routing consumer and accepted-state transaction
//! abstention for Track A3.
//!
//! This module implements [`solve_routed_causal`] and
//! [`solve_routed_causal_with_workspace`] (exposed via [`crate::VigilODE`])
//! without altering the default routing or behavior of [`crate::Rodas5p::solve`],
//! [`crate::VigilODE::solve`], [`crate::VigilODE::solve_sparse`],
//! [`crate::VigilODE::solve_method`], or [`crate::MethodRegistry`].

use std::f64::consts::{PI, TAU};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::frg_connection::{
    ChamberDecision, ChamberMarginCertificate, estimate_pencil_contraction_from_vectors,
};
use rodas5p_core::{SparseLuPath, WorkCounters};
use rodas5p_integrators::{
    FrgCurrentWConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, MfStageSolvePolicy, Stage0ProbeReceipt,
};
use rodas5p_krylov::ResidualAccounting;
use serde::Serialize;

use crate::coloring::{SparsityPattern, coloring_is_valid};
use crate::events::Direction;
use crate::imex_spatial::ImexSolution;
use crate::routing_a1::A1Geometry;
use crate::routing_a2::{
    A2BackendArm, A2CandidatePolicy, A2ProbeInput, PreparedSparseCache, probe_ode_from_problem,
};
use crate::solution::Extension;
use crate::spatial::{
    DiffusionGrid, SeparableMode, SeparablePreconditioner, SeparableStages, SpatialRows,
};
use crate::{
    Atol, CallbackError, CallbackWork, FailureReason, FiniteDifferenceWork, InteriorError,
    Jacobian, Options, Problem, Rodas5p, Solution, SolveError, Status, Unsupported, VigilODE,
    WorkRecord,
};

/// Execution arm selected by the Track A3 causal router.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum A3SelectedArm {
    /// Protected baseline (`Rodas5p::solve`, banded when banded or MatrixFree Shipped).
    Rc2Banded,
    /// Prepared sparse direct LU reusing CSC/CPR/symbolic analysis across solves.
    SparseLuSymReuse,
    /// Cold sparse direct LU (`VigilODE::solve_sparse(..., FlopThreshold)`).
    SparseLuColdFlop,
    /// Structure-exact separable Fourier stages (`SeparableMode::Verified`, `PairedReal`).
    SeparableVerifiedPaired,
    /// Preconditioned matrix-free GMRES with spherical `LongitudeLinePreconditioner`.
    LongitudePcReuse,
    /// Unpreconditioned matrix-free GMRES (`ColumnTestedDoubling`).
    P2,
    /// Preconditioned matrix-free GMRES (`ReuseConfirmed`).
    PcReuse,
    /// Preconditioned matrix-free driver with bounded defect correction (`cap = 1`).
    S04Dc1,
    /// Unpreconditioned matrix-free GMRES with FRG CurrentW v2 projection and
    /// transpose-weighted stage tolerances (`FrgCurrentWConfig`).
    P2FrgCurrentW,
    /// Partitioned IMEX-Rosenbrock (`ARK4(3)6L[2]SA`) with separable spatial linear solver.
    RosImexSeparable,
}

impl A3SelectedArm {
    /// Canonical snake_case identifier used in CLI flags and JSON receipts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rc2Banded => "rc2_banded",
            Self::SparseLuSymReuse => "sparse_lu_sym_reuse",
            Self::SparseLuColdFlop => "sparse_lu_cold_flop",
            Self::SeparableVerifiedPaired => "separable_verified_paired",
            Self::LongitudePcReuse => "longitude_pc_reuse",
            Self::P2 => "p2",
            Self::PcReuse => "pc_reuse",
            Self::S04Dc1 => "s04_dc1",
            Self::P2FrgCurrentW => "p2_frg_current_w",
            Self::RosImexSeparable => "ros_imex_separable",
        }
    }
}

impl fmt::Display for A3SelectedArm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for A3SelectedArm {
    type Err = SolveError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "rc2_banded" => Ok(Self::Rc2Banded),
            "sparse_lu_sym_reuse" => Ok(Self::SparseLuSymReuse),
            "sparse_lu_cold_flop" => Ok(Self::SparseLuColdFlop),
            "separable_verified_paired" => Ok(Self::SeparableVerifiedPaired),
            "longitude_pc_reuse" => Ok(Self::LongitudePcReuse),
            "p2" => Ok(Self::P2),
            "pc_reuse" => Ok(Self::PcReuse),
            "s04_dc1" => Ok(Self::S04Dc1),
            "p2_frg_current_w" => Ok(Self::P2FrgCurrentW),
            "ros_imex_separable" => Ok(Self::RosImexSeparable),
            other => Err(SolveError::InvalidInput(format!(
                "unknown A3 selected arm `{other}`"
            ))),
        }
    }
}

/// Causal routing policy controlling feature extraction, probing, and abstention.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CausalRoutePolicy {
    /// Track A2 budgeted Candidate 1 (symbolic reuse + verified separable exit, no probe)
    /// paired with accepted-state transaction fallback.
    Cand1StaticTx,
    /// Track A2 budgeted Candidate 2 (symbolic reuse + verified separable exit +
    /// Attempt-1 Stage-0 reusable probe) paired with accepted-state transaction fallback.
    #[default]
    Cand2Stage0ProbeTx,
    /// Deterministic simple structural baseline without separator interval model or
    /// symbolic cache (control baseline for C1/C8).
    FixedSimpleRule,
    /// FRG Pencil-Defect Causal Router v2: deterministic 1-JVP pencil contraction
    /// certification (`ChamberMarginCertificate`), `P2FrgCurrentW` fallback, and
    /// `options.dense_output` support across all executed arms.
    FrgImexPencilTx,
}

impl CausalRoutePolicy {
    /// Canonical snake_case identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cand1StaticTx => "cand1_static_tx",
            Self::Cand2Stage0ProbeTx => "cand2_stage0_probe_tx",
            Self::FixedSimpleRule => "fixed_simple_rule",
            Self::FrgImexPencilTx => "frg_imex_pencil_tx",
        }
    }
}

impl fmt::Display for CausalRoutePolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CausalRoutePolicy {
    type Err = SolveError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "cand1_static_tx" | "a3_cand1_static_tx" => Ok(Self::Cand1StaticTx),
            "cand2_stage0_probe_tx" | "a3_cand2_stage0probe_tx" => Ok(Self::Cand2Stage0ProbeTx),
            "fixed_simple_rule" => Ok(Self::FixedSimpleRule),
            "frg_imex_pencil_tx" => Ok(Self::FrgImexPencilTx),
            other => Err(SolveError::InvalidInput(format!(
                "unknown causal route policy `{other}`"
            ))),
        }
    }
}

/// Causal derivative and assembly permission derived strictly from `Problem::jacobian`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutePermission {
    /// `Jacobian::FiniteDifference`: RHS-only finite differences (`Rc2Banded` only, 0 JVPs).
    RhsOnlyFd,
    /// `Jacobian::Jvp`: matrix-free JVP only (assembling `J` is forbidden).
    JvpMatrixFreeOnly,
    /// `Jacobian::SparseJvp`: declared sparsity pattern + JVP assembly permitted.
    DeclaredSparseJvpAssembly,
    /// `Jacobian::Banded`: declared band assembly (`Rc2Banded` only).
    DeclaredBandedAssembly,
    /// `Jacobian::Dense`: declared dense assembly (`Rc2Banded` only).
    DeclaredDenseAssembly,
}

impl RoutePermission {
    /// Canonical snake_case identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RhsOnlyFd => "rhs_only_fd",
            Self::JvpMatrixFreeOnly => "jvp_matrix_free_only",
            Self::DeclaredSparseJvpAssembly => "declared_sparse_jvp_assembly",
            Self::DeclaredBandedAssembly => "declared_banded_assembly",
            Self::DeclaredDenseAssembly => "declared_dense_assembly",
        }
    }
}

impl fmt::Display for RoutePermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Pre-solve feature inspection, symbolic setup, and Stage-0 probe cost record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct FeatureAndSetupCost {
    /// Number of declared structural nonzeros inspected (`0` when no pattern inspected).
    pub graph_edges_inspected: usize,
    /// True when an existing matching [`PreparedSparseCache`] was reused without rebuilding.
    pub symbolic_prep_reused: bool,
    /// Nanoseconds spent building symbolic LU (`0` when reused or not built).
    pub symbolic_setup_ns: u64,
    /// Approximate heap bytes retained by symbolic LU or probe receipt.
    pub retained_setup_bytes: usize,
    /// True when the Attempt-1 Stage-0 reusable probe executed.
    pub probe_executed: bool,
    /// Nanoseconds spent in the Stage-0 probe (`0` when skipped).
    pub probe_ns: u64,
    /// Exact work charged by the Stage-0 probe.
    pub probe_work: WorkRecord,
}

/// Result of the deterministic 1-JVP sampled directional pencil-defect screen
/// (`ProbeAdmitted` semantics backed by accepted-state transaction fallback, NOT an
/// operator-norm proof; see `FRG Part I Eq. 257` & `FRG Part II Eq. 289`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FrgPencilProbeReport {
    /// Representative step size `rep_h` at which the pencil shift `1 / (rep_h * gamma)` was evaluated.
    pub rep_h: f64,
    /// Sampled directional longitude preconditioner defect ratio `||D_lon^{-1} (D - D_lon) v||_2 / ||v||_2`, if evaluated.
    pub theta_lon_hi: Option<f64>,
    /// Longitude probe screen decision (`CertifiedFast` denotes `ProbeAdmitted`), if evaluated.
    pub lon_decision: Option<ChamberDecision>,
    /// Sampled directional separable preconditioner defect ratio `||D_sep^{-1} (D - D_sep) v||_2 / ||v||_2`, if evaluated.
    pub theta_sep_hi: Option<f64>,
    /// Separable probe screen decision (`CertifiedFast` denotes `ProbeAdmitted`), if evaluated.
    pub sep_decision: Option<ChamberDecision>,
}

/// Routing decision and permission record produced before execution.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RoutingDecision {
    /// Selected primary execution arm.
    pub arm: A3SelectedArm,
    /// Legal fallback arm for accepted-state transaction recovery (`None` when distinct
    /// fallback does not exist under [`RoutePermission`]).
    pub fallback_arm: Option<A3SelectedArm>,
    /// True when the cost-interval policy abstained to the baseline arm.
    pub abstained: bool,
    /// Human-readable decision rationale.
    pub reason: String,
    /// Feature inspection, symbolic setup, and probe cost accounting.
    pub feature_cost: FeatureAndSetupCost,
    /// Causal derivative/assembly permission enforced for the solve.
    pub permission: RoutePermission,
    /// FRG pencil-defect contraction probe report when [`CausalRoutePolicy::FrgImexPencilTx`]
    /// executed the deterministic 1-JVP contraction check.
    pub pencil_probe: Option<FrgPencilProbeReport>,
}

/// Per-attempt ledger entry recording one executed arm and its work/status.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RouteAttemptRecord {
    /// Zero-based attempt index (`0` = primary, `1` = fallback).
    pub attempt_index: usize,
    /// Arm executed on this attempt.
    pub arm: A3SelectedArm,
    /// Integration interval `(t_start, t_end)` handed to this attempt.
    pub span: (f64, f64),
    /// Outcome status of this attempt.
    pub status: Status,
    /// Accepted steps completed in this attempt.
    pub accepted_steps: usize,
    /// Rejected steps in this attempt.
    pub rejected_steps: usize,
    /// Step attempts in this attempt.
    pub attempts: usize,
    /// Exact work charged by this attempt (excluding probe work).
    pub work: WorkRecord,
}

/// Result returned by [`crate::VigilODE::solve_routed_causal`] and
/// [`crate::VigilODE::solve_routed_causal_with_workspace`].
#[derive(Clone, Debug, Serialize)]
pub struct CausalRoutedSolution {
    /// Merged endpoint solution (preserving `[t0, t_final]` clock and full counters).
    pub solution: Solution,
    /// Pre-solve routing decision, permission, and setup/probe cost record.
    pub decision: RoutingDecision,
    /// Ordered attempt ledger (`[primary]` or `[primary, fallback]`).
    pub attempt_ledger: Vec<RouteAttemptRecord>,
    /// True when accepted-state transaction fallback ran a second arm.
    pub fallback_triggered: bool,
    /// Total charged work across probe, primary attempt, and fallback attempt
    /// (equals `solution.stats.counters`).
    pub total_charged_work: WorkRecord,
}

/// Caller-supplied structural hints and opt-in operators for causal routing.
#[derive(Clone, Debug, Default)]
pub struct CausalRouteDescriptor<'a> {
    /// Structure-exact separable Fourier stage solver (requires [`SeparableMode::Verified`]).
    pub separable_stages: Option<&'a SeparableStages>,
    /// Constant-coefficient separable right preconditioner for matrix-free stages.
    pub separable_pc: Option<&'a SeparablePreconditioner>,
    /// Spherical grid and declared linear rate `(grid, rate)` for longitude-line preconditioning.
    pub longitude_pc: Option<(&'a DiffusionGrid, f64)>,
    /// Declared diffusion contrast `K >= 1.0`.
    pub declared_contrast: Option<f64>,
    /// Declared reaction strength `q_scale >= 0.0`.
    pub declared_q_scale: Option<f64>,
    /// Optional explicit CPR column colouring plan matching `SparseJvp` pattern.
    pub sparse_colouring: Option<&'a [usize]>,
    /// Optional spatial geometry hint (`CartesianDirichlet`, `CartesianPeriodic`, `Sphere`, etc.).
    pub geometry_hint: Option<A1Geometry>,
}

impl<'a> CausalRouteDescriptor<'a> {
    /// Empty descriptor with no declared operators or hints.
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach a verified separable stage solver.
    pub fn with_separable_stages(mut self, stages: &'a SeparableStages) -> Self {
        self.separable_stages = Some(stages);
        self
    }

    /// Attach a separable preconditioner.
    pub fn with_separable_pc(mut self, pc: &'a SeparablePreconditioner) -> Self {
        self.separable_pc = Some(pc);
        self
    }

    /// Attach a spherical diffusion grid and linear rate for longitude-line preconditioning.
    pub fn with_longitude_pc(mut self, grid: &'a DiffusionGrid, linear_rate: f64) -> Self {
        self.longitude_pc = Some((grid, linear_rate));
        self
    }

    /// Declare diffusion contrast `K >= 1.0`.
    pub fn with_declared_contrast(mut self, contrast: f64) -> Self {
        self.declared_contrast = Some(contrast);
        self
    }

    /// Declare reaction strength `q_scale >= 0.0`.
    pub fn with_declared_q_scale(mut self, q_scale: f64) -> Self {
        self.declared_q_scale = Some(q_scale);
        self
    }

    /// Attach an explicit compressed-JVP column colouring plan.
    pub fn with_sparse_colouring(mut self, colouring: &'a [usize]) -> Self {
        self.sparse_colouring = Some(colouring);
        self
    }

    /// Attach a spatial geometry hint.
    pub fn with_geometry_hint(mut self, geometry: A1Geometry) -> Self {
        self.geometry_hint = Some(geometry);
        self
    }
}

/// Reusable workspace for [`crate::VigilODE::solve_routed_causal_with_workspace`].
///
/// Owns an optional [`PreparedSparseCache`] keyed by `(n, nnz, pattern_fingerprint_hash)`
/// (plus structural equality) so reusing the workspace across a different sparsity pattern
/// rebuilds cleanly rather than reusing a stale symbolic factorization.
#[derive(Default)]
pub struct CausalRouteWorkspace {
    sparse_cache: Option<PreparedSparseCache>,
    pattern_key: Option<(usize, usize, u64)>,
    cached_pattern: Option<SparsityPattern>,
    cached_colouring: Option<Vec<usize>>,
    probe_v: Vec<f64>,
    probe_jv: Vec<f64>,
    probe_dv: Vec<f64>,
    probe_w: Vec<f64>,
    probe_defect: Vec<f64>,
}

impl CausalRouteWorkspace {
    /// Allocate an empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_probe_scratch(&mut self, n: usize) {
        if self.probe_v.len() != n {
            self.probe_v.resize(n, 0.0);
            self.probe_jv.resize(n, 0.0);
            self.probe_dv.resize(n, 0.0);
            self.probe_w.resize(n, 0.0);
            self.probe_defect.resize(n, 0.0);
        }
    }

    /// Drop any cached symbolic sparse LU factorization and pattern key.
    pub fn clear(&mut self) {
        self.sparse_cache = None;
        self.pattern_key = None;
        self.cached_pattern = None;
        self.cached_colouring = None;
    }

    /// True if a prepared sparse LU cache is currently retained.
    pub fn has_sparse_cache(&self) -> bool {
        self.sparse_cache.is_some()
    }

    /// Cached `(n, nnz, pattern_fingerprint_hash)` key, if any.
    pub fn pattern_key(&self) -> Option<(usize, usize, u64)> {
        self.pattern_key
    }

    /// Read-only access to the retained [`PreparedSparseCache`], if present.
    pub fn sparse_cache(&self) -> Option<&PreparedSparseCache> {
        self.sparse_cache.as_ref()
    }

    fn invalidate_if_mismatched(&mut self, pattern: &SparsityPattern, colouring: Option<&[usize]>) {
        let key = (
            pattern.n(),
            pattern.nnz(),
            pattern_fingerprint_hash(pattern),
        );
        let matches = self.sparse_cache.is_some()
            && self.pattern_key == Some(key)
            && self.cached_pattern.as_ref() == Some(pattern)
            && self.cached_colouring.as_deref() == colouring;
        if !matches {
            self.clear();
        }
    }

    fn ensure_sparse_cache(
        &mut self,
        pattern: &SparsityPattern,
        lu_path: SparseLuPath,
        colouring: Option<&[usize]>,
    ) -> Result<(bool, u64, usize), SolveError> {
        self.invalidate_if_mismatched(pattern, colouring);
        if let Some(cache) = self.sparse_cache.as_ref() {
            return Ok((true, 0, cache.retained_bytes()));
        }
        let cache = match colouring {
            Some(c) => PreparedSparseCache::with_colouring(pattern, lu_path, c)?,
            None => PreparedSparseCache::new(pattern, lu_path)?,
        };
        let setup_ns = cache.prepare_ns();
        let retained = cache.retained_bytes();
        let key = (
            pattern.n(),
            pattern.nnz(),
            pattern_fingerprint_hash(pattern),
        );
        self.pattern_key = Some(key);
        self.cached_pattern = Some(pattern.clone());
        self.cached_colouring = colouring.map(|c| c.to_vec());
        self.sparse_cache = Some(cache);
        Ok((false, setup_ns, retained))
    }
}

/// Deterministic 64-bit FNV-1a fingerprint over `(n, nnz)` and every row's column list.
pub fn pattern_fingerprint_hash(pattern: &SparsityPattern) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let mix = |mut h: u64, val: u64| -> u64 {
        for b in val.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(FNV_PRIME);
        }
        h
    };
    let mut h = FNV_OFFSET;
    h = mix(h, pattern.n() as u64);
    h = mix(h, pattern.nnz() as u64);
    for i in 0..pattern.n() {
        h = mix(h, 0xff00_0000_0000_0000 ^ (i as u64));
        for &c in pattern.row(i) {
            h = mix(h, c as u64);
        }
    }
    h
}

/// Execute Track A3 causal routing with a temporary workspace.
pub fn solve_routed_causal(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    policy: CausalRoutePolicy,
    descriptor: &CausalRouteDescriptor<'_>,
) -> Result<CausalRoutedSolution, SolveError> {
    let mut workspace = CausalRouteWorkspace::new();
    solve_routed_causal_with_workspace(
        problem,
        span,
        y0,
        options,
        policy,
        descriptor,
        &mut workspace,
    )
}

/// Execute Track A3 causal routing reusing `workspace` across calls.
pub fn solve_routed_causal_with_workspace(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    policy: CausalRoutePolicy,
    descriptor: &CausalRouteDescriptor<'_>,
    workspace: &mut CausalRouteWorkspace,
) -> Result<CausalRoutedSolution, SolveError> {
    let permission = validate_causal_request(problem, span, y0, options, descriptor, policy)?;

    if let Jacobian::SparseJvp { pattern, .. } = &problem.jacobian {
        workspace.invalidate_if_mismatched(pattern, descriptor.sparse_colouring);
    } else {
        workspace.clear();
    }

    let (mut decision, probe_receipt) = decide_route(
        problem, span, y0, options, policy, descriptor, permission, workspace,
    )?;
    let probe_work = decision.feature_cost.probe_work;

    let (wrapped_primary, primary_cb_counts) = wrap_problem_with_counters(problem);
    // Guard optimistic `SeparableVerifiedPaired` against step-size chattering when
    // a nonseparable reaction activates mid-trajectory: cap the first phase to a
    // bounded trial budget `sep_cap` whenever a legal fallback exists and `max_steps >= 64`.
    // If `sep_cap` is reached with zero `Verified` linear-solve failures, seamlessly
    // continue `SeparableVerifiedPaired` for the remaining budget; if `linear_solve_failures > 0`,
    // hand off to the accepted-state transaction fallback without wasting `max_steps`.
    let sep_guarded = matches!(decision.arm, A3SelectedArm::SeparableVerifiedPaired)
        && decision.fallback_arm.is_some()
        && options.max_steps >= 64;
    let primary_opts = if sep_guarded {
        let sep_cap = (options.max_steps / 5).clamp(32, 256);
        Options {
            max_steps: sep_cap,
            ..options.clone()
        }
    } else {
        options.clone()
    };
    let mut primary_res = execute_arm(
        &wrapped_primary,
        span,
        y0,
        &primary_opts,
        decision.arm,
        descriptor,
        workspace,
        probe_receipt,
    );
    let mut sep_chatter_fallback = false;
    if sep_guarded && let Ok(sol_first) = primary_res {
        if matches!(
            sol_first.status,
            Status::Failed(FailureReason::MaxStepsReached { .. })
        ) {
            let t_mid = sol_first.t.last().copied().unwrap_or(span.0);
            let y_mid = sol_first.y.last().cloned().unwrap_or_else(|| y0.to_vec());
            let rem_sep = options.max_steps.saturating_sub(sol_first.stats.attempts);
            if sol_first.stats.counters.linear_solve_failures > 0 {
                sep_chatter_fallback = true;
                primary_res = Ok(sol_first);
            } else if t_mid < span.1 && rem_sep > 0 {
                // Legitimate long separable trajectory with zero verified residual refusals:
                // continue on SeparableVerifiedPaired with the full remaining step budget.
                let cont_opts = Options {
                    max_steps: rem_sep,
                    ..options.clone()
                };
                match execute_arm(
                    &wrapped_primary,
                    (t_mid, span.1),
                    &y_mid,
                    &cont_opts,
                    decision.arm,
                    descriptor,
                    workspace,
                    None,
                ) {
                    Ok(sol_cont) => {
                        let first_work = sol_first.stats.counters;
                        let merged_sep = merge_endpoint_solution(
                            problem,
                            span,
                            y0,
                            options,
                            &WorkRecord::default(),
                            Some(&sol_first),
                            &first_work,
                            sol_cont,
                        );
                        primary_res = Ok(merged_sep);
                    }
                    Err(e) => {
                        primary_res = Err(e);
                    }
                }
            } else {
                primary_res = Ok(sol_first);
            }
        } else {
            primary_res = Ok(sol_first);
        }
    }

    let (
        primary_sol_opt,
        primary_status,
        primary_attempts,
        primary_accepted,
        primary_rejected,
        primary_work,
        t_acc,
        y_acc,
        trigger_fallback,
    ) = match primary_res {
        Ok(sol) => {
            let t_acc = sol.t.last().copied().unwrap_or(span.0);
            let y_acc = sol.y.last().cloned().unwrap_or_else(|| y0.to_vec());
            let should_fb = sep_chatter_fallback || should_trigger_fallback(&sol.status);
            let p_work = sol.stats.counters;
            let p_attempts = sol.stats.attempts;
            let p_acc = sol.stats.accepted_steps;
            let p_rej = sol.stats.rejected_steps;
            let p_status = sol.status.clone();
            (
                Some(sol),
                p_status,
                p_attempts,
                p_acc,
                p_rej,
                p_work,
                t_acc,
                y_acc,
                should_fb,
            )
        }
        Err(SolveError::Driver(msg)) => {
            if matches!(decision.arm, A3SelectedArm::SparseLuSymReuse) {
                workspace.clear();
            }
            let p_work = primary_cb_counts.to_work_record();
            let (fail_status, should_fb) = if primary_cb_counts.fatal_seen.load(Ordering::SeqCst) {
                let reason = match primary_cb_counts
                    .first_fatal
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                {
                    Some((callback, t, message)) => FailureReason::CallbackFailed {
                        callback,
                        t,
                        message,
                    },
                    None => FailureReason::CallbackFailed {
                        callback: crate::Callback::Rhs,
                        t: span.0,
                        message: msg,
                    },
                };
                (Status::Failed(reason), false)
            } else {
                (
                    Status::Failed(FailureReason::LinearSolveFailed { min_step: 0.0 }),
                    true,
                )
            };
            (
                None,
                fail_status,
                0,
                0,
                0,
                p_work,
                span.0,
                y0.to_vec(),
                should_fb,
            )
        }
        Err(other) => return Err(other),
    };

    let primary_record = RouteAttemptRecord {
        attempt_index: 0,
        arm: decision.arm,
        span: (span.0, t_acc),
        status: primary_status.clone(),
        accepted_steps: primary_accepted,
        rejected_steps: primary_rejected,
        attempts: primary_attempts,
        work: primary_work,
    };

    let remaining_steps = options.max_steps.saturating_sub(primary_attempts);
    if trigger_fallback
        && t_acc < span.1
        && remaining_steps > 0
        && let Some(fb_arm) = decision.fallback_arm
    {
        if matches!(fb_arm, A3SelectedArm::SparseLuSymReuse)
            && let Jacobian::SparseJvp { pattern, .. } = &problem.jacobian
            && !workspace.has_sparse_cache()
        {
            let (reused, setup_ns, retained) = workspace.ensure_sparse_cache(
                pattern,
                SparseLuPath::FlopThreshold,
                descriptor.sparse_colouring,
            )?;
            decision.feature_cost.symbolic_prep_reused = reused;
            decision.feature_cost.symbolic_setup_ns = decision
                .feature_cost
                .symbolic_setup_ns
                .saturating_add(setup_ns);
            decision.feature_cost.retained_setup_bytes =
                decision.feature_cost.retained_setup_bytes.max(retained);
            if decision.feature_cost.graph_edges_inspected == 0 {
                decision.feature_cost.graph_edges_inspected = pattern.nnz();
            }
        }

        let fb_opts = Options {
            max_steps: remaining_steps,
            ..options.clone()
        };
        let (wrapped_fb, fb_cb_counts) = wrap_problem_with_counters(problem);
        let fb_res = execute_arm(
            &wrapped_fb,
            (t_acc, span.1),
            &y_acc,
            &fb_opts,
            fb_arm,
            descriptor,
            workspace,
            None,
        );

        let fb_sol = match fb_res {
            Ok(s) => s,
            Err(SolveError::Driver(msg)) => {
                let fb_work = fb_cb_counts.to_work_record();
                let fb_status = if fb_cb_counts.fatal_seen.load(Ordering::SeqCst) {
                    let reason = match fb_cb_counts.first_fatal.lock().ok().and_then(|g| g.clone())
                    {
                        Some((callback, t, message)) => FailureReason::CallbackFailed {
                            callback,
                            t,
                            message,
                        },
                        None => FailureReason::CallbackFailed {
                            callback: crate::Callback::Rhs,
                            t: t_acc,
                            message: msg.clone(),
                        },
                    };
                    Status::Failed(reason)
                } else {
                    Status::Failed(FailureReason::LinearSolveFailed { min_step: 0.0 })
                };
                let fb_record = RouteAttemptRecord {
                    attempt_index: 1,
                    arm: fb_arm,
                    span: (t_acc, span.1),
                    status: fb_status.clone(),
                    accepted_steps: 0,
                    rejected_steps: 0,
                    attempts: 0,
                    work: fb_work,
                };
                if let Some(mut sol) = primary_sol_opt {
                    sol.status = fb_status;
                    sol.stats.counters =
                        add_work_record(&add_work_record(&probe_work, &primary_work), &fb_work);
                    sol.stats.driver_counters = add_work_record(
                        &add_work_record(&probe_work, &sol.stats.driver_counters),
                        &fb_work,
                    );
                    let total_charged_work = sol.stats.counters;
                    return Ok(CausalRoutedSolution {
                        solution: sol,
                        decision,
                        attempt_ledger: vec![primary_record, fb_record],
                        fallback_triggered: true,
                        total_charged_work,
                    });
                }
                return Err(SolveError::Driver(msg));
            }
            Err(other) => return Err(other),
        };

        let fb_final_t = fb_sol.t.last().copied().unwrap_or(t_acc);
        let fb_work = fb_sol.stats.counters;
        let fb_record = RouteAttemptRecord {
            attempt_index: 1,
            arm: fb_arm,
            span: (t_acc, fb_final_t),
            status: fb_sol.status.clone(),
            accepted_steps: fb_sol.stats.accepted_steps,
            rejected_steps: fb_sol.stats.rejected_steps,
            attempts: fb_sol.stats.attempts,
            work: fb_work,
        };

        let merged = merge_endpoint_solution(
            problem,
            span,
            y0,
            options,
            &probe_work,
            primary_sol_opt.as_ref(),
            &primary_work,
            fb_sol,
        );
        let total_charged_work = merged.stats.counters;
        return Ok(CausalRoutedSolution {
            solution: merged,
            decision,
            attempt_ledger: vec![primary_record, fb_record],
            fallback_triggered: true,
            total_charged_work,
        });
    }

    let final_sol = match primary_sol_opt {
        Some(mut sol) => {
            fold_probe_into_solution(&mut sol, &probe_work);
            sol
        }
        None => {
            // Primary returned Err(SolveError::Driver) and fallback was unavailable or not runnable.
            let mut empty_stats = Rodas5p::empty_stats(problem, options, span.0, y0);
            empty_stats.t_span = (span.0, span.0);
            empty_stats.counters = add_work_record(&probe_work, &primary_work);
            empty_stats.driver_counters = empty_stats.counters;
            let sol = Solution {
                t: vec![span.0],
                y: vec![y0.to_vec()],
                stats: empty_stats,
                status: primary_status,
                events: Vec::new(),
                splices: Vec::new(),
                extension: None,
            };
            let total_charged_work = sol.stats.counters;
            return Ok(CausalRoutedSolution {
                solution: sol,
                decision,
                attempt_ledger: vec![primary_record],
                fallback_triggered: false,
                total_charged_work,
            });
        }
    };

    let total_charged_work = final_sol.stats.counters;
    Ok(CausalRoutedSolution {
        solution: final_sol,
        decision,
        attempt_ledger: vec![primary_record],
        fallback_triggered: false,
        total_charged_work,
    })
}

fn should_trigger_fallback(status: &Status) -> bool {
    matches!(
        status,
        Status::Failed(
            FailureReason::LinearSolveFailed { .. }
                | FailureReason::StepSizeTooSmall { .. }
                | FailureReason::NonFinite { .. }
        )
    )
}

fn fold_probe_into_solution(sol: &mut Solution, probe_work: &WorkRecord) {
    if probe_work == &WorkRecord::default() {
        return;
    }
    sol.stats.counters = add_work_record(probe_work, &sol.stats.counters);
    sol.stats.driver_counters = add_work_record(probe_work, &sol.stats.driver_counters);
}

#[allow(clippy::too_many_arguments)]
fn merge_endpoint_solution(
    _problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    probe_work: &WorkRecord,
    primary_opt: Option<&Solution>,
    primary_work: &WorkRecord,
    mut fallback: Solution,
) -> Solution {
    let fb_final_t = fallback.t.last().copied().unwrap_or(span.0);
    let fb_final_y = fallback.y.last().cloned().unwrap_or_else(|| y0.to_vec());

    if options.dense_output {
        let merged_ext = Extension::merge(
            primary_opt.and_then(|p| p.extension.as_ref()),
            fallback.extension.as_ref(),
        );
        match &merged_ext {
            Some(Extension::Fast(segs)) => {
                fallback.t = segs.times().to_vec();
                fallback.y = (0..=segs.len()).map(|k| segs.state(k).to_vec()).collect();
            }
            _ => {
                fallback.t = if fb_final_t == span.0 && span.1 == span.0 {
                    vec![span.0]
                } else {
                    vec![span.0, fb_final_t]
                };
                fallback.y = if fallback.t.len() == 1 {
                    vec![y0.to_vec()]
                } else {
                    vec![y0.to_vec(), fb_final_y]
                };
            }
        }
        fallback.extension = merged_ext;
    } else {
        fallback.t = if fb_final_t == span.0 && span.1 == span.0 {
            vec![span.0]
        } else {
            vec![span.0, fb_final_t]
        };
        fallback.y = if fallback.t.len() == 1 {
            vec![y0.to_vec()]
        } else {
            vec![y0.to_vec(), fb_final_y]
        };
    }

    let (p_attempts, p_accepted, p_rejected, p_internal, p_clipped, p_driver_work, p_cb, p_fd) =
        if let Some(p) = primary_opt {
            (
                p.stats.attempts,
                p.stats.accepted_steps,
                p.stats.rejected_steps,
                p.stats.internal_steps,
                p.stats.output_clipped_steps,
                p.stats.driver_counters,
                p.stats.callbacks,
                p.stats.finite_difference,
            )
        } else {
            (
                0,
                0,
                0,
                0,
                0,
                *primary_work,
                CallbackWork::default(),
                FiniteDifferenceWork::default(),
            )
        };

    fallback.stats.t_span = span;
    fallback.stats.y0 = y0.to_vec();
    fallback.stats.options = options.clone();
    fallback.stats.adaptive.max_attempts = options.max_steps;
    fallback.stats.attempts = p_attempts.saturating_add(fallback.stats.attempts);
    fallback.stats.accepted_steps = p_accepted.saturating_add(fallback.stats.accepted_steps);
    fallback.stats.rejected_steps = p_rejected.saturating_add(fallback.stats.rejected_steps);
    fallback.stats.internal_steps = p_internal.saturating_add(fallback.stats.internal_steps);
    fallback.stats.output_clipped_steps =
        p_clipped.saturating_add(fallback.stats.output_clipped_steps);

    let fb_work = fallback.stats.counters;
    let fb_driver_work = fallback.stats.driver_counters;
    fallback.stats.counters = add_work_record(&add_work_record(probe_work, primary_work), &fb_work);
    fallback.stats.driver_counters = add_work_record(
        &add_work_record(probe_work, &p_driver_work),
        &fb_driver_work,
    );

    fallback.stats.callbacks.recoverable_errors = fallback
        .stats
        .callbacks
        .recoverable_errors
        .saturating_add(p_cb.recoverable_errors);
    fallback.stats.callbacks.fatal_errors = fallback
        .stats
        .callbacks
        .fatal_errors
        .saturating_add(p_cb.fatal_errors);
    fallback.stats.callbacks.short_circuited_calls = fallback
        .stats
        .callbacks
        .short_circuited_calls
        .saturating_add(p_cb.short_circuited_calls);
    fallback.stats.callbacks.short_circuited_rhs_calls = fallback
        .stats
        .callbacks
        .short_circuited_rhs_calls
        .saturating_add(p_cb.short_circuited_rhs_calls);

    fallback.stats.finite_difference.jacobian_builds = fallback
        .stats
        .finite_difference
        .jacobian_builds
        .saturating_add(p_fd.jacobian_builds);
    fallback.stats.finite_difference.rhs_calls = fallback
        .stats
        .finite_difference
        .rhs_calls
        .saturating_add(p_fd.rhs_calls);

    fallback
}

fn add_work_record(a: &WorkRecord, b: &WorkRecord) -> WorkRecord {
    let mut acc = WorkCounters::from(a);
    acc.accumulate(WorkCounters::from(b));
    WorkRecord::from(&acc)
}

fn validate_causal_request(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    descriptor: &CausalRouteDescriptor<'_>,
    policy: CausalRoutePolicy,
) -> Result<RoutePermission, SolveError> {
    let n = problem.dimension;
    if n == 0 {
        return Err(SolveError::InvalidInput(
            "problem dimension must be > 0".into(),
        ));
    }
    if y0.len() != n {
        return Err(SolveError::InvalidInput(format!(
            "y0 length {} does not match problem dimension {n}",
            y0.len()
        )));
    }
    if !y0.iter().all(|v| v.is_finite()) {
        return Err(SolveError::InvalidInput(
            "y0 contains non-finite values".into(),
        ));
    }
    if !span.0.is_finite() || !span.1.is_finite() || span.0 > span.1 {
        return Err(SolveError::InvalidInput(format!(
            "span ({:e}, {:e}) must be finite with t0 <= t1",
            span.0, span.1
        )));
    }
    if !options.rtol.is_finite() || options.rtol <= 0.0 {
        return Err(SolveError::InvalidInput(format!(
            "rtol must be finite and > 0.0, got {}",
            options.rtol
        )));
    }
    if !options.h0.is_finite() || options.h0 <= 0.0 {
        return Err(SolveError::InvalidInput(format!(
            "h0 must be finite and > 0.0, got {}",
            options.h0
        )));
    }
    if options.max_steps == 0 {
        return Err(SolveError::InvalidInput("max_steps must be > 0".into()));
    }
    match &options.atol {
        Atol::Scalar(a) => {
            if !a.is_finite() || *a <= 0.0 {
                return Err(SolveError::InvalidInput(format!(
                    "scalar atol must be finite and > 0.0, got {a}"
                )));
            }
        }
        Atol::Vector(v) => {
            if v.len() != n {
                return Err(SolveError::InvalidInput(format!(
                    "atol vector length {} does not match problem dimension {n}",
                    v.len()
                )));
            }
            if !v.iter().all(|a| a.is_finite() && *a > 0.0) {
                return Err(SolveError::InvalidInput(
                    "every vector atol entry must be finite and > 0.0".into(),
                ));
            }
        }
    }
    if problem.autonomous && problem.time_derivative.is_some() {
        return Err(SolveError::InvalidInput(
            "an autonomous problem cannot have a time_derivative".into(),
        ));
    }
    if problem
        .events
        .iter()
        .any(|e| e.direction == Direction::Touch)
    {
        return Err(SolveError::InvalidInput(
            "Touch requires a declared polynomial event".into(),
        ));
    }
    if let Some(m) = &problem.mass
        && (m.len() != n * n || !m.iter().all(|v| v.is_finite()))
    {
        return Err(SolveError::InvalidInput(
            "malformed mass matrix dimensions or non-finite entry".into(),
        ));
    }
    if let Some((l, u)) = problem.band
        && (l >= n || u >= n)
    {
        return Err(SolveError::InvalidInput(format!(
            "declared band ({l}, {u}) lies outside {n}x{n}"
        )));
    }
    if let Jacobian::Banded { lower, upper, .. } = &problem.jacobian {
        if *lower >= n || *upper >= n {
            return Err(SolveError::InvalidInput(format!(
                "Jacobian band ({lower}, {upper}) lies outside {n}x{n}"
            )));
        }
        if let Some(declared) = problem.band
            && declared != (*lower, *upper)
        {
            return Err(SolveError::InvalidInput(format!(
                "declared band {declared:?} differs from Jacobian band ({lower}, {upper})"
            )));
        }
    }
    if let Jacobian::SparseJvp { pattern, .. } = &problem.jacobian
        && pattern.n() != n
    {
        return Err(SolveError::InvalidInput(format!(
            "sparsity pattern dimension {} does not match problem dimension {n}",
            pattern.n()
        )));
    }

    let allow_dense = matches!(policy, CausalRoutePolicy::FrgImexPencilTx);
    // Refuse unsupported combinations (including Vector atol on Jvp) via Rodas5p::capabilities
    // before any user callback runs, except `FrgImexPencilTx` permits `options.dense_output == true`.
    if allow_dense && matches!(problem.jacobian, Jacobian::Jvp(_)) && problem.mass.is_none() {
        if matches!(options.atol, Atol::Vector(_)) {
            return Err(SolveError::Unsupported(
                Unsupported::VectorAtolOnMatrixFreeRoute,
            ));
        }
        if problem.band.is_some() {
            return Err(SolveError::Unsupported(
                Unsupported::BandDeclarationOnJvpProblem,
            ));
        }
    } else if allow_dense
        && matches!(problem.jacobian, Jacobian::SparseJvp { .. })
        && problem.mass.is_none()
    {
        if problem.band.is_some() {
            return Err(SolveError::Unsupported(
                Unsupported::SparsePolicyRequiresSparsePattern,
            ));
        }
        if options.dense_output
            && options.interior_error == InteriorError::Enforce
            && matches!(options.atol, Atol::Vector(_))
        {
            return Err(SolveError::Unsupported(
                Unsupported::VectorAtolOnSequentialRoute,
            ));
        }
    } else {
        Rodas5p::capabilities(problem, options).map_err(SolveError::Unsupported)?;
    }

    let is_sparse_jvp = matches!(problem.jacobian, Jacobian::SparseJvp { .. });
    if problem.mass.is_some() {
        return Err(SolveError::Unsupported(if is_sparse_jvp {
            Unsupported::SparsePolicyRequiresSparsePattern
        } else {
            Unsupported::MatrixFreePolicyRequiresJvpRoute
        }));
    }
    if !problem.events.is_empty() {
        return Err(SolveError::Unsupported(
            Unsupported::EventsWithoutDenseOutput,
        ));
    }
    if options.dense_output && !allow_dense {
        return Err(SolveError::Unsupported(if is_sparse_jvp {
            Unsupported::SparsePolicyRequiresSparsePattern
        } else {
            Unsupported::MatrixFreePolicyRequiresJvpRoute
        }));
    }
    if is_sparse_jvp && problem.band.is_some() {
        return Err(SolveError::Unsupported(
            Unsupported::SparsePolicyRequiresSparsePattern,
        ));
    }

    if let Some(stages) = descriptor.separable_stages {
        if stages.dimension() != n {
            return Err(SolveError::InvalidInput(format!(
                "separable_stages dimension {} does not match problem dimension {n}",
                stages.dimension()
            )));
        }
        if !matches!(stages.mode(), SeparableMode::Verified { .. }) {
            return Err(SolveError::InvalidInput(
                "causal router requires SeparableMode::Verified on separable_stages".into(),
            ));
        }
    }
    if let Some(pc) = descriptor.separable_pc
        && pc.dimension() != n
    {
        return Err(SolveError::InvalidInput(format!(
            "separable_pc dimension {} does not match problem dimension {n}",
            pc.dimension()
        )));
    }
    if let Some((grid, rate)) = descriptor.longitude_pc {
        if grid.dimension() != n {
            return Err(SolveError::InvalidInput(format!(
                "longitude_pc grid dimension {} does not match problem dimension {n}",
                grid.dimension()
            )));
        }
        if !rate.is_finite() {
            return Err(SolveError::InvalidInput(format!(
                "longitude_pc linear rate must be finite, got {rate}"
            )));
        }
        // Validate spherical geometry before any callback runs.
        let _ = grid.longitude_stage_preconditioner(SpatialRows::Serial)?;
    }
    if let Some(colours) = descriptor.sparse_colouring {
        if colours.len() != n {
            return Err(SolveError::InvalidInput(format!(
                "sparse_colouring length {} does not match problem dimension {n}",
                colours.len()
            )));
        }
        if let Jacobian::SparseJvp { pattern, .. } = &problem.jacobian {
            if colours.iter().any(|&c| c >= n) || !coloring_is_valid(pattern, colours) {
                return Err(SolveError::InvalidInput(
                    "invalid sparse_colouring for declared sparsity pattern".into(),
                ));
            }
            let count = 1 + colours.iter().copied().max().unwrap_or(0);
            let mut used = vec![false; count];
            for &g in colours {
                used[g] = true;
            }
            if used.iter().any(|&u| !u) {
                return Err(SolveError::InvalidInput(
                    "noncompact sparse_colouring group labels".into(),
                ));
            }
        }
    }
    if let Some(k) = descriptor.declared_contrast
        && (!k.is_finite() || k < 1.0)
    {
        return Err(SolveError::InvalidInput(format!(
            "declared_contrast must be finite and >= 1.0, got {k}"
        )));
    }
    if let Some(q) = descriptor.declared_q_scale
        && (!q.is_finite() || q < 0.0)
    {
        return Err(SolveError::InvalidInput(format!(
            "declared_q_scale must be finite and >= 0.0, got {q}"
        )));
    }
    if let Some(ref geom) = descriptor.geometry_hint {
        match geom {
            A1Geometry::CartesianDirichlet { shape } | A1Geometry::CartesianPeriodic { shape } => {
                if shape.is_empty()
                    || shape.contains(&0)
                    || shape.iter().try_fold(1usize, |acc, &m| acc.checked_mul(m)) != Some(n)
                {
                    return Err(SolveError::InvalidInput(format!(
                        "geometry_hint shape {shape:?} does not multiply to dimension {n}"
                    )));
                }
            }
            A1Geometry::Sphere { nt, np } => {
                if *nt == 0 || *np == 0 || nt.checked_mul(*np) != Some(n) {
                    return Err(SolveError::InvalidInput(format!(
                        "geometry_hint Sphere ({nt}, {np}) does not multiply to dimension {n}"
                    )));
                }
            }
            A1Geometry::GeneralSparse | A1Geometry::MatrixFreeOnly => {}
        }
    }

    let permission = match &problem.jacobian {
        Jacobian::FiniteDifference => RoutePermission::RhsOnlyFd,
        Jacobian::Jvp(_) => RoutePermission::JvpMatrixFreeOnly,
        Jacobian::SparseJvp { .. } => RoutePermission::DeclaredSparseJvpAssembly,
        Jacobian::Banded { .. } => RoutePermission::DeclaredBandedAssembly,
        Jacobian::Dense(_) => RoutePermission::DeclaredDenseAssembly,
    };
    Ok(permission)
}

fn fallback_arm_for(
    permission: RoutePermission,
    primary_arm: A3SelectedArm,
    policy: CausalRoutePolicy,
) -> Option<A3SelectedArm> {
    let candidate = match permission {
        RoutePermission::RhsOnlyFd
        | RoutePermission::DeclaredBandedAssembly
        | RoutePermission::DeclaredDenseAssembly => A3SelectedArm::Rc2Banded,
        RoutePermission::JvpMatrixFreeOnly => {
            if matches!(policy, CausalRoutePolicy::FrgImexPencilTx) {
                if primary_arm == A3SelectedArm::P2FrgCurrentW {
                    A3SelectedArm::P2
                } else {
                    A3SelectedArm::P2FrgCurrentW
                }
            } else {
                A3SelectedArm::P2
            }
        }
        RoutePermission::DeclaredSparseJvpAssembly => {
            if matches!(policy, CausalRoutePolicy::FixedSimpleRule) {
                if matches!(
                    primary_arm,
                    A3SelectedArm::SparseLuColdFlop | A3SelectedArm::SparseLuSymReuse
                ) {
                    return None;
                }
                A3SelectedArm::SparseLuColdFlop
            } else {
                A3SelectedArm::SparseLuSymReuse
            }
        }
    };
    (candidate != primary_arm).then_some(candidate)
}

#[allow(clippy::too_many_arguments)]
fn decide_route(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    policy: CausalRoutePolicy,
    descriptor: &CausalRouteDescriptor<'_>,
    permission: RoutePermission,
    workspace: &mut CausalRouteWorkspace,
) -> Result<(RoutingDecision, Option<Stage0ProbeReceipt>), SolveError> {
    match permission {
        RoutePermission::RhsOnlyFd
        | RoutePermission::DeclaredBandedAssembly
        | RoutePermission::DeclaredDenseAssembly => {
            return Ok((
                RoutingDecision {
                    arm: A3SelectedArm::Rc2Banded,
                    fallback_arm: None,
                    abstained: false,
                    reason: format!(
                        "causal permission `{}` restricts execution to Rc2Banded",
                        permission.as_str()
                    ),
                    feature_cost: FeatureAndSetupCost::default(),
                    permission,
                    pencil_probe: None,
                },
                None,
            ));
        }
        RoutePermission::JvpMatrixFreeOnly | RoutePermission::DeclaredSparseJvpAssembly => {}
    }

    let exact_declared =
        descriptor.declared_contrast == Some(1.0) && descriptor.declared_q_scale == Some(0.0);
    let scalar_atol = matches!(options.atol, Atol::Scalar(_));

    if matches!(policy, CausalRoutePolicy::FixedSimpleRule) {
        let arm = if exact_declared && descriptor.separable_stages.is_some() && scalar_atol {
            A3SelectedArm::SeparableVerifiedPaired
        } else if matches!(permission, RoutePermission::DeclaredSparseJvpAssembly) {
            A3SelectedArm::SparseLuColdFlop
        } else if descriptor.separable_pc.is_some() && scalar_atol {
            A3SelectedArm::PcReuse
        } else if matches!(permission, RoutePermission::JvpMatrixFreeOnly) {
            A3SelectedArm::P2
        } else {
            A3SelectedArm::Rc2Banded
        };
        let graph_edges_inspected = match &problem.jacobian {
            Jacobian::SparseJvp { pattern, .. } if arm == A3SelectedArm::SparseLuColdFlop => {
                pattern.nnz()
            }
            _ => 0,
        };
        let fallback_arm = fallback_arm_for(permission, arm, policy);
        return Ok((
            RoutingDecision {
                arm,
                fallback_arm,
                abstained: false,
                reason: format!("fixed_simple_rule selected {arm}"),
                feature_cost: FeatureAndSetupCost {
                    graph_edges_inspected,
                    ..FeatureAndSetupCost::default()
                },
                permission,
                pencil_probe: None,
            },
            None,
        ));
    }

    if matches!(policy, CausalRoutePolicy::FrgImexPencilTx) {
        return decide_frg_imex_pencil(
            problem, span, y0, options, descriptor, permission, workspace,
        );
    }

    let pattern_opt = match &problem.jacobian {
        Jacobian::SparseJvp { pattern, .. } => Some(pattern),
        _ => None,
    };
    let duration = (span.1 - span.0).max(options.h0);
    let rep_h = (0.05 * duration).max(options.h0).min(duration);
    let geometry = descriptor.geometry_hint.clone().unwrap_or_else(|| {
        if pattern_opt.is_some() {
            A1Geometry::GeneralSparse
        } else {
            A1Geometry::MatrixFreeOnly
        }
    });
    let decl = crate::routing_a1::A1Declaration {
        dimension: problem.dimension,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol,
        geometry,
        pattern: pattern_opt,
        has_jvp: true,
        has_separable_pc: descriptor.separable_pc.is_some(),
        has_separable_direct: descriptor.separable_stages.is_some(),
        declared_contrast: descriptor.declared_contrast,
        declared_q_scale: descriptor.declared_q_scale,
        representative_h: rep_h,
        t_span_len: duration,
    };

    let cache_existed_before = workspace.has_sparse_cache();
    let mut temp_cache = workspace.sparse_cache.take();

    let decision_res: Result<
        (
            crate::routing_a2::A2RoutingDecision,
            Option<Stage0ProbeReceipt>,
            u64,
            WorkRecord,
        ),
        SolveError,
    > = match policy {
        CausalRoutePolicy::Cand1StaticTx => {
            let a2_policy = A2CandidatePolicy::cand1_symreuse_sep();
            a2_policy
                .decide_cand1_with_colouring(&decl, &mut temp_cache, descriptor.sparse_colouring)
                .map(|dec| (dec, None, 0u64, WorkRecord::default()))
        }
        CausalRoutePolicy::Cand2Stage0ProbeTx => {
            let a2_policy = A2CandidatePolicy::cand2_symreuse_sep_stage0probe();
            let mut probe_ctrs = WorkCounters::default();
            let ode_opt = if descriptor.separable_pc.is_some()
                && scalar_atol
                && span.1 > span.0
                && !(exact_declared && descriptor.separable_stages.is_some())
            {
                Some(probe_ode_from_problem(problem)?)
            } else {
                None
            };
            let probe_input = match (ode_opt.as_ref(), descriptor.separable_pc) {
                (Some(ode), Some(pc)) => Some(A2ProbeInput {
                    t0: span.0,
                    y0,
                    h0: if span.1 > span.0 {
                        options.h0.min(span.1 - span.0)
                    } else {
                        options.h0
                    },
                    ode,
                    preconditioner: pc,
                }),
                _ => None,
            };
            a2_policy
                .decide_cand2_with_colouring(
                    &decl,
                    &mut temp_cache,
                    probe_input,
                    &mut probe_ctrs,
                    descriptor.sparse_colouring,
                )
                .map(|(dec, rcpt)| {
                    let p_ns = dec.probe_report.as_ref().map_or(0, |r| r.probe_ns);
                    let p_work = WorkRecord::from(&probe_ctrs);
                    (dec, rcpt, p_ns, p_work)
                })
        }
        CausalRoutePolicy::FixedSimpleRule | CausalRoutePolicy::FrgImexPencilTx => {
            Err(SolveError::InvalidInput(
                "internal error: FixedSimpleRule/FrgImexPencilTx handled before A2 dispatch".into(),
            ))
        }
    };

    let (a2_dec, receipt_opt, probe_ns, probe_work) = match decision_res {
        Ok(ok) => ok,
        Err(e) => {
            workspace.clear();
            return Err(e);
        }
    };

    // Sync workspace cache without redundant cloning on warm reuse or duplicate rebuild.
    if let (Some(pat), Some(cache)) = (pattern_opt, temp_cache) {
        if !cache_existed_before {
            workspace.pattern_key = Some((pat.n(), pat.nnz(), pattern_fingerprint_hash(pat)));
            workspace.cached_pattern = Some(pat.clone());
            workspace.cached_colouring = descriptor.sparse_colouring.map(|c| c.to_vec());
        }
        workspace.sparse_cache = Some(cache);
    }

    let mut arm = map_a2_arm(a2_dec.chosen_arm);
    let mut reason = a2_dec.reason.clone();
    // When matrix-free P2 would run and a validated spherical longitude PC is provided,
    // upgrade to LongitudePcReuse within JvpMatrixFreeOnly / SparseJvp permission.
    if arm == A3SelectedArm::P2 && descriptor.longitude_pc.is_some() && scalar_atol {
        arm = A3SelectedArm::LongitudePcReuse;
        reason = format!("{reason}; upgraded P2 -> LongitudePcReuse");
    }

    // Strict permission guard (defensive invariant check).
    if permission == RoutePermission::JvpMatrixFreeOnly
        && matches!(
            arm,
            A3SelectedArm::Rc2Banded
                | A3SelectedArm::SparseLuSymReuse
                | A3SelectedArm::SparseLuColdFlop
        )
    {
        arm = if descriptor.longitude_pc.is_some() && scalar_atol {
            A3SelectedArm::LongitudePcReuse
        } else {
            A3SelectedArm::P2
        };
    }

    let (sym_reused, sym_setup_ns, cache_bytes) = if let Some(cache) = workspace.sparse_cache() {
        if cache_existed_before {
            (true, 0, cache.retained_bytes())
        } else {
            (false, cache.prepare_ns(), cache.retained_bytes())
        }
    } else {
        (false, 0, 0)
    };
    let receipt_bytes = receipt_opt.as_ref().map_or(0, |r| r.retained_bytes);
    let graph_edges_inspected = if !a2_dec.intervals.is_empty() || workspace.has_sparse_cache() {
        pattern_opt.map_or(0, SparsityPattern::nnz)
    } else {
        0
    };

    let fallback_arm = fallback_arm_for(permission, arm, policy);
    let decision = RoutingDecision {
        arm,
        fallback_arm,
        abstained: a2_dec.abstained,
        reason,
        feature_cost: FeatureAndSetupCost {
            graph_edges_inspected,
            symbolic_prep_reused: sym_reused,
            symbolic_setup_ns: sym_setup_ns,
            retained_setup_bytes: cache_bytes.saturating_add(receipt_bytes),
            probe_executed: a2_dec.probe_report.is_some(),
            probe_ns,
            probe_work,
        },
        permission,
        pencil_probe: None,
    };

    Ok((decision, receipt_opt))
}

fn fill_deterministic_probe_vector(geometry: &A1Geometry, v: &mut [f64]) {
    let n = v.len();
    match geometry {
        A1Geometry::Sphere { nt, np } if *nt > 0 && *np > 0 && nt * np == n => {
            let dt = PI / (*nt as f64);
            let dp = TAU / (*np as f64);
            for i in 0..*nt {
                let theta = (i as f64 + 0.5) * dt;
                let alt_i = if i % 2 == 0 { 1.0 } else { -1.0 };
                let c_theta = (2.0 * theta).cos();
                for j in 0..*np {
                    let phi = (j as f64) * dp;
                    let alt_j = if j % 2 == 0 { 1.0 } else { -1.0 };
                    // Blend meridional Nyquist + zonal checkerboard + smooth mode so 1 JVP probes
                    // both omitted meridional diffusion and variable-diffusivity contrast.
                    v[i * np + j] =
                        alt_i * (0.85 + 0.35 * alt_j) + 0.25 * (c_theta + 0.5 * phi.cos());
                }
            }
        }
        A1Geometry::CartesianPeriodic { shape } | A1Geometry::CartesianDirichlet { shape }
            if !shape.is_empty() && shape.iter().product::<usize>() == n =>
        {
            let d = shape.len();
            let mut strides = [1usize; 8];
            for a in 1..d.min(8) {
                strides[a] = strides[a - 1] * shape[a - 1];
            }
            for (k, dst) in v.iter_mut().enumerate() {
                let mut parity = 0usize;
                let mut smooth = 1.0;
                for a in 0..d.min(8) {
                    let coord = (k / strides[a]) % shape[a];
                    parity += coord;
                    smooth *= (TAU * (coord as f64) / (shape[a] as f64)).cos();
                }
                let alt = if parity.is_multiple_of(2) { 1.0 } else { -1.0 };
                // Blend Nyquist checkerboard with smooth mode so the pencil probe excites both
                // stiff diffusion contrast and low-frequency reaction/nonlinearity.
                *dst = 0.9 * alt + 0.25 * smooth;
            }
        }
        _ => {
            for (k, dst) in v.iter_mut().enumerate() {
                let alt = if k % 2 == 0 { 1.0 } else { -1.0 };
                *dst = 0.85 * alt + 0.25 * (0.37 * (k as f64)).cos();
            }
        }
    }
    let norm = rodas5p_core::safe_l2(v);
    if norm > 0.0 && norm.is_finite() {
        let inv = 1.0 / norm;
        for dst in v.iter_mut() {
            *dst *= inv;
        }
    } else {
        let inv = 1.0 / (n as f64).sqrt();
        v.fill(inv);
    }
}

/// Evaluate the Track A3 FRG pencil-defect router (`CausalRoutePolicy::FrgImexPencilTx`).
///
/// The 1-JVP spatial probe is a sampled directional pencil-defect screen (`ProbeAdmitted`
/// semantics when `CertifiedFast` is returned) backed by accepted-state transaction fallback,
/// NOT a certified operator-norm bound.
fn decide_frg_imex_pencil(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    descriptor: &CausalRouteDescriptor<'_>,
    permission: RoutePermission,
    workspace: &mut CausalRouteWorkspace,
) -> Result<(RoutingDecision, Option<Stage0ProbeReceipt>), SolveError> {
    let n = problem.dimension;
    let exact_declared =
        descriptor.declared_contrast == Some(1.0) && descriptor.declared_q_scale == Some(0.0);
    let scalar_atol = matches!(options.atol, Atol::Scalar(_));
    let pattern_opt = match &problem.jacobian {
        Jacobian::SparseJvp { pattern, .. } => Some(pattern),
        _ => None,
    };
    let geometry = descriptor.geometry_hint.clone().unwrap_or_else(|| {
        if pattern_opt.is_some() {
            A1Geometry::GeneralSparse
        } else {
            A1Geometry::MatrixFreeOnly
        }
    });

    if exact_declared && descriptor.separable_stages.is_some() {
        let arm = A3SelectedArm::SeparableVerifiedPaired;
        let fallback_arm = fallback_arm_for(permission, arm, CausalRoutePolicy::FrgImexPencilTx);
        return Ok((
            RoutingDecision {
                arm,
                fallback_arm,
                abstained: false,
                reason: "frg_imex_pencil_tx: declared exact separable (K=1.0, q_scale=0.0) -> SeparableVerifiedPaired".into(),
                feature_cost: FeatureAndSetupCost::default(),
                permission,
                pencil_probe: None,
            },
            None,
        ));
    }
    if exact_declared && descriptor.separable_pc.is_some() && scalar_atol {
        let arm = A3SelectedArm::S04Dc1;
        let fallback_arm = fallback_arm_for(permission, arm, CausalRoutePolicy::FrgImexPencilTx);
        return Ok((
            RoutingDecision {
                arm,
                fallback_arm,
                abstained: false,
                reason: "frg_imex_pencil_tx: declared exact Dirichlet separable PC -> S04Dc1"
                    .into(),
                feature_cost: FeatureAndSetupCost::default(),
                permission,
                pencil_probe: None,
            },
            None,
        ));
    }

    let duration = (span.1 - span.0).max(options.h0);
    let rep_h_a1 = (0.05 * duration).max(options.h0).min(duration);
    let decl = crate::routing_a1::A1Declaration {
        dimension: n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol,
        geometry: geometry.clone(),
        pattern: pattern_opt,
        has_jvp: true,
        has_separable_pc: descriptor.separable_pc.is_some(),
        has_separable_direct: descriptor.separable_stages.is_some(),
        declared_contrast: descriptor.declared_contrast,
        declared_q_scale: descriptor.declared_q_scale,
        representative_h: rep_h_a1,
        t_span_len: duration,
    };

    if let Some(pat) = pattern_opt {
        workspace.invalidate_if_mismatched(pat, descriptor.sparse_colouring);
    } else {
        workspace.clear();
    }
    let cache_existed_before = workspace.has_sparse_cache();
    let mut temp_cache = workspace.sparse_cache.take();
    let a2_dec = match A2CandidatePolicy::cand1_symreuse_sep().decide_cand1_with_colouring(
        &decl,
        &mut temp_cache,
        descriptor.sparse_colouring,
    ) {
        Ok(dec) => dec,
        Err(e) => {
            workspace.clear();
            return Err(e);
        }
    };

    // Sync workspace cache without redundant cloning on warm reuse or duplicate rebuild.
    if let (Some(pat), Some(cache)) = (pattern_opt, temp_cache) {
        if !cache_existed_before {
            workspace.pattern_key = Some((pat.n(), pat.nnz(), pattern_fingerprint_hash(pat)));
            workspace.cached_pattern = Some(pat.clone());
            workspace.cached_colouring = descriptor.sparse_colouring.map(|c| c.to_vec());
        }
        workspace.sparse_cache = Some(cache);
    }

    let base_arm = map_a2_arm(a2_dec.chosen_arm);

    let is_sphere = matches!(geometry, A1Geometry::Sphere { .. });
    let is_periodic = matches!(geometry, A1Geometry::CartesianPeriodic { .. });
    let need_lon_probe = is_sphere && descriptor.longitude_pc.is_some() && scalar_atol;
    let need_sep_probe = descriptor.separable_pc.is_some()
        && scalar_atol
        && (is_periodic || permission == RoutePermission::JvpMatrixFreeOnly || need_lon_probe);

    let rep_h = (0.25 * duration).max(options.h0).min(duration);
    let gamma = rodas5p_core::rodas5p_coefficients()
        .map_err(|e| SolveError::Driver(e.to_string()))?
        .gamma;
    let shift = rep_h * gamma;
    let shift_inv = 1.0 / shift;

    let mut probe_executed = false;
    let mut probe_ns = 0u64;
    let mut probe_ctrs = WorkCounters::default();
    let mut theta_lon_hi = None;
    let mut lon_decision = None;
    let mut theta_sep_hi = None;
    let mut sep_decision = None;

    if span.1 > span.0
        && (need_lon_probe || need_sep_probe)
        && shift.is_finite()
        && shift > 0.0
        && shift_inv.is_finite()
    {
        let jvp_fn = match &problem.jacobian {
            Jacobian::Jvp(j) | Jacobian::SparseJvp { jvp: j, .. } => j,
            _ => {
                return Err(SolveError::InvalidInput(
                    "FRG pencil probe requires Jvp or SparseJvp Jacobian".into(),
                ));
            }
        };

        let t_probe = Instant::now();
        workspace.ensure_probe_scratch(n);
        fill_deterministic_probe_vector(&geometry, &mut workspace.probe_v);

        probe_ctrs.jvp_calls += 1;
        probe_ctrs.jvp_vectors += 1;
        let jvp_finite_ok = match jvp_fn(span.0, y0, &workspace.probe_v, &mut workspace.probe_jv) {
            Ok(()) => workspace.probe_jv.iter().all(|v| v.is_finite()),
            Err(CallbackError::Fatal(msg)) => return Err(SolveError::Driver(msg)),
            Err(CallbackError::Recoverable(_)) => false,
        };

        if !jvp_finite_ok {
            if need_lon_probe {
                theta_lon_hi = Some(f64::INFINITY);
                lon_decision = Some(ChamberDecision::RefuseFast);
            }
            if need_sep_probe {
                theta_sep_hi = Some(f64::INFINITY);
                sep_decision = Some(ChamberDecision::RefuseFast);
            }
        } else {
            for k in 0..n {
                workspace.probe_dv[k] = workspace.probe_v[k] - shift * workspace.probe_jv[k];
            }

            if need_lon_probe && let Some((grid, _rate)) = descriptor.longitude_pc {
                let lon_pc_res = grid.longitude_stage_preconditioner(SpatialRows::Serial);
                let lon_ok = if let Ok(mut lon_pc) = lon_pc_res {
                    workspace.probe_w.copy_from_slice(&workspace.probe_dv);
                    lon_pc.prepare(shift_inv).is_ok()
                        && lon_pc.apply(&mut workspace.probe_w).is_ok()
                        && workspace.probe_w.iter().all(|v| v.is_finite())
                } else {
                    false
                };
                if lon_ok {
                    for k in 0..n {
                        workspace.probe_w[k] *= shift_inv;
                        workspace.probe_defect[k] = workspace.probe_w[k] - workspace.probe_v[k];
                    }
                    let th = estimate_pencil_contraction_from_vectors(
                        &workspace.probe_v,
                        &workspace.probe_defect,
                    )
                    .map(|r| r.theta_hi)
                    .unwrap_or(f64::INFINITY);
                    let cert = ChamberMarginCertificate::classify(th, 0.35, 0.05)
                        .map(|c| c.decision)
                        .unwrap_or(ChamberDecision::RefuseFast);
                    theta_lon_hi = Some(th);
                    lon_decision = Some(cert);
                } else {
                    theta_lon_hi = Some(f64::INFINITY);
                    lon_decision = Some(ChamberDecision::RefuseFast);
                }
            }

            if need_sep_probe && let Some(pc) = descriptor.separable_pc {
                let mut sep_pc = pc.operator();
                workspace.probe_w.copy_from_slice(&workspace.probe_dv);
                let sep_ok = sep_pc.prepare(shift_inv).is_ok()
                    && sep_pc.apply(&mut workspace.probe_w).is_ok()
                    && workspace.probe_w.iter().all(|v| v.is_finite());
                if sep_ok {
                    for k in 0..n {
                        workspace.probe_w[k] *= shift_inv;
                        workspace.probe_defect[k] = workspace.probe_w[k] - workspace.probe_v[k];
                    }
                    let th = estimate_pencil_contraction_from_vectors(
                        &workspace.probe_v,
                        &workspace.probe_defect,
                    )
                    .map(|r| r.theta_hi)
                    .unwrap_or(f64::INFINITY);
                    // Exact theoretical 1-sweep Neumann contraction chamber theta < 0.50
                    // with safety margin 0.05 (ProbeAdmitted safe interior <= 0.45).
                    let cert = ChamberMarginCertificate::classify(th, 0.50, 0.05)
                        .map(|c| c.decision)
                        .unwrap_or(ChamberDecision::RefuseFast);
                    theta_sep_hi = Some(th);
                    sep_decision = Some(cert);
                } else {
                    theta_sep_hi = Some(f64::INFINITY);
                    sep_decision = Some(ChamberDecision::RefuseFast);
                }
            }
        }

        probe_ns = u64::try_from(t_probe.elapsed().as_nanos()).unwrap_or(u64::MAX);
        probe_executed = true;
    }

    let lon_admitted = lon_decision == Some(ChamberDecision::CertifiedFast) && scalar_atol;
    let sep_admitted = sep_decision == Some(ChamberDecision::CertifiedFast) && scalar_atol;

    let arm = match permission {
        RoutePermission::DeclaredSparseJvpAssembly => {
            if is_sphere {
                if lon_admitted {
                    A3SelectedArm::LongitudePcReuse
                } else {
                    A3SelectedArm::SparseLuSymReuse
                }
            } else if is_periodic && sep_admitted {
                A3SelectedArm::S04Dc1
            } else if base_arm == A3SelectedArm::P2 {
                A3SelectedArm::P2FrgCurrentW
            } else {
                base_arm
            }
        }
        RoutePermission::JvpMatrixFreeOnly => {
            if lon_admitted {
                A3SelectedArm::LongitudePcReuse
            } else if sep_admitted {
                A3SelectedArm::S04Dc1
            } else {
                A3SelectedArm::P2FrgCurrentW
            }
        }
        _ => {
            return Err(SolveError::InvalidInput(
                "unexpected RoutePermission in decide_frg_imex_pencil".into(),
            ));
        }
    };

    if arm == A3SelectedArm::SparseLuSymReuse
        && let Some(pat) = pattern_opt
        && !workspace.has_sparse_cache()
    {
        workspace.ensure_sparse_cache(
            pat,
            SparseLuPath::FlopThreshold,
            descriptor.sparse_colouring,
        )?;
    }

    let (sym_reused, sym_setup_ns, cache_bytes) = if let Some(cache) = workspace.sparse_cache() {
        if cache_existed_before {
            (true, 0, cache.retained_bytes())
        } else {
            (false, cache.prepare_ns(), cache.retained_bytes())
        }
    } else {
        (false, 0, 0)
    };
    let graph_edges_inspected = if !a2_dec.intervals.is_empty() || workspace.has_sparse_cache() {
        pattern_opt.map_or(0, SparsityPattern::nnz)
    } else {
        0
    };

    let pencil_probe = probe_executed.then_some(FrgPencilProbeReport {
        rep_h,
        theta_lon_hi,
        lon_decision,
        theta_sep_hi,
        sep_decision,
    });
    let reason = format!(
        "frg_imex_pencil_tx selected {arm} (rep_h={rep_h:.3e}, theta_lon_hi={theta_lon_hi:?}, lon_decision={lon_decision:?}, theta_sep_hi={theta_sep_hi:?}, sep_decision={sep_decision:?}, sym_reused={sym_reused})"
    );
    let fallback_arm = fallback_arm_for(permission, arm, CausalRoutePolicy::FrgImexPencilTx);

    Ok((
        RoutingDecision {
            arm,
            fallback_arm,
            abstained: false,
            reason,
            feature_cost: FeatureAndSetupCost {
                graph_edges_inspected,
                symbolic_prep_reused: sym_reused,
                symbolic_setup_ns: sym_setup_ns,
                retained_setup_bytes: cache_bytes,
                probe_executed,
                probe_ns,
                probe_work: WorkRecord::from(&probe_ctrs),
            },
            permission,
            pencil_probe,
        },
        None,
    ))
}

fn map_a2_arm(arm: A2BackendArm) -> A3SelectedArm {
    match arm {
        A2BackendArm::Rc2Banded => A3SelectedArm::Rc2Banded,
        A2BackendArm::SparseLuSymReuse | A2BackendArm::VerifiedCurrentSparse => {
            A3SelectedArm::SparseLuSymReuse
        }
        A2BackendArm::SparseLuGreedy | A2BackendArm::SparseLuColdFlop => {
            A3SelectedArm::SparseLuColdFlop
        }
        A2BackendArm::SeparableVerifiedPaired | A2BackendArm::SeparableVerifiedComplex => {
            A3SelectedArm::SeparableVerifiedPaired
        }
        A2BackendArm::LongitudePcReuse => A3SelectedArm::LongitudePcReuse,
        A2BackendArm::P2 => A3SelectedArm::P2,
        A2BackendArm::PcReuse => A3SelectedArm::PcReuse,
        A2BackendArm::S04Dc1 => A3SelectedArm::S04Dc1,
        A2BackendArm::A1Cand2Separator
        | A2BackendArm::A2Cand1SymReuseSep
        | A2BackendArm::A2Cand2SymReuseSepStage0Probe => A3SelectedArm::Rc2Banded,
    }
}

fn lower_to_jvp_problem(problem: &Problem) -> Problem {
    match &problem.jacobian {
        Jacobian::SparseJvp { jvp, .. } => Problem {
            jacobian: Jacobian::Jvp(jvp.clone()),
            ..problem.clone()
        },
        _ => problem.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_arm(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    arm: A3SelectedArm,
    descriptor: &CausalRouteDescriptor<'_>,
    workspace: &mut CausalRouteWorkspace,
    probe_receipt: Option<Stage0ProbeReceipt>,
) -> Result<Solution, SolveError> {
    match arm {
        A3SelectedArm::Rc2Banded => Rodas5p::solve(problem, span, y0, options),
        A3SelectedArm::SparseLuColdFlop => match descriptor.sparse_colouring {
            Some(colours) => VigilODE::solve_sparse_coloured(
                problem,
                span,
                y0,
                options,
                SparseLuPath::FlopThreshold,
                colours,
            ),
            None => VigilODE::solve_sparse(problem, span, y0, options, SparseLuPath::FlopThreshold),
        },
        A3SelectedArm::SparseLuSymReuse => {
            let pattern = match &problem.jacobian {
                Jacobian::SparseJvp { pattern, .. } => pattern,
                _ => {
                    return Err(SolveError::Unsupported(
                        Unsupported::SparsePolicyRequiresSparsePattern,
                    ));
                }
            };
            workspace.ensure_sparse_cache(
                pattern,
                SparseLuPath::FlopThreshold,
                descriptor.sparse_colouring,
            )?;
            let cache = workspace
                .sparse_cache
                .as_mut()
                .expect("sparse cache ensured");
            let res = cache.solve(problem, span, y0, options);
            if res.is_err() {
                workspace.clear();
            }
            res
        }
        A3SelectedArm::SeparableVerifiedPaired => {
            let stages = descriptor.separable_stages.ok_or(SolveError::Unsupported(
                Unsupported::SeparableStagesRequireMatrixFreeRoute,
            ))?;
            let jvp_problem = lower_to_jvp_problem(problem);
            if options.dense_output {
                Rodas5p::solve_separable_allow_dense(&jvp_problem, span, y0, options, stages)
            } else {
                VigilODE::solve_separable(&jvp_problem, span, y0, options, stages)
            }
        }
        A3SelectedArm::P2 => {
            let jvp_problem = lower_to_jvp_problem(problem);
            if options.dense_output {
                Rodas5p::solve_mf_frg_routed(
                    &jvp_problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                    None,
                    0,
                    ResidualAccounting::DEFAULT,
                    None,
                    None,
                )
            } else {
                VigilODE::solve_matrix_free(
                    &jvp_problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                )
            }
        }
        A3SelectedArm::P2FrgCurrentW => {
            let jvp_problem = lower_to_jvp_problem(problem);
            Rodas5p::solve_mf_frg_routed(
                &jvp_problem,
                span,
                y0,
                options,
                MfStageSolvePolicy::ColumnTestedDoubling,
                None,
                0,
                ResidualAccounting::DEFAULT,
                None,
                Some(FrgCurrentWConfig::default()),
            )
        }
        A3SelectedArm::PcReuse => {
            let pc = descriptor.separable_pc.ok_or(SolveError::Unsupported(
                Unsupported::StagePreconditionerRequiresMatrixFreeRoute,
            ))?;
            if options.dense_output {
                Rodas5p::solve_mf_frg_routed(
                    problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                    Some(pc.operator()),
                    0,
                    ResidualAccounting::ReuseConfirmed,
                    probe_receipt,
                    None,
                )
            } else {
                Rodas5p::solve_mf_preconditioned_with_probe(
                    problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                    pc.operator(),
                    0,
                    ResidualAccounting::ReuseConfirmed,
                    probe_receipt,
                )
            }
        }
        A3SelectedArm::S04Dc1 => {
            let pc = descriptor.separable_pc.ok_or(SolveError::Unsupported(
                Unsupported::StagePreconditionerRequiresMatrixFreeRoute,
            ))?;
            if options.dense_output {
                Rodas5p::solve_mf_frg_routed(
                    problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                    Some(pc.operator()),
                    1,
                    ResidualAccounting::ReuseConfirmed,
                    probe_receipt,
                    None,
                )
            } else {
                Rodas5p::solve_mf_preconditioned_with_probe(
                    problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                    pc.operator(),
                    1,
                    ResidualAccounting::ReuseConfirmed,
                    probe_receipt,
                )
            }
        }
        A3SelectedArm::LongitudePcReuse => {
            let (grid, _) = descriptor.longitude_pc.ok_or(SolveError::Unsupported(
                Unsupported::StagePreconditionerRequiresMatrixFreeRoute,
            ))?;
            let pc = grid.longitude_stage_preconditioner(SpatialRows::Serial)?;
            if options.dense_output {
                Rodas5p::solve_mf_frg_routed(
                    problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                    Some(pc),
                    0,
                    ResidualAccounting::ReuseConfirmed,
                    None,
                    None,
                )
            } else {
                Rodas5p::solve_mf_preconditioned_with_probe(
                    problem,
                    span,
                    y0,
                    options,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                    pc,
                    0,
                    ResidualAccounting::ReuseConfirmed,
                    None,
                )
            }
        }
        A3SelectedArm::RosImexSeparable => Err(SolveError::Unsupported(
            Unsupported::MatrixFreePolicyRequiresJvpRoute,
        )),
    }
}

/// Routed IMEX-Rosenbrock (`ARK4(3)6L[2]SA`) solve using a freshly allocated workspace
/// under [`A3SelectedArm::RosImexSeparable`].
pub fn solve_routed_imex_causal(
    problem: &ImexSplitProblem,
    linear: &mut dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    config: &ImexRosenbrockConfig,
) -> Result<(A3SelectedArm, ImexSolution), SolveError> {
    let mut ws = ImexRosenbrockWorkspace::new(problem.dimension)
        .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
    solve_routed_imex_causal_with_workspace(problem, linear, span, y0, options, config, &mut ws)
}

/// Routed IMEX-Rosenbrock (`ARK4(3)6L[2]SA`) solve reusing `workspace`.
pub fn solve_routed_imex_causal_with_workspace(
    problem: &ImexSplitProblem,
    linear: &mut dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    config: &ImexRosenbrockConfig,
    workspace: &mut ImexRosenbrockWorkspace,
) -> Result<(A3SelectedArm, ImexSolution), SolveError> {
    let sol = crate::imex_spatial::solve_imex_with_workspace(
        problem, linear, span, y0, options, config, workspace,
    )?;
    Ok((A3SelectedArm::RosImexSeparable, sol))
}

#[derive(Default)]
struct CallbackCounters {
    rhs_calls: AtomicU64,
    jvp_calls: AtomicU64,
    ft_calls: AtomicU64,
    jacobian_builds: AtomicU64,
    fatal_seen: std::sync::atomic::AtomicBool,
    first_fatal: std::sync::Mutex<Option<(crate::Callback, f64, String)>>,
}

impl CallbackCounters {
    fn note_fatal(&self, callback: crate::Callback, t: f64, res: &Result<(), CallbackError>) {
        if let Err(CallbackError::Fatal(msg)) = res {
            self.fatal_seen.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = self.first_fatal.lock()
                && slot.is_none()
            {
                *slot = Some((callback, t, msg.clone()));
            }
        }
    }

    fn to_work_record(&self) -> WorkRecord {
        let mut r = WorkRecord::default();
        let rhs = self.rhs_calls.load(Ordering::Relaxed);
        let jvp = self.jvp_calls.load(Ordering::Relaxed);
        r.rhs_calls = rhs;
        r.rhs_evaluations = rhs;
        r.jvp_calls = jvp;
        r.jvp_vectors = jvp;
        r.ft_calls = self.ft_calls.load(Ordering::Relaxed);
        r.jacobian_builds = self.jacobian_builds.load(Ordering::Relaxed);
        r
    }
}

fn wrap_problem_with_counters(problem: &Problem) -> (Problem, Arc<CallbackCounters>) {
    let counts = Arc::new(CallbackCounters::default());
    let rhs_orig = problem.rhs.clone();
    let c_rhs = Arc::clone(&counts);
    let rhs: crate::RhsFn = Arc::new(move |t, y, out| {
        c_rhs.rhs_calls.fetch_add(1, Ordering::Relaxed);
        let res = rhs_orig(t, y, out);
        c_rhs.note_fatal(crate::Callback::Rhs, t, &res);
        res
    });

    let time_derivative: Option<crate::TimeDerivativeFn> =
        problem.time_derivative.clone().map(|ft_orig| {
            let c_ft = Arc::clone(&counts);
            let ft: crate::TimeDerivativeFn = Arc::new(move |t, y, out| {
                c_ft.ft_calls.fetch_add(1, Ordering::Relaxed);
                let res = ft_orig(t, y, out);
                c_ft.note_fatal(crate::Callback::TimeDerivative, t, &res);
                res
            });
            ft
        });

    let jacobian = match &problem.jacobian {
        Jacobian::Dense(j_orig) => {
            let j_orig = j_orig.clone();
            let c_jac = Arc::clone(&counts);
            let jac_fn: crate::DenseJacobianFn = Arc::new(move |t, y, jac| {
                c_jac.jacobian_builds.fetch_add(1, Ordering::Relaxed);
                let res = j_orig(t, y, jac);
                c_jac.note_fatal(crate::Callback::Jacobian, t, &res);
                res
            });
            Jacobian::Dense(jac_fn)
        }
        Jacobian::Banded { lower, upper, fill } => {
            let fill_orig = fill.clone();
            let c_jac = Arc::clone(&counts);
            let fill_fn: crate::BandJacobianFn = Arc::new(move |t, y, jac| {
                c_jac.jacobian_builds.fetch_add(1, Ordering::Relaxed);
                let res = fill_orig(t, y, jac);
                c_jac.note_fatal(crate::Callback::Jacobian, t, &res);
                res
            });
            Jacobian::Banded {
                lower: *lower,
                upper: *upper,
                fill: fill_fn,
            }
        }
        Jacobian::Jvp(jvp_orig) => {
            let jvp_orig = jvp_orig.clone();
            let c_jvp = Arc::clone(&counts);
            let jvp_fn: crate::JvpFn = Arc::new(move |t, y, v, out| {
                c_jvp.jvp_calls.fetch_add(1, Ordering::Relaxed);
                let res = jvp_orig(t, y, v, out);
                c_jvp.note_fatal(crate::Callback::Jvp, t, &res);
                res
            });
            Jacobian::Jvp(jvp_fn)
        }
        Jacobian::SparseJvp { pattern, jvp } => {
            let jvp_orig = jvp.clone();
            let c_jvp = Arc::clone(&counts);
            let jvp_fn: crate::JvpFn = Arc::new(move |t, y, v, out| {
                c_jvp.jvp_calls.fetch_add(1, Ordering::Relaxed);
                let res = jvp_orig(t, y, v, out);
                c_jvp.note_fatal(crate::Callback::Jvp, t, &res);
                res
            });
            Jacobian::SparseJvp {
                pattern: pattern.clone(),
                jvp: jvp_fn,
            }
        }
        Jacobian::FiniteDifference => Jacobian::FiniteDifference,
    };

    let wrapped = Problem {
        dimension: problem.dimension,
        rhs,
        jacobian,
        band: problem.band,
        mass: problem.mass.clone(),
        time_derivative,
        autonomous: problem.autonomous,
        events: problem.events.clone(),
        invariants: problem.invariants.clone(),
    };
    (wrapped, counts)
}
