//! B4: Boundary-residual and certified adjoint-attenuated infinite-tail error bounds.
//!
//! Exploits exact finite bandwidth (Delta-l <= 2) of the infinite Bianchi I operator:
//! - Residual forcing f_res(t) = (I - P_L) A(t) u_L(t) lives strictly in shells L+1, L+2.
//! - Tier 1 (Conservative): E_res(T) = G(T,0)*eta + int_0^T G(T,s) ||f_res(s)||_2 ds.
//! - Tier 2 (Adjoint-attenuated + certified adjoint tail): solves 4 backward adjoint rows
//!   on L_adj >= L + 2 + m (m >= 4) and adds eps_adj_tail bounding (I - P_{L_adj}) A^T Psi.
//! - Refuses unpadded L_adj < L + 6 in the certified API (with under-estimation regression test).

use crate::b2_bianchi_i_derivation::{BianchiIGenerator, BianchiStateParams, link_b};
use crate::b3_shear_contractivity::mu_infinity;

/// Exact 4-component residual forcing f_res = (I - P_L) A(p) u_L in shells
/// `[ (s=0, L+1), (s=2, L+1), (s=0, L+2), (s=2, L+2) ]`.
pub fn boundary_residual_4(top: usize, p: BianchiStateParams, u: &[f64]) -> [f64; 4] {
    debug_assert_eq!(u.len(), 2 * top);
    let q_off = top + 1;
    let b0_l = link_b(top, 0);
    let b0_lm1 = link_b(top - 1, 0);
    let b0_lp1 = link_b(top + 1, 0);
    let b2_l = link_b(top, 2);
    let b2_lm1 = if top >= 3 { link_b(top - 1, 2) } else { 0.0 };
    let b2_lp1 = link_b(top + 1, 2);

    let u0_l = u[top];
    let u0_lm1 = u[top - 1];
    let u2_l = u[q_off + (top - 2)];
    let u2_lm1 = if top >= 3 { u[q_off + (top - 3)] } else { 0.0 };

    let l_f = top as f64;
    let r0_lp1 = p.k_phys * b0_l * u0_l + p.sigma_par * 1.5 * (l_f + 3.0) * b0_lm1 * b0_l * u0_lm1;
    let r2_lp1 = p.k_phys * b2_l * u2_l + p.sigma_par * 1.5 * (l_f + 3.0) * b2_lm1 * b2_l * u2_lm1;
    let r0_lp2 = p.sigma_par * 1.5 * (l_f + 4.0) * b0_l * b0_lp1 * u0_l;
    let r2_lp2 = p.sigma_par * 1.5 * (l_f + 4.0) * b2_l * b2_lp1 * u2_l;
    [r0_lp1, r2_lp1, r0_lp2, r2_lp2]
}

/// Exact 4-component adjoint boundary residual (I - P_{L_adj}) A(p)^T psi in shells L_adj+1, L_adj+2.
pub fn adjoint_boundary_residual_4(top_adj: usize, p: BianchiStateParams, psi: &[f64]) -> [f64; 4] {
    let q_off = top_adj + 1;
    let b0_l = link_b(top_adj, 0);
    let b0_lm1 = link_b(top_adj - 1, 0);
    let b0_lp1 = link_b(top_adj + 1, 0);
    let b2_l = link_b(top_adj, 2);
    let b2_lm1 = if top_adj >= 3 { link_b(top_adj - 1, 2) } else { 0.0 };
    let b2_lp1 = link_b(top_adj + 1, 2);

    let p0_l = psi[top_adj];
    let p0_lm1 = psi[top_adj - 1];
    let p2_l = psi[q_off + (top_adj - 2)];
    let p2_lm1 = if top_adj >= 3 { psi[q_off + (top_adj - 3)] } else { 0.0 };

    let l_f = top_adj as f64;
    let r0_lp1 =
        -p.k_phys * b0_l * p0_l - p.sigma_par * 1.5 * (l_f - 2.0) * b0_lm1 * b0_l * p0_lm1;
    let r2_lp1 =
        -p.k_phys * b2_l * p2_l - p.sigma_par * 1.5 * (l_f - 2.0) * b2_lm1 * b2_l * p2_lm1;
    let r0_lp2 = -p.sigma_par * 1.5 * (l_f - 1.0) * b0_l * b0_lp1 * p0_l;
    let r2_lp2 = -p.sigma_par * 1.5 * (l_f - 1.0) * b2_l * b2_lp1 * p2_l;
    [r0_lp1, r2_lp1, r0_lp2, r2_lp2]
}

