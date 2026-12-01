//! Contracts of the sparse direct stage client (research run
//! `research/unified_combination_referee_20261201`, node UC-C5).
//!
//! - the Jacobian read from one JVP per colour group is the Jacobian read
//!   from one JVP per column, bit for bit, with a number of products that
//!   does not grow with the order;
//! - a run of the protected fast driver through the client agrees with the
//!   dense driver on the same problem, in two and in three dimensions;
//! - the counters are the client's documented ones;
//! - a pattern that the JVP contradicts, a problem without a JVP and another
//!   order are refused;
//! - the numeric path of the LU (node UC-C6) changes the rounding of the
//!   elimination and nothing else: steps and counters are those of the
//!   library's own selection, which is `SparseLuStageClient::new` bit for bit.

mod uc_grid_problems;

use std::sync::Arc;

use rodas5p_core::{CoreError, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::assembly::SparsityPattern;
use rodas5p_integrators::stage_clients::{SPARSE_LU_CLIENT_ID, SparseLuPath, SparseLuStageClient};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, StageLinearSystem,
    integrate_rodas5p_fast_client_observed_with_atol, integrate_rodas5p_fast_observed,
};
use uc_grid_problems::{GridOperator, ode_problem};

fn pattern(grid: &GridOperator) -> SparsityPattern {
    SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a valid pattern")
}

fn adaptive(rtol: f64, atol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        atol,
        rtol,
        initial_step: 1.0e-6,
        max_attempts: 100_000,
        ..AdaptiveStepConfig::default()
    }
}

#[test]
fn coloured_products_return_the_jacobian_columns_bit_for_bit() {
    for (dim, points) in [(2, 9), (3, 5)] {
        let grid = GridOperator::new(dim, points, 0.3, 4.0);
        let problem = ode_problem(&grid).expect("a problem");
        let y = grid.initial_state();
        let mut client = SparseLuStageClient::new(&pattern(&grid)).expect("a client");
        assert_eq!(client.dimension(), grid.n);
        assert_eq!(client.stored_entries(), pattern(&grid).nnz());
        // the number of products depends on the stencil, not on the order
        assert!(
            (2 * dim + 1..=4 * dim + 1).contains(&client.colours()),
            "{dim}D: {} colours",
            client.colours()
        );
        let mut counters = WorkCounters::default();
        client
            .linearize(&problem, 0.0, &y, &mut counters)
            .expect("linearization");
        assert_eq!(counters.jvp_calls, client.colours() as u64);
        assert_eq!(counters.jvp_vectors, client.colours() as u64);

        let rows = grid.pattern_rows();
        let (mut unit, mut column) = (vec![0.0; grid.n], vec![0.0; grid.n]);
        for j in 0..grid.n {
            unit[j] = 1.0;
            grid.jvp(&y, &unit, &mut column);
            unit[j] = 0.0;
            for i in 0..grid.n {
                let declared = rows[i].binary_search(&j).is_ok();
                match client.jacobian_entry(i, j) {
                    Some(value) => {
                        assert!(declared, "({i}, {j}) is not declared");
                        assert_eq!(value.to_bits(), column[i].to_bits(), "({i}, {j})");
                    }
                    None => {
                        assert!(!declared, "({i}, {j}) is declared");
                        assert_eq!(column[i], 0.0, "({i}, {j}) is outside the pattern");
                    }
                }
            }
        }
    }
}

#[test]
fn a_client_run_agrees_with_the_dense_driver() {
    for (dim, points, rtol) in [(2, 12, 1.0e-6), (3, 6, 1.0e-6), (2, 12, 1.0e-9)] {
        let label = format!("{dim}D m = {points}, rtol {rtol:e}");
        let grid = GridOperator::new(dim, points, 0.3, 4.0);
        let problem = ode_problem(&grid).expect("a problem");
        let y0 = grid.initial_state();
        let span = (0.0, 0.5);
        let config = adaptive(rtol, 1.0e-3 * rtol);
        let output = OutputSchedule::new(vec![span.0, span.1]).expect("a schedule");
        let dense = integrate_rodas5p_fast_observed(&problem, span, &y0, &config, &output)
            .expect("dense run");
        assert!(dense.observed.success, "{label}");

        let client = SparseLuStageClient::new(&pattern(&grid)).expect("a client");
        let colours = client.colours();
        let (run, partial, _client) = integrate_rodas5p_fast_client_observed_with_atol(
            &problem,
            Box::new(client),
            span,
            &y0,
            &config,
            &output,
            &vec![config.atol; grid.n],
        )
        .expect("client run");
        assert!(run.observed.success && partial.is_none(), "{label}");
        // the same stages, controller and output; only the elimination order differs
        assert_eq!(run.accepted_steps, dense.accepted_steps, "{label}");
        assert_eq!(run.rejected_steps, dense.rejected_steps, "{label}");
        let (a, b) = (
            run.observed.y.last().expect("end point"),
            dense.observed.y.last().expect("end point"),
        );
        let worst = a
            .iter()
            .zip(b)
            .map(|(p, q)| (p - q).abs() / (config.atol + rtol * q.abs()))
            .fold(0.0_f64, f64::max);
        assert!(worst <= 1.0e-3, "{label}: {worst} tolerance units apart");

        let c = &run.observed.counters;
        assert_eq!(c.jvp_calls, colours as u64 * c.jacobian_builds, "{label}");
        assert_eq!(c.direct_factorizations, run.attempts as u64, "{label}");
        assert_eq!(c.direct_solve_calls, 8 * run.attempts as u64, "{label}");
        // the dense driver reads the same Jacobian from one product per column
        assert_eq!(
            dense.observed.counters.jvp_calls,
            grid.n as u64 * dense.observed.counters.jacobian_builds,
            "{label}"
        );
    }
}

