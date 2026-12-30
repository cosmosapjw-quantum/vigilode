//! Positivity-preserving diffusion of cell densities. The constructors own the
//! choice of a linear, closed, radius-one native VigilODE Laplacian.
//! The Poisson bound covers series truncation, not floating point or spatial error.
use rodas5p_integrators::mol::{
    Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid, SphereLaplacian,
};
use std::f64::consts::PI;
use std::io::Write;

type Checked<T> = Result<T, &'static str>;
const MAX_CELLS: usize = 262_144;
const MAX_UPDATES: usize = 500_000_000;

/// Density evolution, so the invariant measure is the native cell volume.
pub struct ReversibleHeat {
    weights: Vec<f64>,
    rows: Vec<Vec<(usize, f64)>>,
    rate: f64,
    colors: usize,
    balance: f64,
    probe_error: f64,
}

pub struct HeatStep {
    pub field: Vec<f64>,
    pub pieces: usize,
    pub degree: usize,
    /// Bound on error relative to the initial infinity norm or weighted 1-norm.
    /// Evaluated in f64, not an interval enclosure.
    pub truncation: f64,
}

fn checked_size(sizes: &[usize]) -> Checked<usize> {
    let mut cells = 1usize;
    for &n in sizes {
        if n < 4 || n > MAX_CELLS / cells {
            return Err("unsupported grid size");
        }
        cells *= n;
    }
    Ok(cells)
}

fn neighbors(sizes: &[usize], sphere: bool) -> Checked<Vec<Vec<usize>>> {
    let cells = checked_size(sizes)?;
    let mut adj = vec![Vec::new(); cells];
    let mut stride = 1;
    for (axis, &n) in sizes.iter().enumerate() {
        for (i, row) in adj.iter_mut().enumerate() {
            let x = i / stride % n;
            if x + 1 < n {
                row.push(i + stride);
            } else if !sphere || axis == 0 {
                row.push(i - (n - 1) * stride);
            }
            if x > 0 {
                row.push(i - stride);
            } else if !sphere || axis == 0 {
                row.push(i + (n - 1) * stride);
            }
        }
        stride *= n;
    }
    Ok(adj)
}

fn sum(xs: impl Iterator<Item = f64>) -> f64 {
    let (mut acc, mut correction) = (0., 0.);
    for x in xs {
        let y = x - correction;
        let t = acc + y;
        correction = (t - acc) - y;
        acc = t;
    }
    acc
}

impl ReversibleHeat {
    pub fn sphere(n: usize, radius: f64, diffusion: f64) -> Checked<Self> {
        let np = n.checked_mul(2).ok_or("grid overflow")?;
        let adj = neighbors(&[np, n], true)?;
        let grid = SphereGrid::new(n, np, radius).map_err(|_| "invalid spherical geometry")?;
        let lap = SphereLaplacian::new(grid, diffusion).map_err(|_| "invalid diffusion")?;
        Self::from_native(&lap, &adj)
    }

    pub fn periodic(dims: usize, n: usize, length: f64, diffusion: f64) -> Checked<Self> {
        if !(2..=3).contains(&dims) {
            return Err("expected 2D or 3D");
        }
        let sizes = vec![n; dims];
        let adj = neighbors(&sizes, false)?;
        let grid = CartesianGrid::new(&sizes, &vec![length; dims], &vec![Boundary::Periodic; dims])
            .map_err(|_| "invalid periodic geometry")?;
        let lap = CartesianLaplacian::new(grid, &vec![diffusion; dims])
            .map_err(|_| "invalid diffusion")?;
        Self::from_native(&lap, &adj)
    }