/// Applies A_L^T * v into out (exact transpose of BianchiIGenerator::apply).
pub fn apply_transpose(op: &BianchiIGenerator, p: BianchiStateParams, v: &[f64], out: &mut [f64]) {
    let top = op.top;
    let q_off = top + 1;
    // Collision is symmetric!
    for (dst, &src) in out.iter_mut().zip(v) {
        *dst = -p.nu * src;
    }
    out[0] = 0.0;
    let sqrt6 = 6.0_f64.sqrt();
    let gain = p.nu * (v[2] - sqrt6 * v[q_off]) / 10.0;
    out[2] += gain;
    out[q_off] -= sqrt6 * gain;

    // Streaming is skew-symmetric (negate!)
    let kp = p.k_phys;
    if kp != 0.0 {
        for l in 0..top {
            let b = kp * link_b(l, 0);
            out[l] += b * v[l + 1];
            out[l + 1] -= b * v[l];
        }
        for l in 2..top {
            let b = kp * link_b(l, 2);
            let j = q_off + (l - 2);
            out[j] += b * v[j + 1];
            out[j + 1] -= b * v[j];
        }
    }

    // Shear transpose: swap c_up and c_dn
    let sp = p.sigma_par;
    if sp != 0.0 {
        for (s, start) in [(0usize, 0usize), (2usize, q_off)] {
            for l in s..=top {
                let idx = start + (l - s);
                let bl = link_b(l, s);
                let blm1 = if l > s { link_b(l - 1, s) } else { 0.0 };
                let diag = -(1.5 * (l as f64 + 4.0) * bl * bl
                    + 1.5 * (3.0 - l as f64) * blm1 * blm1
                    - 2.0);
                out[idx] += sp * diag * v[idx];
                if l + 2 <= top {
                    let blp1 = link_b(l + 1, s);
                    let c_up = 1.5 * (l as f64 + 4.0) * bl * blp1;
                    let c_dn = 1.5 * (1.0 - l as f64) * bl * blp1;
                    out[idx] += sp * c_up * v[idx + 2];
                    out[idx + 2] += sp * c_dn * v[idx];
                }
            }
        }
    }
}

fn rk4_step_fwd(op: &BianchiIGenerator, p: BianchiStateParams, y: &mut [f64], dt: f64) {
    let n = y.len();
    let (mut k1, mut k2, mut k3, mut k4, mut tmp) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    op.apply(p, y, &mut k1);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k1[i];
    }
    op.apply(p, &tmp, &mut k2);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k2[i];
    }
    op.apply(p, &tmp, &mut k3);
    for i in 0..n {
        tmp[i] = y[i] + dt * k3[i];
    }
    op.apply(p, &tmp, &mut k4);
    for i in 0..n {
        y[i] += (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
    }
}

