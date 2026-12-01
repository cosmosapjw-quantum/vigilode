//! Audit experiment: the RC2 source (package of 2026-11-29) on the UC-S1 sphere problem with the sparsity pattern DECLARED,
//! i.e. the route RC2 itself chooses for a declared narrow sparse JVP (colored, banded LU). The R2-N06 RC2 arm used the JVP-only problem instead.
//! args: nt np rtol reps ref.bin
#[path = "../../uc_sphere_problems_mod.rs"]
mod uc_sphere_problems;
use std::time::Instant;
use uc_sphere_problems::{Variable, field};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, Options, Rodas5p};
fn cpu_ns() -> u64 {
    std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default().split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0)
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (nt, np): (usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let rtol: f64 = a[3].parse().unwrap();
    let reps: usize = a[4].parse().unwrap();
    let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
    let op = Variable::new(&grid, nt, np, 0.0, 1.5);
    let y0 = field(&grid, np);
    let n = nt * np;
    let rows: Vec<Vec<usize>> = (0..n).map(|i| {
        let (r, x) = (i / np, i % np);
        let mut c = vec![i, r * np + (x + 1) % np, r * np + (x + np - 1) % np];
        if r > 0 { c.push(i - np); }
        if r + 1 < nt { c.push(i + np); }
        c.sort(); c.dedup(); c
    }).collect();
    let pat = SparsityPattern::from_rows(n, &rows).unwrap();
    let problem = op.problem(Some(pat));
    let opts = Options { rtol, atol: Atol::Scalar(1e-3 * rtol), h0: 1e-6, max_steps: 1_000_000, ..Options::default() };
    let (mut walls, mut cpus, mut last) = (vec![], vec![], None);
    for _ in 0..reps { let c0 = cpu_ns(); let t = Instant::now(); let s = Rodas5p::solve(&problem, (0.0, 0.2), &y0, &opts); walls.push(t.elapsed().as_secs_f64()); cpus.push((cpu_ns() - c0) as f64 * 1e-9); last = Some(s); }
    let s = last.unwrap().unwrap();
    let end = s.final_state().unwrap().to_vec();
    let reference: Vec<f64> = std::fs::read(&a[5]).unwrap().chunks(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
    let e = end.iter().zip(&reference).map(|(x, r)| (x - r).abs() / (0.001 + r.abs())).fold(0.0, f64::max);
    println!("{{\"nt\":{nt},\"np\":{np},\"rtol\":{rtol:e},\"success\":{},\"accepted\":{},\"rejected\":{},\"route\":\"{}\",\"E\":{e:e},\"cpu_s\":{cpus:?},\"wall_s\":{walls:?},\"n\":{n}}}", s.is_success(), s.stats.accepted_steps, s.stats.rejected_steps, s.stats.route.driver_id);
}
