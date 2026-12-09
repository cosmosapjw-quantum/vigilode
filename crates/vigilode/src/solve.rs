//! [`Rodas5p::solve`]: validation, routing to a protected driver, and the
//! run record.

use std::sync::{Arc, Mutex, PoisonError};

use std::fmt::Display;

use rodas5p_core::{CoreError, CoreResult, DenseMatrix, LinearSolverConfig, WorkCounters};
use rodas5p_integrators::{
    AdaptiveDenseSegmentRun, AdaptiveFailureKind, AdaptiveStepConfig, BandedJacobian, BandedKernel,
    DenseErrorControl, DriverPartial, DriverStopReason, FastInteriorControl, IntegrationMethod,
    InteriorSampling, JacobianIntoFn, MfPreconditionedOptions, ObservedIntegrationResult,
    OdeProblem, OutputSamplingPlan, OutputSchedule, RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID,
    RoutedDriver, RoutedRun, RoutingError, RoutingOptions, StageLinearSystem, StructureDeclaration,
    integrate_adaptive_dense_observed_with_partial,
    integrate_adaptive_dense_observed_with_segments, integrate_rodas5p_fast_banded_dense_observed,
    integrate_rodas5p_fast_banded_dense_observed_with_atol,
    integrate_rodas5p_fast_banded_dense_observed_with_atol_and_kernel,
    integrate_rodas5p_fast_banded_dense_observed_with_kernel,
    integrate_rodas5p_fast_banded_observed, integrate_rodas5p_fast_banded_observed_with_atol,
    integrate_rodas5p_fast_banded_observed_with_atol_and_kernel,
    integrate_rodas5p_fast_banded_observed_with_kernel,
    integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_client_observed_with_atol, integrate_rodas5p_fast_dense_observed,
    integrate_rodas5p_fast_dense_observed_with_atol, integrate_rodas5p_fast_observed_with_atol,
    integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_routed_observed_with_options,
    stage_clients::{
        BANDED_TWO_WAY_CLIENT_ID, BandedTightStageLu, BandedTwoWayStageLu, MassDenseLuClient,
        SPARSE_LU_CLIENT_ID, SparseLuPath, SparseLuStageClient, TwoWayExecution,
        assembly::SparsityPattern as ClientPattern,
    },
};

use crate::{
    error::{SolveError, Unsupported},
    fd::{Guard, band_groups, banded_fd_fill, dense_fd_fill, dense_fd_jacobian, dense_from_band},
    mass_fast::{ENTRY_MASS_FAST_DENSE, ENTRY_MASS_FAST_DENSE_INTERIOR, ENTRY_MASS_FAST_ENDPOINT},
    options::{Atol, InteriorError, Options, Tier},
    problem::{Jacobian, Problem},
    records::LuRecord,
    solution::{
        Callback, CallbackWork, DriverWork, Extension, FD_INCREMENT_RULE, FailureReason,
        FiniteDifferenceWork, JacobianRecord, KrylovStartRecord, RouteRecord, STATS_SCHEMA,
        Solution, Stats, Status, StopRecord,
    },
    spatial::{
        SEPARABLE_STAGE_CLIENT_ID, SeparableMode, SeparablePreconditioner, SeparableReport,
        SeparableStages,
    },
};

type CoreRhs = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
type CoreJacobian = Arc<dyn Fn(f64, &[f64]) -> CoreResult<DenseMatrix> + Send + Sync>;
type CoreJvp = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

const ENTRY_ROUTED: &str = "integrate_rodas5p_routed_observed";
const ENTRY_BANDED: &str = "integrate_rodas5p_fast_banded_observed";
/// The dense fast driver called directly: the router has no per-component
/// absolute tolerance, so a vector `atol` on an undeclared dense Jacobian
/// bypasses it (rule 3 is what the router would choose).
const ENTRY_DENSE_FAST_ATOL: &str = "integrate_rodas5p_fast_observed_with_atol";
/// The banded fast driver with a per-component absolute tolerance.
const ENTRY_BANDED_ATOL: &str = "integrate_rodas5p_fast_banded_observed_with_atol";
/// Dense output without a mass matrix (`WFilteredEnforce` or `Off`).
const ENTRY_FAST_DENSE: &str = "integrate_rodas5p_fast_dense_observed";
const ENTRY_FAST_DENSE_ATOL: &str = "integrate_rodas5p_fast_dense_observed_with_atol";
const ENTRY_FAST_BANDED_DENSE: &str = "integrate_rodas5p_fast_banded_dense_observed";
const ENTRY_FAST_BANDED_DENSE_ATOL: &str = "integrate_rodas5p_fast_banded_dense_observed_with_atol";
/// The twins of the four banded entry points that take the kernel: called
/// when [`banded_kernel`] chooses the Slices kernel.
const ENTRY_BANDED_KERNEL: &str = "integrate_rodas5p_fast_banded_observed_with_kernel";
const ENTRY_BANDED_ATOL_KERNEL: &str =
    "integrate_rodas5p_fast_banded_observed_with_atol_and_kernel";
const ENTRY_FAST_BANDED_DENSE_KERNEL: &str =
    "integrate_rodas5p_fast_banded_dense_observed_with_kernel";
const ENTRY_FAST_BANDED_DENSE_ATOL_KERNEL: &str =
    "integrate_rodas5p_fast_banded_dense_observed_with_atol_and_kernel";
/// The fast driver with a client-owned banded stage solver ([`BandedStagePolicy`]).
const ENTRY_BANDED_CLIENT: &str = "integrate_rodas5p_fast_client_observed_with_atol";
/// The same client driver, with the separable stage client (SL-N5).
const ENTRY_SEPARABLE_CLIENT: &str = ENTRY_BANDED_CLIENT;
/// The same client driver, with the sparse LU stage client (UC-P1).
const ENTRY_SPARSE_CLIENT: &str = ENTRY_BANDED_CLIENT;
/// Opt-in stage linear algebra that is neither a policy of the routed drivers nor the
/// separable client.
#[derive(Clone, Copy)]
enum OptInStages<'a> {
    /// The sparse direct stage client (UC-P1).
    SparseDirect(SparseLuPath, Option<&'a [usize]>),
    /// A right preconditioner of the matrix-free stage solves (UC-P2).
    Preconditioned(&'a SeparablePreconditioner),
}

/// The matrix-free driver with a right preconditioner of its stage solves (UC-P2).
const ENTRY_MF_PRECONDITIONED: &str = "integrate_rodas5p_mf_fast_observed_preconditioned";
/// Identifier of the same-bits banded stage client (loop L1 node V21).
const BANDED_TIGHT_CLIENT_ID: &str = "rodas5p-fast-client-banded-tight-v21";
/// Dense output under a mass matrix or `InteriorError::Enforce`.
const ENTRY_SEQUENTIAL_DENSE: &str = "integrate_adaptive_dense_observed_with_segments";
/// The same driver without the segment sink (mass matrix, no dense output).
const ENTRY_SEQUENTIAL_NO_SEGMENTS: &str = "integrate_adaptive_dense_observed_with_partial";

/// The RODAS5P solver: a stiffly accurate, L-stable Rosenbrock method of
/// order 5(4), run through the protected drivers of `rodas5p-integrators`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rodas5p;

impl Rodas5p {
    pub(crate) fn empty_stats(problem: &Problem, opts: &Options, start: f64, y: &[f64]) -> Stats {
        let adaptive = AdaptiveStepConfig {
            rtol: opts.rtol,
            atol: match &opts.atol {
                Atol::Scalar(s) => *s,
                Atol::Vector(v) => v.iter().copied().fold(0.0, f64::max),
            },
            initial_step: opts.h0,
            max_attempts: opts.max_steps,
            ..AdaptiveStepConfig::default()
        };
        let jacobian_record = match &problem.jacobian {
            Jacobian::Dense(_) => JacobianRecord::Dense,
            Jacobian::Banded { lower, upper, .. } => JacobianRecord::Banded {
                lower: *lower,
                upper: *upper,
            },
            Jacobian::Jvp(_) => JacobianRecord::Jvp,
            Jacobian::SparseJvp { pattern, .. } => {
                if pattern.is_banded() {
                    let (lower, upper) = pattern.bandwidth();
                    JacobianRecord::Banded { lower, upper }
                } else {
                    JacobianRecord::Jvp
                }
            }
            Jacobian::FiniteDifference => match problem.band {
                Some((lower, upper)) => JacobianRecord::FiniteDifferenceBanded {
                    lower,
                    upper,
                    groups: (lower + upper + 1).min(problem.dimension),
                    increment: FD_INCREMENT_RULE,
                },
                None => JacobianRecord::FiniteDifferenceDense {
                    increment: FD_INCREMENT_RULE,
                },
            },
        };
        let lu = LuRecord::Faer;
        Stats {
            schema: STATS_SCHEMA,
            options: opts.clone(),
            matrix_free_linear: None,
            adaptive: (&adaptive).into(),
            t_span: (start, start),
            y0: y.to_vec(),
            dimension: problem.dimension,
            autonomous: problem.autonomous,
            time_derivative: problem.time_derivative.is_some(),
            jacobian: jacobian_record,
            tier_requested: opts.tier,
            tier_executed: Tier::Protected,
            route: RouteRecord {
                entry_point: "progress_bound",
                driver_id: "none",
                routing: None,
            },
            attempts: 0,
            accepted_steps: 0,
            rejected_steps: 0,
            internal_steps: 0,
            output_clipped_steps: 0,
            counters: (&WorkCounters::default()).into(),
            driver_counters: (&WorkCounters::default()).into(),
            driver_work: DriverWork::Dense {
                jacobian_reuses: 0,
                lu,
            },
            finite_difference: FiniteDifferenceWork::default(),
            callbacks: CallbackWork::default(),
            stop: None,
            driver_message: "progress bound unreachable".into(),
            terminal_event: None,
            event_evaluations: 0,
            event_transaction: None,
        }
    }
}

/// The validated absolute tolerance: one value, or one per component.
enum AtolSpec {
    Scalar(f64),
    Vector(Vec<f64>),
}

impl AtolSpec {
    /// The scalar `AdaptiveStepConfig::atol`. With a vector it is only
    /// validated (the drivers read the vector instead): the largest entry,
    /// so a uniform vector gives the record of the scalar run.
    fn adaptive_atol(&self) -> f64 {
        match self {
            Self::Scalar(a) => *a,
            Self::Vector(v) => v.iter().copied().fold(0.0, f64::max),
        }
    }
}

/// The smallest half band width at which the banded routes of
/// [`Rodas5p::solve`] run the Slices kernel of the protected banded driver.
///
/// A band with `lower >= BANDED_SLICES_MIN_HALF_WIDTH` and
/// `upper >= BANDED_SLICES_MIN_HALF_WIDTH` runs on the Slices kernel, every
/// other band on the Indexed kernel. The two kernels perform the same
/// floating-point operations in the same order, so the results are the same
/// bits; [`crate::Stats::route`] names the entry point and the driver that
/// ran.
///
/// The value is the result of the width scan of loop L1 node V22: from this
/// half band width on the Slices kernel needed at most 0.95 of the
/// instructions and of the cycles of the Indexed kernel on every scanned
/// problem; at half band width 5 it needed more cycles.
pub const BANDED_SLICES_MIN_HALF_WIDTH: usize = 6;

/// Stage linear algebra of the banded fast route, selected explicitly through
/// [`crate::VigilODE::solve_banded`]. Nothing but [`BandedStagePolicy::Shipped`] is ever
/// selected by a default route.
///
/// | Policy | Stage solver | Relation to the protected banded driver |
/// | --- | --- | --- |
/// | `Shipped` | the protected banded driver | identical: it is that driver |
/// | `Tight` | `BandedTightStageLu` | the same floating-point operations in the same order; states, step counts and callback counters are the protected driver's bit for bit (loop L1 node V21); the counted band operations are not kept |
/// | `TwoWay` | `BandedTwoWayStageLu` | partial pivoting of a reordered matrix with two independent elimination fronts; states agree to rounding, not bit for bit; with two workers the fronts run concurrently |
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum BandedStagePolicy {
    /// The protected banded driver, exactly as [`Rodas5p::solve`] runs it.
    #[default]
    Shipped,
    /// The opt-in stage client with the bits of the protected kernel.
    Tight,
    /// The opt-in stage client with two elimination fronts.
    TwoWay {
        /// Threads of the stage solver: `1` runs the two fronts one after the other, `2`
        /// runs them concurrently in a pool owned by the solve. Any other value is refused.
        workers: usize,
    },
}

impl BandedStagePolicy {
    /// Identifier recorded in [`DriverWork::BandedClient`]; `None` for the shipped driver,
    /// whose identifier is in [`RouteRecord::driver_id`].
    pub fn client_id(self) -> Option<&'static str> {
        match self {
            Self::Shipped => None,
            Self::Tight => Some(BANDED_TIGHT_CLIENT_ID),
            Self::TwoWay { .. } => Some(BANDED_TWO_WAY_CLIENT_ID),
        }
    }

    /// Worker threads of the stage solver.
    pub fn workers(self) -> usize {
        match self {
            Self::TwoWay { workers } => workers,
            Self::Shipped | Self::Tight => 1,
        }
    }

    /// Whether the policy replaces the protected driver's stage linear algebra.
    pub fn is_candidate(self) -> bool {
        self != Self::Shipped
    }
}

