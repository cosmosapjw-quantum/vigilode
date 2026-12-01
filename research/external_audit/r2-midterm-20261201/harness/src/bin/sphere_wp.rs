//! E4: public-API work/precision of the UC-S1 sphere problem. args: nt np arm rtol reps dump(or -)
#[path = "../../../../../../crates/vigilode/tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;
use r2_audit_harness::*;
use serde_json::json;
use std::time::Instant;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, MfStageSolvePolicy, Options, Rodas5p, Solution, SparseLuPath, VigilODE};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (nt, np): (usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let arm = a[3].as_str();
    let rtol: f64 = a[4].parse().unwrap();
    let reps: usize = a[5].parse().unwrap();
    let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
    let op = Variable::new(&grid, nt, np, 0.0, 1.5);
    let y0 = field(&grid, np);
    let sparse = op.problem(Some(grid.sparsity_pattern().unwrap()));
    let free = op.problem(None);
    let rate = 1.5 * (1.0 - 2.0 * y0.iter().sum::<f64>() / y0.len() as f64);
    let pre = grid.separable_stages(rate).unwrap().as_preconditioner();
    let opts = Options { rtol, atol: Atol::Scalar(1e-3 * rtol), h0: 1e-6, max_steps: 1_000_000, ..Options::default() };
    let run = || -> Result<Solution, vigilode::SolveError> {
        match arm {
            "sparse" => VigilODE::solve_sparse(&sparse, SPAN, &y0, &opts, SparseLuPath::FlopThreshold),
            "banded" => Rodas5p::solve(&sparse, SPAN, &y0, &opts),
            "mf" => VigilODE::solve_matrix_free(&free, SPAN, &y0, &opts, MfStageSolvePolicy::ColumnTested),
            "p2sep" => VigilODE::solve_matrix_free_preconditioned(&free, SPAN, &y0, &opts, MfStageSolvePolicy::ColumnTestedDoubling, &pre),
            _ => panic!("arm"),
        }
    };
    let mut walls = vec![]; let mut cpus = vec![]; let mut last = None;
    for _ in 0..reps {
        let c0 = cpu_ns(); let t = Instant::now(); let s = run(); walls.push(t.elapsed().as_secs_f64()); cpus.push((cpu_ns() - c0) as f64 * 1e-9); last = Some(s);
    }
    match last.unwrap() {
        Ok(s) => {
            let c = &s.stats.counters; let end = s.final_state().unwrap_or(&[]).to_vec();
            if a.len() > 6 && a[6] != "-" { let b: Vec<u8> = end.iter().flat_map(|x| x.to_le_bytes()).collect(); std::fs::write(&a[6], b).unwrap(); }
            println!("{}", json!({"arm": arm, "nt": nt, "np": np, "rtol": rtol, "success": s.is_success(), "accepted": s.stats.accepted_steps, "rejected": s.stats.rejected_steps,
                "rhs": c.rhs_calls, "jvp": c.jvp_calls, "factor": c.direct_factorizations, "solves": c.direct_solve_calls, "lin_iter": c.linear_iterations, "lin_fail": c.linear_solve_failures,
                "jac_builds": c.jacobian_builds, "route": s.stats.route.driver_id, "wall_s": walls, "cpu_s": cpus, "t_end": s.t.last(), "n": end.len()}));
        }
        Err(e) => println!("{}", json!({"arm": arm, "nt": nt, "np": np, "rtol": rtol, "error": e.to_string(), "wall_s": walls, "cpu_s": cpus})),
    }
}
