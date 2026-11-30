//! Route comparison on a reaction-diffusion problem with a variable,
//! non-separable coefficient on a box grid in two or three dimensions
//! (research run `research/unified_combination_referee_20261201`, node UC-C5).
//!
//! Every arm runs the same RODAS5P stages and controller family; the arms
//! differ in how the stage systems `W x = b` are solved:
//!
//!   sparse-direct    protected fast driver with `SparseLuStageClient`
//!                    (Jacobian from one JVP per colour group, sparse LU on the
//!                    library's own choice of numeric path)
//!   sparse-direct-supernodal
//!                    the same client on the supernodal path (node UC-C6)
//!   banded           `integrate_rodas5p_fast_banded_observed`, band `m^(d-1)`
//!                    (skipped when the band storage would exceed 2^27 entries
//!                    or the environment variable `UC_SKIP_BANDED` is set)
//!   matrix-free      `Rodas5p::solve` on the JVP problem (the facade's
//!                    matrix-free route, shipped GMRES)
//!   matrix-free-p2   `VigilODE::solve_matrix_free` with `ColumnTestedDoubling`
//!
//! Reference: the sparse-direct arm at rtol 1e-10; the end-point error is the
//! largest component error in units of `atol + rtol |y_ref|`. One JSON line per
//! (rtol, arm). Counts are deterministic; wall time is one run, diagnostic only.
//! Usage: `uc_grid_routes <2|3> <points per axis> [rtol ...]`. With the
//! environment variable `UC_ONLY_SPARSE` set, only the two sparse arms run.
//! With `UC_REGISTRY_ARMS` set, each sparse arm is followed by the same run
//! through the registry (`VigilODE::solve_method` with
//! `StagePolicy::SparseDirect`; arm name with the suffix `-registry`; plan
//! VIGILODE-UC-20261201, node UC-P1).

#[path = "../../rodas5p-integrators/tests/uc_grid_problems/mod.rs"]
mod uc_grid_problems;

use std::sync::Arc;
use std::time::Instant;

use rodas5p_integrators::stage_clients::assembly::SparsityPattern;
use rodas5p_integrators::stage_clients::{SparseLuPath, SparseLuStageClient};
use rodas5p_integrators::{
    AdaptiveStepConfig, BandedJacobian, OutputSchedule, integrate_rodas5p_fast_banded_observed,
    integrate_rodas5p_fast_client_observed_with_atol,
};
use serde_json::{Value, json};
use uc_grid_problems::{GridOperator, ode_problem};
use vigilode::{
    Atol, CallbackError, DriverWork, Jacobian, MethodChoice, MethodParams, MethodResult,
    MfStageSolvePolicy, Options, Problem, Rodas5p, Solution, StagePolicy, VigilODE,
};

const SPAN: (f64, f64) = (0.0, 0.5);
const ATOL_SCALE: f64 = 1.0e-3;

fn adaptive(rtol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        atol: ATOL_SCALE * rtol,
        rtol,
        initial_step: 1.0e-6,
        max_attempts: 100_000,
        ..AdaptiveStepConfig::default()
    }
}

fn error_units(y: &[f64], reference: &[f64], rtol: f64) -> f64 {
    y.iter()
        .zip(reference)
        .map(|(a, r)| (a - r).abs() / (ATOL_SCALE * rtol + rtol * r.abs()))
        .fold(0.0_f64, f64::max)
}

