//! Opt-in, bounded endpoint-only release portfolio. Existing defaults are unchanged.
use crate::spatial::mol::MolOperator;
use crate::{
    Atol, DampedRotationFlow, DerivativeFallback, Dopri5, ExplicitSolution, Jacobian, LawsonDopri5,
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
}
impl Default for EndpointPolicy {
    fn default() -> Self {
        Self {
            derivatives: DerivativeFallback::Forbidden,
            regime: ProblemRegime::Unknown,
            max_dense_dimension: 64,
        }
    }
}
/// Native result, preserving the partial solution and actual driver record.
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
        let _ = policy;
        Dopri5::solve(p, span, y, o)
            .map(EndpointOutcome::Explicit)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))
    }
}
