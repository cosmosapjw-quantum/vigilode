//! Fourth-order (`r = 2`) SBP reaction-diffusion operators on Cartesian grids:
//! [`GrayScott4Sbp`], [`Brusselator4Sbp`], [`AllenCahn4Sbp`], and [`SineGordon4Sbp`].
//!
//! Species are interleaved (`index = s + S * cell`) and share the exact fourth-order
//! diagonal-norm SBP diffusion kernel and tensor-product quadrature weights of
//! [`super::CartesianLaplacian4Sbp`].

use rayon::prelude::*;
use rodas5p_core::CoreResult;

use super::SpatialExecMode;
use super::cartesian_sbp::{
    Axis1dR2, AxisDiscretizationIdentity, DirichletSmallGridPolicy, SpeciesSlotSpec,
    apply_species_into, build_axes_for_grid, laplacian_r2_row, set_r2_neighbour_slots,
    tensor_weights,
};
use crate::mol::{
    CartesianGrid, Declarations, MolOperator, OperatorStructure, SpatialOrder, StructureBuilder,
    check_len, invalid,
};

const CHUNK_POINTWISE: usize = 512;

fn finite_parameters(values: &[f64], what: &str) -> CoreResult<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(invalid(&format!("{what} parameters must be finite")))
    }
}

fn build_isotropic_axes(
    grid: &CartesianGrid,
    diffusivity: f64,
    policy: DirichletSmallGridPolicy,
) -> CoreResult<Vec<Axis1dR2>> {
    let d = [diffusivity; 3];
    build_axes_for_grid(grid, &d[..grid.dims()], policy)
}

