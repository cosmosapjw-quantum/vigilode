//! Opt-in fourth-order across-pole latitude-longitude sphere Laplacian and
//! zero-Krylov separable Fourier-meridional stage client (`RL-N8`).
//!
//! Uses great-circle across-pole continuation `u(-theta, phi) = u(theta, phi + pi)`
//! and `u(pi + theta, phi) = u(pi - theta, phi + pi)` on a cell-centered sphere
//! grid (`nlat >= 4`, `nlon >= 4` even), yielding uniform fourth-order truncation
//! accuracy in the maximum norm everywhere on the sphere including polar caps.
//!
//! Because across-pole continuation shifts longitude by `pi`, each azimuthal
//! Fourier mode `m` decouples cleanly with across-pole parity `(-1)^m`, reducing
//! `(alpha * I - D * L) x = b` to `nlon / 2 + 1` real five-diagonal `nlat x nlat`
//! banded linear systems solved directly with zero Krylov iterations.

use std::f64::consts::PI;
use std::sync::Arc;

use rodas5p_core::{CoreError, CoreResult, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, StageLinearSystem,
    integrate_rodas5p_fast_client_observed_with_atol,
};
use rustfft::{Fft, FftPlanner, num_complex::Complex};
use serde::Serialize;

use crate::{Atol, Options};

fn invalid(msg: &str) -> CoreError {
    CoreError::InvalidInput(format!("sphere_across_pole: {msg}"))
}

/// Per-ring meridional and azimuthal fourth-order stencil weights.
#[derive(Clone, Copy, Debug)]
struct RingStencil {
    w_m2: f64,
    w_m1: f64,
    w_0: f64,
    w_p1: f64,
    w_p2: f64,
    az: f64,
    pref_sin2_inv: f64,
}

/// Fourth-order across-pole Laplace-Beltrami operator `D * Delta_S` on a
/// cell-centered latitude-longitude grid (`nlat >= 4`, `nlon >= 4` even).
#[derive(Clone, Debug)]
pub struct SphereAcrossPole4 {
    nlat: usize,
    nlon: usize,
    radius: f64,
    diffusivity: f64,
    dtheta: f64,
    dphi: f64,
    areas: Vec<f64>,
    stencils: Vec<RingStencil>,
}

impl SphereAcrossPole4 {
    /// Construct a new fourth-order across-pole sphere Laplacian.
    pub fn new(nlat: usize, nlon: usize, radius: f64, diffusivity: f64) -> CoreResult<Self> {
        if nlat < 4 {
            return Err(invalid("nlat must be >= 4 for radius-2 centered stencils"));
        }
        if nlon < 4 || !nlon.is_multiple_of(2) {
            return Err(invalid(
                "nlon must be even and >= 4 for across-pole continuation",
            ));
        }
        if !radius.is_finite() || radius <= 0.0 {
            return Err(invalid("radius must be finite and positive"));
        }
        if !diffusivity.is_finite() || diffusivity < 0.0 {
            return Err(invalid("diffusivity must be finite and nonnegative"));
        }
        let dtheta = PI / nlat as f64;
        let dphi = 2.0 * PI / nlon as f64;
        let pref = diffusivity / (radius * radius);
        let c2 = 1.0 / (12.0 * dtheta * dtheta);
        let c1_base = 1.0 / (12.0 * dtheta);
        let az_denom = 12.0 * dphi * dphi;

        let mut areas = Vec::with_capacity(nlat);
        let mut stencils = Vec::with_capacity(nlat);
        for i in 0..nlat {
            let theta = (i as f64 + 0.5) * dtheta;
            let sin_th = theta.sin();
            let cos_th = theta.cos();
            let cot_th = cos_th / sin_th;
            let area = (radius * (0.5 * dtheta).sin()) * (radius * dphi) * (2.0 * sin_th);
            areas.push(area);

            let c1 = cot_th * c1_base;
            let pref_sin2_inv = pref / (sin_th * sin_th);
            stencils.push(RingStencil {
                w_m2: (-c2 + c1) * pref,
                w_m1: (16.0 * c2 - 8.0 * c1) * pref,
                w_0: (-30.0 * c2) * pref,
                w_p1: (16.0 * c2 + 8.0 * c1) * pref,
                w_p2: (-c2 - c1) * pref,
                az: pref_sin2_inv / az_denom,
                pref_sin2_inv,
            });
        }
        Ok(Self {
            nlat,
            nlon,
            radius,
            diffusivity,
            dtheta,
            dphi,
            areas,
            stencils,
        })
    }

