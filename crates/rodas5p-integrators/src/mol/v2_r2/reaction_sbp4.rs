//! Fourth-order radius-2 SBP reaction-diffusion and wave operators on Cartesian grids:
//! [`GrayScott4Sbp`], [`Brusselator4Sbp`], [`AllenCahn4Sbp`], and [`SineGordon4Sbp`].
//!
//! Species are interleaved (`index = s + S * cell`), matching the layout of [`crate::mol`] while
//! replacing the spatial diffusion operator with the fourth-order radius-2 SBP Laplacian of
//! [`super::CartesianLaplacian4Sbp`].

use rayon::prelude::*;
use rodas5p_core::CoreResult;

use super::cartesian_sbp4::{
    AxisOperator1d, R2SlotTarget, build_cartesian_axes, r2_laplacian_row, set_r2_neighbour_slots,
};
use super::{CartesianR2MethodIdentity, DirichletSmallNPolicy, MolExecPolicy};
use crate::mol::{
    CartesianGrid, Declarations, MolOperator, OperatorStructure, StructureBuilder, check_len,
    invalid,
};

fn finite_parameters(values: &[f64], what: &str) -> CoreResult<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(invalid(&format!("{what} parameters must be finite")))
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
    axes_u: Vec<AxisOperator1d>,
    axes_v: Vec<AxisOperator1d>,
    kinetics: Kinetics,
    small_n_policy: DirichletSmallNPolicy,
    exec_policy: MolExecPolicy,
    identity: CartesianR2MethodIdentity,
    structure: OperatorStructure,
}

impl TwoSpecies4Sbp {
    fn new(
        label: &str,
        grid: CartesianGrid,
        diffusivity: [f64; 2],
        kinetics: Kinetics,
        small_n_policy: DirichletSmallNPolicy,
        exec_policy: MolExecPolicy,
    ) -> CoreResult<Self> {
        let dims = grid.dims();
        let du_vec = [diffusivity[0]; 3];
        let dv_vec = [diffusivity[1]; 3];
        let (axes_u, weights, identity) =
            build_cartesian_axes(&grid, &du_vec[..dims], 2, small_n_policy)?;
        let (axes_v, _, _) = build_cartesian_axes(&grid, &dv_vec[..dims], 2, small_n_policy)?;

        let n = 2 * grid.count();
        let cross = 1 + 4 * dims;
        let mut builder = StructureBuilder::new(n, 2 + 4 * dims)?;
        grid.for_each_cell(|cell, coords| {
            for s in 0..2 {
                let row = s + 2 * cell;
                let axes = if s == 0 { &axes_u } else { &axes_v };
                set_r2_neighbour_slots(
                    &grid,
                    axes,
                    &mut builder,
                    row,
                    R2SlotTarget {
                        first_slot: 1,
                        species: 2,
                        target_s: s,
                    },
                    cell,
                    coords,
                );
                builder.set(row, cross, (1 - s) + 2 * cell);
            }
        });
        let structure = builder.finish(Declarations {
            species: 2,
            weights,
            stencil_radius: 2,
            linear: false,
            conservative: false,
            order: identity.declared_order,
            lines: grid.lines(2),
        })?;
        Ok(Self {
            name: format!("mol-{label}-4sbp-{}", grid.name()),
            grid,
            diffusivity,
            axes_u,
            axes_v,
            kinetics,
            small_n_policy,
            exec_policy,
            identity,
            structure,
        })
    }

