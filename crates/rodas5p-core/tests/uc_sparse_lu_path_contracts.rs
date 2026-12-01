//! Contracts of the caller-stated numeric path of the sparse LU (research run
//! `research/unified_combination_referee_20261201`, node UC-C6).
//!
//! - `SparseLuPath::LibraryDefault` is the existing constructor, bit for bit;
//! - at a small order the library's own selection is the simplicial path, and
//!   the supernodal path is another elimination with the same solution up to
//!   rounding;
//! - both forced paths factor, solve and refactorize on one symbolic analysis;
//! - the threshold path (owner decision OD-7) is the default value of the type
//!   and takes the simplicial path below its constant and the supernodal path
//!   above it; the constructors without a path keep the library's selection;
//! - validation and the refusal of a solve without a factorization do not
//!   depend on the path.

use rodas5p_core::{CoreError, SparseDirectSolver, SparseLuPath, WorkCounters};

const PATHS: [SparseLuPath; 4] = [
    SparseLuPath::LibraryDefault,
    SparseLuPath::FlopThreshold,
    SparseLuPath::Simplicial,
    SparseLuPath::Supernodal,
];

/// CSC arrays of `shift I - J` for the conservative 5- or 7-point diffusion
/// operator with a smooth non-separable coefficient and Dirichlet walls.
fn stage_matrix(dim: usize, m: usize, shift: f64) -> (Vec<usize>, Vec<usize>, Vec<f64>) {
    let (nx, ny, nz) = (m, m, if dim == 3 { m } else { 1 });
    let h = 1.0 / (m as f64 + 1.0);
    let at = |i: usize, j: usize, k: usize| {
        let (x, y, z) = (
            (i as f64 + 1.0) * h,
            (j as f64 + 1.0) * h,
            (k as f64 + 1.0) * h,
        );
        1.0 + 0.5 * (3.0 * x + 2.0 * y * y + z).sin() * (1.0 + x * y - z).cos()
    };
    let index = |i: usize, j: usize, k: usize| i + nx * (j + ny * k);
    let (mut col_ptr, mut row_idx, mut values) = (vec![0], Vec::new(), Vec::new());
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let here = at(i, j, k);
                let face = |other: f64| 0.5 * (here + other) / (h * h);
                // every neighbour in increasing row order; a wall counts as a
                // neighbour with the cell's own coefficient and no entry
                let neighbours = [
                    (dim == 3, k > 0, [i, j, k.wrapping_sub(1)]),
                    (true, j > 0, [i, j.wrapping_sub(1), k]),
                    (true, i > 0, [i.wrapping_sub(1), j, k]),
                    (true, i + 1 < nx, [i + 1, j, k]),
                    (true, j + 1 < ny, [i, j + 1, k]),
                    (dim == 3, k + 1 < nz, [i, j, k + 1]),
                ];
                let mut diagonal = shift + 1.0;
                let mut entries = Vec::with_capacity(7);
                for (axis_present, inside, [a, b, c]) in neighbours {
                    if !axis_present {
                        continue;
                    }
                    if inside {
                        let weight = face(at(a, b, c));
                        diagonal += weight;
                        entries.push((index(a, b, c), -weight));
                    } else {
                        diagonal += face(here);
                    }
                }
                entries.push((index(i, j, k), diagonal));
                entries.sort_by_key(|&(row, _)| row);
                for (row, value) in entries {
                    row_idx.push(row);
                    values.push(value);
                }
                col_ptr.push(row_idx.len());
            }
        }
    }
    (col_ptr, row_idx, values)
}

fn product(col_ptr: &[usize], row_idx: &[usize], values: &[f64], x: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; x.len()];
    for (j, xj) in x.iter().enumerate() {
        for p in col_ptr[j]..col_ptr[j + 1] {
            y[row_idx[p]] += values[p] * xj;
        }
    }
    y
}

fn known_solution(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| ((i * 37 % 101) as f64 - 50.0) / 50.0)
        .collect()
}

