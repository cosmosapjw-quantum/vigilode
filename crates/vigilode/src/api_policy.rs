//! Explicit execution of existing solver APIs under an output/permission contract.
//!
//! Callers select the numerical family by the `execute_*` function. This layer
//! does not infer stiffness, consult case identifiers or reference errors, rank
//! methods, run timing pilots, or change production defaults.
//!
//! [`OutputRequest`] is authoritative for the legacy `Options::dense_output`
//! flag: endpoint/landing calls derive `false`, retained calls derive `true`.
//! DOPRI requested sampling also derives `false`, since its retained-output
//! contract is unsupported. Both the input and executed flag are recorded.
//! In contrast, `Options::interior_error` must equal the explicit request; a
//! mismatch or unsupported requested control is refused before callbacks.
//! Endpoints and step landings require `InteriorError::Off` because they do not
//! request an interpolated-interior control. No tolerance or control is weakened.
//!
//! Prepared sparse caches are caller supplied. Their pattern must match the
//! problem for their whole lifetime; this module cannot inspect that private
//! cache identity and never certifies cache reuse. Unsupported requests are
//! rejected before `PreparedSparseCache::solve` can take the client.

use std::sync::Arc;

use rodas5p_core::CoreError;
use rodas5p_integrators::{
    AdaptiveObservedIntegrationResult, AdaptiveStepConfig, DenseErrorControl, DenseErrorReport,
    DenseOutputError, DriverPartial, ImexDenseSamplingStats, ImexDenseSegments,
    ImexRosenbrockConfig, ImexRosenbrockResult, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, IntegrationMethod, InteriorSampling, OutputSamplingPlan, OutputSchedule,
    Rodas5pDenseSegment, integrate_adaptive_dense_observed_with_partial,
    integrate_adaptive_dense_observed_with_segments,
};
use serde::Serialize;

use crate::{
    Atol, DerivativeFallback, Dopri5, ExplicitSolution, ExplicitSolveError, FacadeRoute,
    InteriorError, Jacobian, Options, OutputAccuracy, Problem, Rodas5p, Solution, SolveError,
    Unsupported, fd::Guard, routing_a2::PreparedSparseCache,
};

/// The caller's observation and retention requirement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutputRequest<'a> {
    /// Only the span endpoints (or the native failed-run prefix).
    Endpoints,
    /// Interpolate requested times without retaining accepted-step segments.
    RequestedSamples(&'a [f64]),
    /// Retain the continuous extension for arbitrary later queries.
    RetainedContinuous,
    /// Explicitly shorten steps to land on the supplied times.
    StepLandings(&'a [f64]),
}

/// Serializable output category without borrowed schedule storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiOutputKind {
    /// Endpoint output.
    Endpoints,
    /// Requested interpolated samples.
    RequestedSamples,
    /// Retained continuous extension.
    RetainedContinuous,
    /// Actual step landings.
    StepLandings,
}

impl OutputRequest<'_> {
    /// Stable output category for execution receipts.
    pub fn kind(self) -> ApiOutputKind {
        match self {
            Self::Endpoints => ApiOutputKind::Endpoints,
            Self::RequestedSamples(_) => ApiOutputKind::RequestedSamples,
            Self::RetainedContinuous => ApiOutputKind::RetainedContinuous,
            Self::StepLandings(_) => ApiOutputKind::StepLandings,
        }
    }
}

/// Permissions, not cost estimates or solver preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ApiPermissions {
    /// Permission for supplied derivatives and finite-difference fallback.
    pub derivatives: DerivativeFallback,
    /// Resource ceiling for a route materializing an n-by-n matrix.
    pub max_dense_dimension: usize,
    /// Permit the full-Jacobian matrix-free RODAS route.
    /// Caller-supplied IMEX split operators have their own explicit authority.
    pub allow_matrix_free: bool,
}

/// Complete explicit observation/control request for one selected family.
#[derive(Clone, Copy, Debug)]
pub struct ApiRequest<'a> {
    /// Output and retention semantics.
    pub output: OutputRequest<'a>,
    /// Requested interior local-estimate control; never silently downgraded.
    pub interior_error: InteriorError,
    /// Derivative and matrix-resource permissions.
    pub permissions: ApiPermissions,
}

