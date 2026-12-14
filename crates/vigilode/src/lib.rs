//! # VigilODE
//!
//! One problem type, one options type, one solver and one result over the
//! protected RODAS5P drivers of `rodas5p-integrators` (plan §3, "The public
//! API").
//!
//! ```
//! use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, Status};
//!
//! // Robertson's stiff chemical kinetics, with an analytic Jacobian.
//! let problem = Problem::new(3, |_t, y, dy| {
//!     dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
//!     dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
//!     dy[2] = 3.0e7 * y[1] * y[1];
//!     Ok::<(), CallbackError>(())
//! })
//! .jacobian(Jacobian::dense(|_t, y, jac| {
//!     // Row major: jac[i * 3 + j] = d f_i / d y_j.
//!     jac.copy_from_slice(&[
//!         -0.04, 1.0e4 * y[2], 1.0e4 * y[1],
//!         0.04, -1.0e4 * y[2] - 6.0e7 * y[1], -1.0e4 * y[1],
//!         0.0, 6.0e7 * y[1], 0.0,
//!     ]);
//!     Ok(())
//! }))
//! .autonomous();
//!
//! let opts = Options { rtol: 1e-6, atol: Atol::Scalar(1e-10), ..Default::default() };
//! let sol = Rodas5p::solve(&problem, (0.0, 40.0), &[1.0, 0.0, 0.0], &opts)?;
//! assert_eq!(sol.status, Status::Success);
//! let y = sol.final_state().unwrap();
//! assert!((y[0] + y[1] + y[2] - 1.0).abs() < 1e-8); // mass is conserved
//! assert!(sol.stats.accepted_steps > 0);
//! # Ok::<(), vigilode::SolveError>(())
//! ```
//!
//! ## Examples
//!
//! Four runnable examples, each asserting one check and exiting 0:
//! `cargo run -p vigilode --example robertson` (analytic dense Jacobian),
//! `dense_output` (Prothero-Robinson and [`Solution::at`]), `dae_mass`
//! (index-1 DAE with a singular mass matrix) and `banded_fd` (1D Brusselator,
//! finite-difference Jacobian with [`Problem::banded`]).
//!
//! ## Routing
//!
//! [`Tier::Protected`] calls only existing protected drivers:
//!
//! | Jacobian provider | Structure | Entry point | Driver |
//! | --- | --- | --- | --- |
//! | [`Jacobian::Dense`], [`Jacobian::FiniteDifference`] | none | `integrate_rodas5p_routed_observed` (rule 3); with a vector [`Atol`], `integrate_rodas5p_fast_observed_with_atol` | dense fast |
//! | [`Jacobian::Dense`] | [`Problem::banded`] | `integrate_rodas5p_routed_observed` (rule 1, band verified at `t0`) | banded fast |
//! | [`Jacobian::Banded`], [`Jacobian::FiniteDifference`] | band | `integrate_rodas5p_fast_banded_observed` (`..._with_atol` with a vector [`Atol`]) | banded fast |
//! | [`Jacobian::Jvp`] | none | `integrate_rodas5p_routed_observed` (rule 4) | matrix-free U-form (GMRES) |
//! | [`Jacobian::Dense`], [`Jacobian::FiniteDifference`] | [`Options::dense_output`], no mass | `integrate_rodas5p_fast_dense_observed` (`..._with_atol` with a vector [`Atol`]) | fast dense with continuous extension |
//! | [`Jacobian::Banded`], [`Jacobian::FiniteDifference`] | band, [`Options::dense_output`], no mass | `integrate_rodas5p_fast_banded_dense_observed` (`..._with_atol`) | banded fast dense with continuous extension |
//! | Dense, Banded, FiniteDifference | [`Problem::mass`], or dense output under [`InteriorError::Enforce`] | `integrate_adaptive_dense_observed_with_segments` (`..._with_partial` without dense output) | sequential dense (direct LU) |
//! |  | band (on the sequential route) | the same; a finite-difference or [`Jacobian::Banded`] band is assembled into a dense matrix (O(n^3) per factorization) | sequential dense (direct LU) |
//!
//! A declared band on a [`Jacobian::Dense`] provider is refused with a mass
//! matrix or dense output.
//!
//! On the two rows of the banded fast driver the driver runs one of two
//! kernels that perform the same floating-point operations in the same
//! order. With both half band widths at least
//! [`BANDED_SLICES_MIN_HALF_WIDTH`] it is the Slices kernel: the entry point
//! is then the twin that takes the kernel (`..._with_kernel`, or
//! `..._with_atol_and_kernel` with a vector [`Atol`]) and the driver
//! identifier ends in `-slices`. Every other band runs the Indexed kernel
//! through the entry points of the table. The results are the same bits. A
//! declared band on a [`Jacobian::Dense`] provider (router rule 1) runs the
//! Indexed kernel.
//!
//! Dense output without a mass matrix runs the fast dense drivers: the
//! solution holds every accepted step and [`Solution::at`] evaluates the
//! RODAS5P continuous extension anywhere in the span, with the interior error
//! controlled on every step by [`Options::interior_error`]
//! ([`InteriorError::WFilteredEnforce`] by default: one right-hand side and
//! one back-solve with the step's own factors per step; `Off` is the fast
//! driver bit for bit). A mass matrix (constant, singular allowed: index-1
//! DAEs), or dense output under [`InteriorError::Enforce`], runs the
//! protected sequential dense driver.
//!
//! [`Tier::Performance`] is accepted and, in this release, executes exactly
//! the `Protected` route (no candidate driver is attached yet).
//!
//! ## Adaptive Switching & Hybrid Routing Architecture
//!
//! VigilODE provides evidence-driven adaptive polyalgorithm switching between explicit
//! (DOPRI5) and implicit (RODAS5P) integration via [`SwitchingSolver`]:
//!
//! - **Live Operational Dispatch**: Real-time integration and route decisions are governed
//!   by the internal `DriveState` route controller in `switching` (exercised through
//!   [`SwitchingSolver::solve`]). `DriveState` manages the active stepper, proposal seeding,
//!   window advancement, and zero-allocation hot transitions.
//! - **Standalone / Experimental Verification Model**: [`hybrid_automaton::HybridRouteAutomaton`]
//!   is exported as a standalone discrete verification model and contract reference (Node P8).
//!   It models the underlying discrete-event FSM, anti-chattering dwell/hysteresis policies,
//!   route epoch tracking, and speculative work accounting invariants.
//!
//! ## What is refused
//!
//! Requests that no protected driver implements are refused with
//! [`SolveError::Unsupported`] before any step rather than silently replaced:
//! a vector [`Atol`] on the matrix-free route, on the sequential route (a
//! mass matrix, or dense output under [`InteriorError::Enforce`]), or on a
//! dense Jacobian with a declared band (a vector is accepted on the dense and
//! banded fast routes, with or without dense output), a band declaration on a JVP-only
//! problem, a mass matrix or dense output on a JVP-only problem, and a
//! declared band on a dense Jacobian together with a mass matrix or dense
//! output, and events without [`Options::dense_output`].
//!
//! ## Events
//!
//! [`Problem::event`] and [`Problem::terminal_event`] add roots of `g(t, y)`
//! located by Illinois root finding on the continuous extension of the
//! accepted steps, reported in [`Solution::events`]. They are post-processing
//! and need [`Options::dense_output`]. A terminal event cuts the outputs
//! after the run: the integration is not stopped, and the work after the
//! event stays charged in [`Stats::counters`] (stopping in the step loop is
//! a later item).
//!
//! `g` is sampled at both ends and the midpoint of each accepted step, and
//! only a sign change between samples counts. An even number of crossings in
//! a half interval and a tangent touch are therefore missed, and with three
//! or more roots in a half interval the reported direction is that half
//! interval's sign change.
//!
//! ## Failures
//!
//! A run that stops before `t1` is returned as `Ok` with [`Status::Failed`],
//! its partial outputs (up to the last accepted state) and its full
//! [`Stats`]. The [`FailureReason`] names what stopped it: the attempt
//! budget, a [`CallbackError::Fatal`], or the step size falling below the
//! minimum after repeated local-error, linear-solve, non-finite or
//! nonlinear-solve rejections ([`Stats::stop`] keeps the driver's record).
//! Errors (`Err`) are refusals before integration, or a driver error that
//! left no partial result.
//!
//! `Rodas5p::capabilities(&problem, &options)` queries the supported feature
//! combination and selected driver family without calling user code. Its
//! typed refusals are the same predicates used by `solve` for valid inputs.
//!
//! ## Stability
//!
//! This 0.3.0 experimental preview is not source-compatible with all 0.2.0
//! APIs. Only types actually marked `#[non_exhaustive]` have that Rust
//! construction/matching restriction. In particular `MethodOutputGrid` gained
//! variants and `MethodParams` gained fields; use a fallback match arm and
//! struct update syntax with `Default::default()` when appropriate.
//! Matches on non-exhaustive enums outside the crate need a wildcard arm.
//! The following output structs
//! ([`Stats`], [`Solution`], [`RouteRecord`], [`StopRecord`],
//! [`CallbackWork`], [`FiniteDifferenceWork`], [`KrylovStartRecord`],
//! [`EventRecord`]) are read, never built by struct literal. The input
//! structs [`Options`] and [`Atol`] stay exhaustive on purpose:
//! `Options { dense_output: true, ..Options::default() }` is the supported
//! way to build options. Every unsupported-feature refusal is a typed
//! [`Unsupported`] variant whose `Display` is the message, so a caller can
//! match on the cause instead of the text; a future payload becomes a new
//! variant. The `Stats` JSON schema is versioned separately by
//! [`STATS_SCHEMA`]. The nested record fields are facade-owned too:
//! [`WorkRecord`], [`AdaptiveRecord`], [`LinearSolverRecord`] and the router
//! and interior records preserve the v4 field names and JSON order. Explicit
//! conversions from driver records support migration; internal additions
//! require an exhaustive conversion review rather than silently losing work.
//!
//! An exhaustive `match` on a [`FailureReason`] outside this crate does not
//! compile:
//!
//! ```compile_fail,E0004
//! use vigilode::FailureReason;
//!
//! fn name(r: &FailureReason) -> &'static str {
//!     match r {
//!         FailureReason::MaxStepsReached { .. } => "max steps",
//!         FailureReason::StepSizeTooSmall { .. } => "step size",
//!         FailureReason::LinearSolveFailed { .. } => "linear solve",
//!         FailureReason::NonFinite { .. } => "non-finite",
//!         FailureReason::NonlinearSolveFailed { .. } => "nonlinear solve",
//!         FailureReason::EventFunctionNonFinite => "event function",
//!         FailureReason::CallbackFailed { .. } => "callback",
//!     }
//! }
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod affine_events;
pub mod api_policy;
mod automatic;
mod capabilities;
pub mod causal_budget;
mod cofactor_chart;
pub mod coloring;
/// Opt-in single-tree generic matrix-free composite portfolio (`M43`/`M44`/`M46`/`J00`).
pub mod composite_portfolio;
/// Opt-in Hairer–Nørsett–Wanner DOP853 eighth-order explicit solver.
pub mod dop853;
mod error;
mod events;
/// Opt-in VIGILODE-EVO-v1.0 wave04 native consumers (`SOURCE_SPATIAL`, `CAUSAL_CHART`, `SHIFTED_STRUCTURE`).
pub mod evo_wave04;
/// Opt-in VIGILODE-EVO-v1.0 wave05 native consumers (`CAUSAL_CHART`, `DENSE_DEFECT`, `GOAL_CONSTRAINT`).
pub mod evo_wave05;
/// Opt-in VIGILODE-EVO-v1.0 wave06 composed native consumers (`W6-C1`, `W6-C2`, `W6-C3`).
pub mod evo_wave06;
pub mod execution_policy;
mod explicit;
mod explicit_ensemble;
mod fd;
#[cfg(feature = "structured")]
pub mod graph_schur;
pub mod hermite_splice;
pub mod hybrid_automaton;
pub mod imex_spatial;
mod lawson;
pub mod low_rank_endpoint;
pub mod margin;
pub mod mass_fast;
pub mod mass_scaling;
pub mod mf_coupled;
/// Opt-in native consumer bridges for higher-mathematics modules (`M43`).
pub mod module_bridges;
mod options;
mod oscillatory_chart;
pub mod prelude;
mod problem;
mod production;
mod records;
pub mod registry;
pub mod release_endpoint;
pub mod release_mol;
pub mod routing_a1;
pub mod routing_a2;
pub mod routing_a3;
mod selection;
pub mod selection_evidence;
mod session;
mod solution;
mod solve;
/// Opt-in variable-order sparse BDF solver with Jacobian and sparse LU reuse.
pub mod sparse_bdf_reuse;
pub mod spatial;
/// Opt-in fourth-order across-pole sphere Laplacian and separable zero-Krylov stage client.
pub mod sphere_across_pole;
pub mod split_forcing;
#[cfg(feature = "structured")]
pub mod structured;
mod switching;
pub mod unified;
pub mod work_model;