    /// Number of colatitude rings.
    pub fn nlat(&self) -> usize {
        self.nlat
    }

    /// Number of longitude cells per ring.
    pub fn nlon(&self) -> usize {
        self.nlon
    }

    /// Sphere radius.
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// Diffusion coefficient.
    pub fn diffusivity(&self) -> f64 {
        self.diffusivity
    }

    /// Total number of grid cells (`nlat * nlon`).
    pub fn len(&self) -> usize {
        self.nlat * self.nlon
    }

    /// Whether the grid has zero cells (always false for valid grids).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Cell centre `(theta, phi)` matching `SphereGrid::centre`.
    pub fn centre(&self, cell: usize) -> (f64, f64) {
        let i = cell / self.nlon;
        let j = cell % self.nlon;
        ((i as f64 + 0.5) * self.dtheta, (j as f64 + 0.5) * self.dphi)
    }

    /// Exact spherical ring area for ring `i`, matching `SphereGrid::ring_area`.
    pub fn ring_area(&self, ring: usize) -> f64 {
        self.areas[ring]
    }

    /// Exact cell area weights vector of length `nlat * nlon`.
    pub fn area_weights(&self) -> Vec<f64> {
        let mut w = Vec::with_capacity(self.len());
        for i in 0..self.nlat {
            let a = self.areas[i];
            for _ in 0..self.nlon {
                w.push(a);
            }
        }
        w
    }

    /// Apply `D * Delta_S u` into `out` with zero heap allocations.
    pub fn apply_into(&self, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.len();
        if u.len() != n || out.len() != n {
            return Err(invalid("state/output length mismatch"));
        }
        let nlat = self.nlat;
        let nlon = self.nlon;
        let half = nlon / 2;

        for (i, st) in self.stencils.iter().enumerate() {
            let row = i * nlon;
            let (row_m2, flip_m2) = match i {
                0 => (nlon, true),
                1 => (0, true),
                _ => ((i - 2) * nlon, false),
            };
            let (row_m1, flip_m1) = if i == 0 {
                (0, true)
            } else {
                ((i - 1) * nlon, false)
            };
            let (row_p1, flip_p1) = if i + 1 == nlat {
                ((nlat - 1) * nlon, true)
            } else {
                ((i + 1) * nlon, false)
            };
            let (row_p2, flip_p2) = if i + 2 == nlat {
                ((nlat - 1) * nlon, true)
            } else if i + 1 == nlat {
                ((nlat - 2) * nlon, true)
            } else {
                ((i + 2) * nlon, false)
            };

            for j in 0..nlon {
                let j_opp = if j < half { j + half } else { j - half };
                let jm2 = if j >= 2 { j - 2 } else { j + nlon - 2 };
                let jm1 = if j >= 1 { j - 1 } else { nlon - 1 };
                let jp1 = if j + 1 < nlon { j + 1 } else { 0 };
                let jp2 = if j + 2 < nlon { j + 2 } else { j + 2 - nlon };

                let um2 = u[row_m2 + if flip_m2 { j_opp } else { j }];
                let um1 = u[row_m1 + if flip_m1 { j_opp } else { j }];
                let u0 = u[row + j];
                let up1 = u[row_p1 + if flip_p1 { j_opp } else { j }];
                let up2 = u[row_p2 + if flip_p2 { j_opp } else { j }];

                let mer =
                    st.w_m2 * um2 + st.w_m1 * um1 + st.w_0 * u0 + st.w_p1 * up1 + st.w_p2 * up2;
                let azi = st.az
                    * (-u[row + jm2] + 16.0 * u[row + jm1] - 30.0 * u0 + 16.0 * u[row + jp1]
                        - u[row + jp2]);
                out[row + j] = mer + azi;
            }
        }
        Ok(())
    }
}

/// Real banded LU storage for `kl = 2`, `ku = 2` (`ldab = 7` rows per column:
/// `2 * kl + ku + 1 = 7`, LAPACK `dgbtrf` convention `band[col * 7 + (kl + ku + row - col)]`).
const KL: usize = 2;
const KU: usize = 2;
const LDAB: usize = 2 * KL + KU + 1; // 7

#[inline]
fn band_idx(col: usize, row: usize) -> usize {
    col * LDAB + (KL + KU + row - col)
}

