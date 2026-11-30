//! Right preconditioners of the matrix-free RODAS5P stage solves on the UC-C5
//! grid problem (plan VIGILODE-UC-20261201, node UC-P2; preregistration in
//! `research/unified_combination_referee_20261201/PREREGISTRATION.md`).
//!
//! Arms: the sparse direct client on the supernodal path, the shipped
//! matrix-free policy, the policy P2 without a preconditioner, P2 with the
//! Dirichlet sine preconditioner (primary) and P2 with the periodic separable
//! preconditioner (secondary, descriptive). Declared mean coefficient: `D`
//! times the arithmetic mean of `a` over the cells; declared rate:
//! `rho (1 - 2 mean(y0))`.
//!
//! One JSON line per (rtol, arm) with the median wall time of `runs` runs,
//! all arms interleaved. Reference: the sparse client at rtol 1e-10.
//! Usage: `uc_mf_preconditioner <2|3> <points per axis> <runs> [rtol ...]`.
//! With the environment variable `UC_ONLY_ARM` set to an arm's name, only that
//! arm runs (added after the gate runs, for profiles).

#[path = "../../rodas5p-integrators/tests/uc_grid_problems/mod.rs"]
mod uc_grid_problems;

use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use uc_grid_problems::GridOperator;
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::{DiffusionGrid, SeparablePreconditioner};
use vigilode::{
    Atol, CallbackError, DriverWork, Jacobian, MfStageSolvePolicy, Options, Problem, Rodas5p,
    Solution, SparseLuPath, VigilODE,
};

const SPAN: (f64, f64) = (0.0, 0.5);
const ATOL_SCALE: f64 = 1.0e-3;
const P2: MfStageSolvePolicy = MfStageSolvePolicy::ColumnTestedDoubling;

fn options(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(ATOL_SCALE * rtol),
        h0: 1.0e-6,
        ..Options::default()
    }
}

