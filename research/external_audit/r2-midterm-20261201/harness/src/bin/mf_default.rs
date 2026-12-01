//! Audit experiment: the DEFAULT route for a problem that supplies only a Jacobian-vector product (Jacobian::Jvp):
//! Rodas5p::solve, MfStageSolvePolicy::Shipped. args: nt np rtol reps ref.bin [policy: default|shipped|column]
#[path = "../../../../../../crates/vigilode/tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;
use serde_json::json;
use std::time::Instant;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, MfStageSolvePolicy, Options, Rodas5p, VigilODE};
fn cpu_ns() -> u64 {
    std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default().split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0)
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (nt, np): (usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let rtol: f64 = a[3].parse().unwrap();
    let reps: usize = a[4].parse().unwrap();
    let policy = a.get(6).map(String::as_str).unwrap_or("default");
    let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
    let op = Variable::new(&grid, nt, np, 0.0, 1.5);
    let y0 = field(&grid, np);
    let free = op.problem(None);
    let opts = Options { rtol, atol: Atol::Scalar(1e-3 * rtol), h0: 1e-6, max_steps: 1_000_000, ..Options::default() };
    let run = || match policy {
        "default" => Rodas5p::solve(&free, (0.0, 0.2), &y0, &opts),
        "shipped" => VigilODE::solve_matrix_free(&free, (0.0, 0.2), &y0, &opts, MfStageSolvePolicy::Shipped),
        _ => VigilODE::solve_matrix_free(&free, (0.0, 0.2), &y0, &opts, MfStageSolvePolicy::ColumnTested),
    };
    let (mut walls, mut cpus, mut last) = (vec![], vec![], None);
    for _ in 0..reps { let c0 = cpu_ns(); let t = Instant::now(); let s = run(); walls.push(t.elapsed().as_secs_f64()); cpus.push((cpu_ns() - c0) as f64 * 1e-9); last = Some(s); }
    match last.unwrap() {
        Ok(s) => {
            let c = &s.stats.counters; let end = s.final_state().unwrap_or(&[]).to_vec();
            let reference: Vec<f64> = std::fs::read(&a[5]).map(|b| b.chunks(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect()).unwrap_or_default();
            let e = end.iter().zip(&reference).map(|(x, r)| (x - r).abs() / (0.001 + r.abs())).fold(0.0, f64::max);
            println!("{}", json!({"nt": nt, "np": np, "rtol": rtol, "policy": policy, "success": s.is_success(), "accepted": s.stats.accepted_steps, "rejected": s.stats.rejected_steps, "lin_fail": c.linear_solve_failures, "lin_iter": c.linear_iterations, "jvp": c.jvp_calls, "route": s.stats.route.driver_id, "E": if reference.len() == end.len() { Some(e) } else { None }, "cpu_s": cpus, "wall_s": walls, "status": s.status}));
        }
        Err(e) => println!("{}", json!({"nt": nt, "rtol": rtol, "policy": policy, "error": e.to_string(), "cpu_s": cpus, "wall_s": walls})),
    }
}