fn dgbtrf_kl2_ku2(n: usize, ab: &mut [f64], ipiv: &mut [usize]) -> CoreResult<()> {
    for k in 0..n {
        let max_row = (k + KL).min(n - 1);
        let mut piv_row = k;
        let mut piv_val = ab[band_idx(k, k)].abs();
        for r in (k + 1)..=max_row {
            let v = ab[band_idx(k, r)].abs();
            if v > piv_val {
                piv_val = v;
                piv_row = r;
            }
        }
        if !piv_val.is_finite() || piv_val <= 1.0e-300 {
            return Err(CoreError::LinearSolve(
                "singular five-diagonal meridional mode system".into(),
            ));
        }
        ipiv[k] = piv_row;
        let max_col = (k + KL + KU).min(n - 1);
        if piv_row != k {
            for j in k..=max_col {
                ab.swap(band_idx(j, k), band_idx(j, piv_row));
            }
        }
        let inv_piv = 1.0 / ab[band_idx(k, k)];
        for r in (k + 1)..=max_row {
            let factor = ab[band_idx(k, r)] * inv_piv;
            ab[band_idx(k, r)] = factor;
            for j in (k + 1)..=max_col {
                let ukj = ab[band_idx(j, k)];
                if ukj != 0.0 {
                    ab[band_idx(j, r)] -= factor * ukj;
                }
            }
        }
    }
    Ok(())
}

fn dgbtrs_kl2_ku2(n: usize, ab: &[f64], ipiv: &[usize], x: &mut [f64]) {
    for (k, &piv) in ipiv.iter().enumerate().take(n) {
        if piv != k {
            x.swap(k, piv);
        }
        let max_row = (k + KL).min(n - 1);
        let xk = x[k];
        for r in (k + 1)..=max_row {
            x[r] -= ab[band_idx(k, r)] * xk;
        }
    }
    for k in (0..n).rev() {
        let max_col = (k + KL + KU).min(n - 1);
        let mut s = x[k];
        for j in (k + 1)..=max_col {
            s -= ab[band_idx(j, k)] * x[j];
        }
        x[k] = s / ab[band_idx(k, k)];
    }
}

/// Zero-Krylov separable direct `StageLinearSystem` for [`SphereAcrossPole4`].
///
/// Uses 1D `rustfft` along longitude and exact five-diagonal banded LU along
/// colatitude for each independent azimuthal Fourier mode `m = 0..=nlon/2`.
pub struct SphereAcrossPoleStageClient {
    op: SphereAcrossPole4,
    fft_fwd: Arc<dyn Fft<f64>>,
    fft_inv: Arc<dyn Fft<f64>>,
    az_eigs: Vec<f64>,
    lu_modes: Vec<f64>,
    ipiv_modes: Vec<usize>,
    last_alpha: Option<f64>,
    fft_scratch: Vec<Complex<f64>>,
    ring_buf: Vec<Complex<f64>>,
    spec_grid: Vec<Complex<f64>>,
    rhs_re: Vec<f64>,
    rhs_im: Vec<f64>,
}

impl SphereAcrossPoleStageClient {
    /// Allocate the separable FFT + five-diagonal banded LU workspace once.
    pub fn new(op: SphereAcrossPole4) -> CoreResult<Self> {
        let nlat = op.nlat;
        let nlon = op.nlon;
        let n_modes = nlon / 2 + 1;
        let mut planner = FftPlanner::<f64>::new();
        let fft_fwd = planner.plan_fft_forward(nlon);
        let fft_inv = planner.plan_fft_inverse(nlon);
        let scratch_len = fft_fwd
            .get_inplace_scratch_len()
            .max(fft_inv.get_inplace_scratch_len());

        let mut az_eigs = Vec::with_capacity(n_modes);
        for m in 0..n_modes {
            let ang = m as f64 * op.dphi;
            let lam = (16.0 * ang.cos() - (2.0 * ang).cos() - 15.0) / (6.0 * op.dphi * op.dphi);
            az_eigs.push(lam);
        }

        Ok(Self {
            op,
            fft_fwd,
            fft_inv,
            az_eigs,
            lu_modes: vec![0.0; n_modes * nlat * LDAB],
            ipiv_modes: vec![0; n_modes * nlat],
            last_alpha: None,
            fft_scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            ring_buf: vec![Complex::new(0.0, 0.0); nlon],
            spec_grid: vec![Complex::new(0.0, 0.0); nlat * nlon],
            rhs_re: vec![0.0; nlat],
            rhs_im: vec![0.0; nlat],
        })
    }

