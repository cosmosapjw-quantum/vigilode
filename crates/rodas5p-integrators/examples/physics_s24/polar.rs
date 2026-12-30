//! Signed, smooth, band-limited scalar heat flow on S^2. Not a positivity-preserving method.
//! Mean-square convention: integral dOmega / (4 pi). See POLAR.md for the sampling contract.
use std::f64::consts::{PI, SQRT_2};

type Checked<T> = Result<T, &'static str>;
type Pair = [f64; 2];

fn idx(l: usize, m: usize) -> usize {
    l * (l + 1) / 2 + m
}

// Ordinary Legendre recurrence and derivative, used only for Gaussian nodes.
fn polynomial(n: usize, x: f64) -> (f64, f64) {
    let (mut a, mut b) = (0.0, 1.0);
    for k in 1..=n {
        let j = k as f64;
        (a, b) = (b, ((2.0 * j - 1.0) * x * b - (j - 1.0) * a) / j);
    }
    (b, n as f64 * (a - x * b) / ((1.0 - x) * (1.0 + x)))
}

fn gaussian(n: usize) -> Checked<(Vec<f64>, Vec<f64>)> {
    let mut mu = vec![0.0; n];
    let mut weights = vec![0.0; n];
    for i in 0..n.div_ceil(2) {
        let mut x = (PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut done = false;
        for _ in 0..32 {
            let (p, dp) = polynomial(n, x);
            let dx = p / dp;
            x -= dx;
            if dx.abs() <= 4.0 * f64::EPSILON {
                done = true;
                break;
            }
        }
        if !done || !x.is_finite() || x.abs() >= 1.0 {
            return Err("Gauss root failure");
        }
        let j = n - 1 - i;
        if i == j {
            x = 0.0;
        }
        let dp = polynomial(n, x).1;
        let w = 1.0 / ((1.0 - x) * (1.0 + x) * dp * dp); // normalized dmu/2
        if !w.is_finite() || w <= 0.0 {
            return Err("invalid Gauss weight");
        }
        mu[i] = x;
        mu[j] = -x;
        weights[i] = w;
        weights[j] = w;
    }
    if (weights.iter().sum::<f64>() - 1.0).abs() > 256.0 * f64::EPSILON
        || mu.windows(2).any(|a| a[0] <= a[1])
    {
        return Err("invalid Gaussian rule");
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
            let mut previous = (2.0 * a + 3.0).sqrt();
            p[idx(m + 1, m)] = x * previous * p[idx(m, m)];
            for l in m + 2..=top {
                let b = l as f64;
                let fac = ((4.0 * b * b - 1.0) / ((b - a) * (b + a))).sqrt();
                p[idx(l, m)] = fac * (x * p[idx(l - 1, m)] - p[idx(l - 2, m)] / previous);
                previous = fac;
            }
        }
    }
    p
}

fn fourier(top: usize, phi: f64) -> Vec<Pair> {
    let mut f = vec![[1.0, 0.0]; top + 1];
    for (m, y) in f.iter_mut().enumerate().skip(1) {
        let (s, c) = (m as f64 * phi).sin_cos();
        *y = [SQRT_2 * c, SQRT_2 * s];
    }
    f
}

/// Gaussian north-to-south ring order. Samples are indexed ring * n_phi + longitude.
pub struct PolarGrid {
    top: usize,
    mu: Vec<f64>,
    phi: Vec<f64>,
    weights: Vec<f64>,
}

pub struct PolarSpectrum {
    top: usize,
    coeff: Vec<Pair>,
}

