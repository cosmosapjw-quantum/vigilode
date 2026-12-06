//! Fourth-order conservative area-weighted finite-volume Laplace-Beltrami operator on the
//! latitude-longitude sphere (`Cand-Sphere-R2-FV4`).
//!
//! * Exact ring areas `A_i = (R sin(dt / 2)) (R dp) (2 sin(theta_i))` from [`SphereGrid`].
//! * Meridional symmetric pair-conductance stiffness `S_th` using Richardson-cancelled
//!   radius-2 conductances `c2[i] = -(1/12) pref sin((i + 1.5) dt)` for `1 <= i <= N_t - 4`
//!   and `c1[k]` adjusted on the transition faces so `S_th` is exact conservative (`1^T S_th = 0`),
//!   symmetric (`S_th = S_th^T`), and spectrally negative semidefinite (`L_th = diag(1/A) S_th`).
//! * Azimuthal fourth-order periodic operator `az_rate[i] * (M1 - M1^2 / 12)` with
//!   `az_rate[i] = D / (R^2 sin^2(theta_i) dp^2)`.
//! * Away from the polar caps and transition rings (e.g. colatitude in `[pi/6, 5 pi/6]`) the
//!   truncation error is fourth order; on the two pole rings `Y_1^1` remains first order.

use rayon::prelude::*;
use rodas5p_core::CoreResult;