    /// Factor `alpha * I - D * L` across all `nlon / 2 + 1` azimuthal modes.
    pub fn factor_shift(&mut self, alpha: f64) -> CoreResult<()> {
        if !alpha.is_finite() || alpha <= 0.0 {
            return Err(CoreError::LinearSolve(
                "sphere across-pole stage shift must be positive finite".into(),
            ));
        }
        if self.last_alpha == Some(alpha) {
            return Ok(());
        }
        let nlat = self.op.nlat;
        let n_modes = self.op.nlon / 2 + 1;
        let mode_stride = nlat * LDAB;

        for m in 0..n_modes {
            let s_m = if m % 2 == 0 { 1.0 } else { -1.0 };
            let lam_phi = self.az_eigs[m];
            let ab = &mut self.lu_modes[m * mode_stride..(m + 1) * mode_stride];
            ab.fill(0.0);

            for (i, st) in self.op.stencils.iter().enumerate() {
                let mut add = |col: usize, val: f64| {
                    ab[band_idx(col, i)] += val;
                };
                // Diagonal: alpha - w_0 - pref_sin2_inv * lam_phi
                add(i, alpha - st.w_0 - st.pref_sin2_inv * lam_phi);
                // i - 2
                match i {
                    0 => add(1, -s_m * st.w_m2),
                    1 => add(0, -s_m * st.w_m2),
                    _ => add(i - 2, -st.w_m2),
                }
                // i - 1
                if i == 0 {
                    add(0, -s_m * st.w_m1);
                } else {
                    add(i - 1, -st.w_m1);
                }
                // i + 1
                if i + 1 == nlat {
                    add(nlat - 1, -s_m * st.w_p1);
                } else {
                    add(i + 1, -st.w_p1);
                }
                // i + 2
                if i + 2 == nlat {
                    add(nlat - 1, -s_m * st.w_p2);
                } else if i + 1 == nlat {
                    add(nlat - 2, -s_m * st.w_p2);
                } else {
                    add(i + 2, -st.w_p2);
                }
            }
            let ipiv = &mut self.ipiv_modes[m * nlat..(m + 1) * nlat];
            dgbtrf_kl2_ku2(nlat, ab, ipiv)?;
        }
        self.last_alpha = Some(alpha);
        Ok(())
    }

    /// Solve `(alpha * I - D * L) x = b` directly with zero Krylov iterations.
    pub fn solve_direct(&mut self, b: &[f64], x: &mut [f64]) -> CoreResult<()> {
        let n = self.op.len();
        if b.len() != n || x.len() != n {
            return Err(invalid("solve vector length mismatch"));
        }
        x.copy_from_slice(b);
        self.solve_direct_in_place(x)
    }

    /// Solve `(alpha * I - D * L) x = b` in place with zero Krylov iterations
    /// and zero heap allocations.
    pub fn solve_direct_in_place(&mut self, bx: &mut [f64]) -> CoreResult<()> {
        if self.last_alpha.is_none() {
            return Err(CoreError::LinearSolve(
                "factor_shift must be called before solve".into(),
            ));
        }
        let nlat = self.op.nlat;
        let nlon = self.op.nlon;
        if bx.len() != nlat * nlon {
            return Err(invalid("in-place vector length mismatch"));
        }
        let n_modes = nlon / 2 + 1;
        let mode_stride = nlat * LDAB;

        // Forward 1D FFT along longitude for each ring.
        for i in 0..nlat {
            let row = i * nlon;
            for j in 0..nlon {
                self.ring_buf[j] = Complex::new(bx[row + j], 0.0);
            }
            self.fft_fwd
                .process_with_scratch(&mut self.ring_buf, &mut self.fft_scratch);
            self.spec_grid[row..row + nlon].copy_from_slice(&self.ring_buf);
        }

        // Solve decoupled real 5-diagonal system per mode m = 0..=nlon/2.
        for m in 0..n_modes {
            let ab = &self.lu_modes[m * mode_stride..(m + 1) * mode_stride];
            let ipiv = &self.ipiv_modes[m * nlat..(m + 1) * nlat];
            for i in 0..nlat {
                let c = self.spec_grid[i * nlon + m];
                self.rhs_re[i] = c.re;
                self.rhs_im[i] = c.im;
            }
            dgbtrs_kl2_ku2(nlat, ab, ipiv, &mut self.rhs_re);
            let imag_needed = m > 0 && m * 2 < nlon;
            if imag_needed {
                dgbtrs_kl2_ku2(nlat, ab, ipiv, &mut self.rhs_im);
            } else {
                self.rhs_im.fill(0.0);
            }
            let conj_m = if imag_needed { Some(nlon - m) } else { None };
            for i in 0..nlat {
                let row = i * nlon;
                let sol = Complex::new(self.rhs_re[i], self.rhs_im[i]);
                self.spec_grid[row + m] = sol;
                if let Some(cm) = conj_m {
                    self.spec_grid[row + cm] = sol.conj();
                }
            }
        }

        // Inverse 1D FFT along longitude for each ring.
        let inv_scale = 1.0 / nlon as f64;
        for i in 0..nlat {
            let row = i * nlon;
            self.ring_buf
                .copy_from_slice(&self.spec_grid[row..row + nlon]);
            self.fft_inv
                .process_with_scratch(&mut self.ring_buf, &mut self.fft_scratch);
            for j in 0..nlon {
                bx[row + j] = self.ring_buf[j].re * inv_scale;
            }
        }
        Ok(())
    }
}

