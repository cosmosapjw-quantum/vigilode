//! Gate executable of plan VIGILODE-UC-20261201, node UC-W1: the frozen-matrix
//! W-method driver against RODAS5P on the grid problem of node UC-C5.
//!
//! Arms (every sparse arm on the supernodal path of the LU):
//!
//!   rodas5p-sparse   protected client driver with `SparseLuStageClient`
//!   rodas5p-p2       `VigilODE::solve_matrix_free`, `ColumnTestedDoubling`
//!                    (three dimensions only)
//!   w5               `integrate_w5_frozen_observed` with the step-ratio monitor
//!   w5-no-monitor    the same without the monitor (descriptive)
//!
//! Every arm runs every tolerance of the ladder `10^-4, 10^-4.5, ..., 10^-8`,
//! `runs` times, the arms interleaved. The error is the largest component of
//! `|y - y_ref| / (1e-3 + |y_ref|)` at the end point; reference: the
//! `rodas5p-sparse` arm at rtol 1e-10. One JSON line per (rtol, arm) with the
//! wall time of every run; counts must repeat, and the executable asserts it.
//! Wall times are diagnostic. Usage: `uc_w5_frozen <2|3> <points> <runs>`.

#[path = "../../rodas5p-integrators/tests/uc_grid_problems/mod.rs"]
mod uc_grid_problems;

use std::sync::Arc;
use std::time::Instant;