impl PolarGrid {
    /// The caller declares a true bandwidth. Sampling alone cannot certify it.
    pub fn new(n_mu: usize, n_phi: usize, lmax: usize) -> Checked<Self> {
        if lmax > 128 || n_mu > 512 || n_phi > 2048 {
            return Err("outside resource contract");
        }
        if n_mu <= lmax || n_phi <= 2 * lmax {
            return Err("under-resolved declared band");
        }
        let (mu, weights) = gaussian(n_mu)?;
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
    pub fn nodes(&self) -> (&[f64], &[f64]) {
        (&self.mu, &self.phi)
    }
    /// Input latitude factors cos((i+1/2) pi/N) in north-to-south order.
    pub fn midpoint_mu(&self) -> Vec<f64> {
        let n = self.mu.len() as f64;
        (0..self.mu.len())
            .map(|i| (PI * (i as f64 + 0.5) / n).cos())
            .collect()
    }

    /// Analyze an S23 tensor grid of midpoint samples, with the same even longitude
    /// count as this grid. Values must be point samples, not averages over cells.
    /// Reconstruct the input field internally at Gaussian nodes by azimuthal parity.
    pub fn analyze_midpoints(&self, values: &[f64]) -> Checked<PolarSpectrum> {
        let n = self.mu.len();
        let p = self.phi.len();
        if !p.is_multiple_of(2) {
            return Err("need antipodal longitude pairs");
        }
        if values.len() != n * p || !values.iter().all(|z| z.is_finite()) {
            return Err("invalid midpoint samples");
        }
        let k = self.top + 1; // no sine Nyquist term, since top < n
        let basis = |theta: f64| -> Vec<Pair> {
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
                // Half-turn separates even m (cosines of colatitude)
                // from odd m (sines of colatitude), independent of l.
                let even = 0.5 * row[j] + 0.5 * row[j + p / 2];
                let odd = 0.5 * row[j] - 0.5 * row[j + p / 2];
                for (b, &[c, s]) in sums.iter_mut().zip(t) {
                    b[0] += even * c;
                    b[1] += odd * s;
                }
            }
            sums[0][0] *= 0.5; // the DCT-II constant has twice the squared norm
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

    pub fn analyze(&self, values: &[f64]) -> Checked<PolarSpectrum> {
        let k = self.top;
        let n = self.phi.len();
        if values.len() != self.mu.len() * n || !values.iter().all(|z| z.is_finite()) {
            return Err("invalid samples");
        }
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
        if !coeff.iter().flatten().all(|v| v.is_finite()) {
            return Err("coefficient overflow");
        }
        Ok(PolarSpectrum { top: k, coeff })
    }
}

impl PolarSpectrum {
    pub fn mean(&self) -> f64 {
        self.coeff[0][0]
    }
    /// Values on the tensor product of supplied cos(colatitude) and longitude nodes.
    /// tau = D dt/R^2 for scalar isotropic angular diffusion, in dimensionless units.
    pub fn synthesize(&self, mu: &[f64], phi: &[f64], tau: f64) -> Checked<Vec<f64>> {
        if !tau.is_finite() || tau < 0.0 {
            return Err("invalid diffusion interval");
        }
        if mu.is_empty()
            || phi.is_empty()
            || mu.len() > 4096
            || phi.len() > 8192
            || mu.len() * phi.len() > 4_194_304
            || mu.iter().any(|v| !v.is_finite() || v.abs() > 1.0)
            || phi.iter().any(|v| !v.is_finite() || v.abs() > 2.0 * PI)
        {
            return Err("invalid output nodes");
        }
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
                    b[0] += u * self.coeff[j][0];
                    b[1] += u * self.coeff[j][1];
                }
            }
            for f in &trig {
                let y: f64 = band
                    .iter()
                    .zip(f)
                    .map(|(b, a)| b[0] * a[0] + b[1] * a[1])
                    .sum();
                if !y.is_finite() {
                    return Err("synthesis overflow");
                }
                out.push(y);
            }
        }
        Ok(out)
    }
}