use super::MolExecPolicy;
use crate::mol::{
    Declarations, MolOperator, OperatorStructure, SpatialOrder, SphereGrid, StructureBuilder,
    check_len, invalid,
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct RingRatesFv4 {
    north2: f64,
    north1: f64,
    south1: f64,
    south2: f64,
    azimuth: f64,
    az12: f64,
}

/// Fourth-order conservative radius-2 finite-volume Laplace-Beltrami operator `u_t = D Delta_S u`
/// on a [`SphereGrid`].
///
/// Exact conservative (`sum_i A_i (L u)_i = 0`), area-weighted self-adjoint negative semidefinite
/// (`A L = L^T A <= 0`), linear, and zero-allocation in `apply_into`, `jvp_into`, and
/// `jacobian_values_into` under [`MolExecPolicy::Serial`].
#[derive(Clone, Debug)]
pub struct SphereLaplacian4Fv {
    name: String,
    grid: SphereGrid,
    diffusivity: f64,
    rates: Vec<RingRatesFv4>,
    exec_policy: MolExecPolicy,
    structure: OperatorStructure,
}

impl SphereLaplacian4Fv {
    /// Constructs a fourth-order finite-volume sphere Laplacian with [`MolExecPolicy::Serial`].
    pub fn new(grid: SphereGrid, diffusivity: f64) -> CoreResult<Self> {
        Self::new_with_policy(grid, diffusivity, MolExecPolicy::default())
    }

    /// Constructs a fourth-order finite-volume sphere Laplacian with explicit [`MolExecPolicy`].
    pub fn new_with_policy(
        grid: SphereGrid,
        diffusivity: f64,
        exec_policy: MolExecPolicy,
    ) -> CoreResult<Self> {
        if !diffusivity.is_finite() || diffusivity < 0.0 {
            return Err(invalid("sphere diffusivity must be finite and nonnegative"));
        }
        let nt = grid.rings();
        let np = grid.longitudes();
        let radius = grid.radius();
        let dt = grid.dtheta();
        let dp = grid.dphi();

        let pref = diffusivity * dp * (2.0 * (0.5 * dt).sin() / (dt * dt));
        if !pref.is_finite() || (diffusivity > 0.0 && pref == 0.0) {
            return Err(invalid(
                "sphere FV4 meridional prefactor is outside binary64 range",
            ));
        }

        let mut c2 = vec![0.0; nt.saturating_sub(2)];
        for (i, slot) in c2.iter_mut().enumerate().take(nt.saturating_sub(3)).skip(1) {
            *slot = -(1.0 / 12.0) * pref * ((i as f64 + 1.5) * dt).sin();
        }
        let mut c1 = vec![0.0; nt - 1];
        for (k, slot) in c1.iter_mut().enumerate() {
            let left_c2 = if k >= 1 && k - 1 < c2.len() {
                c2[k - 1]
            } else {
                0.0
            };
            let right_c2 = if k < c2.len() { c2[k] } else { 0.0 };
            let sin_face = ((k as f64 + 1.0) * dt).sin();
            *slot = if left_c2 != 0.0 && right_c2 != 0.0 {
                (4.0 / 3.0) * pref * sin_face
            } else {
                pref * sin_face - 2.0 * (left_c2 + right_c2)
            };
        }

        let mut rates = Vec::with_capacity(nt);
        for i in 0..nt {
            let area = grid.ring_area(i);
            let sin_mid = ((i as f64 + 0.5) * dt).sin();
            let north2 = if i >= 2 { c2[i - 2] / area } else { 0.0 };
            let north1 = if i >= 1 { c1[i - 1] / area } else { 0.0 };
            let south1 = if i + 1 < nt { c1[i] / area } else { 0.0 };
            let south2 = if i + 2 < nt { c2[i] / area } else { 0.0 };
            let azimuth = diffusivity / ((radius * radius) * (sin_mid * sin_mid) * (dp * dp));
            let az12 = azimuth / 12.0;

            let ring = RingRatesFv4 {
                north2,
                north1,
                south1,
                south2,
                azimuth,
                az12,
            };
            if [north2, north1, south1, south2, azimuth, az12]
                .iter()
                .any(|v| !v.is_finite())
                || (diffusivity > 0.0
                    && (az12 == 0.0 || (i > 0 && north1 == 0.0) || (i + 1 < nt && south1 == 0.0)))
            {
                return Err(invalid(
                    "spherical FV4 diffusion rate is outside binary64 range",
                ));
            }
            rates.push(ring);
        }

        let n = grid.count();
        let mut builder = StructureBuilder::new(n, 9)?;
        for ring in 0..nt {
            let start = ring * np;
            let has_n2 = ring >= 3 && ring + 1 < nt;
            let has_s2 = ring >= 1 && ring + 3 < nt;
            for x in 0..np {
                let cell = start + x;
                match np {
                    2 => {
                        builder.set(cell, 1, start + (1 - x));
                    }
                    3 => {
                        builder.set(cell, 1, start + (x + 2) % 3);
                        builder.set(cell, 2, start + (x + 1) % 3);
                    }
                    4 => {
                        builder.set(cell, 1, start + (x + 3) % 4);
                        builder.set(cell, 2, start + (x + 1) % 4);
                        builder.set(cell, 3, start + (x + 2) % 4);
                    }
                    _ => {
                        builder.set(cell, 1, start + (x + np - 2) % np);
                        builder.set(cell, 2, start + (x + np - 1) % np);
                        builder.set(cell, 3, start + (x + 1) % np);
                        builder.set(cell, 4, start + (x + 2) % np);
                    }
                }
                if has_n2 {
                    builder.set(cell, 5, cell - 2 * np);
                }
                if ring >= 1 {
                    builder.set(cell, 6, cell - np);
                }
                if ring + 1 < nt {
                    builder.set(cell, 7, cell + np);
                }
                if has_s2 {
                    builder.set(cell, 8, cell + 2 * np);
                }
            }
        }

        let weights = (0..n).map(|cell| grid.ring_area(cell / np)).collect();
        let structure = builder.finish(Declarations {
            species: 1,
            weights,
            stencil_radius: 2,
            linear: true,
            conservative: true,
            order: SpatialOrder::Fourth,
            lines: grid.lines(),
        })?;

        Ok(Self {
            name: format!("mol-sphere-laplacian-4fv-{nt}x{np}"),
            grid,
            diffusivity,
            rates,
            exec_policy,
            structure,
        })
    }

    /// Returns a copy with the specified [`MolExecPolicy`].
    pub fn with_exec_policy(mut self, policy: MolExecPolicy) -> Self {
        self.exec_policy = policy;
        self
    }

    /// The underlying sphere grid.
    pub fn grid(&self) -> &SphereGrid {
        &self.grid
    }

    /// The diffusivity `D >= 0`.
    pub fn diffusivity(&self) -> f64 {
        self.diffusivity
    }

    /// Execution policy used for latitude-ring sweeps.
    pub fn exec_policy(&self) -> MolExecPolicy {
        self.exec_policy
    }

    /// Azimuthal rate `D / (R^2 sin^2(theta_i) dp^2)` on `ring`.
    pub fn azimuth_rate(&self, ring: usize) -> f64 {
        self.rates[ring].azimuth
    }

    #[inline]
    fn eval_az_ring(u_row: &[f64], az12: f64, out_row: &mut [f64]) {
        let np = u_row.len();
        match np {
            2 => {
                let c = 32.0 * az12;
                out_row[0] = c * (u_row[1] - u_row[0]);
                out_row[1] = c * (u_row[0] - u_row[1]);
            }
            3 => {
                let c = 15.0 * az12;
                out_row[0] = c * ((u_row[2] - u_row[0]) + (u_row[1] - u_row[0]));
                out_row[1] = c * ((u_row[0] - u_row[1]) + (u_row[2] - u_row[1]));
                out_row[2] = c * ((u_row[1] - u_row[2]) + (u_row[0] - u_row[2]));
            }
            4 => {
                let c1 = 16.0 * az12;
                let c2 = -2.0 * az12;
                for x in 0..4 {
                    let c = u_row[x];
                    out_row[x] = c1 * ((u_row[(x + 3) % 4] - c) + (u_row[(x + 1) % 4] - c))
                        + c2 * (u_row[(x + 2) % 4] - c);
                }
            }
            _ => {
                let c1 = 16.0 * az12;
                let c2 = -az12;
                for x in [0usize, 1, np - 2, np - 1] {
                    let c = u_row[x];
                    out_row[x] = c2 * ((u_row[(x + np - 2) % np] - c) + (u_row[(x + 2) % np] - c))
                        + c1 * ((u_row[(x + np - 1) % np] - c) + (u_row[(x + 1) % np] - c));
                }
                for (dst, win) in out_row[2..np - 2].iter_mut().zip(u_row.windows(5)) {
                    let c = win[2];
                    *dst = c2 * ((win[0] - c) + (win[4] - c)) + c1 * ((win[1] - c) + (win[3] - c));
                }
            }
        }
    }

    fn apply_unchecked(&self, u: &[f64], out: &mut [f64]) {
        let nt = self.grid.rings();
        let np = self.grid.longitudes();
        let apply_ring = |(ring, out_row): (usize, &mut [f64])| {
            let rate = self.rates[ring];
            let start = ring * np;
            let u_row = &u[start..start + np];
            Self::eval_az_ring(u_row, rate.az12, out_row);
            if ring >= 2 && rate.north2 != 0.0 {
                let n2 = &u[(ring - 2) * np..(ring - 1) * np];
                for ((dst, &uc), &un) in out_row.iter_mut().zip(u_row).zip(n2) {
                    *dst += rate.north2 * (un - uc);
                }
            }
            if ring >= 1 && rate.north1 != 0.0 {
                let n1 = &u[(ring - 1) * np..ring * np];
                for ((dst, &uc), &un) in out_row.iter_mut().zip(u_row).zip(n1) {
                    *dst += rate.north1 * (un - uc);
                }
            }
            if ring + 1 < nt && rate.south1 != 0.0 {
                let s1 = &u[(ring + 1) * np..(ring + 2) * np];
                for ((dst, &uc), &us) in out_row.iter_mut().zip(u_row).zip(s1) {
                    *dst += rate.south1 * (us - uc);
                }
            }
            if ring + 2 < nt && rate.south2 != 0.0 {
                let s2 = &u[(ring + 2) * np..(ring + 3) * np];
                for ((dst, &uc), &us) in out_row.iter_mut().zip(u_row).zip(s2) {
                    *dst += rate.south2 * (us - uc);
                }
            }
        };
        match self.exec_policy {
            MolExecPolicy::Serial => out.chunks_exact_mut(np).enumerate().for_each(apply_ring),
            MolExecPolicy::RayonParallel => {
                out.par_chunks_exact_mut(np)
                    .enumerate()
                    .for_each(apply_ring);
            }
        }
    }
}

impl MolOperator for SphereLaplacian4Fv {
    fn name(&self) -> &str {
        &self.name
    }

    fn structure(&self) -> &OperatorStructure {
        &self.structure
    }

    fn apply_into(&self, _t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "sphere FV4 Laplacian state")?;
        check_len(n, out.len(), "sphere FV4 Laplacian output")?;
        self.apply_unchecked(u, out);
        Ok(())
    }

    fn jvp_into(&self, _t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "sphere FV4 Laplacian JVP state")?;
        check_len(n, v.len(), "sphere FV4 Laplacian JVP direction")?;
        check_len(n, out.len(), "sphere FV4 Laplacian JVP output")?;
        self.apply_unchecked(v, out);
        Ok(())
    }

    fn jacobian_values_into(&self, _t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "sphere FV4 Laplacian Jacobian state")?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "sphere FV4 Laplacian Jacobian values",
        )?;
        values.fill(0.0);
        let np = self.grid.longitudes();
        for (ring, rate) in self.rates.iter().enumerate() {
            let az12 = rate.az12;
            let merid_diag = -(rate.north2 + rate.north1 + rate.south1 + rate.south2);
            let row = match np {
                2 => [
                    merid_diag - 32.0 * az12,
                    32.0 * az12,
                    0.0,
                    0.0,
                    0.0,
                    rate.north2,
                    rate.north1,
                    rate.south1,
                    rate.south2,
                ],
                3 => [
                    merid_diag - 30.0 * az12,
                    15.0 * az12,
                    15.0 * az12,
                    0.0,
                    0.0,
                    rate.north2,
                    rate.north1,
                    rate.south1,
                    rate.south2,
                ],
                4 => [
                    merid_diag - 30.0 * az12,
                    16.0 * az12,
                    16.0 * az12,
                    -2.0 * az12,
                    0.0,
                    rate.north2,
                    rate.north1,
                    rate.south1,
                    rate.south2,
                ],
                _ => [
                    merid_diag - 30.0 * az12,
                    -az12,
                    16.0 * az12,
                    16.0 * az12,
                    -az12,
                    rate.north2,
                    rate.north1,
                    rate.south1,
                    rate.south2,
                ],
            };
            let start = ring * np;
            for x in 0..np {
                self.structure.scatter(values, start + x, &row);
            }
        }
        Ok(())
    }
}
