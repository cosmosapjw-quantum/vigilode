//! Opt-in research backend economy, symbolic reuse, and bounded reusable
//! Stage-0 probing for Track A2.
//!
//! Nothing in this module alters the default routing of [`crate::Rodas5p::solve`],
//! [`crate::VigilODE::solve`], [`crate::VigilODE::solve_sparse`], or
//! [`crate::MethodRegistry`].

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_core::{
    CoreResult, SparseLuPath, SparseSymbolicReport, WorkCounters, rodas5p_coefficients,
};
use rodas5p_integrators::stage_clients::{
    SparseLuStageClient, assembly::SparsityPattern as ClientPattern,
};
use rodas5p_integrators::{
    MfStageSolvePolicy, OdeProblem, Rodas5pMfFastWorkspace, RoutingOptions, Stage0ProbeReceipt,
    StageLinearSystem,
};
use serde::Serialize;

use crate::coloring::SparsityPattern;
use crate::routing_a1::{
    A1Arm, A1CostInterval, A1CostModel, A1Declaration, A1FillFeature, A1PolicyKind, A1ProbeMode,
    extract_features, validate_declaration,
};
use crate::spatial::SeparablePreconditioner;
use crate::{CallbackError, Jacobian, Options, Problem, Rodas5p, Solution, SolveError, WorkRecord};

/// Opt-in backend execution arm or policy evaluated in Track A2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum A2BackendArm {
    /// Protected baseline (`Rodas5p::solve`).
    Rc2Banded,
    /// Cold sparse direct LU with greedy library-default numeric path.
    SparseLuGreedy,
    /// Cold sparse direct LU with `FlopThreshold` numeric path.
    SparseLuColdFlop,
    /// Prepared sparse direct LU reusing CSC/CPR/symbolic analysis across solves.
    SparseLuSymReuse,
    /// Diagnostic ablation arm: sparse LU reusing numeric factors only when `(t, y, epoch, shift)` matches and verified by live JVP residual.
    VerifiedCurrentSparse,
    /// Structure-exact separable Fourier stages (`SeparableMode::Verified`, `PairedReal` box transform).
    SeparableVerifiedPaired,
    /// Structure-exact separable Fourier stages (`SeparableMode::Verified`, `Complex` box transform).
    SeparableVerifiedComplex,
    /// Preconditioned matrix-free GMRES with spherical `LongitudeLinePreconditioner`.
    LongitudePcReuse,
    /// Unpreconditioned matrix-free GMRES (`ColumnTestedDoubling`).
    P2,
    /// Preconditioned matrix-free GMRES (`ReuseConfirmed`).
    PcReuse,
    /// Preconditioned matrix-free driver with bounded defect correction (`cap = 1`).
    S04Dc1,
    /// Track A1 separator-based cost-abstention policy baseline.
    A1Cand2Separator,
    /// Track A2 budgeted candidate 1: symbolic reuse + verified separable exit, no probe.
    A2Cand1SymReuseSep,
    /// Track A2 budgeted candidate 2: symbolic reuse + verified separable exit + Attempt-1 Stage-0 reusable probe.
    A2Cand2SymReuseSepStage0Probe,
}

impl A2BackendArm {
    /// Canonical snake_case identifier used in CLI flags and JSON receipts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rc2Banded => "rc2_banded",
            Self::SparseLuGreedy => "sparse_lu_greedy",
            Self::SparseLuColdFlop => "sparse_lu_cold_flop",
            Self::SparseLuSymReuse => "sparse_lu_sym_reuse",
            Self::VerifiedCurrentSparse => "verified_current_sparse",
            Self::SeparableVerifiedPaired => "separable_verified_paired",
            Self::SeparableVerifiedComplex => "separable_verified_complex",
            Self::LongitudePcReuse => "longitude_pc_reuse",
            Self::P2 => "p2",
            Self::PcReuse => "pc_reuse",
            Self::S04Dc1 => "s04_dc1",
            Self::A1Cand2Separator => "a1_cand2_separator",
            Self::A2Cand1SymReuseSep => "a2_cand1_symreuse_sep",
            Self::A2Cand2SymReuseSepStage0Probe => "a2_cand2_symreuse_sep_stage0probe",
        }
    }
}