    fn apply_diffusion_row(&self, r: usize, src: &[f64], out_row: &mut [f64]) {
        let dims = self.grid.dims();
        let nx = self.grid.cells()[0];
        let ny = if dims >= 2 { self.grid.cells()[1] } else { 1 };
        let line_len = 2 * nx;
        let start = r * line_len;
        let s_c = &src[start..start + line_len];
        self.axes_u[0].apply_x_line_interleaved2(s_c, 0, out_row, 0);
        self.axes_v[0].apply_x_line_interleaved2(s_c, 1, out_row, 1);
        if dims >= 2 {
            let j = r % ny;
            let k = r / ny;
            let plane = k * ny;
            self.axes_u[1].add_outer_line_interleaved2(j, s_c, 0, out_row, 0, |col_y| {
                let s = (plane + col_y) * line_len;
                &src[s..s + line_len]
            });
            self.axes_v[1].add_outer_line_interleaved2(j, s_c, 1, out_row, 1, |col_y| {
                let s = (plane + col_y) * line_len;
                &src[s..s + line_len]
            });
            if dims == 3 {
                self.axes_u[2].add_outer_line_interleaved2(k, s_c, 0, out_row, 0, |col_z| {
                    let s = (col_z * ny + j) * line_len;
                    &src[s..s + line_len]
                });
                self.axes_v[2].add_outer_line_interleaved2(k, s_c, 1, out_row, 1, |col_z| {
                    let s = (col_z * ny + j) * line_len;
                    &src[s..s + line_len]
                });
            }
        }
    }

    fn apply_into(&self, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.structure.dimension();
        check_len(n, u.len(), "reaction-4sbp state")?;
        check_len(n, out.len(), "reaction-4sbp output")?;
        let line_len = 2 * self.grid.cells()[0];
        let apply_row = |(r, out_row): (usize, &mut [f64])| {
            self.apply_diffusion_row(r, u, out_row);
            let u_row = &u[r * line_len..(r + 1) * line_len];
            for (dst_pair, u_pair) in out_row.chunks_exact_mut(2).zip(u_row.chunks_exact(2)) {
                let (ra, rb) = self.kinetics.reaction(u_pair[0], u_pair[1]);
                dst_pair[0] += ra;
                dst_pair[1] += rb;
            }
        };
        match self.exec_policy {
            MolExecPolicy::Serial => out
                .chunks_exact_mut(line_len)
                .enumerate()
                .for_each(apply_row),
            MolExecPolicy::RayonParallel => {
                out.par_chunks_exact_mut(line_len)
                    .enumerate()
                    .for_each(apply_row);
            }
        }
        Ok(())
    }

    fn jvp_into(&self, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.structure.dimension();
        check_len(n, u.len(), "reaction-4sbp JVP state")?;
        check_len(n, v.len(), "reaction-4sbp JVP direction")?;
        check_len(n, out.len(), "reaction-4sbp JVP output")?;
        let line_len = 2 * self.grid.cells()[0];
        let apply_row = |(r, out_row): (usize, &mut [f64])| {
            self.apply_diffusion_row(r, v, out_row);
            let start = r * line_len;
            let u_row = &u[start..start + line_len];
            let v_row = &v[start..start + line_len];
            for ((dst_pair, u_pair), v_pair) in out_row
                .chunks_exact_mut(2)
                .zip(u_row.chunks_exact(2))
                .zip(v_row.chunks_exact(2))
            {
                let (j00, j01, j10, j11) = self.kinetics.jacobian(u_pair[0], u_pair[1]);
                dst_pair[0] += j00 * v_pair[0] + j01 * v_pair[1];
                dst_pair[1] += j10 * v_pair[0] + j11 * v_pair[1];
            }
        };
        match self.exec_policy {
            MolExecPolicy::Serial => out
                .chunks_exact_mut(line_len)
                .enumerate()
                .for_each(apply_row),
            MolExecPolicy::RayonParallel => {
                out.par_chunks_exact_mut(line_len)
                    .enumerate()
                    .for_each(apply_row);
            }
        }
        Ok(())
    }