    // Greedy coloring of the squared graph makes every closed stencil
    // rainbow. Thus L applied to a color indicator returns the unique
    // coefficient in that row and color. No dense matrix or numerical FD.
    fn from_native(op: &dyn MolOperator, adj: &[Vec<usize>]) -> Checked<Self> {
        let n = op.dimension();
        let weights = op.structure().weights().to_vec();
        if n != adj.len()
            || weights.len() != n
            || weights.iter().any(|&v| !v.is_finite() || v <= 0.)
        {
            return Err("invalid native measure");
        }
        let mut color = vec![0usize; n];
        for i in 0..n {
            let mut unavailable = 0u64;
            for &j in &adj[i] {
                if j < i {
                    unavailable |= 1 << color[j];
                }
                for &k in &adj[j] {
                    if k < i {
                        unavailable |= 1 << color[k];
                    }
                }
            }
            color[i] = unavailable.trailing_ones() as usize;
            if color[i] >= 64 {
                return Err("stencil exceeds coloring budget");
            }
        }
        let colors = color.iter().copied().max().unwrap_or(0) + 1;
        let mut rows = vec![Vec::new(); n];
        let mut diagonal = vec![0.; n];
        let mut action = vec![0.; n];
        for c in 0..colors {
            let x: Vec<f64> = color
                .iter()
                .map(|&v| if v == c { 1. } else { 0. })
                .collect();
            op.apply_into(0., &x, &mut action)
                .map_err(|_| "native probe failed")?;
            for i in 0..n {
                let v = action[i];
                if !v.is_finite() {
                    return Err("nonfinite native rate");
                }
                if color[i] == c {
                    diagonal[i] = v;
                } else if let Some(&j) = adj[i].iter().find(|&&j| color[j] == c) {
                    if v < 0. {
                        return Err("negative off-diagonal");
                    }
                    rows[i].push((j, v));
                } else if v != 0. {
                    return Err("unexpected stencil");
                }
            }
        }
        let mut max_exit = 0.0_f64;
        let mut balance = 0.0_f64;
        for i in 0..n {
            let exit = sum(rows[i].iter().map(|&(_, v)| v));
            if !exit.is_finite()
                || rows[i].len() != adj[i].len()
                || (diagonal[i] + exit).abs() > 128. * f64::EPSILON * exit
            {
                return Err("row does not conserve constants");
            }
            max_exit = max_exit.max(exit);
            for &(j, r) in &rows[i] {
                let reverse = rows[j]
                    .iter()
                    .find(|&&(k, _)| k == i)
                    .ok_or("missing reverse")?
                    .1;
                let (a, b) = (weights[i] * r, weights[j] * reverse);
                if !a.is_finite()
                    || !b.is_finite()
                    || (r > 0. && a == 0.)
                    || (reverse > 0. && b == 0.)
                {
                    return Err("unrepresentable conductance");
                }
                if a.max(b) > 0. {
                    balance = balance.max((a - b).abs() / a.max(b));
                }
            }
        }
        if balance > 256. * f64::EPSILON {
            return Err("not reversible");
        }
        let rate = 2. * max_exit;
        if !rate.is_finite() || rate <= 0. {
            return Err("expected finite positive diffusion rate");
        }
        let probe: Vec<f64> = (0..n)
            .map(|i| ((313 * i + 53) % 1009) as f64 / 1009.)
            .collect();
        op.apply_into(0., &probe, &mut action)
            .map_err(|_| "native comparison failed")?;
        let mut probe_error = 0.0_f64;
        for (i, row) in rows.iter_mut().enumerate() {
            let test = sum(row.iter().map(|&(j, v)| v * (probe[j] - probe[i])));
            let gap = (test - action[i]).abs() / rate;
            if !gap.is_finite() || gap > 256. * f64::EPSILON {
                return Err("native comparison mismatch");
            }
            probe_error = probe_error.max(gap);
            for (_, v) in row.iter_mut() {
                let p = *v / rate;
                if *v > 0. && p == 0. {
                    return Err("underflowed transition");
                }
                *v = p;
            }
            let stay = 1. - sum(row.iter().map(|&(_, v)| v));
            if !(0.0..=1.0).contains(&stay) {
                return Err("invalid self-loop");
            }
            row.push((i, stay));
        }
        Ok(Self {
            weights,
            rows,
            rate,
            colors,
            balance,
            probe_error,
        })
    }

    pub fn mass(&self, field: &[f64]) -> Checked<f64> {
        if field.len() != self.weights.len() {
            return Err("field length mismatch");
        }
        let m = sum(self.weights.iter().zip(field).map(|(w, v)| w * v));
        if !m.is_finite() {
            return Err("nonfinite mass");
        }
        Ok(m)
    }