/// Numerical family explicitly chosen by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiFamily {
    /// RHS-only DOPRI5.
    Dopri5,
    /// ARK43 with a declared split and supplied linear backend.
    ImexArk43,
    /// Sequential RODAS with direct dense stage algebra.
    RodasSequential,
    /// Existing protected RODAS facade routing.
    RodasFacade,
    /// Explicit caller-supplied sparse stage cache.
    PreparedSparse,
}

/// Observer actually used by the selected entry point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiObserver {
    /// No interpolation.
    Endpoints,
    /// Actual endpoint landing at requested times.
    StepLandings,
    /// Existing DOPRI5 quartic continuous extension.
    DopriQuartic,
    /// Existing ARK43 continuous extension, unchanged.
    Ark43Continuous,
    /// Existing RODAS5P continuous extension, unchanged.
    RodasContinuous,
}

/// What authorizes the backend's derivative or operator work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiBackendAuthority {
    /// RHS calls only; supplied derivatives are not used.
    RhsOnly,
    /// Caller explicitly supplied an IMEX physical split operator/solver.
    DeclaredSplitOperator,
    /// Supplied dense Jacobian.
    ProvidedDenseJacobian,
    /// Supplied banded Jacobian.
    ProvidedBandedJacobian,
    /// Declared sparse pattern permits compressed-JVP assembly.
    DeclaredSparseJvpAssembly,
    /// Supplied JVP permits matrix-free full-Jacobian action only.
    JvpMatrixFreeOnly,
    /// Explicit permission for finite-difference derivatives.
    FiniteDifference,
}

/// Cache information actually available to this wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiCacheState {
    /// No prepared sparse cache argument.
    NotApplicable,
    /// Caller supplied a cache; prior use and pattern equality are not certified.
    CallerProvided,
}

/// Actual execution contract; this is not a global accuracy certificate.
#[derive(Clone, Debug, Serialize)]
pub struct ApiReceipt {
    /// Explicit family.
    pub family: ApiFamily,
    /// Public API actually invoked by this layer.
    pub entry_point: &'static str,
    /// Native driver/entry identifier from the selected API or result.
    pub native_entry_point: &'static str,
    /// Executed native driver identity.
    pub driver: &'static str,
    /// Output and retention contract.
    pub output: ApiOutputKind,
    /// Observer actually run.
    pub observer: ApiObserver,
    /// Endpoint/interior local-estimate contract.
    pub accuracy: OutputAccuracy,
    /// Actual interior control.
    pub interior_error: InteriorError,
    /// Authorized derivative/resource policy.
    pub permissions: ApiPermissions,
    /// Actual backend authority.
    pub backend_authority: ApiBackendAuthority,
    /// Caller-provided cache, without inferred amortization/reuse.
    pub cache: ApiCacheState,
    /// Legacy output flag supplied by the caller, where applicable.
    pub input_options_dense_output: Option<bool>,
    /// Flag derived from this output request, where applicable.
    pub executed_options_dense_output: Option<bool>,
    /// True only for the explicit landing contract.
    pub output_can_clip_steps: bool,
    /// Always false: local estimators are not global error certificates.
    pub global_error_certified: bool,
}

/// Unmodified native result and the contract that produced it.
#[derive(Debug)]
pub struct ApiRun<T> {
    /// Executed entry and authority.
    pub receipt: ApiReceipt,
    /// Native result, including unsuccessful status and partial work/state.
    pub result: T,
}

/// Native IMEX result with precisely the requested retained storage.
#[derive(Debug)]
pub struct ImexApiResult {
    /// Integration result; unsuccessful runs are not converted into successes.
    pub run: ImexRosenbrockResult,
    /// Present only for retained continuous output.
    pub segments: Option<ImexDenseSegments>,
    /// Present only for requested-only dense sampling.
    pub sampling: Option<ImexDenseSamplingStats>,
}

/// Native sequential RODAS result, interior work, and failure prefix.
#[derive(Debug)]
pub struct SequentialApiResult {
    /// Native integration result with facade FD callback work merged if used.
    pub run: AdaptiveObservedIntegrationResult,
    /// Actual interior-estimator report.
    pub report: DenseErrorReport,
    /// Native last-accepted-state failure record.
    pub partial: Option<DriverPartial>,
    /// Present only when arbitrary later queries were requested.
    pub segments: Option<Vec<Rodas5pDenseSegment>>,
}