/// The kernel of the facade's banded routes for `band`.
///
/// The band `(2, 2)` runs [`BandedKernel::FixedWidth2`] (stage-lattice task SL-N12, owner
/// decision of 2026-11-24): fixed row offsets with the operations, pivot ties and counted
/// work of the Indexed kernel, so the states are the same bits and only the route labels
/// change. Other bands below [`BANDED_SLICES_MIN_HALF_WIDTH`] keep the Indexed kernel: their
/// only same-bits alternative is the Slices kernel, which the V22 width scan measured as
/// slower there.
fn banded_kernel(band: &BandedJacobian) -> BandedKernel {
    if band.lower.min(band.upper) >= BANDED_SLICES_MIN_HALF_WIDTH {
        BandedKernel::Slices
    } else if band.lower == 2 && band.upper == 2 {
        BandedKernel::FixedWidth2
    } else {
        BandedKernel::Indexed
    }
}

/// How the facade will call the drivers, decided before any step.
enum Plan {
    /// Through the router, with an optional band declaration.
    Routed {
        declaration: Option<StructureDeclaration>,
    },
    /// The banded driver directly.
    Banded(BandedJacobian),
    /// The dense fast driver directly (a vector `atol` on an undeclared
    /// dense Jacobian).
    DenseFast,
    /// The fast dense driver with a continuous extension, dense storage
    /// (`None`) or banded: dense output without a mass matrix, under
    /// `WFilteredEnforce` or `Off`.
    FastDense { band: Option<BandedJacobian> },
    /// The fast client / client-dense driver with `MassDenseLuClient`: an
    /// admitted constant mass matrix.
    MassFast,
    /// The sequential adaptive dense driver: a mass matrix outside the fast
    /// mass route, or dense output under `InteriorError::Enforce`.
    SequentialDense,
}

/// The driver outcome, normalized.
struct Run {
    observed: ObservedIntegrationResult,
    attempts: usize,
    accepted_steps: usize,
    rejected_steps: usize,
    route: RouteRecord,
    matrix_free: bool,
    driver_work: DriverWork,
    /// The driver's partial record (`None` on success).
    partial: Option<DriverPartial>,
    /// Every accepted step's continuous extension (dense output).
    segments: Option<Extension>,
}

#[cfg(feature = "polynomial-events")]
pub(crate) enum DenseProposal<'a> {
    Sequential(&'a rodas5p_integrators::Rodas5pDenseSegment),
    Fast(&'a rodas5p_integrators::FastDenseSegments),
}
#[cfg(feature = "polynomial-events")]
type DenseControl<'a> =
    dyn for<'p> FnMut(DenseProposal<'p>) -> rodas5p_integrators::AcceptControl + 'a;
impl Rodas5p {
    /// Integrate `problem` from `t_span.0` to `t_span.1` starting at `y0`.
    ///
    /// Returns `Err` only when nothing could be integrated (malformed or
    /// unsupported input, a refused structure declaration, or a driver error
    /// that left no partial result). A run that starts and stops early is
    /// `Ok` with [`Status::Failed`]; see [`Solution::ensure_success`].
    pub fn solve(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
    ) -> Result<Solution, SolveError> {
        Self::solve_observed_bounded(problem, t_span, y0, opts, &[], None)
    }

    /// [`Rodas5p::solve`] with interior landing times and an optional
    /// callback work ceiling, for the switching adapter's coalesced implicit
    /// windows and bounded entry pilots. Every `interior` time strictly inside
    /// the span is landed on exactly and appears in [`Solution::t`]. With a
    /// ceiling, the run stops with [`FailureReason::WorkCeilingReached`]
    /// right after the callback whose charged work (RHS, JVP and
    /// time-derivative calls one unit each, a dense or band Jacobian `n`
    /// units) exceeds it; every call that was made stays counted.
    pub(crate) fn solve_observed_bounded(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        interior: &[f64],
        work_ceiling: Option<u64>,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_stage_policy(
            problem,
            t_span,
            y0,
            opts,
            interior,
            work_ceiling,
            crate::MfStageSolvePolicy::Shipped,
        )
    }

    pub(crate) fn solve_with_stage_policy(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        interior: &[f64],
        work_ceiling: Option<u64>,
        stage_policy: crate::MfStageSolvePolicy,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_policies(
            problem,
            t_span,
            y0,
            opts,
            interior,
            work_ceiling,
            stage_policy,
            BandedStagePolicy::Shipped,
        )
    }

