//! # Unified solve and registered method selection
//!
//! [`VigilODE::solve_method`] selects and executes any admitted registry method in one
//! call. [`crate::MethodChoice::Auto`] applies the caller's capabilities, qualification
//! requirements and optional fallback policy. Its result keeps all attempts and work.
//! [`VigilODE::solve`] retains the routing policy below.
//!
//! [`VigilODE::solve`] picks one of three existing entry points of this crate, runs it and
//! reports what ran. It has no integrator of its own.
//!
//! | [`SelectedTier`] | Entry point | Driver that runs |
//! | --- | --- | --- |
//! | `Tier1Explicit` | `Dopri5::solve` | Dormand-Prince 5(4), right-hand side only |
//! | `TierProtectedReference` | `Rodas5p::solve` | the RODAS5P driver family that the facade selects from the declared structure: dense, banded, matrix-free (GMRES), fast dense with a continuous extension, or sequential dense (mass matrix) |
//! | `Tier5AdaptiveSwitching` | `SwitchingSolver::solve` | windows of DOPRI5 and RODAS5P |
//!
//! What the module does:
//!
//! * **Routing by declared facts.** [`PreflightAnalyzer::analyze`] reads the strategy, the
//!   declared regime ([`VigilodeOptions::regime`]) and the declared structure of the
//!   problem. The method of a regime, the admission of the explicit method and the planned
//!   RODAS5P driver family come from the method registry (`MethodRegistry`). The
//!   logarithmic norm is not computed and contractivity is not taken for non-stiffness.
//! * **A charged stiffness screen** for a problem of dimension at most
//!   [`EXPLICIT_TRIAL_MAX_DIMENSION`] that declares nothing ([`StiffnessScreen`]): `n + 1`
//!   right-hand-side calls, all in the counters. It can only replace the explicit trial by
//!   RODAS5P.
//! * **A budgeted explicit trial with a fallback.** Without a declaration and without
//!   evidence of stiffness, DOPRI5 gets [`FallbackEngine::explicit_trial_attempts`]
//!   attempts; if it does not finish for a numerical reason, RODAS5P continues from its
//!   last accepted state with the attempts that are left of `Options::max_steps`.
//! * **The executed route.** Every executed leg is a [`UnifiedLeg`] whose driver
//!   identifier is read from the leg's own run record after it ran;
//!   [`VigilodeSolution::route_history`] carries the same identifiers.
//! * **Typed stops.** A run that stops early is `Ok` with its accepted prefix, the work of
//!   every leg and of the preflight, and [`VigilodeSolution::stop`]: the reason the driver
//!   that stopped gave ([`UnifiedStop`]).
//!
//! What it does not do: it does not batch or vectorize the eight RODAS5P stages, it has no
//! exponential integrator, it attaches no Krylov recycling of its own (the matrix-free
//! route is the one of `Rodas5p::solve`, unchanged), it does not monitor invariants during
//! a run (it reports their end-point drift), and it passes no workspace to a driver: each
//! driver allocates its own storage, a dense matrix included when its route needs one.
//! Finite-difference Jacobians are taken without a separate permission, as `Rodas5p::solve`
//! takes them for a problem without a Jacobian; they are counted in
//! `Stats::finite_difference` and in the counters.
//!
//! Three options are stored and read by nothing: [`VigilodeOptions::profile`],
//! [`VigilodeOptions::max_krylov_dim`] with [`VigilodeOptions::max_krylov_restarts`], and
//! [`VigilodeOptions::invariant_drift_tol`]. [`SolverStrategy::HighPerformance`] routes
//! exactly as [`SolverStrategy::Auto`].

mod analyzer;
mod fallback;
mod legs;
mod options;
mod router;
mod solution;
mod workspace;