    fn jacobian_values_into(&self, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(
            self.structure.dimension(),
            u.len(),
            "reaction-4sbp Jacobian state",
        )?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "reaction-4sbp Jacobian values",
        )?;
        values.fill(0.0);
        let dims = self.grid.dims();
        let width = 2 + 4 * dims;
        self.grid.for_each_cell(|cell, coords| {
            let (j00, j01, j10, j11) = self.kinetics.jacobian(u[2 * cell], u[2 * cell + 1]);
            let (c0, off0) = r2_laplacian_row(&self.axes_u, coords);
            let mut row0 = [0.0; 14];
            row0[0] = c0 + j00;
            row0[1..1 + 4 * dims].copy_from_slice(&off0[..4 * dims]);
            row0[1 + 4 * dims] = j01;
            self.structure.scatter(values, 2 * cell, &row0[..width]);

            let (c1, off1) = r2_laplacian_row(&self.axes_v, coords);
            let mut row1 = [0.0; 14];
            row1[0] = c1 + j11;
            row1[1..1 + 4 * dims].copy_from_slice(&off1[..4 * dims]);
            row1[1 + 4 * dims] = j10;
            self.structure.scatter(values, 2 * cell + 1, &row1[..width]);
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
            /// Returns a copy with the specified [`MolExecPolicy`].
            pub fn with_exec_policy(mut self, policy: MolExecPolicy) -> Self {
                self.0.exec_policy = policy;
                self
            }

            /// The underlying Cartesian grid.
            pub fn grid(&self) -> &CartesianGrid {
                &self.0.grid
            }

            /// Isotropic diffusivities `[D_u, D_v]` of the two species.
            pub fn diffusivity(&self) -> [f64; 2] {
                self.0.diffusivity
            }

            /// Execution policy used for outer line sweeps.
            pub fn exec_policy(&self) -> MolExecPolicy {
                self.0.exec_policy
            }

            /// Small-`N` Dirichlet boundary policy used at construction.
            pub fn small_n_policy(&self) -> DirichletSmallNPolicy {
                self.0.small_n_policy
            }

            /// Disclosed spatial method identity and any `DirichletZero` fallback axes.
            pub fn method_identity(&self) -> &CartesianR2MethodIdentity {
                &self.0.identity
            }
        }
    };
}

/// Fourth-order radius-2 SBP Gray-Scott operator:
/// `u_t = D_u L_4 u - u v^2 + F (1 - u)`, `v_t = D_v L_4 v + u v^2 - (F + k) v`,
/// species interleaved `(u, v)`. Nonlinear; not conservative.
#[derive(Clone, Debug)]
pub struct GrayScott4Sbp(TwoSpecies4Sbp);

impl GrayScott4Sbp {
    /// Constructs a Gray-Scott operator using default small-`N` and serial execution policies.
    pub fn new(grid: CartesianGrid, du: f64, dv: f64, feed: f64, kill: f64) -> CoreResult<Self> {
        Self::new_with_policies(
            grid,
            du,
            dv,
            feed,
            kill,
            DirichletSmallNPolicy::default(),
            MolExecPolicy::default(),
        )
    }

    /// Constructs a Gray-Scott operator with explicit small-`N` and execution policies.
    pub fn new_with_policies(
        grid: CartesianGrid,
        du: f64,
        dv: f64,
        feed: f64,
        kill: f64,
        small_n_policy: DirichletSmallNPolicy,
        exec_policy: MolExecPolicy,
    ) -> CoreResult<Self> {
        finite_parameters(&[feed, kill], "Gray-Scott")?;
        Ok(Self(TwoSpecies4Sbp::new(
            "gray-scott",
            grid,
            [du, dv],
            Kinetics::GrayScott { feed, kill },
            small_n_policy,
            exec_policy,
        )?))
    }
}

delegate_two_species_4sbp!(GrayScott4Sbp);

/// Fourth-order radius-2 SBP Brusselator operator:
/// `u_t = A + u^2 v - (B + 1) u + D_u L_4 u`, `v_t = B u - u^2 v + D_v L_4 v`,
/// species interleaved `(u, v)`. Nonlinear; not conservative.
#[derive(Clone, Debug)]
pub struct Brusselator4Sbp(TwoSpecies4Sbp);

