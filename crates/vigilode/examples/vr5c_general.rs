#[path = "vr5a_support/pilot.rs"]
mod pilot;
// `vigilode-bench wp --corpus <file> --out <json>` and
// `vigilode-bench report --in <json> --out <md>`.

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
use vigilode::registry::{
    BatchRequest, Rodas5pWindowDriver, RouteId, WindowDriver, compute_provider_epoch,
    compute_tolerance_epoch, compute_window_epoch,
};
use vigilode::selection_evidence::SelectionIdentity;
use vigilode::{
    Atol, DerivativeFallback, Jacobian, Options, Problem, SwitchingConfig, SwitchingSolver,
};
fn problem(m: Model, band: bool, kind: &str) -> Problem {
    let p = Problem::new(m.n, move |t, y, o| {
        m.rhs(t, y, o);
        Ok(())
    })
    .autonomous();
    match kind {
        "FD" => p,
        "JVP8" => p.jacobian(Jacobian::jvp(move |t, y, v, o| {
            m.jvp(t, y, v, o);
            Ok(())
        })),
        _ if band => {
            let (l, u) = m.band();
            p.jacobian(Jacobian::banded(l, u, move |t, y, o| {
                m.jac_band_row_major(t, y, l, u, o);
                Ok(())
            }))
        }
        _ => p.jacobian(Jacobian::dense(move |t, y, o| {
            m.jac_dense_row_major(t, y, o);
            Ok(())
        })),
    }
}
fn direct_run(
    m: Model,
    band: bool,
    tf: f64,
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
    if name == "P1" {
        return run(m, &[0., tf], tol, atol, "P1");
    }
    model::reset_counts();
    let mark = counters::Mark::now();
    let p = problem(m, band, name);
    let y = m.y0();
    let span = (0., tf);
    let o = Options {
        rtol: tol,
        atol: Atol::Scalar(atol),
        h0: 1e-3,
        max_steps: 100000,
        ..Default::default()
    };
    let mut final_state = None;
    let (result, stop) = match name {
        "DIRECT" | "FD" | "PILOT" => {
            let r = if name == "PILOT" {
                pilot::pilot(&p, span, &y, &o, DerivativeFallback::ProvidedOnly, 32)
            } else {
                pilot::direct(&p, span, &y, &o)
            };
            let stop = counters::Mark::now();
            let v = match r {
                Ok(r) => {
                    let v = json!({"success":r.success,"time":r.time,"attempts":r.attempts,"accepted":r.accepted,"rejected":r.rejected,"work":r.work,"route":r.route,"message":r.message});
                    final_state = Some(r.state);
                    v
                }
                Err(e) => json!({"success":false,"message":e}),
            };
            (v, stop)
        }
        "RELEASE" => {
            use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
            let r = ReleaseEndpoint::solve(
                &p,
                span,
                &y,
                &o,
                EndpointPolicy {
                    derivatives: DerivativeFallback::ProvidedOnly,
                    max_dense_dimension: 8,
                    replay_safe_callbacks: true,
                    ..Default::default()
                },
            );
            let stop = counters::Mark::now();
            let v = match r {
                Ok(EndpointOutcome::Implicit(r)) => {
                    let v = json!({"success":r.is_success()&&r.t.last()==Some(&tf),"time":r.t.last(),"attempts":r.stats.attempts,"accepted":r.stats.accepted_steps,"rejected":r.stats.rejected_steps,"work":r.stats.counters,"route":"DIRECT"});
                    final_state = r.final_state().map(|x| x.to_vec());
                    v
                }
                Ok(EndpointOutcome::Adaptive(r)) => {
                    let mut work = rodas5p_core::WorkCounters::default();
                    for s in &r.stats.segments {
                        match &s.driver {
                            vigilode::SwitchingDriverStats::Dopri5(z) => {
                                work.accumulate(z.counters)
                            }
                            vigilode::SwitchingDriverStats::Rodas5p(z) => {
                                work.accumulate((&z.counters).into())
                            }
                        }
                    }
                    let v = json!({"success":r.success&&r.final_time==tf&&r.stats.accounting_complete,"time":r.final_time,"attempts":r.stats.attempts,"accepted":r.stats.accepted_steps,"rejected":r.stats.rejected_steps,"work":work,"route":"EXISTING_ADAPTIVE","switches":r.stats.switches,"accounting_complete":r.stats.accounting_complete});
                    final_state = Some(r.final_state);
                    v
                }
                Ok(_) => panic!("unexpected release outcome"),
                Err(e) => json!({"success":false,"message":e.to_string()}),
            };
            (v, stop)
        }
        "ADAPT" => {
            let c = SwitchingConfig {
                max_dense_dimension: 8,
                ..SwitchingConfig::route_registry(DerivativeFallback::ProvidedOnly)
            };
            let r = SwitchingSolver::solve(&p, span, &y, &o, &c);
            let stop = counters::Mark::now();
            let v = match r {
                Ok(r) => {
                    let mut work = rodas5p_core::WorkCounters::default();
                    for s in &r.stats.segments {
                        match &s.driver {
                            vigilode::SwitchingDriverStats::Dopri5(z) => {
                                work.accumulate(z.counters)
                            }
                            vigilode::SwitchingDriverStats::Rodas5p(z) => {
                                work.accumulate((&z.counters).into())
                            }
                        }
                    }
                    let v = json!({"success":r.success&&r.final_time==tf&&r.stats.accounting_complete,"time":r.final_time,"attempts":r.stats.attempts,"accepted":r.stats.accepted_steps,"rejected":r.stats.rejected_steps,"work":work,"route":"EXISTING_ADAPTIVE","message":r.message,"switches":r.stats.switches,"accounting_complete":r.stats.accounting_complete,"rhs_total":r.stats.rhs_calls,"jac_total":r.stats.jacobian_builds,"jvp_total":r.stats.jvp_vectors,"segments":r.stats.segments.len(),"discarded_attempts":r.stats.segments.iter().filter(|s|!s.committed).map(|s|s.attempts).sum::<usize>(),"committed_methods":r.stats.segments.iter().filter(|s|s.committed).map(|s|format!("{:?}",s.method)).collect::<Vec<_>>()});
                    final_state = Some(r.final_state);
                    v
                }
                Err(e) => json!({"success":false,"message":e.to_string()}),
            };
            (v, stop)
        }
        "JVP8" => {
            assert!(m.n <= 8);
            let route = RouteId::Rodas5pJvpAssembled;
            let identity = SelectionIdentity {
                model_epoch: 0,
                provider_epoch: compute_provider_epoch(route, &p),
                chart_epoch: 0,
                mesh_epoch: 0,
                physical_norm_epoch: 0,
                tolerance_epoch: compute_tolerance_epoch(&o),
                window_epoch: compute_window_epoch(0, 0., tf),
                environment_epoch: 0,
            };
            let req = BatchRequest {
                start_time: 0.,
                target_time: tf,
                solve_end: tf,
                state: &y,
                proposed_h: Some(o.h0),
                options: &o,
                landings: &[],
                ceiling: None,
                carry_explicit_step: false,
                is_probe: false,
                is_entry_pilot: false,
                identity,
            };
            let r = Rodas5pWindowDriver::with_route(route).run(&p, &req);
            let stop = counters::Mark::now();
            let v = match r {
                Ok(r) => {
                    let v = json!({"success":r.record.success&&r.record.reached_time==tf,"time":r.record.reached_time,"attempts":r.record.attempts,"accepted":r.record.accepted_steps,"rejected":r.record.rejected_steps,"work":r.counters,"route":"JVP_ASSEMBLED","stop":format!("{:?}",r.stop)});
                    final_state = Some(r.state);
                    v
                }
                Err(e) => json!({"success":false,"message":e.to_string()}),
            };
            (v, stop)
        }
        _ => unreachable!(),
    };
    let cb = model::counts();
    let ns = stop.at.duration_since(mark.at).as_nanos() as u64;
    let a = stop.alloc.since(mark.alloc);
    let states = final_state.map(|v| vec![y, v]).unwrap_or_default();
    (result, states, ns, a, cb)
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
        let rr = vec![reference[0].clone(), reference.last().unwrap().clone()];
        let scale: Vec<f64> = serde_json::from_value(p["atol_scale"].clone()).unwrap();
        let tf = p["t_end"].as_f64().unwrap();
        let band = p["banded"].as_bool().unwrap();
        let arms = ["DIRECT", "ADAPT", "P1", "RELEASE"];
        for tol in [1e-4, 1e-6, 1e-8, 1e-10] {
            let a = tol * scale[0];
            let mut prev: Vec<Option<RunParitySnapshot>> = vec![None; arms.len()];
            for rep in 0..3 {
                for k in 0..arms.len() {
                    let i = (k + rep) % arms.len();
                    let name = arms[i];
                    let (r, y, ns, allocation, cb) = direct_run(m, band, tf, tol, a, name);
                    let er = if r["success"] == true {
                        metrics::max_wrms(&y, &rr, &scale, 1.).filter(|x| x.is_finite())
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
                        "VR5C_GENERAL {}",
                        json!({"case":id,"n":m.n,"band":band,"rtol":tol,"arm":name,"rep":rep,"ns":ns,"allocation":allocation,"callbacks":cb,"error":er,"result":r,"state":y.last(),"parity":parity})
                    );
                }
            }
        }
    }
}
