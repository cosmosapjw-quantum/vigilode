//! Opt-in, bounded endpoint-only release portfolio. Existing defaults are unchanged.
use crate::spatial::mol::MolOperator;
use crate::{
    DampedRotationFlow, DerivativeFallback, Dopri5, ExplicitSolution, Jacobian, LawsonDopri5,
    LawsonSolution, MfStageSolvePolicy, Options, Problem, ProblemRegime, Rodas5p, Solution,
    SolveError, SwitchingConfig, SwitchingSolution, SwitchingSolver, VigilODE,
};
use std::sync::Arc;
/// Explicit route policy; no derivative authorization is implied by a supplied provider.
#[derive(Clone, Copy, Debug)]
pub struct EndpointPolicy {
    /// User authorization for derivative work.
    pub derivatives: DerivativeFallback,
    /// User-declared regime; unknown does not mean stiff.
    pub regime: ProblemRegime,
    /// Dense dimension resource cap.
    pub max_dense_dimension: usize,
    /// Explicit declaration that repeated callbacks are fixed and effect-free.
    pub replay_safe_callbacks: bool,
}
impl Default for EndpointPolicy {
    fn default() -> Self {
        Self {
            derivatives: DerivativeFallback::Forbidden,
            regime: ProblemRegime::Unknown,
            max_dense_dimension: 64,
            replay_safe_callbacks: false,
        }
    }
}
/// Native result, preserving the partial solution and actual driver record.
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "Preserve the public inline outcome variants without adding boxing allocations"
)]
pub enum EndpointOutcome {
    /// Pure RHS explicit.
    Explicit(ExplicitSolution),
    /// Original protected or opt-in matrix-free RODAS5P.
    Implicit(Solution),
    /// Existing bidirectional adaptive switching.
    Adaptive(SwitchingSolution),
    /// Declared block flow plus residual.
    Lawson(LawsonSolution),
}
// Endpoint span validation is shared by the opt-in release frontends.
// Finite endpoints alone do not imply a representable interval length.
pub(crate) fn valid_span(span: (f64, f64)) -> bool {
    span.0.is_finite() && span.1.is_finite() && span.1 >= span.0 && (span.1 - span.0).is_finite()
}

/// The driver that [`ReleaseEndpoint::solve`] runs for a request, decided by the declared
/// facts of the problem and the options and by the policy alone.
#[derive(Clone, Debug)]
pub(crate) enum EndpointBranch {
    /// `Dopri5::solve`.
    Explicit,
    /// `VigilODE::solve_matrix_free` with the column-tested policy.
    MatrixFree,
    /// `Rodas5p::solve`.
    Protected,
    /// `SwitchingSolver::solve` with this configuration.
    Switching(Box<SwitchingConfig>),
}

/// Why [`endpoint_branch`] refuses a request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum EndpointRefusal {
    /// A refusal of the endpoint policy, with the message of `SolveError::InvalidInput`.
    Policy(&'static str),
    /// The refusal of `Rodas5p::capabilities`.
    Implicit(crate::Unsupported),
}

impl From<EndpointRefusal> for SolveError {
    fn from(refusal: EndpointRefusal) -> Self {
        match refusal {
            EndpointRefusal::Policy(message) => SolveError::InvalidInput(message.into()),
            EndpointRefusal::Implicit(unsupported) => SolveError::Unsupported(unsupported),
        }
    }
}

/// The branch of [`ReleaseEndpoint::solve`] after its span and input validation. It reads
/// declared facts only and never enters user code; the method registry uses it to plan the
/// `release-endpoint` route.
pub(crate) fn endpoint_branch(
    p: &Problem,
    o: &Options,
    policy: &EndpointPolicy,
) -> Result<EndpointBranch, EndpointRefusal> {
    let bad = EndpointRefusal::Policy;
    if policy.max_dense_dimension == 0 {
        return Err(bad("positive dense cap required"));
    }
    if policy.regime == ProblemRegime::Nonstiff
        || policy.derivatives == DerivativeFallback::Forbidden
    {
        if policy.regime == ProblemRegime::Stiff {
            return Err(bad("stiff route requires derivative authorization"));
        }
        return Ok(EndpointBranch::Explicit);
    }
    let n = p.dimension();
    // Only explicit permission to finite-difference and small n.
    if matches!(p.jacobian_provider(), Jacobian::FiniteDifference)
        && !(policy.derivatives == DerivativeFallback::AllowFiniteDifference
            && n <= 8
            && n <= policy.max_dense_dimension)
    {
        if policy.regime == ProblemRegime::Stiff {
            return Err(bad("no admitted derivative provider"));
        }
        return Ok(EndpointBranch::Explicit);
    }
    if !p.is_autonomous()
        && p.time_derivative_fn().is_none()
        && policy.derivatives != DerivativeFallback::AllowFiniteDifference
    {
        return Err(bad(
            "implicit route requires autonomy or supplied time derivative",
        ));
    }
    let caps = Rodas5p::capabilities(p, o).map_err(EndpointRefusal::Implicit)?;
    if (matches!(caps.route, crate::FacadeRoute::DenseFast)
        || matches!(p.jacobian_provider(), Jacobian::Dense(_)))
        && n > policy.max_dense_dimension
    {
        return Err(bad("dense cap exceeded"));
    }
    // Compressed JVP with band is the native existing coloring path. No inferred sparsity.
    if matches!(caps.route, crate::FacadeRoute::MatrixFree) {
        return Ok(EndpointBranch::MatrixFree);
    }
    if policy.regime == ProblemRegime::Stiff
        || n <= 8
        || !policy.replay_safe_callbacks
        || matches!(p.jacobian_provider(), Jacobian::SparseJvp { .. })
    {
        return Ok(EndpointBranch::Protected);
    }
    Ok(EndpointBranch::Switching(Box::new(SwitchingConfig {
        max_dense_dimension: policy.max_dense_dimension,
        ..SwitchingConfig::route_registry(policy.derivatives)
    })))
}