/// Admission refusals decided before model callbacks and before cache take.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiRefusal {
    /// The selected API cannot provide this output/retention contract.
    #[error("{family:?} does not implement {output:?} on this execution surface")]
    OutputUnsupported {
        /// Selected numerical family.
        family: ApiFamily,
        /// Unsupported output/retention requirement.
        output: ApiOutputKind,
    },
    /// The selected API cannot implement the requested interior control.
    #[error("{family:?} does not implement interior control {requested:?} for this output")]
    InteriorControlUnsupported {
        /// Selected numerical family.
        family: ApiFamily,
        /// Requested interior-estimator control.
        requested: InteriorError,
    },
    /// Two explicit control settings disagree.
    #[error("Options::interior_error differs from the ApiRequest")]
    ConflictingInteriorControl,
    /// Full-Jacobian derivative work was not authorized.
    #[error("the selected RODAS route requires derivative permission")]
    DerivativesForbidden,
    /// FD Jacobian work was not authorized.
    #[error("a finite-difference Jacobian requires AllowFiniteDifference")]
    FiniteDifferenceNotAllowed,
    /// Nonautonomous derivative work would silently invoke FD.
    #[error("ProvidedOnly requires autonomy or a supplied time derivative")]
    MissingTimeDerivative,
    /// A bare JVP does not authorize dense column assembly.
    #[error("a bare JVP permits matrix-free work, not dense assembly")]
    DenseAssemblyFromBareJvp,
    /// Matrix-free RODAS is an explicit permission.
    #[error("the selected route requires allow_matrix_free")]
    MatrixFreeNotAllowed,
    /// The requested dense workspace exceeds its resource ceiling.
    #[error("dense dimension {dimension} exceeds resource ceiling {maximum}")]
    DenseDimensionLimit {
        /// Problem dimension.
        dimension: usize,
        /// Caller-authorized dense dimension ceiling.
        maximum: usize,
    },
    /// The selected sequential direct driver needs an explicit Jacobian.
    #[error("the sequential direct API requires an explicit Jacobian after lowering")]
    SequentialNeedsExplicitJacobian,
    /// Sequential scalar controller cannot accept a componentwise tolerance.
    #[error("the sequential API accepts scalar atol only")]
    SequentialVectorAtol,
    /// This selected native API does not implement event processing.
    #[error("events require the retained-output facade API")]
    EventsUnsupported,
    /// Sparse cache admission requires its declared sparse problem.
    #[error("prepared sparse requires SparseJvp, identity mass and no separate band declaration")]
    PreparedSparseRequirements,
    /// An existing facade feature combination is unsupported.
    #[error("underlying facade refusal: {0}")]
    Facade(Unsupported),
}

