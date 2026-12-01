//! Audit B: link-time reachability probe, every solve-type entry point of the facade crate including the opt-in cargo features (structured, polynomial-events).
//! Function addresses are kept alive with `black_box`; nothing is executed.
use rodas5p_core::CoreError;
use vigilode::spatial::{
    DiffusionGrid, EndpointRequest, SeparablePreconditioner, ShiftedAdjointWorkspace, SpatialAdjointBatchWorkspace,
    SpatialAdjointDriverWorkspace, SpatialAdjointWorkspace, SpatialCompactReplayWorkspace,
    SpatialLocalReplayWorkspace, SpatialPrimalReplayWorkspace, adaptive_endpoint, adaptive_stage, solve_spatial_adjoint_shifted,
};
use vigilode::*;
#[inline(never)]
fn keep(p: *const ()) {
    std::hint::black_box(p);
}
fn main() {
    // default entry points
    keep(Rodas5p::solve as *const ());
    keep(Dopri5::solve as *const ());
    let unified: fn(&Problem, (f64, f64), &[f64], &Options) = |p, s, y, o| {
        let _ = std::hint::black_box(VigilODE::solve(p, s, y, o));
    };
    keep(unified as *const ());
    // unified front end, opt-in calls
    keep(VigilODE::solve_matrix_free as *const ());
    keep(VigilODE::solve_matrix_free_preconditioned as *const ());
    keep(VigilODE::solve_stages as *const ());
    keep(VigilODE::solve_sparse as *const ());
    keep(VigilODE::solve_sparse_coloured as *const ());
    keep(VigilODE::solve_banded as *const ());
    keep(VigilODE::solve_separable as *const ());
    keep(VigilODE::solve_method as *const ());
    keep(VigilODE::solve_modal as *const ());
    let ws: fn(&Problem, (f64, f64), &[f64], &Options, &mut VigilodeWorkspace) = |p, s, y, o, w| {
        let _ = std::hint::black_box(VigilODE::solve_with_workspace(p, s, y, o, w));
    };
    keep(ws as *const ());
    // protected RODAS5P, events, explicit, sessions, Lawson
    keep(Rodas5p::solve_event_transaction as *const ());
    keep(Dopri5::solve_observed as *const ());
    keep(Dopri5::solve_dense_observed as *const ());
    keep(Dopri5::solve_observed_with_norm as *const ());
    keep(Dopri5::solve_dense_observed_with_norm as *const ());
    keep(Dopri5::solve_dense_observed_with_kernel as *const ());
    let session: fn(&Problem, (f64, f64), &[f64], &Options, &[f64], SessionEpochs) = |p, s, y, o, t, e| {
        let _ = std::hint::black_box(Dopri5::with_session(p, s, y, o, t, e, |q| q.advance_to(1.0, 10, e).is_ok()));
    };
    keep(session as *const ());
    keep(Dopri5Ensemble::solve as *const ());
    keep(LawsonDopri5::solve as *const ());
    keep(LawsonDopri5::solve_affine_observed as *const ());
    // switching, production, automatic, registry, peer
    keep(SwitchingSolver::solve as *const ());
    keep(ProductionSolver::solve as *const ());
    keep(ProductionSolver::solve_checked as *const ());
    keep(GeneralOde::solve as *const ());
    keep(AutomaticOde::solve as *const ());
    keep(AutomaticOde::solve_adaptive as *const ());
    keep(MethodRegistry::catalog as *const ());
    keep(MethodRegistry::route as *const ());
    keep(MethodRegistry::solve as *const ());
    keep(PeerOde::solve as *const ());
    // release endpoints, MOL, low-rank source
    keep(vigilode::release_endpoint::ReleaseEndpoint::solve as *const ());
    keep(vigilode::release_endpoint::ReleaseEndpoint::solve_lawson as *const ());
    keep(vigilode::release_endpoint::ReleaseEndpoint::solve_autonomous_narrow_mol as *const ());
    keep(vigilode::release_endpoint::ReleaseEndpoint::solve_mol as *const ());
    keep(vigilode::low_rank_endpoint::LowRankLinearSource::solve as *const ());
    // spatial: patterns, colouring, separable preconditioner, adjoint, replay, portfolio
    keep(DiffusionGrid::sparsity_pattern as *const ());
    keep(DiffusionGrid::sphere_sparse_coloring as *const ());
    keep(DiffusionGrid::separable_stages as *const ());
    let box_pre: fn() = || {
        let _ = std::hint::black_box(SeparablePreconditioner::dirichlet_box::<2>);
    };
    keep(box_pre as *const ());
    keep(adaptive_stage as *const ());
    let endpoint: fn(&mut rodas5p_integrators::retro_portfolio::Portfolio, EndpointRequest<'_>) = |p, r| {
        let _ = std::hint::black_box(adaptive_endpoint(p, r, |_s| Ok::<f64, CoreError>(0.0)));
    };
    keep(endpoint as *const ());
    keep(solve_spatial_adjoint_shifted as *const ());
    keep(ShiftedAdjointWorkspace::solve_into as *const ());
    keep(SpatialAdjointDriverWorkspace::solve as *const ());
    keep(SpatialAdjointWorkspace::certify_into as *const ());
    keep(SpatialAdjointBatchWorkspace::certify_batch_into as *const ());
    keep(SpatialPrimalReplayWorkspace::solve_budgeted_into as *const ());
    keep(SpatialPrimalReplayWorkspace::solve_cached_budgeted_into as *const ());
    keep(SpatialLocalReplayWorkspace::solve_into as *const ());
    keep(SpatialCompactReplayWorkspace::solve_into as *const ());
    keep(Solution::certified_affine_event_windows as *const ());
    // feature-gated entry points
    keep(Rodas5p::solve_polynomial_event as *const ());
    keep(VigilODE::solve_cubic_decay as *const ());
    keep(VigilODE::solve_coupled_cubic as *const ());
    keep(VigilODE::solve_graph_cubic as *const ());
    use vigilode::dae_evolution as d;
    keep(d::evolve as *const ());
    keep(d::evolve_epoch as *const ());
    keep(d::evolve_to_threshold as *const ());
    keep(d::evolve_to_guard as *const ());
    keep(d::evolve_to_guard_pending as *const ());
    keep(d::evolve_to_first_guard as *const ());
    keep(d::evolve_hybrid_chain as *const ());
    keep(d::evolve_robertson as *const ());
    keep(d::evolve_robertson_to_first_guard as *const ());
    keep(d::evolve_robertson_clock_reset as *const ());
    keep(d::evolve_robertson_async_reset as *const ());
    keep(d::evolve_conserved_chain as *const ());
    keep(d::evolve_robertson_phase_cycle as *const ());
    keep(d::evolve_robertson_phase_atlas as *const ());
    keep(d::evolve_epoch_retained_audited as *const ());
    keep(d::evolve_epoch_slab_replay_audited as *const ());
    keep(d::evolve_epoch_goal_budget as *const ());
}