fn base(grid: &Arc<GridOperator>) -> Problem {
    let rhs = Arc::clone(grid);
    Problem::new(grid.n, move |_t, u, du| {
        rhs.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .autonomous()
}

fn jvp_problem(grid: &Arc<GridOperator>) -> Problem {
    let g = Arc::clone(grid);
    base(grid).jacobian(Jacobian::jvp(move |_t, u, v, out| {
        g.jvp(u, v, out);
        Ok(())
    }))
}

fn sparse_problem(grid: &Arc<GridOperator>) -> Problem {
    let g = Arc::clone(grid);
    let pattern = SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a pattern");
    base(grid).jacobian(Jacobian::sparse_jvp(pattern, move |_t, u, v, out| {
        g.jvp(u, v, out);
        Ok(())
    }))
}

/// The declared Dirichlet and periodic preconditioners.
fn preconditioners(grid: &GridOperator) -> (SeparablePreconditioner, SeparablePreconditioner) {
    let h = 1.0 / (grid.points as f64 + 1.0);
    let kappa = grid.diffusion * grid.mean_coefficient;
    let y0 = grid.initial_state();
    let rate = grid.rho * (1.0 - 2.0 * y0.iter().sum::<f64>() / grid.n as f64);
    let length = grid.points as f64 * h;
    let (dirichlet, periodic) = if grid.dim == 2 {
        (
            SeparablePreconditioner::dirichlet_box([grid.points; 2], [h; 2], [kappa; 2], rate),
            DiffusionGrid::periodic_box([grid.points; 2], [length; 2], [kappa; 2]),
        )
    } else {
        (
            SeparablePreconditioner::dirichlet_box([grid.points; 3], [h; 3], [kappa; 3], rate),
            DiffusionGrid::periodic_box([grid.points; 3], [length; 3], [kappa; 3]),
        )
    };
    let periodic = periodic
        .and_then(|g| g.separable_stages(rate))
        .expect("a periodic declaration");
    (
        dirichlet.expect("a Dirichlet declaration"),
        periodic.as_preconditioner(),
    )
}

fn record(solution: &Solution) -> Value {
    let c = &solution.stats.counters;
    let accepted = solution.stats.accepted_steps;
    let mut row = json!({
        "success": solution.is_success(), "accepted": accepted,
        "rejected": solution.stats.rejected_steps, "attempts": solution.stats.attempts,
        "linear_solve_failures": c.linear_solve_failures,
        "rhs_calls": c.rhs_calls, "jvp_calls": c.jvp_calls,
        "factorizations": c.direct_factorizations, "direct_solves": c.direct_solve_calls,
        "linear_iterations": c.linear_iterations, "preconditioner_apps": c.preconditioner_apps,
        "driver": solution.stats.route.driver_id,
        "jvp_per_accepted": c.jvp_calls as f64 / accepted.max(1) as f64,
        "iterations_per_attempted_stage":
            c.linear_iterations as f64 / (8 * solution.stats.attempts).max(1) as f64,
    });
    if let DriverWork::PreconditionedMatrixFree {
        preparations,
        applications,
        stage_solves,
        columns,
        longest_cycle,
        ..
    } = solution.stats.driver_work
    {
        row["preparations"] = json!(preparations);
        row["applications"] = json!(applications);
        row["stage_solves"] = json!(stage_solves);
        row["columns_per_stage_solve"] = json!(columns as f64 / stage_solves.max(1) as f64);
        row["longest_cycle"] = json!(longest_cycle);
    }
    row
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: uc_mf_preconditioner <2|3> <points per axis> <runs> [rtol ...]";
    let dim: usize = args.first().and_then(|s| s.parse().ok()).expect(usage);
    let points: usize = args.get(1).and_then(|s| s.parse().ok()).expect(usage);
    let runs: usize = args.get(2).and_then(|s| s.parse().ok()).expect(usage);
    let rtols: Vec<f64> = if args.len() > 3 {
        args[3..].iter().map(|s| s.parse().expect(usage)).collect()
    } else {
        vec![1.0e-4, 1.0e-6]
    };
    let grid = GridOperator::new(dim, points, 0.3, 4.0);
    let y0 = grid.initial_state();
    let (jvp, sparse) = (jvp_problem(&grid), sparse_problem(&grid));
    let (dirichlet, periodic) = preconditioners(&grid);
    let supernodal = SparseLuPath::Supernodal;
    let reference = VigilODE::solve_sparse(&sparse, SPAN, &y0, &options(1.0e-10), supernodal)
        .expect("a reference run");
    let reference = reference.final_state().expect("end point").to_vec();

    for rtol in rtols {
        let opts = options(rtol);
        let arms = [
            "sparse-direct-supernodal",
            "matrix-free",
            "matrix-free-p2",
            "matrix-free-p2-dirichlet",
            "matrix-free-p2-periodic",
        ];
        let run = |arm: &str| match arm {
            "sparse-direct-supernodal" => {
                VigilODE::solve_sparse(&sparse, SPAN, &y0, &opts, supernodal)
            }
            "matrix-free" => Rodas5p::solve(&jvp, SPAN, &y0, &opts),
            "matrix-free-p2" => VigilODE::solve_matrix_free(&jvp, SPAN, &y0, &opts, P2),
            "matrix-free-p2-dirichlet" => {
                VigilODE::solve_matrix_free_preconditioned(&jvp, SPAN, &y0, &opts, P2, &dirichlet)
            }
            _ => VigilODE::solve_matrix_free_preconditioned(&jvp, SPAN, &y0, &opts, P2, &periodic),
        };
        let only = std::env::var("UC_ONLY_ARM").ok();
        let mut walls = vec![Vec::new(); arms.len()];
        let mut rows: Vec<Option<Value>> = vec![None; arms.len()];
        for _ in 0..runs {
            for (slot, arm) in arms.iter().enumerate() {
                if only.as_deref().is_some_and(|name| name != *arm) {
                    continue;
                }
                let start = Instant::now();
                let outcome = run(arm);
                walls[slot].push(start.elapsed().as_secs_f64() * 1e3);
                let row = match outcome {
                    Err(error) => json!({"error": error.to_string()}),
                    Ok(solution) => {
                        let mut row = record(&solution);
                        row["error_tol_units"] = json!(solution.final_state().map(|y| {
                            y.iter()
                                .zip(&reference)
                                .map(|(a, r)| (a - r).abs() / (ATOL_SCALE * rtol + rtol * r.abs()))
                                .fold(0.0_f64, f64::max)
                        }));
                        row
                    }
                };
                if let Some(first) = &rows[slot] {
                    assert_eq!(first, &row, "{arm}: the counts are not deterministic");
                }
                rows[slot] = Some(row);
            }
        }
        for ((arm, row), wall) in arms.iter().zip(rows).zip(&mut walls) {
            let Some(mut row) = row else { continue };
            wall.sort_by(f64::total_cmp);
            row["arm"] = json!(arm);
            row["dimension"] = json!(dim);
            row["points_per_axis"] = json!(points);
            row["n"] = json!(grid.n);
            row["rtol"] = json!(rtol);
            row["wall_ms_median"] = json!(wall[wall.len() / 2]);
            row["wall_ms_min"] = json!(wall[0]);
            row["wall_ms_max"] = json!(wall[wall.len() - 1]);
            row["runs"] = json!(wall.len());
            println!("{row}");
        }
    }
}
