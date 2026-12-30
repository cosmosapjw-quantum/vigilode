//! Positive acceleration for constant-coefficient periodic heat, fixed horizon.
//! Unlike the native-semigroup path, this targets the continuum heat equation.
use rodas5p_integrators::mol::{Boundary, CartesianGrid};
use std::f64::consts::PI;

fn stencil(r: f64) -> Result<[f64; 4], &'static str> {
    let w = [
        (18. - 49. * r + 84. * r * r - 60. * r * r * r) / 18.,
        r * (6. - 13. * r + 10. * r * r) / 4.,
        r * (r - r * r - 0.15),
        r * (2. - 15. * r + 30. * r * r) / 180.,
    ];
    if !(0.19..=0.41).contains(&r) || w.iter().any(|p| *p < 0. || !p.is_finite()) {
        return Err("inadmissible heat step");
    }
    let norm = w[0] + 2. * (w[1] + w[2] + w[3]);
    if (norm - 1.).abs() > 16. * f64::EPSILON {
        return Err("normalization");
    }
    Ok(w.map(|x| x / norm))
}

pub struct PeriodicHeat {
    d: usize,
    n: usize,
    steps: usize,
    w: [f64; 4],
    grid: CartesianGrid,
}
impl PeriodicHeat {
    pub fn new(
        d: usize,
        n: usize,
        length: f64,
        diffusion: f64,
        t: f64,
        eighth: bool,
    ) -> Result<Self, &'static str> {
        if !(2..=3).contains(&d)
            || n < 7
            || ![length, diffusion, t]
                .iter()
                .all(|x| x.is_finite() && *x > 0.)
        {
            return Err("domain");
        }
        let size = n.checked_pow(d as u32).ok_or("size overflow")?;
        if size > 262144 {
            return Err("size cap");
        }
        let s = diffusion * t / (length / n as f64).powi(2);
        if !s.is_finite() || s < 0.2 {
            return Err("short interval or invalid scale; use native Markov evolution");
        }
        // The unique root of 140 r^3 - 140 r^2 + 49 r - 6 sets the eighth moment.
        // Project the nearest integer step count onto the admissible interval.
        const STAR: f64 = 0.348_976_661_009_841_54;
        let fewest = (2.5 * s).ceil();
        let steps = if eighth {
            (s / STAR)
                .round()
                .max(fewest)
                .min((5. * s).floor().max(fewest)) as usize
        } else {
            fewest as usize
        };
        if steps > 100_000_000 / (size * d) {
            return Err("work cap");
        }
        let w = stencil(s / steps as f64)?;
        let grid = CartesianGrid::new(&vec![n; d], &vec![length; d], &vec![Boundary::Periodic; d])
            .map_err(|_| "grid")?;
        Ok(Self {
            d,
            n,
            steps,
            w,
            grid,
        })
    }
    pub fn advance(&self, input: &[f64]) -> Result<Vec<f64>, &'static str> {
        if input.len() != self.grid.count() || input.iter().any(|x| !x.is_finite() || *x < 0.) {
            return Err("density");
        }
        let mut a = input.to_vec();
        let mut b = vec![0.; a.len()];
        let mut stride = 1;
        let n = self.n;
        for _ in 0..self.d {
            for _ in 0..self.steps {
                for (j, v) in b.iter_mut().enumerate() {
                    let i = (j / stride) % n;
                    let base = j - i * stride;
                    let mut acc = self.w[0] * a[j];
                    for k in 1..=3 {
                        acc += self.w[k] * a[base + (i + k) % n * stride];
                        acc += self.w[k] * a[base + (i + n - k) % n * stride];
                    }
                    *v = acc;
                }
                std::mem::swap(&mut a, &mut b);
            }
            stride *= n;
        }
        if a.iter().any(|x| !x.is_finite() || *x < 0.) {
            return Err("invalid result");
        }
        Ok(a)
    }
}
pub fn run(eighth: bool) {
    println!("d,n,k,steps,r,minimum,mass_error,relative_rms,amplitude");
    for d in [2, 3] {
        for n in [8, 16, 32, 64] {
            let t = 0.4;
            let diffusion = 1. / d as f64;
            let op = PeriodicHeat::new(d, n, 2. * PI, diffusion, t, eighth).unwrap();
            let r = diffusion * t / (2. * PI / n as f64).powi(2) / op.steps as f64;
            let size = op.grid.count();
            for k in [0, 1, 2] {
                let x: Vec<_> = (0..size)
                    .map(|i| {
                        if k == 0 {
                            return if i == 0 { 1. } else { 0. };
                        }
                        1. + 0.5
                            * op.grid.centre(i)[..d]
                                .iter()
                                .map(|z| (k as f64 * z).cos())
                                .product::<f64>()
                    })
                    .collect();
                let y = op.advance(&x).unwrap();
                let drift = (y.iter().sum::<f64>() / x.iter().sum::<f64>() - 1.).abs();
                let minimum = y.iter().copied().fold(f64::INFINITY, f64::min);
                assert!(minimum >= 0. && drift < 1e-10);
                let mut fast = String::new();
                let mut amp = String::new();
                if k != 0 {
                    let exact = (-t * (k * k) as f64).exp();
                    let den = x.iter().map(|z| (z - 1.).powi(2)).sum::<f64>();
                    let rms = (x
                        .iter()
                        .zip(y.iter())
                        .map(|(a, b)| ((b - 1.) - exact * (a - 1.)).powi(2))
                        .sum::<f64>()
                        / den)
                        .sqrt();
                    let proj = x
                        .iter()
                        .zip(y.iter())
                        .map(|(a, b)| (b - 1.) * (a - 1.))
                        .sum::<f64>()
                        / den;
                    fast = format!("{rms:.17e}");
                    amp = format!("{proj:.17e}");
                }
                println!(
                    "{d},{n},{k},{},{r:.17e},{minimum:.17e},{drift:.17e},{fast},{amp}",
                    op.steps
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn six_moments() {
        for r in [0.2, 0.25, 0.35, 0.4] {
            let p = stencil(r).unwrap();
            for (j, m) in [(2, 2. * r), (4, 12. * r * r), (6, 120. * r * r * r)] {
                let moment = 2. * (1..=3).map(|i| p[i] * (i as f64).powi(j)).sum::<f64>();
                assert!((moment - m).abs() < 2e-14);
            }
        }
    }
    #[test]
    fn adjusted_step_count() {
        let p = stencil(0.348_976_661_009_841_54).unwrap();
        let m = 2. * (1..=3).map(|i| p[i] * (i as f64).powi(8)).sum::<f64>();
        assert!((m - 1680. * 0.348_976_661_009_841_54_f64.powi(4)).abs() < 1e-12);
        for i in 0..=500 {
            let s = 0.2 + i as f64 / 50.;
            let h = PeriodicHeat::new(2, 8, 8., 1., s, true).unwrap();
            let r = s / h.steps as f64;
            assert!((0.199999..=0.400001).contains(&r));
        }
    }
    #[test]
    fn invalid_and_short() {
        assert!(PeriodicHeat::new(3, 32, 2. * PI, 0.01, 0.001, true).is_err());
        assert!(PeriodicHeat::new(2, usize::MAX, 1., 1., 1., true).is_err());
        let k = PeriodicHeat::new(2, 8, 1., 0.5, 0.1, false).unwrap();
        assert!(k.advance(&[-1.; 64]).is_err());
        assert!(
            k.advance(&[1.; 64])
                .unwrap()
                .iter()
                .all(|x| (x - 1.).abs() < 1e-13)
        );
    }
}
