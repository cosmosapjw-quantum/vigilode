//! D2: Reproduce the 5 failure modes of S24 `polar` (polar-ring pulse negativity,
//! longitude-seam mismatch, visible out-of-band vs grid-invisible aliases, smooth+sharp
//! negativity, and cell-average O(h^2) loss) without modifying S24, and wrap it behind
//! `GuardedPolarGrid` enforcing explicit input contracts.
//! Note: grid-invisible aliases are honestly flagged `AliasUnobservableOnGrid`;
//! detection is never promised.

use std::f64::consts::{PI, SQRT_2};

use crate::d1_sphere_barrier::{y32_exact_cell_avg, y32_field};
use rodas5p_integrators::mol::SphereGrid;

fn idx(l: usize, m: usize) -> usize {
    l * (l + 1) / 2 + m
}

fn legendre_poly(n: usize, x: f64) -> (f64, f64) {
    let (mut a, mut b) = (0.0, 1.0);
    for k in 1..=n {
        let j = k as f64;
        (a, b) = (b, ((2.0 * j - 1.0) * x * b - (j - 1.0) * a) / j);
    }
    (b, n as f64 * (a - x * b) / ((1.0 - x) * (1.0 + x)))
}

fn gauss_legendre(n: usize) -> Result<(Vec<f64>, Vec<f64>), &'static str> {
    let mut mu = vec![0.0; n];
    let mut weights = vec![0.0; n];
    for i in 0..n.div_ceil(2) {
        let mut x = (PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut ok = false;
        for _ in 0..32 {
            let (p, dp) = legendre_poly(n, x);
            let dx = p / dp;
            x -= dx;
            if dx.abs() <= 4.0 * f64::EPSILON {
                ok = true;
                break;
            }
        }
        if !ok || !x.is_finite() || x.abs() >= 1.0 {
            return Err("Gauss root failure");
        }
        let j = n - 1 - i;
        if i == j {
            x = 0.0;
        }
        let dp = legendre_poly(n, x).1;
        let w = 1.0 / ((1.0 - x) * (1.0 + x) * dp * dp);
        mu[i] = x;
        mu[j] = -x;
        weights[i] = w;
        weights[j] = w;
    }
    Ok((mu, weights))
}

fn p_table(top: usize, x: f64) -> Vec<f64> {
    let mut p = vec![0.0; idx(top + 1, 0)];
    p[0] = 1.0;
    let sin_theta = ((1.0 - x) * (1.0 + x)).sqrt();
    for m in 0..=top {
        let a = m as f64;
        if m > 0 {
            p[idx(m, m)] = -((2.0 * a + 1.0) / (2.0 * a)).sqrt() * sin_theta * p[idx(m - 1, m - 1)];
        }
        if m < top {
            let mut prev = (2.0 * a + 3.0).sqrt();
            p[idx(m + 1, m)] = x * prev * p[idx(m, m)];
            for l in (m + 2)..=top {
                let b = l as f64;
                let fac = ((4.0 * b * b - 1.0) / ((b - a) * (b + a))).sqrt();
                p[idx(l, m)] = fac * (x * p[idx(l - 1, m)] - p[idx(l - 2, m)] / prev);
                prev = fac;
            }
        }
    }
    p
}

fn fourier(top: usize, phi: f64) -> Vec<[f64; 2]> {
    let mut f = vec![[1.0, 0.0]; top + 1];
    for (m, y) in f.iter_mut().enumerate().skip(1) {
        let (s, c) = (m as f64 * phi).sin_cos();
        *y = [SQRT_2 * c, SQRT_2 * s];
    }
    f
}

/// Faithful S24 polar kernel (read-only mirror of `physics_s24/polar.rs`).
pub struct S24Polar {
    top: usize,
    mu: Vec<f64>,
    phi: Vec<f64>,
    weights: Vec<f64>,
}

