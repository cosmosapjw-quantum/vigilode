//! E3: Full-lifecycle consumer cost comparison (same observable, same error targets,
//! `TARGET_NOT_REACHED` never folded into speedup ratios) plus single-bottleneck
//! division-free 3-loop periodic sweep (`advance_fast`) verified IEEE-754 bit-identical
//! (`to_bits()`) against S24's division/modulo sweep via interleaved ABAB timing.

use std::f64::consts::PI;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use crate::e2_periodic_regimes::{AnisotropicPeriodicHeat, PeriodicError};
use rodas5p_integrators::mol::v2_r2::{CartesianLaplacian4Sbp, MolLineStagePreconditioner};
use rodas5p_integrators::mol::{self, Boundary, CartesianGrid, CartesianLaplacian};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OutputSchedule,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};

/// Division-free 3-loop sweep preserving exact IEEE-754 addition order of
/// `AnisotropicPeriodicHeat::advance`:
/// `w0*a[j] + w1*a[+1] + w1*a[-1] + w2*a[+2] + w2*a[-2] + w3*a[+3] + w3*a[-3]`.
pub fn advance_fast(op: &AnisotropicPeriodicHeat, input: &[f64]) -> Result<Vec<f64>, PeriodicError> {
    if input.len() != op.count() || input.iter().any(|x| !x.is_finite() || *x < 0.0) {
        return Err(PeriodicError::InvalidDensity);
    }
    let mut a = input.to_vec();
    let mut b = vec![0.0; a.len()];
    let mut stride = 1usize;
    let total = op.count();
    for axis in 0..op.dims {
        let n = op.sizes[axis];
        let m = op.steps[axis];
        let w = op.weights[axis];
        let block = n * stride;
        let outer_count = total / block;
        let w0 = w[0];
        let w1 = w[1];
        let w2 = w[2];
        let w3 = w[3];
        for _ in 0..m {
            for outer in 0..outer_count {
                let outer_base = outer * block;
                // Boundary peel: i in {0, 1, 2, n-3, n-2, n-1} (only 6 slices per outer block).
                for i in [0usize, 1, 2, n - 3, n - 2, n - 1] {
                    let row = outer_base + i * stride;
                    let p1 = outer_base + ((i + 1) % n) * stride;
                    let m1 = outer_base + ((i + n - 1) % n) * stride;
                    let p2 = outer_base + ((i + 2) % n) * stride;
                    let m2 = outer_base + ((i + n - 2) % n) * stride;
                    let p3 = outer_base + ((i + 3) % n) * stride;
                    let m3 = outer_base + ((i + n - 3) % n) * stride;
                    for off in 0..stride {
                        let mut acc = w0 * a[row + off];
                        acc += w1 * a[p1 + off];
                        acc += w1 * a[m1 + off];
                        acc += w2 * a[p2 + off];
                        acc += w2 * a[m2 + off];
                        acc += w3 * a[p3 + off];
                        acc += w3 * a[m3 + off];
                        b[row + off] = acc;
                    }
                }
                // Interior loop: zero division, zero modulo.
                if stride == 1 {
                    let src = &a[outer_base..outer_base + n];
                    let dst = &mut b[outer_base..outer_base + n];
                    for i in 3..(n - 3) {
                        let mut acc = w0 * src[i];
                        acc += w1 * src[i + 1];
                        acc += w1 * src[i - 1];
                        acc += w2 * src[i + 2];
                        acc += w2 * src[i - 2];
                        acc += w3 * src[i + 3];
                        acc += w3 * src[i - 3];
                        dst[i] = acc;
                    }
                } else {
                    for i in 3..(n - 3) {
                        let row = outer_base + i * stride;
                        let p1 = row + stride;
                        let m1 = row - stride;
                        let p2 = row + 2 * stride;
                        let m2 = row - 2 * stride;
                        let p3 = row + 3 * stride;
                        let m3 = row - 3 * stride;
                        for off in 0..stride {
                            let mut acc = w0 * a[row + off];
                            acc += w1 * a[p1 + off];
                            acc += w1 * a[m1 + off];
                            acc += w2 * a[p2 + off];
                            acc += w2 * a[m2 + off];
                            acc += w3 * a[p3 + off];
                            acc += w3 * a[m3 + off];
                            b[row + off] = acc;
                        }
                    }
                }
            }
            std::mem::swap(&mut a, &mut b);
        }
        stride = block;
    }
    if a.iter().any(|x| !x.is_finite() || *x < 0.0) {
        return Err(PeriodicError::InvalidDensity);
    }
    Ok(a)
}

fn rel_l2_err(y: &[f64], x0: &[f64], exact_decay: f64) -> f64 {
    let mut num = 0.0;
    let mut den = 0.0;
    for (&a, &b) in x0.iter().zip(y) {
        let ex = 1.0 + exact_decay * (a - 1.0);
        num += (b - ex).powi(2);
        den += ex * ex;
    }
    (num / den).sqrt()
}