/// One sparse-direct run: the end state, the counters and the wall time.
fn sparse_direct(
    grid: &Arc<GridOperator>,
    rtol: f64,
    path: SparseLuPath,
) -> (Vec<f64>, Value, f64) {
    let problem = ode_problem(grid).expect("a problem");
    let pattern = SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a pattern");
    let config = adaptive(rtol);
    let output = OutputSchedule::new(vec![SPAN.0, SPAN.1]).expect("a schedule");
    let start = Instant::now();
    let client = SparseLuStageClient::with_path(&pattern, path).expect("a client");
    let colours = client.colours();
    let (run, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &problem,
        Box::new(client),
        SPAN,
        &grid.initial_state(),
        &config,
        &output,
        &vec![config.atol; grid.n],
    )
    .expect("sparse-direct run");
    let wall = start.elapsed().as_secs_f64() * 1e3;
    let c = &run.observed.counters;
    let record = json!({
        "success": run.observed.success, "accepted": run.accepted_steps,
        "rejected": run.rejected_steps, "rhs_calls": c.rhs_calls, "jvp_calls": c.jvp_calls,
        "jacobian_builds": c.jacobian_builds, "factorizations": c.direct_factorizations,
        "direct_solves": c.direct_solve_calls, "linear_iterations": c.linear_iterations,
        "colours": colours, "driver": run.driver, "lu_path": format!("{path:?}"),
    });
    (
        run.observed.y.last().expect("end point").clone(),
        record,
        wall,
    )
}

fn facade_record(solution: &Solution) -> Value {
    let c = &solution.stats.counters;
    json!({
        "success": solution.is_success(), "accepted": solution.stats.accepted_steps,
        "rejected": solution.stats.rejected_steps, "rhs_calls": c.rhs_calls,
        "jvp_calls": c.jvp_calls, "jacobian_builds": c.jacobian_builds,
        "factorizations": c.direct_factorizations, "direct_solves": c.direct_solve_calls,
        "linear_iterations": c.linear_iterations, "driver": solution.stats.route.driver_id,
    })
}