impl Brusselator4Sbp {
    /// Constructs a Brusselator operator using default small-`N` and serial execution policies.
    pub fn new(grid: CartesianGrid, a: f64, b: f64, du: f64, dv: f64) -> CoreResult<Self> {
        Self::new_with_policies(
            grid,
            a,
            b,
            du,
            dv,
            DirichletSmallNPolicy::default(),
            MolExecPolicy::default(),
        )
    }

    /// Constructs a Brusselator operator with explicit small-`N` and execution policies.
    pub fn new_with_policies(
        grid: CartesianGrid,
        a: f64,
        b: f64,
        du: f64,
        dv: f64,
        small_n_policy: DirichletSmallNPolicy,
        exec_policy: MolExecPolicy,
    ) -> CoreResult<Self> {
        finite_parameters(&[a, b], "Brusselator")?;
        Ok(Self(TwoSpecies4Sbp::new(
            "brusselator",
            grid,
            [du, dv],
            Kinetics::Brusselator { a, b },
            small_n_policy,
            exec_policy,
        )?))
    }
}

delegate_two_species_4sbp!(Brusselator4Sbp);

/// Fourth-order radius-2 SBP Allen-Cahn operator: `u_t = D L_4 u + u - u^3`.
/// Nonlinear; not conservative.
#[derive(Clone, Debug)]
pub struct AllenCahn4Sbp {
    name: String,
    grid: CartesianGrid,
    diffusivity: f64,
    axes: Vec<AxisOperator1d>,
    small_n_policy: DirichletSmallNPolicy,
    exec_policy: MolExecPolicy,
    identity: CartesianR2MethodIdentity,
    structure: OperatorStructure,
}

impl AllenCahn4Sbp {
    /// Constructs an Allen-Cahn operator using default small-`N` and serial execution policies.
    pub fn new(grid: CartesianGrid, diffusivity: f64) -> CoreResult<Self> {
        Self::new_with_policies(
            grid,
            diffusivity,
            DirichletSmallNPolicy::default(),
            MolExecPolicy::default(),
        )
    }

    /// Constructs an Allen-Cahn operator with explicit small-`N` and execution policies.
    pub fn new_with_policies(
        grid: CartesianGrid,
        diffusivity: f64,
        small_n_policy: DirichletSmallNPolicy,
        exec_policy: MolExecPolicy,
    ) -> CoreResult<Self> {
        let dims = grid.dims();
        let d_vec = [diffusivity; 3];
        let (axes, weights, identity) =
            build_cartesian_axes(&grid, &d_vec[..dims], 1, small_n_policy)?;
        let mut builder = StructureBuilder::new(grid.count(), 1 + 4 * dims)?;
        grid.for_each_cell(|cell, coords| {
            set_r2_neighbour_slots(
                &grid,
                &axes,
                &mut builder,
                cell,
                R2SlotTarget {
                    first_slot: 1,
                    species: 1,
                    target_s: 0,
                },
                cell,
                coords,
            );
        });
        let structure = builder.finish(Declarations {
            species: 1,
            weights,
            stencil_radius: 2,
            linear: false,
            conservative: false,
            order: identity.declared_order,
            lines: grid.lines(1),
        })?;
        Ok(Self {
            name: format!("mol-allen-cahn-4sbp-{}", grid.name()),
            grid,
            diffusivity,
            axes,
            small_n_policy,
            exec_policy,
            identity,
            structure,
        })
    }

    /// Returns a copy with the specified [`MolExecPolicy`].
    pub fn with_exec_policy(mut self, policy: MolExecPolicy) -> Self {
        self.exec_policy = policy;
        self
    }

    /// The underlying Cartesian grid.
    pub fn grid(&self) -> &CartesianGrid {
        &self.grid
    }

    /// Isotropic diffusivity `D >= 0`.
    pub fn diffusivity(&self) -> f64 {
        self.diffusivity
    }

    /// Execution policy used for outer line sweeps.
    pub fn exec_policy(&self) -> MolExecPolicy {
        self.exec_policy
    }