    /// [`Self::solve_with_stage_policy`] with an explicit banded stage policy. A candidate
    /// policy is refused before any callback unless the plan is the banded fast driver.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn solve_with_policies(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        interior: &[f64],
        work_ceiling: Option<u64>,
        stage_policy: crate::MfStageSolvePolicy,
        banded_policy: BandedStagePolicy,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_clients(
            problem,
            t_span,
            y0,
            opts,
            interior,
            work_ceiling,
            stage_policy,
            banded_policy,
            None,
        )
    }

    /// [`Self::solve_with_policies`] with an optional separable (Fourier) stage solver
    /// (SL-N5). A separable request is refused before any callback unless the plan is the
    /// matrix-free route with identity mass, endpoint output and the shipped policies.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn solve_with_clients(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        interior: &[f64],
        work_ceiling: Option<u64>,
        stage_policy: crate::MfStageSolvePolicy,
        banded_policy: BandedStagePolicy,
        separable: Option<&SeparableStages>,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_clients_and_events(
            problem,
            t_span,
            y0,
            opts,
            interior,
            work_ceiling,
            stage_policy,
            banded_policy,
            separable,
            None,
            None,
            #[cfg(feature = "polynomial-events")]
            None,
            #[cfg(feature = "polynomial-events")]
            None,
            None,
        )
    }

    /// The matrix-free driver with a right preconditioner of its stage solves (UC-P2). The
    /// caller has checked the route.
    pub(crate) fn solve_mf_preconditioned(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        policy: crate::MfStageSolvePolicy,
        preconditioner: &SeparablePreconditioner,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_clients_and_events(
            problem,
            t_span,
            y0,
            opts,
            &[],
            None,
            policy,
            BandedStagePolicy::Shipped,
            None,
            Some(OptInStages::Preconditioned(preconditioner)),
            None,
            #[cfg(feature = "polynomial-events")]
            None,
            #[cfg(feature = "polynomial-events")]
            None,
            None,
        )
    }

    /// Opt-in preconditioned matrix-free RODAS5P solve supporting any
    /// [`rodas5p_integrators::StagePreconditioner`], bounded defect correction,
    /// residual accounting, and an optional Attempt-1 [`rodas5p_integrators::Stage0ProbeReceipt`]
    /// (Track A3).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn solve_mf_preconditioned_with_probe(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        policy: crate::MfStageSolvePolicy,
        preconditioner: Box<dyn rodas5p_integrators::StagePreconditioner>,
        defect_corrections: u8,
        residual_accounting: rodas5p_krylov::ResidualAccounting,
        probe_receipt: Option<rodas5p_integrators::Stage0ProbeReceipt>,
    ) -> Result<Solution, SolveError> {
        if opts.dense_output {
            return Err(SolveError::Unsupported(
                Unsupported::StagePreconditionerRequiresMatrixFreeRoute,
            ));
        }
        Self::solve_mf_frg_routed(
            problem,
            t_span,
            y0,
            opts,
            policy,
            Some(preconditioner),
            defect_corrections,
            residual_accounting,
            probe_receipt,
            None,
        )
    }

    /// Opt-in FRG matrix-free RODAS5P solve supporting optional preconditioning,
    /// [`rodas5p_integrators::FrgCurrentWConfig`], bounded defect correction,
    /// [`rodas5p_integrators::Stage0ProbeReceipt`], and `options.dense_output == true`
    /// (`FastDenseSegments` continuous extension).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn solve_mf_frg_routed(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        policy: crate::MfStageSolvePolicy,
        preconditioner: Option<Box<dyn rodas5p_integrators::StagePreconditioner>>,
        defect_corrections: u8,
        residual_accounting: rodas5p_krylov::ResidualAccounting,
        probe_receipt: Option<rodas5p_integrators::Stage0ProbeReceipt>,
        frg_current_w: Option<rodas5p_integrators::FrgCurrentWConfig>,
    ) -> Result<Solution, SolveError> {
        let atol = validate_with_jvp_dense(problem, t_span, y0, opts, true)?;
        if problem.mass.is_some()
            || problem.band.is_some()
            || !matches!(atol, AtolSpec::Scalar(_))
            || !policy.is_adaptive()
            || !matches!(
                problem.jacobian,
                Jacobian::Jvp(_) | Jacobian::SparseJvp { .. }
            )
        {
            return Err(SolveError::Unsupported(if preconditioner.is_some() {
                Unsupported::StagePreconditionerRequiresMatrixFreeRoute
            } else {
                Unsupported::MatrixFreePolicyRequiresJvpRoute
            }));
        }
        if let Some(ref pc) = preconditioner
            && pc.dimension() != problem.dimension
        {
            return Err(SolveError::InvalidInput(format!(
                "preconditioner dimension {} does not match problem dimension {}",
                pc.dimension(),
                problem.dimension
            )));
        }
        let adaptive = AdaptiveStepConfig {
            rtol: opts.rtol,
            atol: atol.adaptive_atol(),
            initial_step: opts.h0,
            max_attempts: opts.max_steps,
            ..AdaptiveStepConfig::default()
        };
        adaptive
            .validate()
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let mut times = vec![t_span.0];
        if t_span.1 > t_span.0 {
            times.push(t_span.1);
        }
        let schedule =
            OutputSchedule::new(times).map_err(|e| SolveError::InvalidInput(e.to_string()))?;

        let guard = Arc::new(Guard::default());
        let lowered = match &problem.jacobian {
            Jacobian::SparseJvp { jvp, .. } => Some(Problem {
                jacobian: Jacobian::Jvp(jvp.clone()),
                ..problem.clone()
            }),
            _ => None,
        };
        let (ode, _plan, jacobian_record) =
            build(lowered.as_ref().unwrap_or(problem), &guard, false)?;

        let linear_cfg = RoutingOptions::default().matrix_free;
        let mut work = rodas5p_integrators::Rodas5pMfFastWorkspace::new(&ode, &linear_cfg)
            .map_err(|e| driver_error(e, &guard))?;
        work.set_gmres_into(true);
        work.set_stage_solve_policy(policy)
            .map_err(|e| driver_error(e, &guard))?;

        let preconditioner_id = preconditioner.as_ref().map(|pc| pc.id());
        if let Some(pc) = preconditioner {
            work.set_stage_preconditioner(Some(pc))
                .map_err(|e| driver_error(e, &guard))?;
            work.set_residual_accounting(residual_accounting);
            work.set_defect_corrections(defect_corrections)
                .map_err(|e| driver_error(e, &guard))?;
            work.set_stage0_probe_receipt(probe_receipt);
        } else if let Some(frg_cfg) = frg_current_w {
            work.set_frg_current_w(Some(frg_cfg))
                .map_err(|e| driver_error(e, &guard))?;
        }

        let n = problem.dimension;
        let mut segments = if opts.dense_output {
            Some(
                rodas5p_integrators::FastDenseSegments::new(t_span.0, y0, 16)
                    .map_err(|e| driver_error(e, &guard))?,
            )
        } else {
            None
        };
        let mut flat_u = if opts.dense_output {
            vec![0.0; 8 * n]
        } else {
            Vec::new()
        };
        let mut observer =
            |t_old: f64,
             _y_old: &[f64],
             trial_h: f64,
             err_opt: Option<f64>,
             ws: &rodas5p_integrators::Rodas5pMfFastWorkspace| {
                if let Some(segs) = segments.as_mut()
                    && err_opt.is_some_and(|e| e <= 1.0)
                {
                    for j in 0..8 {
                        flat_u[j * n..(j + 1) * n].copy_from_slice(ws.stage(j));
                    }
                    let _ = segs.push_step(t_old + trial_h, ws.y_new(), &flat_u);
                }
            };

        let (fast, ..) = work
            .integrate_observed_with_observer(&ode, t_span, y0, &adaptive, &schedule, &mut observer)
            .map_err(|e| driver_error(e, &guard))?;

        let driver_work = if let Some(pc_id) = preconditioner_id {
            let pc_work = work.stage_preconditioner_work();
            let stage_solves = work.stage_solve_policy_statistics();
            DriverWork::PreconditionedMatrixFree {
                state_reuses: fast.state_reuses,
                preconditioner: pc_id,
                policy,
                preparations: pc_work.preparations,
                applications: pc_work.applications,
                stage_solves: stage_solves.completed_solves,
                columns: stage_solves.columns,
                longest_cycle: stage_solves.longest_cycle,
            }
        } else {
            DriverWork::MatrixFree {
                state_reuses: fast.state_reuses,
                gcrodr_policy: fast.gcrodr_policy,
                krylov_workspace: fast.krylov_workspace,
                start_policy: fast.start_policy,
                recycle_scope: fast.recycle_scope,
                start_telemetry: fast.start_telemetry.as_ref().map(|t| KrylovStartRecord {
                    zero_starts: t.zero_starts,
                    previous_stage_starts: t.previous_stage_starts,
                    previous_step_starts: t.previous_step_starts,
                    solver_carried_starts: t.solver_carried_starts,
                    cross_system_basis_starts: t.cross_system_basis_starts,
                }),
            }
        };

        let entry_point = if preconditioner_id.is_some() {
            "integrate_rodas5p_mf_fast_observed_preconditioned_with_probe"
        } else if frg_current_w.is_some() {
            "integrate_rodas5p_mf_fast_observed_frg_current_w"
        } else {
            "integrate_rodas5p_mf_fast_observed_with_stage_solve_policy"
        };

        let run = Run {
            route: RouteRecord {
                entry_point,
                driver_id: fast.driver,
                routing: None,
            },
            observed: fast.observed,
            attempts: fast.attempts,
            accepted_steps: fast.accepted_steps,
            rejected_steps: fast.rejected_steps,
            matrix_free: true,
            driver_work,
            partial: fast.partial,
            segments: segments.map(Extension::Fast),
        };

        let fd = guard.fd_work();
        let driver_counters = run.observed.counters;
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
            (None, None) if run.observed.success => Status::Success,
            (None, None) => Status::Failed(failure_reason(
                run.partial.as_ref(),
                run.attempts,
                &adaptive,
            )),
        };
        let stop = run.partial.as_ref().map(|partial| StopRecord {
            t: partial.t,
            reason: (&partial.reason).into(),
            last_failure: partial.last_failure.as_ref().map(Into::into),
        });
        let (t, y) = match &run.segments {
            Some(Extension::Fast(segs)) => (
                segs.times().to_vec(),
                (0..=segs.len()).map(|k| segs.state(k).to_vec()).collect(),
            ),
            _ => {
                let (mut t, mut y) = (run.observed.t, run.observed.y);
                if let Some(partial) = run.partial
                    && t.last().is_none_or(|&last| last < partial.t)
                {
                    t.push(partial.t);
                    y.push(partial.y);
                }
                (t, y)
            }
        };
        let stats = Stats {
            schema: STATS_SCHEMA,
            options: opts.clone(),
            matrix_free_linear: Some((&RoutingOptions::default().matrix_free).into()),
            adaptive: (&adaptive).into(),
            t_span,
            y0: y0.to_vec(),
            dimension: problem.dimension,
            autonomous: problem.autonomous,
            time_derivative: problem.time_derivative.is_some(),
            jacobian: jacobian_record,
            tier_requested: opts.tier,
            tier_executed: Tier::Performance,
            route: run.route,
            attempts: run.attempts,
            accepted_steps: run.accepted_steps,
            rejected_steps: run.rejected_steps,
            internal_steps: run.observed.internal_steps,
            output_clipped_steps: run.observed.output_clipped_steps,
            counters: (&counters).into(),
            driver_counters: (&driver_counters).into(),
            driver_work: run.driver_work,
            finite_difference: fd,
            callbacks: guard.callback_work(),
            stop,
            driver_message: run.observed.message,
            terminal_event: None,
            event_evaluations: 0,
            event_transaction: None,
        };
        let mut solution = Solution {
            t,
            y,
            stats,
            status,
            events: Vec::new(),
            splices: Vec::new(),
            extension: run.segments,
        };
        let (evaluations, terminal) = if guard.fatal().is_some() || guard.ceiling_hit().is_some() {
            (0, None)
        } else {
            crate::events::locate(&mut solution, &problem.events)
        };
        solution.stats.event_evaluations = evaluations;
        solution.stats.terminal_event = terminal;
        Ok(solution)
    }

    /// Separable Fourier stage solve allowing `opts.dense_output == true` (for
    /// `CausalRoutePolicy::FrgImexPencilTx`). Existing `VigilODE::solve_separable`
    /// remains unchanged and continues to refuse `dense_output`.
    pub(crate) fn solve_separable_allow_dense(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        stages: &SeparableStages,
    ) -> Result<Solution, SolveError> {
        if !opts.dense_output {
            return crate::VigilODE::solve_separable(problem, t_span, y0, opts, stages);
        }
        if opts.interior_error != InteriorError::Off {
            return Err(SolveError::Unsupported(
                Unsupported::SeparableDenseInteriorControl,
            ));
        }
        let atol = validate_with_jvp_dense(problem, t_span, y0, opts, true)?;
        let needs_jvp = matches!(stages.mode(), SeparableMode::Verified { .. });
        let has_jvp = matches!(
            problem.jacobian,
            Jacobian::Jvp(_) | Jacobian::SparseJvp { .. }
        );
        if problem.mass.is_some()
            || problem.band.is_some()
            || stages.dimension() != problem.dimension
            || (needs_jvp && !has_jvp)
        {
            return Err(SolveError::Unsupported(
                Unsupported::SeparableStagesRequireMatrixFreeRoute,
            ));
        }
        let adaptive = AdaptiveStepConfig {
            rtol: opts.rtol,
            atol: atol.adaptive_atol(),
            initial_step: opts.h0,
            max_attempts: opts.max_steps,
            ..AdaptiveStepConfig::default()
        };
        adaptive
            .validate()
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;

        let guard = Arc::new(Guard::default());
        let lowered = match &problem.jacobian {
            Jacobian::SparseJvp { jvp, .. } => Some(Problem {
                jacobian: Jacobian::Jvp(jvp.clone()),
                ..problem.clone()
            }),
            _ => None,
        };
        let (ode, _plan, jacobian_record) =
            build(lowered.as_ref().unwrap_or(problem), &guard, false)?;
        let n = problem.dimension;
        let report = Arc::new(Mutex::new(SeparableReport::default()));
        let client = stages.client(Arc::clone(&report));
        let component_atol = match &atol {
            AtolSpec::Scalar(value) => vec![*value; n],
            AtolSpec::Vector(values) => values.to_vec(),
        };
        let dense_res = rodas5p_integrators::integrate_rodas5p_fast_client_dense_observed(
            &ode,
            client,
            t_span,
            y0,
            &adaptive,
            &component_atol,
        )
        .map_err(|e| driver_error(e, &guard))?;
        let report = *report.lock().unwrap_or_else(PoisonError::into_inner);
        let fast = dense_res.fast;
        let run = Run {
            route: RouteRecord {
                entry_point: "integrate_rodas5p_fast_client_dense_observed",
                driver_id: fast.driver,
                routing: None,
            },
            observed: fast.observed,
            attempts: fast.attempts,
            accepted_steps: fast.accepted_steps,
            rejected_steps: fast.rejected_steps,
            matrix_free: true,
            driver_work: DriverWork::SeparableClient {
                jacobian_reuses: fast.jacobian_reuses,
                client: SEPARABLE_STAGE_CLIENT_ID,
                report,
            },
            partial: dense_res.partial,
            segments: Some(Extension::Fast(dense_res.segments)),
        };

        let fd = guard.fd_work();
        let driver_counters = run.observed.counters;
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
            (None, None) if run.observed.success => Status::Success,
            (None, None) => Status::Failed(failure_reason(
                run.partial.as_ref(),
                run.attempts,
                &adaptive,
            )),
        };
        let stop = run.partial.as_ref().map(|partial| StopRecord {
            t: partial.t,
            reason: (&partial.reason).into(),
            last_failure: partial.last_failure.as_ref().map(Into::into),
        });
        let (t, y) = match &run.segments {
            Some(Extension::Fast(segs)) => (
                segs.times().to_vec(),
                (0..=segs.len()).map(|k| segs.state(k).to_vec()).collect(),
            ),
            _ => (run.observed.t, run.observed.y),
        };
        let stats = Stats {
            schema: STATS_SCHEMA,
            options: opts.clone(),
            matrix_free_linear: None,
            adaptive: (&adaptive).into(),
            t_span,
            y0: y0.to_vec(),
            dimension: problem.dimension,
            autonomous: problem.autonomous,
            time_derivative: problem.time_derivative.is_some(),
            jacobian: jacobian_record,
            tier_requested: opts.tier,
            tier_executed: Tier::Performance,
            route: run.route,
            attempts: run.attempts,
            accepted_steps: run.accepted_steps,
            rejected_steps: run.rejected_steps,
            internal_steps: run.observed.internal_steps,
            output_clipped_steps: run.observed.output_clipped_steps,
            counters: (&counters).into(),
            driver_counters: (&driver_counters).into(),
            driver_work: run.driver_work,
            finite_difference: fd,
            callbacks: guard.callback_work(),
            stop,
            driver_message: run.observed.message,
            terminal_event: None,
            event_evaluations: 0,
            event_transaction: None,
        };
        Ok(Solution {
            t,
            y,
            stats,
            status,
            events: Vec::new(),
            splices: Vec::new(),
            extension: run.segments,
        })
    }

    #[cfg(feature = "polynomial-events")]
    pub(crate) fn solve_dense_controlled(
        problem: &Problem,
        span: (f64, f64),
        y: &[f64],
        opts: &Options,
        accept: &mut DenseControl<'_>,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_clients_and_events(
            problem,
            span,
            y,
            opts,
            &[],
            None,
            crate::MfStageSolvePolicy::Shipped,
            BandedStagePolicy::Shipped,
            None,
            None,
            None,
            None,
            Some(accept),
            None,
        )
    }

    #[cfg(feature = "polynomial-events")]
    pub(crate) fn solve_dense_stage_client(
        problem: &Problem,
        span: (f64, f64),
        y: &[f64],
        opts: &Options,
        client: Box<dyn rodas5p_integrators::StageLinearSystem>,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_clients_and_events(
            problem,
            span,
            y,
            opts,
            &[],
            None,
            crate::MfStageSolvePolicy::Shipped,
            BandedStagePolicy::Shipped,
            None,
            None,
            None,
            None,
            None,
            Some(client),
        )
    }

    /// Opt-in sparse direct stage solve reusing a caller-owned [`SparseLuStageClient`]
    /// across integrations (Track A2 symbolic reuse).
    ///
    /// Validates `client.dimension() == problem.dimension` and the sparse-direct route
    /// preconditions before any callback, clears numeric state via
    /// [`SparseLuStageClient::reset_numeric_state`] before and after the run, and
    /// returns both the [`Solution`] and the reset [`SparseLuStageClient`].
    /// Default [`Rodas5p::solve`] and [`crate::VigilODE::solve_sparse`] behavior is unchanged.
    pub fn solve_prepared_sparse(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        client: SparseLuStageClient,
    ) -> Result<(Solution, SparseLuStageClient), SolveError> {
        let (result, client) =
            Self::solve_prepared_sparse_recovering(problem, t_span, y0, opts, client);
        result.map(|solution| (solution, client))
    }

    /// Preflight before a cache lends its client. No callback or mutation.
    pub(crate) fn validate_prepared_sparse(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        client_dimension: usize,
    ) -> Result<(), SolveError> {
        if opts.dense_output && opts.interior_error == InteriorError::Enforce {
            return Err(SolveError::Unsupported(
                Unsupported::PreparedSparseInteriorEnforce,
            ));
        }
        if !matches!(problem.jacobian, Jacobian::SparseJvp { .. })
            || problem.mass.is_some()
            || problem.band.is_some()
        {
            return Err(SolveError::Unsupported(
                Unsupported::SparsePolicyRequiresSparsePattern,
            ));
        }
        if client_dimension != problem.dimension {
            return Err(SolveError::InvalidInput(format!(
                "prepared sparse client dimension {} does not match problem dimension {}",
                client_dimension, problem.dimension
            )));
        }
        validate_with_jvp_dense(problem, t_span, y0, opts, true)?;
        Ok(())
    }

    /// Recover symbolic storage on every ordinary return, including native Err.
    pub(crate) fn solve_prepared_sparse_recovering(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        mut client: SparseLuStageClient,
    ) -> (Result<Solution, SolveError>, SparseLuStageClient) {
        if let Err(error) =
            Self::validate_prepared_sparse(problem, t_span, y0, opts, client.dimension())
        {
            return (Err(error), client);
        }
        client.reset_numeric_state();
        let colours = client.colours();
        let stored_entries = client.stored_entries();
        let lu_path = client.lu_path().into();

        struct ReturningSparseClient {
            inner: Option<SparseLuStageClient>,
            slot: Arc<Mutex<Option<SparseLuStageClient>>>,
        }
        impl Drop for ReturningSparseClient {
            fn drop(&mut self) {
                if let Some(mut c) = self.inner.take() {
                    c.reset_numeric_state();
                    *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(c);
                }
            }
        }
        impl rodas5p_integrators::StageLinearSystem for ReturningSparseClient {
            fn dimension(&self) -> usize {
                self.inner
                    .as_ref()
                    .expect("sparse client present")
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
                    .expect("sparse client present")
                    .linearize(problem, t, y, counters)
            }
            fn begin_attempt(&mut self, t: f64, y: &[f64], h: f64) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("sparse client present")
                    .begin_attempt(t, y, h)
            }
            fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("sparse client present")
                    .factor(inv_h_gamma, counters)
            }
            fn solve_in_place(
                &mut self,
                b: &mut [f64],
                counters: &mut WorkCounters,
            ) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("sparse client present")
                    .solve_in_place(b, counters)
            }
        }

        let slot = Arc::new(Mutex::new(None));
        let wrapped: Box<dyn rodas5p_integrators::StageLinearSystem> =
            Box::new(ReturningSparseClient {
                inner: Some(client),
                slot: Arc::clone(&slot),
            });
        let result = Self::solve_stage_client_internal(
            problem,
            t_span,
            y0,
            opts,
            wrapped,
            Some((colours, stored_entries, lu_path)),
            true,
        )
        .map(|(solution, returned_box)| {
            drop(returned_box);
            solution
        });
        let mut returned = slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .expect("sparse client returned on drop");
        returned.reset_numeric_state();
        (result, returned)
    }

    /// Opt-in stage linear-system solve using a caller-supplied [`StageLinearSystem`]
    /// (for example [`rodas5p_integrators::VerifiedCurrentSparseClient`]), returning both
    /// the [`Solution`] and the client after integration.
    pub fn solve_stage_client_opt_in(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        client: Box<dyn rodas5p_integrators::StageLinearSystem>,
    ) -> Result<(Solution, Box<dyn rodas5p_integrators::StageLinearSystem>), SolveError> {
        let (sol, ret) =
            Self::solve_stage_client_internal(problem, t_span, y0, opts, client, None, false)?;
        Ok((sol, ret.expect("non-dense client returned")))
    }

    /// Opt-in solve using a [`rodas5p_integrators::VerifiedCurrentSparseClient`], returning
    /// the [`Solution`] together with the reclaimed client (numeric state reset, symbolic LU
    /// retained) so warm diagnostic ablations isolate `numeric_refresh = verified_current`
    /// without discarding symbolic reuse.
    pub fn solve_verified_current_sparse(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        mut client: rodas5p_integrators::VerifiedCurrentSparseClient,
    ) -> Result<(Solution, rodas5p_integrators::VerifiedCurrentSparseClient), SolveError> {
        use std::sync::{Arc, Mutex, PoisonError};

        client.reset_numeric_state();
        let colours = client.inner().colours();
        let stored_entries = client.inner().stored_entries();
        let lu_path: crate::SparseLuPathRecord = client.inner().lu_path().into();

        struct ReturningVerifiedClient {
            inner: Option<rodas5p_integrators::VerifiedCurrentSparseClient>,
            slot: Arc<Mutex<Option<rodas5p_integrators::VerifiedCurrentSparseClient>>>,
        }
        impl Drop for ReturningVerifiedClient {
            fn drop(&mut self) {
                if let Some(c) = self.inner.take() {
                    *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(c);
                }
            }
        }
        impl rodas5p_integrators::StageLinearSystem for ReturningVerifiedClient {
            fn dimension(&self) -> usize {
                self.inner
                    .as_ref()
                    .expect("verified client present")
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
                    .expect("verified client present")
                    .linearize(problem, t, y, counters)
            }
            fn begin_attempt(&mut self, t: f64, y: &[f64], h: f64) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("verified client present")
                    .begin_attempt(t, y, h)
            }
            fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("verified client present")
                    .factor(inv_h_gamma, counters)
            }
            fn solve_in_place(
                &mut self,
                b: &mut [f64],
                counters: &mut WorkCounters,
            ) -> CoreResult<()> {
                self.inner
                    .as_mut()
                    .expect("verified client present")
                    .solve_in_place(b, counters)
            }
        }

        let slot = Arc::new(Mutex::new(None));
        let wrapped: Box<dyn rodas5p_integrators::StageLinearSystem> =
            Box::new(ReturningVerifiedClient {
                inner: Some(client),
                slot: Arc::clone(&slot),
            });
        let (mut sol, returned_box) = Self::solve_stage_client_internal(
            problem,
            t_span,
            y0,
            opts,
            wrapped,
            Some((colours, stored_entries, lu_path)),
            false,
        )?;
        drop(returned_box);
        let mut returned = slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .expect("verified sparse client returned on drop");
        returned.reset_numeric_state();
        if let DriverWork::SparseClient {
            colours: c,
            stored_entries: s,
            lu_path: p,
            ..
        } = &mut sol.stats.driver_work
        {
            *c = colours;
            *s = stored_entries;
            *p = lu_path;
        }
        Ok((sol, returned))
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_stage_client_internal(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        client: Box<dyn rodas5p_integrators::StageLinearSystem>,
        sparse_meta: Option<(usize, usize, crate::SparseLuPathRecord)>,
        allow_dense: bool,
    ) -> Result<
        (
            Solution,
            Option<Box<dyn rodas5p_integrators::StageLinearSystem>>,
        ),
        SolveError,
    > {
        let atol = validate_with_jvp_dense(problem, t_span, y0, opts, allow_dense)?;
        if problem.mass.is_some() || problem.band.is_some() || (opts.dense_output && !allow_dense) {
            return Err(SolveError::Unsupported(
                Unsupported::SparsePolicyRequiresSparsePattern,
            ));
        }
        if client.dimension() != problem.dimension {
            return Err(SolveError::InvalidInput(format!(
                "stage client dimension {} does not match problem dimension {}",
                client.dimension(),
                problem.dimension
            )));
        }
        let adaptive = AdaptiveStepConfig {
            rtol: opts.rtol,
            atol: atol.adaptive_atol(),
            initial_step: opts.h0,
            max_attempts: opts.max_steps,
            ..AdaptiveStepConfig::default()
        };
        adaptive
            .validate()
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let mut times = vec![t_span.0];
        if t_span.1 > t_span.0 {
            times.push(t_span.1);
        }
        let schedule =
            OutputSchedule::new(times).map_err(|e| SolveError::InvalidInput(e.to_string()))?;

        let guard = Arc::new(Guard::default());
        let lowered = match &problem.jacobian {
            Jacobian::SparseJvp { jvp, .. } => Some(Problem {
                jacobian: Jacobian::Jvp(jvp.clone()),
                ..problem.clone()
            }),
            _ => None,
        };
        let (ode, _plan, jacobian_record) =
            build(lowered.as_ref().unwrap_or(problem), &guard, false)?;
        let n = problem.dimension;
        let component_atol = match &atol {
            AtolSpec::Scalar(value) => vec![*value; n],
            AtolSpec::Vector(values) => values.to_vec(),
        };
        let (entry_point, fast, partial, segments, returned_client, interior) =
            if opts.dense_output {
                let (entry_point, dense_result) = match opts.interior_error {
                InteriorError::Off => (
                    "integrate_rodas5p_fast_client_dense_observed",
                    rodas5p_integrators::integrate_rodas5p_fast_client_dense_observed(
                        &ode, client, t_span, y0, &adaptive, &component_atol,
                    ),
                ),
                InteriorError::WFilteredEnforce => (
                    "integrate_rodas5p_fast_client_dense_observed_with_interior",
                    rodas5p_integrators::integrate_rodas5p_fast_client_dense_observed_with_interior(
                        &ode, client, t_span, y0, &adaptive, &component_atol,
                        FastInteriorControl::WFilteredEnforce,
                    ),
                ),
                InteriorError::Enforce => {
                    return Err(SolveError::Unsupported(Unsupported::PreparedSparseInteriorEnforce));
                }
            };
                let dense_res = dense_result.map_err(|e| driver_error(e, &guard))?;
                let interior = (opts.interior_error == InteriorError::WFilteredEnforce)
                    .then_some((dense_res.interior, dense_res.segments.len()));
                (
                    entry_point,
                    dense_res.fast,
                    dense_res.partial,
                    Some(Extension::Fast(dense_res.segments)),
                    None,
                    interior,
                )
            } else {
                let (fast, partial, returned_client) =
                    integrate_rodas5p_fast_client_observed_with_atol(
                        &ode,
                        client,
                        t_span,
                        y0,
                        &adaptive,
                        &schedule,
                        &component_atol,
                    )
                    .map_err(|e| driver_error(e, &guard))?;
                (
                    ENTRY_SPARSE_CLIENT,
                    fast,
                    partial,
                    None,
                    Some(returned_client),
                    None,
                )
            };

        let driver_work = match sparse_meta {
            Some((colours, stored_entries, lu_path)) => match interior {
                Some((interior, segments)) => DriverWork::SparseClientDense {
                    jacobian_reuses: fast.jacobian_reuses,
                    client: SPARSE_LU_CLIENT_ID,
                    lu_path,
                    colours,
                    stored_entries,
                    interior: (&interior).into(),
                    segments,
                },
                None => DriverWork::SparseClient {
                    jacobian_reuses: fast.jacobian_reuses,
                    client: SPARSE_LU_CLIENT_ID,
                    lu_path,
                    colours,
                    stored_entries,
                },
            },
            None => DriverWork::Dense {
                jacobian_reuses: fast.jacobian_reuses,
                lu: (&fast.lu).into(),
            },
        };
        let run = Run {
            route: RouteRecord {
                entry_point,
                driver_id: fast.driver,
                routing: None,
            },
            observed: fast.observed,
            attempts: fast.attempts,
            accepted_steps: fast.accepted_steps,
            rejected_steps: fast.rejected_steps,
            matrix_free: false,
            driver_work,
            partial,
            segments,
        };

        let fd = guard.fd_work();
        let driver_counters = run.observed.counters;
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
            (None, None) if run.observed.success => Status::Success,
            (None, None) => Status::Failed(failure_reason(
                run.partial.as_ref(),
                run.attempts,
                &adaptive,
            )),
        };
        let stop = run.partial.as_ref().map(|partial| StopRecord {
            t: partial.t,
            reason: (&partial.reason).into(),
            last_failure: partial.last_failure.as_ref().map(Into::into),
        });
        let (t, y) = match &run.segments {
            Some(Extension::Fast(segs)) => (
                segs.times().to_vec(),
                (0..=segs.len()).map(|k| segs.state(k).to_vec()).collect(),
            ),
            _ => {
                let (mut t, mut y) = (run.observed.t, run.observed.y);
                if let Some(partial) = run.partial
                    && t.last().is_none_or(|&last| last < partial.t)
                {
                    t.push(partial.t);
                    y.push(partial.y);
                }
                (t, y)
            }
        };
        let stats = Stats {
            schema: STATS_SCHEMA,
            options: opts.clone(),
            matrix_free_linear: None,
            adaptive: (&adaptive).into(),
            t_span,
            y0: y0.to_vec(),
            dimension: problem.dimension,
            autonomous: problem.autonomous,
            time_derivative: problem.time_derivative.is_some(),
            jacobian: jacobian_record,
            tier_requested: opts.tier,
            tier_executed: Tier::Performance,
            route: run.route,
            attempts: run.attempts,
            accepted_steps: run.accepted_steps,
            rejected_steps: run.rejected_steps,
            internal_steps: run.observed.internal_steps,
            output_clipped_steps: run.observed.output_clipped_steps,
            counters: (&counters).into(),
            driver_counters: (&driver_counters).into(),
            driver_work: run.driver_work,
            finite_difference: fd,
            callbacks: guard.callback_work(),
            stop,
            driver_message: run.observed.message,
            terminal_event: None,
            event_evaluations: 0,
            event_transaction: None,
        };
        let mut solution = Solution {
            t,
            y,
            stats,
            status,
            events: Vec::new(),
            splices: Vec::new(),
            extension: run.segments,
        };
        let (evaluations, terminal) = if guard.fatal().is_some() || guard.ceiling_hit().is_some() {
            (0, None)
        } else {
            crate::events::locate(&mut solution, &problem.events)
        };
        solution.stats.event_evaluations = evaluations;
        solution.stats.terminal_event = terminal;
        Ok((solution, returned_client))
    }

    /// The sparse direct stage client on the declared pattern (UC-P1). Refused before any
    /// callback outside the route ([`crate::capabilities::sparse_direct_unsupported`]).
    pub(crate) fn solve_sparse_direct(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        path: SparseLuPath,
    ) -> Result<Solution, SolveError> {
        Self::solve_sparse_direct_with_colouring(problem, t_span, y0, opts, path, None)
    }

    pub(crate) fn solve_sparse_direct_with_colouring(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        path: SparseLuPath,
        colours: Option<&[usize]>,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_clients_and_events(
            problem,
            t_span,
            y0,
            opts,
            &[],
            None,
            crate::MfStageSolvePolicy::Shipped,
            BandedStagePolicy::Shipped,
            None,
            Some(OptInStages::SparseDirect(path, colours)),
            None,
            #[cfg(feature = "polynomial-events")]
            None,
            #[cfg(feature = "polynomial-events")]
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_with_clients_and_events(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        interior: &[f64],
        work_ceiling: Option<u64>,
        stage_policy: crate::MfStageSolvePolicy,
        banded_policy: BandedStagePolicy,
        separable: Option<&SeparableStages>,
        opt_in: Option<OptInStages<'_>>,
        event_policy: Option<crate::EventTransactionPolicy>,
        #[cfg(feature = "polynomial-events")] mut poly: Option<
            &mut crate::polynomial_events::PolyTransaction<'_>,
        >,
        #[cfg(feature = "polynomial-events")] mut dense_accept: Option<&mut DenseControl<'_>>,
        mut native_dense_client: Option<Box<dyn rodas5p_integrators::StageLinearSystem>>,
    ) -> Result<Solution, SolveError> {
        let atol = validate(problem, t_span, y0, opts)?;
        let (sparse, preconditioner) = match opt_in {
            Some(OptInStages::SparseDirect(path, colours)) => (Some((path, colours)), None),
            Some(OptInStages::Preconditioned(preconditioner)) => (None, Some(preconditioner)),
            None => (None, None),
        };
        // The sparse stage client replaces the stage linear algebra on a declared pattern
        // only. No callback has run yet.
        if sparse.is_some()
            && let Some(reason) = crate::capabilities::sparse_direct_unsupported(problem, opts)
        {
            return Err(SolveError::Unsupported(reason));
        }
        let sparse = match &problem.jacobian {
            Jacobian::SparseJvp { pattern, jvp } => {
                sparse.map(|(path, colours)| (path, pattern, jvp, colours))
            }
            _ => None,
        };
        let mut adaptive = AdaptiveStepConfig {
            rtol: opts.rtol,
            atol: atol.adaptive_atol(),
            initial_step: opts.h0,
            max_attempts: opts.max_steps,
            ..AdaptiveStepConfig::default()
        };
        if let Some(p) = event_policy {
            p.validate()?;
            if problem.events.is_empty()
                || !opts.dense_output
                || sequential_route(problem, opts)
                || !(t_span.1 - t_span.0).is_finite()
            {
                return Err(SolveError::InvalidInput("event transaction requires declared events, finite span and identity-mass fast dense output".into()));
            }
            if let Some(h) = p.max_step {
                adaptive.max_step = h;
                adaptive.initial_step = adaptive.initial_step.min(h);
                adaptive.max_step_policy = rodas5p_integrators::MaxStepPolicy::StrictRepresentedCap;
            }
        }
        #[cfg(feature = "polynomial-events")]
        if let Some(tx) = poly.as_ref() {
            if !problem.events.is_empty()
                || !opts.dense_output
                || sequential_route(problem, opts)
                || !(t_span.1 - t_span.0).is_finite()
            {
                return Err(SolveError::InvalidInput("declared polynomial event requires identity-mass fast dense route, finite span and no opaque events".into()));
            }
            if let Some(h) = tx.policy.max_step {
                adaptive.max_step = h;
                adaptive.initial_step = adaptive.initial_step.min(h);
                adaptive.max_step_policy = rodas5p_integrators::MaxStepPolicy::StrictRepresentedCap;
            }
        }
        adaptive
            .validate()
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let mut times = Vec::with_capacity(interior.len() + 2);
        times.push(t_span.0);
        times.extend(
            interior
                .iter()
                .copied()
                .filter(|t| *t > t_span.0 && *t < t_span.1),
        );
        if t_span.1 > t_span.0 {
            times.push(t_span.1);
        }
        let schedule =
            OutputSchedule::new(times).map_err(|e| SolveError::InvalidInput(e.to_string()))?;

        let guard = Arc::new(Guard::default());
        #[cfg(feature = "polynomial-events")]
        let controlled_dense = poly.is_some() || dense_accept.is_some();
        #[cfg(not(feature = "polynomial-events"))]
        let controlled_dense = false;
        let mass_fast = crate::mass_fast::admit(problem, opts).is_ok()
            && !stage_policy.is_adaptive()
            && !banded_policy.is_candidate()
            && separable.is_none()
            && sparse.is_none()
            && preconditioner.is_none()
            && event_policy.is_none()
            && !controlled_dense
            && native_dense_client.is_none()
            && (!opts.dense_output || interior.is_empty());
        let sequential = !mass_fast && sequential_route(problem, opts);
        // The sparse client reads the Jacobian through the JVP, so the problem is lowered
        // as a JVP problem; the mass client owns M, so the fast driver receives mass: None.
        let lowered = if let Some((_, _, jvp, _)) = sparse {
            Some(Problem {
                jacobian: Jacobian::Jvp(jvp.clone()),
                ..problem.clone()
            })
        } else if mass_fast {
            Some(Problem {
                mass: None,
                ..problem.clone()
            })
        } else {
            None
        };
        let (ode, plan, jacobian_record) =
            build(lowered.as_ref().unwrap_or(problem), &guard, sequential)?;
        let plan = if mass_fast { Plan::MassFast } else { plan };
        // Dense output without a mass matrix (and not `Enforce`) runs the
        // fast drivers with a continuous extension, the banded twin for a
        // band Jacobian or a finite-difference band. `validate` refused a
        // declared band on a dense Jacobian here.
        let plan = match plan {
            Plan::Routed { declaration: None } if opts.dense_output && !sequential => {
                Plan::FastDense { band: None }
            }
            Plan::Banded(band) if opts.dense_output && !sequential => {
                Plan::FastDense { band: Some(band) }
            }
            plan => plan,
        };
        // The router takes a scalar `atol` only: a vector on the undeclared
        // dense route calls the dense fast driver itself. `validate` refused
        // every other vector plan that would pass through the router.
        let plan = match (plan, &atol) {
            (Plan::Routed { declaration: None }, AtolSpec::Vector(_)) => Plan::DenseFast,
            (plan, _) => plan,
        };
        // A candidate banded stage policy replaces the stage solver of the banded fast
        // driver only. No callback has run yet.
        if banded_policy.is_candidate()
            && (!matches!(plan, Plan::Banded(_)) || !(1..=2).contains(&banded_policy.workers()))
        {
            return Err(SolveError::Unsupported(
                Unsupported::BandedPolicyRequiresBandedRoute,
            ));
        }
        // The separable stage solver replaces the stage linear algebra of the matrix-free
        // route only; `Verified` mode needs the problem's JVP. No callback has run yet.
        if let Some(stages) = separable {
            let needs_jvp = matches!(stages.mode(), SeparableMode::Verified { .. });
            if sequential
                || opts.dense_output
                || banded_policy.is_candidate()
                || stage_policy.is_adaptive()
                || stages.dimension() != problem.dimension
                || !matches!(plan, Plan::Routed { declaration: None } | Plan::DenseFast)
                || (needs_jvp && ode.jvp_callback().is_none())
            {
                return Err(SolveError::Unsupported(
                    Unsupported::SeparableStagesRequireMatrixFreeRoute,
                ));
            }
        }
        if let Some(ceiling) = work_ceiling {
            // The ceiling bounds driver work. A declared band on a dense
            // provider is verified before any step with a band fill and a
            // dense reference, `2n` charged units; the ceiling starts above
            // them so a bounded trial can never end as a structure refusal.
            let verification = match &plan {
                Plan::Routed {
                    declaration: Some(_),
                } => 2 * problem.dimension as u64,
                _ => 0,
            };
            guard.arm_ceiling(ceiling.saturating_add(verification));
        }

        #[cfg(feature = "polynomial-events")]
        if poly.is_some() && !matches!(plan, Plan::FastDense { .. }) {
            return Err(SolveError::InvalidInput(
                "polynomial event transaction requires fast dense route".into(),
            ));
        }
        if event_policy.is_some() && !matches!(plan, Plan::FastDense { .. }) {
            return Err(SolveError::InvalidInput(
                "event transaction requires fast dense route".into(),
            ));
        }
        #[cfg(feature = "polynomial-events")]
        if dense_accept.is_some()
            && (!problem.events.is_empty()
                || poly.is_some()
                || event_policy.is_some()
                || !opts.dense_output
                || !matches!(plan, Plan::FastDense { .. } | Plan::SequentialDense))
        {
            return Err(SolveError::InvalidInput(
                "controlled native dense route required".into(),
            ));
        }
        if native_dense_client.is_some()
            && (!matches!(plan, Plan::FastDense { band: None })
                || opts.interior_error != InteriorError::Off
                || separable.is_some()
                || !problem.events.is_empty()
                || event_policy.is_some())
        {
            return Err(SolveError::InvalidInput("native dense stage client requires identity mass, no band/events, and InteriorError::Off".into()));
        }
        #[cfg(feature = "polynomial-events")]
        if native_dense_client.is_some() && (poly.is_some() || dense_accept.is_some()) {
            return Err(SolveError::InvalidInput(
                "native dense stage client excludes controlled event path".into(),
            ));
        }
        let mut transaction =
            event_policy.map(|p| crate::events::Transaction::new(&problem.events, p, t_span.0, y0));
        if transaction.as_ref().is_some_and(|t| t.failure.is_some()) {
            let mut stats = Self::empty_stats(problem, opts, t_span.0, y0);
            stats.t_span = t_span;
            stats.adaptive = (&adaptive).into();
            stats.route.entry_point = "event-transaction-initial";
            stats.driver_message = "initial event evaluation failed before integration".into();
            let mut sol = Solution {
                t: vec![t_span.0],
                y: vec![y0.to_vec()],
                stats,
                status: Status::Success,
                events: Vec::new(),
                splices: Vec::new(),
                extension: None,
            };
            transaction
                .take()
                .expect("initial transaction")
                .finish(&mut sol);
            return Ok(sol);
        }
        let run = match plan {
            _ if separable.is_some() => {
                let stages = separable.expect("the guard checked the separable request");
                let n = problem.dimension;
                let report = Arc::new(Mutex::new(SeparableReport::default()));
                let client = stages.client(Arc::clone(&report));
                // The client driver takes a vector; equal entries give the scalar's run.
                let component_atol = match &atol {
                    AtolSpec::Scalar(value) => vec![*value; n],
                    AtolSpec::Vector(values) => values.to_vec(),
                };
                let (fast, partial, _client) = integrate_rodas5p_fast_client_observed_with_atol(
                    &ode,
                    client,
                    t_span,
                    y0,
                    &adaptive,
                    &schedule,
                    &component_atol,
                )
                .map_err(|e| driver_error(e, &guard))?;
                let report = *report.lock().unwrap_or_else(PoisonError::into_inner);
                Run {
                    route: RouteRecord {
                        entry_point: ENTRY_SEPARABLE_CLIENT,
                        driver_id: fast.driver,
                        routing: None,
                    },
                    observed: fast.observed,
                    attempts: fast.attempts,
                    accepted_steps: fast.accepted_steps,
                    rejected_steps: fast.rejected_steps,
                    matrix_free: true,
                    driver_work: DriverWork::SeparableClient {
                        jacobian_reuses: fast.jacobian_reuses,
                        client: SEPARABLE_STAGE_CLIENT_ID,
                        report,
                    },
                    partial,
                    segments: None,
                }
            }
            _ if sparse.is_some() => {
                let (path, pattern, _, explicit) =
                    sparse.expect("the guard checked the sparse request");
                let n = problem.dimension;
                let rows: Vec<Vec<usize>> = (0..n).map(|i| pattern.row(i).to_vec()).collect();
                let pattern = ClientPattern::from_rows(n, &rows)
                    .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
                let client = match explicit {
                    Some(colours) => SparseLuStageClient::with_colouring(&pattern, path, colours),
                    None => SparseLuStageClient::with_path(&pattern, path),
                }
                .map_err(|e| driver_error(e, &guard))?;
                let (colours, stored_entries) = (client.colours(), client.stored_entries());
                let lu_path = client.lu_path().into();
                // The client driver takes a vector; equal entries give the scalar's run.
                let component_atol = match &atol {
                    AtolSpec::Scalar(value) => vec![*value; n],
                    AtolSpec::Vector(values) => values.to_vec(),
                };
                let (fast, partial, _client) = integrate_rodas5p_fast_client_observed_with_atol(
                    &ode,
                    Box::new(client),
                    t_span,
                    y0,
                    &adaptive,
                    &schedule,
                    &component_atol,
                )
                .map_err(|e| driver_error(e, &guard))?;
                Run {
                    route: RouteRecord {
                        entry_point: ENTRY_SPARSE_CLIENT,
                        driver_id: fast.driver,
                        routing: None,
                    },
                    observed: fast.observed,
                    attempts: fast.attempts,
                    accepted_steps: fast.accepted_steps,
                    rejected_steps: fast.rejected_steps,
                    matrix_free: false,
                    driver_work: DriverWork::SparseClient {
                        jacobian_reuses: fast.jacobian_reuses,
                        client: SPARSE_LU_CLIENT_ID,
                        lu_path,
                        colours,
                        stored_entries,
                    },
                    partial,
                    segments: None,
                }
            }
            _ if preconditioner.is_some() => {
                let preconditioner = preconditioner.expect("the guard of this arm");
                let run = integrate_rodas5p_mf_fast_observed_preconditioned(
                    &ode,
                    t_span,
                    y0,
                    &adaptive,
                    &schedule,
                    MfPreconditionedOptions {
                        linear: RoutingOptions::default().matrix_free,
                        policy: stage_policy,
                        preconditioner: preconditioner.operator(),
                    },
                )
                .map_err(|e| driver_error(e, &guard))?;
                let fast = run.result;
                Run {
                    route: RouteRecord {
                        entry_point: ENTRY_MF_PRECONDITIONED,
                        driver_id: fast.driver,
                        routing: None,
                    },
                    observed: fast.observed,
                    attempts: fast.attempts,
                    accepted_steps: fast.accepted_steps,
                    rejected_steps: fast.rejected_steps,
                    matrix_free: true,
                    driver_work: DriverWork::PreconditionedMatrixFree {
                        state_reuses: fast.state_reuses,
                        preconditioner: run.preconditioner,
                        policy: stage_policy,
                        preparations: run.work.preparations,
                        applications: run.work.applications,
                        stage_solves: run.stage_solves.completed_solves,
                        columns: run.stage_solves.columns,
                        longest_cycle: run.stage_solves.longest_cycle,
                    },
                    partial: fast.partial,
                    segments: None,
                }
            }
            Plan::Routed { declaration } => {
                let ode = match declaration {
                    Some(declaration) => ode
                        .with_declared_structure(declaration)
                        .map_err(|e| SolveError::InvalidInput(e.to_string()))?,
                    None => ode,
                };
                // The matrix-free route keeps its small GMRES least-squares
                // buffers (SPD04/SP02, bitwise the same as the allocating
                // solve); `driver_work.krylov_workspace` records the choice.
                let routing = RoutingOptions {
                    krylov_ls_workspace: true,
                    matrix_free_policy: stage_policy,
                    ..RoutingOptions::default()
                };
                let routed = integrate_rodas5p_routed_observed_with_options(
                    &ode, t_span, y0, &adaptive, &schedule, &routing,
                )
                .map_err(|e| match e {
                    RoutingError::Structure(s) => SolveError::StructureRefused(s.to_string()),
                    RoutingError::Integration(c) => driver_error(c, &guard),
                })?;
                let (driver_id, attempts, accepted, rejected, driver_work) = match &routed.run {
                    RoutedRun::Banded(r) => (
                        r.fast.driver,
                        r.fast.attempts,
                        r.fast.accepted_steps,
                        r.fast.rejected_steps,
                        DriverWork::Banded {
                            jacobian_reuses: r.fast.jacobian_reuses,
                            lu: (&r.fast.lu).into(),
                            banded: (&r.work).into(),
                        },
                    ),
                    RoutedRun::Dense(r) => (
                        r.driver,
                        r.attempts,
                        r.accepted_steps,
                        r.rejected_steps,
                        DriverWork::Dense {
                            jacobian_reuses: r.jacobian_reuses,
                            lu: (&r.lu).into(),
                        },
                    ),
                    RoutedRun::MatrixFree(r) => (
                        r.driver,
                        r.attempts,
                        r.accepted_steps,
                        r.rejected_steps,
                        DriverWork::MatrixFree {
                            state_reuses: r.state_reuses,
                            gcrodr_policy: r.gcrodr_policy,
                            krylov_workspace: r.krylov_workspace,
                            start_policy: r.start_policy,
                            recycle_scope: r.recycle_scope,
                            start_telemetry: r.start_telemetry.as_ref().map(|t| {
                                KrylovStartRecord {
                                    zero_starts: t.zero_starts,
                                    previous_stage_starts: t.previous_stage_starts,
                                    previous_step_starts: t.previous_step_starts,
                                    solver_carried_starts: t.solver_carried_starts,
                                    cross_system_basis_starts: t.cross_system_basis_starts,
                                }
                            }),
                        },
                    ),
                };
                // This facade consumes the routed result. Transfer its owned
                // rows instead of cloning the complete observation table.
                // Driver arithmetic and callback effects have already run.
                let observed = match routed.run {
                    RoutedRun::Banded(r) => r.fast.observed,
                    RoutedRun::Dense(r) => r.observed,
                    RoutedRun::MatrixFree(r) => r.observed,
                };
                Run {
                    observed,
                    attempts,
                    accepted_steps: accepted,
                    rejected_steps: rejected,
                    matrix_free: routed.routing.driver == RoutedDriver::MatrixFree,
                    driver_work,
                    route: RouteRecord {
                        entry_point: ENTRY_ROUTED,
                        driver_id,
                        routing: Some(routed.routing.into()),
                    },
                    partial: routed.partial,
                    segments: None,
                }
            }
            Plan::DenseFast => {
                let AtolSpec::Vector(atol) = &atol else {
                    unreachable!("the direct dense fast plan carries a vector atol")
                };
                let (r, partial) = integrate_rodas5p_fast_observed_with_atol(
                    &ode, t_span, y0, &adaptive, &schedule, atol,
                )
                .map_err(|e| driver_error(e, &guard))?;
                Run {
                    route: RouteRecord {
                        entry_point: ENTRY_DENSE_FAST_ATOL,
                        driver_id: r.driver,
                        routing: None,
                    },
                    observed: r.observed,
                    attempts: r.attempts,
                    accepted_steps: r.accepted_steps,
                    rejected_steps: r.rejected_steps,
                    matrix_free: false,
                    driver_work: DriverWork::Dense {
                        jacobian_reuses: r.jacobian_reuses,
                        lu: (&r.lu).into(),
                    },
                    partial,
                    segments: None,
                }
            }
            Plan::FastDense { band } => {
                let control = match opts.interior_error {
                    InteriorError::Off => FastInteriorControl::Off,
                    InteriorError::WFilteredEnforce => FastInteriorControl::WFilteredEnforce,
                    InteriorError::Enforce => {
                        unreachable!("Enforce routes to the sequential driver")
                    }
                };
                #[cfg(feature = "polynomial-events")]
                let has_poly = poly.is_some() || dense_accept.is_some();
                #[cfg(not(feature = "polynomial-events"))]
                let has_poly = false;
                let (entry_point, result) = if let Some(client) = native_dense_client.take() {
                    let av = match &atol {
                        AtolSpec::Scalar(_) => &[][..],
                        AtolSpec::Vector(v) => v.as_slice(),
                    };
                    (
                        "integrate_rodas5p_fast_client_dense_observed",
                        rodas5p_integrators::integrate_rodas5p_fast_client_dense_observed(
                            &ode, client, t_span, y0, &adaptive, av,
                        ),
                    )
                } else if transaction.is_some() || has_poly {
                    let mut accept = |segments: &rodas5p_integrators::FastDenseSegments| {
                        #[cfg(feature = "polynomial-events")]
                        if let Some(tx) = poly.as_deref_mut() {
                            return tx.inspect(segments);
                        }
                        #[cfg(feature = "polynomial-events")]
                        if let Some(f) = dense_accept.as_deref_mut() {
                            return f(DenseProposal::Fast(segments));
                        }
                        transaction
                            .as_mut()
                            .expect("sampled transaction")
                            .inspect(segments)
                    };
                    let av = match &atol {
                        AtolSpec::Scalar(_) => &[][..],
                        AtolSpec::Vector(v) => v.as_slice(),
                    };
                    (
                        "integrate_rodas5p_fast_dense_with_control",
                        rodas5p_integrators::integrate_rodas5p_fast_dense_with_control(
                            &ode,
                            band.as_ref().map(|b| (b, banded_kernel(b))),
                            t_span,
                            y0,
                            &adaptive,
                            control,
                            av,
                            &mut accept,
                        ),
                    )
                } else {
                    match (&band, &atol) {
                        (None, AtolSpec::Scalar(_)) => (
                            ENTRY_FAST_DENSE,
                            integrate_rodas5p_fast_dense_observed(
                                &ode, t_span, y0, &adaptive, control,
                            ),
                        ),
                        (None, AtolSpec::Vector(atol)) => (
                            ENTRY_FAST_DENSE_ATOL,
                            integrate_rodas5p_fast_dense_observed_with_atol(
                                &ode, t_span, y0, &adaptive, control, atol,
                            ),
                        ),
                        (Some(band), AtolSpec::Scalar(_)) => match banded_kernel(band) {
                            BandedKernel::Indexed => (
                                ENTRY_FAST_BANDED_DENSE,
                                integrate_rodas5p_fast_banded_dense_observed(
                                    &ode, band, t_span, y0, &adaptive, control,
                                ),
                            ),
                            kernel => (
                                ENTRY_FAST_BANDED_DENSE_KERNEL,
                                integrate_rodas5p_fast_banded_dense_observed_with_kernel(
                                    &ode, band, t_span, y0, &adaptive, control, kernel,
                                ),
                            ),
                        },
                        (Some(band), AtolSpec::Vector(atol)) => match banded_kernel(band) {
                            BandedKernel::Indexed => (
                                ENTRY_FAST_BANDED_DENSE_ATOL,
                                integrate_rodas5p_fast_banded_dense_observed_with_atol(
                                    &ode, band, t_span, y0, &adaptive, control, atol,
                                ),
                            ),
                            kernel => (
                                ENTRY_FAST_BANDED_DENSE_ATOL_KERNEL,
                                integrate_rodas5p_fast_banded_dense_observed_with_atol_and_kernel(
                                    &ode, band, t_span, y0, &adaptive, control, atol, kernel,
                                ),
                            ),
                        },
                    }
                };
                let result = result.map_err(|e| driver_error(e, &guard))?;
                let fast = result.fast;
                Run {
                    route: RouteRecord {
                        entry_point,
                        driver_id: fast.driver,
                        routing: None,
                    },
                    attempts: fast.attempts,
                    accepted_steps: fast.accepted_steps,
                    rejected_steps: fast.rejected_steps,
                    matrix_free: false,
                    driver_work: DriverWork::FastDense {
                        banded: band.is_some(),
                        jacobian_reuses: fast.jacobian_reuses,
                        lu: (&fast.lu).into(),
                        band_work: result.banded.as_ref().map(Into::into),
                        interior: (&result.interior).into(),
                        segments: result.segments.len(),
                    },
                    observed: fast.observed,
                    partial: result.partial,
                    segments: Some(Extension::Fast(result.segments)),
                }
            }
            Plan::Banded(band) if banded_policy.is_candidate() => {
                let n = problem.dimension;
                let workers = banded_policy.workers();
                let client: Box<dyn rodas5p_integrators::StageLinearSystem> = match banded_policy {
                    BandedStagePolicy::Tight => Box::new(
                        BandedTightStageLu::new(n, &band).map_err(|e| driver_error(e, &guard))?,
                    ),
                    _ => Box::new(
                        BandedTwoWayStageLu::new(
                            n,
                            &band,
                            if workers == 2 {
                                TwoWayExecution::Join
                            } else {
                                TwoWayExecution::Serial
                            },
                        )
                        .map_err(|e| driver_error(e, &guard))?,
                    ),
                };
                // The client driver takes a vector; equal entries give the scalar's run
                // bit for bit.
                let component_atol = match &atol {
                    AtolSpec::Scalar(value) => vec![*value; n],
                    AtolSpec::Vector(values) => values.to_vec(),
                };
                let run = || {
                    integrate_rodas5p_fast_client_observed_with_atol(
                        &ode,
                        client,
                        t_span,
                        y0,
                        &adaptive,
                        &schedule,
                        &component_atol,
                    )
                };
                let outcome = if workers == 2 {
                    // The join of the two fronts must start on a pool thread.
                    rayon::ThreadPoolBuilder::new()
                        .num_threads(2)
                        .build()
                        .map_err(|e| SolveError::Driver(e.to_string()))?
                        .install(run)
                } else {
                    run()
                };
                let (fast, partial, _client) = outcome.map_err(|e| driver_error(e, &guard))?;
                Run {
                    route: RouteRecord {
                        entry_point: ENTRY_BANDED_CLIENT,
                        driver_id: fast.driver,
                        routing: None,
                    },
                    observed: fast.observed,
                    attempts: fast.attempts,
                    accepted_steps: fast.accepted_steps,
                    rejected_steps: fast.rejected_steps,
                    matrix_free: false,
                    driver_work: DriverWork::BandedClient {
                        jacobian_reuses: fast.jacobian_reuses,
                        lu: (&fast.lu).into(),
                        client: banded_policy
                            .client_id()
                            .expect("a candidate policy has a client"),
                        workers,
                    },
                    partial,
                    segments: None,
                }
            }
            Plan::Banded(band) => {
                let (entry_point, result) = match (&atol, banded_kernel(&band)) {
                    (AtolSpec::Scalar(_), BandedKernel::Indexed) => (
                        ENTRY_BANDED,
                        integrate_rodas5p_fast_banded_observed(
                            &ode, &band, t_span, y0, &adaptive, &schedule,
                        ),
                    ),
                    (AtolSpec::Scalar(_), kernel) => (
                        ENTRY_BANDED_KERNEL,
                        integrate_rodas5p_fast_banded_observed_with_kernel(
                            &ode, &band, t_span, y0, &adaptive, &schedule, kernel,
                        ),
                    ),
                    (AtolSpec::Vector(atol), BandedKernel::Indexed) => (
                        ENTRY_BANDED_ATOL,
                        integrate_rodas5p_fast_banded_observed_with_atol(
                            &ode, &band, t_span, y0, &adaptive, &schedule, atol,
                        ),
                    ),
                    (AtolSpec::Vector(atol), kernel) => (
                        ENTRY_BANDED_ATOL_KERNEL,
                        integrate_rodas5p_fast_banded_observed_with_atol_and_kernel(
                            &ode, &band, t_span, y0, &adaptive, &schedule, atol, kernel,
                        ),
                    ),
                };
                let result = result.map_err(|e| driver_error(e, &guard))?;
                Run {
                    route: RouteRecord {
                        entry_point,
                        driver_id: result.fast.driver,
                        routing: None,
                    },
                    observed: result.fast.observed,
                    attempts: result.fast.attempts,
                    accepted_steps: result.fast.accepted_steps,
                    rejected_steps: result.fast.rejected_steps,
                    matrix_free: false,
                    driver_work: DriverWork::Banded {
                        jacobian_reuses: result.fast.jacobian_reuses,
                        lu: (&result.fast.lu).into(),
                        banded: (&result.work).into(),
                    },
                    partial: result.partial,
                    segments: None,
                }
            }
            Plan::MassFast => {
                let n = problem.dimension;
                let mass = problem
                    .mass
                    .as_deref()
                    .expect("the mass-fast plan carries a mass matrix");
                let client = MassDenseLuClient::new(n, mass)
                    .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
                let component_atol = match &atol {
                    AtolSpec::Scalar(value) => vec![*value; n],
                    AtolSpec::Vector(values) => values.to_vec(),
                };
                if opts.dense_output {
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
                        InteriorError::Enforce => {
                            unreachable!("Enforce routes to the sequential driver")
                        }
                    };
                    let result = result.map_err(|e| driver_error(e, &guard))?;
                    let fast = result.fast;
                    Run {
                        route: RouteRecord {
                            entry_point,
                            driver_id: fast.driver,
                            routing: None,
                        },
                        attempts: fast.attempts,
                        accepted_steps: fast.accepted_steps,
                        rejected_steps: fast.rejected_steps,
                        matrix_free: false,
                        driver_work: DriverWork::FastDense {
                            banded: false,
                            jacobian_reuses: fast.jacobian_reuses,
                            lu: LuRecord::Client,
                            band_work: None,
                            interior: (&result.interior).into(),
                            segments: result.segments.len(),
                        },
                        observed: fast.observed,
                        partial: result.partial,
                        segments: Some(Extension::Fast(result.segments)),
                    }
                } else {
                    let (fast, partial, _client) =
                        integrate_rodas5p_fast_client_observed_with_atol(
                            &ode,
                            Box::new(client),
                            t_span,
                            y0,
                            &adaptive,
                            &schedule,
                            &component_atol,
                        )
                        .map_err(|e| driver_error(e, &guard))?;
                    Run {
                        route: RouteRecord {
                            entry_point: ENTRY_MASS_FAST_ENDPOINT,
                            driver_id: fast.driver,
                            routing: None,
                        },
                        observed: fast.observed,
                        attempts: fast.attempts,
                        accepted_steps: fast.accepted_steps,
                        rejected_steps: fast.rejected_steps,
                        matrix_free: false,
                        driver_work: DriverWork::Dense {
                            jacobian_reuses: fast.jacobian_reuses,
                            lu: LuRecord::Client,
                        },
                        partial,
                        segments: None,
                    }
                }
            }
            Plan::SequentialDense => {
                // Dense output samples the interior estimate on every
                // step, since `Solution::at` may evaluate any of them;
                // without it only the endpoint is returned and controlled.
                let (control, interior_sampling) = if opts.dense_output {
                    let control = match opts.interior_error {
                        InteriorError::WFilteredEnforce => DenseErrorControl::WFilteredEnforce,
                        InteriorError::Enforce => DenseErrorControl::Enforce,
                        InteriorError::Off => DenseErrorControl::Off,
                    };
                    (control, InteriorSampling::EveryStep)
                } else {
                    (DenseErrorControl::Off, InteriorSampling::OutputTimes)
                };
                // `None` is the sequential step's default: the direct LU.
                let linear_solver = LinearSolverConfig::default();
                // Without dense output no continuous extension is returned,
                // so the run does not record one (10 n f64 per accepted
                // step); the run is otherwise bit for bit the same.
                let plan_out = OutputSamplingPlan::dense(schedule.clone());
                #[cfg(feature = "polynomial-events")]
                let controlled = if let Some(f) = dense_accept.as_deref_mut() {
                    let mut accept = |seg: &rodas5p_integrators::Rodas5pDenseSegment| {
                        f(DenseProposal::Sequential(seg))
                    };
                    Some(rodas5p_integrators::integrate_adaptive_dense_observed_with_segments_and_control(&ode,t_span,y0,&adaptive,&plan_out,control,interior_sampling,&mut accept).map_err(|e| driver_error(e,&guard))?)
                } else {
                    None
                };
                #[cfg(not(feature = "polynomial-events"))]
                let controlled: Option<AdaptiveDenseSegmentRun> = None;
                let run = if let Some(run) = controlled {
                    run
                } else if opts.dense_output {
                    integrate_adaptive_dense_observed_with_segments(
                        &ode,
                        t_span,
                        y0,
                        IntegrationMethod::Sequential,
                        None,
                        None,
                        &adaptive,
                        &plan_out,
                        control,
                        interior_sampling,
                    )
                    .map_err(|e| driver_error(e, &guard))?
                } else {
                    let (result, report, partial) = integrate_adaptive_dense_observed_with_partial(
                        &ode,
                        t_span,
                        y0,
                        IntegrationMethod::Sequential,
                        None,
                        None,
                        &adaptive,
                        &plan_out,
                        control,
                        interior_sampling,
                    )
                    .map_err(|e| driver_error(e, &guard))?;
                    AdaptiveDenseSegmentRun {
                        result,
                        report,
                        segments: Vec::new(),
                        partial,
                    }
                };
                let diagnostics = &run.result.diagnostics;
                Run {
                    attempts: diagnostics.attempts,
                    accepted_steps: diagnostics.accepted_macro_steps,
                    rejected_steps: diagnostics.rejected_macro_steps,
                    route: RouteRecord {
                        entry_point: if opts.dense_output {
                            ENTRY_SEQUENTIAL_DENSE
                        } else {
                            ENTRY_SEQUENTIAL_NO_SEGMENTS
                        },
                        driver_id: RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID,
                        routing: None,
                    },
                    matrix_free: false,
                    driver_work: DriverWork::SequentialDense {
                        control: (&control).into(),
                        interior_sampling: (&interior_sampling).into(),
                        linear_solver: (&linear_solver).into(),
                        samples: run.report.samples.len(),
                        interior_rejections: run
                            .report
                            .samples
                            .iter()
                            .filter(|sample| !sample.accepted)
                            .count(),
                        unavailable: run.report.unavailable,
                        estimate_failures: run.report.estimate_failures,
                        max_accepted_estimate: run.report.max_accepted_estimate(),
                        estimate_counters: (&run.report.counters).into(),
                        segments: run.segments.len(),
                    },
                    observed: run.result.observed,
                    partial: run.partial,
                    segments: opts
                        .dense_output
                        .then_some(Extension::Sequential(run.segments)),
                }
            }
        };

        let fd = guard.fd_work();
        let driver_counters = run.observed.counters;
        let mut counters: WorkCounters = driver_counters;
        counters.rhs_calls += fd.rhs_calls;
        counters.rhs_evaluations += fd.rhs_calls;
        // A failed color build need not evaluate every color. Charge actual
        // user entries, not a nominal color count times attempted builds.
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
            (None, None) if run.observed.success => Status::Success,
            (None, None) => Status::Failed(failure_reason(
                run.partial.as_ref(),
                run.attempts,
                &adaptive,
            )),
        };

        // Preserve the scalar stop record before transferring any accepted
        // partial-state row into the public output.
        let stop = run.partial.as_ref().map(|partial| StopRecord {
            t: partial.t,
            reason: (&partial.reason).into(),
            last_failure: partial.last_failure.as_ref().map(Into::into),
        });

        // The returned states: every accepted step under dense output;
        // otherwise the driver's samples, followed after a failure by the
        // last accepted state.
        let (t, y) = match &run.segments {
            Some(Extension::Fast(segments)) => (
                segments.times().to_vec(),
                (0..=segments.len())
                    .map(|k| segments.state(k).to_vec())
                    .collect(),
            ),
            Some(Extension::Sequential(segments)) => {
                let mut t = Vec::with_capacity(segments.len() + 1);
                let mut y = Vec::with_capacity(segments.len() + 1);
                t.push(t_span.0);
                y.push(y0.to_vec());
                for segment in segments {
                    t.push(segment.t_new);
                    y.push(segment.y_new.clone());
                }
                (t, y)
            }
            None => {
                let (mut t, mut y) = (run.observed.t, run.observed.y);
                if let Some(partial) = run.partial
                    && t.last().is_none_or(|&last| last < partial.t)
                {
                    t.push(partial.t);
                    y.push(partial.y);
                }
                (t, y)
            }
        };

        let stats = Stats {
            schema: STATS_SCHEMA,
            options: opts.clone(),
            matrix_free_linear: run
                .matrix_free
                .then(|| (&RoutingOptions::default().matrix_free).into()),
            adaptive: (&adaptive).into(),
            t_span,
            y0: y0.to_vec(),
            dimension: problem.dimension,
            autonomous: problem.autonomous,
            time_derivative: problem.time_derivative.is_some(),
            jacobian: jacobian_record,
            tier_requested: opts.tier,
            // The named matrix-free entry point explicitly opts into the candidate.
            tier_executed: if stage_policy.is_adaptive()
                || banded_policy.is_candidate()
                || separable.is_some()
                || sparse.is_some()
            {
                Tier::Performance
            } else {
                Tier::Protected
            },
            route: run.route,
            attempts: run.attempts,
            accepted_steps: run.accepted_steps,
            rejected_steps: run.rejected_steps,
            internal_steps: run.observed.internal_steps,
            output_clipped_steps: run.observed.output_clipped_steps,
            counters: (&counters).into(),
            driver_counters: (&driver_counters).into(),
            driver_work: run.driver_work,
            finite_difference: fd,
            callbacks: guard.callback_work(),
            stop,
            driver_message: run.observed.message,
            terminal_event: None,
            event_evaluations: 0,
            event_transaction: None,
        };
        let mut solution = Solution {
            t,
            y,
            stats,
            status,
            events: Vec::new(),
            splices: Vec::new(),
            extension: run.segments,
        };
        #[cfg(feature = "polynomial-events")]
        if let Some(tx) = poly {
            tx.finish(&mut solution);
            return Ok(solution);
        }
        // The transaction has already called event functions at each
        // accepted proposal. Do not replay the legacy postprocessor.
        if let Some(tx) = transaction {
            tx.finish(&mut solution);
            return Ok(solution);
        }
        // Event callbacks are user code too: a fatal callback ends the run.
        let (evaluations, terminal) = if guard.fatal().is_some() || guard.ceiling_hit().is_some() {
            (0, None)
        } else {
            crate::events::locate(&mut solution, &problem.events)
        };
        solution.stats.event_evaluations = evaluations;
        solution.stats.terminal_event = terminal;
        Ok(solution)
    }
}

