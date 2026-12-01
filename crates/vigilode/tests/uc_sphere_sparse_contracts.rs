//! The sparsity pattern of the spatial grids and the sparse direct route on a sphere (plan
//! VIGILODE-UC-20261201, node UC-S1).
//!
//! - the pattern is the structure of the operator, entry for entry, on spheres (odd and even
//!   rings, two rings, two longitudes) and on periodic boxes;
//! - with constant coefficients the sparse route and the separable route agree within 1e-3
//!   tolerance units and take the same steps;
//! - a pure diffusion conserves the area mass to round-off on both;
//! - with a diffusivity that varies over the cells, and with a wind, the sparse route
//!   reproduces the matrix-free routes and conserves the mass; a pattern that misses an entry
//!   is refused.

mod uc_sphere_problems;

use uc_sphere_problems::{Variable, field};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::{DiffusionGrid, SeparableMode, SpatialRows};
use vigilode::{
    Atol, CallbackError, Jacobian, MfStageSolvePolicy, Options, Problem, Rodas5p, Solution,
    SolveError, SparseLuPath, VigilODE,
};

fn sphere(nt: usize, np: usize, kappa: f64) -> DiffusionGrid {
    DiffusionGrid::sphere(nt, np, 1.0, kappa).expect("a sphere")
}

fn mass(grid: &DiffusionGrid, u: &[f64]) -> f64 {
    u.iter()
        .enumerate()
        .map(|(i, v)| v * grid.cell_measure(i).expect("a cell"))
        .sum()
}

fn drift(grid: &DiffusionGrid, before: &[f64], after: &[f64]) -> f64 {
    let scale: f64 = before
        .iter()
        .enumerate()
        .map(|(i, v)| v.abs() * grid.cell_measure(i).expect("a cell"))
        .sum();
    (mass(grid, after) - mass(grid, before)).abs() / scale
}

fn options(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(1.0e-3 * rtol),
        h0: 1.0e-4,
        ..Options::default()
    }
}

/// Largest difference in units of `atol + rtol |y|`.
fn tolerance_units(a: &[f64], b: &[f64], rtol: f64) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs() / (1.0e-3 * rtol + rtol * y.abs()))
        .fold(0.0, f64::max)
}

fn end(solution: &Solution, label: &str) -> Vec<f64> {
    assert!(solution.is_success(), "{label}: {:?}", solution.status);
    solution.final_state().expect("an end point").to_vec()
}

#[test]
fn the_pattern_is_the_structure_of_the_operator() {
    let boxes = [
        DiffusionGrid::periodic_box([5, 4], [1.0, 2.0], [0.3, 0.2]),
        DiffusionGrid::periodic_box([2, 3], [1.0, 2.0], [0.3, 0.2]),
        DiffusionGrid::periodic_box([4, 3, 5], [1.0, 2.0, 1.5], [0.3, 0.2, 0.7]),
        DiffusionGrid::periodic_box([2, 2, 2], [1.0, 2.0, 1.5], [0.3, 0.2, 0.7]),
    ];
    let spheres = [(8, 16), (7, 11), (2, 5), (5, 2), (2, 2), (3, 3)];
    let grids = boxes
        .into_iter()
        .map(|g| g.expect("a box"))
        .chain(spheres.map(|(nt, np)| sphere(nt, np, 0.7)));
    for (case, grid) in grids.enumerate() {
        let n = grid.dimension();
        let pattern = grid.sparsity_pattern().expect("a pattern");
        assert_eq!(pattern.n(), n, "case {case}");
        let (mut unit, mut column) = (vec![0.0; n], vec![0.0; n]);
        let mut rows = vec![Vec::new(); n];
        for j in 0..n {
            unit[j] = 1.0;
            grid.apply(&unit, &mut column, SpatialRows::Serial)
                .expect("the operator");
            unit[j] = 0.0;
            for (i, v) in column.iter().enumerate() {
                if *v != 0.0 {
                    rows[i].push(j);
                }
            }
        }
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(pattern.row(i), row.as_slice(), "case {case} row {i}");
        }
    }
    // the structure does not depend on the coefficient
    assert_eq!(
        sphere(6, 9, 0.0).sparsity_pattern().expect("a pattern"),
        sphere(6, 9, 1.3).sparsity_pattern().expect("a pattern")
    );
}

/// `u_t = L u + c u` with the constant-coefficient operator of `grid`.
fn constant(grid: &DiffusionGrid, c: f64, sparse: bool) -> Problem {
    let (rhs, jvp) = (grid.clone(), grid.clone());
    let problem = Problem::new(grid.dimension(), move |_t, u, du| {
        rhs.apply(u, du, SpatialRows::Serial)?;
        for (d, v) in du.iter_mut().zip(u) {
            *d += c * v;
        }
        Ok::<(), CallbackError>(())
    });
    let product = move |_t: f64, _u: &[f64], v: &[f64], out: &mut [f64]| {
        jvp.apply(v, out, SpatialRows::Serial)?;
        for (d, x) in out.iter_mut().zip(v) {
            *d += c * x;
        }
        Ok::<(), CallbackError>(())
    };
    let jacobian = if sparse {
        Jacobian::sparse_jvp(grid.sparsity_pattern().expect("a pattern"), product)
    } else {
        Jacobian::jvp(product)
    };
    problem.jacobian(jacobian).autonomous()
}