/// Release endpoint candidate, separate from the ordinary facade.
pub struct ReleaseEndpoint;
impl ReleaseEndpoint {
    /// Solve a forward endpoint problem using explicit derivative permissions.
    pub fn solve(
        p: &Problem,
        span: (f64, f64),
        y: &[f64],
        o: &Options,
        policy: EndpointPolicy,
    ) -> Result<EndpointOutcome, SolveError> {
        if !valid_span(span) {
            return Err(SolveError::InvalidInput(
                "finite representable forward span required".into(),
            ));
        }
        crate::explicit::validate(p, span, y, o)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        match endpoint_branch(p, o, &policy)? {
            EndpointBranch::Explicit => Dopri5::solve(p, span, y, o)
                .map(EndpointOutcome::Explicit)
                .map_err(|e| SolveError::Driver(e.to_string())),
            EndpointBranch::MatrixFree => {
                VigilODE::solve_matrix_free(p, span, y, o, MfStageSolvePolicy::ColumnTested)
                    .map(EndpointOutcome::Implicit)
            }
            EndpointBranch::Protected => {
                Rodas5p::solve(p, span, y, o).map(EndpointOutcome::Implicit)
            }
            EndpointBranch::Switching(config) => SwitchingSolver::solve(p, span, y, o, &config)
                .map(EndpointOutcome::Adaptive)
                .map_err(|e| SolveError::InvalidInput(e.to_string())),
        }
    }

    /// Source-declared damped-rotation split; residual is N, never the full RHS.
    /// This route never uses a derivative provider or infers a carrier.
    pub fn solve_lawson(
        flow: &DampedRotationFlow,
        residual: &Problem,
        span: (f64, f64),
        y: &[f64],
        o: &Options,
    ) -> Result<EndpointOutcome, crate::ExplicitSolveError> {
        if !valid_span(span) {
            return Err(crate::ExplicitSolveError::InvalidInput(
                "finite representable forward span required".into(),
            ));
        }
        LawsonDopri5::solve(flow, residual, span, y, o).map(EndpointOutcome::Lawson)
    }

    /// Source-owned autonomous scalar narrow-band MOL. The caller supplies the actual
    /// source, not an independently declared approximation to an opaque problem.
    /// Uses analytic coefficient evaluation, not finite differences or JVP.
    pub fn solve_autonomous_narrow_mol(
        source: Arc<dyn MolOperator>,
        span: (f64, f64),
        y: &[f64],
        o: &Options,
    ) -> Result<EndpointOutcome, SolveError> {
        if !valid_span(span) {
            return Err(SolveError::InvalidInput(
                "finite representable forward span required".into(),
            ));
        }
        let n = source.dimension();
        let (l, u) = source.structure().bandwidth();
        if n < 2 || source.structure().species() != 1 || l > 1 || u > 1 || o.dense_output {
            return Err(SolveError::InvalidInput(
                "scalar narrow-band endpoint source required".into(),
            ));
        }
        let rhs = source.clone();
        let values = std::sync::Mutex::new(vec![0.; source.structure().pattern().nnz()]);
        fn cb(e: rodas5p_core::CoreError) -> crate::CallbackError {
            match e {
                rodas5p_core::CoreError::NonFinite(s) => crate::CallbackError::Recoverable(s),
                _ => crate::CallbackError::Fatal(e.to_string()),
            }
        }
        let p = Problem::new(n, move |t, y, out| rhs.apply_into(t, y, out).map_err(cb))
            .jacobian(Jacobian::banded(l, u, move |t, y, out| {
                let mut vals = values
                    .lock()
                    .map_err(|_| crate::CallbackError::Fatal("band scratch poisoned".into()))?;
                source.jacobian_values_into(t, y, &mut vals).map_err(cb)?;
                let pattern = source.structure().pattern();
                let width = l + u + 1;
                if out.len() != n * width {
                    return Err(crate::CallbackError::Fatal("band buffer shape".into()));
                }
                out.fill(0.);
                for j in 0..n {
                    for k in pattern.col_ptr()[j]..pattern.col_ptr()[j + 1] {
                        let i = pattern.row_idx()[k];
                        let slot = j as isize + l as isize - i as isize;
                        if slot < 0 || slot as usize >= width {
                            return Err(crate::CallbackError::Fatal(
                                "outside declared band".into(),
                            ));
                        }
                        out[i * width + slot as usize] += vals[k];
                    }
                }
                Ok(())
            }))
            .autonomous();
        Rodas5p::solve(&p, span, y, o).map(EndpointOutcome::Implicit)
    }
}