fn make_cosine_ic(grid: &CartesianGrid, d: usize) -> Vec<f64> {
    (0..grid.count())
        .map(|i| {
            let c = grid.centre(i);
            let mut p = 1.0;
            for &coord in &c[..d] {
                p *= coord.cos();
            }
            1.0 + 0.5 * p
        })
        .collect()
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    let n = xs.len();
    if n.is_multiple_of(2) {
        0.5 * (xs[n / 2 - 1] + xs[n / 2])
    } else {
        xs[n / 2]
    }
}

pub fn run_cli() {
    let t_end = 0.4_f64;
    let length = 2.0 * PI;
    let exact_decay = (-t_end).exp(); // sum_a (1/d) * 1^2 = 1.0

    println!("part,route,d,n,target,rel_l2_err,target_reached,status,elapsed_ms,ref_ms,fast_ms,speedup,bitwise_match");

    // Part A: Full-lifecycle consumer comparison (init + setup + solve + observable extraction).
    for (d, n) in [(2usize, 32usize), (2, 64), (3, 16), (3, 32)] {
        let sizes = vec![n; d];
        let lengths = vec![length; d];
        let diffs = vec![1.0 / d as f64; d];
        let bounds = vec![Boundary::Periodic; d];

        for target in [1e-4_f64, 1e-7, 1e-9] {
            // Route 1: AnisotropicPeriodicHeat (8th-order, advance_fast)
            let t0 = Instant::now();
            let g_r1 = CartesianGrid::new(&sizes, &lengths, &bounds).unwrap();
            let x0_r1 = make_cosine_ic(&g_r1, d);
            let op_r1 = AnisotropicPeriodicHeat::new(&sizes, &lengths, &diffs, t_end, true).unwrap();
            let y_r1 = advance_fast(&op_r1, &x0_r1).unwrap();
            let e_r1 = rel_l2_err(&y_r1, &x0_r1, exact_decay);
            let ms_r1 = t0.elapsed().as_secs_f64() * 1e3;
            let ok_r1 = e_r1 <= target;
            println!(
                "lifecycle,periodic_r8_fast,{d},{n},{target:.0e},{e_r1:.17e},{ok_r1},{},{ms_r1:.4},0.0,0.0,0.0,true",
                if ok_r1 { "OK" } else { "TARGET_NOT_REACHED" }
            );

            // Route 2: CartesianLaplacian4Sbp + MolLineStagePreconditioner + RODAS5P
            let rtol = (target * 0.1).max(1e-11);
            let atol = (rtol * 1e-3).max(1e-14);
            let t0 = Instant::now();
            let g_r2 = CartesianGrid::new(&sizes, &lengths, &bounds).unwrap();
            let x0_r2 = make_cosine_ic(&g_r2, d);
            let op_r2 = Arc::new(CartesianLaplacian4Sbp::new(g_r2, &diffs).unwrap());
            let ode_r2 = mol::ode_problem(op_r2.clone()).unwrap();
            let pc_r2 = MolLineStagePreconditioner::pentadiagonal_linear(op_r2.as_ref(), 0).unwrap();
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                initial_step: 1e-2,
                max_attempts: 2_000,
                ..AdaptiveStepConfig::default()
            };
            let sched = OutputSchedule::new(vec![0.0, t_end]).unwrap();
            let run_r2 = integrate_rodas5p_mf_fast_observed_preconditioned(
                &ode_r2,
                (0.0, t_end),
                &x0_r2,
                &adaptive,
                &sched,
                MfPreconditionedOptions {
                    linear: RoutingOptions::default().matrix_free,
                    policy: MfStageSolvePolicy::ColumnTestedDoubling,
                    preconditioner: Box::new(pc_r2),
                },
            );
            let ms_r2 = t0.elapsed().as_secs_f64() * 1e3;
            match run_r2 {
                Ok(res) if res.result.observed.success => {
                    let y = res.result.observed.y.last().unwrap();
                    let e = rel_l2_err(y, &x0_r2, exact_decay);
                    let ok = e <= target;
                    println!(
                        "lifecycle,cart_sbp4_rodas5p,{d},{n},{target:.0e},{e:.17e},{ok},{},{ms_r2:.4},0.0,0.0,0.0,true",
                        if ok { "OK" } else { "TARGET_NOT_REACHED" }
                    );
                }
                _ => {
                    println!("lifecycle,cart_sbp4_rodas5p,{d},{n},{target:.0e},NaN,false,SOLVER_FAILED,{ms_r2:.4},0.0,0.0,0.0,true");
                }
            }

            // Route 3: Native radius-1 CartesianLaplacian + RODAS5P
            let t0 = Instant::now();
            let g_r3 = CartesianGrid::new(&sizes, &lengths, &bounds).unwrap();
            let x0_r3 = make_cosine_ic(&g_r3, d);
            let op_r3 = Arc::new(CartesianLaplacian::new(g_r3, &diffs).unwrap());
            let ode_r3 = mol::ode_problem(op_r3).unwrap();
            let run_r3 = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
                &ode_r3,
                (0.0, t_end),
                &x0_r3,
                &RoutingOptions::default().matrix_free,
                &adaptive,
                &sched,
                MfStageSolvePolicy::ColumnTestedDoubling,
                false,
            );
            let ms_r3 = t0.elapsed().as_secs_f64() * 1e3;
            match run_r3 {
                Ok(res) if res.observed.success => {
                    let y = res.observed.y.last().unwrap();
                    let e = rel_l2_err(y, &x0_r3, exact_decay);
                    let ok = e <= target;
                    println!(
                        "lifecycle,cart_r1_rodas5p,{d},{n},{target:.0e},{e:.17e},{ok},{},{ms_r3:.4},0.0,0.0,0.0,true",
                        if ok { "OK" } else { "TARGET_NOT_REACHED" }
                    );
                }
                _ => {
                    println!("lifecycle,cart_r1_rodas5p,{d},{n},{target:.0e},NaN,false,SOLVER_FAILED,{ms_r3:.4},0.0,0.0,0.0,true");
                }
            }
        }
    }

    // Part B: Interleaved ABAB benchmark (5 pairs) & strict IEEE-754 bitwise parity.
    for (d, n) in [(2usize, 64usize), (3, 32), (3, 48)] {
        let sizes = vec![n; d];
        let lengths = vec![length; d];
        let diffs = vec![1.0 / d as f64; d];
        let op = AnisotropicPeriodicHeat::new(&sizes, &lengths, &diffs, t_end, true).unwrap();
        let grid = CartesianGrid::new(&sizes, &lengths, &vec![Boundary::Periodic; d]).unwrap();
        let x0 = make_cosine_ic(&grid, d);
        let y_ref = op.advance(&x0).unwrap();
        let y_fast = advance_fast(&op, &x0).unwrap();
        let bit_eq = y_ref
            .iter()
            .zip(&y_fast)
            .all(|(a, b)| a.to_bits() == b.to_bits());

        let mut t_ref = Vec::with_capacity(5);
        let mut t_fast = Vec::with_capacity(5);
        // Warmup
        let _ = black_box(op.advance(black_box(&x0)).unwrap());
        let _ = black_box(advance_fast(&op, black_box(&x0)).unwrap());
        for pair in 0..5 {
            if pair % 2 == 0 {
                let s0 = Instant::now();
                let r = black_box(op.advance(black_box(&x0)).unwrap());
                t_ref.push(s0.elapsed().as_secs_f64() * 1e3);
                drop(r);
                let s1 = Instant::now();
                let f = black_box(advance_fast(&op, black_box(&x0)).unwrap());
                t_fast.push(s1.elapsed().as_secs_f64() * 1e3);
                drop(f);
            } else {
                let s1 = Instant::now();
                let f = black_box(advance_fast(&op, black_box(&x0)).unwrap());
                t_fast.push(s1.elapsed().as_secs_f64() * 1e3);
                drop(f);
                let s0 = Instant::now();
                let r = black_box(op.advance(black_box(&x0)).unwrap());
                t_ref.push(s0.elapsed().as_secs_f64() * 1e3);
                drop(r);
            }
        }
        let m_ref = median(t_ref);
        let m_fast = median(t_fast);
        let speedup = m_ref / m_fast;
        println!(
            "abab,divfree_vs_s24,{d},{n},bitwise,0.0,true,{bit_eq},0.0,{m_ref:.4},{m_fast:.4},{speedup:.4},{bit_eq}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_fast_is_ieee754_bitwise_identical_2d_and_3d() {
        for (sizes, lengths, diffs) in [
            (vec![17, 23], vec![2.0 * PI, 3.0 * PI], vec![0.4, 0.25]),
            (vec![9, 11, 13], vec![2.0 * PI, 2.5 * PI, 3.0 * PI], vec![0.3, 0.2, 0.35]),
        ] {
            let op = AnisotropicPeriodicHeat::new(&sizes, &lengths, &diffs, 0.8, true).unwrap();
            let x: Vec<f64> = (0..op.count())
                .map(|i| 1.2 + 0.37 * (i as f64 * 0.13).sin() + 0.19 * (i as f64 * 0.29).cos())
                .collect();
            let y_ref = op.advance(&x).unwrap();
            let y_fast = advance_fast(&op, &x).unwrap();
            assert_eq!(y_ref.len(), y_fast.len());
            for (idx, (a, b)) in y_ref.iter().zip(&y_fast).enumerate() {
                assert_eq!(a.to_bits(), b.to_bits(), "bit mismatch at {idx}: {a} vs {b}");
            }
        }
    }
}
