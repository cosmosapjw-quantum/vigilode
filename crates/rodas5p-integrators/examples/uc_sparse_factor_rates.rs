//! Diagnostic: cost of one sparse factorization against one solve with its
//! factors and one product by the matrix, for the stage matrix
//! `W = z I - J` of a variable-coefficient diffusion-reaction Jacobian on a
//! box grid in two and three dimensions (research run
//! `research/unified_combination_referee_20261201`, finding K2).
//!
//! The factorization is `rodas5p_core::SparseDirectSolver` (faer's sparse LU
//! with a retained symbolic analysis). The ratio `F/S` of the two times is the
//! quantity that decides whether a stored factorization is worth reusing; the
//! counts of nodes UC-C2 and UC-C3 put the break-even between 100 and 170
//! when a product costs as much as a solve.
//!
//! Usage: `uc_sparse_factor_rates <dimension 2|3> <points per axis> ...`.
//! One JSON line per grid. Wall time, diagnostic only.

use std::hint::black_box;
use std::time::Instant;

use rodas5p_core::{SparseDirectSolver, WorkCounters};
use serde_json::json;

/// Coefficient field: smooth, not a product of functions of one coordinate.
fn coefficient(x: f64, y: f64, z: f64) -> f64 {
    1.0 + 0.5 * (3.0 * x + 2.0 * y * y + z).sin() * (1.0 + x * y - z).cos()
}

/// CSC arrays of `W = shift I - J`, `J` the conservative 5- or 7-point
/// diffusion operator with coefficient `coefficient` and homogeneous Dirichlet
/// walls, minus a diagonal reaction rate.
fn stage_matrix(dim: usize, m: usize, shift: f64) -> (Vec<usize>, Vec<usize>, Vec<f64>) {
    let (nx, ny, nz) = (m, m, if dim == 3 { m } else { 1 });
    let h = 1.0 / (m as f64 + 1.0);
    let at = |i: usize, j: usize, k: usize| {
        coefficient(
            (i as f64 + 1.0) * h,
            (j as f64 + 1.0) * h,
            (k as f64 + 1.0) * h,
        )
    };
    let index = |i: usize, j: usize, k: usize| i + nx * (j + ny * k);
    let n = nx * ny * nz;
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(7 * n);
    let mut values = Vec::with_capacity(7 * n);
    col_ptr.push(0);
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let here = at(i, j, k);
                // faces in increasing row order: -z, -y, -x, (diagonal), +x, +y, +z
                let face = |other: f64| 0.5 * (here + other) / (h * h);
                let mut below = Vec::with_capacity(3);
                let mut above = Vec::with_capacity(3);
                let mut diagonal = shift + 1.0 + 0.5 * (i + 2 * j + 3 * k) as f64 / n as f64;
                let mut wall = |a: f64| diagonal += a;
                if dim == 3 {
                    if k > 0 {
                        below.push((index(i, j, k - 1), face(at(i, j, k - 1))));
                    } else {
                        wall(face(here));
                    }
                }
                if j > 0 {
                    below.push((index(i, j - 1, k), face(at(i, j - 1, k))));
                } else {
                    wall(face(here));
                }
                if i > 0 {
                    below.push((index(i - 1, j, k), face(at(i - 1, j, k))));
                } else {
                    wall(face(here));
                }
                if i + 1 < nx {
                    above.push((index(i + 1, j, k), face(at(i + 1, j, k))));
                } else {
                    wall(face(here));
                }
                if j + 1 < ny {
                    above.push((index(i, j + 1, k), face(at(i, j + 1, k))));
                } else {
                    wall(face(here));
                }
                if dim == 3 {
                    if k + 1 < nz {
                        above.push((index(i, j, k + 1), face(at(i, j, k + 1))));
                    } else {
                        wall(face(here));
                    }
                }
                let off: f64 = below.iter().chain(&above).map(|(_, a)| a).sum();
                for &(row, a) in &below {
                    row_idx.push(row);
                    values.push(-a);
                }
                row_idx.push(index(i, j, k));
                values.push(diagonal + off);
                for &(row, a) in &above {
                    row_idx.push(row);
                    values.push(-a);
                }
                col_ptr.push(row_idx.len());
            }
        }
    }
    (col_ptr, row_idx, values)
}

fn product(col_ptr: &[usize], row_idx: &[usize], values: &[f64], x: &[f64], y: &mut [f64]) {
    y.fill(0.0);
    for (j, xj) in x.iter().enumerate() {
        for p in col_ptr[j]..col_ptr[j + 1] {
            y[row_idx[p]] += values[p] * xj;
        }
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
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .map(|s| s.parse().expect("integer argument"))
        .collect();
    let (dim, sizes) = args
        .split_first()
        .filter(|(d, s)| (**d == 2 || **d == 3) && !s.is_empty())
        .expect("usage: uc_sparse_factor_rates <2|3> <points per axis> ...");
    for &m in sizes {
        let (col_ptr, row_idx, values) = stage_matrix(*dim, m, 1.0);
        let n = col_ptr.len() - 1;
        let start = Instant::now();
        let mut solver =
            SparseDirectSolver::try_new_symbolic(n, &col_ptr, &row_idx).expect("symbolic LU");
        let symbolic_ms = start.elapsed().as_secs_f64() * 1e3;
        let mut counters = WorkCounters::default();
        let factor_ms = best_ms(3, || {
            solver
                .refactorize(&col_ptr, &row_idx, black_box(&values), &mut counters)
                .expect("numeric LU");
        });
        let x: Vec<f64> = (0..n)
            .map(|i| ((i * 37 % 101) as f64 - 50.0) / 50.0)
            .collect();
        let mut b = vec![0.0; n];
        product(&col_ptr, &row_idx, &values, &x, &mut b);
        let mut solved = b.clone();
        let solve_ms = best_ms(7, || {
            solved.copy_from_slice(&b);
            solver
                .solve_in_place(black_box(&mut solved), &mut counters)
                .expect("solve");
        });
        let error = solved
            .iter()
            .zip(&x)
            .fold(0.0_f64, |e, (p, q)| e.max((p - q).abs()));
        let mut y = vec![0.0; n];
        let product_ms = best_ms(21, || {
            product(&col_ptr, &row_idx, &values, black_box(&x), &mut y);
        });
        println!(
            "{}",
            json!({
                "dimension": dim, "points_per_axis": m, "n": n, "nnz": row_idx.len(),
                "symbolic_ms": symbolic_ms, "factor_ms": factor_ms, "solve_ms": solve_ms,
                "product_ms": product_ms,
                "F_over_S": factor_ms / solve_ms,
                "product_over_solve": product_ms / solve_ms,
                "solve_error_max_abs": error,
            })
        );
    }
}
