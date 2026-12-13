//! A client-owned stage linear solver for the fast RODAS5P driver (library
//! step L2): a client, for example a structured block solver, replaces the
//! Jacobian build, the factorization of `W` and the stage solves of
//! [`crate::integrate_rodas5p_fast_client_observed_with_atol`], while the
//! driver keeps its stages, controller, counters and output rules.
//! [`crate::BandedStageLu`] is the reference client: it reproduces the
//! banded driver bit for bit.

use rodas5p_core::{CoreResult, WorkCounters};

use crate::OdeProblem;

/// The stage linear algebra of the fast driver, owned by a client.
///
/// Per attempt the driver calls [`Self::linearize`] once when the state is
/// fresh (the first attempt from an accepted state, or the retry after an
/// attempt that failed with an error; the retry after a local-error
/// rejection reuses the linearization), then [`Self::factor`] once, then
/// [`Self::solve_in_place`] once per stage. None of the three should
/// allocate: they run inside the step loop.
///
/// The explicitly controlled client-dense entry
/// [`crate::integrate_rodas5p_fast_client_dense_observed_with_interior`]
/// additionally calls [`Self::solve_in_place`] for the interior estimate
/// after an embedded-accepted attempt. Clients passed to that opt-in entry
/// must support the additional arbitrary right-hand side with current factors.
/// Existing endpoint and Off dense entries retain their stage-only call contract.
///
/// Counters: the driver charges `jacobian_builds` before each
/// [`Self::linearize`] and `linear_solves` before each
/// [`Self::solve_in_place`]; the client charges its own work
/// (`direct_factorizations`, `direct_solve_calls`, `linear_iterations`,
/// `preconditioner_apps`, ... as appropriate). The driver never resets the
/// counters, so the work of a failed call stays charged.
///
/// Errors: [`rodas5p_core::CoreError::LinearSolve`],
/// [`rodas5p_core::CoreError::NonlinearSolve`] and
/// [`rodas5p_core::CoreError::NonFinite`] reject the attempt (the driver
/// books the failure kind, linearizes the accepted state again and retries
/// with the controller's smaller step); every other kind is fatal and ends
/// the run with that error. A solution with a NaN or infinite entry is a
/// `LinearSolve` rejection as well: the driver checks every solve.
pub trait StageLinearSystem: Send {
    /// The order of `W`; the driver requires the problem's dimension.
    fn dimension(&self) -> usize;

    /// Linearize at `(t, y)` on a fresh state (the driver charges
    /// `jacobian_builds` before the call).
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()>;

    /// Optional per-attempt context, even on a retry reusing a Jacobian.
    /// The original represented clock, state and proposed step are supplied.
    /// Default clients do nothing; this is not a new RHS or Jacobian call.
    fn begin_attempt(&mut self, _t: f64, _y: &[f64], _h: f64) -> CoreResult<()> {
        Ok(())
    }

    /// Factor or prepare `W = I/(h gamma) - J` for
    /// `inv_h_gamma = 1/(h gamma)` (the driver's unscaled convention),
    /// charging its own factorization counters.
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()>;

    /// Solve `W x = b` in place (`b` has [`Self::dimension`] entries). The
    /// driver charges `linear_solves`; the client charges
    /// `direct_solve_calls`, `linear_iterations` or `preconditioner_apps`
    /// as appropriate.
    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()>;

    /// The constant mass matrix `M` of a client whose stage operator is
    /// `W = M/(h gamma) - J` (referee loop 2026-12-07, node RL-C2). The
    /// driver reads it once, when the client workspace is built, and then
    /// forms the mass-form stage right-hand side
    /// `f(Y_i) + M sum_j (c_ij / h) u_j + h gamma_i f_t` and the mass-form
    /// interior defect `(h/2) (M P'(t_m) - f(P(t_m)))`. The default `None`
    /// is the identity mass: the driver's arithmetic is unchanged bit for
    /// bit. A client that returns a mass must factor `M/(h gamma) - J` in
    /// [`Self::factor`]; the problem it runs on keeps no mass of its own.
    fn stage_mass(&self) -> Option<crate::stage_clients::StageMass<'_>> {
        None
    }

    /// Optional per-attempt WRMS scale context `(atol, atol_vector, rtol, y)`
    /// provided by a mass-form driver before factorization and stage solves.
    /// Default clients ignore this.
    fn configure_step_scales(&mut self, _atol: f64, _atol_vector: &[f64], _rtol: f64, _y: &[f64]) {}

    /// Optional multiplier applied to the component WRMS error scale during an
    /// auxiliary solve (e.g. `|h * gamma|` during W-filtered interior error
    /// estimation; `1.0` for standard stage solves). Default clients ignore this.
    fn set_auxiliary_rhs_scale(&mut self, _scale: f64) {}

    /// Optional per-row additive magnitude bound (scaled by `0.25` to prevent
    /// intermediate overflow) observed during stage or auxiliary RHS assembly
    /// immediately before [`Self::solve_in_place`]. Default clients ignore this.
    fn observe_stage_rhs_assembly(&mut self, _rhs_abs_bound_quarter: &[f64]) {}
}