#[test]
fn the_sparse_and_the_separable_route_agree_with_constant_coefficients() {
    for (nt, np, kappa, c) in [
        (8, 16, 1.0, 0.0),
        (7, 11, 0.4, -0.5),
        (16, 32, 0.2, 0.3),
        (24, 48, 1.0, 0.0),
    ] {
        let grid = sphere(nt, np, kappa);
        let y0 = field(&grid, np);
        for rtol in [1.0e-4, 1.0e-6, 1.0e-8] {
            let opts = options(rtol);
            let stages = grid.separable_stages(c).expect("stages");
            for mode in [SeparableMode::Trusted, SeparableMode::default()] {
                let label = format!("{nt}x{np} rtol {rtol:e} {mode:?}");
                let stages = stages.clone().with_mode(mode).expect("a mode");
                let p = constant(&grid, c, false);
                let reference =
                    VigilODE::solve_separable(&p, (0.0, 0.5), &y0, &opts, &stages).expect("a run");
                let separable = end(&reference, &label);
                for path in [
                    SparseLuPath::default(),
                    SparseLuPath::Simplicial,
                    SparseLuPath::Supernodal,
                ] {
                    let run = VigilODE::solve_sparse(
                        &constant(&grid, c, true),
                        (0.0, 0.5),
                        &y0,
                        &opts,
                        path,
                    )
                    .expect("a run");
                    let sparse = end(&run, &label);
                    let apart = tolerance_units(&sparse, &separable, rtol);
                    assert!(apart <= 1.0e-3, "{label} {path:?}: {apart} tolerance units");
                    assert_eq!(
                        (run.stats.accepted_steps, run.stats.rejected_steps),
                        (
                            reference.stats.accepted_steps,
                            reference.stats.rejected_steps
                        ),
                        "{label} {path:?}"
                    );
                    if c == 0.0 {
                        for (name, y) in [("sparse", &sparse), ("separable", &separable)] {
                            let d = drift(&grid, &y0, y);
                            assert!(d <= 1.0e-13, "{label} {path:?} {name}: drift {d:e}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn variable_coefficients_run_on_the_sparse_route() {
    let span = (0.0, 0.2);
    for (nt, np, wind, rho) in [(8, 16, 0.0, 0.0), (9, 14, 0.0, 1.5), (8, 12, 3.0, 0.0)] {
        let grid = sphere(nt, np, 1.0);
        let y0 = field(&grid, np);
        let operator = Variable::new(&grid, nt, np, wind, rho);
        let pattern = grid.sparsity_pattern().expect("a pattern");
        let rtol = 1.0e-7;
        let opts = options(rtol);
        let label = format!("{nt}x{np} wind {wind} rho {rho}");
        let run = VigilODE::solve_sparse(
            &operator.problem(Some(pattern)),
            span,
            &y0,
            &opts,
            SparseLuPath::default(),
        )
        .expect("a run");
        let sparse = end(&run, &label);
        // the matrix-free routes solve the same stage systems to the linear tolerance
        let free = operator.problem(None);
        let shipped = Rodas5p::solve(&free, span, &y0, &opts).expect("a run");
        let policy = MfStageSolvePolicy::ColumnTestedDoubling;
        let p2 = VigilODE::solve_matrix_free(&free, span, &y0, &opts, policy).expect("a run");
        let preconditioner = grid
            .separable_stages(rho)
            .expect("stages")
            .as_preconditioner();
        let preconditioned = VigilODE::solve_matrix_free_preconditioned(
            &free,
            span,
            &y0,
            &opts,
            policy,
            &preconditioner,
        )
        .expect("a run");
        for (name, other) in [
            ("shipped", &shipped),
            ("p2", &p2),
            ("preconditioned", &preconditioned),
        ] {
            let y = end(other, &format!("{label} {name}"));
            let apart = tolerance_units(&y, &sparse, rtol);
            assert!(apart <= 1.0e-2, "{label} {name}: {apart} tolerance units");
        }
        if rho == 0.0 {
            let d = drift(&grid, &y0, &sparse);
            assert!(d <= 1.0e-13, "{label}: drift {d:e}");
        }
        // a pure diffusion with a constant coefficient is another problem
        let other = VigilODE::solve_sparse(
            &constant(&grid, 0.0, true),
            span,
            &y0,
            &opts,
            SparseLuPath::default(),
        )
        .expect("a run");
        assert!(
            tolerance_units(&end(&other, &label), &sparse, rtol) > 1.0e3,
            "{label}"
        );
    }
}

#[test]
fn a_pattern_without_the_periodic_longitude_is_refused() {
    let (nt, np) = (6, 9);
    let grid = sphere(nt, np, 1.0);
    let rows: Vec<Vec<usize>> = {
        let full = grid.sparsity_pattern().expect("a pattern");
        (0..grid.dimension())
            .map(|i| {
                let keep = |j: &&usize| (**j).abs_diff(i) != np - 1;
                full.row(i).iter().filter(keep).copied().collect()
            })
            .collect()
    };
    let cut = SparsityPattern::from_rows(grid.dimension(), &rows).expect("a pattern");
    assert!(cut.nnz() < grid.sparsity_pattern().expect("a pattern").nnz());
    let operator = Variable::new(&grid, nt, np, 0.0, 0.0);
    let outcome = VigilODE::solve_sparse(
        &operator.problem(Some(cut)),
        (0.0, 0.1),
        &field(&grid, np),
        &options(1.0e-6),
        SparseLuPath::default(),
    );
    assert!(
        matches!(outcome, Err(SolveError::Driver(_))),
        "a violated pattern must end the run"
    );
}
