//! `VigilODE::solve_sparse_dense` (referee loop 2026-12-07, node RL-C5): the sparse direct
//! stage client with the continuous extension, against the dense route on the same problem.
use vigilode::coloring::SparsityPattern;
use vigilode::{
    Atol, CallbackError, DriverWork, InteriorError, Jacobian, Options, Problem, Rodas5p,
    SolveError, SparseLuPath, Unsupported, VigilODE,
};

const N: usize = 96;

/// Periodic reaction-diffusion with a cubic reaction and a cyclic (non-banded) pattern.
fn rhs(y: &[f64], f: &mut [f64]) {
    let inv = (N as f64 / (2.0 * std::f64::consts::PI)).powi(2);
    for i in 0..N {
        let (l, r) = (y[(i + N - 1) % N], y[(i + 1) % N]);
        f[i] = 0.05 * inv * (l - 2.0 * y[i] + r) + 4.0 * y[i] * (1.0 - y[i] * y[i]);
    }
}

fn jvp(y: &[f64], v: &[f64], out: &mut [f64]) {
    let inv = (N as f64 / (2.0 * std::f64::consts::PI)).powi(2);
    for i in 0..N {
        let (l, r) = (v[(i + N - 1) % N], v[(i + 1) % N]);
        out[i] = 0.05 * inv * (l - 2.0 * v[i] + r) + 4.0 * (1.0 - 3.0 * y[i] * y[i]) * v[i];
    }
}

fn sparse_problem() -> Problem {
    let rows: Vec<Vec<usize>> = (0..N)
        .map(|i| {
            let mut row = vec![(i + N - 1) % N, i, (i + 1) % N];
            row.sort_unstable();
            row
        })
        .collect();
    let pattern = SparsityPattern::from_rows(N, &rows).expect("pattern");
    Problem::new(N, |_, y, f| {
        rhs(y, f);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, |_, y, v, out| {
        jvp(y, v, out);
        Ok(())
    }))
    .autonomous()
}

fn dense_problem() -> Problem {
    Problem::new(N, |_, y, f| {
        rhs(y, f);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, y, jac| {
        jac.fill(0.0);
        let mut e = vec![0.0; N];
        let mut col = vec![0.0; N];
        for j in 0..N {
            e[j] = 1.0;
            jvp(y, &e, &mut col);
            e[j] = 0.0;
            for i in 0..N {
                jac[i * N + j] = col[i];
            }
        }
        Ok(())
    }))
    .autonomous()
}

fn y0() -> Vec<f64> {
    (0..N)
        .map(|i| 0.3 + 0.2 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).sin())
        .collect()
}

#[test]
fn sparse_dense_output_matches_the_dense_route_on_a_grid() {
    let opts = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        dense_output: true,
        ..Options::default()
    };
    let span = (0.0, 2.0);
    let sparse = VigilODE::solve_sparse_dense(
        &sparse_problem(),
        span,
        &y0(),
        &opts,
        SparseLuPath::default(),
    )
    .expect("sparse dense");
    let dense = Rodas5p::solve(&dense_problem(), span, &y0(), &opts).expect("dense");
    assert!(sparse.is_success() && dense.is_success());
    assert!(matches!(
        sparse.stats.driver_work,
        DriverWork::SparseClientDense { .. }
    ));
    assert!(sparse.t.len() > 2, "accepted landings are returned");
    for k in 0..=40 {
        let t = 2.0 * k as f64 / 40.0;
        let (a, b) = (
            sparse.at(t).expect("sparse at"),
            dense.at(t).expect("dense at"),
        );
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() < 5.0e-7, "t = {t}: {x:e} against {y:e}");
        }
    }
    // The interior control off is the other supported control.
    let off = Options {
        interior_error: InteriorError::Off,
        ..opts.clone()
    };
    let run = VigilODE::solve_sparse_dense(
        &sparse_problem(),
        span,
        &y0(),
        &off,
        SparseLuPath::default(),
    )
    .expect("off");
    assert!(run.is_success() && run.at(1.0).is_some());
}

#[test]
fn refusals_keep_their_types() {
    let opts = Options {
        dense_output: true,
        ..Options::default()
    };
    // Not a sparse declaration.
    assert!(matches!(
        VigilODE::solve_sparse_dense(
            &dense_problem(),
            (0.0, 1.0),
            &y0(),
            &opts,
            SparseLuPath::default()
        ),
        Err(SolveError::Unsupported(
            Unsupported::SparsePolicyRequiresSparsePattern
        ))
    ));
    // Enforce is the sequential driver's control.
    let enforce = Options {
        interior_error: InteriorError::Enforce,
        ..opts.clone()
    };
    assert!(matches!(
        VigilODE::solve_sparse_dense(
            &sparse_problem(),
            (0.0, 1.0),
            &y0(),
            &enforce,
            SparseLuPath::default()
        ),
        Err(SolveError::Unsupported(
            Unsupported::PreparedSparseInteriorEnforce
        ))
    ));
    // The endpoint entry keeps refusing dense output: its scope is unchanged.
    assert!(
        VigilODE::solve_sparse(
            &sparse_problem(),
            (0.0, 1.0),
            &y0(),
            &opts,
            SparseLuPath::default()
        )
        .is_err()
    );
}
