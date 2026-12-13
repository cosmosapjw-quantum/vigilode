//! Opt-in stage linear-system clients for the protected fast RODAS5P driver.
//!
//! A client implements the `StageLinearSystem` trait of `client_stage.rs` and is passed to
//! `integrate_rodas5p_fast_client_observed_with_atol`. The driver keeps its stages, controller
//! and output; a client owns linearisation, factorisation and the stage solves. Nothing in this
//! module is selected by default.

pub mod assembly;
pub mod banded_tight;
pub mod banded_two_way;
pub mod dense_lu;
pub mod dense_lu_reuse;
pub mod krylov;
pub mod mass_dense;
pub mod sparse_bdf_reuse;
pub mod sparse_lu;
pub mod speculative;
pub mod tensor_sbp4;
pub mod timed;

pub use banded_tight::BandedTightStageLu;
pub use banded_two_way::{BANDED_TWO_WAY_CLIENT_ID, BandedTwoWayStageLu, TwoWayExecution};
pub use dense_lu::{DenseLuMode, DenseLuStageClient};
pub use mass_dense::{
    MASS_DENSE_LU_CLIENT_ID, MassArithmeticDefect, MassArithmeticDefectKind, MassDenseLuClient,
    MassSafetyMode, StageMass,
};
pub use sparse_bdf_reuse::{
    PreparedSparseBdf, SPARSE_BDF_REUSE_ID, SparseBdfConfig, SparseBdfSolution, SparseBdfStats,
};
pub use sparse_lu::{
    SPARSE_LU_CLIENT_ID, SparseLuPath, SparseLuStageClient, SparseSymbolicReport,
    VerifiedCurrentSparseClient, VerifiedCurrentSparseStats,
};
pub use tensor_sbp4::{TENSOR_SBP4_PRECONDITIONER_ID, TensorSbp4Species, TensorSbp4StageClient};
pub use timed::{PhaseTimes, PhaseTimesHandle, TimedStageClient};