impl fmt::Display for A2BackendArm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for A2BackendArm {
    type Err = SolveError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "rc2_banded" => Ok(Self::Rc2Banded),
            "sparse_lu_greedy" => Ok(Self::SparseLuGreedy),
            "sparse_lu_cold_flop" | "sparse_lu" => Ok(Self::SparseLuColdFlop),
            "sparse_lu_sym_reuse" => Ok(Self::SparseLuSymReuse),
            "verified_current_sparse" | "a2_diag_verified_current_sparse" => {
                Ok(Self::VerifiedCurrentSparse)
            }
            "separable_verified_paired" => Ok(Self::SeparableVerifiedPaired),
            "separable_verified_complex" => Ok(Self::SeparableVerifiedComplex),
            "longitude_pc_reuse" => Ok(Self::LongitudePcReuse),
            "p2" => Ok(Self::P2),
            "pc_reuse" => Ok(Self::PcReuse),
            "s04_dc1" => Ok(Self::S04Dc1),
            "a1_cand2_separator" => Ok(Self::A1Cand2Separator),
            "a2_cand1_symreuse_sep" => Ok(Self::A2Cand1SymReuseSep),
            "a2_cand2_symreuse_sep_stage0probe" => Ok(Self::A2Cand2SymReuseSepStage0Probe),
            other => Err(SolveError::InvalidInput(format!(
                "unknown Track A2 backend arm `{other}`"
            ))),
        }
    }
}

/// Reusable prepared sparse LU client owning fixed CSC/CPR/symbolic state across solves.
///
/// Numeric factor state is cleared before and after every solve via
/// [`SparseLuStageClient::reset_numeric_state`] so no numeric values leak across runs.
pub struct PreparedSparseCache {
    client: Option<SparseLuStageClient>,
    prepare_ns: u64,
    retained_bytes: usize,
    symbolic_report: SparseSymbolicReport,
    colours: usize,
    stored_entries: usize,
    lu_path: SparseLuPath,
}

impl PreparedSparseCache {
    /// Build a prepared sparse LU cache from `pattern` and `path`, recording setup latency
    /// and retained buffer size.
    pub fn new(pattern: &SparsityPattern, path: SparseLuPath) -> Result<Self, SolveError> {
        Self::build_with_optional_colouring(pattern, path, None)
    }

    /// Build a prepared sparse LU cache with an explicit CPR column colouring plan.
    pub fn with_colouring(
        pattern: &SparsityPattern,
        path: SparseLuPath,
        colours: &[usize],
    ) -> Result<Self, SolveError> {
        Self::build_with_optional_colouring(pattern, path, Some(colours))
    }

