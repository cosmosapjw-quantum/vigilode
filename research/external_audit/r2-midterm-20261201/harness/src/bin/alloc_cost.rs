//! E5: cost of heap allocation in the sparse direct route. args: nt np rtol mode(system|arena) reps kind(full|factor)
//! system/arena alternate inside one process is not possible with one flag change per run, so the driver runs separate processes pinned to one core.
#[path = "../../../../../../crates/vigilode/tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;
use r2_audit_harness::*;
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, Jacobian, Options, SparseLuPath, VigilODE};
#[global_allocator]
static GLOBAL: Audit = Audit;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (nt, np): (usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let rtol: f64 = a[3].parse().unwrap(); let mode = a[4].as_str(); let reps: usize = a[5].parse().unwrap(); let kind = a[6].as_str();
    let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
    let op = Variable::new(&grid, nt, np, 0.0, 1.5); let y0 = field(&grid, np); let n = y0.len();
    let sparse = op.problem(Some(grid.sparsity_pattern().unwrap()));
    let opts = Options { rtol, atol: Atol::Scalar(1e-3 * rtol), h0: 1e-6, max_steps: 1_000_000, ..Options::default() };
    arena_init();
    let mut walls = vec![]; let mut cpus = vec![]; let mut counts = None;
    if kind == "full" {
        // initialise every static/once-cell with the system allocator before any arena region (an arena reset must never reuse their memory)
        { let s = VigilODE::solve_sparse(&sparse, SPAN, &y0, &opts, SparseLuPath::FlopThreshold).unwrap(); std::hint::black_box(s.final_state().map(|x| x[0])); }
        // warm up once so page faults and lazily grown buffers are excluded from the first measured run
        for r in 0..reps + 1 {
            if mode == "arena" { arena_reset(); ARENA.store(true, std::sync::atomic::Ordering::Relaxed); }
            let c0 = cpu_ns(); let t = Instant::now();
            let s = VigilODE::solve_sparse(&sparse, SPAN, &y0, &opts, SparseLuPath::FlopThreshold).unwrap();
            let w = t.elapsed().as_secs_f64(); let c = (cpu_ns() - c0) as f64 * 1e-9;
            ARENA.store(false, std::sync::atomic::Ordering::Relaxed);
            std::hint::black_box(s.final_state().map(|x| x[0]));
            if r > 0 { walls.push(w); cpus.push(c); }
        }
        // counted run (system allocator) for allocation statistics of the full call
        if mode == "system" { count_begin(); let s = VigilODE::solve_sparse(&sparse, SPAN, &y0, &opts, SparseLuPath::FlopThreshold).unwrap(); counts = Some(count_end()); std::hint::black_box(s.final_state().map(|x| x[0])); }
    } else {
        // factor-only loop on the same client used by the facade (public StageLinearSystem API)
        use rodas5p_core::{WorkCounters, load_rodas5p_coefficients};
        use rodas5p_integrators::{OdeProblem, StageLinearSystem, stage_clients::{SparseLuStageClient, assembly::SparsityPattern}};
        let p = op.problem(None); let f = p.rhs_fn().clone(); let Jacobian::Jvp(j) = p.jacobian_provider() else { panic!() }; let j = j.clone();
        let ode = OdeProblem::new("audit", n, Arc::new(move |t, y, o| f(t, y, o).map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))), None, None, Some(Arc::new(move |t, y, v, o| j(t, y, v, o).map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string())))), None, true, None, None).unwrap();
        let pat = grid.sparsity_pattern().unwrap(); let rows = (0..n).map(|i| pat.row(i).to_vec()).collect::<Vec<_>>();
        let mut client = SparseLuStageClient::with_path(&SparsityPattern::from_rows(n, &rows).unwrap(), SparseLuPath::FlopThreshold).unwrap();
        let gamma = load_rodas5p_coefficients().unwrap().gamma; let mut w = WorkCounters::default();
        client.linearize(&ode, 0., &y0, &mut w).unwrap(); client.factor(1. / (gamma * 1e-2), &mut w).unwrap();
        for r in 0..reps + 1 {
            if mode == "arena" { arena_reset(); ARENA.store(true, std::sync::atomic::Ordering::Relaxed); }
            let c0 = cpu_ns(); let t = Instant::now();
            for _ in 0..20 { if mode == "arena" { arena_reset(); } client.factor(1. / (gamma * 1e-2), &mut w).unwrap(); }
            let wall = t.elapsed().as_secs_f64() / 20.; let c = (cpu_ns() - c0) as f64 * 1e-9 / 20.;
            ARENA.store(false, std::sync::atomic::Ordering::Relaxed);
            if r > 0 { walls.push(wall); cpus.push(c); }
        }
        if mode == "system" { count_begin(); client.factor(1. / (gamma * 1e-2), &mut w).unwrap(); counts = Some(count_end()); }
    }
    println!("{}", json!({"nt": nt, "np": np, "rtol": rtol, "mode": mode, "kind": kind, "wall_s": walls, "cpu_s": cpus, "alloc_dealloc_realloc_bytes_peak": counts}));
}