/// The typed reason of a run that stopped early without a fatal callback
/// error: the driver's stop reason and the kind of its last rejection.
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
        // Every routed driver reports a partial record on failure; this
        // keeps a typed answer if one does not.
        None if attempts >= adaptive.max_attempts => budget,
        None => FailureReason::StepSizeTooSmall { min_step },
    }
}

fn driver_error(error: impl Display, guard: &Guard) -> SolveError {
    match guard.fatal() {
        Some(fatal) => SolveError::Driver(format!(
            "{error}; first fatal {:?} callback error at t = {:e}: {}",
            fatal.callback, fatal.t, fatal.message
        )),
        None => SolveError::Driver(error.to_string()),
    }
}

/// Every refusal that does not need the drivers; returns the validated
/// absolute tolerance.
fn validate(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    opts: &Options,
) -> Result<AtolSpec, SolveError> {
    validate_with_jvp_dense(problem, span, y0, opts, false)
}

/// Every refusal that does not need the drivers; returns the validated
/// absolute tolerance. When `allow_jvp_dense` is true, `Jacobian::Jvp(_)`
/// with `opts.dense_output == true` (and no mass matrix) is permitted.
fn validate_with_jvp_dense(
    problem: &Problem,
    (t0, t1): (f64, f64),
    y0: &[f64],
    opts: &Options,
    allow_jvp_dense: bool,
) -> Result<AtolSpec, SolveError> {
    let invalid = |m: String| Err(SolveError::InvalidInput(m));
    let unsupported = |u: Unsupported| Err(SolveError::Unsupported(u));
    if problem
        .events
        .iter()
        .any(|e| e.direction == crate::Direction::Touch)
    {
        return invalid(
            "Touch requires a declared polynomial event, not an opaque callback".into(),
        );
    }
    let n = problem.dimension;
    if n == 0 {
        return invalid("the problem dimension must be positive".into());
    }
    if y0.len() != n {
        return invalid(format!(
            "y0 has length {}, the problem dimension is {n}",
            y0.len()
        ));
    }
    if !y0.iter().all(|v| v.is_finite()) {
        return invalid("y0 contains NaN/Inf".into());
    }
    if !(t0.is_finite() && t1.is_finite()) || t1 < t0 {
        return invalid(format!(
            "the span ({t0:e}, {t1:e}) must be finite with t1 >= t0"
        ));
    }
    if !(opts.rtol.is_finite() && opts.rtol >= 0.0) {
        return invalid("rtol must be finite and nonnegative".into());
    }
    if !(opts.h0.is_finite() && opts.h0 > 0.0) {
        return invalid("h0 must be finite and positive".into());
    }
    if opts.max_steps == 0 {
        return invalid("max_steps must be positive".into());
    }
    let atol = match &opts.atol {
        Atol::Scalar(a) => AtolSpec::Scalar(*a),
        Atol::Vector(v) => {
            if v.len() != n {
                return invalid(format!(
                    "atol has length {}, the problem dimension is {n}",
                    v.len()
                ));
            }
            if !v.iter().all(|a| a.is_finite() && *a >= 0.0) {
                return invalid("every atol entry must be finite and nonnegative".into());
            }
            AtolSpec::Vector(v.clone())
        }
    };
    if let Some(m) = &problem.mass {
        if m.len() != n * n {
            return invalid(format!(
                "the mass matrix has {} entries, expected {}",
                m.len(),
                n * n
            ));
        }
        if !m.iter().all(|v| v.is_finite()) {
            return invalid("the mass matrix contains NaN/Inf".into());
        }
    }
    if allow_jvp_dense
        && matches!(
            problem.jacobian,
            Jacobian::Jvp(_) | Jacobian::SparseJvp { .. }
        )
        && problem.mass.is_none()
    {
        if matches!(opts.atol, Atol::Vector(_))
            && (matches!(problem.jacobian, Jacobian::Jvp(_))
                || (opts.dense_output && opts.interior_error == crate::InteriorError::Enforce))
        {
            return unsupported(if matches!(problem.jacobian, Jacobian::Jvp(_)) {
                Unsupported::VectorAtolOnMatrixFreeRoute
            } else {
                Unsupported::VectorAtolOnSequentialRoute
            });
        }
        if !problem.events.is_empty() && !opts.dense_output {
            return unsupported(Unsupported::EventsWithoutDenseOutput);
        }
    } else if let Some(reason) = crate::capabilities::primary_unsupported(problem, opts) {
        return unsupported(reason);
    }
    if problem.autonomous && problem.time_derivative.is_some() {
        return invalid("an autonomous problem cannot have a time derivative".into());
    }
    let band_ok = |l: usize, u: usize| l < n && u < n;
    if let Some((l, u)) = problem.band
        && !band_ok(l, u)
    {
        return invalid(format!(
            "the declared band ({l}, {u}) lies outside the {n} x {n} matrix"
        ));
    }
    if let Jacobian::Banded { lower, upper, .. } = &problem.jacobian {
        if !band_ok(*lower, *upper) {
            return invalid(format!(
                "the Jacobian band ({lower}, {upper}) lies outside the {n} x {n} matrix"
            ));
        }
        if let Some(declared) = problem.band
            && declared != (*lower, *upper)
        {
            return invalid(format!(
                "the declared band {declared:?} differs from the Jacobian band ({lower}, {upper})"
            ));
        }
    }
    if let Jacobian::SparseJvp { pattern, .. } = &problem.jacobian
        && pattern.n() != n
    {
        return invalid(format!(
            "the sparsity pattern dimension {} differs from the problem dimension {n}",
            pattern.n()
        ));
    }
    if let Some(reason) = crate::capabilities::final_unsupported(problem) {
        return unsupported(reason);
    }
    Ok(atol)
}