fn declared_order(axes: &[Axis1dR2]) -> SpatialOrder {
    if axes.iter().any(Axis1dR2::is_fallback) {
        SpatialOrder::Second
    } else {
        SpatialOrder::Fourth
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kinetics {
    GrayScott { feed: f64, kill: f64 },
    Brusselator { a: f64, b: f64 },
}

impl Kinetics {
    #[inline]
    fn reaction(&self, u: f64, v: f64) -> (f64, f64) {
        match *self {
            Self::GrayScott { feed, kill } => {
                let uv2 = u * v * v;
                (-uv2 + feed * (1.0 - u), uv2 - (feed + kill) * v)
            }
            Self::Brusselator { a, b } => {
                let u2v = u * u * v;
                (a + u2v - (b + 1.0) * u, b * u - u2v)
            }
        }
    }

    /// `(d R_u / du, d R_u / dv, d R_v / du, d R_v / dv)`.
    #[inline]
    fn jacobian(&self, u: f64, v: f64) -> (f64, f64, f64, f64) {
        match *self {
            Self::GrayScott { feed, kill } => {
                let (v2, uv2) = (v * v, 2.0 * u * v);
                (-v2 - feed, -uv2, v2, uv2 - (feed + kill))
            }
            Self::Brusselator { b, .. } => {
                let (uv2, u2) = (2.0 * u * v, u * u);
                (uv2 - (b + 1.0), u2, b - uv2, -u2)
            }
        }
    }
}

#[derive(Clone, Debug)]
struct TwoSpecies4Sbp {
    name: String,
    grid: CartesianGrid,
    diffusivity: [f64; 2],
    axes: [Vec<Axis1dR2>; 2],
    identities: Vec<AxisDiscretizationIdentity>,
    dirichlet_policy: DirichletSmallGridPolicy,
    exec_mode: SpatialExecMode,
    kinetics: Kinetics,
    structure: OperatorStructure,
}

impl TwoSpecies4Sbp {
    fn new(
        label: &str,
        grid: CartesianGrid,
        diffusivity: [f64; 2],
        kinetics: Kinetics,
        policy: DirichletSmallGridPolicy,
        exec_mode: SpatialExecMode,
    ) -> CoreResult<Self> {
        let axes_u = build_isotropic_axes(&grid, diffusivity[0], policy)?;
        let axes_v = build_isotropic_axes(&grid, diffusivity[1], policy)?;
        let identities: Vec<AxisDiscretizationIdentity> =
            axes_u.iter().map(|ax| ax.identity).collect();
        let dims = grid.dims();
        let n = 2 * grid.count();
        let cross_slot = 1 + 4 * dims;
        let mut builder = StructureBuilder::new(n, 2 + 4 * dims)?;
        let axes = [axes_u, axes_v];
        grid.for_each_cell(|cell, coords| {
            for (s, species_axes) in axes.iter().enumerate() {
                let row = s + 2 * cell;
                let spec = SpeciesSlotSpec {
                    first_slot: 1,
                    species: 2,
                    field: s,
                };
                set_r2_neighbour_slots(&grid, species_axes, &mut builder, row, spec, cell, coords);
                builder.set(row, cross_slot, (1 - s) + 2 * cell);
            }
        });
        let weights = tensor_weights(&grid, &axes[0], 2)?;
        let order = declared_order(&axes[0]);
        let structure = builder.finish(Declarations {
            species: 2,
            weights,
            stencil_radius: 2,
            linear: false,
            conservative: false,
            order,
            lines: grid.lines(2),
        })?;
        Ok(Self {
            name: format!("mol-v2-r2-{label}-{}", grid.name()),
            grid,
            diffusivity,
            axes,
            identities,
            dirichlet_policy: policy,
            exec_mode,
            kinetics,
            structure,
        })
    }

    fn apply_into(&self, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.structure.dimension();
        check_len(n, u.len(), "reaction-diffusion 4Sbp state")?;
        check_len(n, out.len(), "reaction-diffusion 4Sbp output")?;
        apply_species_into(&self.axes[0], self.exec_mode, u, out, 2, 0, 0);
        apply_species_into(&self.axes[1], self.exec_mode, u, out, 2, 1, 1);

        let kinetics = self.kinetics;
        if self.exec_mode.should_parallelize(self.grid.count()) {
            out.par_chunks_mut(2 * CHUNK_POINTWISE)
                .zip(u.par_chunks(2 * CHUNK_POINTWISE))
                .for_each(|(out_chunk, u_chunk)| {
                    for (o_pair, u_pair) in
                        out_chunk.chunks_exact_mut(2).zip(u_chunk.chunks_exact(2))
                    {
                        let (ra, rb) = kinetics.reaction(u_pair[0], u_pair[1]);
                        o_pair[0] += ra;
                        o_pair[1] += rb;
                    }
                });
        } else {
            for (o_pair, u_pair) in out.chunks_exact_mut(2).zip(u.chunks_exact(2)) {
                let (ra, rb) = kinetics.reaction(u_pair[0], u_pair[1]);
                o_pair[0] += ra;
                o_pair[1] += rb;
            }
        }
        Ok(())
    }

    fn jvp_into(&self, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.structure.dimension();
        check_len(n, u.len(), "reaction-diffusion 4Sbp JVP state")?;
        check_len(n, v.len(), "reaction-diffusion 4Sbp JVP direction")?;
        check_len(n, out.len(), "reaction-diffusion 4Sbp JVP output")?;
        apply_species_into(&self.axes[0], self.exec_mode, v, out, 2, 0, 0);
        apply_species_into(&self.axes[1], self.exec_mode, v, out, 2, 1, 1);

        let kinetics = self.kinetics;
        if self.exec_mode.should_parallelize(self.grid.count()) {
            out.par_chunks_mut(2 * CHUNK_POINTWISE)
                .zip(u.par_chunks(2 * CHUNK_POINTWISE))
                .zip(v.par_chunks(2 * CHUNK_POINTWISE))
                .for_each(|((out_chunk, u_chunk), v_chunk)| {
                    for ((o_pair, u_pair), v_pair) in out_chunk
                        .chunks_exact_mut(2)
                        .zip(u_chunk.chunks_exact(2))
                        .zip(v_chunk.chunks_exact(2))
                    {
                        let (j00, j01, j10, j11) = kinetics.jacobian(u_pair[0], u_pair[1]);
                        o_pair[0] += j00 * v_pair[0] + j01 * v_pair[1];
                        o_pair[1] += j10 * v_pair[0] + j11 * v_pair[1];
                    }
                });
        } else {
            for ((o_pair, u_pair), v_pair) in out
                .chunks_exact_mut(2)
                .zip(u.chunks_exact(2))
                .zip(v.chunks_exact(2))
            {
                let (j00, j01, j10, j11) = kinetics.jacobian(u_pair[0], u_pair[1]);
                o_pair[0] += j00 * v_pair[0] + j01 * v_pair[1];
                o_pair[1] += j10 * v_pair[0] + j11 * v_pair[1];
            }
        }
        Ok(())
    }

    fn jacobian_values_into(&self, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(
            self.structure.dimension(),
            u.len(),
            "reaction-diffusion 4Sbp Jacobian state",
        )?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "reaction-diffusion 4Sbp Jacobian values",
        )?;
        values.fill(0.0);
        let dims = self.grid.dims();
        let width = 2 + 4 * dims;
        self.grid.for_each_cell(|cell, coords| {
            let (j00, j01, j10, j11) = self.kinetics.jacobian(u[2 * cell], u[2 * cell + 1]);
            let reaction = [(j00, j01), (j11, j10)];
            for (s, &(own, other)) in reaction.iter().enumerate() {
                let (centre, off) = laplacian_r2_row(&self.axes[s], coords);
                let mut row = [0.0; 14];
                row[0] = centre + own;
                row[1..1 + 4 * dims].copy_from_slice(&off[..4 * dims]);
                row[1 + 4 * dims] = other;
                self.structure.scatter(values, s + 2 * cell, &row[..width]);
            }
        });
        Ok(())
    }
}

macro_rules! delegate_two_species_4sbp {
    ($ty:ident) => {
        impl MolOperator for $ty {
            fn name(&self) -> &str {
                &self.0.name
            }

            fn structure(&self) -> &OperatorStructure {
                &self.0.structure
            }

            fn apply_into(&self, _t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
                self.0.apply_into(u, out)
            }

            fn jvp_into(&self, _t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
                self.0.jvp_into(u, v, out)
            }

            fn jacobian_values_into(
                &self,
                _t: f64,
                u: &[f64],
                values: &mut [f64],
            ) -> CoreResult<()> {
                self.0.jacobian_values_into(u, values)
            }
        }

        impl $ty {
            /// Returns a copy configured with `exec_mode`.
            pub fn with_exec_mode(mut self, exec_mode: SpatialExecMode) -> Self {
                self.0.exec_mode = exec_mode;
                self
            }

            /// Active execution mode (`Serial` or `RayonParallel`).
            pub fn exec_mode(&self) -> SpatialExecMode {
                self.0.exec_mode
            }

            /// The underlying Cartesian grid.
            pub fn grid(&self) -> &CartesianGrid {
                &self.0.grid
            }

            /// Discretization identity of each Cartesian axis.
            pub fn axis_identities(&self) -> &[AxisDiscretizationIdentity] {
                &self.0.identities
            }

            /// Configured Dirichlet small-grid policy.
            pub fn dirichlet_policy(&self) -> DirichletSmallGridPolicy {
                self.0.dirichlet_policy
            }

            /// Returns `true` if any Dirichlet axis fell back to the `N < 4` polynomial closure.
            pub fn used_small_grid_fallback(&self) -> bool {
                self.0
                    .identities
                    .iter()
                    .any(|&id| id == AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4)
            }

            /// Species diffusivities `[D_u, D_v]`.
            pub fn diffusivities(&self) -> [f64; 2] {
                self.0.diffusivity
            }
        }
    };
}

/// Fourth-order (`r = 2`) SBP Gray-Scott system:
/// `u_t = D_u L_4 u - u v^2 + F (1 - u)`, `v_t = D_v L_4 v + u v^2 - (F + k) v`,
/// species interleaved `(u, v)`. Nonlinear, non-conservative.
#[derive(Clone, Debug)]
pub struct GrayScott4Sbp(TwoSpecies4Sbp);

impl GrayScott4Sbp {
    /// Builds Gray-Scott with default [`DirichletSmallGridPolicy::RefuseUnsupported`] and
    /// [`SpatialExecMode::Serial`].
    pub fn new(grid: CartesianGrid, du: f64, dv: f64, feed: f64, kill: f64) -> CoreResult<Self> {
        Self::new_with_policy(
            grid,
            du,
            dv,
            feed,
            kill,
            DirichletSmallGridPolicy::RefuseUnsupported,
            SpatialExecMode::Serial,
        )
    }

    /// Builds Gray-Scott with explicit Dirichlet small-grid policy and execution mode.
    pub fn new_with_policy(
        grid: CartesianGrid,
        du: f64,
        dv: f64,
        feed: f64,
        kill: f64,
        policy: DirichletSmallGridPolicy,
        exec_mode: SpatialExecMode,
    ) -> CoreResult<Self> {
        finite_parameters(&[feed, kill], "Gray-Scott 4Sbp")?;
        Ok(Self(TwoSpecies4Sbp::new(
            "gray-scott",
            grid,
            [du, dv],
            Kinetics::GrayScott { feed, kill },
            policy,
            exec_mode,
        )?))
    }
}

delegate_two_species_4sbp!(GrayScott4Sbp);

/// Fourth-order (`r = 2`) SBP Brusselator system:
/// `u_t = A + u^2 v - (B + 1) u + D_u L_4 u`, `v_t = B u - u^2 v + D_v L_4 v`,
/// species interleaved `(u, v)`. Nonlinear, non-conservative.
#[derive(Clone, Debug)]
pub struct Brusselator4Sbp(TwoSpecies4Sbp);

impl Brusselator4Sbp {
    /// Builds Brusselator with default [`DirichletSmallGridPolicy::RefuseUnsupported`] and
    /// [`SpatialExecMode::Serial`].
    pub fn new(grid: CartesianGrid, a: f64, b: f64, du: f64, dv: f64) -> CoreResult<Self> {
        Self::new_with_policy(
            grid,
            a,
            b,
            du,
            dv,
            DirichletSmallGridPolicy::RefuseUnsupported,
            SpatialExecMode::Serial,
        )
    }

    /// Builds Brusselator with explicit Dirichlet small-grid policy and execution mode.
    pub fn new_with_policy(
        grid: CartesianGrid,
        a: f64,
        b: f64,
        du: f64,
        dv: f64,
        policy: DirichletSmallGridPolicy,
        exec_mode: SpatialExecMode,
    ) -> CoreResult<Self> {
        finite_parameters(&[a, b], "Brusselator 4Sbp")?;
        Ok(Self(TwoSpecies4Sbp::new(
            "brusselator",
            grid,
            [du, dv],
            Kinetics::Brusselator { a, b },
            policy,
            exec_mode,
        )?))
    }
}

delegate_two_species_4sbp!(Brusselator4Sbp);

/// Fourth-order (`r = 2`) SBP Allen-Cahn equation: `u_t = D L_4 u + u - u^3`.
/// Nonlinear, non-conservative.
#[derive(Clone, Debug)]
pub struct AllenCahn4Sbp {
    name: String,
    grid: CartesianGrid,
    diffusivity: f64,
    axes: Vec<Axis1dR2>,
    identities: Vec<AxisDiscretizationIdentity>,
    dirichlet_policy: DirichletSmallGridPolicy,
    exec_mode: SpatialExecMode,
    structure: OperatorStructure,
}

impl AllenCahn4Sbp {
    /// Builds Allen-Cahn with default [`DirichletSmallGridPolicy::RefuseUnsupported`] and
    /// [`SpatialExecMode::Serial`].
    pub fn new(grid: CartesianGrid, diffusivity: f64) -> CoreResult<Self> {
        Self::new_with_policy(
            grid,
            diffusivity,
            DirichletSmallGridPolicy::RefuseUnsupported,
            SpatialExecMode::Serial,
        )
    }

    /// Builds Allen-Cahn with explicit Dirichlet small-grid policy and execution mode.
    pub fn new_with_policy(
        grid: CartesianGrid,
        diffusivity: f64,
        policy: DirichletSmallGridPolicy,
        exec_mode: SpatialExecMode,
    ) -> CoreResult<Self> {
        let axes = build_isotropic_axes(&grid, diffusivity, policy)?;
        let identities: Vec<AxisDiscretizationIdentity> =
            axes.iter().map(|ax| ax.identity).collect();
        let dims = grid.dims();
        let mut builder = StructureBuilder::new(grid.count(), 1 + 4 * dims)?;
        let spec = SpeciesSlotSpec {
            first_slot: 1,
            species: 1,
            field: 0,
        };
        grid.for_each_cell(|cell, coords| {
            set_r2_neighbour_slots(&grid, &axes, &mut builder, cell, spec, cell, coords);
        });
        let weights = tensor_weights(&grid, &axes, 1)?;
        let order = declared_order(&axes);
        let structure = builder.finish(Declarations {
            species: 1,
            weights,
            stencil_radius: 2,
            linear: false,
            conservative: false,
            order,
            lines: grid.lines(1),
        })?;
        Ok(Self {
            name: format!("mol-v2-r2-allen-cahn-{}", grid.name()),
            grid,
            diffusivity,
            axes,
            identities,
            dirichlet_policy: policy,
            exec_mode,
            structure,
        })
    }

    /// Returns a copy configured with `exec_mode`.
    pub fn with_exec_mode(mut self, exec_mode: SpatialExecMode) -> Self {
        self.exec_mode = exec_mode;
        self
    }

    /// Active execution mode (`Serial` or `RayonParallel`).
    pub fn exec_mode(&self) -> SpatialExecMode {
        self.exec_mode
    }

    /// The underlying Cartesian grid.
    pub fn grid(&self) -> &CartesianGrid {
        &self.grid
    }

    /// Diffusivity `D >= 0`.
    pub fn diffusivity(&self) -> f64 {
        self.diffusivity
    }

    /// Discretization identity of each Cartesian axis.
    pub fn axis_identities(&self) -> &[AxisDiscretizationIdentity] {
        &self.identities
    }

    /// Configured Dirichlet small-grid policy.
    pub fn dirichlet_policy(&self) -> DirichletSmallGridPolicy {
        self.dirichlet_policy
    }

    /// Returns `true` if any Dirichlet axis fell back to the `N < 4` polynomial closure.
    pub fn used_small_grid_fallback(&self) -> bool {
        self.identities
            .contains(&AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4)
    }
}

impl MolOperator for AllenCahn4Sbp {
    fn name(&self) -> &str {
        &self.name
    }

    fn structure(&self) -> &OperatorStructure {
        &self.structure
    }

    fn apply_into(&self, _t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "Allen-Cahn 4Sbp state")?;
        check_len(n, out.len(), "Allen-Cahn 4Sbp output")?;
        apply_species_into(&self.axes, self.exec_mode, u, out, 1, 0, 0);
        if self.exec_mode.should_parallelize(n) {
            out.par_chunks_mut(CHUNK_POINTWISE)
                .zip(u.par_chunks(CHUNK_POINTWISE))
                .for_each(|(o_chunk, u_chunk)| {
                    for (o, &c) in o_chunk.iter_mut().zip(u_chunk) {
                        *o += c - c * c * c;
                    }
                });
        } else {
            for (o, &c) in out.iter_mut().zip(u) {
                *o += c - c * c * c;
            }
        }
        Ok(())
    }

    fn jvp_into(&self, _t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "Allen-Cahn 4Sbp JVP state")?;
        check_len(n, v.len(), "Allen-Cahn 4Sbp JVP direction")?;
        check_len(n, out.len(), "Allen-Cahn 4Sbp JVP output")?;
        apply_species_into(&self.axes, self.exec_mode, v, out, 1, 0, 0);
        if self.exec_mode.should_parallelize(n) {
            out.par_chunks_mut(CHUNK_POINTWISE)
                .zip(u.par_chunks(CHUNK_POINTWISE))
                .zip(v.par_chunks(CHUNK_POINTWISE))
                .for_each(|((o_chunk, u_chunk), v_chunk)| {
                    for ((o, &c), &vc) in o_chunk.iter_mut().zip(u_chunk).zip(v_chunk) {
                        *o += (1.0 - 3.0 * c * c) * vc;
                    }
                });
        } else {
            for ((o, &c), &vc) in out.iter_mut().zip(u).zip(v) {
                *o += (1.0 - 3.0 * c * c) * vc;
            }
        }
        Ok(())
    }

    fn jacobian_values_into(&self, _t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(self.grid.count(), u.len(), "Allen-Cahn 4Sbp Jacobian state")?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "Allen-Cahn 4Sbp Jacobian values",
        )?;
        values.fill(0.0);
        let dims = self.grid.dims();
        let width = 1 + 4 * dims;
        self.grid.for_each_cell(|cell, coords| {
            let c = u[cell];
            let (centre, off) = laplacian_r2_row(&self.axes, coords);
            let mut row = [0.0; 13];
            row[0] = centre + (1.0 - 3.0 * c * c);
            row[1..1 + 4 * dims].copy_from_slice(&off[..4 * dims]);
            self.structure.scatter(values, cell, &row[..width]);
        });
        Ok(())
    }
}