// Independent unnormalized Rodrigues recurrence for low-degree manufactured modes.
// No coefficient or mode labels enter the transform.
fn reference(l: usize, m: usize, x: f64, phi: f64, sine: bool) -> f64 {
    let mut p = 1.0;
    let mut norm = 1.0_f64;
    for j in 1..=m {
        p *= -((2 * j - 1) as f64) * (1.0 - x * x).sqrt();
        norm *= ((l + 1 - j) * (l + j)) as f64;
    }
    let mut q = 0.0;
    for j in m + 1..=l {
        (q, p) = (
            p,
            ((2 * j - 1) as f64 * x * p - (j + m - 1) as f64 * q) / (j - m) as f64,
        );
    }
    let phase = if sine {
        (m as f64 * phi).sin()
    } else {
        (m as f64 * phi).cos()
    };
    p * phase / norm.sqrt()
}

type Component = (usize, usize, bool, f64);

fn sampled(terms: &[Component], mu: &[f64], phi: &[f64], tau: f64) -> Vec<f64> {
    let mut y = Vec::new();
    for &x in mu {
        for &p in phi {
            y.push(
                terms
                    .iter()
                    .map(|&(l, m, s, a)| {
                        a * reference(l, m, x, p, s) * (-tau * (l * (l + 1)) as f64).exp()
                    })
                    .sum::<f64>(),
            );
        }
    }
    y
}

fn trial(terms: &[Component], tau: f64) -> [f64; 4] {
    let grid = PolarGrid::new(32, 64, 26).unwrap();
    let (_, phi) = grid.nodes();
    let h = PI / 32.0;
    let targets = grid.midpoint_mu();
    let initial = sampled(terms, &targets, phi, 0.0);
    let modes = grid.analyze_midpoints(&initial).unwrap();
    let reconstructed = modes.synthesize(&targets, phi, 0.0).unwrap();
    let residual = initial
        .iter()
        .zip(&reconstructed)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f64::max);
    let exact = sampled(terms, &targets, phi, tau);
    let out = modes.synthesize(&targets, phi, tau).unwrap();
    let mass = (grid.analyze_midpoints(&out).unwrap().mean() - modes.mean()).abs();
    let (mut num, mut den, mut peak) = (0.0, 0.0, 0.0_f64);
    for j in 0..out.len() {
        let diff = out[j] - exact[j];
        let w = (((j / 64) as f64 + 0.5) * h).sin();
        num += w * diff * diff;
        den += w * initial[j] * initial[j];
        peak = peak.max(diff.abs());
    }
    [(num / den).sqrt(), peak, mass, residual]
}

const MIX: [Component; 6] = [
    (0, 0, false, 0.7),
    (3, 1, true, -0.5),
    (10, 5, false, 0.3),
    (22, 0, false, 0.3),
    (26, 13, true, 0.45),
    (26, 26, false, 0.2),
];