/// Whether a run takes the sequential dense driver: a mass matrix, or dense
/// output under `InteriorError::Enforce`.
fn sequential_route(problem: &Problem, opts: &Options) -> bool {
    problem.mass.is_some() || (opts.dense_output && opts.interior_error == InteriorError::Enforce)
}

/// The driver-level problem, the plan and the Jacobian record.
fn build(
    problem: &Problem,
    guard: &Arc<Guard>,
    sequential: bool,
) -> Result<(OdeProblem, Plan, JacobianRecord), SolveError> {
    let n = problem.dimension;
    let rhs: CoreRhs = {
        let (user, guard) = (problem.rhs.clone(), guard.clone());
        Arc::new(move |t, y, out| {
            guard.vector_call(Callback::Rhs, t, y, out, |out| user(t, y, out))
        })
    };
    let partial_t: Option<CoreRhs> = problem.time_derivative.clone().map(|user| {
        let guard = guard.clone();
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            guard.vector_call(Callback::TimeDerivative, t, y, out, |out| user(t, y, out))
        }) as CoreRhs
    });

    let mut jacobian: Option<CoreJacobian> = None;
    let mut jvp: Option<CoreJvp> = None;
    // The in-place form of a user dense Jacobian for the fast drivers, which
    // keep one matrix across steps (no n x n allocation per build).
    let mut jacobian_into: Option<JacobianIntoFn> = None;
    let (plan, record) = match (&problem.jacobian, problem.band) {
        (Jacobian::Dense(user), band) => {
            let dense: CoreJacobian = {
                let (user, guard) = (user.clone(), guard.clone());
                Arc::new(move |t, y| {
                    let mut m = DenseMatrix::zeros(n, n);
                    guard.call_charged(Callback::Jacobian, t, n as u64, || {
                        user(t, y, m.as_mut_slice())
                    })?;
                    finite(m.as_slice(), "dense Jacobian")?;
                    Ok(m)
                })
            };
            jacobian = Some(dense.clone());
            jacobian_into = Some({
                let (user, guard) = (user.clone(), guard.clone());
                Arc::new(move |t, y, m: &mut DenseMatrix| {
                    // The driver hands back the previous matrix; the facade
                    // documents a zeroed buffer before every call (B3d).
                    m.as_mut_slice().fill(0.0);
                    guard.call_charged(Callback::Jacobian, t, n as u64, || {
                        user(t, y, m.as_mut_slice())
                    })?;
                    finite(m.as_slice(), "dense Jacobian")
                })
            });
            match band {
                None => (Plan::Routed { declaration: None }, JacobianRecord::Dense),
                Some((lower, upper)) => {
                    let width = lower + upper + 1;
                    let fill = Arc::new(
                        move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                            let m = dense(t, y)?;
                            for i in 0..n {
                                for j in i.saturating_sub(lower)..=(i + upper).min(n - 1) {
                                    out[i * width + (j + lower - i)] = m[(i, j)];
                                }
                            }
                            Ok(())
                        },
                    );
                    (
                        Plan::Routed {
                            declaration: Some(StructureDeclaration::banded(n, lower, upper, fill)),
                        },
                        JacobianRecord::DenseDeclaredBand { lower, upper },
                    )
                }
            }
        }
        (Jacobian::Jvp(user), _) => {
            let (user, guard) = (user.clone(), guard.clone());
            jvp = Some(Arc::new(move |t, y, v, out| {
                finite(v, "JVP direction")?;
                guard.vector_call(Callback::Jvp, t, y, out, |out| user(t, y, v, out))
            }));
            (Plan::Routed { declaration: None }, JacobianRecord::Jvp)
        }
        (Jacobian::FiniteDifference, None) => {
            jacobian = Some(Arc::new(dense_fd_jacobian(
                guard.clone(),
                problem.rhs.clone(),
                n,
            )));
            jacobian_into = Some(Arc::new(dense_fd_fill(
                guard.clone(),
                problem.rhs.clone(),
                n,
            )));
            (
                Plan::Routed { declaration: None },
                JacobianRecord::FiniteDifferenceDense {
                    increment: FD_INCREMENT_RULE,
                },
            )
        }
        (Jacobian::FiniteDifference, Some((lower, upper))) => {
            let fill = Arc::new(banded_fd_fill(
                guard.clone(),
                problem.rhs.clone(),
                n,
                lower,
                upper,
            ));
            jacobian = Some(band_as_dense(fill.clone(), n, lower, upper));
            (
                Plan::Banded(BandedJacobian { lower, upper, fill }),
                JacobianRecord::FiniteDifferenceBanded {
                    lower,
                    upper,
                    groups: band_groups(n, lower, upper),
                    increment: FD_INCREMENT_RULE,
                },
            )
        }
        (Jacobian::Banded { lower, upper, fill }, _) => {
            let (lower, upper) = (*lower, *upper);
            let fill: CoreRhs = {
                let (user, guard) = (fill.clone(), guard.clone());
                Arc::new(move |t, y, out| {
                    guard.call_charged(Callback::Jacobian, t, n as u64, || user(t, y, out))?;
                    finite(out, "band Jacobian")
                })
            };
            jacobian = Some(band_as_dense(fill.clone(), n, lower, upper));
            (
                Plan::Banded(BandedJacobian { lower, upper, fill }),
                JacobianRecord::Banded { lower, upper },
            )
        }
        (Jacobian::SparseJvp { pattern, jvp: user }, _) => {
            if pattern.is_banded() {
                let (lower, upper) = pattern.bandwidth();
                let width = lower + upper + 1;
                let (colors, num_colors) = crate::coloring::column_coloring(pattern);
                let mut seeds = vec![vec![0.0; n]; num_colors];
                for (k, seed) in seeds.iter_mut().enumerate() {
                    crate::coloring::seed_vector(&colors, k, seed);
                }
                let compressed_ws =
                    Mutex::new((vec![vec![0.0; n]; num_colors], vec![0.0; pattern.nnz()]));
                let pattern_arc = Arc::new(pattern.clone());
                let colors_arc = Arc::new(colors);
                let seeds_arc = Arc::new(seeds);
                let fill: CoreRhs = {
                    let (user, guard) = (user.clone(), guard.clone());
                    Arc::new(move |t, y, out| {
                        out.fill(0.0);
                        let mut ws = compressed_ws.lock().expect("sparse JVP workspace mutex");
                        let (ref mut compressed, ref mut values) = *ws;
                        for (seed, comp_out) in seeds_arc.iter().zip(compressed.iter_mut()) {
                            guard.vector_call(Callback::Jvp, t, y, comp_out, |buf| {
                                guard.record_compressed_jvp();
                                user(t, y, seed, buf)
                            })?;
                        }
                        crate::coloring::recover_values(
                            &pattern_arc,
                            &colors_arc,
                            compressed,
                            values,
                        );
                        let mut offset = 0usize;
                        for i in 0..n {
                            let r = pattern_arc.row(i);
                            for &j in r {
                                out[i * width + (j + lower - i)] = values[offset];
                                offset += 1;
                            }
                        }
                        finite(out, "sparse JVP assembled band Jacobian")
                    })
                };
                jacobian = Some(band_as_dense(fill.clone(), n, lower, upper));
                (
                    Plan::Banded(BandedJacobian { lower, upper, fill }),
                    JacobianRecord::Banded { lower, upper },
                )
            } else {
                let (user, guard) = (user.clone(), guard.clone());
                jvp = Some(Arc::new(move |t, y, v, out| {
                    finite(v, "JVP direction")?;
                    guard.vector_call(Callback::Jvp, t, y, out, |out| user(t, y, v, out))
                }));
                (Plan::Routed { declaration: None }, JacobianRecord::Jvp)
            }
        }
    };

    // The sequential dense driver reads the Jacobian through the dense
    // provider set above (a band is assembled into it, a finite-difference
    // band keeps its grouped columns).
    let plan = if sequential {
        Plan::SequentialDense
    } else {
        plan
    };
    let mass = problem
        .mass
        .as_ref()
        .map(|m| DenseMatrix::new(n, n, m.clone()))
        .transpose()
        .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
    let ode = OdeProblem::new(
        "vigilode-facade",
        n,
        rhs,
        None,
        jacobian,
        jvp,
        partial_t,
        problem.autonomous,
        mass,
        None,
    )
    .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
    let ode = match jacobian_into {
        Some(fill) => ode.with_jacobian_into(fill),
        None => ode,
    };
    Ok((ode, plan, record))
}

