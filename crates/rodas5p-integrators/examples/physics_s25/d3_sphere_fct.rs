//! D3: Pairwise anti-symmetric face-flux FCT (`SphereFctFv4`) combining nonnegative
//! radius-1 `SphereLaplacian` low-order mass transfers with exact divergence-matched
//! `SphereLaplacian4Fv` antidiffusive fluxes under Zalesak donor-outflow limiting.
//!
//! Strictly ZERO negative clipping and ZERO global renormalization.
//! Single-step updates refuse `dt > dt_pos`; multi-step uses convex SSP-RK2 (Heun).

use rodas5p_integrators::mol::v2_r2::SphereLaplacian4Fv;
use rodas5p_integrators::mol::{MolOperator, SphereGrid};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FctError {
    UnsupportedGrid,
    InvalidParameter,
    NegativeInitialState,
    ExceedsPositivityCfl,
}

impl FctError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnsupportedGrid => "unsupported_grid_requires_nt6_np5",
            Self::InvalidParameter => "invalid_parameter",
            Self::NegativeInitialState => "negative_initial_state",
            Self::ExceedsPositivityCfl => "exceeds_positivity_cfl",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FctStepReport {
    pub u: Vec<f64>,
    pub steps: usize,
    pub dt_pos: f64,
    pub min_val: f64,
    pub mass_drift: f64,
    pub limiter_active_ratio: f64,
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

/// Pairwise anti-symmetric conservative FCT wrapper for `SphereLaplacian4Fv`.
pub struct SphereFctFv4 {
    pub grid: SphereGrid,
    pub diffusivity: f64,
    c1_hi: Vec<f64>,
    c2_hi: Vec<f64>,
    az12_mass: Vec<f64>,
    c1_low: Vec<f64>,
    az_low_mass: Vec<f64>,
    dt_pos: f64,
}

impl SphereFctFv4 {
    pub fn new(grid: SphereGrid, diffusivity: f64) -> Result<Self, FctError> {
        let nt = grid.rings();
        let np = grid.longitudes();
        if nt < 6 || np < 5 {
            return Err(FctError::UnsupportedGrid);
        }
        if !diffusivity.is_finite() || diffusivity < 0.0 {
            return Err(FctError::InvalidParameter);
        }
        let r = grid.radius();
        let dt = grid.dtheta();
        let dp = grid.dphi();
        let pref = diffusivity * dp * (2.0 * (0.5 * dt).sin() / (dt * dt));

        let mut c2_hi = vec![0.0; nt.saturating_sub(2)];
        for (i, slot) in c2_hi.iter_mut().enumerate().take(nt.saturating_sub(3)).skip(1) {
            *slot = -(1.0 / 12.0) * pref * ((i as f64 + 1.5) * dt).sin();
        }
        let mut c1_hi = vec![0.0; nt - 1];
        for (k, slot) in c1_hi.iter_mut().enumerate() {
            let left_c2 = if k >= 1 && k - 1 < c2_hi.len() {
                c2_hi[k - 1]
            } else {
                0.0
            };
            let right_c2 = if k < c2_hi.len() { c2_hi[k] } else { 0.0 };
            let sin_face = ((k as f64 + 1.0) * dt).sin();
            *slot = if left_c2 != 0.0 && right_c2 != 0.0 {
                (4.0 / 3.0) * pref * sin_face
            } else {
                pref * sin_face - 2.0 * (left_c2 + right_c2)
            };
        }

        let mut c1_low = vec![0.0; nt - 1];
        for (k, slot) in c1_low.iter_mut().enumerate() {
            *slot = diffusivity * (((k as f64 + 1.0) * dt).sin() * dp / dt);
        }

        let mut az12_mass = Vec::with_capacity(nt);
        let mut az_low_mass = Vec::with_capacity(nt);
        let mut max_exit = 0.0_f64;
        for i in 0..nt {
            let area = grid.ring_area(i);
            let sin_mid = ((i as f64 + 0.5) * dt).sin();
            let az_hi = diffusivity / ((r * r) * (sin_mid * sin_mid) * (dp * dp));
            az12_mass.push(area * az_hi / 12.0);
            let az_lo = diffusivity * (dt / (sin_mid * dp));
            az_low_mass.push(az_lo);
            let north = if i > 0 { c1_low[i - 1] } else { 0.0 };
            let south = if i + 1 < nt { c1_low[i] } else { 0.0 };
            let exit = (north + south + 2.0 * az_lo) / area;
            max_exit = max_exit.max(exit);
        }

        let dt_pos = if max_exit > 0.0 {
            1.0 / max_exit
        } else {
            f64::INFINITY
        };
        Ok(Self {
            grid,
            diffusivity,
            c1_hi,
            c2_hi,
            az12_mass,
            c1_low,
            az_low_mass,
            dt_pos,
        })
    }

    pub fn dt_pos(&self) -> f64 {
        self.dt_pos
    }

    /// Evaluates exact telescoping FV4 face mass rates into `(k, j)` from `(k+1, j)` (meridional)
    /// and into `(i, j)` from `(i, (j+1)%np)` (azimuthal), and returns cell tendencies `du/dt`.
    pub fn high_order_divergence(&self, u: &[f64], out: &mut [f64]) {
        let nt = self.grid.rings();
        let np = self.grid.longitudes();
        out.fill(0.0);
        // Meridional faces k = 0..nt-2
        for k in 0..(nt - 1) {
            let c1 = self.c1_hi[k];
            let c2_l = if k >= 1 && k - 1 < self.c2_hi.len() {
                self.c2_hi[k - 1]
            } else {
                0.0
            };
            let c2_r = if k < self.c2_hi.len() {
                self.c2_hi[k]
            } else {
                0.0
            };
            for j in 0..np {
                let mut f = c1 * (u[(k + 1) * np + j] - u[k * np + j]);
                if c2_l != 0.0 {
                    f += c2_l * (u[(k + 1) * np + j] - u[(k - 1) * np + j]);
                }
                if c2_r != 0.0 {
                    f += c2_r * (u[(k + 2) * np + j] - u[k * np + j]);
                }
                out[k * np + j] += f;
                out[(k + 1) * np + j] -= f;
            }
        }
        // Azimuthal faces (i, j) between j and j+1
        for i in 0..nt {
            let az = self.az12_mass[i];
            let st = i * np;
            for j in 0..np {
                let jm1 = if j == 0 { np - 1 } else { j - 1 };
                let jp1 = (j + 1) % np;
                let jp2 = (j + 2) % np;
                let f = az
                    * (16.0 * (u[st + jp1] - u[st + j])
                        - (u[st + jp1] - u[st + jm1])
                        - (u[st + jp2] - u[st + j]));
                out[st + j] += f;
                out[st + jp1] -= f;
            }
        }
        for (c, v) in out.iter_mut().enumerate() {
            *v /= self.grid.ring_area(c / np);
        }
    }

    /// Single conservative, nonnegative Forward-Euler FCT step using Zalesak donor limiting.
    /// Returns `(m_next, limited_faces, total_faces)`.
    pub fn single_euler_mass_step(
        &self,
        m: &[f64],
        dt: f64,
    ) -> Result<(Vec<f64>, usize, usize), FctError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(FctError::InvalidParameter);
        }
        if dt > self.dt_pos * (1.0 - 1e-12) {
            return Err(FctError::ExceedsPositivityCfl);
        }
        let nt = self.grid.rings();
        let np = self.grid.longitudes();
        let n = nt * np;
        if m.len() != n {
            return Err(FctError::InvalidParameter);
        }
        let u: Vec<f64> = (0..n).map(|c| m[c] / self.grid.ring_area(c / np)).collect();

        let n_faces = (nt - 1) * np + nt * np;
        let mut m_low = m.to_vec();
        let mut q_anti = Vec::with_capacity(n_faces);
        let mut face_ab = Vec::with_capacity(n_faces);
        let mut p_minus = vec![0.0_f64; n];

        // Meridional faces: mass moves from b=(k+1,j) to a=(k,j) when flux > 0.
        for k in 0..(nt - 1) {
            let c1 = self.c1_hi[k];
            let c1_l = self.c1_low[k];
            let c2_l = if k >= 1 && k - 1 < self.c2_hi.len() {
                self.c2_hi[k - 1]
            } else {
                0.0
            };
            let c2_r = if k < self.c2_hi.len() {
                self.c2_hi[k]
            } else {
                0.0
            };
            for j in 0..np {
                let a = k * np + j;
                let b = (k + 1) * np + j;
                let f_lo = c1_l * (u[b] - u[a]);
                let mut f_hi = c1 * (u[b] - u[a]);
                if c2_l != 0.0 {
                    f_hi += c2_l * (u[b] - u[(k - 1) * np + j]);
                }
                if c2_r != 0.0 {
                    f_hi += c2_r * (u[(k + 2) * np + j] - u[a]);
                }
                let ql = dt * f_lo;
                m_low[a] += ql;
                m_low[b] -= ql;
                let qa = dt * (f_hi - f_lo);
                if qa > 0.0 {
                    p_minus[b] += qa;
                } else if qa < 0.0 {
                    p_minus[a] -= qa;
                }
                q_anti.push(qa);
                face_ab.push((a, b));
            }
        }
        // Azimuthal faces: mass moves from b=(i,j+1) to a=(i,j) when flux > 0.
        for i in 0..nt {
            let az = self.az12_mass[i];
            let az_l = self.az_low_mass[i];
            let st = i * np;
            for j in 0..np {
                let jm1 = if j == 0 { np - 1 } else { j - 1 };
                let jp1 = (j + 1) % np;
                let jp2 = (j + 2) % np;
                let a = st + j;
                let b = st + jp1;
                let f_lo = az_l * (u[b] - u[a]);
                let f_hi = az
                    * (16.0 * (u[b] - u[a]) - (u[b] - u[st + jm1]) - (u[st + jp2] - u[a]));
                let ql = dt * f_lo;
                m_low[a] += ql;
                m_low[b] -= ql;
                let qa = dt * (f_hi - f_lo);
                if qa > 0.0 {
                    p_minus[b] += qa;
                } else if qa < 0.0 {
                    p_minus[a] -= qa;
                }
                q_anti.push(qa);
                face_ab.push((a, b));
            }
        }

        // Donor outflow limiting ratios (zero clipping, zero global renormalization).
        let cap = 1.0 - 16.0 * f64::EPSILON;
        let mut r_minus = vec![1.0_f64; n];
        for i in 0..n {
            if p_minus[i] > 0.0 {
                let avail = cap * m_low[i].max(0.0);
                r_minus[i] = (avail / p_minus[i]).min(1.0);
            }
        }

        let mut m_next = m_low;
        let mut limited = 0usize;
        for (&qa, &(a, b)) in q_anti.iter().zip(&face_ab) {
            if qa > 0.0 {
                let alpha = r_minus[b];
                if alpha < 1.0 {
                    limited += 1;
                }
                let corr = alpha * qa;
                m_next[a] += corr;
                m_next[b] -= corr;
            } else if qa < 0.0 {
                let alpha = r_minus[a];
                if alpha < 1.0 {
                    limited += 1;
                }
                let corr = alpha * (-qa);
                m_next[a] -= corr;
                m_next[b] += corr;
            }
        }
        Ok((m_next, limited, n_faces))
    }

    /// Convex 2-stage SSP-RK2 (Heun) substepped FCT evolution over `[0, t_end]`.
    pub fn advance_ssp_rk2(
        &self,
        u0: &[f64],
        t_end: f64,
        cfl_safety: f64,
    ) -> Result<FctStepReport, FctError> {
        let n = self.grid.count();
        let np = self.grid.longitudes();
        if u0.len() != n || !t_end.is_finite() || t_end < 0.0 || !(0.0 < cfl_safety && cfl_safety < 1.0) {
            return Err(FctError::InvalidParameter);
        }
        if u0.iter().any(|&v| !v.is_finite() || v < 0.0) {
            return Err(FctError::NegativeInitialState);
        }
        let mut m: Vec<f64> = (0..n).map(|c| self.grid.ring_area(c / np) * u0[c]).collect();
        let m0_tot = neumaier_sum(m.iter().copied());
        if t_end == 0.0 {
            let min_val = u0.iter().copied().fold(f64::INFINITY, f64::min);
            return Ok(FctStepReport {
                u: u0.to_vec(),
                steps: 0,
                dt_pos: self.dt_pos,
                min_val,
                mass_drift: 0.0,
                limiter_active_ratio: 0.0,
            });
        }
        let dt_cap = cfl_safety * self.dt_pos;
        let steps = (t_end / dt_cap).ceil().max(1.0) as usize;
        let dt = t_end / steps as f64;
        let mut limited_sum = 0usize;
        let mut total_sum = 0usize;
        for _ in 0..steps {
            let (m1, l1, t1) = self.single_euler_mass_step(&m, dt)?;
            let (m2, l2, t2) = self.single_euler_mass_step(&m1, dt)?;
            for i in 0..n {
                m[i] = 0.5 * m[i] + 0.5 * m2[i];
            }
            limited_sum += l1 + l2;
            total_sum += t1 + t2;
        }
        let m_tot = neumaier_sum(m.iter().copied());
        let u: Vec<f64> = (0..n).map(|c| m[c] / self.grid.ring_area(c / np)).collect();
        let min_val = u.iter().copied().fold(f64::INFINITY, f64::min);
        Ok(FctStepReport {
            u,
            steps,
            dt_pos: self.dt_pos,
            min_val,
            mass_drift: m_tot - m0_tot,
            limiter_active_ratio: if total_sum > 0 {
                limited_sum as f64 / total_sum as f64
            } else {
                0.0
            },
        })
    }
}