    fn build_with_optional_colouring(
        pattern: &SparsityPattern,
        path: SparseLuPath,
        explicit_colours: Option<&[usize]>,
    ) -> Result<Self, SolveError> {
        let t0 = Instant::now();
        let n = pattern.n();
        let rows: Vec<Vec<usize>> = (0..n).map(|i| pattern.row(i).to_vec()).collect();
        let client_pat = ClientPattern::from_rows(n, &rows)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let client = match explicit_colours {
            Some(c) => SparseLuStageClient::with_colouring(&client_pat, path, c),
            None => SparseLuStageClient::with_path(&client_pat, path),
        }
        .map_err(|e| SolveError::Driver(e.to_string()))?;
        let prepare_ns = u64::try_from(t0.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let retained_bytes = client.retained_bytes();
        let symbolic_report = client.symbolic_report();
        let colours = client.colours();
        let stored_entries = client.stored_entries();
        Ok(Self {
            client: Some(client),
            prepare_ns,
            retained_bytes,
            symbolic_report,
            colours,
            stored_entries,
            lu_path: path,
        })
    }

    /// Symbolic analysis report produced by `faer` at cache construction.
    pub fn symbolic_report(&self) -> SparseSymbolicReport {
        self.symbolic_report
    }

    /// Wall-clock nanoseconds spent building CSC, CPR colouring, and symbolic LU.
    pub fn prepare_ns(&self) -> u64 {
        self.prepare_ns
    }

    /// Approximate heap bytes retained by the prepared sparse client.
    pub fn retained_bytes(&self) -> usize {
        self.retained_bytes
    }

    /// Number of compressed-JVP colour groups.
    pub fn colours(&self) -> usize {
        self.colours
    }

    /// Number of stored CSC entries (`W` pattern + diagonal).
    pub fn stored_entries(&self) -> usize {
        self.stored_entries
    }

    /// Numeric LU path configured on the cached client.
    pub fn lu_path(&self) -> SparseLuPath {
        self.lu_path
    }

    /// Reset all numeric state inside the cached client while retaining symbolic LU.
    pub fn reset_numeric_state(&mut self) {
        if let Some(client) = self.client.as_mut() {
            client.reset_numeric_state();
        }
    }

    /// Solve `problem` using the prepared sparse client via [`Rodas5p::solve_prepared_sparse`],
    /// reclaiming and resetting the client on return.
    pub fn solve(
        &mut self,
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
    ) -> Result<Solution, SolveError> {
        let dimension = self
            .client
            .as_ref()
            .ok_or_else(|| SolveError::InvalidInput("prepared sparse cache is empty".into()))?
            .dimension();
        Rodas5p::validate_prepared_sparse(problem, t_span, y0, opts, dimension)?;
        let client = self
            .client
            .take()
            .expect("preflight checked prepared client");
        let (result, mut returned) =
            Rodas5p::solve_prepared_sparse_recovering(problem, t_span, y0, opts, client);
        returned.reset_numeric_state();
        self.client = Some(returned);
        result
    }

    /// Temporarily take the underlying [`SparseLuStageClient`] (for diagnostic wrappers
    /// such as [`rodas5p_integrators::VerifiedCurrentSparseClient`]), to be returned via
    /// [`Self::restore_client`].
    pub fn take_client(&mut self) -> Option<SparseLuStageClient> {
        self.client.take()
    }

    /// Restore a reclaimed [`SparseLuStageClient`] back into this cache after clearing its
    /// numeric state while preserving symbolic LU analysis.
    pub fn restore_client(&mut self, mut client: SparseLuStageClient) {
        client.reset_numeric_state();
        self.client = Some(client);
    }

    /// Extract the underlying [`SparseLuStageClient`], consuming this cache wrapper.
    pub fn into_inner(mut self) -> Option<SparseLuStageClient> {
        self.client.take()
    }
}

/// Telemetry from an Attempt-1 Stage-0 reusable probe executed during A2 routing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct A2Stage0ProbeReport {
    /// True when the live Stage-0 probe executed.
    pub executed: bool,
    /// Initial step size `h0` at which the probe was evaluated.
    pub h0: f64,
    /// Stage shift `z0 = 1 / (h0 * gamma)` at `h0`.
    pub z0: f64,
    /// Euclidean norm of Stage-0 RHS `||b0||_2`.
    pub b0_norm: f64,
    /// Euclidean norm of Stage-0 residual `||b0 - W(z0) P(z0)^-1 b0||_2`.
    pub r0_norm: f64,
    /// True when `||b0||_2 == 0.0` (zero-RHS masking guard).
    pub b0_zero: bool,
    /// Relative Stage-0 defect `||r0||_2 / ||b0||_2` measured at `h0`.
    pub rel_defect: f64,
    /// Estimated operator mismatch rate `rel_defect / (h0 * gamma)` (in `1/T`), removing tiny-`h0` scaling.
    pub effective_defect_rate: f64,
    /// Linearly extrapolated defect at representative step `h_rep`: `rel_defect * (h_rep / h0)`.
    pub extrapolated_defect_h_rep: f64,
    /// True when the single preconditioner action already met the Stage-0 linear tolerance.
    pub stage0_satisfied: bool,
    /// Effective defect threshold `tau_pc_effective` separating weak-defect PC-GMRES from sparse/MF fallback.
    pub tau_pc_effective: f64,
    /// Heap bytes retained by the returned [`Stage0ProbeReceipt`].
    pub retained_bytes: usize,
    /// Wall-clock nanoseconds spent in the live Stage-0 probe.
    pub probe_ns: u64,
    /// Exact work charged by the probe (`WorkRecord`).
    pub charged_work: WorkRecord,
}

