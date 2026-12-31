//! G2: Sphere diffusion operator simultaneously achieving strict nonnegativity,
//! exact area-weighted mass conservation (zero clipping, zero global renormalization),
//! and simultaneous 4th-order space-time accuracy (`SphereFctSspRk104`).
//!
//! Theoretical foundation (MathHarness 3.2.2 + Lean 4.36.0 + Wolfram):
//! - Barrier M2a (`C215340cb4c`, `PROVED_FORMAL_KERNEL`): `j^4 >= j^2` on `Z`, so no
//!   fixed linear local nonnegative stencil can annihilate the 4th moment (`M_4 >= 2 D h^2 > 0`).
//! - Conservation & nonnegativity M2b (`C57356e8fd3`, `PROVED_FORMAL_KERNEL`): pairwise
//!   anti-symmetric face mass transfers preserve exact `sum_i A_i u_i`, donor outflow
//!   limiting keeps `m_low + q_in - alpha * p_out >= 0`, and convex SSP combinations
//!   preserve both invariants across every stage.
//! - Ketcheson (2008) 10-stage 4th-order convex `SSP-RK(10,4)` (all 8 rooted-tree Butcher
//!   conditions exact in Lean `ssp_rk104_butcher_trees_order4_exact` & Wolfram W2):
//!   effective SSP step limit `dt <= 6 * cfl_safety * dt_pos` (3x larger than `SSP-RK2`
//!   at equal elementary Euler CFL safety, 4th order in time instead of 2nd).
//! - 2-pass iterative Zalesak donor-outflow limiting: identical to unconstrained `FV4`
//!   on smooth strictly positive regions (`limiter_active_ratio == 0.0`), while recovering
//!   additional antidiffusive mass transfer near steep fronts without ever producing `< 0`.

use std::f64::consts::PI;

use rodas5p_integrators::mol::SphereGrid;

use crate::d3_sphere_fct::{FctError, FctStepReport};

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

#[derive(Clone, Debug)]
pub struct G2StepReport {
    pub inner: FctStepReport,
    pub pass2_recovered_faces: usize,
    pub scheme: &'static str,
}

/// Pairwise anti-symmetric conservative FCT operator with 2-pass Zalesak donor limiting
/// and convex high-order SSP time integrators (`SSP-RK3` Shu-Osher and `SSP-RK(10,4)` Ketcheson).
pub struct SphereFctSspRk104 {
    pub grid: SphereGrid,
    c1_hi: Vec<f64>,
    c2_hi: Vec<f64>,
    az12_mass: Vec<f64>,
    c1_low: Vec<f64>,
    az_low_mass: Vec<f64>,
    dt_pos: f64,
}