fn max_error(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .fold(0.0_f64, |e, (p, q)| e.max((p - q).abs()))
}

fn bits(v: &[f64]) -> Vec<u64> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// Factor `W` on `path` and solve `W x = W known`.
fn solve_on(
    path: Option<SparseLuPath>,
    col_ptr: &[usize],
    row_idx: &[usize],
    values: &[f64],
) -> (Vec<f64>, WorkCounters) {
    let n = col_ptr.len() - 1;
    let mut solver = match path {
        None => SparseDirectSolver::try_new_symbolic(n, col_ptr, row_idx),
        Some(path) => SparseDirectSolver::try_new_symbolic_with_path(n, col_ptr, row_idx, path),
    }
    .expect("symbolic analysis");
    assert_eq!(solver.path(), path.unwrap_or(SparseLuPath::LibraryDefault));
    let mut counters = WorkCounters::default();
    solver
        .refactorize(col_ptr, row_idx, values, &mut counters)
        .expect("numeric factorization");
    let mut x = product(col_ptr, row_idx, values, &known_solution(n));
    solver
        .solve_in_place(&mut x, &mut counters)
        .expect("a solve");
    (x, counters)
}

#[test]
fn library_default_is_the_existing_constructor_bit_for_bit() {
    // in each dimension one order below and one above the order at which the
    // library's selection changes path (K2b: between 6400 and 9216 unknowns
    // in 2D, between 512 and 1000 in 3D)
    for (dim, m) in [(2, 12), (2, 100), (3, 5), (3, 11)] {
        let (col_ptr, row_idx, values) = stage_matrix(dim, m, 3.0);
        let (old, old_counters) = solve_on(None, &col_ptr, &row_idx, &values);
        let (new, new_counters) = solve_on(
            Some(SparseLuPath::LibraryDefault),
            &col_ptr,
            &row_idx,
            &values,
        );
        assert_eq!(bits(&old), bits(&new), "{dim}D m = {m}");
        assert_eq!(old_counters, new_counters, "{dim}D m = {m}");
    }
}

#[test]
fn at_a_small_order_the_library_selects_the_simplicial_path() {
    // 144 unknowns in two dimensions: far below the order at which the
    // library's flop estimate selects the supernodal path
    let (col_ptr, row_idx, values) = stage_matrix(2, 12, 3.0);
    let n = col_ptr.len() - 1;
    let (default, _) = solve_on(
        Some(SparseLuPath::LibraryDefault),
        &col_ptr,
        &row_idx,
        &values,
    );
    let (simplicial, _) = solve_on(Some(SparseLuPath::Simplicial), &col_ptr, &row_idx, &values);
    let (supernodal, _) = solve_on(Some(SparseLuPath::Supernodal), &col_ptr, &row_idx, &values);
    assert_eq!(bits(&default), bits(&simplicial));
    // another elimination: the same solution, not the same bits
    assert_ne!(bits(&supernodal), bits(&simplicial));
    let known = known_solution(n);
    assert!(max_error(&supernodal, &known) <= 1.0e-12);
    assert!(max_error(&simplicial, &known) <= 1.0e-12);
}

#[test]
fn the_threshold_path_is_the_default_value_and_decides_at_its_own_constant() {
    assert_eq!(SparseLuPath::default(), SparseLuPath::FlopThreshold);
    let on = |path, (col_ptr, row_idx, values): &(Vec<usize>, Vec<usize>, Vec<f64>)| {
        bits(&solve_on(Some(path), col_ptr, row_idx, values).0)
    };
    // estimated flops per stored entry: below 10 at 144 unknowns in 2D and at
    // 27 in 3D, between 10 and the library's 40 at 576 and at 216 (UC-P1)
    for (dim, m, supernodal) in [(2, 12, false), (3, 3, false), (2, 24, true), (3, 6, true)] {
        let matrix = stage_matrix(dim, m, 3.0);
        let label = format!("{dim}D m = {m}");
        let threshold = on(SparseLuPath::FlopThreshold, &matrix);
        let (simplicial, dense_blocks) = (
            on(SparseLuPath::Simplicial, &matrix),
            on(SparseLuPath::Supernodal, &matrix),
        );
        assert_ne!(
            simplicial, dense_blocks,
            "{label}: the case separates the paths"
        );
        assert_eq!(
            threshold,
            if supernodal {
                dense_blocks
            } else {
                simplicial.clone()
            },
            "{label}"
        );
        // the library's constant is the higher one
        assert_eq!(
            on(SparseLuPath::LibraryDefault, &matrix),
            simplicial,
            "{label}"
        );
    }
}

