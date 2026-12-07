//! Conservative fourth-order (`r = 2`) interior finite-volume Laplace-Beltrami operator on
//! [`SphereGrid`] (`Cand-Sphere-R2-FV4`).
//!
//! # Properties
//!
//! * Exact area-weighted conservation `sum_i A_i (L u)_i = 0` on the whole sphere (pole rings
//!   included).
//! * Exact weighted self-adjointness `H L = L^T H` and provable negative semidefiniteness
//!   `-H L >= 0` in the exact ring-area inner product `H = diag(A_i)`, certified both by
//!   algebraic sum-of-squares pair conductances (`certify_pair_conductance_nsd`) and shifted
//!   `LDL^T` factorization.
//! * Fourth-order truncation error in the interior band (for example `[pi/6, 5 pi/6]`).
//! * First-order truncation on the two triangular polar-cap rings (`0` and `N_t - 1`) for
//!   non-zonal modes (matching `SphereLaplacian` and the frozen C2 pole contract), plus
//!   disclosed meridional transition rings (`1, 2, N_t - 3, N_t - 2` for `N_t >= 6`) where
//!   the fourth-order `c2` pair couplings initiate and terminate cleanly.

use std::f64::consts::PI;

use rayon::prelude::*;
use rodas5p_core::CoreResult;