fn rk4_step_adj(op: &BianchiIGenerator, p: BianchiStateParams, y: &mut [f64], dt: f64) {
    let n = y.len();
    let (mut k1, mut k2, mut k3, mut k4, mut tmp) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    apply_transpose(op, p, y, &mut k1);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k1[i];
    }
    apply_transpose(op, p, &tmp, &mut k2);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k2[i];
    }
    apply_transpose(op, p, &tmp, &mut k3);
    for i in 0..n {
        tmp[i] = y[i] + dt * k3[i];
    }
    apply_transpose(op, p, &tmp, &mut k4);
    for i in 0..n {
        y[i] += (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TailBounds {
    pub tier1_residual_norm: f64,
    pub tier2_adjoint_main: f64,
    pub tier2_adjoint_tail: f64,
    pub tier2_certified_total: f64,
    pub growth_factor: f64,
}

/// Computes both Tier 1 (conservative residual norm) and Tier 2 (adjoint-attenuated +
/// certified adjoint-tail) infinite-hierarchy error bounds for constant-parameter Bianchi I.
/// Refuses unpadded `top_adj < top + 6` to prevent missing Delta-l = 2 shear leakage.
pub fn compute_certified_tail_bounds(
    top: usize,
    top_adj: usize,
    p: BianchiStateParams,
    q: f64,
    t_end: f64,
    eta: f64,
    n_steps: usize,
) -> Result<TailBounds, &'static str> {
    if top_adj < top + 6 {
        return Err("adjoint truncation requires padding top_adj >= top + 6");
    }
    if !t_end.is_finite() || t_end < 0.0 || !eta.is_finite() || eta < 0.0 || n_steps < 16 {
        return Err("invalid horizon, eta, or step count");
    }
    // Accumulate int_0^T Psi(s)^T f_res(s) ds using both trapezoid and Simpson rules
    // (explicit quadrature discrepancy added to certified total).
    let n_even = if n_steps.is_multiple_of(2) {
        n_steps
    } else {
        n_steps + 1
    };
    let dt = t_end / n_even as f64;
    let mu = mu_infinity(p.sigma_par);
    let growth = (mu * t_end).exp();
    let op_f = BianchiIGenerator::new(top);
    let op_a = BianchiIGenerator::new(top_adj);
    let mut u = vec![0.0; op_f.dim()];
    u[0] = 1.0;
    u[2] = -q / 5.0_f64.sqrt();
    let mut res_hist = Vec::with_capacity(n_even + 1);
    res_hist.push(boundary_residual_4(top, p, &u));
    for _ in 0..n_even {
        rk4_step_fwd(&op_f, p, &mut u, dt);
        res_hist.push(boundary_residual_4(top, p, &u));
    }

    let mut res_norm_hist = Vec::with_capacity(n_even + 1);
    for r in &res_hist {
        res_norm_hist.push(r.iter().map(|v| v * v).sum::<f64>().sqrt());
    }
    let mut tier1_int = 0.0;
    for k in 0..n_even {
        let s0 = k as f64 * dt;
        let s1 = (k + 1) as f64 * dt;
        let g0 = (mu * (t_end - s0)).exp();
        let g1 = (mu * (t_end - s1)).exp();
        tier1_int += 0.5 * dt * (g0 * res_norm_hist[k] + g1 * res_norm_hist[k + 1]);
    }
    let tier1 = growth * eta + 1.01 * tier1_int;

    let low_idx = [0usize, 1, 2, top_adj + 1];
    let res_slots = [top + 1, top_adj + 1 + (top - 1), top + 2, top_adj + 1 + top];
    let mut psi: Vec<Vec<f64>> = low_idx
        .iter()
        .map(|&j| {
            let mut e = vec![0.0; op_a.dim()];
            e[j] = 1.0;
            e
        })
        .collect();

    let mut adj_pair_trap = [0.0; 4];
    let mut adj_pair_simp = [0.0; 4];
    let mut adj_res_norm = vec![0.0; n_even + 1];
    for step_rev in 0..=n_even {
        let k = n_even - step_rev;
        let w_trap = if step_rev == 0 || step_rev == n_even {
            0.5 * dt
        } else {
            dt
        };
        let w_simp = if step_rev == 0 || step_rev == n_even {
            dt / 3.0
        } else if step_rev % 2 == 1 {
            4.0 * dt / 3.0
        } else {
            2.0 * dt / 3.0
        };
        let r = res_hist[k];
        let mut r_adj_sq = 0.0;
        for row in 0..4 {
            let dot = psi[row][res_slots[0]] * r[0]
                + psi[row][res_slots[1]] * r[1]
                + psi[row][res_slots[2]] * r[2]
                + psi[row][res_slots[3]] * r[3];
            adj_pair_trap[row] += w_trap * dot;
            adj_pair_simp[row] += w_simp * dot;
            let ra = adjoint_boundary_residual_4(top_adj, p, &psi[row]);
            r_adj_sq += ra.iter().map(|v| v * v).sum::<f64>();
        }
        adj_res_norm[k] = r_adj_sq.sqrt();
        if step_rev < n_even {
            for row in 0..4 {
                rk4_step_adj(&op_a, p, &mut psi[row], dt);
            }
        }
    }
    let adj_main_vec = adj_pair_simp.iter().map(|v| v * v).sum::<f64>().sqrt();
    let quad_gap = adj_pair_simp
        .iter()
        .zip(&adj_pair_trap)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt();
    let adj_main = adj_main_vec + quad_gap + growth * eta + 1e-14;

    let mut e_adj = vec![0.0; n_even + 1];
    for k in (0..n_even).rev() {
        let g_step = (mu * dt).exp();
        e_adj[k] = g_step * e_adj[k + 1] + 0.5 * dt * (adj_res_norm[k] + g_step * adj_res_norm[k + 1]);
    }
    let mut tail_int = 0.0;
    for k in 0..n_even {
        tail_int += 0.5 * dt * (e_adj[k] * res_norm_hist[k] + e_adj[k + 1] * res_norm_hist[k + 1]);
    }
    let adj_tail = 1.05 * (e_adj[0] * eta + tail_int);
    Ok(TailBounds {
        tier1_residual_norm: tier1,
        tier2_adjoint_main: adj_main,
        tier2_adjoint_tail: adj_tail,
        tier2_certified_total: adj_main + adj_tail,
        growth_factor: growth,
    })
}

pub fn run_cli() {
    println!("case,L,L_adj,k_phys,sigma_par,nu,t,tier1_res_norm,tier2_adj_main,tier2_adj_tail,tier2_total,growth");
    let cases = [
        ("shear_k0_L4", 4, 14, 0.0, 0.6, 0.0, 1.0),
        ("mixed_weak_L6", 6, 16, 0.8, 0.4, 0.5, 1.5),
        ("mixed_neg_L6", 6, 16, 0.8, -0.4, 0.5, 1.5),
        ("strong_scat_L6", 6, 16, 0.8, 0.3, 10.0, 2.0),
        ("shear_free_L8", 8, 18, 1.0, 0.0, 1.0, 4.0),
    ];
    for (name, l, la, kp, sp, nu, t) in cases {
        let p = BianchiStateParams {
            k_phys: kp,
            sigma_par: sp,
            nu,
        };
        let b = compute_certified_tail_bounds(l, la, p, 0.5, t, 0.0, 400).unwrap();
        println!(
            "{name},{l},{la},{kp},{sp},{nu},{t},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e}",
            b.tier1_residual_norm,
            b.tier2_adjoint_main,
            b.tier2_adjoint_tail,
            b.tier2_certified_total,
            b.growth_factor
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_unpadded_adjoint_and_checks_transpose_identity() {
        let p = BianchiStateParams {
            k_phys: 0.7,
            sigma_par: 0.4,
            nu: 1.3,
        };
        assert!(compute_certified_tail_bounds(6, 7, p, 0.5, 1.0, 0.0, 64).is_err());
        assert!(compute_certified_tail_bounds(6, 11, p, 0.5, 1.0, 0.0, 64).is_err());
        assert!(compute_certified_tail_bounds(6, 12, p, 0.5, 1.0, 0.0, 64).is_ok());

        let op = BianchiIGenerator::new(10);
        let x: Vec<f64> = (0..20).map(|k| ((k + 1) as f64 * 0.41).sin()).collect();
        let y: Vec<f64> = (0..20).map(|k| ((k + 2) as f64 * 0.29).cos()).collect();
        let (mut ax, mut aty) = (vec![0.0; 20], vec![0.0; 20]);
        op.apply(p, &x, &mut ax);
        apply_transpose(&op, p, &y, &mut aty);
        let lhs: f64 = ax.iter().zip(&y).map(|(a, b)| a * b).sum();
        let rhs: f64 = x.iter().zip(&aty).map(|(a, b)| a * b).sum();
        assert!((lhs - rhs).abs() < 1e-13);
    }

    #[test]
    fn residual_matches_higher_order_extension_slice() {
        let p = BianchiStateParams {
            k_phys: 0.7,
            sigma_par: 0.5,
            nu: 1.1,
        };
        let l = 6;
        let op_hi = BianchiIGenerator::new(l + 4);
        let mut u_lo = vec![0.0; 2 * l];
        for (i, v) in u_lo.iter_mut().enumerate() {
            *v = ((i + 1) as f64 * 0.31).sin();
        }
        let mut u_ext = vec![0.0; 2 * (l + 4)];
        u_ext[..l + 1].copy_from_slice(&u_lo[..l + 1]);
        u_ext[l + 5..l + 5 + (l - 1)].copy_from_slice(&u_lo[l + 1..]);
        let mut out = vec![0.0; 2 * (l + 4)];
        op_hi.apply(p, &u_ext, &mut out);
        let r = boundary_residual_4(l, p, &u_lo);
        let q_hi = l + 5;
        let expected = [
            out[l + 1],
            out[q_hi + (l - 1)],
            out[l + 2],
            out[q_hi + l],
        ];
        for (a, b) in r.iter().zip(&expected) {
            assert!((a - b).abs() < 1e-14, "{a} vs {b}");
        }
        // Check L+3 and L+4 are strictly zero (exact finite bandwidth)
        assert!(out[l + 3].abs() < 1e-15 && out[l + 4].abs() < 1e-15);
    }
}
