//! `vigilode-bench wp --corpus <file> --out <json>` and
//! `vigilode-bench report --in <json> --out <md>`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;

use std::sync::atomic::Ordering;

use serde_json::{Value, json};
use vigilode_bench::{alloc as counters, corpus::Corpus, harness, source_identity};

const BUILT_SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/source_manifest.txt"));

/// Counting wrapper around the system allocator (Rust allocations).
struct Counting;

// SAFETY: forwards every call to `System` unchanged; only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        counters::RUST_CALLS.fetch_add(1, Ordering::Relaxed);
        counters::RUST_BYTES.fetch_add(l.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        counters::RUST_CALLS.fetch_add(1, Ordering::Relaxed);
        counters::RUST_BYTES.fetch_add(l.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        counters::RUST_CALLS.fetch_add(1, Ordering::Relaxed);
        counters::RUST_BYTES.fetch_add(n as u64, Ordering::Relaxed);
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

// The C allocator interposer. glibc exports its implementation as
// `__libc_*`; these definitions in the executable take precedence over libc's
// for every object of the link and (exported by build.rs) for shared
// libraries. They count and forward; they never allocate themselves.
unsafe extern "C" {
    fn __libc_malloc(size: usize) -> *mut c_void;
    fn __libc_calloc(n: usize, size: usize) -> *mut c_void;
    fn __libc_realloc(p: *mut c_void, size: usize) -> *mut c_void;
    fn __libc_memalign(align: usize, size: usize) -> *mut c_void;
}

#[inline]
fn count(bytes: usize) {
    counters::HEAP_CALLS.fetch_add(1, Ordering::Relaxed);
    counters::HEAP_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
}

/// # Safety
/// C `malloc` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn malloc(size: usize) -> *mut c_void {
    count(size);
    unsafe { __libc_malloc(size) }
}

/// # Safety
/// C `calloc` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn calloc(n: usize, size: usize) -> *mut c_void {
    count(n.saturating_mul(size));
    unsafe { __libc_calloc(n, size) }
}

/// # Safety
/// C `realloc` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn realloc(p: *mut c_void, size: usize) -> *mut c_void {
    count(size);
    unsafe { __libc_realloc(p, size) }
}

/// # Safety
/// C `memalign` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn memalign(align: usize, size: usize) -> *mut c_void {
    count(size);
    unsafe { __libc_memalign(align, size) }
}

/// # Safety
/// C11 `aligned_alloc` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn aligned_alloc(align: usize, size: usize) -> *mut c_void {
    count(size);
    unsafe { __libc_memalign(align, size) }
}

/// # Safety
/// POSIX `posix_memalign` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn posix_memalign(out: *mut *mut c_void, align: usize, size: usize) -> i32 {
    const EINVAL: i32 = 22;
    const ENOMEM: i32 = 12;
    if !align.is_power_of_two() || !align.is_multiple_of(std::mem::size_of::<*mut c_void>()) {
        return EINVAL;
    }
    count(size);
    let p = unsafe { __libc_memalign(align, size) };
    if p.is_null() && size != 0 {
        return ENOMEM;
    }
    unsafe { *out = p };
    0
}

/// Verify that both counters move before any measurement: one Rust `Box`
/// (global allocator, then `malloc` through `System`) and one direct call of
/// the interposed `malloc`.
fn verify_counters() -> bool {
    let a = counters::snapshot();
    let b = std::hint::black_box(Box::new([0u8; 64]));
    drop(b);
    let p = unsafe { malloc(32) };
    unsafe { libc_free(p) };
    let z = counters::snapshot().since(a);
    let ok = z.rust_calls >= 1 && z.heap_calls >= 2;
    counters::MEASURED.store(ok, Ordering::SeqCst);
    ok
}

unsafe extern "C" {
    #[link_name = "free"]
    fn libc_free(p: *mut c_void);
}