use rodas5p_integrators::stage_clients::assembly::SparsityPattern;
use rodas5p_integrators::stage_clients::{SparseLuPath, SparseLuStageClient};
use rodas5p_integrators::{
    AdaptiveStepConfig, OutputSchedule, W5FrozenControl, W5StepMonitor,
    integrate_rodas5p_fast_client_observed_with_atol, integrate_w5_frozen_observed,
};
use serde_json::{Value, json};
use uc_grid_problems::{GridOperator, ode_problem};
use vigilode::{
    Atol, CallbackError, Jacobian, MfStageSolvePolicy, Options, Problem, Status, VigilODE,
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

/// One run: end state (if it completed), counts, wall time in milliseconds.
type Run = (Option<Vec<f64>>, Value, f64);

fn client(grid: &GridOperator) -> Box<SparseLuStageClient> {
    let pattern = SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a pattern");
    Box::new(SparseLuStageClient::with_path(&pattern, SparseLuPath::Supernodal).expect("a client"))
}

fn rodas5p_sparse(grid: &Arc<GridOperator>, rtol: f64) -> Run {
    let problem = ode_problem(grid).expect("a problem");
    let config = adaptive(rtol);
    let output = OutputSchedule::new(vec![SPAN.0, SPAN.1]).expect("a schedule");
    let (y0, atol) = (grid.initial_state(), vec![config.atol; grid.n]);
    let start = Instant::now();
    let (run, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &problem,
        client(grid),
        SPAN,
        &y0,
        &config,
        &output,
        &atol,
    )
    .expect("a RODAS5P run");
    let wall = start.elapsed().as_secs_f64() * 1e3;
    let c = &run.observed.counters;
    let record = json!({
        "success": run.observed.success, "accepted": run.accepted_steps,
        "rejected": run.rejected_steps, "rhs_calls": c.rhs_calls, "jvp_calls": c.jvp_calls,
        "jacobian_builds": c.jacobian_builds, "factorizations": c.direct_factorizations,
        "direct_solves": c.direct_solve_calls, "driver": run.driver,
    });
    (run.observed.y.last().cloned(), record, wall)
}

fn w5(grid: &Arc<GridOperator>, rtol: f64, monitor: W5StepMonitor) -> Run {
    let problem = ode_problem(grid).expect("a problem");
    let config = adaptive(rtol);
    let output = OutputSchedule::new(vec![SPAN.0, SPAN.1]).expect("a schedule");
    let (y0, atol) = (grid.initial_state(), vec![config.atol; grid.n]);
    let start = Instant::now();
    let (run, _) = integrate_w5_frozen_observed(
        &problem,
        client(grid),
        SPAN,
        &y0,
        W5FrozenControl {
            adaptive: &config,
            atol: &atol,
            monitor,
        },
        &output,
    )
    .expect("a W-method run");
    let wall = start.elapsed().as_secs_f64() * 1e3;
    let c = &run.observed.counters;
    let record = json!({
        "success": run.observed.success, "accepted": run.accepted_steps,
        "rejected": run.rejected_steps, "rhs_calls": c.rhs_calls, "jvp_calls": c.jvp_calls,
        "jacobian_builds": c.jacobian_builds, "factorizations": c.direct_factorizations,
        "direct_solves": c.direct_solve_calls, "driver": run.driver,
        "work": run.work, "stop": run.stop,
    });
    let end = run.observed.success.then_some(run.y);
    (end, record, wall)
}

fn rodas5p_p2(grid: &Arc<GridOperator>, rtol: f64) -> Run {
    let (rhs_grid, jvp_grid) = (Arc::clone(grid), Arc::clone(grid));
    let problem = Problem::new(grid.n, move |_t, u, du| {
        rhs_grid.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(move |_t, u, v, out| {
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
    let y0 = grid.initial_state();
    let policy = MfStageSolvePolicy::ColumnTestedDoubling;
    let start = Instant::now();
    let run = VigilODE::solve_matrix_free(&problem, SPAN, &y0, &options, policy)
        .expect("a matrix-free run");
    let wall = start.elapsed().as_secs_f64() * 1e3;
    let success = matches!(run.status, Status::Success);
    let c = &run.stats.counters;
    let record = json!({
        "success": success, "accepted": run.stats.accepted_steps,
        "rejected": run.stats.rejected_steps, "rhs_calls": c.rhs_calls,
        "jvp_calls": c.jvp_calls, "jacobian_builds": c.jacobian_builds,
        "factorizations": c.direct_factorizations, "direct_solves": c.direct_solve_calls,
        "linear_iterations": c.linear_iterations,
    });
    let end = if success {
        run.final_state().map(<[f64]>::to_vec)
    } else {
        None
    };
    (end, record, wall)
}

fn error(y: &[f64], reference: &[f64]) -> f64 {
    y.iter()
        .zip(reference)
        .map(|(a, r)| (a - r).abs() / (ATOL_SCALE + r.abs()))
        .fold(0.0_f64, f64::max)
}

type Arm = (&'static str, fn(&Arc<GridOperator>, f64) -> Run);

fn main() {
    let usage = "usage: uc_w5_frozen <2|3> <points per axis> <runs>";
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .map(|s| s.parse().expect(usage))
        .collect();
    let [dim, points, runs] = args[..] else {
        panic!("{usage}")
    };
    let grid = GridOperator::new(dim, points, 0.3, 4.0);
    let (reference, reference_record, _) = rodas5p_sparse(&grid, 1.0e-10);
    assert_eq!(reference_record["success"], true, "the reference run");
    let reference = reference.expect("a reference end point");
    let mut arms: Vec<Arm> = vec![
        ("rodas5p-sparse", rodas5p_sparse),
        ("w5", |g, r| w5(g, r, W5StepMonitor::Rodas5pProbe)),
        ("w5-no-monitor", |g, r| w5(g, r, W5StepMonitor::Off)),
    ];
    if dim == 3 {
        arms.push(("rodas5p-p2", rodas5p_p2));
    }
    for half_decade in 8..=16 {
        let rtol = 10.0_f64.powf(-0.5 * f64::from(half_decade));
        let mut walls = vec![Vec::new(); arms.len()];
        let mut first: Vec<Option<(Option<Vec<f64>>, Value)>> = vec![None; arms.len()];
        for _ in 0..runs {
            for (slot, (name, arm)) in arms.iter().enumerate() {
                let (end, record, wall) = arm(&grid, rtol);
                walls[slot].push(wall);
                match &first[slot] {
                    None => first[slot] = Some((end, record)),
                    Some(seen) => assert_eq!(*seen, (end, record), "{name}: counts repeat"),
                }
            }
        }
        for (slot, (name, _)) in arms.iter().enumerate() {
            let (end, record) = first[slot].take().expect("a run");
            let mut row = record;
            row["arm"] = json!(name);
            row["dimension"] = json!(dim);
            row["points_per_axis"] = json!(points);
            row["n"] = json!(grid.n);
            row["rtol"] = json!(rtol);
            row["error"] = json!(end.map(|y| error(&y, &reference)));
            row["wall_ms"] = json!(walls[slot]);
            println!("{row}");
        }
    }
}
