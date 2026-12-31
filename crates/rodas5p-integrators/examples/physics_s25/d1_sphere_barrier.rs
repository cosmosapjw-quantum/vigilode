//! D1: Separate SphereLaplacian4Fv short-time negativity from radius-1 Markov
//! spatial refinement error, test center/cell-average/cell-mass conversions, and
//! verify the nonnegative linear local generator order barrier `M_4 >= h^2 M_2 = 2 D h^2 > 0`.

use rodas5p_integrators::mol::v2_r2::SphereLaplacian4Fv;
use rodas5p_integrators::mol::{MolOperator, SphereGrid, SphereLaplacian};
use std::f64::consts::PI;

fn rk4_mol(op: &dyn MolOperator, u0: &[f64], t_end: f64, steps: usize) -> Vec<f64> {
    let n = u0.len();
    let dt = t_end / steps as f64;
    let mut u = u0.to_vec();
    let (mut k1, mut k2, mut k3, mut k4, mut tmp) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    for _ in 0..steps {
        op.apply_into(0.0, &u, &mut k1).unwrap();
        for i in 0..n {
            tmp[i] = u[i] + 0.5 * dt * k1[i];
        }
        op.apply_into(0.0, &tmp, &mut k2).unwrap();
        for i in 0..n {
            tmp[i] = u[i] + 0.5 * dt * k2[i];
        }
        op.apply_into(0.0, &tmp, &mut k3).unwrap();
        for i in 0..n {
            tmp[i] = u[i] + dt * k3[i];
        }
        op.apply_into(0.0, &tmp, &mut k4).unwrap();
        for i in 0..n {
            u[i] += (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
    }
    u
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

/// Checks the exact discrete 4th-moment barrier for a symmetric local generator.
/// `M_k = D * h^{k-2} * sum_{j!=0} w_j j^k`. For `w_j >= 0` and `M_2 = 2D`,
/// `j^4 >= j^2` forces `M_4 >= h^2 M_2 = 2 D h^2 > 0`.
pub fn moment_barrier_check(diffusivity: f64, h: f64, weights: &[(i32, f64)]) -> (f64, f64, bool) {
    let m2 = diffusivity * weights.iter().map(|&(j, w)| w * (j as f64).powi(2)).sum::<f64>();
    let m4 = diffusivity * h * h * weights.iter().map(|&(j, w)| w * (j as f64).powi(4)).sum::<f64>();
    let all_nonneg = weights.iter().all(|&(_, w)| w >= 0.0);
    (m2, m4, all_nonneg)
}

pub fn y21_field(theta: f64, phi: f64) -> f64 {
    1.0 + 0.5 * theta.sin() * theta.cos() * phi.cos()
}

pub fn y32_field(theta: f64, phi: f64) -> f64 {
    1.0 + 0.5 * theta.sin().powi(2) * theta.cos() * (2.0 * phi).cos()
}

/// Exact cell average of `1 + 0.5 * sin^2(theta) * cos(theta) * cos(2 phi)` over cell `(ring, j)`.
pub fn y32_exact_cell_avg(grid: &SphereGrid, ring: usize, j: usize) -> f64 {
    let dt = grid.dtheta();
    let dp = grid.dphi();
    let t0 = ring as f64 * dt;
    let t1 = (ring + 1) as f64 * dt;
    let p0 = j as f64 * dp;
    let p1 = (j + 1) as f64 * dp;
    let theta_int = 0.25 * (t1.sin().powi(4) - t0.sin().powi(4));
    let phi_int = 0.5 * ((2.0 * p1).sin() - (2.0 * p0).sin());
    let mu_diff = t0.cos() - t1.cos();
    1.0 + 0.5 * (theta_int * phi_int) / (dp * mu_diff)
}

fn interior_l2_rel(grid: &SphereGrid, err: &[f64], exact: &[f64]) -> f64 {
    let np = grid.longitudes();
    let (mut num, mut den) = (0.0, 0.0);
    for (cell, (&e, &ex)) in err.iter().zip(exact).enumerate() {
        let ring = cell / np;
        let theta = grid.centre(cell).0;
        if (PI / 6.0..=5.0 * PI / 6.0).contains(&theta) {
            let a = grid.ring_area(ring);
            num += a * e * e;
            den += a * ex * ex;
        }
    }
    (num / den).sqrt()
}

pub fn run_cli() {
    let d = 0.5;
    let r = 1.0;

    // Section 1: Short-time negativity on SphereLaplacian4Fv vs nonnegative SphereLaplacian.
    let g16 = SphereGrid::new(16, 32, r).unwrap();
    let op4 = SphereLaplacian4Fv::new(g16.clone(), d).unwrap();
    let op2 = SphereLaplacian::new(g16.clone(), d).unwrap();
    let cell = 8 * 32 + 16;
    let mut u0 = vec![0.0; g16.count()];
    u0[cell] = 1.0 / g16.ring_area(8);
    let h16 = g16.dtheta();
    let t_scale = h16 * h16 / d;

    println!("kind,label,nt,value_a,value_b,value_c,value_d");
    for frac in [1e-5_f64, 1e-4, 1e-2] {
        let t = frac * t_scale;
        let az_max = op4.azimuth_rate(0);
        let n_sub = ((az_max * t * 16.0).ceil() as usize).max(8);
        let u4 = rk4_mol(&op4, &u0, t, n_sub);
        let u2 = rk4_mol(&op2, &u0, t, n_sub);
        let min4 = u4.iter().copied().fold(f64::INFINITY, f64::min);
        let min2 = u2.iter().copied().fold(f64::INFINITY, f64::min);
        let m4 = neumaier_sum(u4.iter().enumerate().map(|(c, &v)| g16.ring_area(c / 32) * v));
        let m2 = neumaier_sum(u2.iter().enumerate().map(|(c, &v)| g16.ring_area(c / 32) * v));
        println!("negativity,frac_{frac:.0e},16,{min4:.17e},{min2:.17e},{m4:.17e},{m2:.17e}");
    }

    // Section 2: Spatial refinement (interior [pi/6, 5pi/6] operator truncation error).
    for (fname, fval, eig) in [
        ("y21", y21_field as fn(f64, f64) -> f64, -6.0_f64),
        ("y32", y32_field as fn(f64, f64) -> f64, -12.0_f64),
    ] {
        for nt in [8usize, 16, 32, 64] {
            let np = 2 * nt;
            let g = SphereGrid::new(nt, np, r).unwrap();
            let o4 = SphereLaplacian4Fv::new(g.clone(), d).unwrap();
            let o2 = SphereLaplacian::new(g.clone(), d).unwrap();
            let u: Vec<f64> = (0..g.count())
                .map(|c| {
                    let (th, ph) = g.centre(c);
                    fval(th, ph)
                })
                .collect();
            let exact: Vec<f64> = u.iter().map(|&val| d * eig * (val - 1.0)).collect();
            let mut l4 = vec![0.0; g.count()];
            let mut l2 = vec![0.0; g.count()];
            o4.apply_into(0.0, &u, &mut l4).unwrap();
            o2.apply_into(0.0, &u, &mut l2).unwrap();
            let e4: Vec<f64> = l4.iter().zip(&exact).map(|(a, b)| a - b).collect();
            let e2: Vec<f64> = l2.iter().zip(&exact).map(|(a, b)| a - b).collect();
            let r4 = interior_l2_rel(&g, &e4, &exact);
            let r2 = interior_l2_rel(&g, &e2, &exact);
            // Global L2_A for comparison
            let g4 = (neumaier_sum(e4.iter().enumerate().map(|(c, &v)| g.ring_area(c / np) * v * v))
                / neumaier_sum(exact.iter().enumerate().map(|(c, &v)| g.ring_area(c / np) * v * v)))
            .sqrt();
            let g2 = (neumaier_sum(e2.iter().enumerate().map(|(c, &v)| g.ring_area(c / np) * v * v))
                / neumaier_sum(exact.iter().enumerate().map(|(c, &v)| g.ring_area(c / np) * v * v)))
            .sqrt();
            println!("refinement,{fname},{nt},{r4:.17e},{r2:.17e},{g4:.17e},{g2:.17e}");
        }
    }

    // Section 3: Center vs exact cell-average vs cell-mass conversion (O(h^2) gap).
    for nt in [8usize, 16, 32, 64] {
        let np = 2 * nt;
        let g = SphereGrid::new(nt, np, r).unwrap();
        let mut num = 0.0;
        let mut den = 0.0;
        let mut mass_avg = Vec::with_capacity(g.count());
        let mut mass_ctr = Vec::with_capacity(g.count());
        for c in 0..g.count() {
            let ring = c / np;
            let j = c % np;
            let (th, ph) = g.centre(c);
            let vc = y32_field(th, ph);
            let va = y32_exact_cell_avg(&g, ring, j);
            let a = g.ring_area(ring);
            num += a * (va - vc).powi(2);
            den += a * va * va;
            mass_avg.push(a * va);
            mass_ctr.push(a * vc);
        }
        let rel_gap = (num / den).sqrt();
        let tot_avg = neumaier_sum(mass_avg.into_iter());
        let tot_ctr = neumaier_sum(mass_ctr.into_iter());
        let area_err = (tot_avg - 4.0 * PI).abs();
        let ctr_err = (tot_ctr - 4.0 * PI).abs();
        println!("conversion,y32_avg_vs_ctr,{nt},{rel_gap:.17e},{area_err:.17e},{ctr_err:.17e},0.0");
    }

    // Section 4: Moment barrier check (r=1 Markov vs r=2 4th-order signed).
    let h = PI / 16.0;
    let (m2_r1, m4_r1, nn_r1) = moment_barrier_check(d, h, &[(-1, 1.0), (1, 1.0)]);
    let (m2_r2, m4_r2, nn_r2) =
        moment_barrier_check(d, h, &[(-2, -1.0 / 12.0), (-1, 4.0 / 3.0), (1, 4.0 / 3.0), (2, -1.0 / 12.0)]);
    let floor_m4 = h * h * m2_r1;
    println!("barrier,radius1_markov,16,{m2_r1:.17e},{m4_r1:.17e},{floor_m4:.17e},{}", if nn_r1 { 1.0 } else { 0.0 });
    println!("barrier,radius2_fv4,16,{m2_r2:.17e},{m4_r2:.17e},{floor_m4:.17e},{}", if nn_r2 { 1.0 } else { 0.0 });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fv4_short_time_negativity_and_moment_barrier() {
        let g = SphereGrid::new(16, 32, 1.0).unwrap();
        let op4 = SphereLaplacian4Fv::new(g.clone(), 0.5).unwrap();
        let op2 = SphereLaplacian::new(g.clone(), 0.5).unwrap();
        let mut u0 = vec![0.0; g.count()];
        u0[8 * 32 + 16] = 1.0 / g.ring_area(8);
        let t = 1e-4 * g.dtheta().powi(2) / 0.5;
        let u4 = rk4_mol(&op4, &u0, t, 8);
        let u2 = rk4_mol(&op2, &u0, t, 8);
        assert!(u4.iter().copied().fold(f64::INFINITY, f64::min) < 0.0);
        assert!(u2.iter().copied().fold(f64::INFINITY, f64::min) >= 0.0);

        let h = PI / 16.0;
        let (m2_1, m4_1, nn1) = moment_barrier_check(0.5, h, &[(-1, 1.0), (1, 1.0)]);
        assert!(nn1 && m4_1 >= h * h * m2_1 && m4_1 > 0.0);
        let (m2_2, m4_2, nn2) = moment_barrier_check(
            0.5,
            h,
            &[(-2, -1.0 / 12.0), (-1, 4.0 / 3.0), (1, 4.0 / 3.0), (2, -1.0 / 12.0)],
        );
        assert!(!nn2 && (m2_2 - 1.0).abs() < 1e-15 && m4_2.abs() < 1e-15);
    }

    #[test]
    fn exact_cell_average_conserves_integral_mass() {
        let g = SphereGrid::new(16, 32, 1.0).unwrap();
        let mut tot = 0.0;
        for c in 0..g.count() {
            tot += g.ring_area(c / 32) * y32_exact_cell_avg(&g, c / 32, c % 32);
        }
        assert!((tot - 4.0 * PI).abs() < 1e-13);
    }
}
