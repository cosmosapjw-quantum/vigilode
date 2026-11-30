//! Diagnostic: time per floating-point operation of the three dense kernels
//! that decide whether a stored factorization is worth reusing (research run
//! `research/unified_combination_referee_20261201`, finding K1).
//!
//! * `lu`: in-place elimination with partial pivoting, row updates
//!   `row_i -= l * row_k` (the loop shape of the fast driver's LU);
//! * `solve-dot`: forward and backward substitution with one running sum per
//!   row (the loop shape of the stored-factor solve);
//! * `matvec-dot`: one running sum per row (the loop shape of
//!   `DenseMatrix::matvec_into`);
//! * `solve-lanes`, `matvec-lanes`: the same row sums with eight independent
//!   partial sums, a fixed order that the compiler can vectorize.
//!
//! The kernels are written here on a plain row-major array; they are not the
//! library's functions and nothing in the library changes. One JSON line per
//! size. Wall time, diagnostic only.
//! Usage: `uc_kernel_rates [n ...]`.

use std::hint::black_box;
use std::time::Instant;

use serde_json::json;

fn stream(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        2.0 * ((z >> 11) as f64 / (1_u64 << 53) as f64) - 1.0
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Eight partial sums in a fixed order, then a fixed pairwise reduction.
fn dot_lanes(a: &[f64], b: &[f64]) -> f64 {
    let mut lanes = [0.0_f64; 8];
    let (a8, b8) = (a.chunks_exact(8), b.chunks_exact(8));
    let (ar, br) = (a8.remainder(), b8.remainder());
    for (x, y) in a8.zip(b8) {
        for k in 0..8 {
            lanes[k] += x[k] * y[k];
        }
    }
    let mut tail = 0.0;
    for (x, y) in ar.iter().zip(br) {
        tail += x * y;
    }
    ((lanes[0] + lanes[4]) + (lanes[1] + lanes[5]))
        + ((lanes[2] + lanes[6]) + (lanes[3] + lanes[7]))
        + tail
}

fn lu(a: &mut [f64], n: usize, pivots: &mut [usize]) {
    for k in 0..n {
        let mut p = k;
        for i in k + 1..n {
            if a[i * n + k].abs() > a[p * n + k].abs() {
                p = i;
            }
        }
        pivots[k] = p;
        if p != k {
            for j in 0..n {
                a.swap(k * n + j, p * n + j);
            }
        }
        let (head, tail) = a.split_at_mut((k + 1) * n);
        let pivot_row = &head[k * n..(k + 1) * n];
        let pivot = pivot_row[k];
        for row in tail.chunks_exact_mut(n) {
            let l = row[k] / pivot;
            row[k] = l;
            for (x, u) in row[k + 1..].iter_mut().zip(&pivot_row[k + 1..]) {
                *x -= l * u;
            }
        }
    }
}

fn solve(lu: &[f64], n: usize, pivots: &[usize], b: &mut [f64], dot: fn(&[f64], &[f64]) -> f64) {
    for (k, &p) in pivots.iter().enumerate() {
        b.swap(k, p);
    }
    for i in 0..n {
        b[i] -= dot(&lu[i * n..i * n + i], &b[..i]);
    }
    for i in (0..n).rev() {
        let s = dot(&lu[i * n + i + 1..(i + 1) * n], &b[i + 1..]);
        b[i] = (b[i] - s) / lu[i * n + i];
    }
}

fn matvec(a: &[f64], n: usize, x: &[f64], y: &mut [f64], dot: fn(&[f64], &[f64]) -> f64) {
    for (i, yi) in y.iter_mut().enumerate() {
        *yi = dot(&a[i * n..(i + 1) * n], x);
    }
}

fn best_ms(repeats: usize, mut run: impl FnMut()) -> f64 {
    let mut best = f64::INFINITY;
    for _ in 0..repeats {
        let start = Instant::now();
        run();
        best = best.min(start.elapsed().as_secs_f64() * 1e3);
    }
    best
}

fn main() {
    let sizes: Vec<usize> = {
        let given: Vec<usize> = std::env::args()
            .skip(1)
            .map(|s| s.parse().expect("size"))
            .collect();
        if given.is_empty() {
            vec![100, 300, 600]
        } else {
            given
        }
    };
    for n in sizes {
        let mut next = stream(11);
        let mut a: Vec<f64> = (0..n * n).map(|_| next()).collect();
        for i in 0..n {
            a[i * n + i] += n as f64;
        }
        let x: Vec<f64> = (0..n).map(|_| next()).collect();
        let mut factors = a.clone();
        let mut pivots = vec![0; n];
        let lu_ms = best_ms(5, || {
            factors.copy_from_slice(&a);
            lu(black_box(&mut factors), n, &mut pivots);
        });
        let inner = (2_000_000 / (n * n)).max(4);
        let mut b = x.clone();
        let mut time_solve = |kernel: fn(&[f64], &[f64]) -> f64| {
            best_ms(5, || {
                for _ in 0..inner {
                    b.copy_from_slice(&x);
                    solve(black_box(&factors), n, &pivots, &mut b, kernel);
                }
            }) / inner as f64
        };
        let (solve_dot_ms, solve_lanes_ms) = (time_solve(dot), time_solve(dot_lanes));
        let mut y = vec![0.0; n];
        let mut time_matvec = |kernel: fn(&[f64], &[f64]) -> f64| {
            best_ms(5, || {
                for _ in 0..inner {
                    matvec(black_box(&a), n, &x, &mut y, kernel);
                }
            }) / inner as f64
        };
        let (matvec_dot_ms, matvec_lanes_ms) = (time_matvec(dot), time_matvec(dot_lanes));

        // the two solves agree to rounding (a different summation order)
        let (mut b_dot, mut b_lanes) = (x.clone(), x.clone());
        solve(&factors, n, &pivots, &mut b_dot, dot);
        solve(&factors, n, &pivots, &mut b_lanes, dot_lanes);
        let difference = b_dot
            .iter()
            .zip(&b_lanes)
            .fold(0.0_f64, |m, (p, q)| m.max((p - q).abs()));

        let nf = n as f64;
        let (lu_flops, pair_flops) = (2.0 / 3.0 * nf.powi(3), 2.0 * nf * nf);
        println!(
            "{}",
            json!({
                "n": n,
                "lu_ms": lu_ms, "solve_dot_ms": solve_dot_ms, "solve_lanes_ms": solve_lanes_ms,
                "matvec_dot_ms": matvec_dot_ms, "matvec_lanes_ms": matvec_lanes_ms,
                "lu_gflops": lu_flops / lu_ms * 1e-6,
                "solve_dot_gflops": pair_flops / solve_dot_ms * 1e-6,
                "solve_lanes_gflops": pair_flops / solve_lanes_ms * 1e-6,
                "matvec_dot_gflops": pair_flops / matvec_dot_ms * 1e-6,
                "matvec_lanes_gflops": pair_flops / matvec_lanes_ms * 1e-6,
                "flops_F_over_S": nf / 3.0,
                "time_F_over_S_dot": lu_ms / solve_dot_ms,
                "time_F_over_S_lanes": lu_ms / solve_lanes_ms,
                "solve_dot_vs_lanes_max_abs": difference,
            })
        );
    }
}