pub fn run_cli() {
    let g = SphereGrid::new(16, 32, 1.0).unwrap();
    let d = 0.5;
    let fct = SphereFctFv4::new(g.clone(), d).unwrap();
    let op4 = SphereLaplacian4Fv::new(g.clone(), d).unwrap();

    // Check exact face-flux divergence match against SphereLaplacian4Fv
    let probe: Vec<f64> = (0..g.count()).map(|c| ((c + 1) as f64 * 0.37).sin() + 2.0).collect();
    let mut div_fct = vec![0.0; g.count()];
    let mut div_fv4 = vec![0.0; g.count()];
    fct.high_order_divergence(&probe, &mut div_fct);
    op4.apply_into(0.0, &probe, &mut div_fv4).unwrap();
    let div_err = div_fct
        .iter()
        .zip(&div_fv4)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);

    let t_end = 2e-4;
    let mut u_eq = vec![0.0; g.count()];
    u_eq[8 * 32 + 16] = 1.0 / g.ring_area(8);
    let mut u_pol = vec![0.0; g.count()];
    u_pol[0] = 1.0 / g.ring_area(0);
    let u_smooth: Vec<f64> = (0..g.count())
        .map(|c| {
            let (th, ph) = g.centre(c);
            1.0 + 0.4 * th.sin().powi(2) * (2.0 * ph).cos()
        })
        .collect();

    println!("case_id,steps,dt_pos,div_match_err,min_val,mass_drift,limiter_active_ratio,oversize_refused");
    let m_eq: Vec<f64> = (0..g.count()).map(|c| g.ring_area(c / 32) * u_eq[c]).collect();
    let refused = fct.single_euler_mass_step(&m_eq, fct.dt_pos() * 1.1).err()
        == Some(FctError::ExceedsPositivityCfl);

    for (name, u0) in [
        ("eq_impulse", &u_eq),
        ("polar_impulse", &u_pol),
        ("smooth_positive", &u_smooth),
    ] {
        let rep = fct.advance_ssp_rk2(u0, t_end, 0.5).unwrap();
        println!(
            "{name},{},{:.17e},{div_err:.17e},{:.17e},{:.17e},{:.17e},{refused}",
            rep.steps, rep.dt_pos, rep.min_val, rep.mass_drift, rep.limiter_active_ratio
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_face_divergence_matches_sphere_fv4() {
        let g = SphereGrid::new(12, 24, 1.3).unwrap();
        let fct = SphereFctFv4::new(g.clone(), 0.7).unwrap();
        let op4 = SphereLaplacian4Fv::new(g.clone(), 0.7).unwrap();
        let u: Vec<f64> = (0..g.count()).map(|c| ((c + 3) as f64 * 0.19).cos() + 1.5).collect();
        let mut a = vec![0.0; g.count()];
        let mut b = vec![0.0; g.count()];
        fct.high_order_divergence(&u, &mut a);
        op4.apply_into(0.0, &u, &mut b).unwrap();
        let max_err = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        assert!(max_err <= 1e-12, "divergence mismatch: {max_err}");
    }

    #[test]
    fn fct_preserves_positivity_mass_and_refuses_oversize_step() {
        let g = SphereGrid::new(16, 32, 1.0).unwrap();
        let fct = SphereFctFv4::new(g.clone(), 0.5).unwrap();
        let mut u0 = vec![0.0; g.count()];
        u0[8 * 32 + 16] = 1.0 / g.ring_area(8);
        let m0: Vec<f64> = (0..g.count()).map(|c| g.ring_area(c / 32) * u0[c]).collect();
        assert_eq!(
            fct.single_euler_mass_step(&m0, fct.dt_pos() * 1.05).unwrap_err(),
            FctError::ExceedsPositivityCfl
        );
        assert_eq!(
            SphereFctFv4::new(SphereGrid::new(4, 8, 1.0).unwrap(), 0.5).err(),
            Some(FctError::UnsupportedGrid)
        );
        let rep = fct.advance_ssp_rk2(&u0, 2e-4, 0.5).unwrap();
        assert!(rep.min_val >= 0.0, "negative density: {}", rep.min_val);
        assert!(rep.mass_drift.abs() < 1e-13, "mass drift: {}", rep.mass_drift);
        assert!(rep.limiter_active_ratio > 0.0);

        // Smooth positive field needs zero limiting.
        let u_s: Vec<f64> = (0..g.count())
            .map(|c| {
                let (th, ph) = g.centre(c);
                1.0 + 0.4 * th.sin().powi(2) * (2.0 * ph).cos()
            })
            .collect();
        let rs = fct.advance_ssp_rk2(&u_s, 2e-4, 0.5).unwrap();
        assert!(rs.min_val > 0.5 && rs.limiter_active_ratio == 0.0);
        assert!(rs.mass_drift.abs() < 1e-12);
    }
}
