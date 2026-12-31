//! E2: Periodic 6th/8th-order rounding jumps, repeated short calls vs fixed horizon,
//! near-Nyquist modes, anisotropic 2D/3D grids/diffusivities (`AnisotropicPeriodicHeat`),
//! and long accumulation (`m ~ 2000`).

use std::f64::consts::PI;

use crate::e1_moment_obstruction::{PeriodicEvolutionTarget, stencil_7pt};

/// Unique root of `140 r^3 - 140 r^2 + 49 r - 6 = 0` annihilating the 8th-moment error.
pub const STAR_R8: f64 = 0.348_976_661_009_841_54;

const MAX_CELLS: usize = 262_144;
const MAX_WORK: usize = 400_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodicError {
    InvalidDimension,
    GridTooSmall,
    InvalidParameter,
    SizeOverflow,
    SizeCapExceeded,
    ShortInterval,
    WorkCapExceeded,
    InadmissibleStencil,
    InvalidDensity,
}

impl PeriodicError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidDimension => "invalid_dimension",
            Self::GridTooSmall => "grid_too_small_requires_n7",
            Self::InvalidParameter => "invalid_parameter",
            Self::SizeOverflow => "size_overflow",
            Self::SizeCapExceeded => "size_cap_exceeded",
            Self::ShortInterval => "short_interval_s_lt_0p2",
            Self::WorkCapExceeded => "work_cap_exceeded",
            Self::InadmissibleStencil => "inadmissible_stencil",
            Self::InvalidDensity => "invalid_density",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AnisotropicPeriodicHeat {
    pub dims: usize,
    pub sizes: Vec<usize>,
    pub lengths: Vec<f64>,
    pub diffs: Vec<f64>,
    pub steps: Vec<usize>,
    pub r_eff: Vec<f64>,
    pub weights: Vec<[f64; 4]>,
    pub target: PeriodicEvolutionTarget,
    total_cells: usize,
}

fn neumaier_sum(xs: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0, 0.0);
    for x in xs {
        let t = s + x;
        if s.abs() >= x.abs() {
            c += (s - t) + x;
        } else {
            c += (x - t) + s;
        }
        s = t;
    }
    s + c
}

fn checked_stencil(r: f64) -> Result<[f64; 4], PeriodicError> {
    let w = stencil_7pt(r);
    if !(0.19..=0.41).contains(&r) || w.iter().any(|&p| p < 0.0 || !p.is_finite()) {
        return Err(PeriodicError::InadmissibleStencil);
    }
    let norm = w[0] + 2.0 * (w[1] + w[2] + w[3]);
    if (norm - 1.0).abs() > 16.0 * f64::EPSILON {
        return Err(PeriodicError::InadmissibleStencil);
    }
    Ok(w.map(|x| x / norm))
}

