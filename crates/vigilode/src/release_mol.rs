//! Source-bound endpoint routes, separate from opaque callback routing.
use crate::release_endpoint::EndpointOutcome;
use crate::spatial::mol::{self, Boundary, CartesianLaplacian, MolOperator, SphereLaplacian};
use crate::spatial::{DiffusionGrid, SeparableStages, autonomous_mol_problem};
use crate::{Atol, Options, Solution, SolveError};
use rodas5p_integrators::integrate_rodas5p_fast_client_observed_with_atol;
use rodas5p_integrators::stage_clients::krylov::{
    KrylovPreconditioner, KrylovStageClient, KrylovStats, LineAxisPolicy, PerStageGmresOptions,
    StageStoppingRule,
};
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
#[expect(
    clippy::large_enum_variant,
    reason = "Preserve the public inline outcome variants without adding boxing allocations"
)]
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
        if !crate::release_endpoint::valid_span(span) {
            return Err(SolveError::InvalidInput(
                "finite representable forward span required".into(),
            ));
        }
        // Only concrete native diffusion sources may supply the spectral model.
        // A generic declaration cannot activate Fourier by claiming linearity.
        let (op, spectral): (Arc<dyn MolOperator>, Option<SeparableStages>) = match source {
            MolEndpointSource::Cartesian(x) => {
                let g = x.grid();
                let s = if g.dims() >= 2 && g.boundaries().iter().all(|b| *b == Boundary::Periodic)
                {
                    let grid = match g.dims() {
                        2 => DiffusionGrid::periodic_box::<2>(
                            g.cells().try_into().unwrap(),
                            g.lengths().try_into().unwrap(),
                            x.diffusivity().try_into().unwrap(),
                        )?,
                        3 => DiffusionGrid::periodic_box::<3>(
                            g.cells().try_into().unwrap(),
                            g.lengths().try_into().unwrap(),
                            x.diffusivity().try_into().unwrap(),
                        )?,
                        _ => unreachable!("checked native grid dimension"),
                    };
                    Some(grid.separable_stages(0.)?)
                } else {
                    None
                };
                (x, s)
            }
            MolEndpointSource::Sphere(x) => {
                let g = x.grid();
                let s =
                    DiffusionGrid::sphere(g.rings(), g.longitudes(), g.radius(), x.diffusivity())?
                        .separable_stages(0.)?;
                (x, Some(s))
            }
            MolEndpointSource::Autonomous(x) => (x, None),
        };
        let facade = autonomous_mol_problem(op.clone());
        let config = crate::explicit::validate(&facade, span, y, o)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let n = op.dimension();
        let structure = op.structure();
        let lines = structure.lines();
        let (l, u) = structure.bandwidth();
        if structure.species() == 1
            && lines.len() == 1
            && !lines[0].periodic
            && n >= 2
            && l <= 1
            && u <= 1
        {
            let EndpointOutcome::Implicit(solution) =
                Self::solve_autonomous_narrow_mol(op, span, y, o)?
            else {
                unreachable!("native band result")
            };
            return Ok(MolEndpointOutcome::Facade {
                route: MolEndpointRoute::Band,
                solution,
            });
        }
        if let Some(stages) = spectral {
            let solution = crate::VigilODE::solve_separable(&facade, span, y, o, &stages)?;
            return Ok(MolEndpointOutcome::Facade {
                route: MolEndpointRoute::Fourier,
                solution,
            });
        }
        if structure.species() != 1 || lines.is_empty() || lines.len() > 3 {
            return p1(op, span, y, o);
        }
        let rule = StageStoppingRule::protected_production().map_err(driver)?;
        let mut linear = PerStageGmresOptions::baseline();
        linear.recompute_final = true;
        let (route, client) = match lines.len() {
            1 => (
                MolEndpointRoute::LineDirect,
                KrylovStageClient::per_stage_line_auto(
                    op.clone(),
                    rule,
                    linear,
                    LineAxisPolicy::CostAware,
                    true,
                    false,
                ),
            ),
            2 => (
                MolEndpointRoute::LineMinBound,
                KrylovStageClient::per_stage_line_auto(
                    op.clone(),
                    rule,
                    linear,
                    LineAxisPolicy::MinBound,
                    false,
                    false,
                ),
            ),
            _ => (
                MolEndpointRoute::Unpreconditioned,
                KrylovStageClient::per_stage(n, rule, linear, KrylovPreconditioner::None),
            ),
        };
        let client = client.map_err(driver)?;
        let handle = client.stats_handle();
        let problem = mol::ode_problem(op).map_err(driver)?;
        let atols = config.atol.unwrap_or_else(|| vec![config.adaptive.atol; n]);
        let schedule = OutputSchedule::new(if span.0 == span.1 {
            vec![span.0]
        } else {
            vec![span.0, span.1]
        })
        .map_err(driver)?;
        let (integration, partial, _) = integrate_rodas5p_fast_client_observed_with_atol(
            &problem,
            Box::new(client),
            span,
            y,
            &config.adaptive,
            &schedule,
            &atols,
        )
        .map_err(driver)?;
        // Never restart the trajectory on an error or a numerical stop.
        Ok(MolEndpointOutcome::Client {
            route,
            integration,
            partial,
            stages: handle.snapshot(),
        })
    }
}