impl SphereFctSspRk104 {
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
        for (i, slot) in c2_hi
            .iter_mut()
            .enumerate()
            .take(nt.saturating_sub(3))
            .skip(1)
        {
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

    /// 2-pass iterative Zalesak donor-outflow Forward-Euler mass step.
    /// Zero clipping, zero global renormalization; guarantees exact mass conservation and `m >= 0`
    /// whenever `dt <= dt_pos` and `m >= 0`.
    /// Returns `(m_next, limited_faces_pass1, pass2_recovered_faces, total_faces)`.
    pub fn euler_mass_step_2pass(
        &self,
        m: &[f64],
        dt: f64,
    ) -> Result<(Vec<f64>, usize, usize, usize), FctError> {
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

        // Meridional faces: positive flux transfers mass from b=(k+1,j) to a=(k,j).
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
        // Azimuthal faces: positive flux transfers mass from b=(i,j+1) to a=(i,j).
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
                let f_hi =
                    az * (16.0 * (u[b] - u[a]) - (u[b] - u[st + jm1]) - (u[st + jp2] - u[a]));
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

        let cap = 1.0 - 16.0 * f64::EPSILON;
        // Pass 1: donor outflow limiting on m_low.
        let mut r1 = vec![1.0_f64; n];
        for i in 0..n {
            if p_minus[i] > 0.0 {
                r1[i] = ((cap * m_low[i].max(0.0)) / p_minus[i]).min(1.0);
            }
        }
        let mut m1 = m_low;
        let mut limited1 = 0usize;
        let mut q_rem = vec![0.0_f64; n_faces];
        let mut p_minus2 = vec![0.0_f64; n];
        for idx in 0..n_faces {
            let qa = q_anti[idx];
            let (a, b) = face_ab[idx];
            if qa > 0.0 {
                let alpha = r1[b];
                if alpha < 1.0 {
                    limited1 += 1;
                    let rem = (1.0 - alpha) * qa;
                    q_rem[idx] = rem;
                    p_minus2[b] += rem;
                }
                let corr = alpha * qa;
                m1[a] += corr;
                m1[b] -= corr;
            } else if qa < 0.0 {
                let alpha = r1[a];
                if alpha < 1.0 {
                    limited1 += 1;
                    let rem = (1.0 - alpha) * (-qa);
                    q_rem[idx] = -rem;
                    p_minus2[a] += rem;
                }
                let corr = alpha * (-qa);
                m1[a] -= corr;
                m1[b] += corr;
            }
        }

        // Pass 2: recover additional antidiffusive mass transfer against updated m1 >= 0.
        let mut recovered2 = 0usize;
        if limited1 > 0 {
            let mut r2 = vec![1.0_f64; n];
            for i in 0..n {
                if p_minus2[i] > 0.0 {
                    r2[i] = ((cap * m1[i].max(0.0)) / p_minus2[i]).min(1.0);
                }
            }
            for idx in 0..n_faces {
                let qr = q_rem[idx];
                if qr == 0.0 {
                    continue;
                }
                let (a, b) = face_ab[idx];
                if qr > 0.0 {
                    let alpha = r2[b];
                    if alpha > 0.0 {
                        recovered2 += 1;
                        let corr = alpha * qr;
                        m1[a] += corr;
                        m1[b] -= corr;
                    }
                } else {
                    let alpha = r2[a];
                    if alpha > 0.0 {
                        recovered2 += 1;
                        let corr = alpha * (-qr);
                        m1[a] -= corr;
                        m1[b] += corr;
                    }
                }
            }
        }

        Ok((m1, limited1, recovered2, n_faces))
    }

    fn init_mass_and_validate(
        &self,
        u0: &[f64],
        t_end: f64,
        cfl_safety: f64,
    ) -> Result<(Vec<f64>, f64), FctError> {
        let n = self.grid.count();
        let np = self.grid.longitudes();
        if u0.len() != n
            || !t_end.is_finite()
            || t_end < 0.0
            || !(0.0 < cfl_safety && cfl_safety < 1.0)
        {
            return Err(FctError::InvalidParameter);
        }
        if u0.iter().any(|&v| !v.is_finite() || v < 0.0) {
            return Err(FctError::NegativeInitialState);
        }
        let m: Vec<f64> = (0..n)
            .map(|c| self.grid.ring_area(c / np) * u0[c])
            .collect();
        let m0 = neumaier_sum(m.iter().copied());
        Ok((m, m0))
    }

    fn finalize_report(
        &self,
        m: Vec<f64>,
        m0_tot: f64,
        steps: usize,
        limited_sum: usize,
        recovered2_sum: usize,
        total_sum: usize,
        scheme: &'static str,
    ) -> G2StepReport {
        let np = self.grid.longitudes();
        let m_tot = neumaier_sum(m.iter().copied());
        let u: Vec<f64> = m
            .into_iter()
            .enumerate()
            .map(|(c, mc)| mc / self.grid.ring_area(c / np))
            .collect();
        let min_val = u.iter().copied().fold(f64::INFINITY, f64::min);
        let ratio = if total_sum > 0 {
            limited_sum as f64 / total_sum as f64
        } else {
            0.0
        };
        G2StepReport {
            inner: FctStepReport {
                u,
                steps,
                dt_pos: self.dt_pos,
                min_val,
                mass_drift: m_tot - m0_tot,
                limiter_active_ratio: ratio,
            },
            pass2_recovered_faces: recovered2_sum,
            scheme,
        }
    }

    /// 2-stage convex SSP-RK2 (Heun), macro step `dt <= cfl_safety * dt_pos`.
    pub fn advance_ssp_rk2(
        &self,
        u0: &[f64],
        t_end: f64,
        cfl_safety: f64,
    ) -> Result<G2StepReport, FctError> {
        let (mut m, m0_tot) = self.init_mass_and_validate(u0, t_end, cfl_safety)?;
        if t_end == 0.0 {
            return Ok(self.finalize_report(m, m0_tot, 0, 0, 0, 0, "ssp_rk2"));
        }
        let n = m.len();
        let steps = (t_end / (cfl_safety * self.dt_pos)).ceil().max(1.0) as usize;
        let dt = t_end / steps as f64;
        let (mut lim, mut rec, mut tot) = (0usize, 0usize, 0usize);
        for _ in 0..steps {
            let (m1, l1, r1, t1) = self.euler_mass_step_2pass(&m, dt)?;
            let (m2, l2, r2, t2) = self.euler_mass_step_2pass(&m1, dt)?;
            for i in 0..n {
                m[i] = 0.5 * m[i] + 0.5 * m2[i];
            }
            lim += l1 + l2;
            rec += r1 + r2;
            tot += t1 + t2;
        }
        Ok(self.finalize_report(m, m0_tot, steps, lim, rec, tot, "ssp_rk2"))
    }

    /// 3-stage convex Shu-Osher SSP-RK3, macro step `dt <= cfl_safety * dt_pos`.
    pub fn advance_ssp_rk3(
        &self,
        u0: &[f64],
        t_end: f64,
        cfl_safety: f64,
    ) -> Result<G2StepReport, FctError> {
        let (mut m, m0_tot) = self.init_mass_and_validate(u0, t_end, cfl_safety)?;
        if t_end == 0.0 {
            return Ok(self.finalize_report(m, m0_tot, 0, 0, 0, 0, "ssp_rk3"));
        }
        let n = m.len();
        let steps = (t_end / (cfl_safety * self.dt_pos)).ceil().max(1.0) as usize;
        let dt = t_end / steps as f64;
        let (mut lim, mut rec, mut tot) = (0usize, 0usize, 0usize);
        for _ in 0..steps {
            let (m1, l1, r1, t1) = self.euler_mass_step_2pass(&m, dt)?;
            let (e1, l2, r2, t2) = self.euler_mass_step_2pass(&m1, dt)?;
            let m2: Vec<f64> = (0..n).map(|i| 0.75 * m[i] + 0.25 * e1[i]).collect();
            let (e2, l3, r3, t3) = self.euler_mass_step_2pass(&m2, dt)?;
            for i in 0..n {
                m[i] = (1.0 / 3.0) * m[i] + (2.0 / 3.0) * e2[i];
            }
            lim += l1 + l2 + l3;
            rec += r1 + r2 + r3;
            tot += t1 + t2 + t3;
        }
        Ok(self.finalize_report(m, m0_tot, steps, lim, rec, tot, "ssp_rk3"))
    }

    /// 10-stage 4th-order convex Ketcheson (2008) SSP-RK(10,4) with purely nonnegative
    /// convex combinations and effective SSP coefficient `C = 6`:
    /// macro step `dt <= 6 * cfl_safety * dt_pos`, elementary Euler step `dt_sub = dt / 6 < dt_pos`.
    pub fn advance_ssp_rk104(
        &self,
        u0: &[f64],
        t_end: f64,
        cfl_safety: f64,
    ) -> Result<G2StepReport, FctError> {
        let (mut m, m0_tot) = self.init_mass_and_validate(u0, t_end, cfl_safety)?;
        if t_end == 0.0 {
            return Ok(self.finalize_report(m, m0_tot, 0, 0, 0, 0, "ssp_rk104"));
        }
        let n = m.len();
        let macro_cap = 6.0 * cfl_safety * self.dt_pos;
        let steps = (t_end / macro_cap).ceil().max(1.0) as usize;
        let dt = t_end / steps as f64;
        let dt_sub = dt / 6.0;
        let (mut lim, mut rec, mut tot) = (0usize, 0usize, 0usize);

        for _ in 0..steps {
            let mut w = m.clone();
            for _ in 0..5 {
                let (wn, l, r, t) = self.euler_mass_step_2pass(&w, dt_sub)?;
                w = wn;
                lim += l;
                rec += r;
                tot += t;
            }
            let w5 = w;
            // Purely nonnegative convex blend: (3/5) m^n + (2/5) W_5
            let mut y: Vec<f64> = (0..n).map(|i| 0.6 * m[i] + 0.4 * w5[i]).collect();
            for _ in 0..5 {
                let (yn, l, r, t) = self.euler_mass_step_2pass(&y, dt_sub)?;
                y = yn;
                lim += l;
                rec += r;
                tot += t;
            }
            let w10 = y;
            // Purely nonnegative convex output: (1/25) m^n + (9/25) W_5 + (3/5) W_10
            for i in 0..n {
                m[i] = 0.04 * m[i] + 0.36 * w5[i] + 0.6 * w10[i];
            }
        }
        Ok(self.finalize_report(m, m0_tot, steps, lim, rec, tot, "ssp_rk104"))
    }
}

fn eval_field(family: &str, grid: &SphereGrid, t: f64, d: f64) -> Vec<f64> {
    let r = grid.radius();
    let nt = grid.rings();
    let np = grid.longitudes();
    let d2 = (-6.0 * d * t / (r * r)).exp();
    let d3 = (-12.0 * d * t / (r * r)).exp();
    let mut u = vec![0.0_f64; nt * np];
    for i in 0..nt {
        let th = (i as f64 + 0.5) * grid.dtheta();
        let ct = th.cos();
        let st = th.sin();
        let y20 = 0.5 * (3.0 * ct * ct - 1.0);
        let y32 = st * st * ct; // proportional to Re Y_3^2
        for j in 0..np {
            let ph = (j as f64 + 0.5) * grid.dphi();
            let val = match family {
                "constant" => 1.7,
                "smooth_pos" => 1.0 + 0.3 * d2 * y20 + 0.2 * d3 * y32 * (2.0 * ph).cos(),
                "rotated_smooth" => {
                    // Tilt symmetry axis by alpha=0.7 rad around y-axis: exact l=2 harmonic!
                    let ca = 0.7_f64.cos();
                    let sa = 0.7_f64.sin();
                    let z_rot = sa * st * ph.cos() + ca * ct;
                    1.0 + 0.4 * d2 * 0.5 * (3.0 * z_rot * z_rot - 1.0)
                }
                "zero_touching" => {
                    let c = 1.0 + ct;
                    c * c * c * c
                }
                "polar_shock" => {
                    if i == 0 && j == 0 {
                        10.0 / grid.ring_area(0)
                    } else {
                        0.0
                    }
                }
                "equator_shock" => {
                    if i == nt / 2 && j == np / 2 {
                        10.0 / grid.ring_area(nt / 2)
                    } else {
                        0.0
                    }
                }
                _ => unreachable!(),
            };
            u[i * np + j] = val;
        }
    }
    u
}

fn interior_linf_err(grid: &SphereGrid, u: &[f64], u_ref: &[f64]) -> f64 {
    let nt = grid.rings();
    let np = grid.longitudes();
    let mut err = 0.0_f64;
    for i in 0..nt {
        let th = (i as f64 + 0.5) * grid.dtheta();
        if th < PI / 6.0 || th > 5.0 * PI / 6.0 {
            continue;
        }
        for j in 0..np {
            let idx = i * np + j;
            err = err.max((u[idx] - u_ref[idx]).abs());
        }
    }
    err
}

pub fn run_cli() {
    let d = 0.1_f64;
    let t_end = 0.02_f64;
    println!(
        "kind,scheme,family,nt,np,steps,min_val,mass_drift,limiter_active_ratio,pass2_recovered,interior_linf_err,all_linf_err"
    );

    // 1. Temporal order isolation on fixed grid (nt=12, np=24, larger T=0.12 so dt error dominates)
    // Export exact grid initial state / final states via fixed reference (fine SSP-RK(10,4) at cfl=0.05)
    let g_tmp = SphereGrid::new(12, 24, 1.0).unwrap();
    let op_tmp = SphereFctSspRk104::new(g_tmp.clone(), d).unwrap();
    let u0_tmp = eval_field("smooth_pos", &g_tmp, 0.0, d);
    let u_ref_tmp = op_tmp
        .advance_ssp_rk104(&u0_tmp, 0.12, 0.05)
        .unwrap()
        .inner
        .u;
    for cfl in [0.95_f64, 0.475, 0.2375, 0.11875] {
        for scheme in ["ssp_rk2", "ssp_rk3", "ssp_rk104"] {
            let rep = match scheme {
                "ssp_rk2" => op_tmp.advance_ssp_rk2(&u0_tmp, 0.12, cfl).unwrap(),
                "ssp_rk3" => op_tmp.advance_ssp_rk3(&u0_tmp, 0.12, cfl).unwrap(),
                "ssp_rk104" => op_tmp.advance_ssp_rk104(&u0_tmp, 0.12, cfl).unwrap(),
                _ => unreachable!(),
            };
            let max_e = rep
                .inner
                .u
                .iter()
                .zip(&u_ref_tmp)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);
            println!(
                "temporal_iso,{scheme},smooth_pos,12,24,{},{:.12e},{:.12e},{:.12e},{},{:.12e},{:.12e}",
                rep.inner.steps,
                rep.inner.min_val,
                rep.inner.mass_drift,
                rep.inner.limiter_active_ratio,
                rep.pass2_recovered_faces,
                max_e,
                max_e
            );
        }
    }

