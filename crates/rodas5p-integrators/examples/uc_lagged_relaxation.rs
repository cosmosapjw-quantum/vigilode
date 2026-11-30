//! Measurement of the Cayley relaxation of the lagged-factorization RODAS5P
//! driver (research run `research/unified_combination_referee_20261201`,
//! node UC-C2; protocol in its `PREREGISTRATION.md`).
//!
//! Arms: the fast driver, the registered lagged driver (`omega = 1`), the
//! lagged driver with `LaggedRelaxation::Cayley` (node UC-C2) and with
//! `LaggedRelaxation::CayleyTransport` of one and two extra terms (node UC-C3). Cases: the two of the B1
//! node (HIRES; Brusselator 1D with 50 cells, n = 100) and two more
//! (Robertson; Brusselator 1D with 200 cells, n = 400, dense storage).
//! Reference: the fast driver at rtol 1e-11, as in the B1 node. One JSON line
//! per (case, rtol, arm) on stdout. Counts are deterministic; wall time is the
//! median of three runs and diagnostic only.

#[path = "../tests/b1_problems/mod.rs"]
mod b1_problems;

use std::time::Instant;

use b1_problems::{
    Case, brusselator_problem, config, endpoint_errors, hires_case, robertson_case, schedule,
};
use rodas5p_integrators::{
    LaggedRelaxation, Rodas5pLaggedOptions, Rodas5pLaggedResult, integrate_rodas5p_fast_observed,
    integrate_rodas5p_lagged_relaxed_observed,
};
use serde_json::json;

fn brusselator(cells: usize, id: &'static str) -> Case {
    let (problem, y0) = brusselator_problem(cells).expect("Brusselator problem");
    Case {
        id,
        problem,
        y0,
        span: (0.0, 10.0),
        atol_scale: 1.0,
    }
}

fn median(mut v: [f64; 3]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[1]
}

fn lagged(case: &Case, rtol: f64, relaxation: LaggedRelaxation) -> (Rodas5pLaggedResult, f64) {
    let adaptive = config(case, rtol);
    let output = schedule(case.span, 1);
    let mut times = [0.0; 3];
    let mut last = None;
    for slot in &mut times {
        let start = Instant::now();
        let run = integrate_rodas5p_lagged_relaxed_observed(
            &case.problem,
            case.span,
            &case.y0,
            &adaptive,
            &output,
            Rodas5pLaggedOptions::default(),
            relaxation,
        )
        .expect("lagged run");
        *slot = start.elapsed().as_secs_f64() * 1e3;
        last = Some(run);
    }
    (last.expect("three runs"), median(times))
}

fn main() {
    let cases = [
        hires_case(),
        brusselator(50, "brusselator-1d-50"),
        robertson_case(),
        brusselator(200, "brusselator-1d-200"),
    ];
    for case in &cases {
        let output = schedule(case.span, 1);
        let reference = integrate_rodas5p_fast_observed(
            &case.problem,
            case.span,
            &case.y0,
            &config(case, 1.0e-11),
            &output,
        )
        .expect("reference run");
        assert!(reference.observed.success, "{}: reference failed", case.id);
        let reference_end = reference.observed.y.last().expect("end point").clone();
        for rtol in [1.0e-4, 1.0e-6, 1.0e-8] {
            let adaptive = config(case, rtol);
            let mut times = [0.0; 3];
            let mut fast = None;
            for slot in &mut times {
                let start = Instant::now();
                let run = integrate_rodas5p_fast_observed(
                    &case.problem,
                    case.span,
                    &case.y0,
                    &adaptive,
                    &output,
                )
                .expect("fast run");
                *slot = start.elapsed().as_secs_f64() * 1e3;
                fast = Some(run);
            }
            let fast = fast.expect("three runs");
            let (abs, tol) = endpoint_errors(
                fast.observed.y.last().expect("end point"),
                &reference_end,
                &adaptive,
            );
            let c = &fast.observed.counters;
            println!(
                "{}",
                json!({
                    "case": case.id, "n": case.problem.dimension, "rtol": rtol, "arm": "fast",
                    "driver": fast.driver, "success": fast.observed.success,
                    "accepted": fast.accepted_steps, "rejected": fast.rejected_steps,
                    "attempts": fast.attempts, "jacobian_builds": c.jacobian_builds,
                    "factorizations": c.direct_factorizations, "solve_calls": c.direct_solve_calls,
                    "rhs_calls": c.rhs_calls,
                    "richardson_iterations": 0, "abandoned_iterations": 0,
                    "operator_applications": 0,
                    "error_max_abs": abs, "error_tol_units": tol, "wall_ms_median": median(times),
                })
            );
            for (arm, relaxation) in [
                ("lagged-unit", LaggedRelaxation::Unit),
                ("lagged-cayley", LaggedRelaxation::Cayley),
                (
                    "lagged-transport1",
                    LaggedRelaxation::CayleyTransport { terms: 1 },
                ),
                (
                    "lagged-transport2",
                    LaggedRelaxation::CayleyTransport { terms: 2 },
                ),
            ] {
                let (run, wall) = lagged(case, rtol, relaxation);
                let (abs, tol) = endpoint_errors(
                    run.fast.observed.y.last().expect("end point"),
                    &reference_end,
                    &adaptive,
                );
                let c = &run.fast.observed.counters;
                let w = &run.work;
                println!(
                    "{}",
                    json!({
                        "case": case.id, "n": case.problem.dimension, "rtol": rtol, "arm": arm,
                        "driver": run.fast.driver, "success": run.fast.observed.success,
                        "accepted": run.fast.accepted_steps, "rejected": run.fast.rejected_steps,
                        "attempts": run.fast.attempts, "jacobian_builds": c.jacobian_builds,
                        "factorizations": c.direct_factorizations,
                        "solve_calls": c.direct_solve_calls, "rhs_calls": c.rhs_calls,
                        "richardson_iterations": w.richardson_iterations,
                        "abandoned_iterations": w.abandoned_iterations,
                        "operator_applications": w.operator_applications,
                        "refresh_initial": w.initial_refreshes,
                        "refresh_contraction": w.contraction_refreshes,
                        "refresh_budget": w.budget_refreshes,
                        "stage_exact": w.exact_stage_solves, "stage_lagged": w.lagged_stage_solves,
                        "stage_refreshed": w.refreshed_stage_solves,
                        "error_max_abs": abs, "error_tol_units": tol, "wall_ms_median": wall,
                    })
                );
            }
        }
    }
}
