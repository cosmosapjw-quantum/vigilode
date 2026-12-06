//! Opt-in radius-2 (`r = 2`) fourth-order SBP and finite-volume method-of-lines operators,
//! structure-based weighted NSD certification, exact pentadiagonal and guaranteed-SPD low-order
//! line preconditioners, and weighted conjugate gradients.
//!
//! Nothing in this module is selected by default: existing radius-1 operators in [`super`] and
//! every production solver route remain completely unchanged.
//!
//! # Operators
//!
//! * [`CartesianLaplacian4Sbp`]: fourth-order central SBP Laplacian on 1D/2D/3D (anisotropic)
//!   Cartesian grids (`Cand-Cart-R2-Central4-SBP`), using `M1 - M1^2 / 12` on `Periodic` and
//!   `NeumannZero` axes and exact diagonal-norm SBP weights (`25/24`, `23/24`) on `DirichletZero`
//!   axes with `N >= 4` (governed by [`DirichletSmallNPolicy`] for `N < 4`).
//! * [`GrayScott4Sbp`], [`Brusselator4Sbp`], [`AllenCahn4Sbp`], [`SineGordon4Sbp`]: nonlinear
//!   reaction-diffusion and wave operators built on the same radius-2 SBP diffusion operator.
//! * [`SphereLaplacian4Fv`]: fourth-order conservative area-weighted Laplace-Beltrami operator
//!   on [`super::SphereGrid`] (`Cand-Sphere-R2-FV4`).
//!
//! # Certification, Preconditioning, and Solvers
//!
//! * [`certify_weighted_self_adjoint_nsd`]: certifies weighted symmetry `W L = (W L)^T` and
//!   spectral negative semidefiniteness `x^T W L x <= 0` without `O(N^3)` 3D dense eigensolves.
//! * [`LinePentadiagonalPreconditioner`]: exact allocation-free pentadiagonal (and bordered-2
//!   Schur-complement cyclic pentadiagonal) line right preconditioner.
//! * [`LineLowOrderSpdPreconditioner`]: strictly diagonally dominant, mathematically guaranteed
//!   `W`-SPD auxiliary radius-1 conductance line preconditioner for all `shift > 0`.
//! * [`MolLineStagePreconditioner`]: [`crate::StagePreconditioner`] adapter wrapping either line
//!   preconditioner for preconditioned matrix-free RODAS5P stage solves.
//! * [`WeightedCgWorkspace`]: allocation-free `W`-weighted (preconditioned) conjugate gradient
//!   solver for `(shift I - L) x = b`.

mod cartesian_sbp4;
mod certifier_nsd;
mod line_penta;
mod reaction_sbp4;
mod sphere_fv4;
mod weighted_cg;

pub use cartesian_sbp4::CartesianLaplacian4Sbp;
pub use certifier_nsd::{
    NsdCertificateMethod, NsdCertificateRefusal, WeightedNsdCertificate,
    certify_weighted_self_adjoint_nsd,
};
pub use line_penta::{
    LINE_LOW_ORDER_SPD_STAGE_PRECONDITIONER_ID, LINE_PENTA_STAGE_PRECONDITIONER_ID,
    LineLowOrderSpdPreconditioner, LinePentadiagonalPreconditioner, MolLineStagePreconditioner,
};
pub use reaction_sbp4::{AllenCahn4Sbp, Brusselator4Sbp, GrayScott4Sbp, SineGordon4Sbp};
pub use sphere_fv4::SphereLaplacian4Fv;
pub use weighted_cg::{WeightedCgOptions, WeightedCgReport, WeightedCgWorkspace};

use super::SpatialOrder;

/// Execution policy for outer line or latitude-ring sweeps in radius-2 MOL operators.
///
/// Both policies execute identical floating-point operations in the exact same order for every
/// output row, so [`MolExecPolicy::RayonParallel`] produces IEEE-754 bit-identical outputs to
/// [`MolExecPolicy::Serial`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MolExecPolicy {
    /// Execute outer line/ring sweeps sequentially without Rayon overhead (default; strictly
    /// zero heap allocations in evaluation loops).
    #[default]
    Serial,
    /// Parallelize independent outer lines/rings with Rayon using deterministic per-row writes.
    RayonParallel,
}

/// Policy when a [`super::Boundary::DirichletZero`] axis has fewer than four cells (`N < 4`).
///
/// The fourth-order diagonal-norm SBP boundary weights (`25/24`, `23/24`) require two
/// non-overlapping boundary cells at each end (`N >= 4`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DirichletSmallNPolicy {
    /// Refuse any grid containing a `DirichletZero` axis with `N < 4` (default).
    #[default]
    RefuseUnsupported,
    /// Fall back on `DirichletZero` axes with `N < 4` to the uniform-weight polynomial
    /// `rate * (M1 - M1^2 / 12)`, set [`super::OperatorStructure::order`] to
    /// [`SpatialOrder::Second`], and disclose the affected axes in [`CartesianR2MethodIdentity`].
    FallbackUniformWPoly,
}

/// Disclosed spatial method identity of a radius-2 Cartesian operator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CartesianR2MethodIdentity {
    /// Requested spatial discretization identifier.
    pub requested_method: &'static str,
    /// Effective spatial discretization identifier actually constructed.
    pub effective_method: &'static str,
    /// Indices of `DirichletZero` axes with `N < 4` where fallback was applied.
    pub fallback_axes: Vec<usize>,
    /// Consistency order declared by [`super::OperatorStructure::order`].
    pub declared_order: SpatialOrder,
}