#[test]
fn an_undeclared_dependence_fails_closed() {
    let grid = GridOperator::new(2, 6, 0.3, 4.0);
    let problem = ode_problem(&grid).expect("a problem");
    let mut rows = grid.pattern_rows();
    rows[7].clear(); // row 7 is declared to depend on nothing
    let wrong = SparsityPattern::from_rows(grid.n, &rows).expect("a valid pattern");
    let mut client = SparseLuStageClient::new(&wrong).expect("a client");
    let error = client
        .linearize(
            &problem,
            0.0,
            &grid.initial_state(),
            &mut WorkCounters::default(),
        )
        .expect_err("the product contradicts the pattern");
    assert!(
        matches!(&error, CoreError::InvalidInput(message) if message.contains("row 7")),
        "{error}"
    );

    // through the driver the violation ends the run instead of rejecting attempts
    let config = adaptive(1.0e-6, 1.0e-9);
    let output = OutputSchedule::new(vec![0.0, 0.1]).expect("a schedule");
    let outcome = integrate_rodas5p_fast_client_observed_with_atol(
        &problem,
        Box::new(SparseLuStageClient::new(&wrong).expect("a client")),
        (0.0, 0.1),
        &grid.initial_state(),
        &config,
        &output,
        &vec![config.atol; grid.n],
    );
    assert!(matches!(outcome, Err(CoreError::InvalidInput(_))));
}

#[test]
fn a_problem_without_a_jvp_and_another_order_are_refused() {
    let grid = GridOperator::new(2, 4, 0.3, 4.0);
    let mut client = SparseLuStageClient::new(&pattern(&grid)).expect("a client");
    let y = grid.initial_state();
    let n = grid.n;
    let dense_only = OdeProblem::new(
        "dense-only",
        n,
        Arc::new(|_t: f64, _y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t: f64, _y: &[f64]| {
            Ok(DenseMatrix::zeros(n, n))
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("a problem");
    let mut counters = WorkCounters::default();
    assert!(matches!(
        client.linearize(&dense_only, 0.0, &y, &mut counters),
        Err(CoreError::InvalidInput(_))
    ));
    assert_eq!(counters.jvp_calls, 0);

    let other = GridOperator::new(2, 5, 0.3, 4.0);
    let other_problem = ode_problem(&other).expect("a problem");
    assert!(matches!(
        client.linearize(&other_problem, 0.0, &other.initial_state(), &mut counters),
        Err(CoreError::Dimension(_))
    ));
    // a solve before any factorization is a rejected attempt, not a wrong answer
    assert!(matches!(
        client.solve_in_place(&mut vec![1.0; n], &mut counters),
        Err(CoreError::LinearSolve(_))
    ));
    assert!(SPARSE_LU_CLIENT_ID.contains("sparse-lu"));
}

#[test]
fn the_lu_path_changes_the_rounding_and_nothing_else() {
    for (dim, points) in [(2, 12), (3, 6)] {
        let grid = GridOperator::new(dim, points, 0.3, 4.0);
        let problem = ode_problem(&grid).expect("a problem");
        let y0 = grid.initial_state();
        let span = (0.0, 0.5);
        let rtol = 1.0e-6;
        let config = adaptive(rtol, 1.0e-3 * rtol);
        let output = OutputSchedule::new(vec![span.0, span.1]).expect("a schedule");
        let run = |client: SparseLuStageClient| {
            let (run, partial, _client) = integrate_rodas5p_fast_client_observed_with_atol(
                &problem,
                Box::new(client),
                span,
                &y0,
                &config,
                &output,
                &vec![config.atol; grid.n],
            )
            .expect("client run");
            assert!(run.observed.success && partial.is_none());
            run
        };
        let reference = run(SparseLuStageClient::new(&pattern(&grid)).expect("a client"));
        let end = |r: &rodas5p_integrators::Rodas5pFastResult| {
            r.observed.y.last().expect("end point").clone()
        };
        for path in [
            SparseLuPath::LibraryDefault,
            SparseLuPath::FlopThreshold,
            SparseLuPath::Simplicial,
            SparseLuPath::Supernodal,
        ] {
            let label = format!("{dim}D m = {points}, {path:?}");
            let client = SparseLuStageClient::with_path(&pattern(&grid), path).expect("a client");
            assert_eq!(client.lu_path(), path, "{label}");
            let other = run(client);
            assert_eq!(other.accepted_steps, reference.accepted_steps, "{label}");
            assert_eq!(other.rejected_steps, reference.rejected_steps, "{label}");
            assert_eq!(other.attempts, reference.attempts, "{label}");
            assert_eq!(
                other.observed.counters, reference.observed.counters,
                "{label}"
            );
            let (a, b) = (end(&other), end(&reference));
            if path == SparseLuPath::LibraryDefault {
                let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                assert_eq!(bits(&a), bits(&b), "{label}");
            }
            let worst = a
                .iter()
                .zip(&b)
                .map(|(p, q)| (p - q).abs() / (config.atol + rtol * q.abs()))
                .fold(0.0_f64, f64::max);
            assert!(worst <= 1.0e-6, "{label}: {worst} tolerance units apart");
        }
        assert_eq!(
            SparseLuStageClient::new(&pattern(&grid))
                .expect("a client")
                .lu_path(),
            SparseLuPath::LibraryDefault
        );
    }
}