pub use automatic::*;
pub use capabilities::{Capabilities, FacadeRoute, OutputAccuracy};
pub use causal_budget::*;
pub use cofactor_chart::*;
pub use dop853::{DOP853_STATS_SCHEMA, Dop853, Dop853DenseSegment, Dop853Solution, Dop853Stats};
pub use error::{CallbackError, SolveError, Unsupported};
pub use events::{
    Direction, EventRecord, EventRootMethod, EventTransactionPolicy, EventTransactionRecord,
};
pub use fd::{
    JvpAccuracyRung, jvp_chebyshev4, jvp_chebyshev4_guarded, jvp_chebyshev4_guarded_with_delta,
};
pub use hermite_splice::*;
pub use hybrid_automaton::*;
pub use imex_spatial::{ImexSolution, ImexStats, SeparableBlockImexLinear, SeparableImexLinear};
pub use lawson::*;
pub use options::{Atol, InteriorError, Options, Tier};
pub use oscillatory_chart::*;
pub use problem::{
    BandJacobianFn, DenseJacobianFn, Jacobian, JvpFn, Problem, RhsFn, TimeDerivativeFn,
};
pub use production::{
    PRODUCTION_CONFIG_SCHEMA, ProductionConfig, ProductionOutcomeError, ProductionSolveError,
    ProductionSolver,
};
pub use records::*;
pub use registry::*;
/// Partitioned IMEX-Rosenbrock (`ARK4(3)6L[2]SA`) problem, linear interface, and workspace.
pub use rodas5p_integrators::{
    ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear,
    OutputSchedule,
};
pub use selection::*;
pub use session::{ExplicitSession, SessionAdvance, SessionCheckpoint, SessionEpochs};
pub use solution::{
    Callback, CallbackWork, DriverWork, FD_INCREMENT_RULE, FailureReason, FiniteDifferenceWork,
    JacobianRecord, KrylovStartRecord, RouteRecord, STATS_SCHEMA, Solution, Stats, Status,
    StopRecord,
};
pub use solve::{BANDED_SLICES_MIN_HALF_WIDTH, BandedStagePolicy, Rodas5p};
pub use switching::*;
pub use work_model::*;