use super::SpatialExecMode;
use crate::mol::{
    Declarations, MolOperator, OperatorStructure, SpatialOrder, SphereGrid, StructureBuilder,
    check_len, invalid,
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct RingRates4 {
    n2: f64,
    n1: f64,
    s1: f64,
    s2: f64,
    az_rate: f64,
    az_scale: f64,
}

/// Disclosed ring-partition metadata for [`SphereLaplacian4Fv`].
#[derive(Clone, Debug, PartialEq)]
pub struct SphereTransitionMetadata {
    /// Total number of colatitude rings `N_t`.
    pub rings: usize,
    /// Indices of the two polar-cap rings `[0, N_t - 1]`.
    pub polar_cap_rings: [usize; 2],
    /// Meridional transition rings where fourth-order `c2` couplings start or terminate
    /// (for `N_t >= 6`: `[1, 2, N_t - 3, N_t - 2]`).
    pub transition_rings: Vec<usize>,
    /// Half-open ring range `(start, end)` whose both north and south faces use the full
    /// fourth-order stencil (`(3, N_t - 3)` when `N_t >= 7`, `(0, 0)` otherwise).
    pub fourth_order_interior_range: (usize, usize),
    /// Colatitude width from each pole covered by the polar-cap and transition rings (radians).
    pub polar_transition_colatitude_rad: f64,
    /// Fraction of total sphere surface area (`4 pi R^2`) covered by polar-cap plus transition
    /// rings.
    pub transition_area_fraction: f64,
}

/// Conservative fourth-order (`r = 2`) interior finite-volume Laplace-Beltrami operator
/// `u_t = D Delta_S u` on a [`SphereGrid`].
#[derive(Clone, Debug)]
pub struct SphereLaplacian4Fv {
    name: String,
    grid: SphereGrid,
    diffusivity: f64,
    meridional_pref: f64,
    c1: Vec<f64>,
    c2: Vec<f64>,
    rates: Vec<RingRates4>,
    exec_mode: SpatialExecMode,
    structure: OperatorStructure,
}

impl SphereLaplacian4Fv {
    /// Builds the operator with diffusivity `D >= 0` and [`SpatialExecMode::Serial`].
    pub fn new(grid: SphereGrid, diffusivity: f64) -> CoreResult<Self> {
        Self::new_with_exec_mode(grid, diffusivity, SpatialExecMode::Serial)
    }

    /// Builds the operator with diffusivity `D >= 0` and an explicit [`SpatialExecMode`].
    pub fn new_with_exec_mode(
        grid: SphereGrid,
        diffusivity: f64,
        exec_mode: SpatialExecMode,
    ) -> CoreResult<Self> {
        if !diffusivity.is_finite() || diffusivity < 0.0 {
            return Err(invalid("sphere diffusivity must be finite and nonnegative"));
        }
        let nt = grid.rings();
        let np = grid.longitudes();
        let dt = grid.dtheta();
        let dp = grid.dphi();
        let radius = grid.radius();

        let pref = diffusivity * dp * (2.0 * (0.5 * dt).sin() / (dt * dt));
        if !pref.is_finite() || (diffusivity > 0.0 && pref == 0.0) {
            return Err(invalid(
                "spherical FV4 meridional prefactor is outside binary64 range",
            ));
        }

        let mut c2 = vec![0.0; nt.saturating_sub(2)];
        for (i, slot) in c2.iter_mut().enumerate() {
            if i >= 1 && i + 3 < nt {
                *slot = -(1.0 / 12.0) * pref * ((i as f64 + 1.5) * dt).sin();
            }
        }

        let mut c1 = vec![0.0; nt - 1];
        for (k, slot) in c1.iter_mut().enumerate() {
            let left_c2 = if k >= 1 && k - 1 < c2.len() {
                c2[k - 1]
            } else {
                0.0
            };
            let right_c2 = if k < c2.len() { c2[k] } else { 0.0 };
            let sin_face = ((k + 1) as f64 * dt).sin();
            *slot = if left_c2 != 0.0 && right_c2 != 0.0 {
                (4.0 / 3.0) * pref * sin_face
            } else {
                pref * sin_face - 2.0 * (left_c2 + right_c2)
            };
        }

        let mut rates = Vec::with_capacity(nt);
        for ring in 0..nt {
            let area = grid.ring_area(ring);
            let sin_mid = ((ring as f64 + 0.5) * dt).sin();
            let n2 = if ring >= 2 { c2[ring - 2] / area } else { 0.0 };
            let n1 = if ring >= 1 { c1[ring - 1] / area } else { 0.0 };
            let s1 = if ring + 1 < nt { c1[ring] / area } else { 0.0 };
            let s2 = if ring + 2 < nt { c2[ring] / area } else { 0.0 };
            let az_rate = diffusivity / ((radius * radius) * (sin_mid * sin_mid) * (dp * dp));
            let az_scale = az_rate / 12.0;
            let ring_rates = RingRates4 {
                n2,
                n1,
                s1,
                s2,
                az_rate,
                az_scale,
            };
            if [n2, n1, s1, s2, az_rate, az_scale]
                .iter()
                .any(|v| !v.is_finite())
                || (diffusivity > 0.0
                    && (az_scale == 0.0 || (ring > 0 && n1 == 0.0) || (ring + 1 < nt && s1 == 0.0)))
            {
                return Err(invalid(
                    "spherical FV4 diffusion rate is outside binary64 range",
                ));
            }
            rates.push(ring_rates);
        }

        let n = grid.count();
        let mut builder = StructureBuilder::new(n, 9)?;
        for ring in 0..nt {
            let start = ring * np;
            let has_n2 = ring >= 3 && ring + 1 < nt;
            let has_s2 = ring >= 1 && ring + 3 < nt;
            for j in 0..np {
                let cell = start + j;
                match np {
                    2 => {
                        builder.set(cell, 1, start + (1 - j));
                    }
                    3 => {
                        builder.set(cell, 1, start + (j + 2) % 3);
                        builder.set(cell, 2, start + (j + 1) % 3);
                    }
                    4 => {
                        builder.set(cell, 1, start + (j + 3) % 4);
                        builder.set(cell, 2, start + (j + 1) % 4);
                        builder.set(cell, 3, start + (j + 2) % 4);
                    }
                    _ => {
                        builder.set(cell, 1, start + (j + np - 2) % np);
                        builder.set(cell, 2, start + (j + np - 1) % np);
                        builder.set(cell, 3, start + (j + 1) % np);
                        builder.set(cell, 4, start + (j + 2) % np);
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

        let weights: Vec<f64> = (0..n).map(|cell| grid.ring_area(cell / np)).collect();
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
            name: format!("mol-sphere-fv4-{nt}x{np}"),
            grid,
            diffusivity,
            meridional_pref: pref,
            c1,
            c2,
            rates,
            exec_mode,
            structure,
        })
    }

    /// Returns a copy with an updated execution mode (`Serial` or `RayonParallel`).
    pub fn with_exec_mode(mut self, exec_mode: SpatialExecMode) -> Self {
        self.exec_mode = exec_mode;
        self
    }

    /// Current execution mode.
    pub fn exec_mode(&self) -> SpatialExecMode {
        self.exec_mode
    }

    /// Underlying sphere grid.
    pub fn grid(&self) -> &SphereGrid {
        &self.grid
    }

    /// Diffusivity `D >= 0`.
    pub fn diffusivity(&self) -> f64 {
        self.diffusivity
    }

    /// Fourth-order azimuthal rate `D / (R^2 sin(theta_mid)^2 dphi^2)` on `ring`.
    pub fn azimuth_rate(&self, ring: usize) -> f64 {
        self.rates[ring].az_rate
    }

    pub(crate) fn meridional_prefactor(&self) -> f64 {
        self.meridional_pref
    }

    /// Symmetric meridional pair conductances `(c1, c2)` where `c1` has length `N_t - 1`
    /// (nearest-neighbor ring pairs `(k, k + 1)`) and `c2` has length `N_t - 2`
    /// (distance-2 ring pairs `(i, i + 2)`).
    pub fn pair_conductances(&self) -> (&[f64], &[f64]) {
        (&self.c1, &self.c2)
    }

    /// Disclosed polar-cap, transition, and fourth-order interior ring metadata.
    pub fn transition_ring_metadata(&self) -> SphereTransitionMetadata {
        let nt = self.grid.rings();
        let np = self.grid.longitudes();
        let dt = self.grid.dtheta();
        let polar_cap_rings = [0, nt - 1];
        let mut transition_rings = Vec::new();
        let fourth_order_interior_range = if nt >= 7 {
            transition_rings.extend_from_slice(&[1, 2, nt - 3, nt - 2]);
            (3, nt - 3)
        } else if nt == 6 {
            transition_rings.extend_from_slice(&[1, 2, 3, 4]);
            (0, 0)
        } else if nt == 5 {
            transition_rings.extend_from_slice(&[1, 2, 3]);
            (0, 0)
        } else {
            (0, 0)
        };

        let polar_transition_colatitude_rad = if nt >= 6 { 3.0 * dt } else { 0.5 * PI };
        let total_area = 4.0 * PI * self.grid.radius() * self.grid.radius();
        let mut special_area = 0.0;
        for &r in &polar_cap_rings {
            special_area += self.grid.ring_area(r) * np as f64;
        }
        for &r in &transition_rings {
            special_area += self.grid.ring_area(r) * np as f64;
        }
        let transition_area_fraction = (special_area / total_area).min(1.0);

        SphereTransitionMetadata {
            rings: nt,
            polar_cap_rings,
            transition_rings,
            fourth_order_interior_range,
            polar_transition_colatitude_rad,
            transition_area_fraction,
        }
    }

    #[inline]
    fn apply_ring(&self, ring: usize, u: &[f64], ring_out: &mut [f64]) {
        let nt = self.grid.rings();
        let np = self.grid.longitudes();
        let rate = self.rates[ring];
        let start = ring * np;
        let ur = &u[start..start + np];
        let un2 = &u[if ring >= 2 { start - 2 * np } else { start }..][..np];
        let un1 = &u[if ring >= 1 { start - np } else { start }..][..np];
        let us1 = &u[if ring + 1 < nt { start + np } else { start }..][..np];
        let us2 = &u[if ring + 2 < nt { start + 2 * np } else { start }..][..np];
        let az_scale = rate.az_scale;

        match np {
            2 => {
                for j in 0..2 {
                    let c = ur[j];
                    let az = az_scale * (32.0 * (ur[1 - j] - c));
                    let th = rate.n2 * (un2[j] - c)
                        + rate.n1 * (un1[j] - c)
                        + rate.s1 * (us1[j] - c)
                        + rate.s2 * (us2[j] - c);
                    ring_out[j] = az + th;
                }
            }
            3 => {
                for j in 0..3 {
                    let c = ur[j];
                    let jm1 = (j + 2) % 3;
                    let jp1 = (j + 1) % 3;
                    let az = az_scale * (15.0 * ((ur[jm1] - c) + (ur[jp1] - c)));
                    let th = rate.n2 * (un2[j] - c)
                        + rate.n1 * (un1[j] - c)
                        + rate.s1 * (us1[j] - c)
                        + rate.s2 * (us2[j] - c);
                    ring_out[j] = az + th;
                }
            }
            4 => {
                for j in 0..4 {
                    let c = ur[j];
                    let jm1 = (j + 3) % 4;
                    let jp1 = (j + 1) % 4;
                    let jp2 = (j + 2) % 4;
                    let az =
                        az_scale * (16.0 * ((ur[jm1] - c) + (ur[jp1] - c)) - 2.0 * (ur[jp2] - c));
                    let th = rate.n2 * (un2[j] - c)
                        + rate.n1 * (un1[j] - c)
                        + rate.s1 * (us1[j] - c)
                        + rate.s2 * (us2[j] - c);
                    ring_out[j] = az + th;
                }
            }
            _ => {
                // Boundary longitudes 0, 1
                for j in 0..2 {
                    let c = ur[j];
                    let jm2 = (j + np - 2) % np;
                    let jm1 = (j + np - 1) % np;
                    let jp1 = j + 1;
                    let jp2 = j + 2;
                    let az = az_scale
                        * (16.0 * ((ur[jm1] - c) + (ur[jp1] - c))
                            - ((ur[jm2] - c) + (ur[jp2] - c)));
                    let th = rate.n2 * (un2[j] - c)
                        + rate.n1 * (un1[j] - c)
                        + rate.s1 * (us1[j] - c)
                        + rate.s2 * (us2[j] - c);
                    ring_out[j] = az + th;
                }
                // Contiguous interior longitudes 2..np-2 (zero modulo, SIMD-friendly)
                let out_int = &mut ring_out[2..np - 2];
                let um2 = &ur[0..np - 4];
                let um1 = &ur[1..np - 3];
                let u0 = &ur[2..np - 2];
                let up1 = &ur[3..np - 1];
                let up2 = &ur[4..np];
                let mn2 = &un2[2..np - 2];
                let mn1 = &un1[2..np - 2];
                let ms1 = &us1[2..np - 2];
                let ms2 = &us2[2..np - 2];
                for (dst, ((((((((&a2, &a1), &c), &b1), &b2), &v_n2), &v_n1), &v_s1), &v_s2)) in
                    out_int.iter_mut().zip(
                        um2.iter()
                            .zip(um1)
                            .zip(u0)
                            .zip(up1)
                            .zip(up2)
                            .zip(mn2)
                            .zip(mn1)
                            .zip(ms1)
                            .zip(ms2),
                    )
                {
                    let az = az_scale * (16.0 * ((a1 - c) + (b1 - c)) - ((a2 - c) + (b2 - c)));
                    let th = rate.n2 * (v_n2 - c)
                        + rate.n1 * (v_n1 - c)
                        + rate.s1 * (v_s1 - c)
                        + rate.s2 * (v_s2 - c);
                    *dst = az + th;
                }
                // Boundary longitudes np - 2, np - 1
                for j in np - 2..np {
                    let c = ur[j];
                    let jm2 = j - 2;
                    let jm1 = j - 1;
                    let jp1 = (j + 1) % np;
                    let jp2 = (j + 2) % np;
                    let az = az_scale
                        * (16.0 * ((ur[jm1] - c) + (ur[jp1] - c))
                            - ((ur[jm2] - c) + (ur[jp2] - c)));
                    let th = rate.n2 * (un2[j] - c)
                        + rate.n1 * (un1[j] - c)
                        + rate.s1 * (us1[j] - c)
                        + rate.s2 * (us2[j] - c);
                    ring_out[j] = az + th;
                }
            }
        }
    }

    fn apply_unchecked(&self, u: &[f64], out: &mut [f64]) {
        let np = self.grid.longitudes();
        if self.exec_mode.should_parallelize(self.grid.count()) {
            out.par_chunks_exact_mut(np)
                .enumerate()
                .for_each(|(ring, ring_out)| {
                    self.apply_ring(ring, u, ring_out);
                });
        } else {
            for (ring, ring_out) in out.chunks_exact_mut(np).enumerate() {
                self.apply_ring(ring, u, ring_out);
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
            let th_diag = -(rate.n2 + rate.n1 + rate.s1 + rate.s2);
            let az = rate.az_scale;
            let row = match np {
                2 => [
                    th_diag - 32.0 * az,
                    32.0 * az,
                    0.0,
                    0.0,
                    0.0,
                    rate.n2,
                    rate.n1,
                    rate.s1,
                    rate.s2,
                ],
                3 => [
                    th_diag - 30.0 * az,
                    15.0 * az,
                    15.0 * az,
                    0.0,
                    0.0,
                    rate.n2,
                    rate.n1,
                    rate.s1,
                    rate.s2,
                ],
                4 => [
                    th_diag - 30.0 * az,
                    16.0 * az,
                    16.0 * az,
                    -2.0 * az,
                    0.0,
                    rate.n2,
                    rate.n1,
                    rate.s1,
                    rate.s2,
                ],
                _ => [
                    th_diag - 30.0 * az,
                    -az,
                    16.0 * az,
                    16.0 * az,
                    -az,
                    rate.n2,
                    rate.n1,
                    rate.s1,
                    rate.s2,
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