#[test]
fn both_forced_paths_factor_solve_and_refactorize() {
    for (dim, m) in [(2, 20), (3, 7)] {
        let (col_ptr, row_idx, values) = stage_matrix(dim, m, 3.0);
        let n = col_ptr.len() - 1;
        let known = known_solution(n);
        for path in [SparseLuPath::Simplicial, SparseLuPath::Supernodal] {
            let label = format!("{dim}D m = {m}, {path:?}");
            let mut solver =
                SparseDirectSolver::try_new_symbolic_with_path(n, &col_ptr, &row_idx, path)
                    .expect("symbolic analysis");
            let mut counters = WorkCounters::default();
            // two numeric factorizations on one symbolic analysis: another
            // shift is another matrix on the same pattern
            for shift in [3.0, 250.0] {
                let (_, _, shifted) = stage_matrix(dim, m, shift);
                solver
                    .refactorize(&col_ptr, &row_idx, &shifted, &mut counters)
                    .expect("numeric factorization");
                let mut x = product(&col_ptr, &row_idx, &shifted, &known);
                solver
                    .solve_in_place(&mut x, &mut counters)
                    .expect("a solve");
                assert!(
                    max_error(&x, &known) <= 1.0e-11,
                    "{label}, shift {shift}: {}",
                    max_error(&x, &known)
                );
            }
            assert_eq!(counters.direct_factorizations, 2, "{label}");
            assert_eq!(counters.direct_solve_calls, 2, "{label}");
            assert_eq!(solver.factorizations(), 2, "{label}");
            assert_eq!(solver.solves(), 2, "{label}");
            // the values of the first matrix differ from the second: the
            // second solve used the second factorization
            assert_ne!(values, stage_matrix(dim, m, 250.0).2, "{label}");
        }
    }
}

#[test]
fn validation_and_the_refusal_of_an_unfactored_solve_do_not_depend_on_the_path() {
    let (col_ptr, row_idx, values) = stage_matrix(2, 6, 3.0);
    let n = col_ptr.len() - 1;
    for path in PATHS {
        assert!(
            matches!(
                SparseDirectSolver::try_new_symbolic_with_path(0, &[0], &[], path),
                Err(CoreError::Dimension(_))
            ),
            "{path:?}"
        );
        let mut shifted_pointers = col_ptr.clone();
        shifted_pointers[0] = 1;
        assert!(
            matches!(
                SparseDirectSolver::try_new_symbolic_with_path(
                    n,
                    &shifted_pointers,
                    &row_idx,
                    path
                ),
                Err(CoreError::InvalidInput(_))
            ),
            "{path:?}"
        );
        let mut solver =
            SparseDirectSolver::try_new_symbolic_with_path(n, &col_ptr, &row_idx, path)
                .expect("symbolic analysis");
        let mut counters = WorkCounters::default();
        assert!(
            matches!(
                solver.solve_in_place(&mut vec![1.0; n], &mut counters),
                Err(CoreError::LinearSolve(_))
            ),
            "{path:?}"
        );
        let mut not_finite = values.clone();
        not_finite[3] = f64::NAN;
        assert!(
            matches!(
                solver.refactorize(&col_ptr, &row_idx, &not_finite, &mut counters),
                Err(CoreError::NonFinite(_))
            ),
            "{path:?}"
        );
        assert_eq!(counters, WorkCounters::default(), "{path:?}");
    }
}