/// Fourth-order (`r = 2`) SBP sine-Gordon system:
/// `phi_t = psi`, `psi_t = c^2 L_4 phi - sin(phi)`, species interleaved `(phi, psi)`.
/// Nonlinear, non-conservative.
#[derive(Clone, Debug)]
pub struct SineGordon4Sbp {
    name: String,
    grid: CartesianGrid,
    wave_speed_squared: f64,
    axes: Vec<Axis1dR2>,
    identities: Vec<AxisDiscretizationIdentity>,
    dirichlet_policy: DirichletSmallGridPolicy,
    exec_mode: SpatialExecMode,
    structure: OperatorStructure,
}

impl SineGordon4Sbp {
    /// Builds sine-Gordon with default [`DirichletSmallGridPolicy::RefuseUnsupported`] and
    /// [`SpatialExecMode::Serial`].
    pub fn new(grid: CartesianGrid, wave_speed_squared: f64) -> CoreResult<Self> {
        Self::new_with_policy(
            grid,
            wave_speed_squared,
            DirichletSmallGridPolicy::RefuseUnsupported,
            SpatialExecMode::Serial,
        )
    }

    /// Builds sine-Gordon with explicit Dirichlet small-grid policy and execution mode.
    pub fn new_with_policy(
        grid: CartesianGrid,
        wave_speed_squared: f64,
        policy: DirichletSmallGridPolicy,
        exec_mode: SpatialExecMode,
    ) -> CoreResult<Self> {
        let axes = build_isotropic_axes(&grid, wave_speed_squared, policy)?;
        let identities: Vec<AxisDiscretizationIdentity> =
            axes.iter().map(|ax| ax.identity).collect();
        let dims = grid.dims();
        let mut builder = StructureBuilder::new(2 * grid.count(), 2 + 4 * dims)?;
        let psi_spec = SpeciesSlotSpec {
            first_slot: 2,
            species: 2,
            field: 0,
        };
        grid.for_each_cell(|cell, coords| {
            builder.set(2 * cell, 1, 2 * cell + 1);
            builder.set(2 * cell + 1, 1, 2 * cell);
            set_r2_neighbour_slots(
                &grid,
                &axes,
                &mut builder,
                2 * cell + 1,
                psi_spec,
                cell,
                coords,
            );
        });
        let weights = tensor_weights(&grid, &axes, 2)?;
        let order = declared_order(&axes);
        let structure = builder.finish(Declarations {
            species: 2,
            weights,
            stencil_radius: 2,
            linear: false,
            conservative: false,
            order,
            lines: grid.lines(2),
        })?;
        Ok(Self {
            name: format!("mol-v2-r2-sine-gordon-{}", grid.name()),
            grid,
            wave_speed_squared,
            axes,
            identities,
            dirichlet_policy: policy,
            exec_mode,
            structure,
        })
    }

