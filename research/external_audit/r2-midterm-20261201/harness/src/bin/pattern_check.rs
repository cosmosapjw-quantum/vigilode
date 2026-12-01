//! E9 (added): completeness of the grid pattern provider, six-colour plan, coloured-plan errors, and the claim
//! "a poor preconditioner declaration costs iterations and no accuracy". One JSON line per case.
#[path = "../../../../../../crates/vigilode/tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;
use serde_json::json;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::{DiffusionGrid, SpatialRows};
use vigilode::{Atol, Jacobian, MfStageSolvePolicy, Options, Problem, SolveError, SparseLuPath, VigilODE};
fn opts(rtol: f64) -> Options {
    Options { rtol, atol: Atol::Scalar(1e-3 * rtol), h0: 1e-6, max_steps: 200_000, ..Options::default() }
}
fn kind(e: &SolveError) -> String { format!("{e:?}").chars().take_while(|c| c.is_alphanumeric()).collect() }
fn pattern_case(name: &str, grid: &DiffusionGrid, p: &Problem, y: &[f64]) {
    let n = y.len();
    let pat = grid.sparsity_pattern().unwrap();
    let Jacobian::Jvp(jvp) = p.jacobian_provider() else { panic!("jvp") };
    let (mut v, mut out) = (vec![0.0; n], vec![0.0; n]);
    let mut nonzero = vec![std::collections::BTreeSet::new(); n];
    for j in 0..n {
        v[j] = 1.0;
        out.fill(0.0);
        jvp(0.0, y, &v, &mut out).unwrap();
        v[j] = 0.0;
        for i in 0..n { if out[i] != 0.0 { nonzero[i].insert(j); } }
    }
    let missing: usize = (0..n).map(|i| nonzero[i].iter().filter(|j| !pat.row(i).contains(j)).count()).sum();
    let declared: usize = (0..n).map(|i| pat.row(i).len()).sum();
    let extra: usize = (0..n).map(|i| pat.row(i).iter().filter(|j| !nonzero[i].contains(j)).count()).sum();
    println!("{}", json!({"case": "pattern", "name": name, "n": n, "jacobian_nonzeros_not_declared": missing, "declared": declared, "declared_but_zero": extra}));
}
fn main() {
    for (nt, np) in [(4, 4), (5, 7), (6, 8), (12, 24)] {
        let g = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
        let y = field(&g, np);
        for wind in [0.0, 30.0, -30.0] { pattern_case(&format!("sphere {nt}x{np} variable coefficients wind {wind}"), &g, &Variable::new(&g, nt, np, wind, 1.5).problem(None), &y); }
    }
    for cells in [[2usize, 2], [5, 6]] { let g = DiffusionGrid::periodic_box(cells, [1.0, 1.3], [0.7, 1.1]).unwrap(); let y = vec![0.3; cells[0] * cells[1]]; pattern_case(&format!("periodic box {cells:?}"), &g, &g.problem(SpatialRows::Serial), &y); }
    { let g = DiffusionGrid::periodic_box([3usize, 4, 5], [1.0, 1.3, 0.9], [0.7, 1.1, 0.4]).unwrap(); pattern_case("periodic box [3, 4, 5]", &g, &g.problem(SpatialRows::Serial), &vec![0.3; 60]); }
    // six-colour plan: no two columns of one colour share a row
    for (nt, np) in [(4, 4), (6, 8), (12, 24), (7, 10), (64, 128), (96, 192)] {
        let g = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
        let (pat, c) = (g.sparsity_pattern().unwrap(), g.sphere_sparse_coloring().unwrap());
        let ok = (0..g.dimension()).all(|i| { let r = pat.row(i); let mut s = std::collections::BTreeSet::new(); r.iter().all(|&j| s.insert(c[j])) });
        println!("{}", json!({"case": "six_colour", "grid": [nt, np], "valid": ok, "colours": c.iter().max().unwrap() + 1, "greedy_colours": vigilode::coloring::column_coloring(&pat).1, "max_row": (0..g.dimension()).map(|i| pat.row(i).len()).max()}));
    }
    println!("{}", json!({"case": "six_colour_odd_width", "none": DiffusionGrid::sphere(6, 7, 1.0, 1.0).unwrap().sphere_sparse_coloring().is_none()}));
    // invalid coloured plans
    let (nt, np) = (6, 8);
    let g = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
    let y = field(&g, np);
    let sparse = Variable::new(&g, nt, np, 0.0, 1.5).problem(Some(g.sparsity_pattern().unwrap()));
    let good = g.sphere_sparse_coloring().unwrap();
    for (name, plan) in [("all one colour", vec![0usize; nt * np]), ("wrong length", good[..nt * np - 1].to_vec()), ("empty", vec![]), ("skipped colour index", good.iter().map(|c| c * 2).collect()), ("valid", good.clone())] {
        let r = VigilODE::solve_sparse_coloured(&sparse, (0.0, 0.05), &y, &opts(1e-6), SparseLuPath::FlopThreshold, &plan);
        println!("{}", json!({"case": "coloured_plan", "plan": name, "outcome": match &r { Ok(s) => format!("ok success={}", s.is_success()), Err(e) => format!("error {} : {e}", kind(e)) }}));
    }
    // preconditioner declarations
    let (nt, np) = (16, 32);
    let g = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
    let y = field(&g, np);
    let op = Variable::new(&g, nt, np, 0.0, 1.5);
    let (sparse, free) = (op.problem(Some(g.sparsity_pattern().unwrap())), op.problem(None));
    let span = (0.0, 0.2);
    let refsol = VigilODE::solve_sparse(&sparse, span, &y, &opts(1e-11), SparseLuPath::FlopThreshold).unwrap();
    let r = refsol.final_state().unwrap().to_vec();
    let rate = 1.5 * (1.0 - 2.0 * y.iter().sum::<f64>() / y.len() as f64);
    for rtol in [1e-4, 1e-6] {
        for (name, d, lr) in [("declared mean coefficient 1", 1.0, rate), ("diffusivity x100", 100.0, rate), ("diffusivity x0.01", 0.01, rate), ("linear rate +200", 1.0, 200.0), ("linear rate -200", 1.0, -200.0), ("diffusivity 0", 0.0, rate)] {
            let out = DiffusionGrid::sphere(nt, np, 1.0, d).and_then(|gd| gd.separable_stages(lr)).map(|s| s.as_preconditioner())
                .and_then(|pre| VigilODE::solve_matrix_free_preconditioned(&free, span, &y, &opts(rtol), MfStageSolvePolicy::ColumnTestedDoubling, &pre));
            println!("{}", match out {
                Ok(s) => json!({"case": "preconditioner", "rtol": rtol, "declaration": name, "success": s.is_success(), "accepted": s.stats.accepted_steps, "rejected": s.stats.rejected_steps, "jvp": s.stats.counters.jvp_calls, "lin_iter": s.stats.counters.linear_iterations, "lin_fail": s.stats.counters.linear_solve_failures,
                    "error_in_tolerance_units": s.final_state().map(|q| q.iter().zip(&r).map(|(a, b)| (a - b).abs() / (1e-3 * rtol + rtol * b.abs())).fold(0.0, f64::max))}),
                Err(e) => json!({"case": "preconditioner", "rtol": rtol, "declaration": name, "error": format!("{} : {e}", kind(&e))}),
            });
        }
        let s = VigilODE::solve_sparse(&sparse, span, &y, &opts(rtol), SparseLuPath::FlopThreshold).unwrap();
        println!("{}", json!({"case": "preconditioner", "rtol": rtol, "declaration": "(sparse direct, for comparison)", "accepted": s.stats.accepted_steps, "jvp": s.stats.counters.jvp_calls, "error_in_tolerance_units": s.final_state().map(|q| q.iter().zip(&r).map(|(a, b)| (a - b).abs() / (1e-3 * rtol + rtol * b.abs())).fold(0.0, f64::max))}));
        let s = VigilODE::solve_matrix_free(&free, span, &y, &opts(rtol), MfStageSolvePolicy::ColumnTested).unwrap();
        println!("{}", json!({"case": "preconditioner", "rtol": rtol, "declaration": "(no preconditioner)", "accepted": s.stats.accepted_steps, "rejected": s.stats.rejected_steps, "jvp": s.stats.counters.jvp_calls, "lin_fail": s.stats.counters.linear_solve_failures, "error_in_tolerance_units": s.final_state().map(|q| q.iter().zip(&r).map(|(a, b)| (a - b).abs() / (1e-3 * rtol + rtol * b.abs())).fold(0.0, f64::max))}));
    }
    // wrong dimension and NaN coefficient
    let wrong = DiffusionGrid::sphere(8, 16, 1.0, 1.0).unwrap().separable_stages(rate).unwrap().as_preconditioner();
    let e = VigilODE::solve_matrix_free_preconditioned(&free, span, &y, &opts(1e-4), MfStageSolvePolicy::ColumnTestedDoubling, &wrong);
    println!("{}", json!({"case": "preconditioner_wrong_dimension", "outcome": match e { Ok(s) => format!("ok success={}", s.is_success()), Err(e) => format!("error {} : {e}", kind(&e)) }}));
    println!("{}", json!({"case": "separable_stages_nan_rate", "outcome": match g.separable_stages(f64::NAN) { Ok(_) => "ok".to_string(), Err(e) => format!("error {} : {e}", kind(&e)) }}));
    println!("{}", json!({"case": "sphere_nan_diffusivity", "outcome": match DiffusionGrid::sphere(4, 4, 1.0, f64::NAN) { Ok(_) => "ok".to_string(), Err(e) => format!("error {} : {e}", kind(&e)) }}));
}