/// The sparse-direct run through the registry, in the form of [`sparse_direct`].
fn sparse_registry(
    grid: &Arc<GridOperator>,
    rtol: f64,
    path: SparseLuPath,
) -> (Vec<f64>, Value, f64) {
    let pattern = vigilode::coloring::SparsityPattern::from_rows(grid.n, &grid.pattern_rows())
        .expect("a pattern");
    let (rhs_grid, jvp_grid) = (Arc::clone(grid), Arc::clone(grid));
    let problem = Problem::new(grid.n, move |_t, u, du| {
        rhs_grid.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_t, u, v, out| {
        jvp_grid.jvp(u, v, out);
        Ok(())
    }))
    .autonomous();
    let options = Options {
        rtol,
        atol: Atol::Scalar(ATOL_SCALE * rtol),
        h0: 1.0e-6,
        ..Options::default()
    };
    let params = MethodParams {
        stages: StagePolicy::SparseDirect(path),
        ..MethodParams::default()
    };
    let y0 = grid.initial_state();
    let start = Instant::now();
    let choice = MethodChoice::Explicit("rodas5p");
    let solution = VigilODE::solve_method(&problem, SPAN, &y0, &options, choice, &params)
        .expect("registry run");
    let wall = start.elapsed().as_secs_f64() * 1e3;
    let MethodResult::Rodas5p(solution) = solution.into_result() else {
        panic!("a RODAS5P record")
    };
    let mut record = facade_record(&solution);
    let DriverWork::SparseClient {
        colours, lu_path, ..
    } = solution.stats.driver_work
    else {
        panic!("a sparse client record")
    };
    record["colours"] = json!(colours);
    record["lu_path"] = json!(format!("{lu_path:?}"));
    (
        solution.final_state().expect("end point").to_vec(),
        record,
        wall,
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: uc_grid_routes <2|3> <points per axis> [rtol ...]";
    let dim: usize = args.first().and_then(|s| s.parse().ok()).expect(usage);
    let points: usize = args.get(1).and_then(|s| s.parse().ok()).expect(usage);
    let rtols: Vec<f64> = if args.len() > 2 {
        args[2..].iter().map(|s| s.parse().expect(usage)).collect()
    } else {
        vec![1.0e-4, 1.0e-6]
    };
    let grid = GridOperator::new(dim, points, 0.3, 4.0);
    let y0 = grid.initial_state();
    let (reference, _, reference_ms) = sparse_direct(&grid, 1.0e-10, SparseLuPath::LibraryDefault);
    let emit = |rtol: f64, arm: &str, record: Value, end: Option<&[f64]>, wall: f64| {
        let mut row = record;
        row["arm"] = json!(arm);
        row["dimension"] = json!(dim);
        row["points_per_axis"] = json!(points);
        row["n"] = json!(grid.n);
        row["rtol"] = json!(rtol);
        row["wall_ms"] = json!(wall);
        row["reference_wall_ms"] = json!(reference_ms);
        row["error_tol_units"] = json!(end.map(|y| error_units(y, &reference, rtol)));
        println!("{row}");
    };

    let (rhs_grid, jvp_grid) = (Arc::clone(&grid), Arc::clone(&grid));
    let facade = Problem::new(grid.n, move |_t, u, du| {
        rhs_grid.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(move |_t, u, v, out| {
        jvp_grid.jvp(u, v, out);
        Ok(())
    }))
    .autonomous();

    for rtol in rtols {
        for (path, arm) in [
            (SparseLuPath::LibraryDefault, "sparse-direct"),
            (SparseLuPath::Supernodal, "sparse-direct-supernodal"),
        ] {
            let (end, record, wall) = sparse_direct(&grid, rtol, path);
            emit(rtol, arm, record, Some(&end), wall);
            if std::env::var_os("UC_REGISTRY_ARMS").is_some() {
                let (end, record, wall) = sparse_registry(&grid, rtol, path);
                emit(rtol, &format!("{arm}-registry"), record, Some(&end), wall);
            }
        }
        if std::env::var_os("UC_ONLY_SPARSE").is_some() {
            continue;
        }

        let half = grid.half_bandwidth();
        let skip_banded = std::env::var_os("UC_SKIP_BANDED").is_some();
        if !skip_banded && grid.n * (2 * half + 1) <= 1 << 27 {
            let problem = ode_problem(&grid).expect("a problem");
            let fill_grid = Arc::clone(&grid);
            let band = BandedJacobian {
                lower: half,
                upper: half,
                fill: Arc::new(move |_t, u, storage| {
                    fill_grid.band_fill(u, storage);
                    Ok(())
                }),
            };
            let output = OutputSchedule::new(vec![SPAN.0, SPAN.1]).expect("a schedule");
            let start = Instant::now();
            let run = integrate_rodas5p_fast_banded_observed(
                &problem,
                &band,
                SPAN,
                &y0,
                &adaptive(rtol),
                &output,
            )
            .expect("banded run");
            let wall = start.elapsed().as_secs_f64() * 1e3;
            let c = &run.fast.observed.counters;
            let record = json!({
                "success": run.fast.observed.success, "accepted": c.accepted_steps,
                "rejected": c.rejected_steps, "rhs_calls": c.rhs_calls, "jvp_calls": c.jvp_calls,
                "jacobian_builds": c.jacobian_builds, "factorizations": c.direct_factorizations,
                "direct_solves": c.direct_solve_calls, "linear_iterations": c.linear_iterations,
                "half_bandwidth": half,
            });
            emit(
                rtol,
                "banded",
                record,
                run.fast.observed.y.last().map(Vec::as_slice),
                wall,
            );
        }

        let options = Options {
            rtol,
            atol: Atol::Scalar(ATOL_SCALE * rtol),
            h0: 1.0e-6,
            ..Options::default()
        };
        for (arm, policy) in [
            ("matrix-free", None),
            (
                "matrix-free-p2",
                Some(MfStageSolvePolicy::ColumnTestedDoubling),
            ),
        ] {
            let start = Instant::now();
            let outcome = match policy {
                None => Rodas5p::solve(&facade, SPAN, &y0, &options),
                Some(policy) => VigilODE::solve_matrix_free(&facade, SPAN, &y0, &options, policy),
            };
            let wall = start.elapsed().as_secs_f64() * 1e3;
            match outcome {
                Ok(solution) => emit(
                    rtol,
                    arm,
                    facade_record(&solution),
                    solution.final_state(),
                    wall,
                ),
                Err(error) => emit(rtol, arm, json!({"error": error.to_string()}), None, wall),
            }
        }
    }
}
