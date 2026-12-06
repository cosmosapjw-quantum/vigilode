//! `vigilode-bench wp --corpus <file> --out <json>` and
//! `vigilode-bench report --in <json> --out <md>`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;

use std::sync::atomic::Ordering;

use serde_json::{Value, json};
#[path = "vr5a_support/bench_surface_bind.rs"]
mod bench_surface_bind;
#[path = "../../vigilode-bench/src/alloc.rs"]
mod counters;
#[path = "../../vigilode-bench/src/metrics.rs"]
mod metrics;
#[path = "../../vigilode-bench/src/model.rs"]
mod model;
#[path = "../../vigilode-bench/src/pde_models/mod.rs"]
mod pde_models;
#[path = "../../vigilode-bench/src/spatial_grid.rs"]
mod spatial_grid;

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

use model::Model;
use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions,
};
use std::sync::Arc;
fn run(
    m: Model,
    grid: &[f64],
    tol: f64,
    atol: f64,
    name: &str,
) -> (
    Value,
    Vec<Vec<f64>>,
    u64,
    counters::AllocCounts,
    model::CallbackCounts,
) {
    model::reset_counts();
    let mark = counters::Mark::now();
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
        rtol: tol,
        atol,
        initial_step: 1e-3,
        max_attempts: 100000,
        ..Default::default()
    };
    let out = OutputSchedule::new(grid.to_vec()).unwrap();
    let r = w.integrate_observed(&p, (grid[0], *grid.last().unwrap()), &m.y0(), &cfg, &out);
    let bytes = w.krylov_workspace_bytes();
    let stats = w.stage_solve_policy_statistics();
    drop(w);
    drop(p);
    drop(out);
    let end = counters::Mark::now();
    let ns = end.at.duration_since(mark.at).as_nanos() as u64;
    let al = end.alloc.since(mark.alloc);
    let cb = model::counts();
    match r {
        Ok(r) => {
            let ok = r.observed.success && r.observed.t == grid && r.observed.y.len() == grid.len();
            (
                json!({"success":ok,"message":r.observed.message,"work":r.observed.counters,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,"driver":r.driver,"stats":stats,"workspace_bytes":bytes}),
                r.observed.y,
                ns,
                al,
                cb,
            )
        }
        Err(e) => (
            json!({"success":false,"message":e.to_string(),"work":null}),
            vec![],
            ns,
            al,
            cb,
        ),
    }
}
type RunParitySnapshot = (Value, Vec<Vec<f64>>, model::CallbackCounts);

fn main() {
    let _ = bench_surface_bind::_bind_shared_bench_surface as fn();
    assert!(verify_counters());
    let args: Vec<String> = std::env::args().collect();
    let d: Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let c = &d["corpus"];
    assert_eq!(
        d["provenance"]["source_identity"]["status"],
        "VERIFIED_BUILD_SOURCE"
    );
    let n = c["grid_points"].as_u64().unwrap() as usize;
    assert_eq!(n, 101);
    let rtols: Vec<f64> = serde_json::from_value(c["rtols"].clone()).unwrap();
    for p in c["problems"].as_array().unwrap() {
        let id = p["id"].as_str().unwrap();
        let m = Model::new(
            serde_json::from_value(p["kind"].clone()).unwrap(),
            p["n"].as_u64().unwrap() as usize,
        )
        .unwrap();
        let rf = d["references"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["problem"] == id)
            .unwrap();
        let reference: Vec<Vec<f64>> = serde_json::from_value(rf["states"].clone()).unwrap();
        let ref_ok = rf["disputed"] == false;
        let atol_scale: Vec<f64> = serde_json::from_value(p["atol_scale"].clone()).unwrap();
        let t = p["t_end"].as_f64().unwrap();
        let mut grid = (0..n)
            .map(|k| t * k as f64 / (n - 1) as f64)
            .collect::<Vec<_>>();
        grid[n - 1] = t;
        for task in ["grid101", "endpoint"] {
            let times = if task == "grid101" {
                grid.clone()
            } else {
                vec![0., t]
            };
            let rr = if task == "grid101" {
                reference.clone()
            } else if reference.len() == n {
                vec![reference[0].clone(), reference[n - 1].clone()]
            } else {
                vec![]
            };
            for &tol in &rtols {
                let arms = ["S", "P1", "P2"];
                let a = tol * atol_scale[0];
                for name in arms {
                    let _ = run(m, &times, tol, a, name);
                }
                let mut prev: Vec<Option<RunParitySnapshot>> = vec![None; 3];
                for rep in 0..3 {
                    for k in 0..3 {
                        let i = (k + rep) % 3;
                        let name = arms[i];
                        let (r, y, ns, alloc, cb) = run(m, &times, tol, a, name);
                        let er = if r["success"] == true {
                            metrics::max_wrms(&y, &rr, &atol_scale, 1.).filter(|x| x.is_finite())
                        } else {
                            None
                        };
                        let parity = prev[i].as_ref().map(|(v, s, c)| {
                            v == &r
                                && s.iter()
                                    .flatten()
                                    .map(|x| x.to_bits())
                                    .eq(y.iter().flatten().map(|x| x.to_bits()))
                                && *c == cb
                        });
                        if prev[i].is_none() {
                            prev[i] = Some((r.clone(), y.clone(), cb));
                        }
                        println!(
                            "MID_NATIVE {}",
                            json!({"case":id,"n":m.n,"task":task,"arm":name,"rtol":tol,"rep":rep,"ns":ns,"allocation":alloc,"callbacks":cb,"reference_ok":ref_ok,"error":er,"result":r,"parity":parity,"grid_points":y.len()})
                        );
                    }
                }
            }
        }
    }
}