pub use explicit::*;
pub use explicit_ensemble::{Dopri5Ensemble, Dopri5EnsembleJob};
pub use unified::*;

pub use explicit::ExplicitErrorControl;
/// Sparse affine physical-space embedded-error controller for explicit solves.
pub use rodas5p_integrators::AffineErrorNorm;
pub mod adaptive_modal;
/// Opt-in AutoSim × MathHarness × VigilODE evolutionary solver research module (`F01–F07`).
pub mod autosim_evolution;
pub mod modal_rodas5p;

/// Explicit research entry points, not an automatic production route.
#[cfg(feature = "retro-dictionary")]
pub mod retro_research {
    pub use rodas5p_core::shared_shift_policy;
    pub use rodas5p_core::warp_cubic;
    pub use rodas5p_core::{complex_shift_jet, retro_dictionary, shared_shift_jet};
    pub use rodas5p_integrators::{
        ParallelExecution, affine_event_certificate, fourier_path_candidate,
        fourier_path_certificate, retro_causal, retro_foundation, retro_green, retro_nonlinear,
        retro_portfolio, retro_temporal,
    };
}

/// Exact represented-polynomial event transaction, distinct from opaque events.
#[cfg(feature = "polynomial-events")]
pub mod polynomial_events;

/// Source-owned constrained DAE evolution, opt-in research client.
#[cfg(feature = "polynomial-events")]
pub mod dae_evolution;