    /// Small-`N` Dirichlet boundary policy used at construction.
    pub fn small_n_policy(&self) -> DirichletSmallNPolicy {
        self.small_n_policy
    }

    /// Disclosed spatial method identity and any `DirichletZero` fallback axes.
    pub fn method_identity(&self) -> &CartesianR2MethodIdentity {
        &self.identity
    }

    fn apply_diffusion_row(&self, r: usize, src: &[f64], out_row: &mut [f64]) {
        let dims = self.grid.dims();
        let nx = self.grid.cells()[0];
        let ny = if dims >= 2 { self.grid.cells()[1] } else { 1 };
        let start = r * nx;
        let s_c = &src[start..start + nx];
        self.axes[0].apply_x_line_scalar(s_c, out_row);
        if dims >= 2 {
            let j = r % ny;
            let k = r / ny;
            let plane = k * ny;
            self.axes[1].add_outer_line_scalar(j, s_c, out_row, |col_y| {
                let s = (plane + col_y) * nx;
                &src[s..s + nx]
            });
            if dims == 3 {
                self.axes[2].add_outer_line_scalar(k, s_c, out_row, |col_z| {
                    let s = (col_z * ny + j) * nx;
                    &src[s..s + nx]
                });
            }
        }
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
        check_len(n, u.len(), "Allen-Cahn-4sbp state")?;
        check_len(n, out.len(), "Allen-Cahn-4sbp output")?;
        let nx = self.grid.cells()[0];
        let apply_row = |(r, out_row): (usize, &mut [f64])| {
            self.apply_diffusion_row(r, u, out_row);
            let u_row = &u[r * nx..(r + 1) * nx];
            for (dst, &c) in out_row.iter_mut().zip(u_row) {
                *dst += c - c * c * c;
            }
        };
        match self.exec_policy {
            MolExecPolicy::Serial => out.chunks_exact_mut(nx).enumerate().for_each(apply_row),
            MolExecPolicy::RayonParallel => {
                out.par_chunks_exact_mut(nx).enumerate().for_each(apply_row);
            }
        }
        Ok(())
    }

    fn jvp_into(&self, _t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "Allen-Cahn-4sbp JVP state")?;
        check_len(n, v.len(), "Allen-Cahn-4sbp JVP direction")?;
        check_len(n, out.len(), "Allen-Cahn-4sbp JVP output")?;
        let nx = self.grid.cells()[0];
        let apply_row = |(r, out_row): (usize, &mut [f64])| {
            self.apply_diffusion_row(r, v, out_row);
            let start = r * nx;
            let u_row = &u[start..start + nx];
            let v_row = &v[start..start + nx];
            for ((dst, &c), &dv) in out_row.iter_mut().zip(u_row).zip(v_row) {
                *dst += (1.0 - 3.0 * c * c) * dv;
            }
        };
        match self.exec_policy {
            MolExecPolicy::Serial => out.chunks_exact_mut(nx).enumerate().for_each(apply_row),
            MolExecPolicy::RayonParallel => {
                out.par_chunks_exact_mut(nx).enumerate().for_each(apply_row);
            }
        }
        Ok(())
    }

    fn jacobian_values_into(&self, _t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(self.grid.count(), u.len(), "Allen-Cahn-4sbp Jacobian state")?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "Allen-Cahn-4sbp Jacobian values",
        )?;
        values.fill(0.0);
        let width = 1 + 4 * self.grid.dims();
        self.grid.for_each_cell(|cell, coords| {
            let c = u[cell];
            let (centre, off) = r2_laplacian_row(&self.axes, coords);
            let mut row = [0.0; 13];
            row[0] = centre + (1.0 - 3.0 * c * c);
            row[1..13].copy_from_slice(&off);
            self.structure.scatter(values, cell, &row[..width]);
        });
        Ok(())
    }
}