/// Typed admission or underlying execution error; native failed results remain results.
#[derive(Debug, thiserror::Error)]
pub enum ApiPolicyError {
    /// Refusal without model callbacks/cache take.
    #[error(transparent)]
    Unsupported(#[from] ApiRefusal),
    /// Existing DOPRI error (including its native partial payload).
    #[error(transparent)]
    Explicit(#[from] ExplicitSolveError),
    /// Existing facade error.
    #[error(transparent)]
    Facade(#[from] SolveError),
    /// Native input/callback error.
    #[error(transparent)]
    Core(#[from] CoreError),
    /// Native dense-driver error.
    #[error(transparent)]
    Dense(#[from] DenseOutputError),
}

fn require_off(family: ApiFamily, request: &ApiRequest<'_>) -> Result<(), ApiRefusal> {
    if request.interior_error != InteriorError::Off {
        return Err(ApiRefusal::InteriorControlUnsupported {
            family,
            requested: request.interior_error,
        });
    }
    Ok(())
}

fn output_refusal(family: ApiFamily, request: &ApiRequest<'_>) -> ApiRefusal {
    ApiRefusal::OutputUnsupported {
        family,
        output: request.output.kind(),
    }
}

fn options_for(options: &Options, request: &ApiRequest<'_>) -> Result<Options, ApiRefusal> {
    if options.interior_error != request.interior_error {
        return Err(ApiRefusal::ConflictingInteriorControl);
    }
    let mut executed = options.clone();
    executed.dense_output = matches!(request.output, OutputRequest::RetainedContinuous);
    Ok(executed)
}

fn span_schedule(span: (f64, f64)) -> Result<OutputSchedule, CoreError> {
    OutputSchedule::new(if span.0 == span.1 {
        vec![span.0]
    } else {
        vec![span.0, span.1]
    })
}

fn schedule(request: &ApiRequest<'_>, span: (f64, f64)) -> Result<OutputSchedule, CoreError> {
    let output = match request.output {
        OutputRequest::Endpoints | OutputRequest::RetainedContinuous => span_schedule(span)?,
        OutputRequest::RequestedSamples(times) | OutputRequest::StepLandings(times) => {
            OutputSchedule::new(times.to_vec())?
        }
    };
    output.validate_span(span.0, span.1)?;
    Ok(output)
}

fn receipt(
    family: ApiFamily,
    request: &ApiRequest<'_>,
    observer: ApiObserver,
    authority: ApiBackendAuthority,
) -> ApiReceipt {
    let accuracy = match request.output {
        OutputRequest::Endpoints | OutputRequest::StepLandings(_) => {
            OutputAccuracy::EndpointLocalEstimate
        }
        _ if request.interior_error == InteriorError::Off => {
            OutputAccuracy::EndpointEstimateWithUncheckedInterior
        }
        _ => OutputAccuracy::EndpointAndInteriorLocalEstimates,
    };
    ApiReceipt {
        family,
        entry_point: "",
        native_entry_point: "",
        driver: "",
        output: request.output.kind(),
        observer,
        accuracy,
        interior_error: request.interior_error,
        permissions: request.permissions,
        backend_authority: authority,
        cache: ApiCacheState::NotApplicable,
        input_options_dense_output: None,
        executed_options_dense_output: None,
        output_can_clip_steps: matches!(request.output, OutputRequest::StepLandings(_)),
        global_error_certified: false,
    }
}

fn option_receipt(receipt: &mut ApiReceipt, input: &Options, executed: &Options) {
    receipt.input_options_dense_output = Some(input.dense_output);
    receipt.executed_options_dense_output = Some(executed.dense_output);
}

fn check_derivatives(
    problem: &Problem,
    permissions: ApiPermissions,
) -> Result<ApiBackendAuthority, ApiRefusal> {
    if permissions.derivatives == DerivativeFallback::Forbidden {
        return Err(ApiRefusal::DerivativesForbidden);
    }
    if permissions.derivatives == DerivativeFallback::ProvidedOnly
        && !problem.autonomous
        && problem.time_derivative.is_none()
    {
        return Err(ApiRefusal::MissingTimeDerivative);
    }
    Ok(match problem.jacobian {
        Jacobian::FiniteDifference => {
            if permissions.derivatives != DerivativeFallback::AllowFiniteDifference {
                return Err(ApiRefusal::FiniteDifferenceNotAllowed);
            }
            ApiBackendAuthority::FiniteDifference
        }
        Jacobian::Dense(_) => ApiBackendAuthority::ProvidedDenseJacobian,
        Jacobian::Banded { .. } => ApiBackendAuthority::ProvidedBandedJacobian,
        Jacobian::Jvp(_) => ApiBackendAuthority::JvpMatrixFreeOnly,
        Jacobian::SparseJvp { .. } => ApiBackendAuthority::DeclaredSparseJvpAssembly,
    })
}

fn check_dense_dimension(problem: &Problem, permissions: ApiPermissions) -> Result<(), ApiRefusal> {
    if problem.dimension > permissions.max_dense_dimension {
        return Err(ApiRefusal::DenseDimensionLimit {
            dimension: problem.dimension,
            maximum: permissions.max_dense_dimension,
        });
    }
    Ok(())
}

/// Execute the existing DOPRI facade, without derivative work or retained segments.
pub fn execute_dopri5(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    request: &ApiRequest<'_>,
) -> Result<ApiRun<ExplicitSolution>, ApiPolicyError> {
    let family = ApiFamily::Dopri5;
    if matches!(request.output, OutputRequest::RetainedContinuous) {
        return Err(output_refusal(family, request).into());
    }
    require_off(family, request)?;
    let options_run = options_for(options, request)?;
    let (result, observer, entry, native) = match request.output {
        OutputRequest::Endpoints => (
            Dopri5::solve(problem, span, y0, &options_run)?,
            ApiObserver::Endpoints,
            "Dopri5::solve",
            "integrate_dopri5_observed",
        ),
        OutputRequest::RequestedSamples(times) => (
            Dopri5::solve_dense_observed(problem, span, y0, &options_run, times)?,
            ApiObserver::DopriQuartic,
            "Dopri5::solve_dense_observed",
            "integrate_dopri5_dense_observed",
        ),
        OutputRequest::StepLandings(times) => (
            Dopri5::solve_observed(problem, span, y0, &options_run, times)?,
            ApiObserver::StepLandings,
            "Dopri5::solve_observed",
            "integrate_dopri5_observed",
        ),
        OutputRequest::RetainedContinuous => unreachable!("refused before execution"),
    };
    let mut receipt = receipt(family, request, observer, ApiBackendAuthority::RhsOnly);
    receipt.entry_point = entry;
    receipt.native_entry_point = native;
    receipt.driver = result.stats.method;
    option_receipt(&mut receipt, options, &options_run);
    Ok(ApiRun { receipt, result })
}

/// Execute ARK43 using the explicitly supplied physical split and backend.
/// Derivative permissions do not synthesize a full Jacobian from this split.
#[allow(clippy::too_many_arguments)]
pub fn execute_imex(
    workspace: &mut ImexRosenbrockWorkspace,
    problem: &ImexSplitProblem,
    linear: &mut dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    adaptive: &AdaptiveStepConfig,
    config: &ImexRosenbrockConfig,
    request: &ApiRequest<'_>,
) -> Result<ApiRun<ImexApiResult>, ApiPolicyError> {
    let family = ApiFamily::ImexArk43;
    require_off(family, request)?;
    if config.enable_ros_defect_sweep
        && request.permissions.derivatives == DerivativeFallback::Forbidden
    {
        return Err(ApiRefusal::DerivativesForbidden.into());
    }
    let output = schedule(request, span)?;
    let (run, segments, sampling, observer, entry) = match request.output {
        OutputRequest::Endpoints | OutputRequest::StepLandings(_) => (
            workspace.integrate_observed(problem, linear, span, y0, adaptive, &output, config)?,
            None,
            None,
            if matches!(request.output, OutputRequest::Endpoints) {
                ApiObserver::Endpoints
            } else {
                ApiObserver::StepLandings
            },
            "ImexRosenbrockWorkspace::integrate_observed",
        ),
        OutputRequest::RequestedSamples(_) => {
            let (run, sampling) = workspace.integrate_sampled_dense_observed(
                problem, linear, span, y0, adaptive, &output, config,
            )?;
            (
                run,
                None,
                Some(sampling),
                ApiObserver::Ark43Continuous,
                "ImexRosenbrockWorkspace::integrate_sampled_dense_observed",
            )
        }
        OutputRequest::RetainedContinuous => {
            let (run, segments) = workspace
                .integrate_dense_observed(problem, linear, span, y0, adaptive, &output, config)?;
            (
                run,
                Some(segments),
                None,
                ApiObserver::Ark43Continuous,
                "ImexRosenbrockWorkspace::integrate_dense_observed",
            )
        }
    };
    let mut receipt = receipt(
        family,
        request,
        observer,
        ApiBackendAuthority::DeclaredSplitOperator,
    );
    receipt.entry_point = entry;
    receipt.native_entry_point = entry;
    receipt.driver = run.driver;
    Ok(ApiRun {
        receipt,
        result: ImexApiResult {
            run,
            segments,
            sampling,
        },
    })
}

/// Execute ordinary protected RODAS facade routing for endpoints or retained output.
/// Requested-only storage is refused; it is not emulated by a full store then discard.
pub fn execute_rodas_facade(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    request: &ApiRequest<'_>,
) -> Result<ApiRun<Solution>, ApiPolicyError> {
    let family = ApiFamily::RodasFacade;
    if !matches!(
        request.output,
        OutputRequest::Endpoints | OutputRequest::RetainedContinuous
    ) {
        return Err(output_refusal(family, request).into());
    }
    if matches!(request.output, OutputRequest::Endpoints) {
        require_off(family, request)?;
    }
    let options_run = options_for(options, request)?;
    let authority = check_derivatives(problem, request.permissions)?;
    let caps = Rodas5p::capabilities(problem, &options_run).map_err(ApiRefusal::Facade)?;
    let sparse_nonband =
        matches!(&problem.jacobian, Jacobian::SparseJvp { pattern, .. } if !pattern.is_banded());
    let dense_materialized = matches!(problem.jacobian, Jacobian::Dense(_))
        || matches!(
            caps.route,
            FacadeRoute::DenseFast | FacadeRoute::FastDense | FacadeRoute::SequentialDense
        )
        || (sparse_nonband && options_run.dense_output);
    if dense_materialized {
        check_dense_dimension(problem, request.permissions)?;
    }
    if caps.route == FacadeRoute::MatrixFree
        && !dense_materialized
        && !request.permissions.allow_matrix_free
    {
        return Err(ApiRefusal::MatrixFreeNotAllowed.into());
    }
    let result = Rodas5p::solve(problem, span, y0, &options_run)?;
    let mut receipt = receipt(
        family,
        request,
        if options_run.dense_output {
            ApiObserver::RodasContinuous
        } else {
            ApiObserver::Endpoints
        },
        authority,
    );
    receipt.entry_point = "Rodas5p::solve";
    receipt.native_entry_point = result.stats.route.entry_point;
    receipt.driver = result.stats.route.driver_id;
    option_receipt(&mut receipt, options, &options_run);
    Ok(ApiRun { receipt, result })
}

/// Execute the caller's prepared sparse cache. Retained output supports Off
/// and actual WFilteredEnforce; endpoints require Off.
/// Unsupported control/output requests never take or invalidate the cache client.
pub fn execute_prepared_sparse(
    cache: &mut PreparedSparseCache,
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    request: &ApiRequest<'_>,
) -> Result<ApiRun<Solution>, ApiPolicyError> {
    let family = ApiFamily::PreparedSparse;
    if !matches!(
        request.output,
        OutputRequest::Endpoints | OutputRequest::RetainedContinuous
    ) {
        return Err(output_refusal(family, request).into());
    }
    if matches!(request.output, OutputRequest::Endpoints)
        || request.interior_error == InteriorError::Enforce
    {
        require_off(family, request)?;
    }
    let options_run = options_for(options, request)?;
    if !matches!(problem.jacobian, Jacobian::SparseJvp { .. })
        || problem.mass.is_some()
        || problem.band.is_some()
    {
        return Err(ApiRefusal::PreparedSparseRequirements.into());
    }
    if !problem.events.is_empty() {
        return Err(ApiRefusal::EventsUnsupported.into());
    }
    let authority = check_derivatives(problem, request.permissions)?;
    let result = cache.solve(problem, span, y0, &options_run)?;
    let mut receipt = receipt(
        family,
        request,
        if options_run.dense_output {
            ApiObserver::RodasContinuous
        } else {
            ApiObserver::Endpoints
        },
        authority,
    );
    receipt.entry_point = "PreparedSparseCache::solve";
    receipt.native_entry_point = result.stats.route.entry_point;
    receipt.driver = result.stats.route.driver_id;
    receipt.cache = ApiCacheState::CallerProvided;
    option_receipt(&mut receipt, options, &options_run);
    Ok(ApiRun { receipt, result })
}

/// Execute the existing sequential RODAS sampler or retained-segment API.
/// The facade problem is lowered once so supplied/FD time-derivative permissions
/// are checkable. W-filtered control uses EveryStep for both sampled and retained
/// requests, keeping observation-grid placement out of its acceptance decisions.
pub fn execute_rodas_sequential(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    request: &ApiRequest<'_>,
) -> Result<ApiRun<SequentialApiResult>, ApiPolicyError> {
    let family = ApiFamily::RodasSequential;
    if matches!(
        request.output,
        OutputRequest::Endpoints | OutputRequest::StepLandings(_)
    ) {
        require_off(family, request)?;
    }
    let options_run = options_for(options, request)?;
    if !problem.events.is_empty() {
        return Err(ApiRefusal::EventsUnsupported.into());
    }
    let authority = check_derivatives(problem, request.permissions)?;
    if matches!(problem.jacobian, Jacobian::Jvp(_)) {
        return Err(ApiRefusal::DenseAssemblyFromBareJvp.into());
    }
    check_dense_dimension(problem, request.permissions)?;
    let atol = match options.atol {
        Atol::Scalar(value) => value,
        Atol::Vector(_) => return Err(ApiRefusal::SequentialVectorAtol.into()),
    };
    if problem.dimension == 0 || y0.len() != problem.dimension || !y0.iter().all(|v| v.is_finite())
    {
        return Err(
            CoreError::InvalidInput("sequential API initial state/shape invalid".into()).into(),
        );
    }
    let output = schedule(request, span)?;
    let sampling = match request.output {
        OutputRequest::StepLandings(times) => OutputSamplingPlan::new(output, times.to_vec())?,
        _ => OutputSamplingPlan::dense(output),
    };
    let adaptive = AdaptiveStepConfig {
        atol,
        rtol: options.rtol,
        initial_step: options.h0,
        max_attempts: options.max_steps,
        ..AdaptiveStepConfig::default()
    };
    adaptive.validate()?;
    let control = match request.interior_error {
        InteriorError::Off => DenseErrorControl::Off,
        InteriorError::WFilteredEnforce => DenseErrorControl::WFilteredEnforce,
        InteriorError::Enforce => DenseErrorControl::Enforce,
    };
    let guard = Arc::new(Guard::default());
    let ode = crate::solve::lowered_driver_problem(problem, &guard)?;
    // Nonband SparseJvp lowering intentionally leaves a JVP-only provider.
    // This explicit sequential family uses the native default Direct solver;
    // do not invent a dense assembly or change the linear method to admit it.
    if !ode.has_explicit_jacobian() {
        return Err(ApiRefusal::SequentialNeedsExplicitJacobian.into());
    }
    let retained = matches!(request.output, OutputRequest::RetainedContinuous);
    let (mut run, report, partial, segments, native) = if retained {
        let result = integrate_adaptive_dense_observed_with_segments(
            &ode,
            span,
            y0,
            IntegrationMethod::Sequential,
            None,
            None,
            &adaptive,
            &sampling,
            control,
            InteriorSampling::EveryStep,
        )?;
        (
            result.result,
            result.report,
            result.partial,
            Some(result.segments),
            "integrate_adaptive_dense_observed_with_segments",
        )
    } else {
        let (run, report, partial) = integrate_adaptive_dense_observed_with_partial(
            &ode,
            span,
            y0,
            IntegrationMethod::Sequential,
            None,
            None,
            &adaptive,
            &sampling,
            control,
            InteriorSampling::EveryStep,
        )?;
        (
            run,
            report,
            partial,
            None,
            "integrate_adaptive_dense_observed_with_partial",
        )
    };
    // The facade's FD callbacks run outside OdeProblem's RHS accounting.
    // Preserve the same explicit charges as the ordinary facade.
    let fd = guard.fd_work();
    run.observed.counters.rhs_calls += fd.rhs_calls;
    run.observed.counters.rhs_evaluations += fd.rhs_calls;
    run.observed.counters.jvp_vectors += guard.compressed_jvp_vectors();
    let observer = match request.output {
        OutputRequest::Endpoints => ApiObserver::Endpoints,
        OutputRequest::StepLandings(_) => ApiObserver::StepLandings,
        _ => ApiObserver::RodasContinuous,
    };
    let mut receipt = receipt(family, request, observer, authority);
    receipt.entry_point = native;
    receipt.native_entry_point = native;
    receipt.driver = rodas5p_integrators::RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID;
    option_receipt(&mut receipt, options, &options_run);
    Ok(ApiRun {
        receipt,
        result: SequentialApiResult {
            run,
            report,
            partial,
            segments,
        },
    })
}