pub fn run() {
    println!("case,l,m,n_mu,n_phi,lmax,tau,relative_rms,max_abs,mean_drift,source_residual");
    for l in [22, 26] {
        let tau = 0.4 / (l * (l + 1)) as f64;
        for m in [0, 1, l / 2, l] {
            let [r, e, d, s] = trial(&[(l, m, false, 1.0)], tau);
            println!("single,{l},{m},32,64,26,{tau:.17e},{r:.17e},{e:.17e},{d:.17e},{s:.17e}");
        }
    }
    let tau = 0.4 / (26.0 * 27.0);
    let [r, e, d, s] = trial(&MIX, tau);
    println!("mixture,-1,-1,32,64,26,{tau:.17e},{r:.17e},{e:.17e},{d:.17e},{s:.17e}");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_cases() {
        for l in [22, 26] {
            for m in [0, 1, l / 2, l] {
                let v = trial(&[(l, m, false, 1.0)], 0.4 / (l * (l + 1)) as f64);
                assert!(v.iter().all(|e| *e < 2e-11), "{v:?}");
            }
        }
        assert!(trial(&MIX, 0.4 / 702.0).iter().all(|e| *e < 2e-11));
    }
    #[test]
    fn poles_and_cartesian_dipole() {
        let grid = PolarGrid::new(5, 9, 4).unwrap();
        let (mu, phi) = grid.nodes();
        let mut y = Vec::new();
        for &x in mu {
            for &a in phi {
                y.push(1.0 + x + (1.0 - x * x).sqrt() * a.sin());
            }
        }
        let spec = grid.analyze(&y).unwrap();
        let result = spec
            .synthesize(&[-1.0, 0.0, 1.0], &[PI / 2.0], 0.5)
            .unwrap();
        let b = (-1.0_f64).exp();
        for (r, a) in result.iter().zip([1.0 - b, 1.0 + b, 1.0 + b]) {
            assert!((r - a).abs() < 1e-13);
        }
    }
    #[test]
    fn midpoint_parity_recovery() {
        // L=N-1 saturates both midpoint transforms. Cross-check the full
        // coefficient vector against direct quadrature on independent nodes.
        let g = PolarGrid::new(27, 54, 26).unwrap();
        let (mu, phi) = g.nodes();
        let mut terms = MIX.to_vec();
        terms.extend([
            (26, 25, true, 0.7),
            (26, 1, false, -0.3),
            (26, 0, false, 0.4),
        ]);
        let a = g
            .analyze_midpoints(&sampled(&terms, &g.midpoint_mu(), phi, 0.0))
            .unwrap();
        let b = g.analyze(&sampled(&terms, mu, phi, 0.0)).unwrap();
        assert!((a.mean() - 0.7).abs() < 2e-12);
        for (x, y) in a.coeff.iter().flatten().zip(b.coeff.iter().flatten()) {
            assert!((x - y).abs() < 2e-12);
        }
        assert!(g.analyze_midpoints(&[0.0]).is_err());
        assert!(g.analyze_midpoints(&vec![f64::NAN; 27 * 54]).is_err());
        let odd = PolarGrid::new(5, 9, 4).unwrap();
        assert!(odd.analyze_midpoints(&[0.0; 45]).is_err());
    }
    #[test]
    fn undeclared_midpoint_alias() {
        // cos(5 theta) is a polynomial of degree five in mu. Its midpoint
        // samples vanish at N=5 although its north-pole value is one.
        let g = PolarGrid::new(5, 10, 4).unwrap();
        let vals: Vec<f64> = (0..50)
            .map(|j| (PI * ((j / 10) as f64 + 0.5)).cos())
            .collect();
        let s = g.analyze_midpoints(&vals).unwrap();
        assert!(s.synthesize(&[1.0], &[0.0], 0.0).unwrap()[0].abs() < 1e-12);
    }
    #[test]
    fn rejects() {
        assert!(PolarGrid::new(26, 64, 26).is_err());
        assert!(PolarGrid::new(32, 52, 26).is_err());
        assert!(PolarGrid::new(64, 64, usize::MAX).is_err());
        let grid = PolarGrid::new(1, 1, 0).unwrap();
        assert!(grid.analyze(&[f64::NAN]).is_err());
        assert!(grid.analyze(&[1.0, 2.0]).is_err());
        let m = grid.analyze(&[1.0]).unwrap();
        assert!(m.synthesize(&[1.0], &[0.0], -0.1).is_err());
        assert!(m.synthesize(&[1.0], &[f64::INFINITY], 0.2).is_err());
        assert!(m.synthesize(&[1.1], &[0.0], 0.2).is_err());
    }
    #[test]
    fn undeclared_alias_is_invisible() {
        let grid = PolarGrid::new(5, 10, 4).unwrap();
        let (mu, phi) = grid.nodes();
        let y = sampled(&[(5, 0, false, 1.0)], mu, phi, 0.0); // P5 vanishes at all five GL roots
        assert!(y.iter().all(|v| v.abs() < 1e-13));
        assert!(
            grid.analyze(&y)
                .unwrap()
                .synthesize(&[1.0], &[0.0], 0.0)
                .unwrap()[0]
                .abs()
                < 1e-12
        );
        assert_eq!(reference(5, 0, 1.0, 0.0, false), 1.0);
    }
}