impl AnisotropicPeriodicHeat {
    pub fn new(
        sizes: &[usize],
        lengths: &[f64],
        diffs: &[f64],
        t: f64,
        eighth: bool,
    ) -> Result<Self, PeriodicError> {
        let dims = sizes.len();
        if !(2..=3).contains(&dims) || lengths.len() != dims || diffs.len() != dims {
            return Err(PeriodicError::InvalidDimension);
        }
        if !t.is_finite() || t <= 0.0 {
            return Err(PeriodicError::InvalidParameter);
        }
        let mut total_cells = 1usize;
        for &n in sizes {
            if n < 7 {
                return Err(PeriodicError::GridTooSmall);
            }
            total_cells = total_cells
                .checked_mul(n)
                .ok_or(PeriodicError::SizeOverflow)?;
        }
        if total_cells > MAX_CELLS {
            return Err(PeriodicError::SizeCapExceeded);
        }

        let mut steps = Vec::with_capacity(dims);
        let mut r_eff = Vec::with_capacity(dims);
        let mut weights = Vec::with_capacity(dims);
        let mut total_work = 0usize;

        for a in 0..dims {
            let len_a = lengths[a];
            let d_a = diffs[a];
            if !len_a.is_finite() || len_a <= 0.0 || !d_a.is_finite() || d_a < 0.0 {
                return Err(PeriodicError::InvalidParameter);
            }
            if d_a == 0.0 {
                steps.push(0);
                r_eff.push(0.0);
                weights.push([1.0, 0.0, 0.0, 0.0]);
                continue;
            }
            let h_a = len_a / sizes[a] as f64;
            let s_a = d_a * t / (h_a * h_a);
            if !s_a.is_finite() || s_a < 0.2 {
                return Err(PeriodicError::ShortInterval);
            }
            let fewest = (2.5 * s_a).ceil();
            let m_a = if eighth {
                (s_a / STAR_R8)
                    .round()
                    .max(fewest)
                    .min((5.0 * s_a).floor().max(fewest)) as usize
            } else {
                fewest as usize
            };
            let work_a = total_cells
                .checked_mul(m_a)
                .ok_or(PeriodicError::WorkCapExceeded)?;
            total_work = total_work
                .checked_add(work_a)
                .ok_or(PeriodicError::WorkCapExceeded)?;
            if total_work > MAX_WORK {
                return Err(PeriodicError::WorkCapExceeded);
            }
            let r_a = s_a / m_a as f64;
            let w_a = checked_stencil(r_a)?;
            steps.push(m_a);
            r_eff.push(r_a);
            weights.push(w_a);
        }

        Ok(Self {
            dims,
            sizes: sizes.to_vec(),
            lengths: lengths.to_vec(),
            diffs: diffs.to_vec(),
            steps,
            r_eff,
            weights,
            target: PeriodicEvolutionTarget::ContinuumHeatEquation,
            total_cells,
        })
    }

    pub fn count(&self) -> usize {
        self.total_cells
    }

    /// Reference S24-style advance (uses `(j / stride) % n` and `(i + k) % n`).
    pub fn advance(&self, input: &[f64]) -> Result<Vec<f64>, PeriodicError> {
        if input.len() != self.total_cells || input.iter().any(|x| !x.is_finite() || *x < 0.0) {
            return Err(PeriodicError::InvalidDensity);
        }
        let mut a = input.to_vec();
        let mut b = vec![0.0; a.len()];
        let mut stride = 1usize;
        for axis in 0..self.dims {
            let n = self.sizes[axis];
            let m = self.steps[axis];
            let w = self.weights[axis];
            for _ in 0..m {
                for (j, v) in b.iter_mut().enumerate() {
                    let i = (j / stride) % n;
                    let base = j - i * stride;
                    let mut acc = w[0] * a[j];
                    for k in 1..=3 {
                        acc += w[k] * a[base + ((i + k) % n) * stride];
                        acc += w[k] * a[base + ((i + n - k) % n) * stride];
                    }
                    *v = acc;
                }
                std::mem::swap(&mut a, &mut b);
            }
            stride *= n;
        }
        if a.iter().any(|x| !x.is_finite() || *x < 0.0) {
            return Err(PeriodicError::InvalidDensity);
        }
        Ok(a)
    }

    /// Returns cell center coordinates `(x, y, z)` (unused axes 0.0).
    pub fn centre(&self, cell: usize) -> [f64; 3] {
        let mut rem = cell;
        let mut c = [0.0; 3];
        for a in 0..self.dims {
            let idx = rem % self.sizes[a];
            rem /= self.sizes[a];
            c[a] = (idx as f64 + 0.5) * (self.lengths[a] / self.sizes[a] as f64);
        }
        c
    }
}

fn eval_cos_mode(op: &AnisotropicPeriodicHeat, k: &[usize]) -> Vec<f64> {
    (0..op.count())
        .map(|cell| {
            let c = op.centre(cell);
            let mut prod = 1.0;
            for a in 0..op.dims {
                let w = 2.0 * PI * k[a] as f64 / op.lengths[a];
                prod *= (w * c[a]).cos();
            }
            1.0 + 0.5 * prod
        })
        .collect()
}

fn mode_metrics(x: &[f64], y: &[f64], exact: f64) -> (f64, f64, f64, f64) {
    let min_val = y.iter().copied().fold(f64::INFINITY, f64::min);
    let m0 = neumaier_sum(x.iter().copied());
    let m1 = neumaier_sum(y.iter().copied());
    let drift = (m1 / m0 - 1.0).abs();
    let den: f64 = x.iter().map(|z| (z - 1.0).powi(2)).sum();
    let rms = (x
        .iter()
        .zip(y)
        .map(|(a, b)| ((b - 1.0) - exact * (a - 1.0)).powi(2))
        .sum::<f64>()
        / den)
        .sqrt();
    let amp = x
        .iter()
        .zip(y)
        .map(|(a, b)| (b - 1.0) * (a - 1.0))
        .sum::<f64>()
        / den;
    (min_val, drift, rms, amp)
}