/// The driver-level problem of `problem` under the facade lowering: the
/// [`build`] that [`Rodas5p::solve`] runs, with the callbacks wrapped by
/// `guard`. Accessor for the registry adapters of `selection` (research loop
/// L1, node V03); nothing on the RODAS5P path calls it or changes with it.
pub(crate) fn lowered_driver_problem(
    problem: &Problem,
    guard: &Arc<Guard>,
) -> Result<OdeProblem, SolveError> {
    build(problem, guard, false).map(|(ode, _plan, _record)| ode)
}

/// A dense Jacobian assembled from a band fill. `OdeProblem` requires a
/// Jacobian provider; the banded driver itself reads the band.
fn band_as_dense(fill: CoreRhs, n: usize, lower: usize, upper: usize) -> CoreJacobian {
    Arc::new(move |t, y| {
        let mut values = vec![0.0; n * (lower + upper + 1)];
        fill(t, y, &mut values)?;
        Ok(dense_from_band(&values, n, lower, upper))
    })
}

fn finite(values: &[f64], what: &str) -> CoreResult<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(CoreError::NonFinite(format!("{what} produced NaN/Inf")))
    }
}

impl Rodas5p {
    /// Opt-in fast-dense accepted-step event transaction. The full numerical
    /// proposal containing a detected terminal root stays charged; no next
    /// proposal is attempted. Opaque sign sampling cannot certify all roots.
    /// The initial zero convention is unchanged. Mass/sequential routes
    /// are refused rather than silently postprocessed.
    pub fn solve_event_transaction(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        policy: crate::EventTransactionPolicy,
    ) -> Result<Solution, SolveError> {
        Self::solve_with_clients_and_events(
            problem,
            t_span,
            y0,
            opts,
            &[],
            None,
            crate::MfStageSolvePolicy::Shipped,
            BandedStagePolicy::Shipped,
            None,
            None,
            Some(policy),
            #[cfg(feature = "polynomial-events")]
            None,
            #[cfg(feature = "polynomial-events")]
            None,
            None,
        )
    }
    /// Integrate a single declared polynomial event with exact root isolation
    /// of each represented dense polynomial. No physical IVP enclosure is
    /// implied. Failure to isolate or represent times rolls back the slab.
    #[cfg(feature = "polynomial-events")]
    pub fn solve_polynomial_event(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        spec: &crate::polynomial_events::PolynomialEventSpec,
        policy: crate::polynomial_events::PolynomialEventPolicy,
    ) -> Result<crate::polynomial_events::PolynomialEventRun, SolveError> {
        let mut tx =
            crate::polynomial_events::PolyTransaction::new(spec, policy, problem.dimension)?;
        let solution = Self::solve_with_clients_and_events(
            problem,
            t_span,
            y0,
            opts,
            &[],
            None,
            crate::MfStageSolvePolicy::Shipped,
            BandedStagePolicy::Shipped,
            None,
            None,
            None,
            Some(&mut tx),
            None,
            None,
        )?;
        Ok(crate::polynomial_events::PolynomialEventRun {
            solution,
            trace: tx.trace,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn partial(
        reason: DriverStopReason,
        last_failure: Option<AdaptiveFailureKind>,
    ) -> DriverPartial {
        DriverPartial {
            t: 0.25,
            y: vec![1.0],
            reason,
            last_failure,
            h_next: None,
        }
    }

    #[test]
    fn failure_reason_follows_the_driver_stop_and_last_rejection() {
        let adaptive = AdaptiveStepConfig::default();
        let min_step = adaptive.min_step;
        let budget = FailureReason::MaxStepsReached {
            max_steps: adaptive.max_attempts,
        };
        let reason =
            |p: Option<DriverPartial>, attempts| failure_reason(p.as_ref(), attempts, &adaptive);
        use AdaptiveFailureKind as K;
        use DriverStopReason as R;
        assert_eq!(
            reason(Some(partial(R::AttemptBudget, Some(K::LinearSolve))), 0),
            budget
        );
        assert_eq!(
            reason(Some(partial(R::MinimumStep, Some(K::LinearSolve))), 0),
            FailureReason::LinearSolveFailed { min_step }
        );
        assert_eq!(
            reason(Some(partial(R::MinimumStep, Some(K::NonFinite))), 0),
            FailureReason::NonFinite { min_step }
        );
        assert_eq!(
            reason(Some(partial(R::MinimumStep, Some(K::NonlinearSolve))), 0),
            FailureReason::NonlinearSolveFailed { min_step }
        );
        for last in [Some(K::LocalError), None] {
            assert_eq!(
                reason(Some(partial(R::MinimumStep, last)), 0),
                FailureReason::StepSizeTooSmall { min_step }
            );
        }
        assert_eq!(reason(None, adaptive.max_attempts), budget);
        assert_eq!(
            reason(None, 1),
            FailureReason::StepSizeTooSmall { min_step }
        );
    }
}