/// Routing decision produced by [`A2CandidatePolicy`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct A2RoutingDecision {
    /// Candidate policy invoked (`a2_cand1_symreuse_sep` or `a2_cand2_symreuse_sep_stage0probe`).
    pub policy: A2BackendArm,
    /// Final execution backend selected.
    pub chosen_arm: A2BackendArm,
    /// Baseline arm for interval dominance comparison.
    pub baseline_arm: A2BackendArm,
    /// True when the policy abstained to `baseline_arm`.
    pub abstained: bool,
    /// True when a pre-existing [`PreparedSparseCache`] was reused without rebuilding symbolic LU.
    pub symbolic_prep_reused: bool,
    /// Wall-clock nanoseconds spent building symbolic LU (0 when reused, `None` when not needed).
    pub symbolic_setup_ns: Option<u64>,
    /// Real symbolic analysis report when sparse pattern inspection ran.
    pub symbolic_report: Option<SparseSymbolicReport>,
    /// Attempt-1 Stage-0 probe report when Candidate 2 ran a live probe.
    pub probe_report: Option<A2Stage0ProbeReport>,
    /// Cost intervals evaluated across candidate arms.
    pub intervals: Vec<A1CostInterval>,
    /// Human-readable decision rationale.
    pub reason: String,
}

/// Inputs for running the optional live Attempt-1 Stage-0 reusable probe in [`A2CandidatePolicy`].
pub struct A2ProbeInput<'a> {
    /// Initial time `t0`.
    pub t0: f64,
    /// Initial state `y0` of length `dimension`.
    pub y0: &'a [f64],
    /// Initial step size `h0` matching the solver's Attempt 1 step.
    pub h0: f64,
    /// Driver-level [`OdeProblem`] sharing callbacks and `model_epoch` with the solver.
    pub ode: &'a OdeProblem,
    /// Separable preconditioner matching the problem dimension.
    pub preconditioner: &'a SeparablePreconditioner,
}

/// Build an [`OdeProblem`] suitable for [`Rodas5pMfFastWorkspace`] and [`A2ProbeInput`] from
/// a [`Problem`] providing [`Jacobian::Jvp`] or [`Jacobian::SparseJvp`].
pub fn probe_ode_from_problem(problem: &Problem) -> Result<OdeProblem, SolveError> {
    let jvp_fn = match &problem.jacobian {
        Jacobian::Jvp(j) | Jacobian::SparseJvp { jvp: j, .. } => j.clone(),
        _ => {
            return Err(SolveError::InvalidInput(
                "probe_ode_from_problem requires Jacobian::Jvp or Jacobian::SparseJvp".into(),
            ));
        }
    };
    let rhs_fn = problem.rhs.clone();
    let ft_fn = problem.time_derivative.clone();
    let rhs =
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| rhs_fn(t, y, out).map_err(map_cb_err));
    let jvp = Arc::new(move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
        jvp_fn(t, y, v, out).map_err(map_cb_err)
    });
    type CorePartialTFn = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
    let partial_t: Option<CorePartialTFn> = ft_fn.map(|ft| {
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| ft(t, y, out).map_err(map_cb_err))
            as CorePartialTFn
    });
    OdeProblem::new(
        "vigilode-a2-probe",
        problem.dimension,
        rhs,
        None,
        None,
        Some(jvp),
        partial_t,
        problem.autonomous,
        None,
        None,
    )
    .map_err(|e| SolveError::InvalidInput(e.to_string()))
}

/// Budgeted Track A2 routing policy supporting `a2_cand1_symreuse_sep` and
/// `a2_cand2_symreuse_sep_stage0probe`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct A2CandidatePolicy {
    /// Required relative upper-bound improvement over baseline lower bound (`0.0 <= margin < 1.0`).
    pub margin: f64,
    /// Effective extrapolated defect threshold below which weak-nonseparable PC-GMRES is preferred.
    pub tau_pc_effective: f64,
    /// Phase-calibrated A1/A2 cost model.
    pub cost_model: A1CostModel,
    /// Sparse LU numeric path used when preparing [`PreparedSparseCache`].
    pub lu_path: SparseLuPath,
}