/// Fourth-order radius-2 SBP sine-Gordon operator:
/// `phi_t = psi`, `psi_t = c^2 L_4 phi - sin(phi)`, species interleaved `(phi, psi)`.
/// Nonlinear; not conservative in the mass sense.
#[derive(Clone, Debug)]
pub struct SineGordon4Sbp {
    name: String,
    grid: CartesianGrid,
    wave_speed_squared: f64,
    axes: Vec<AxisOperator1d>,
    small_n_policy: DirichletSmallNPolicy,
    exec_policy: MolExecPolicy,
    identity: CartesianR2MethodIdentity,
    structure: OperatorStructure,
}

impl SineGordon4Sbp {
    /// Constructs a sine-Gordon operator using default small-`N` and serial execution policies.
    pub fn new(grid: CartesianGrid, wave_speed_squared: f64) -> CoreResult<Self> {
        Self::new_with_policies(
            grid,
            wave_speed_squared,
            DirichletSmallNPolicy::default(),
            MolExecPolicy::default(),
        )
    }

    /// Constructs a sine-Gordon operator with explicit small-`N` and execution policies.
    pub fn new_with_policies(
        grid: CartesianGrid,
        wave_speed_squared: f64,
        small_n_policy: DirichletSmallNPolicy,
        exec_policy: MolExecPolicy,
    ) -> CoreResult<Self> {
        let dims = grid.dims();
        let c2_vec = [wave_speed_squared; 3];
        let (axes, weights, identity) =
            build_cartesian_axes(&grid, &c2_vec[..dims], 2, small_n_policy)?;
        let mut builder = StructureBuilder::new(2 * grid.count(), 2 + 4 * dims)?;
        grid.for_each_cell(|cell, coords| {
            builder.set(2 * cell, 1, 2 * cell + 1);
            builder.set(2 * cell + 1, 1, 2 * cell);
            // Row 2*cell+1 (psi) couples to phi neighbors at 2 * nbr_cell (target_s = 0).
            set_r2_neighbour_slots(
                &grid,
                &axes,
                &mut builder,
                2 * cell + 1,
                R2SlotTarget {
                    first_slot: 2,
                    species: 2,
                    target_s: 0,
                },
                cell,
                coords,
            );
        });
        let structure = builder.finish(Declarations {
            species: 2,
            weights,
            stencil_radius: 2,
            linear: false,
            conservative: false,
            order: identity.declared_order,
            lines: grid.lines(2),
        })?;
        Ok(Self {
            name: format!("mol-sine-gordon-4sbp-{}", grid.name()),
            grid,
            wave_speed_squared,
            axes,
            small_n_policy,
            exec_policy,
            identity,
            structure,
        })
    }

    /// Returns a copy with the specified [`MolExecPolicy`].
    pub fn with_exec_policy(mut self, policy: MolExecPolicy) -> Self {
        self.exec_policy = policy;
        self
    }

    /// The underlying Cartesian grid.
    pub fn grid(&self) -> &CartesianGrid {
        &self.grid
    }

    /// Squared wave speed `c^2 >= 0`.
    pub fn wave_speed_squared(&self) -> f64 {
        self.wave_speed_squared
    }

    /// Execution policy used for outer line sweeps.
    pub fn exec_policy(&self) -> MolExecPolicy {
        self.exec_policy
    }

    /// Small-`N` Dirichlet boundary policy used at construction.
    pub fn small_n_policy(&self) -> DirichletSmallNPolicy {
        self.small_n_policy
    }

    /// Disclosed spatial method identity and any `DirichletZero` fallback axes.
    pub fn method_identity(&self) -> &CartesianR2MethodIdentity {
        &self.identity
    }

