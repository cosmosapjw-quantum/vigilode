// Source-locked R2-N05 experiment, not a production benchmark or N06 holdout.
mod uc_sphere_problems;
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
    time::Instant,
};
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, Jacobian, MfStageSolvePolicy, Options, SparseLuPath, VigilODE};
struct Count;
static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOC: AtomicU64 = AtomicU64::new(0);
static REALLOC: AtomicU64 = AtomicU64::new(0);
static DEALLOC: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE: AtomicI64 = AtomicI64::new(0);
static PEAK: AtomicI64 = AtomicI64::new(0);
fn add(n: u64) {
    let v = LIVE.fetch_add(n as i64, Ordering::Relaxed) + n as i64;
    PEAK.fetch_max(v, Ordering::Relaxed);
}
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if TRACK.load(Ordering::Relaxed) && !p.is_null() {
            ALLOC.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(l.size() as u64, Ordering::Relaxed);
            add(l.size() as u64);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if TRACK.load(Ordering::Relaxed) && !p.is_null() {
            ALLOC.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(l.size() as u64, Ordering::Relaxed);
            add(l.size() as u64);
        }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let p = unsafe { System.realloc(p, l, n) };
        if TRACK.load(Ordering::Relaxed) && !p.is_null() {
            REALLOC.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(n as u64, Ordering::Relaxed);
            LIVE.fetch_sub(l.size() as i64, Ordering::Relaxed);
            add(n as u64);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if TRACK.load(Ordering::Relaxed) {
            DEALLOC.fetch_add(1, Ordering::Relaxed);
            LIVE.fetch_sub(l.size() as i64, Ordering::Relaxed);
        }
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static A: Count = Count;
fn begin() {
    for s in [&ALLOC, &REALLOC, &DEALLOC, &BYTES] {
        s.store(0, Ordering::Relaxed);
    }
    LIVE.store(0, Ordering::Relaxed);
    PEAK.store(0, Ordering::Relaxed);
    TRACK.store(true, Ordering::SeqCst);
}
fn end() -> Value {
    TRACK.store(false, Ordering::SeqCst);
    json!({"alloc":ALLOC.load(Ordering::Relaxed),"realloc":REALLOC.load(Ordering::Relaxed),"dealloc":DEALLOC.load(Ordering::Relaxed),"requested_bytes":BYTES.load(Ordering::Relaxed),"live_delta_bytes":LIVE.load(Ordering::Relaxed),"peak_live_delta_bytes":PEAK.load(Ordering::Relaxed)})
}
const SPAN: (f64, f64) = (0., 0.2);
fn opts(tol: f64) -> Options {
    Options {
        rtol: tol,
        atol: Atol::Scalar(tol * 1e-3),
        h0: 1e-6,
        max_steps: 10000,
        ..Default::default()
    }
}
fn solve(
    arm: usize,
    grid: &DiffusionGrid,
    op: &Variable,
    y: &[f64],
    tol: f64,
) -> vigilode::Solution {
    let opts = opts(tol);
    match arm {
        0 => VigilODE::solve_sparse(
            &op.problem(Some(grid.sparsity_pattern().unwrap())),
            SPAN,
            y,
            &opts,
            SparseLuPath::default(),
        ),
        1 => {
            let p = op.problem(Some(grid.sparsity_pattern().unwrap()));
            let color = grid.sphere_sparse_coloring().unwrap();
            VigilODE::solve_sparse_coloured(&p, SPAN, y, &opts, SparseLuPath::default(), &color)
        }
        _ => {
            let rate = 1.5 * (1. - 2. * y.iter().sum::<f64>() / y.len() as f64);
            let pc = grid.separable_stages(rate).unwrap().as_preconditioner();
            VigilODE::solve_matrix_free_preconditioned(
                &op.problem(None),
                SPAN,
                y,
                &opts,
                MfStageSolvePolicy::ColumnTestedDoubling,
                &pc,
            )
        }
    }
    .unwrap()
}
fn record(s: &vigilode::Solution) -> Value {
    json!({"success":s.is_success(),"status":s.status,"t":s.t,"endpoint":s.final_state(),"accepted":s.stats.accepted_steps,"rejected":s.stats.rejected_steps,"attempts":s.stats.attempts,"counters":s.stats.counters,"driver_work":s.stats.driver_work,"route":s.stats.route,"stop":s.stats.stop})
}
fn source_probe(grid: &DiffusionGrid, op: &Variable, nt: usize, np: usize, y: &[f64]) {
    let n = y.len();
    let pattern = grid.sparsity_pattern().unwrap();
    let old = vigilode::coloring::column_coloring(&pattern);
    let color = grid.sphere_sparse_coloring().unwrap();
    let p = op.problem(None);
    let Jacobian::Jvp(jvp) = p.jacobian_provider() else {
        panic!("JVP")
    };
    let mut rhs = vec![0.; n];
    (p.rhs_fn())(0., y, &mut rhs).unwrap();
    let mut v = vec![0.; n];
    let mut jv = vec![0.; n];
    let mut rows = vec![Vec::<(usize, f64)>::new(); n];
    for j in 0..n {
        v[j] = 1.;
        jv.fill(0.);
        jvp(0., y, &v, &mut jv).unwrap();
        v[j] = 0.;
        for i in 0..n {
            if jv[i] != 0. {
                rows[i].push((j, jv[i]));
            }
        }
    }
    for (i, row) in rows.iter().enumerate().take(n) {
        assert!(row.iter().all(|(j, _)| pattern.row(i).contains(j)));
    }
    // Compare each reconstructed entry to independent single-column value for
    // both actual seed plans, at initial nonlinear state, not just endpoint.
    for (label, c, ng) in [("old", &old.0, old.1), ("six", &color, 6)] {
        let mut values = vec![Vec::<(usize, f64)>::new(); n];
        for g in 0..ng {
            vigilode::coloring::seed_vector(c, g, &mut v);
            jv.fill(0.);
            jvp(0., y, &v, &mut jv).unwrap();
            for i in 0..n {
                let hits = pattern
                    .row(i)
                    .iter()
                    .filter(|&&j| c[j] == g)
                    .copied()
                    .collect::<Vec<_>>();
                assert!(hits.len() <= 1);
                if let Some(&j) = hits.first() {
                    if jv[i] != 0. {
                        values[i].push((j, jv[i]));
                    }
                } else {
                    assert_eq!(jv[i], 0.);
                }
            }
        }
        for i in 0..n {
            values[i].sort_by_key(|z| z.0);
            assert_eq!(values[i], rows[i], "{label} row {i}");
        }
    }
    let mut direction = vec![0.; n];
    for (i, x) in direction.iter_mut().enumerate() {
        *x = ((i % 17) as f64 - 8.) / 16.;
    }
    jv.fill(0.);
    jvp(0., y, &direction, &mut jv).unwrap();
    let area = (0..n)
        .map(|i| grid.cell_measure(i).unwrap())
        .collect::<Vec<_>>();
    println!(
        "R5_SOURCE {}",
        json!({"nt":nt,"np":np,"n":n,"y0":y,"area":area,"rhs":rhs,"jvp_direction":direction,"jvp":jv,"jacobian_rows":rows,"pattern_nnz":pattern.nnz(),"old_colors":old.1,"six_colors":color,"source":"UC-S1 unchanged; rho=1.5 wind=0"})
    );
}
#[test]
fn actual_small_grid_complete_endpoint_crossover() {
    // Positive allocation calibration with no external allocations crossing boundary.
    begin();
    let v = vec![1u8; 128];
    std::hint::black_box(&v);
    drop(v);
    let cal = end();
    assert!(cal["alloc"].as_u64().unwrap() >= 1 && cal["requested_bytes"].as_u64().unwrap() >= 128);
    assert_eq!(cal["live_delta_bytes"], 0);
    println!("R5_CAL {}", cal);
    for (nt, np) in [(16, 32), (32, 64)] {
        let grid = DiffusionGrid::sphere(nt, np, 1., 1.).unwrap();
        let op = Variable::new(&grid, nt, np, 0., 1.5);
        let y = field(&grid, np);
        source_probe(&grid, &op, nt, np, &y);
        for tol in [1e-4, 1e-6] {
            let mut saved: [Option<Value>; 3] = std::array::from_fn(|_| None);
            let mut times = [[0u128; 3]; 5];
            for (rep, time_row) in times.iter_mut().enumerate() {
                for i in 0..3 {
                    let arm = (i + rep) % 3;
                    let start = Instant::now();
                    let sol = solve(arm, &grid, &op, &y, tol);
                    let wall = start.elapsed().as_nanos();
                    time_row[arm] = wall;
                    assert!(sol.is_success() && sol.t.last() == Some(&SPAN.1));
                    let rec = record(&sol);
                    drop(sol);
                    if let Some(prev) = &saved[arm] {
                        assert_eq!(&rec, prev);
                    } else {
                        saved[arm] = Some(rec);
                    }
                }
            }
            let mut allocs = Vec::new();
            for (arm, saved_arm) in saved.iter().enumerate() {
                begin();
                let sol = solve(arm, &grid, &op, &y, tol);
                // Separate complete-call allocation accounting includes solution destruction.
                // Validate it after recording disabled outside boundary by moving endpoint
                // digest into fixed stack work? Here compare scalar bits before drop with
                // already saved reference, without allocation.
                assert!(sol.is_success());
                assert_eq!(
                    sol.stats.accepted_steps as u64,
                    saved_arm.as_ref().unwrap()["accepted"].as_u64().unwrap()
                );
                let endpoint = sol.final_state().unwrap();
                let expect = saved_arm.as_ref().unwrap()["endpoint"].as_array().unwrap();
                assert_eq!(endpoint.len(), expect.len());
                for (a, b) in endpoint.iter().zip(expect) {
                    assert_eq!(a.to_bits(), b.as_f64().unwrap().to_bits());
                }
                drop(sol);
                let a = end();
                // The delta is observational, not guaranteed zero for library caches;
                // do not hide residual live allocations.
                allocs.push(a);
            }
            let arms = saved.map(|x| x.unwrap());
            assert_eq!(arms[0]["endpoint"], arms[1]["endpoint"]);
            assert_eq!(arms[0]["accepted"], arms[1]["accepted"]);
            assert_eq!(arms[0]["rejected"], arms[1]["rejected"]);
            let c0 = arms[0]["counters"]["jvp_calls"].as_u64().unwrap();
            let c1 = arms[1]["counters"]["jvp_calls"].as_u64().unwrap();
            assert_eq!(c1 * 8, c0 * 6);
            assert!(arms[0]["driver_work"].as_object().is_some());
            println!(
                "R5_TRAIN {}",
                json!({"nt":nt,"np":np,"rtol":tol,"arms":arms,"time_ns":times,"allocations":allocs,"timing_boundary":"route declaration/setup and full solve through returned Solution; result recording and drop outside timer","allocation_boundary":"route declaration/setup/complete solve and drop; separate run"})
            );
        }
    }
}