impl Default for A2CandidatePolicy {
    fn default() -> Self {
        Self::cand2_symreuse_sep_stage0probe()
    }
}

impl A2CandidatePolicy {
    /// Budgeted Candidate 1: `symbolic_reuse = true`, `numeric_refresh = every_shift`,
    /// `separable_exit = checked`, `probe = none`.
    pub fn cand1_symreuse_sep() -> Self {
        Self {
            margin: 0.15,
            tau_pc_effective: 0.015,
            cost_model: A1CostModel {
                sparse_lu_us_per_proxy: 0.00013,
                sparse_us_per_n: 0.35,
                ..A1CostModel::default()
            },
            lu_path: SparseLuPath::FlopThreshold,
        }
    }

    /// Budgeted Candidate 2: `symbolic_reuse = true`, `numeric_refresh = every_shift`,
    /// `separable_exit = checked`, `probe = one_reusable_stage`.
    pub fn cand2_symreuse_sep_stage0probe() -> Self {
        Self {
            margin: 0.15,
            tau_pc_effective: 0.015,
            cost_model: A1CostModel {
                sparse_lu_us_per_proxy: 0.00013,
                sparse_us_per_n: 0.35,
                ..A1CostModel::default()
            },
            lu_path: SparseLuPath::FlopThreshold,
        }
    }

    /// Decide backend for `a2_cand1_symreuse_sep` (zero probe, single-pass symbolic reuse).
    ///
    /// If `sparse_cache` already holds `Some(cache)`, it is reused with zero duplicate
    /// CSC/CPR/symbolic LU build. If `None` and `decl.pattern.is_some()` on a non-exact-separable
    /// problem, the cache is built once and stored in `sparse_cache` for the solve phase.
    pub fn decide_cand1(
        &self,
        decl: &A1Declaration<'_>,
        sparse_cache: &mut Option<PreparedSparseCache>,
    ) -> Result<A2RoutingDecision, SolveError> {
        self.decide_cand1_with_colouring(decl, sparse_cache, None)
    }

    /// Decide backend for `a2_cand1_symreuse_sep`, passing optional explicit CPR colouring
    /// so any fresh [`PreparedSparseCache`] is built at most once.
    pub fn decide_cand1_with_colouring(
        &self,
        decl: &A1Declaration<'_>,
        sparse_cache: &mut Option<PreparedSparseCache>,
        sparse_colouring: Option<&[usize]>,
    ) -> Result<A2RoutingDecision, SolveError> {
        validate_declaration(decl)?;
        let exact_declared =
            decl.declared_contrast == Some(1.0) && decl.declared_q_scale == Some(0.0);
        if exact_declared
            && decl.has_jvp
            && decl.identity_mass
            && decl.endpoint_only
            && decl.scalar_atol
        {
            if decl.has_separable_direct {
                return Ok(A2RoutingDecision {
                    policy: A2BackendArm::A2Cand1SymReuseSep,
                    chosen_arm: A2BackendArm::SeparableVerifiedPaired,
                    baseline_arm: Self::map_a1_arm(self.cost_model.baseline_arm(decl)),
                    abstained: false,
                    symbolic_prep_reused: false,
                    symbolic_setup_ns: None,
                    symbolic_report: None,
                    probe_report: None,
                    intervals: Vec::new(),
                    reason: "declared exact separable with direct Fourier stages -> SeparableVerifiedPaired".into(),
                });
            }
            if decl.has_separable_pc {
                return Ok(A2RoutingDecision {
                    policy: A2BackendArm::A2Cand1SymReuseSep,
                    chosen_arm: A2BackendArm::S04Dc1,
                    baseline_arm: Self::map_a1_arm(self.cost_model.baseline_arm(decl)),
                    abstained: false,
                    symbolic_prep_reused: false,
                    symbolic_setup_ns: None,
                    symbolic_report: None,
                    probe_report: None,
                    intervals: Vec::new(),
                    reason: "declared exact separable with Dirichlet sine PC -> S04Dc1".into(),
                });
            }
        }

        let mut nonexact_decl = decl.clone();
        nonexact_decl.has_separable_direct = false;
        let (feat, sym_reused, sym_ns, sym_rep) =
            self.extract_with_reused_sparse(&nonexact_decl, sparse_cache, None, sparse_colouring)?;
        let decision = self.cost_model.decide(
            A1PolicyKind::CostAbstention {
                fill_feature: A1FillFeature::Separator,
                probe: A1ProbeMode::None,
                margin: self.margin,
            },
            &nonexact_decl,
            &feat,
        );
        let chosen_arm = Self::map_a1_arm(decision.chosen_arm);
        let baseline_arm = Self::map_a1_arm(decision.baseline_arm);
        Ok(A2RoutingDecision {
            policy: A2BackendArm::A2Cand1SymReuseSep,
            chosen_arm,
            baseline_arm,
            abstained: decision.abstained,
            symbolic_prep_reused: sym_reused,
            symbolic_setup_ns: sym_ns,
            symbolic_report: sym_rep,
            probe_report: None,
            intervals: decision.intervals,
            reason: format!(
                "a2_cand1_symreuse_sep selected {chosen_arm} (sym_reused={sym_reused}, abstained={})",
                decision.abstained
            ),
        })
    }