    /// A positive polynomial in the lazy Markov transition matrix.
    pub fn advance(&self, x: &[f64], time: f64, tol: f64) -> Checked<HeatStep> {
        if x.len() != self.rows.len() || x.iter().any(|v| !v.is_finite() || *v < 0.) {
            return Err("expected finite nonnegative densities");
        }
        if !time.is_finite() || time < 0. || !tol.is_finite() || tol < f64::EPSILON || tol >= 1. {
            return Err("invalid time or tolerance");
        }
        if time == 0. {
            return Ok(HeatStep {
                field: x.to_vec(),
                pieces: 0,
                degree: 0,
                truncation: 0.,
            });
        }
        let lambda = self.rate * time;
        if !lambda.is_normal() || lambda > 16. * 65_536. {
            return Err("time scale outside budget");
        }
        let pieces = (lambda / 16.).ceil() as usize;
        let mu = lambda / pieces as f64;
        let mut coeffs = vec![(-mu).exp()];
        let truncation = loop {
            let k = coeffs.len();
            let next = coeffs[k - 1] * mu / (k as f64);
            let ratio = mu / ((k + 1) as f64);
            if ratio < 1. {
                let bound = 2. * (pieces as f64) * next / (1. - ratio);
                if bound <= tol {
                    break bound;
                }
            }
            if k >= 256 || !next.is_normal() {
                return Err("Poisson recurrence exhausted");
            }
            coeffs.push(next);
        };
        let degree = coeffs.len() - 1;
        if pieces * degree > MAX_UPDATES / x.len() {
            return Err("work budget exceeded");
        }
        let norm = sum(coeffs.iter().copied());
        if !norm.is_normal() {
            return Err("normalization failure");
        }
        for v in &mut coeffs {
            *v /= norm;
        }
        let mut field = x.to_vec();
        let mut term = vec![0.; x.len()];
        let mut next = vec![0.; x.len()];
        for _ in 0..pieces {
            term.copy_from_slice(&field);
            for v in &mut field {
                *v *= coeffs[0];
            }
            for &p in &coeffs[1..] {
                for (i, row) in self.rows.iter().enumerate() {
                    let s = row.iter().map(|&(j, a)| a * term[j]).sum::<f64>();
                    next[i] = s;
                    field[i] = p.mul_add(s, field[i]);
                }
                std::mem::swap(&mut term, &mut next);
            }
        }
        if field.iter().any(|v| !v.is_finite() || *v < 0.) {
            return Err("unrepresentable density");
        }
        Ok(HeatStep {
            field,
            pieces,
            degree,
            truncation,
        })
    }
}