pub use analyzer::{
    DOPRI5_REAL_STABILITY_BOUND, EXPLICIT_TRIAL_MAX_DIMENSION, PreflightAnalysis,
    PreflightAnalyzer, RouteBasis, SelectedTier, StiffnessScreen,
};
pub use fallback::{EXPLICIT_TRIAL_ATTEMPT_LIMIT, FallbackEngine};
pub use legs::{CallbackStop, UnifiedLeg, UnifiedStop};
pub use options::{PerformanceProfile, SolverStrategy, VigilodeOptions};
pub use rodas5p_integrators::MfStageSolvePolicy;
pub use rodas5p_integrators::stage_clients::SparseLuPath;
pub use router::VigilodeRouter;
pub use solution::{RouteTransitionRecord, VigilodeSolution};
pub use workspace::VigilodeWorkspace;

use crate::error::SolveError;
use crate::problem::Problem;

/// One call over `Dopri5::solve`, `Rodas5p::solve` and `SwitchingSolver::solve`; see the
/// [module documentation](self) for what it does and what it does not do.
#[derive(Clone, Copy, Debug, Default)]
pub struct VigilODE;

/// Stage linear algebra of the protected RODAS5P fast drivers, for
/// [`VigilODE::solve_stages`]. Only `Shipped` is ever selected by a default route.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum StagePolicy {
    /// The protected drivers exactly as [`crate::Rodas5p::solve`] runs them.
    #[default]
    Shipped,
    /// A GMRES stage policy of the matrix-free route ([`VigilODE::solve_matrix_free`]).
    MatrixFree(MfStageSolvePolicy),
    /// A stage client of the banded fast route ([`VigilODE::solve_banded`]).
    Banded(crate::BandedStagePolicy),
    /// The sparse LU stage client on the declared pattern ([`VigilODE::solve_sparse`]),
    /// with the numeric path of the LU stated by the caller.
    SparseDirect(SparseLuPath),
}