    /// Decide backend for `a2_cand2_symreuse_sep_stage0probe`, executing at most one
    /// live [`Stage0ProbeReceipt`] at `(t0, y0, h0)` when a separable preconditioner is
    /// declared on a non-guaranteed-exact problem.
    ///
    /// Returns `(decision, Option<Stage0ProbeReceipt>)`. The caller MUST keep
    /// `probe_report.charged_work` accounted even when the receipt is discarded or routed
    /// to Sparse LU / P2.
    pub fn decide_cand2(
        &self,
        decl: &A1Declaration<'_>,
        sparse_cache: &mut Option<PreparedSparseCache>,
        probe_input: Option<A2ProbeInput<'_>>,
        probe_counters: &mut WorkCounters,
    ) -> Result<(A2RoutingDecision, Option<Stage0ProbeReceipt>), SolveError> {
        self.decide_cand2_with_colouring(decl, sparse_cache, probe_input, probe_counters, None)
    }

    /// Decide backend for `a2_cand2_symreuse_sep_stage0probe`, passing optional explicit CPR
    /// colouring so any fresh [`PreparedSparseCache`] is built at most once.
    pub fn decide_cand2_with_colouring(
        &self,
        decl: &A1Declaration<'_>,
        sparse_cache: &mut Option<PreparedSparseCache>,
        probe_input: Option<A2ProbeInput<'_>>,
        probe_counters: &mut WorkCounters,
        sparse_colouring: Option<&[usize]>,
    ) -> Result<(A2RoutingDecision, Option<Stage0ProbeReceipt>), SolveError> {
        validate_declaration(decl)?;
        let exact_declared =
            decl.declared_contrast == Some(1.0) && decl.declared_q_scale == Some(0.0);

        if exact_declared
            && decl.has_separable_direct
            && decl.has_jvp
            && decl.identity_mass
            && decl.endpoint_only
            && decl.scalar_atol
        {
            return Ok((
                A2RoutingDecision {
                    policy: A2BackendArm::A2Cand2SymReuseSepStage0Probe,
                    chosen_arm: A2BackendArm::SeparableVerifiedPaired,
                    baseline_arm: Self::map_a1_arm(self.cost_model.baseline_arm(decl)),
                    abstained: false,
                    symbolic_prep_reused: false,
                    symbolic_setup_ns: None,
                    symbolic_report: None,
                    probe_report: None,
                    intervals: Vec::new(),
                    reason: "declared exact separable with direct Fourier stages -> SeparableVerifiedPaired (0 probe)".into(),
                },
                None,
            ));
        }

        let can_probe = decl.has_separable_pc
            && decl.has_jvp
            && decl.identity_mass
            && decl.endpoint_only
            && decl.scalar_atol
            && probe_input.is_some();

        let (probe_report, receipt) = if can_probe {
            let pi = probe_input.expect("checked Some");
            if pi.y0.len() != decl.dimension {
                return Err(SolveError::InvalidInput(format!(
                    "probe state length {} does not match declaration dimension {}",
                    pi.y0.len(),
                    decl.dimension
                )));
            }
            if pi.preconditioner.dimension() != decl.dimension {
                return Err(SolveError::InvalidInput(format!(
                    "preconditioner dimension {} does not match declaration dimension {}",
                    pi.preconditioner.dimension(),
                    decl.dimension
                )));
            }
            let gamma = rodas5p_coefficients().map(|c| c.gamma).unwrap_or(0.25);
            let ode = pi.ode;
            let mut ws = Rodas5pMfFastWorkspace::new(ode, &RoutingOptions::default().matrix_free)
                .map_err(|e| SolveError::Driver(e.to_string()))?;
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .map_err(|e| SolveError::Driver(e.to_string()))?;
            ws.set_stage_preconditioner(Some(pi.preconditioner.operator()))
                .map_err(|e| SolveError::Driver(e.to_string()))?;

            let mut local_work = WorkCounters::default();
            let t0_clock = Instant::now();
            let rcpt = ws
                .probe_stage0_reusable(ode, pi.t0, pi.y0, pi.h0, &mut local_work)
                .map_err(|e| SolveError::Driver(e.to_string()))?;
            let probe_ns = u64::try_from(t0_clock.elapsed().as_nanos()).unwrap_or(u64::MAX);
            probe_counters.accumulate(local_work);

            let b0_zero = rcpt.b0_norm == 0.0;
            let z0 = 1.0 / (pi.h0 * gamma);
            let effective_defect_rate = if pi.h0 * gamma > 0.0 {
                rcpt.rel_defect / (pi.h0 * gamma)
            } else {
                f64::INFINITY
            };
            let extrapolated_defect_h_rep = if pi.h0 > 0.0 {
                rcpt.rel_defect * (decl.representative_h / pi.h0)
            } else {
                rcpt.rel_defect
            };
            let report = A2Stage0ProbeReport {
                executed: true,
                h0: pi.h0,
                z0,
                b0_norm: rcpt.b0_norm,
                r0_norm: rcpt.r0_norm,
                b0_zero,
                rel_defect: rcpt.rel_defect,
                effective_defect_rate,
                extrapolated_defect_h_rep,
                stage0_satisfied: rcpt.stage0_satisfied,
                tau_pc_effective: self.tau_pc_effective,
                retained_bytes: rcpt.retained_bytes,
                probe_ns,
                charged_work: (&rcpt.charged_work).into(),
            };
            (Some(report), Some(rcpt))
        } else {
            (None, None)
        };

        if let (Some(rep), Some(rcpt)) = (&probe_report, &receipt)
            && rep.stage0_satisfied
            && !rep.b0_zero
        {
            let reason = format!(
                "checked Stage-0 probe satisfied (rel_defect={:.3e}, z0={:.3e}) -> S04Dc1 consuming Stage0ProbeReceipt",
                rep.rel_defect, rep.z0
            );
            let rcpt_cloned = rcpt.clone();
            return Ok((
                A2RoutingDecision {
                    policy: A2BackendArm::A2Cand2SymReuseSepStage0Probe,
                    chosen_arm: A2BackendArm::S04Dc1,
                    baseline_arm: Self::map_a1_arm(self.cost_model.baseline_arm(decl)),
                    abstained: false,
                    symbolic_prep_reused: false,
                    symbolic_setup_ns: None,
                    symbolic_report: None,
                    probe_report,
                    intervals: Vec::new(),
                    reason,
                },
                Some(rcpt_cloned),
            ));
        }

        let pc_defect_too_large = probe_report.as_ref().is_some_and(|rep| {
            !rep.b0_zero && rep.extrapolated_defect_h_rep > self.tau_pc_effective
        });
        let probe_rho = probe_report.as_ref().and_then(|rep| {
            if rep.b0_zero {
                None
            } else {
                Some(rep.extrapolated_defect_h_rep)
            }
        });
        let mut nonexact_decl = decl.clone();
        nonexact_decl.has_separable_direct = false;
        if pc_defect_too_large {
            // Extrapolated defect exceeds tau_pc_effective (e.g. strong reaction R3/S03_C1 or
            // strong contrast): disable separable PC so A1CostModel picks between SparseLu and P2.
            nonexact_decl.has_separable_pc = false;
        }
        let (feat, sym_reused, sym_ns, sym_rep) = self.extract_with_reused_sparse(
            &nonexact_decl,
            sparse_cache,
            probe_rho,
            sparse_colouring,
        )?;
        let decision = self.cost_model.decide(
            A1PolicyKind::CostAbstention {
                fill_feature: A1FillFeature::Separator,
                probe: A1ProbeMode::None,
                margin: self.margin,
            },
            &nonexact_decl,
            &feat,
        );
        let chosen_arm = Self::map_a1_arm(decision.chosen_arm);
        let baseline_arm = Self::map_a1_arm(decision.baseline_arm);

        let reuse_receipt = if matches!(chosen_arm, A2BackendArm::PcReuse | A2BackendArm::S04Dc1) {
            receipt
        } else {
            None
        };

        Ok((
            A2RoutingDecision {
                policy: A2BackendArm::A2Cand2SymReuseSepStage0Probe,
                chosen_arm,
                baseline_arm,
                abstained: decision.abstained,
                symbolic_prep_reused: sym_reused,
                symbolic_setup_ns: sym_ns,
                symbolic_report: sym_rep,
                probe_report,
                intervals: decision.intervals,
                reason: format!(
                    "a2_cand2_symreuse_sep_stage0probe selected {chosen_arm} (receipt_reused={}, sym_reused={sym_reused})",
                    reuse_receipt.is_some()
                ),
            },
            reuse_receipt,
        ))
    }

