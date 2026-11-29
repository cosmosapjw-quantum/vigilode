//! Source-bound endpoint routes, separate from opaque callback routing.
use crate::spatial::mol::{self, CartesianLaplacian, MolOperator, SphereLaplacian};
use crate::{Atol, Options, Solution, SolveError};
use rodas5p_integrators::stage_clients::krylov::KrylovStats;
use rodas5p_integrators::{
    AdaptiveStepConfig, DriverPartial, GcrodrRecyclePolicy, KrylovWorkspaceOptions,
    MfStageSolvePolicy, OutputSchedule, Rodas5pFastResult, Rodas5pMfFastResult,
    Rodas5pMfFastWorkspace, RoutingOptions,
};
use std::sync::Arc;
/// Physical source. Custom sources explicitly declare autonomous analytic RHS/JVP/CSC consistency.
pub enum MolEndpointSource {
    /// Concrete Cartesian diffusion with known grid and diffusivity.
    Cartesian(Arc<CartesianLaplacian>),
    /// Concrete sphere diffusion with known geometry.
    Sphere(Arc<SphereLaplacian>),
    /// Other autonomous MOL source; no separable spectral model is inferred.
    Autonomous(Arc<dyn MolOperator>),
}
/// Executed route, not an inferred global stiffness regime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MolEndpointRoute {
    /// Analytic narrow-band direct.
    Band,
    /// Verified source-bound Fourier stages.
    Fourier,
    /// Exact line trial with original residual, otherwise GMRES.
    LineDirect,
    /// Adaptive axis selection by minimum bound.
    LineMinBound,
    /// Native per-stage GMRES without line setup.
    Unpreconditioned,
    /// Strong P1 with preallocated LS workspace.
    MatrixFree,
}
/// Native outcomes, including all available partial work.
pub enum MolEndpointOutcome {
    /// Existing facade with original typed status.
    Facade {
        /// Executed route.
        route: MolEndpointRoute,
        /// Native result.
        solution: Solution,
    },
    /// Existing native client driver.
    Client {
        /// Executed route.
        route: MolEndpointRoute,
        /// Native result.
        integration: Rodas5pFastResult,
        /// Accepted prefix on a typed numerical stop.
        partial: Option<DriverPartial>,
        /// Actual client counters.
        stages: KrylovStats,
    },
    /// Native matrix-free result with partial state.
    MatrixFree(Rodas5pMfFastResult),
}
impl MolEndpointOutcome {
    /// Actual route.
    pub fn route(&self) -> MolEndpointRoute {
        match self {
            Self::Facade { route, .. } | Self::Client { route, .. } => *route,
            Self::MatrixFree(_) => MolEndpointRoute::MatrixFree,
        }
    }
}
fn driver(e: rodas5p_core::CoreError) -> SolveError {
    SolveError::Driver(e.to_string())
}
fn p1(
    op: Arc<dyn MolOperator>,
    span: (f64, f64),
    y: &[f64],
    o: &Options,
) -> Result<MolEndpointOutcome, SolveError> {
    if o.dense_output {
        return Err(SolveError::InvalidInput("endpoint only".into()));
    }
    let Atol::Scalar(atol) = o.atol else {
        return Err(SolveError::InvalidInput(
            "matrix free scalar atol only".into(),
        ));
    };
    let p = mol::ode_problem(op).map_err(driver)?;
    let cfg = AdaptiveStepConfig {
        rtol: o.rtol,
        atol,
        initial_step: o.h0,
        max_attempts: o.max_steps,
        ..Default::default()
    };
    let grid = OutputSchedule::new(if span.0 == span.1 {
        vec![span.0]
    } else {
        vec![span.0, span.1]
    })
    .map_err(driver)?;
    let mut w =
        Rodas5pMfFastWorkspace::new(&p, &RoutingOptions::default().matrix_free).map_err(driver)?;
    w.set_gmres_into(true);
    w.set_gcrodr_policy(GcrodrRecyclePolicy::Legacy);
    w.set_ls_workspace(true);
    w.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())
        .map_err(driver)?;
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
        .map_err(driver)?;
    w.integrate_observed(&p, span, y, &cfg, &grid)
        .map(MolEndpointOutcome::MatrixFree)
        .map_err(driver)
}
impl crate::release_endpoint::ReleaseEndpoint {
    /// Integrate a declared autonomous physical source.
    pub fn solve_mol(
        source: MolEndpointSource,
        span: (f64, f64),
        y: &[f64],
        o: &Options,
    ) -> Result<MolEndpointOutcome, SolveError> {
        let op: Arc<dyn MolOperator> = match source {
            MolEndpointSource::Cartesian(x) => x,
            MolEndpointSource::Sphere(x) => x,
            MolEndpointSource::Autonomous(x) => x,
        };
        // RED: the source-aware portfolio has not yet been admitted.
        p1(op, span, y, o)
    }
}
