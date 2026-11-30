//! The sparse direct route end to end on patterns of several families, on a
//! stated numeric path of the sparse LU (plan VIGILODE-UC-20261201, node UC-P1,
//! owner decision OD-7).
//!
//! One process runs one arm, so that a counter of the host can be attached to
//! it: `VigilODE::solve_method` with `StagePolicy::SparseDirect(path)`,
//! `repeats` times on the same problem. One JSON line per run (the counts are
//! the same in every run; wall time is diagnostic). Every family is a box grid
//! (`grid2`, `grid3`: the problem of node UC-C5) or one of
//! `rodas5p-core/examples/uc_sparse_families`.
//!
//! Usage: `uc_sparse_path_families <family> <size> <rtol> <path> [repeats]`
//! with path `default`, `simplicial`, `supernodal` or `none` (the JVP is compared
//! with a difference of the right-hand side and nothing is solved: the overhead
//! of the process).

#[path = "../../rodas5p-core/examples/uc_sparse_families/mod.rs"]
mod uc_sparse_families;

#[path = "../../rodas5p-integrators/tests/uc_grid_problems/mod.rs"]
mod uc_grid_problems;

use std::sync::Arc;
use std::time::Instant;

use serde_json::json;
use uc_grid_problems::GridOperator;
use uc_sparse_families::Family;
use vigilode::coloring::SparsityPattern;
use vigilode::{
    Atol, CallbackError, Jacobian, MethodChoice, MethodParams, MethodResult, Options, Problem,
    SparseLuPath, StagePolicy, VigilODE,
};

struct Case {
    problem: Problem,
    y0: Vec<f64>,
    span: (f64, f64),
    h0: f64,
    atol_scale: f64,
}

fn grid(dim: usize, points: usize) -> Case {
    let grid = GridOperator::new(dim, points, 0.3, 4.0);
    let pattern = SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a pattern");
    let (rhs, jvp) = (Arc::clone(&grid), Arc::clone(&grid));
    let problem = Problem::new(grid.n, move |_t, u, du| {
        rhs.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_t, u, v, out| {
        jvp.jvp(u, v, out);
        Ok(())
    }))
    .autonomous();
    Case {
        problem,
        y0: grid.initial_state(),
        span: (0.0, 0.5),
        h0: 1.0e-6,
        atol_scale: 1.0e-3,
    }
}

fn family(name: &str, size: usize) -> Case {
    let family = Arc::new(Family::new(name, size).expect("a family and a size"));
    let pattern = SparsityPattern::from_rows(family.n, &family.rows).expect("a pattern");
    let (rhs, jvp) = (Arc::clone(&family), Arc::clone(&family));
    let problem = Problem::new(family.n, move |_t, u, du| {
        rhs.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_t, u, v, out| {
        jvp.jvp(u, v, out);
        Ok(())
    }))
    .autonomous();
    Case {
        problem,
        y0: family.y0.clone(),
        span: family.span,
        h0: family.h0,
        atol_scale: family.atol_scale,
    }
}

/// Largest difference between the JVP and a central difference of the right-hand
/// side in one generic direction, over the largest product entry.
fn jvp_defect(case: &Case) -> f64 {
    let n = case.y0.len();
    let Jacobian::SparseJvp { jvp, .. } = case.problem.jacobian_provider() else {
        panic!("a sparse JVP")
    };
    let v: Vec<f64> = (0..n).map(|i| (1.0 + i as f64).sin()).collect();
    let mut product = vec![0.0; n];
    jvp(0.0, &case.y0, &v, &mut product).expect("a product");
    let shifted = |eps: f64| {
        let y: Vec<f64> = case.y0.iter().zip(&v).map(|(y, d)| y + eps * d).collect();
        let mut out = vec![0.0; n];
        case.problem.rhs_fn()(0.0, &y, &mut out).expect("a right-hand side");
        out
    };
    let eps = 1.0e-5;
    let (plus, minus) = (shifted(eps), shifted(-eps));
    let scale = product.iter().fold(0.0_f64, |m, p| m.max(p.abs()));
    (0..n)
        .map(|i| (product[i] - (plus[i] - minus[i]) / (2.0 * eps)).abs() / scale)
        .fold(0.0, f64::max)
}

fn main() {
    let usage = "usage: uc_sparse_path_families <family> <size> <rtol> <path> [repeats]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(args.len() >= 4, "{usage}");
    let size: usize = args[1].parse().expect(usage);
    let rtol: f64 = args[2].parse().expect(usage);
    let repeats: usize = args.get(4).map_or(1, |s| s.parse().expect(usage));
    let path = match args[3].as_str() {
        "default" => Some(SparseLuPath::LibraryDefault),
        "simplicial" => Some(SparseLuPath::Simplicial),
        "supernodal" => Some(SparseLuPath::Supernodal),
        "none" => None,
        _ => panic!("{usage}"),
    };
    let case = match args[0].as_str() {
        "grid2" => grid(2, size),
        "grid3" => grid(3, size),
        name => family(name, size),
    };
    let options = Options {
        rtol,
        atol: Atol::Scalar(case.atol_scale * rtol),
        h0: case.h0,
        ..Options::default()
    };
    let Some(path) = path else {
        println!(
            "{}",
            json!({"family": args[0], "jvp_defect": jvp_defect(&case)})
        );
        return;
    };
    let params = MethodParams {
        stages: StagePolicy::SparseDirect(path),
        ..MethodParams::default()
    };
    for repeat in 0..repeats {
        let start = Instant::now();
        let solution = VigilODE::solve_method(
            &case.problem,
            case.span,
            &case.y0,
            &options,
            MethodChoice::Explicit("rodas5p"),
            &params,
        )
        .expect("a run");
        let wall_ms = start.elapsed().as_secs_f64() * 1e3;
        let MethodResult::Rodas5p(run) = solution.into_result() else {
            panic!("a RODAS5P record")
        };
        let c = &run.stats.counters;
        let end = run.final_state().expect("an end state");
        println!(
            "{}",
            json!({
                "family": args[0], "size": size, "n": case.y0.len(), "rtol": rtol,
                "arm": args[3], "repeat": repeat, "success": run.is_success(),
                "accepted": run.stats.accepted_steps, "rejected": run.stats.rejected_steps,
                "rhs_calls": c.rhs_calls, "jvp_calls": c.jvp_calls,
                "jacobian_builds": c.jacobian_builds, "factorizations": c.direct_factorizations,
                "direct_solves": c.direct_solve_calls,
                "record": serde_json::to_value(&run.stats.driver_work).expect("a record"),
                "end_sum": end.iter().sum::<f64>(),
                "end_max_abs": end.iter().fold(0.0_f64, |m, v| m.max(v.abs())),
                "wall_ms": wall_ms,
            })
        );
    }
}
