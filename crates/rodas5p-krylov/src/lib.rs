#![forbid(unsafe_code)]

mod accounting;
mod block_gmres;
mod common;
mod gcrodr;
mod gmres;
mod gmres_givens;
mod gmres_into;
mod gmres_into_triggered;
mod gmres_staged;
mod kernels;
mod lgmres;
mod lgmres_into;
pub mod secant_preconditioner;
pub mod shared_basis;
mod small;
mod stage_interval_certificate;
mod workspace;

pub use accounting::ResidualAccounting;
pub use block_gmres::{
    BlockGmresConfig, BlockLinearSolveReport, SeededGmresConfig, solve_block_gmres,
    solve_seeded_gmres,
};
pub use gcrodr::{
    GcrodrConfig, GcrodrCycleTrace, GcrodrReuseCheck, GcrodrReusePolicy, GcrodrSolveOptions,
    GcrodrState, GcrodrTrace, solve_gcrodr, solve_gcrodr_traced, solve_gcrodr_with_options,
    solve_gcrodr_with_policy, solve_gcrodr_with_residual_scale, solve_gcrodr_with_workspace,
    solve_gcrodr_with_workspace_and_options, solve_gcrodr_with_workspace_and_residual_scale,
};
pub use gmres::{
    GmresConfig, GmresPrefixPrediction, GmresPrefixSession, solve_gmres, solve_gmres_incremental,
    solve_gmres_with_accounting, solve_gmres_with_residual_scale, solve_gmres_with_secant,
    solve_gmres_with_workspace, solve_gmres_with_workspace_and_accounting,
    solve_gmres_with_workspace_and_residual_scale,
};
pub use gmres_givens::{
    GmresGivensStatistics, GmresGivensWorkspace, solve_gmres_givens,
    solve_gmres_givens_with_residual_scale, solve_gmres_givens_with_workspace,
    solve_gmres_givens_with_workspace_and_residual_scale,
};
pub use gmres_into::{
    CapacityGrowth, GmresCapacity, GmresColumnMonitor, GmresIntoOptions, GmresIntoReport,
    GmresMonitorDecision, GmresMonitoredProgress, GmresMonitoredReport, solve_gmres_into,
    solve_gmres_into_right_monitored, solve_gmres_into_with_accounting,
    solve_gmres_into_with_options, solve_gmres_into_with_secant,
};
pub use gmres_into_triggered::solve_gmres_into_right_flexible_triggered_monitored;
pub use gmres_staged::{
    ColumnTestedGmresReport, HeuristicGain, PhysicalPreconditioner, STAGED_EXHAUSTION_FLOOR,
    STAGED_GUARD_Q_ABORT, STAGED_STALL_CONTRACTION, STAGED_STALL_FACTOR, StagedAcceptanceReason,
    StagedGmresConfig, StagedGmresFailure, StagedGmresFallback, StagedGmresOutcome,
    StagedGmresReport, StagedGmresWorkspace, StagedGuardAbort, StagedSolveTelemetry,
    TargetAttainment, VerifiedBound, solve_staged_gmres, solve_staged_gmres_observed,
    staged_guard_test,
};
pub use kernels::{
    FastKernelScope, ParallelChunkMutFn, ParallelChunkRefFn, ParallelKernelScope,
    fast_kernels_enabled, linear_combination_into, parallel_kernels_enabled, two_pass_cgs_into,
    two_pass_mgs_into,
};
pub use lgmres::{
    LgmresConfig, LgmresState, solve_lgmres, solve_lgmres_with_residual_scale,
    solve_lgmres_with_workspace, solve_lgmres_with_workspace_and_residual_scale,
};
pub use lgmres_into::{
    LgmresIntoReport, LgmresIntoWorkspace, copy_system_identity, solve_lgmres_into,
};
/// `least_squares` is exported as the bitwise reference of
/// `LeastSquaresWorkspace` (research node `research/spd04_ls_workspace_20261007`).
pub use secant_preconditioner::{
    DEFAULT_SECANT_REGULARIZATION, MAX_SECANT_RANK, SECANT_CAPACITANCE_CONDITION_TOL,
    SECANT_COLUMN_DROP_TOL, SecantPreconditioner,
};
pub use small::{LeastSquaresWorkspace, least_squares};
pub use stage_interval_certificate::{
    ConditionalStageVerdict, Interval as CertifiedInterval, SourceStamp as N03SourceStamp,
    StageIntervalBox, check_arithmetic as check_n03_arithmetic,
};
pub use workspace::{GcrodrWorkspace, GmresLeastSquaresSolver, GmresWorkspace, LgmresWorkspace};
