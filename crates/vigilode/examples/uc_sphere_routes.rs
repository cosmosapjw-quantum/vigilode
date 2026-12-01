//! Stage linear algebra on a sphere with a diffusivity that varies over the cells (plan
//! VIGILODE-UC-20261201, node UC-S1): the sparse direct client, the shipped matrix-free
//! route, the policy P2 and P2 with the constant-coefficient separable operator as a right
//! preconditioner. One JSON line per (rtol, arm); wall times (every run) are diagnostic,
//! counts are asserted to repeat. Reference: the sparse arm at rtol 1e-10.
//! Usage: `uc_sphere_routes <nt> <np> <runs>`.

#[path = "../tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;

use std::time::Instant;

use serde_json::json;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, MfStageSolvePolicy, Options, Rodas5p, Solution, SparseLuPath, VigilODE};

const SPAN: (f64, f64) = (0.0, 0.2);
const P2: MfStageSolvePolicy = MfStageSolvePolicy::ColumnTestedDoubling;
const ARMS: [&str; 4] = ["sparse", "matrix-free", "p2", "p2-separable"];

fn main() {
    let usage = "usage: uc_sphere_routes <nt> <np> <runs>";
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .map(|s| s.parse().expect(usage))
        .collect();
    let [nt, np, runs] = args[..] else {
        panic!("{usage}")
    };
    let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).expect("a sphere");
    let rho = 1.5;
    let operator = Variable::new(&grid, nt, np, 0.0, rho);
    let y0 = field(&grid, np);
    let sparse = operator.problem(Some(grid.sparsity_pattern().expect("a pattern")));
    let free = operator.problem(None);
    let rate = rho * (1.0 - 2.0 * y0.iter().sum::<f64>() / y0.len() as f64);
    let preconditioner = grid
        .separable_stages(rate)
        .expect("stages")
        .as_preconditioner();
    let options = |rtol: f64| Options {
        rtol,
        atol: Atol::Scalar(1.0e-3 * rtol),
        h0: 1.0e-6,
        ..Options::default()
    };
    let run = |arm: &str, rtol: f64| -> (Solution, f64) {
        let opts = options(rtol);
        let start = Instant::now();
        let solution = match arm {
            "sparse" => VigilODE::solve_sparse(&sparse, SPAN, &y0, &opts, SparseLuPath::default()),
            "matrix-free" => Rodas5p::solve(&free, SPAN, &y0, &opts),
            "p2" => VigilODE::solve_matrix_free(&free, SPAN, &y0, &opts, P2),
            _ => VigilODE::solve_matrix_free_preconditioned(
                &free,
                SPAN,
                &y0,
                &opts,
                P2,
                &preconditioner,
            ),
        };
        let wall = start.elapsed().as_secs_f64() * 1e3;
        (solution.expect("a run"), wall)
    };
    let reference = run("sparse", 1.0e-10).0;
    let reference = reference.final_state().expect("an end point").to_vec();
    for rtol in [1.0e-4, 1.0e-6] {
        let mut walls = vec![Vec::new(); ARMS.len()];
        let mut last = Vec::new();
        for repeat in 0..runs {
            for (slot, arm) in ARMS.iter().enumerate() {
                let (solution, wall) = run(arm, rtol);
                walls[slot].push(wall);
                if repeat == 0 {
                    last.push(solution);
                } else {
                    assert_eq!(last[slot].stats.counters, solution.stats.counters, "{arm}");
                }
            }
        }
        for (slot, arm) in ARMS.iter().enumerate() {
            let (solution, c) = (&last[slot], &last[slot].stats.counters);
            let error = solution.final_state().map(|y| {
                y.iter()
                    .zip(&reference)
                    .map(|(a, r)| (a - r).abs() / (1.0e-3 * rtol + rtol * r.abs()))
                    .fold(0.0_f64, f64::max)
            });
            println!(
                "{}",
                json!({
                    "arm": arm, "nt": nt, "np": np, "n": y0.len(), "rtol": rtol,
                    "success": solution.is_success(),
                    "accepted": solution.stats.accepted_steps,
                    "rejected": solution.stats.rejected_steps,
                    "linear_failures": c.linear_solve_failures,
                    "rhs_calls": c.rhs_calls, "jvp_calls": c.jvp_calls,
                    "factorizations": c.direct_factorizations,
                    "direct_solves": c.direct_solve_calls,
                    "linear_iterations": c.linear_iterations,
                    "preconditioner_apps": c.preconditioner_apps,
                    "error_tol_units": error, "wall_ms": walls[slot],
                })
            );
        }
    }
}