pub fn run_cli() {
    println!("kind,label,n,steps,r_eff,m8_resid,min_val,mass_drift,rel_rms,amp_ratio");

    // 1. Rounding jumps across m = round(s / STAR_R8) boundaries (jumps at 4.5 and 5.5).
    let n_j = 32usize;
    let h_j = 2.0 * PI / n_j as f64;
    let d_j = 0.5;
    for (label, s) in [
        ("s_4p0_star", 4.0 * STAR_R8),
        ("s_4p5m_star", 4.5 * STAR_R8 - 1e-3),
        ("s_4p5p_star", 4.5 * STAR_R8 + 1e-3),
        ("s_5p0_star", 5.0 * STAR_R8),
        ("s_5p5m_star", 5.5 * STAR_R8 - 1e-3),
        ("s_5p5p_star", 5.5 * STAR_R8 + 1e-3),
    ] {
        let t = s * h_j * h_j / d_j;
        let op = AnisotropicPeriodicHeat::new(&[n_j, 8], &[2.0 * PI, 2.0 * PI], &[d_j, 0.0], t, true)
            .unwrap();
        let r = op.r_eff[0];
        let w = op.weights[0];
        let m8 = 2.0 * (1..=3usize).map(|k| w[k] * (k as f64).powi(8)).sum::<f64>();
        let m8_res = (m8 - 1680.0 * r.powi(4)).abs();
        let x = eval_cos_mode(&op, &[2, 0]);
        let y = op.advance(&x).unwrap();
        let exact = (-d_j * 4.0 * t).exp();
        let (mn, dr, rms, amp) = mode_metrics(&x, &y, exact);
        println!(
            "rounding_jump,{label},{n_j},{},{r:.17e},{m8_res:.17e},{mn:.17e},{dr:.17e},{rms:.17e},{:.17e}",
            op.steps[0],
            amp / exact
        );
    }

    // 2. Repeated short calls (r pinned at 0.25 != STAR_R8) vs single fixed-horizon call (eighth=true).
    for n in [16usize, 32, 64] {
        let h = 2.0 * PI / n as f64;
        let d = 0.5;
        let t_total = 0.4;
        let op_single =
            AnisotropicPeriodicHeat::new(&[n, n], &[2.0 * PI, 2.0 * PI], &[d, d], t_total, true)
                .unwrap();
        let x = eval_cos_mode(&op_single, &[2, 2]);
        let exact = (-d * 8.0 * t_total).exp();
        let ys = op_single.advance(&x).unwrap();
        let (mns, drs, rmss, amps) = mode_metrics(&x, &ys, exact);
        println!(
            "single_fixed_r8,n{n},{n},{},{:.17e},0.0,{mns:.17e},{drs:.17e},{rmss:.17e},{:.17e}",
            op_single.steps[0],
            op_single.r_eff[0],
            amps / exact
        );

        let k_calls = (d * t_total / (0.25 * h * h)).round().max(1.0) as usize;
        let t_call = t_total / k_calls as f64;
        let op_short =
            AnisotropicPeriodicHeat::new(&[n, n], &[2.0 * PI, 2.0 * PI], &[d, d], t_call, false)
                .unwrap();
        let mut yr = x.clone();
        for _ in 0..k_calls {
            yr = op_short.advance(&yr).unwrap();
        }
        let (mnr, drr, rmsr, ampr) = mode_metrics(&x, &yr, exact);
        println!(
            "repeated_short_r025,n{n}_k{k_calls},{n},{k_calls},{:.17e},0.0,{mnr:.17e},{drr:.17e},{rmsr:.17e},{:.17e}",
            op_short.r_eff[0],
            ampr / exact
        );
    }

    // 3. High-frequency / near-Nyquist modes (N=32, D=0.5, T=0.05)
    let n_hf = 32usize;
    let d_hf = 0.5;
    let t_hf = 0.05;
    let op_hf =
        AnisotropicPeriodicHeat::new(&[n_hf, 8], &[2.0 * PI, 2.0 * PI], &[d_hf, 0.0], t_hf, true)
            .unwrap();
    for k in [1usize, 2, 8, 15] {
        let x = eval_cos_mode(&op_hf, &[k, 0]);
        let y = op_hf.advance(&x).unwrap();
        let exact = (-d_hf * (k * k) as f64 * t_hf).exp();
        let (mn, dr, rms, amp) = mode_metrics(&x, &y, exact);
        println!(
            "high_freq,k{k},{n_hf},{},{:.17e},0.0,{mn:.17e},{dr:.17e},{rms:.17e},{:.17e}",
            op_hf.steps[0],
            op_hf.r_eff[0],
            amp / exact
        );
    }

    // 4. Anisotropic 2D grid and diffusivity: (16, 32), (2pi, 4pi), (0.5, 0.2)
    let op_an =
        AnisotropicPeriodicHeat::new(&[16, 32], &[2.0 * PI, 4.0 * PI], &[0.5, 0.2], 0.4, true)
            .unwrap();
    let xa = eval_cos_mode(&op_an, &[1, 1]);
    let ya = op_an.advance(&xa).unwrap();
    let ex_an = (-(0.5_f64 * 1.0 + 0.2 * 0.25) * 0.4).exp();
    let (mna, dra, rmsa, ampa) = mode_metrics(&xa, &ya, ex_an);
    println!(
        "anisotropic_2d,16x32_dx05_dy02,32,{},{:.17e},0.0,{mna:.17e},{dra:.17e},{rmsa:.17e},{:.17e}",
        op_an.steps[1],
        op_an.r_eff[1],
        ampa / ex_an
    );

    // 5. Long accumulation (~2000 steps per axis) on 2D 16x16 impulse & smooth
    let h_l = 2.0 * PI / 16.0;
    let d_l = 0.5;
    let t_long = 2000.0 * STAR_R8 * h_l * h_l / d_l;
    let op_l =
        AnisotropicPeriodicHeat::new(&[16, 16], &[2.0 * PI, 2.0 * PI], &[d_l, d_l], t_long, true)
            .unwrap();
    let mut x_imp = vec![0.0; 256];
    x_imp[0] = 1.0;
    let y_imp = op_l.advance(&x_imp).unwrap();
    let mn_l = y_imp.iter().copied().fold(f64::INFINITY, f64::min);
    let dr_l = (neumaier_sum(y_imp.iter().copied()) - 1.0).abs();
    println!(
        "long_accum,m2000_impulse,16,{},{:.17e},0.0,{mn_l:.17e},{dr_l:.17e},0.0,1.0",
        op_l.steps[0], op_l.r_eff[0]
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_short_call_and_verifies_anisotropic_2d_exact_decay() {
        assert_eq!(
            AnisotropicPeriodicHeat::new(&[16, 16], &[2.0 * PI, 2.0 * PI], &[0.5, 0.5], 0.01, true)
                .unwrap_err(),
            PeriodicError::ShortInterval
        );
        // Active axis with D_x=0.5, inactive axis D_y=0 allowed; small n<7 refused.
        assert_eq!(
            AnisotropicPeriodicHeat::new(&[6, 16], &[2.0 * PI, 2.0 * PI], &[0.5, 0.0], 0.5, true)
                .unwrap_err(),
            PeriodicError::GridTooSmall
        );
        let op =
            AnisotropicPeriodicHeat::new(&[16, 32], &[2.0 * PI, 4.0 * PI], &[0.5, 0.2], 0.4, true)
                .unwrap();
        assert_eq!(op.target, PeriodicEvolutionTarget::ContinuumHeatEquation);
        let x = eval_cos_mode(&op, &[1, 1]);
        let y = op.advance(&x).unwrap();
        let ex = (-(0.5_f64 * 1.0 + 0.2 * 0.25) * 0.4).exp();
        let (mn, dr, rms, _) = mode_metrics(&x, &y, ex);
        assert!(mn >= 0.0 && dr < 1e-12 && rms < 1e-5);
    }
}
