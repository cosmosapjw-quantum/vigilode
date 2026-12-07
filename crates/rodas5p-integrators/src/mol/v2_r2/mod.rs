//! Opt-in fourth-order (`r = 2`) SBP Cartesian, reaction-diffusion, and conservative
//! finite-volume sphere method-of-lines operators (`OPT_IN_R2_SBP_FV4`).
//!
//! Nothing in this module is selected by default: all legacy second-order operators in
//! [`super`] and default solver routes remain completely unchanged.
//!
//! # Contents
//!
//! * [`CartesianLaplacian4Sbp`]: 1D, 2D, and 3D fourth-order diagonal-norm SBP Laplacian
//!   (`Periodic`, `NeumannZero`, and `DirichletZero` with boundary weights
//!   `[25/24, 23/24, 1, ..., 1, 23/24, 25/24] * h` for `N >= 4`).
//! * [`GrayScott4Sbp`], [`Brusselator4Sbp`], [`AllenCahn4Sbp`], [`SineGordon4Sbp`]:
//!   fourth-order reaction-diffusion counterparts built on the same SBP diffusion kernel.
//! * [`SphereLaplacian4Fv`]: conservative fourth-order interior finite-volume Laplace-Beltrami
//!   operator on [`super::SphereGrid`] with provable pair-conductance negative semidefiniteness.
//! * [`certify_weighted_self_adjoint_nsd`], [`certify_separable_axis_nsd`],
//!   [`certify_pair_conductance_nsd`], [`certify_sphere_fv4_nsd`]: exact weighted symmetry
//!   and negative-semidefiniteness certificates (replacing Gershgorin dominance for wide stencils).
//! * [`LinePentadiagonalPreconditioner`] and [`LineLowOrderSpdPreconditioner`]: positive-definite
//!   `r = 2` line preconditioners avoiding indefinite tridiagonal truncation, plus
//!   [`crate::StagePreconditioner`] adapters for [`crate::Rodas5pMfFastWorkspace`].
//! * [`WeightedCgWorkspace`]: zero-allocation `W`-weighted conjugate-gradient / PCG solver.

pub mod cartesian_sbp;
pub mod certify_nsd;
pub mod preconditioners;
pub mod reaction_sbp;
pub mod sphere_fv4;
pub mod weighted_cg;

pub use cartesian_sbp::{
    AxisDiscretizationIdentity, CartesianLaplacian4Sbp, DirichletSmallGridPolicy,
};
pub use certify_nsd::{
    NsdCertificationMethod, StructureNsdCertificate, StructureNsdRefusal,
    certify_pair_conductance_nsd, certify_separable_axis_nsd, certify_sphere_fv4_nsd,
    certify_weighted_self_adjoint_nsd,
};
pub use preconditioners::{
    LineLowOrderSpdPreconditioner, LineLowOrderSpdStagePreconditioner,
    LinePentadiagonalPreconditioner, LinePentadiagonalStagePreconditioner,
};
pub use reaction_sbp::{AllenCahn4Sbp, Brusselator4Sbp, GrayScott4Sbp, SineGordon4Sbp};
pub use sphere_fv4::{SphereLaplacian4Fv, SphereTransitionMetadata};
pub use weighted_cg::{WeightedCgConfig, WeightedCgReport, WeightedCgWorkspace};

/// Execution mode for independent spatial rows within `apply_into` and `jvp_into`.
///
/// Both modes execute identical within-row arithmetic so [`Self::Serial`] and
/// [`Self::RayonParallel`] produce bit-for-bit identical outputs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SpatialExecMode {
    /// Single-threaded execution (default).
    #[default]
    Serial,
    /// Rayon parallel execution across independent lines or rings whenever total cells are
    /// at least `min_cells`.
    RayonParallel {
        /// Minimum total cell count required to engage Rayon parallel dispatch.
        min_cells: usize,
    },
}

impl SpatialExecMode {
    /// Returns `true` when Rayon parallel execution should be used for `total_cells`.
    #[inline]
    pub(crate) fn should_parallelize(self, total_cells: usize) -> bool {
        match self {
            Self::Serial => false,
            Self::RayonParallel { min_cells } => total_cells >= min_cells,
        }
    }
}