/// Failure to select or start a method through [`VigilODE::solve_method`].
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PortfolioError {
    /// A declared Lawson flow changes the supplied RHS to the residual of the split.
    #[error("a declared Lawson residual requires the explicit Lawson method")]
    SplitRequiresLawson,
    /// No method satisfied the requested choice and declared capabilities.
    #[error(transparent)]
    Route(#[from] crate::MethodRouteRefusal),
    /// The admitted driver could not start.
    #[error(transparent)]
    Solve(#[from] crate::MethodSolveError),
}

impl VigilODE {
    /// Solve with an explicitly selected GMRES stage policy on the actual matrix-free
    /// RODAS5P route. A supplied JVP (or general, nonbanded sparse JVP pattern) is
    /// required. The scope is identity mass, scalar absolute tolerance and endpoints.
    /// Ineligible combinations return a typed refusal before entering user code.
    ///
    /// `Shipped` follows the protected method. Column-tested policies opt into the
    /// performance tier and use the driver's true residual test before returning each
    /// stage. `stats.route.driver_id` identifies the executed policy, and
    /// `stats.counters` includes all charged JVPs and linear work. `options.tier`
    /// records the input option. The explicit policy determines the executed tier.
    pub fn solve_matrix_free(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        policy: MfStageSolvePolicy,
    ) -> Result<crate::Solution, SolveError> {
        let caps =
            crate::Rodas5p::capabilities(problem, options).map_err(SolveError::Unsupported)?;
        // General sparse JVPs can be assembled into a dense matrix for dense output
        // or vector tolerances even when the capability query reports matrix-free.
        if caps.route != crate::FacadeRoute::MatrixFree
            || problem.band.is_some()
            || options.dense_output
            || matches!(&options.atol, crate::Atol::Vector(_))
        {
            return Err(SolveError::Unsupported(
                crate::Unsupported::MatrixFreePolicyRequiresJvpRoute,
            ));
        }
        crate::Rodas5p::solve_with_stage_policy(problem, span, y0, options, &[], None, policy)
    }

    /// [`VigilODE::solve_matrix_free`] under a column-tested `policy` with a right
    /// preconditioner of the GMRES stage solves (plan VIGILODE-UC-20261201, node UC-P2).
    ///
    /// The preconditioner declares a constant-coefficient operator near the problem's
    /// Jacobian ([`crate::spatial::SeparablePreconditioner`]). It changes the iterations and
    /// nothing else: every stage meets the same tolerance on the true residual of the
    /// problem's own JVP. A shift at or below an eigenvalue of the declared operator rejects
    /// the attempt as a linear-solve failure.
    ///
    /// The scope is that of `solve_matrix_free`; the shipped policy, another dimension and
    /// every request outside the scope are refused before any callback with
    /// [`crate::Unsupported::StagePreconditionerRequiresMatrixFreeRoute`], or with the
    /// capability query's own reason where the query refuses it. `stats.driver_work` is
    /// [`crate::DriverWork::PreconditionedMatrixFree`] and `stats.tier_executed` is the
    /// performance tier. Nothing selects this by default.
    pub fn solve_matrix_free_preconditioned(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        policy: MfStageSolvePolicy,
        preconditioner: &crate::spatial::SeparablePreconditioner,
    ) -> Result<crate::Solution, SolveError> {
        let caps =
            crate::Rodas5p::capabilities(problem, options).map_err(SolveError::Unsupported)?;
        if caps.route != crate::FacadeRoute::MatrixFree
            || problem.band.is_some()
            || options.dense_output
            || matches!(&options.atol, crate::Atol::Vector(_))
            || !policy.is_adaptive()
            || preconditioner.dimension() != problem.dimension
        {
            return Err(SolveError::Unsupported(
                crate::Unsupported::StagePreconditionerRequiresMatrixFreeRoute,
            ));
        }
        crate::Rodas5p::solve_mf_preconditioned(problem, span, y0, options, policy, preconditioner)
    }

    /// One entry for every explicitly selected stage linear algebra of the RODAS5P fast
    /// drivers ([`StagePolicy`]): `Shipped` is [`crate::Rodas5p::solve`], `MatrixFree` is
    /// [`VigilODE::solve_matrix_free`], `Banded` is [`VigilODE::solve_banded`] and
    /// `SparseDirect` is [`VigilODE::solve_sparse`]. The eight stages, the tableau, the
    /// controller and the output rules are the protected driver's in every policy; a
    /// policy changes only how each stage's linear system `W u = r` is solved, and a
    /// request outside the policy's route is refused with a typed [`crate::Unsupported`]
    /// before any callback.
    pub fn solve_stages(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        policy: StagePolicy,
    ) -> Result<crate::Solution, SolveError> {
        match policy {
            StagePolicy::Shipped => crate::Rodas5p::solve(problem, span, y0, options),
            StagePolicy::MatrixFree(p) => Self::solve_matrix_free(problem, span, y0, options, p),
            StagePolicy::Banded(p) => Self::solve_banded(problem, span, y0, options, p),
            StagePolicy::SparseDirect(p) => Self::solve_sparse(problem, span, y0, options, p),
        }
    }

    /// The matrix-free RODAS5P route with a tolerance-coupled inner solve, the column-tested
    /// stage-solve policy and the reassociated Krylov kernels
    /// ([`crate::mf_coupled`]; referee loop 2026-12-07, nodes RL-C6/RL-C7).
    ///
    /// [`Self::solve_matrix_free`] keeps the routed inner tolerance of `1e-10`; this entry
    /// sets `inner_rtol_factor * rtol` (clamped), which is what lets a Krylov stage solve stop
    /// where the algebraic error is already below the truncation error. The scope is the
    /// matrix-free route's: a JVP, identity mass, a scalar tolerance, no events and endpoint
    /// output; anything else is [`crate::Unsupported::MatrixFreePolicyRequiresJvpRoute`]
    /// before any callback. `stats.matrix_free_linear` records the inner tolerance that ran.
    /// Nothing selects this by default.
    pub fn solve_matrix_free_coupled(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        coupled: crate::mf_coupled::MfCoupledOptions,
    ) -> Result<crate::Solution, SolveError> {
        crate::mf_coupled::solve_matrix_free_coupled(problem, span, y0, options, coupled)
    }

    /// Solve a mass-matrix problem `M y' = f(t, y)` on the protected fast client driver
    /// with the dense mass stage client
    /// ([`rodas5p_integrators::stage_clients::MassDenseLuClient`]; referee loop 2026-12-07,
    /// nodes RL-C2/RL-C3). The stage equations, the embedded estimate and the W-filtered
    /// interior estimate are those of the sequential mass route of
    /// [`crate::Rodas5p::solve`]; the driver is the fast one, so a small system costs
    /// roughly a tenth per attempt. The states agree with the protected route to the
    /// tolerance, not bit for bit.
    ///
    /// Scope ([`crate::mass_fast::MassFastRefusal`] names what is outside it): a mass
    /// matrix, a Jacobian declaration that lowers to an explicit matrix, no events, and
    /// with dense output [`crate::InteriorError::WFilteredEnforce`] or
    /// [`crate::InteriorError::Off`]. A request outside the scope is
    /// [`SolveError::InvalidInput`] before any callback. `stats.route.entry_point` names
    /// the client driver entry and `stats.tier_executed` is the performance tier. Nothing
    /// selects this by default.
    pub fn solve_mass_fast(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
    ) -> Result<crate::Solution, SolveError> {
        crate::mass_fast::solve_mass_fast(problem, span, y0, options)
    }

    /// The mass frontend with its fallback: [`Self::solve_mass_fast`] when the request is
    /// in its scope, [`crate::Rodas5p::solve`] (the protected sequential mass route, or the
    /// default route of a problem without a mass matrix) otherwise. The second value is the
    /// reason the request went to the protected route, `None` when the fast route ran.
    pub fn solve_mass(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
    ) -> Result<(crate::Solution, Option<crate::mass_fast::MassFastRefusal>), SolveError> {
        crate::mass_fast::solve_mass(problem, span, y0, options)
    }

    /// Solve on the protected client driver with a sparse LU of the stage matrix on the
    /// declared pattern ([`rodas5p_integrators::stage_clients::SparseLuStageClient`]; plan
    /// VIGILODE-UC-20261201, node UC-P1): the direct route for a Jacobian that is neither
    /// narrow-banded nor separable, such as a variable-coefficient operator on a grid.
    ///
    /// The problem must supply [`crate::Jacobian::SparseJvp`]. The Jacobian is read from
    /// one JVP per colour group of the pattern's columns, whatever the default lowering of
    /// the pattern is: a banded pattern is admitted and is not assembled into a band. The
    /// scope is identity mass and endpoint output with a scalar or a vector tolerance.
    /// Every other request is refused before any callback with
    /// [`crate::Unsupported::SparsePolicyRequiresSparsePattern`], or with the capability
    /// query's own reason where the query refuses it. A product that contradicts the
    /// pattern in a row that no column of its group declares ends the run with
    /// [`SolveError::Driver`].
    /// The caller must supply a true structural pattern for all reached states
    /// and a correct deterministic linear JVP. Undeclared couplings that alias
    /// a declared column in the same colour, and wrong JVPs, can pass silently.
    /// A successful stop is conditional on this contract. Compare independently
    /// computed derivatives on representative states and directions, including
    /// the seam and boundary, before solving. Such finite probes are diagnostics,
    /// not proof of correctness for arbitrary callbacks.
    ///
    /// `path` is the numeric path of the sparse LU. The paths solve the same systems by
    /// different eliminations, so the states agree to rounding; which path is faster
    /// depends on the pattern. `stats.driver_work` is [`crate::DriverWork::SparseClient`]
    /// with the client, the path, the colours and the stored entries, and
    /// `stats.tier_executed` is the performance tier. Nothing selects this by default.
    pub fn solve_sparse(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        path: SparseLuPath,
    ) -> Result<crate::Solution, SolveError> {
        crate::Rodas5p::capabilities(problem, options).map_err(SolveError::Unsupported)?;
        crate::Rodas5p::solve_sparse_direct(problem, span, y0, options, path)
    }

    /// [`Self::solve_sparse`] with the continuous extension: the sparse direct stage client
    /// on the fast client-dense driver (referee loop 2026-12-07, node RL-C5).
    ///
    /// [`Self::solve_sparse`] is scoped to endpoint output; the prepared-client route
    /// ([`crate::Rodas5p::solve_prepared_sparse`]) already returns dense output under
    /// [`crate::InteriorError::WFilteredEnforce`] or [`crate::InteriorError::Off`]. This entry
    /// builds the client from the problem's declared pattern and calls that route, so that a
    /// sparse problem with an output grid does not fall back to a dense `n x n` LU. The
    /// declaration contract of [`Self::solve_sparse`] applies unchanged (a true structural
    /// pattern and a correct linear JVP). `Solution::at` evaluates the extension;
    /// `stats.driver_work` is [`crate::DriverWork::SparseClientDense`] under the interior
    /// control. Nothing selects this by default.
    pub fn solve_sparse_dense(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        path: SparseLuPath,
    ) -> Result<crate::Solution, SolveError> {
        use rodas5p_integrators::stage_clients::{
            SparseLuStageClient, assembly::SparsityPattern as ClientPattern,
        };
        let crate::Jacobian::SparseJvp { pattern, .. } = &problem.jacobian else {
            return Err(SolveError::Unsupported(
                crate::Unsupported::SparsePolicyRequiresSparsePattern,
            ));
        };
        let n = problem.dimension;
        let rows: Vec<Vec<usize>> = (0..n).map(|i| pattern.row(i).to_vec()).collect();
        let client_pattern = ClientPattern::from_rows(n, &rows)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let client = SparseLuStageClient::with_path(&client_pattern, path)
            .map_err(|e| SolveError::Driver(e.to_string()))?;
        crate::Rodas5p::solve_prepared_sparse(problem, span, y0, options, client)
            .map(|(solution, _client)| solution)
    }

    /// Explicit compressed-JVP seed plan for the same protected sparse
    /// driver as solve_sparse. The caller declares true structural sparsity
    /// and a deterministic exact linear JVP; the seed plan is checked against
    /// that pattern before any model callback. No default route changes.
    /// See DiffusionGrid::sphere_sparse_coloring for the even-longitude plan.
    pub fn solve_sparse_coloured(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        path: SparseLuPath,
        colours: &[usize],
    ) -> Result<crate::Solution, SolveError> {
        crate::Rodas5p::capabilities(problem, options).map_err(SolveError::Unsupported)?;
        crate::Rodas5p::solve_sparse_direct_with_colouring(
            problem,
            span,
            y0,
            options,
            path,
            Some(colours),
        )
    }

    /// Solve on the banded fast RODAS5P route with an explicitly selected stage linear
    /// algebra ([`crate::BandedStagePolicy`]). The stages, the controller, the output and
    /// the rejection rules are those of the protected fast driver in every policy.
    ///
    /// `Shipped` is [`crate::Rodas5p::solve`]. A candidate policy needs the banded fast
    /// route: a band Jacobian (or a banded sparse-JVP pattern) or a finite-difference
    /// Jacobian with [`Problem::banded`], identity mass and endpoint output. Every other
    /// combination, and a worker count other than one or two, is refused with
    /// [`crate::Unsupported::BandedPolicyRequiresBandedRoute`] before any callback.
    ///
    /// `stats.route.entry_point` names the client driver, `stats.driver_work` is
    /// [`crate::DriverWork::BandedClient`] with the client identifier, and
    /// `stats.tier_executed` is the performance tier for a candidate policy. `Tight`
    /// returns the protected driver's states and counters bit for bit; `TwoWay` agrees
    /// with them to rounding (a different elimination order) and returns the same bits
    /// with one worker as with two.
    pub fn solve_banded(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        policy: crate::BandedStagePolicy,
    ) -> Result<crate::Solution, SolveError> {
        crate::Rodas5p::solve_with_policies(
            problem,
            span,
            y0,
            options,
            &[],
            None,
            MfStageSolvePolicy::Shipped,
            policy,
        )
    }

    /// Solve on the protected client driver with the separable (Fourier) stage solver of a
    /// [`crate::spatial::DiffusionGrid`] (stage-lattice task SL-N5; derivations in
    /// `research/kernel_spectral_foundation_20261124/THEORY.md`).
    ///
    /// `stages` declares the Jacobian `L + c I` ([`crate::spatial::DiffusionGrid::separable_stages`]).
    /// The DFT in longitude (sphere) or in every axis (box) turns each stage matrix into one
    /// tridiagonal system per Fourier mode or one scalar per wave vector, so no Krylov
    /// iteration runs. Every preparation reads the inertia of the mode systems and refuses a
    /// step beyond the stage pencil, and every solve checks the stage mass identity. In
    /// [`crate::spatial::SeparableMode::Verified`] (the default) every solve forms the true
    /// residual with the problem's JVP and corrects it.
    ///
    /// The problem must reach the matrix-free route: identity mass, endpoint output and the
    /// grid's dimension; `Verified` mode also needs a JVP. Every other request is refused
    /// with [`crate::Unsupported::SeparableStagesRequireMatrixFreeRoute`] before any
    /// callback. `stats.driver_work` is [`crate::DriverWork::SeparableClient`] with the
    /// client's report, and `stats.tier_executed` is the performance tier.
    pub fn solve_separable(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        stages: &crate::spatial::SeparableStages,
    ) -> Result<crate::Solution, SolveError> {
        crate::Rodas5p::solve_with_clients(
            problem,
            span,
            y0,
            options,
            &[],
            None,
            MfStageSolvePolicy::Shipped,
            crate::BandedStagePolicy::Shipped,
            Some(stages),
        )
    }

    /// Select and run a registered integrator, preserving the driver's native result,
    /// route, work and typed stop. Use [`crate::MethodParams::default`] for ordinary
    /// ODEs. A Lawson split requires its declared flow and residual RHS.
    ///
    /// With [`crate::MethodChoice::Explicit`], [`crate::MethodParams`] also selects the
    /// stage linear algebra of RODAS5P ([`StagePolicy`], or the separable stage solver of
    /// a declared grid) and the relaxation of the lagged-LU RODAS5P method, so this one
    /// call reaches what [`VigilODE::solve_stages`] ([`VigilODE::solve_sparse`] among its
    /// policies), [`VigilODE::solve_separable`] and the
    /// integrator crate's lagged entry points reach. Their defaults change nothing.
    ///
    /// The optional portfolio fallback retries an admitted method from the initial
    /// state after a numerical stop, so the callback must support replay. Each method
    /// receives the configured per-run step budget. Inspect [`crate::MethodSolution::attempts`]
    /// and [`crate::MethodSolution::total_work`] for the costs of all attempts.
    pub fn solve_method(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        choice: crate::MethodChoice<'_>,
        params: &crate::MethodParams,
    ) -> Result<crate::MethodSolution, PortfolioError> {
        // Only Lawson reconstructs the full ODE from this residual and the declared flow.
        if params.lawson_flow.is_some()
            && !matches!(
                choice,
                crate::MethodChoice::Explicit(crate::METHOD_ID_LAWSON)
            )
        {
            return Err(PortfolioError::SplitRequiresLawson);
        }
        let plan = crate::MethodRegistry::route_with(problem, options, &choice, params)?;
        Ok(crate::MethodRegistry::solve(
            problem, span, y0, options, &plan,
        )?)
    }

    /// Solve `y' = f(t, y)` (or `M y' = f(t, y)`) over `span` from `y0`.
    ///
    /// The entry point is chosen by [`PreflightAnalyzer::analyze`]. `Err` means that
    /// nothing was integrated; a run that started and stopped early is `Ok` and carries
    /// its accepted prefix, its work and its typed stop.
    pub fn solve(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        opts: impl Into<VigilodeOptions>,
    ) -> Result<VigilodeSolution, SolveError> {
        let opts = opts.into();
        let mut ws = VigilodeWorkspace::new(problem.dimension(), opts.max_krylov_dim);
        VigilodeRouter::solve_with_workspace(problem, span, y0, &opts, &mut ws)
    }

    /// [`VigilODE::solve`] with a caller-provided [`VigilodeWorkspace`]: the checkpoint
    /// vector and the counters are reused across solves. The drivers still allocate their
    /// own storage on every solve.
    pub fn solve_with_workspace(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        opts: impl Into<VigilodeOptions>,
        ws: &mut VigilodeWorkspace,
    ) -> Result<VigilodeSolution, SolveError> {
        let opts = opts.into();
        VigilodeRouter::solve_with_workspace(problem, span, y0, &opts, ws)
    }

    /// Opt-in Track A3 causal routing consumer with strict pre-callback validation,
    /// derivative/assembly permissions, and accepted-state transaction fallback.
    ///
    /// Does not alter [`VigilODE::solve`], [`VigilODE::solve_sparse`],
    /// [`VigilODE::solve_method`], or [`crate::Rodas5p::solve`].
    pub fn solve_routed_causal(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        policy: crate::routing_a3::CausalRoutePolicy,
        descriptor: &crate::routing_a3::CausalRouteDescriptor<'_>,
    ) -> Result<crate::routing_a3::CausalRoutedSolution, SolveError> {
        crate::routing_a3::solve_routed_causal(problem, span, y0, options, policy, descriptor)
    }

    /// [`VigilODE::solve_routed_causal`] reusing a caller-provided
    /// [`crate::routing_a3::CausalRouteWorkspace`] across solves.
    pub fn solve_routed_causal_with_workspace(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        policy: crate::routing_a3::CausalRoutePolicy,
        descriptor: &crate::routing_a3::CausalRouteDescriptor<'_>,
        workspace: &mut crate::routing_a3::CausalRouteWorkspace,
    ) -> Result<crate::routing_a3::CausalRoutedSolution, SolveError> {
        crate::routing_a3::solve_routed_causal_with_workspace(
            problem, span, y0, options, policy, descriptor, workspace,
        )
    }

    /// Solve a partitioned additive/linear-implicit IMEX problem `y' = L(t) y + N(t, y)`
    /// using the 4th-order L-stable `ARK4(3)6L[2]SA` integrator (`critical_depth = 5`),
    /// supporting [`crate::SeparableImexLinear`], [`crate::SeparableBlockImexLinear`],
    /// and dense cubic output interpolation when `options.dense_output == true`.
    pub fn solve_imex(
        problem: &crate::ImexSplitProblem,
        linear: &mut dyn crate::ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        config: &crate::ImexRosenbrockConfig,
    ) -> Result<crate::ImexSolution, SolveError> {
        crate::imex_spatial::solve_imex(problem, linear, span, y0, options, config)
    }

    /// [`VigilODE::solve_imex`] reusing a caller-provided [`crate::ImexRosenbrockWorkspace`].
    pub fn solve_imex_with_workspace(
        problem: &crate::ImexSplitProblem,
        linear: &mut dyn crate::ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        config: &crate::ImexRosenbrockConfig,
        workspace: &mut crate::ImexRosenbrockWorkspace,
    ) -> Result<crate::ImexSolution, SolveError> {
        crate::imex_spatial::solve_imex_with_workspace(
            problem, linear, span, y0, options, config, workspace,
        )
    }

    /// [`VigilODE::solve_imex`] with an explicit [`crate::OutputSchedule`] (such as
    /// `OutputSchedule::uniform(...)`) and optional dense continuous output.
    #[allow(clippy::too_many_arguments)]
    pub fn solve_imex_with_schedule(
        problem: &crate::ImexSplitProblem,
        linear: &mut dyn crate::ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        options: &crate::Options,
        config: &crate::ImexRosenbrockConfig,
        schedule: &crate::OutputSchedule,
        workspace: &mut crate::ImexRosenbrockWorkspace,
    ) -> Result<crate::ImexSolution, SolveError> {
        crate::imex_spatial::solve_imex_with_schedule(
            problem, linear, span, y0, options, config, schedule, workspace,
        )
    }
}