    fn apply_phi_laplacian_to_psi_row(&self, r: usize, src: &[f64], out_row: &mut [f64]) {
        let dims = self.grid.dims();
        let nx = self.grid.cells()[0];
        let ny = if dims >= 2 { self.grid.cells()[1] } else { 1 };
        let line_len = 2 * nx;
        let start = r * line_len;
        let s_c = &src[start..start + line_len];
        self.axes[0].apply_x_line_interleaved2(s_c, 0, out_row, 1);
        if dims >= 2 {
            let j = r % ny;
            let k = r / ny;
            let plane = k * ny;
            self.axes[1].add_outer_line_interleaved2(j, s_c, 0, out_row, 1, |col_y| {
                let s = (plane + col_y) * line_len;
                &src[s..s + line_len]
            });
            if dims == 3 {
                self.axes[2].add_outer_line_interleaved2(k, s_c, 0, out_row, 1, |col_z| {
                    let s = (col_z * ny + j) * line_len;
                    &src[s..s + line_len]
                });
            }
        }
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
        check_len(n, u.len(), "sine-Gordon-4sbp state")?;
        check_len(n, out.len(), "sine-Gordon-4sbp output")?;
        let line_len = 2 * self.grid.cells()[0];
        let apply_row = |(r, out_row): (usize, &mut [f64])| {
            self.apply_phi_laplacian_to_psi_row(r, u, out_row);
            let u_row = &u[r * line_len..(r + 1) * line_len];
            for (dst_pair, u_pair) in out_row.chunks_exact_mut(2).zip(u_row.chunks_exact(2)) {
                dst_pair[0] = u_pair[1];
                dst_pair[1] -= u_pair[0].sin();
            }
        };
        match self.exec_policy {
            MolExecPolicy::Serial => out
                .chunks_exact_mut(line_len)
                .enumerate()
                .for_each(apply_row),
            MolExecPolicy::RayonParallel => {
                out.par_chunks_exact_mut(line_len)
                    .enumerate()
                    .for_each(apply_row);
            }
        }
        Ok(())
    }

    fn jvp_into(&self, _t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.structure.dimension();
        check_len(n, u.len(), "sine-Gordon-4sbp JVP state")?;
        check_len(n, v.len(), "sine-Gordon-4sbp JVP direction")?;
        check_len(n, out.len(), "sine-Gordon-4sbp JVP output")?;
        let line_len = 2 * self.grid.cells()[0];
        let apply_row = |(r, out_row): (usize, &mut [f64])| {
            self.apply_phi_laplacian_to_psi_row(r, v, out_row);
            let start = r * line_len;
            let u_row = &u[start..start + line_len];
            let v_row = &v[start..start + line_len];
            for ((dst_pair, u_pair), v_pair) in out_row
                .chunks_exact_mut(2)
                .zip(u_row.chunks_exact(2))
                .zip(v_row.chunks_exact(2))
            {
                dst_pair[0] = v_pair[1];
                dst_pair[1] -= u_pair[0].cos() * v_pair[0];
            }
        };
        match self.exec_policy {
            MolExecPolicy::Serial => out
                .chunks_exact_mut(line_len)
                .enumerate()
                .for_each(apply_row),
            MolExecPolicy::RayonParallel => {
                out.par_chunks_exact_mut(line_len)
                    .enumerate()
                    .for_each(apply_row);
            }
        }
        Ok(())
    }

    fn jacobian_values_into(&self, _t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(
            self.structure.dimension(),
            u.len(),
            "sine-Gordon-4sbp Jacobian state",
        )?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "sine-Gordon-4sbp Jacobian values",
        )?;
        values.fill(0.0);
        let dims = self.grid.dims();
        let width = 2 + 4 * dims;
        self.grid.for_each_cell(|cell, coords| {
            let mut phi_row = [0.0; 14];
            phi_row[1] = 1.0;
            self.structure.scatter(values, 2 * cell, &phi_row[..width]);
            let (centre, off) = r2_laplacian_row(&self.axes, coords);
            let mut psi_row = [0.0; 14];
            psi_row[1] = centre - u[2 * cell].cos();
            psi_row[2..2 + 4 * dims].copy_from_slice(&off[..4 * dims]);
            self.structure
                .scatter(values, 2 * cell + 1, &psi_row[..width]);
        });
        Ok(())
    }
}