    /// Returns a copy configured with `exec_mode`.
    pub fn with_exec_mode(mut self, exec_mode: SpatialExecMode) -> Self {
        self.exec_mode = exec_mode;
        self
    }

    /// Active execution mode (`Serial` or `RayonParallel`).
    pub fn exec_mode(&self) -> SpatialExecMode {
        self.exec_mode
    }

    /// The underlying Cartesian grid.
    pub fn grid(&self) -> &CartesianGrid {
        &self.grid
    }

    /// Squared wave speed `c^2 >= 0`.
    pub fn wave_speed_squared(&self) -> f64 {
        self.wave_speed_squared
    }

    /// Discretization identity of each Cartesian axis.
    pub fn axis_identities(&self) -> &[AxisDiscretizationIdentity] {
        &self.identities
    }

    /// Configured Dirichlet small-grid policy.
    pub fn dirichlet_policy(&self) -> DirichletSmallGridPolicy {
        self.dirichlet_policy
    }

    /// Returns `true` if any Dirichlet axis fell back to the `N < 4` polynomial closure.
    pub fn used_small_grid_fallback(&self) -> bool {
        self.identities
            .contains(&AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4)
    }
}

impl MolOperator for SineGordon4Sbp {
    fn name(&self) -> &str {
        &self.name
    }