impl StageLinearSystem for SphereAcrossPoleStageClient {
    fn dimension(&self) -> usize {
        self.op.len()
    }

    fn linearize(
        &mut self,
        _problem: &OdeProblem,
        _t: f64,
        _y: &[f64],
        _counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        Ok(())
    }

    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        counters.direct_factorizations += 1;
        self.factor_shift(inv_h_gamma)
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        counters.direct_solve_calls += 1;
        self.solve_direct_in_place(b)
    }
}

/// Summary result of an end-to-end RODAS5P diffusion solve with [`SphereAcrossPole4`].
#[derive(Clone, Debug, Serialize)]
pub struct SphereAcrossPoleRun {
    /// Whether integration reached `span.1`.
    pub success: bool,
    /// Final state at `span.1`.
    pub final_state: Vec<f64>,
    /// Number of accepted RODAS5P steps.
    pub accepted_steps: u64,
    /// Number of rejected RODAS5P steps.
    pub rejected_steps: u64,
    /// RHS evaluations.
    pub rhs_calls: u64,
    /// Direct separable mode factorizations.
    pub factorizations: u64,
    /// Direct stage linear solves.
    pub linear_solves: u64,
    /// Krylov iterations (always `0` for the exact separable direct solver).
    pub krylov_iterations: u64,
}

/// Integrate pure linear sphere diffusion `u_t = D Delta_S u` with protected
/// RODAS5P backed by the zero-Krylov separable [`SphereAcrossPoleStageClient`].
pub fn solve_sphere_across_pole_diffusion(
    op: &SphereAcrossPole4,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
) -> CoreResult<SphereAcrossPoleRun> {
    let n = op.len();
    if y0.len() != n {
        return Err(invalid("y0 length mismatch"));
    }
    let atol = match &options.atol {
        Atol::Scalar(v) => vec![*v; n],
        Atol::Vector(v) => v.clone(),
    };
    let op_rhs = op.clone();
    let op_jvp = op.clone();
    let ode = OdeProblem::new(
        "sphere-across-pole-4",
        n,
        Arc::new(move |_t: f64, y: &[f64], dy: &mut [f64]| op_rhs.apply_into(y, dy)),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], jv: &mut [f64]| op_jvp.apply_into(v, jv),
        )),
        None,
        true,
        None,
        None,
    )?;
    let adaptive = AdaptiveStepConfig {
        rtol: options.rtol,
        atol: atol[0],
        initial_step: if options.h0 > 0.0 {
            options.h0
        } else {
            1.0e-3_f64.min((span.1 - span.0) * 0.1)
        },
        max_attempts: options.max_steps,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![span.0, span.1])?;
    let client = SphereAcrossPoleStageClient::new(op.clone())?;
    let (res, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &ode,
        Box::new(client),
        span,
        y0,
        &adaptive,
        &schedule,
        &atol,
    )?;
    let final_state = res.observed.y.last().cloned().unwrap_or_default();
    let c = res.observed.counters;
    Ok(SphereAcrossPoleRun {
        success: res.observed.success,
        final_state,
        accepted_steps: c.accepted_steps,
        rejected_steps: c.rejected_steps,
        rhs_calls: c.rhs_calls,
        factorizations: c.direct_factorizations,
        linear_solves: c.linear_solves,
        krylov_iterations: c.linear_iterations,
    })
}