impl S24Polar {
    pub fn new(n_mu: usize, n_phi: usize, lmax: usize) -> Result<Self, &'static str> {
        if lmax > 128 || n_mu > 512 || n_phi > 2048 {
            return Err("outside resource contract");
        }
        if n_mu <= lmax || n_phi <= 2 * lmax {
            return Err("under-resolved declared band");
        }
        let (mu, weights) = gauss_legendre(n_mu)?;
        let phi = (0..n_phi)
            .map(|j| 2.0 * PI * (j as f64 + 0.5) / n_phi as f64)
            .collect();
        Ok(Self {
            top: lmax,
            mu,
            phi,
            weights,
        })
    }

    pub fn midpoint_mu(&self) -> Vec<f64> {
        let n = self.mu.len() as f64;
        (0..self.mu.len())
            .map(|i| (PI * (i as f64 + 0.5) / n).cos())
            .collect()
    }

    pub fn analyze_midpoints(&self, values: &[f64]) -> Result<Vec<[f64; 2]>, &'static str> {
        let n = self.mu.len();
        let p = self.phi.len();
        if !p.is_multiple_of(2) {
            return Err("need antipodal longitude pairs");
        }
        let k = self.top + 1;
        let basis = |theta: f64| -> Vec<[f64; 2]> {
            (0..k)
                .map(|d| {
                    let (s, c) = (d as f64 * theta).sin_cos();
                    [c, s]
                })
                .collect()
        };
        let src: Vec<_> = (0..n)
            .map(|i| basis(PI * (i as f64 + 0.5) / n as f64))
            .collect();
        let dst: Vec<_> = self.mu.iter().map(|x| basis(x.acos())).collect();
        let mut gauss = vec![0.0; n * p];
        let mut sums = vec![[0.0; 2]; k];
        for j in 0..p / 2 {
            sums.fill([0.0; 2]);
            for (row, t) in values.chunks_exact(p).zip(&src) {
                let even = 0.5 * row[j] + 0.5 * row[j + p / 2];
                let odd = 0.5 * row[j] - 0.5 * row[j + p / 2];
                for (b, &[c, s]) in sums.iter_mut().zip(t) {
                    b[0] += even * c;
                    b[1] += odd * s;
                }
            }
            sums[0][0] *= 0.5;
            let scale = 2.0 / n as f64;
            for (row, t) in gauss.chunks_exact_mut(p).zip(&dst) {
                let (mut even, mut odd) = (0.0, 0.0);
                for (b, &[c, s]) in sums.iter().zip(t) {
                    even += b[0] * c;
                    odd += b[1] * s;
                }
                row[j] = scale * (even + odd);
                row[j + p / 2] = scale * (even - odd);
            }
        }
        self.analyze(&gauss)
    }

    pub fn analyze(&self, values: &[f64]) -> Result<Vec<[f64; 2]>, &'static str> {
        let k = self.top;
        let n = self.phi.len();
        let mut coeff = vec![[0.0, 0.0]; idx(k + 1, 0)];
        let trig: Vec<_> = self.phi.iter().map(|&t| fourier(k, t)).collect();
        for (i, row) in values.chunks_exact(n).enumerate() {
            let p = p_table(k, self.mu[i]);
            let mut band = vec![[0.0, 0.0]; k + 1];
            for (&v, f) in row.iter().zip(&trig) {
                for (b, y) in band.iter_mut().zip(f) {
                    b[0] += v * y[0];
                    b[1] += v * y[1];
                }
            }
            for (m, b) in band.iter().enumerate() {
                for l in m..=k {
                    let a = idx(l, m);
                    let u = p[a] * self.weights[i] / n as f64;
                    coeff[a][0] += u * b[0];
                    coeff[a][1] += u * b[1];
                }
            }
        }
        Ok(coeff)
    }

    pub fn synthesize(&self, coeff: &[[f64; 2]], mu: &[f64], phi: &[f64], tau: f64) -> Vec<f64> {
        let k = self.top;
        let trig: Vec<_> = phi.iter().map(|&t| fourier(k, t)).collect();
        let decay: Vec<_> = (0..=k)
            .map(|l| (-tau * (l * (l + 1)) as f64).exp())
            .collect();
        let mut out = Vec::with_capacity(mu.len() * phi.len());
        for &x in mu {
            let p = p_table(k, x);
            let mut band = vec![[0.0, 0.0]; k + 1];
            for (m, b) in band.iter_mut().enumerate() {
                for (l, &d) in decay.iter().enumerate().skip(m) {
                    let j = idx(l, m);
                    let u = p[j] * d;
                    b[0] += u * coeff[j][0];
                    b[1] += u * coeff[j][1];
                }
            }
            for f in &trig {
                out.push(
                    band.iter()
                        .zip(f)
                        .map(|(b, a)| b[0] * a[0] + b[1] * a[1])
                        .sum(),
                );
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SamplingKind {
    PointMidpoints,
    PointGauss,
    CellAverages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LongitudeAlignment {
    HalfCellMidpoint,
    SeamAlignedZero,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandwidthClaim {
    DeclaredVerified(usize),
    Unasserted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignContract {
    SignedAllowed,
    NonnegativeRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolarContractError {
    CellAveragesNotSupported,
    LongitudeSeamMismatch,
    BandwidthNotDeclared,
    PositivityNotGuaranteed,
    UnderResolvedDeclaredBand,
    OddLongitudeCount,
    GridInitFailed,
}

impl PolarContractError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CellAveragesNotSupported => "cell_averages_not_supported",
            Self::LongitudeSeamMismatch => "longitude_seam_mismatch",
            Self::BandwidthNotDeclared => "bandwidth_not_declared",
            Self::PositivityNotGuaranteed => "positivity_not_guaranteed",
            Self::UnderResolvedDeclaredBand => "under_resolved_declared_band",
            Self::OddLongitudeCount => "odd_longitude_count",
            Self::GridInitFailed => "grid_init_failed",
        }
    }
}

/// Guarded wrapper over S24 polar enforcing explicit input contracts.
/// Note: grid-invisible aliases (`P_N`, `cos(N theta)`, `cos((M+m) phi)`) remain
/// `AliasUnobservableOnGrid` and are never claimed to be detectable.
pub struct GuardedPolarGrid {
    inner: S24Polar,
    pub sampling: SamplingKind,
    pub alias_unobservable_on_grid: bool,
}

impl GuardedPolarGrid {
    pub fn new(
        n_mu: usize,
        n_phi: usize,
        sampling: SamplingKind,
        lon_align: LongitudeAlignment,
        band: BandwidthClaim,
        sign: SignContract,
    ) -> Result<Self, PolarContractError> {
        if sampling == SamplingKind::CellAverages {
            return Err(PolarContractError::CellAveragesNotSupported);
        }
        if lon_align == LongitudeAlignment::SeamAlignedZero {
            return Err(PolarContractError::LongitudeSeamMismatch);
        }
        if sign == SignContract::NonnegativeRequired {
            return Err(PolarContractError::PositivityNotGuaranteed);
        }
        let lmax = match band {
            BandwidthClaim::DeclaredVerified(l) => l,
            BandwidthClaim::Unasserted => return Err(PolarContractError::BandwidthNotDeclared),
        };
        if n_mu <= lmax || n_phi <= 2 * lmax {
            return Err(PolarContractError::UnderResolvedDeclaredBand);
        }
        if sampling == SamplingKind::PointMidpoints && !n_phi.is_multiple_of(2) {
            return Err(PolarContractError::OddLongitudeCount);
        }
        let inner = S24Polar::new(n_mu, n_phi, lmax).map_err(|_| PolarContractError::GridInitFailed)?;
        Ok(Self {
            inner,
            sampling,
            alias_unobservable_on_grid: true,
        })
    }

    pub fn analyze_and_evolve(&self, values: &[f64], tau: f64) -> Result<Vec<f64>, &'static str> {
        let (mu_out, coeff) = match self.sampling {
            SamplingKind::PointMidpoints => (self.inner.midpoint_mu(), self.inner.analyze_midpoints(values)?),
            SamplingKind::PointGauss => (self.inner.mu.clone(), self.inner.analyze(values)?),
            SamplingKind::CellAverages => return Err("cell averages blocked"),
        };
        Ok(self.inner.synthesize(&coeff, &mu_out, &self.inner.phi, tau))
    }
}

fn legendre_p(n: usize, x: f64) -> f64 {
    if n == 0 {
        return 1.0;
    }
    if n == 1 {
        return x;
    }
    let (mut p0, mut p1) = (1.0, x);
    for k in 1..n {
        let kf = k as f64;
        let p2 = ((2.0 * kf + 1.0) * x * p1 - kf * p0) / (kf + 1.0);
        p0 = p1;
        p1 = p2;
    }
    p1
}

pub fn run_cli() {
    let (n_mu, n_phi, lmax) = (16usize, 32usize, 12usize);
    let pol = S24Polar::new(n_mu, n_phi, lmax).unwrap();
    let mu_mid = pol.midpoint_mu();
    println!("failure_mode,observable_status,min_val,max_residual,detail");

    // 1. Polar-ring pulse negativity
    let mut pulse = vec![0.0; n_mu * n_phi];
    pulse[0] = 1.0;
    let cp = pol.analyze_midpoints(&pulse).unwrap();
    let rec_p = pol.synthesize(&cp, &mu_mid, &pol.phi, 0.0);
    let min_p = rec_p.iter().copied().fold(f64::INFINITY, f64::min);
    let res_p = pulse.iter().zip(&rec_p).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    println!("polar_ring_pulse,detectable_nonneg_violation,{min_p:.17e},{res_p:.17e},ring0_j0_impulse");

    // 2. Longitude seam mismatch (field sampled at phi=2pi*j/M fed as midpoint)
    let phi_seam: Vec<f64> = (0..n_phi).map(|j| 2.0 * PI * j as f64 / n_phi as f64).collect();
    let mut seam_in = Vec::with_capacity(n_mu * n_phi);
    let mut mid_true = Vec::with_capacity(n_mu * n_phi);
    for &x in &mu_mid {
        let st = (1.0 - x * x).sqrt();
        for j in 0..n_phi {
            seam_in.push(st * phi_seam[j].cos());
            mid_true.push(st * pol.phi[j].cos());
        }
    }
    let cs = pol.analyze_midpoints(&seam_in).unwrap();
    let rec_s = pol.synthesize(&cs, &mu_mid, &pol.phi, 0.0);
    let seam_err = rec_s.iter().zip(&mid_true).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    println!("longitude_seam_mismatch,silent_phase_shift,0.0,{seam_err:.17e},half_cell_dphi_shift");

    // 3a. Visible out-of-band (l=14 > lmax=12, < n_mu=16)
    let mut oob = Vec::with_capacity(n_mu * n_phi);
    for &x in &mu_mid {
        let v = legendre_p(14, x);
        for _ in 0..n_phi {
            oob.push(v);
        }
    }
    let coob = pol.analyze_midpoints(&oob).unwrap();
    let rec_oob = pol.synthesize(&coob, &mu_mid, &pol.phi, 0.0);
    let res_oob = oob.iter().zip(&rec_oob).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    println!("out_of_band_l14,detectable_residual,0.0,{res_oob:.17e},l14_gt_lmax12");

    // 3b. Invisible alias on Gauss grid: P_{n_mu}(mu) = 0 at Gauss roots
    let mut alias_gl = Vec::with_capacity(n_mu * n_phi);
    for &x in &pol.mu {
        let v = legendre_p(n_mu, x);
        for _ in 0..n_phi {
            alias_gl.push(v);
        }
    }
    let cgl = pol.analyze(&alias_gl).unwrap();
    let rec_gl = pol.synthesize(&cgl, &pol.mu, &pol.phi, 0.0);
    let res_gl = alias_gl.iter().zip(&rec_gl).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    println!("alias_gauss_P16,AliasUnobservableOnGrid,0.0,{res_gl:.17e},vanishes_at_gauss_nodes");

    // 3c. Invisible alias on midpoint grid: cos(n_mu * theta) = 0 at midpoint nodes
    let mut alias_mid = Vec::with_capacity(n_mu * n_phi);
    for i in 0..n_mu {
        let v = (n_mu as f64 * PI * (i as f64 + 0.5) / n_mu as f64).cos();
        for _ in 0..n_phi {
            alias_mid.push(v);
        }
    }
    let cmid = pol.analyze_midpoints(&alias_mid).unwrap();
    let rec_mid = pol.synthesize(&cmid, &mu_mid, &pol.phi, 0.0);
    let res_mid = alias_mid.iter().zip(&rec_mid).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    println!("alias_midpoint_cos16theta,AliasUnobservableOnGrid,0.0,{res_mid:.17e},vanishes_at_midpoint_nodes");

    // 3d. Invisible azimuthal alias: cos((n_phi + 1) * phi_j) == -cos(phi_j)
    let mut alias_az = Vec::with_capacity(n_mu * n_phi);
    for &x in &mu_mid {
        let st = (1.0 - x * x).sqrt();
        for &ph in &pol.phi {
            alias_az.push(st * (((n_phi + 1) as f64) * ph).cos());
        }
    }
    let caz = pol.analyze_midpoints(&alias_az).unwrap();
    let rec_az = pol.synthesize(&caz, &mu_mid, &pol.phi, 0.0);
    let res_az = alias_az.iter().zip(&rec_az).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    println!("alias_azimuth_cos33phi,AliasUnobservableOnGrid,0.0,{res_az:.17e},aliases_onto_minus_cos_phi");

    // 4. Smooth + sharp nonnegative mixture goes negative after projection
    let mut mix = Vec::with_capacity(n_mu * n_phi);
    for (i, &x) in mu_mid.iter().enumerate() {
        let st = (1.0 - x * x).sqrt();
        for (j, &ph) in pol.phi.iter().enumerate() {
            let mut v = 1.0 + 0.5 * st * x * ph.cos();
            if i == 8 && j == 16 {
                v += 20.0;
            }
            mix.push(v);
        }
    }
    let cmix = pol.analyze_midpoints(&mix).unwrap();
    let rec_mix = pol.synthesize(&cmix, &mu_mid, &pol.phi, 0.0);
    let min_mix = rec_mix.iter().copied().fold(f64::INFINITY, f64::min);
    let res_mix = mix.iter().zip(&rec_mix).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    println!("mixed_smooth_plus_sharp,detectable_nonneg_violation,{min_mix:.17e},{res_mix:.17e},smooth_plus_impulse");

    // 5. Cell-average input fed into point-midpoint polar analyzer across n_mu = 8, 16, 32, 64
    for n in [8usize, 16, 32, 64] {
        let p = 2 * n;
        let g = SphereGrid::new(n, p, 1.0).unwrap();
        let pg = S24Polar::new(n, p, n - 2).unwrap();
        let mm = pg.midpoint_mu();
        let mut avg = Vec::with_capacity(n * p);
        let mut pts = Vec::with_capacity(n * p);
        for c in 0..n * p {
            let (th, ph) = g.centre(c);
            avg.push(y32_exact_cell_avg(&g, c / p, c % p));
            pts.push(y32_field(th, ph));
        }
        let ca = pg.analyze_midpoints(&avg).unwrap();
        let rec_a = pg.synthesize(&ca, &mm, &pg.phi, 0.0);
        let err = rec_a.iter().zip(&pts).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        let (mut l2n, mut l2d) = (0.0, 0.0);
        for c in 0..n * p {
            let a = g.ring_area(c / p);
            l2n += a * (rec_a[c] - pts[c]).powi(2);
            l2d += a * pts[c] * pts[c];
        }
        let l2 = (l2n / l2d).sqrt();
        println!("cell_avg_mismatch_n{n},silent_O_h2_bias,{l2:.17e},{err:.17e},min_val_col_is_l2_rel");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarded_polar_refuses_all_contract_violations() {
        assert_eq!(
            GuardedPolarGrid::new(
                16,
                32,
                SamplingKind::CellAverages,
                LongitudeAlignment::HalfCellMidpoint,
                BandwidthClaim::DeclaredVerified(12),
                SignContract::SignedAllowed,
            )
            .err(),
            Some(PolarContractError::CellAveragesNotSupported)
        );
        assert_eq!(
            GuardedPolarGrid::new(
                16,
                32,
                SamplingKind::PointMidpoints,
                LongitudeAlignment::SeamAlignedZero,
                BandwidthClaim::DeclaredVerified(12),
                SignContract::SignedAllowed,
            )
            .err(),
            Some(PolarContractError::LongitudeSeamMismatch)
        );
        assert_eq!(
            GuardedPolarGrid::new(
                16,
                32,
                SamplingKind::PointMidpoints,
                LongitudeAlignment::HalfCellMidpoint,
                BandwidthClaim::Unasserted,
                SignContract::SignedAllowed,
            )
            .err(),
            Some(PolarContractError::BandwidthNotDeclared)
        );
        assert_eq!(
            GuardedPolarGrid::new(
                16,
                32,
                SamplingKind::PointMidpoints,
                LongitudeAlignment::HalfCellMidpoint,
                BandwidthClaim::DeclaredVerified(12),
                SignContract::NonnegativeRequired,
            )
            .err(),
            Some(PolarContractError::PositivityNotGuaranteed)
        );
        let g = GuardedPolarGrid::new(
            16,
            32,
            SamplingKind::PointMidpoints,
            LongitudeAlignment::HalfCellMidpoint,
            BandwidthClaim::DeclaredVerified(12),
            SignContract::SignedAllowed,
        )
        .unwrap();
        assert!(g.alias_unobservable_on_grid);
        let ones = vec![1.0; 16 * 32];
        let out = g.analyze_and_evolve(&ones, 0.1).unwrap();
        assert!(out.iter().all(|&v| (v - 1.0).abs() < 1e-13));
    }
}