    fn extract_with_reused_sparse(
        &self,
        decl: &A1Declaration<'_>,
        sparse_cache: &mut Option<PreparedSparseCache>,
        probe_rho: Option<f64>,
        sparse_colouring: Option<&[usize]>,
    ) -> Result<
        (
            crate::routing_a1::A1StructuralFeatures,
            bool,
            Option<u64>,
            Option<SparseSymbolicReport>,
        ),
        SolveError,
    > {
        let mut feat = extract_features(decl, A1FillFeature::Separator, A1ProbeMode::None, None)?;
        let (sym_reused, sym_ns, sym_rep) = if let Some(pat) = decl.pattern {
            let existed = sparse_cache.is_some();
            if !existed {
                *sparse_cache = Some(match sparse_colouring {
                    Some(c) => PreparedSparseCache::with_colouring(pat, self.lu_path, c)?,
                    None => PreparedSparseCache::new(pat, self.lu_path)?,
                });
            }
            let cache = sparse_cache.as_ref().expect("populated above");
            feat.cpr_colours = cache.colours();
            feat.symbolic_report = Some(cache.symbolic_report());
            let setup_ns = if existed { 0 } else { cache.prepare_ns() };
            feat.symbolic_setup_ns = Some(setup_ns);
            (existed, Some(setup_ns), Some(cache.symbolic_report()))
        } else {
            (false, None, None)
        };
        if let Some(rho) = probe_rho {
            feat.probe_executed = true;
            feat.probe_rho_sep = Some(rho);
        }
        Ok((feat, sym_reused, sym_ns, sym_rep))
    }

    fn map_a1_arm(arm: A1Arm) -> A2BackendArm {
        match arm {
            A1Arm::Rc2Banded | A1Arm::Abstain => A2BackendArm::Rc2Banded,
            A1Arm::SparseLu => A2BackendArm::SparseLuSymReuse,
            A1Arm::P2 => A2BackendArm::P2,
            A1Arm::PcReuse => A2BackendArm::PcReuse,
            A1Arm::S04Dc1 => A2BackendArm::S04Dc1,
            A1Arm::SeparableDirect => A2BackendArm::SeparableVerifiedPaired,
        }
    }
}

fn map_cb_err(e: CallbackError) -> rodas5p_core::CoreError {
    match e {
        CallbackError::Recoverable(m) => rodas5p_core::CoreError::NonFinite(m),
        CallbackError::Fatal(m) => rodas5p_core::CoreError::FatalCallback(m),
    }
}