pub fn run() {
    println!(
        "g,n,case,time,minimum,maximum,relative_mass,rate,pieces,degree,truncation,colors,balance,probe_error,smooth_relative_l2"
    );
    for g in 1usize..=3 {
        for n in [8usize, 16, 32] {
            let h = if g == 1 {
                PI / n as f64
            } else {
                2. * PI / n as f64
            };
            let d = if g == 1 { 0.5 } else { 1. / g as f64 };
            let op = if g == 1 {
                ReversibleHeat::sphere(n, 1., d)
            } else {
                ReversibleHeat::periodic(g, n, 2. * PI, d)
            }
            .unwrap();
            for tag in ["impulse", "smooth", "polar"] {
                if tag == "polar" && g != 1 {
                    continue;
                }
                let t = if tag == "smooth" {
                    0.01
                } else {
                    0.01 * h * h / d
                };
                let mut x = vec![0.; op.weights.len()];
                if tag == "smooth" {
                    for (i, v) in x.iter_mut().enumerate() {
                        let psi = if g == 1 {
                            ((i / (2 * n)) as f64 * h + 0.5 * h).sin()
                                * (((i % (2 * n)) as f64 + 0.5) * h).cos()
                        } else {
                            (0..g)
                                .map(|j| ((((i / n.pow(j as u32)) % n) as f64 + 0.5) * h).cos())
                                .product()
                        };
                        *v = 1. + 0.5 * psi;
                    }
                } else {
                    x[if g == 1 && tag == "impulse" { n * n } else { 0 }] = 1.;
                }
                let result = op.advance(&x, t, 1e-13).unwrap();
                let y = &result.field;
                let drift = (op.mass(y).unwrap() / op.mass(&x).unwrap() - 1.).abs();
                let min = y.iter().copied().fold(f64::INFINITY, f64::min);
                let max = y.iter().copied().fold(0., f64::max);
                assert!(min >= 0. && drift < 1e-10 && result.truncation <= 1e-13);
                let error = if tag == "smooth" {
                    let num = sum((0..x.len())
                        .map(|i| op.weights[i] * (y[i] - 1. - (-t).exp() * (x[i] - 1.)).powi(2)));
                    let den = sum((0..x.len()).map(|i| op.weights[i] * (x[i] - 1.).powi(2)));
                    format!("{:.17e}", (num / den).sqrt())
                } else {
                    String::new()
                };
                println!(
                    "{g},{n},{tag},{t:.17e},{min:.17e},{max:.17e},{drift:.17e},{:.17e},{},{},{:.17e},{},{:.17e},{:.17e},{error}",
                    op.rate,
                    result.pieces,
                    result.degree,
                    result.truncation,
                    op.colors,
                    op.balance,
                    op.probe_error
                );
                if tag == "impulse" {
                    let mut out = std::io::BufWriter::new(
                        std::fs::File::create(format!("positive_{g}_{n}.bin")).unwrap(),
                    );
                    for v in y {
                        out.write_all(&v.to_le_bytes()).unwrap();
                    }
                    out.flush().unwrap();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_inputs_and_work_limits() {
        assert!(ReversibleHeat::periodic(4, 8, 1., 1.).is_err());
        assert!(ReversibleHeat::sphere(usize::MAX, 1., 1.).is_err());
        let h = ReversibleHeat::periodic(2, 8, 1., 1.).unwrap();
        let v = vec![1.; 64];
        assert!(h.advance(&v, -1., 1e-12).is_err());
        assert!(h.advance(&v, 1., f64::NAN).is_err());
        assert!(h.advance(&v, 1e20, 1e-12).is_err());
        assert!(h.advance(&v[..63], 0., 1e-12).is_err());
        assert!(h.advance(&[-1.; 64], 0., 1e-12).is_err());
        assert!(h.advance(&[f64::NAN; 64], 0., 1e-12).is_err());
        assert_eq!(h.advance(&v, 0., 1e-12).unwrap().field, v);
    }

    #[test]
    fn periodic_mode_and_poisson_split() {
        let h = ReversibleHeat::periodic(2, 8, 2. * PI, 0.5).unwrap();
        let dx = 2. * PI / 8.;
        let x: Vec<_> = (0..64)
            .map(|i| 1. + 0.75 * (dx * (i as f64 + 0.5)).cos())
            .collect();
        let z = h.advance(&x, 3., 1e-13).unwrap();
        assert!(z.pieces > 1 && z.truncation <= 1e-13);
        let amp = (-3. * 2. * (dx / 2.).sin().powi(2) / dx.powi(2)).exp();
        for (i, v) in z.field.iter().enumerate() {
            assert!((v - 1. - amp * (x[i] - 1.)).abs() < 1e-12);
        }
    }

    #[test]
    fn polar_mass_and_constant() {
        let h = ReversibleHeat::sphere(9, 2., 0.75).unwrap();
        let mut x = vec![0.; 162];
        x[0] = 2.;
        let z = h.advance(&x, 0.1, 1e-13).unwrap();
        assert!(z.field.iter().all(|v| *v >= 0.));
        assert!((h.mass(&z.field).unwrap() / h.mass(&x).unwrap() - 1.).abs() < 1e-11);
        assert!(
            h.advance(&[1.; 162], 0.1, 1e-13)
                .unwrap()
                .field
                .iter()
                .all(|v| (v - 1.).abs() < 1e-12)
        );
    }
}