    // 2. Joint space-time sphere suite at 100x longer horizon T = 0.02 (nt in {16, 32, 64})
    let families = [
        "constant",
        "smooth_pos",
        "rotated_smooth",
        "zero_touching",
        "polar_shock",
        "equator_shock",
    ];
    for &nt in &[16usize, 32, 64] {
        let np = 2 * nt;
        let grid = SphereGrid::new(nt, np, 1.0).unwrap();
        let op = SphereFctSspRk104::new(grid.clone(), d).unwrap();
        for &fam in &families {
            let u0 = eval_field(fam, &grid, 0.0, d);
            let rep = op.advance_ssp_rk104(&u0, t_end, 0.85).unwrap();
            let (int_err, all_err) = if matches!(fam, "constant" | "smooth_pos" | "rotated_smooth")
            {
                let u_ex = eval_field(fam, &grid, t_end, d);
                let ie = interior_linf_err(&grid, &rep.inner.u, &u_ex);
                let ae = rep
                    .inner
                    .u
                    .iter()
                    .zip(&u_ex)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0_f64, f64::max);
                (ie, ae)
            } else {
                (f64::NAN, f64::NAN)
            };
            let ie_s = if int_err.is_finite() {
                format!("{int_err:.12e}")
            } else {
                "NA".to_string()
            };
            let ae_s = if all_err.is_finite() {
                format!("{all_err:.12e}")
            } else {
                "NA".to_string()
            };
            println!(
                "joint_suite,{},{fam},{nt},{np},{},{:.12e},{:.12e},{:.12e},{},{ie_s},{ae_s}",
                rep.scheme,
                rep.inner.steps,
                rep.inner.min_val,
                rep.inner.mass_drift,
                rep.inner.limiter_active_ratio,
                rep.pass2_recovered_faces
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssp_rk104_strictly_nonnegative_conservative_and_4th_order_interior() {
        let d = 0.1;
        let t_end = 0.02;
        for nt in [16usize, 32] {
            let g = SphereGrid::new(nt, 2 * nt, 1.0).unwrap();
            let op = SphereFctSspRk104::new(g.clone(), d).unwrap();
            for fam in [
                "polar_shock",
                "equator_shock",
                "zero_touching",
                "smooth_pos",
            ] {
                let u0 = eval_field(fam, &g, 0.0, d);
                let rep = op.advance_ssp_rk104(&u0, t_end, 0.85).unwrap();
                assert!(
                    rep.inner.min_val >= 0.0,
                    "fam={fam} nt={nt} min={}",
                    rep.inner.min_val
                );
                assert!(
                    rep.inner.mass_drift.abs() < 1e-12,
                    "drift={}",
                    rep.inner.mass_drift
                );
                if fam == "smooth_pos" {
                    assert_eq!(rep.inner.limiter_active_ratio, 0.0);
                }
            }
        }
        let g16 = SphereGrid::new(16, 32, 1.0).unwrap();
        let g32 = SphereGrid::new(32, 64, 1.0).unwrap();
        let e16 = interior_linf_err(
            &g16,
            &SphereFctSspRk104::new(g16.clone(), d)
                .unwrap()
                .advance_ssp_rk104(&eval_field("rotated_smooth", &g16, 0.0, d), t_end, 0.85)
                .unwrap()
                .inner
                .u,
            &eval_field("rotated_smooth", &g16, t_end, d),
        );
        let e32 = interior_linf_err(
            &g32,
            &SphereFctSspRk104::new(g32.clone(), d)
                .unwrap()
                .advance_ssp_rk104(&eval_field("rotated_smooth", &g32, 0.0, d), t_end, 0.85)
                .unwrap()
                .inner
                .u,
            &eval_field("rotated_smooth", &g32, t_end, d),
        );
        let order = (e16 / e32).log2();
        assert!(
            order > 3.9,
            "rotated interior order={order} (e16={e16}, e32={e32})"
        );
    }

    #[test]
    fn ssp_rk104_exceeds_cfl_refused_and_beats_rk2_in_steps() {
        let g = SphereGrid::new(16, 32, 1.0).unwrap();
        let op = SphereFctSspRk104::new(g.clone(), 0.1).unwrap();
        assert_eq!(
            op.euler_mass_step_2pass(&vec![1.0; g.count()], op.dt_pos() * 1.1)
                .unwrap_err(),
            FctError::ExceedsPositivityCfl
        );
        let u0 = eval_field("smooth_pos", &g, 0.0, 0.1);
        let r2 = op.advance_ssp_rk2(&u0, 0.02, 0.85).unwrap();
        let r104 = op.advance_ssp_rk104(&u0, 0.02, 0.85).unwrap();
        assert!(r104.inner.steps < r2.inner.steps);
    }
}