use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions,
};
use std::{path::Path, sync::Arc, time::Instant};
use vigilode_bench::{
    arms::{self, Arm, RunOutput, RunStatus, Work},
    metrics::max_wrms,
    model::{self, Model},
};
fn mf(m: Model, grid: &[f64], rtol: f64, atol: f64, name: &str) -> RunOutput {
    let p = OdeProblem::new(
        "bench-shared-model",
        m.n,
        Arc::new(move |t, y, o| {
            m.rhs(t, y, o);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |t, y, v, o| {
            m.jvp(t, y, v, o);
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut w = Rodas5pMfFastWorkspace::new(&p, &RoutingOptions::default().matrix_free).unwrap();
    w.set_gmres_into(true);
    w.set_gcrodr_policy(GcrodrRecyclePolicy::Legacy);
    w.set_ls_workspace(true);
    w.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())
        .unwrap();
    w.set_stage_solve_policy(match name {
        "S" => MfStageSolvePolicy::Shipped,
        "P1" => MfStageSolvePolicy::ColumnTested,
        "P2" => MfStageSolvePolicy::ColumnTestedDoubling,
        _ => unreachable!(),
    })
    .unwrap();
    let cfg = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: arms::VIGILODE_H0,
        max_attempts: arms::VIGILODE_MAX_STEPS,
        ..Default::default()
    };
    let out = OutputSchedule::new(grid.to_vec()).unwrap();
    let r = w.integrate_observed(&p, (grid[0], *grid.last().unwrap()), &m.y0(), &cfg, &out);
    let bytes = json!(w.krylov_workspace_bytes());
    let stats = json!(w.stage_solve_policy_statistics());
    drop(w);
    match r {
        Ok(r) => {
            let work = r.observed.counters;
            let status =
                if r.observed.success && r.observed.t == grid && r.observed.y.len() == grid.len() {
                    RunStatus::Success
                } else {
                    RunStatus::SolverFailure {
                        code: 0,
                        message: r.observed.message.clone(),
                    }
                };
            let end = counters::Mark::now();
            RunOutput {
                status,
                states: r.observed.y,
                work: Work {
                    accepted_steps: Some(r.accepted_steps as u64),
                    rejected_steps: Some(r.rejected_steps as u64),
                    step_attempts: Some(r.attempts as u64),
                    rhs_evaluations: Some(work.rhs_calls),
                    jacobian_evaluations: Some(work.jacobian_builds),
                    factorizations: Some(work.direct_factorizations),
                    linear_solves: Some(work.linear_solves),
                    ..Default::default()
                },
                native: json!({"driver":r.driver,"counters":work,"stage_stats":stats,"workspace_bytes":bytes}),
                end: Some(end),
            }
        }
        Err(e) => RunOutput {
            status: RunStatus::SolverFailure {
                code: 0,
                message: e.to_string(),
            },
            states: vec![],
            work: Work::default(),
            native: json!({}),
            end: Some(counters::Mark::now()),
        },
    }
}
fn solve(name: &str, m: Model, grid: &[f64], rtol: f64, atol: f64) -> RunOutput {
    if matches!(name, "S" | "P1" | "P2") {
        mf(m, grid, rtol, atol, name)
    } else {
        let a: Arm = serde_json::from_value(json!(name)).unwrap();
        arms::run(a, &m, grid, rtol, atol)
    }
}
fn main() {
    assert!(verify_counters(), "allocator positive control");
    let args: Vec<String> = std::env::args().collect();
    let path = Path::new(&args[1]);
    let root = Path::new(&args[2]);
    let text = std::fs::read_to_string(path).unwrap();
    let c = Corpus::from_json(&text).unwrap();
    let guard = source_identity::RunGuard::begin(
        root,
        BUILT_SOURCE,
        path,
        &std::env::current_exe().unwrap(),
        text.as_bytes(),
        false,
    )
    .unwrap();
    let reference = harness::run_references(&c, &mut |s| eprintln!("{s}")).unwrap();
    println!("MID_REFERENCES {}", reference);
    for p in &c.problems {
        let rf = reference["references"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["problem"] == p.id)
            .unwrap();
        let ref_states: Vec<Vec<f64>> = serde_json::from_value(rf["states"].clone()).unwrap();
        let ref_ok = rf["disputed"] == false;
        let grid = c.grid(p);
        let model = p.model().unwrap();
        let mut names = vec!["S".to_string(), "P1".to_string(), "P2".to_string()];
        names.extend(c.arms_for(p).iter().map(|a| a.id()));
        for task in ["grid101", "endpoint"] {
            let times = if task == "grid101" {
                grid.clone()
            } else {
                vec![grid[0], *grid.last().unwrap()]
            };
            let refs = if task == "grid101" {
                ref_states.clone()
            } else if ref_states.len() == grid.len() {
                vec![ref_states[0].clone(), ref_states.last().unwrap().clone()]
            } else {
                vec![]
            };
            for &tol in &c.rtols {
                for a in &names {
                    for _ in 0..c.warmups {
                        let _ = solve(a, model, &times, tol, p.atol_scalar(tol));
                    }
                }
                let mut prev: Vec<Option<Value>> = vec![None; names.len()];
                for rep in 0..c.repetitions {
                    for j in 0..names.len() {
                        let i = (rep + j) % names.len();
                        let a = &names[i];
                        model::reset_counts();
                        let start = counters::Mark::now();
                        let r = solve(a, model, &times, tol, p.atol_scalar(tol));
                        let stop = r.end.unwrap_or_else(counters::Mark::now);
                        let calls = model::counts();
                        let mem = stop.alloc.since(start.alloc);
                        let ns = stop.at.duration_since(start.at).as_nanos() as u64;
                        let ok = r.status == RunStatus::Success && r.states.len() == times.len();
                        let err = if ok && refs.len() == times.len() {
                            max_wrms(&r.states, &refs, &p.atol_vector(c.error_rtol), c.error_rtol)
                                .filter(|v| v.is_finite())
                        } else {
                            None
                        };
                        let metric = json!({"status":r.status,"ok":ok,"error":err,"work":r.work,"callbacks":calls,"native":r.native,"grid_points_completed":r.states.len()});
                        let parity = prev[i].as_ref().map(|v| v == &metric);
                        if prev[i].is_none() {
                            prev[i] = Some(metric.clone());
                        }
                        println!(
                            "MID_RUN {}",
                            json!({"corpus":c.id,"case":p.id,"n":p.n,"task":task,"arm":a,"rtol":tol,"rep":rep,"ns":ns,"alloc":mem,"reference_ok":ref_ok,"parity":parity,"result":metric})
                        );
                    }
                }
            }
        }
        eprintln!("MID_DONE {}", p.id);
    }
    let git = guard.finish().unwrap();
    println!(
        "MID_SOURCE {}",
        json!({"git":git,"binary_sha256":guard.binary_sha256,"corpus_sha256":guard.corpus_sha256,"verified_build_source":true,"rustc":env!("BENCH_RUSTC_VERSION"),"gfortran":env!("BENCH_GFORTRAN_VERSION"),"sundials":vigilode_bench::ffi::sundials_version(),"timing_authority":"diagnostic_only"})
    );
}