    fn structure(&self) -> &OperatorStructure {
        &self.structure
    }

    fn apply_into(&self, _t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.structure.dimension();
        check_len(n, u.len(), "sine-Gordon 4Sbp state")?;
        check_len(n, out.len(), "sine-Gordon 4Sbp output")?;
        apply_species_into(&self.axes, self.exec_mode, u, out, 2, 0, 1);

        if self.exec_mode.should_parallelize(self.grid.count()) {
            out.par_chunks_mut(2 * CHUNK_POINTWISE)
                .zip(u.par_chunks(2 * CHUNK_POINTWISE))
                .for_each(|(out_chunk, u_chunk)| {
                    for (o_pair, u_pair) in
                        out_chunk.chunks_exact_mut(2).zip(u_chunk.chunks_exact(2))
                    {
                        o_pair[0] = u_pair[1];
                        o_pair[1] -= u_pair[0].sin();
                    }
                });
        } else {
            for (o_pair, u_pair) in out.chunks_exact_mut(2).zip(u.chunks_exact(2)) {
                o_pair[0] = u_pair[1];
                o_pair[1] -= u_pair[0].sin();
            }
        }
        Ok(())
    }

    fn jvp_into(&self, _t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.structure.dimension();
        check_len(n, u.len(), "sine-Gordon 4Sbp JVP state")?;
        check_len(n, v.len(), "sine-Gordon 4Sbp JVP direction")?;
        check_len(n, out.len(), "sine-Gordon 4Sbp JVP output")?;
        apply_species_into(&self.axes, self.exec_mode, v, out, 2, 0, 1);

        if self.exec_mode.should_parallelize(self.grid.count()) {
            out.par_chunks_mut(2 * CHUNK_POINTWISE)
                .zip(u.par_chunks(2 * CHUNK_POINTWISE))
                .zip(v.par_chunks(2 * CHUNK_POINTWISE))
                .for_each(|((out_chunk, u_chunk), v_chunk)| {
                    for ((o_pair, u_pair), v_pair) in out_chunk
                        .chunks_exact_mut(2)
                        .zip(u_chunk.chunks_exact(2))
                        .zip(v_chunk.chunks_exact(2))
                    {
                        o_pair[0] = v_pair[1];
                        o_pair[1] -= u_pair[0].cos() * v_pair[0];
                    }
                });
        } else {
            for ((o_pair, u_pair), v_pair) in out
                .chunks_exact_mut(2)
                .zip(u.chunks_exact(2))
                .zip(v.chunks_exact(2))
            {
                o_pair[0] = v_pair[1];
                o_pair[1] -= u_pair[0].cos() * v_pair[0];
            }
        }
        Ok(())
    }

    fn jacobian_values_into(&self, _t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(
            self.structure.dimension(),
            u.len(),
            "sine-Gordon 4Sbp Jacobian state",
        )?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "sine-Gordon 4Sbp Jacobian values",
        )?;
        values.fill(0.0);
        let dims = self.grid.dims();
        let width = 2 + 4 * dims;
        self.grid.for_each_cell(|cell, coords| {
            let mut phi_row = [0.0; 14];
            phi_row[1] = 1.0;
            self.structure.scatter(values, 2 * cell, &phi_row[..width]);

            let (centre, off) = laplacian_r2_row(&self.axes, coords);
            let mut psi_row = [0.0; 14];
            psi_row[1] = centre - u[2 * cell].cos();
            psi_row[2..2 + 4 * dims].copy_from_slice(&off[..4 * dims]);
            self.structure
                .scatter(values, 2 * cell + 1, &psi_row[..width]);
        });
        Ok(())
    }
}
