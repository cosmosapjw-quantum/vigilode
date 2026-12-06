//! VR3A source-bound existing-method comparison; no runtime changes.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::ppsw1::linear_backend::{LinearBackend, MatrixFreeConfig};
use rodas5p_integrators::{
    FusedPhiKrylovConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, ParallelExecution, Rodas5pMfFastWorkspace, RoutingOptions, pexprb54s4_fused_step,
    ppsw1,
};
use rodas5p_krylov::GmresConfig;
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
struct Count;
static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOC: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static CALLBACK_ALLOC: AtomicU64 = AtomicU64::new(0);
fn record(n: usize) {
    if TRACK.load(Ordering::Relaxed) {
        ALLOC.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(n as u64, Ordering::Relaxed);
    }
}
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        record(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        record(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        record(n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Count = Count;
fn measure<T>(f: impl FnOnce() -> T) -> (T, Value) {
    ALLOC.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    CALLBACK_ALLOC.store(0, Ordering::Relaxed);
    TRACK.store(true, Ordering::SeqCst);
    let v = f();
    TRACK.store(false, Ordering::SeqCst);
    (
        v,
        json!({"requests":ALLOC.load(Ordering::Relaxed),"requested_bytes":BYTES.load(Ordering::Relaxed),"callback_interval_requests":CALLBACK_ALLOC.load(Ordering::Relaxed)}),
    )
}
fn call<T>(f: impl FnOnce() -> T) -> T {
    if !TRACK.load(Ordering::Relaxed) {
        return f();
    }
    let n = ALLOC.load(Ordering::Relaxed);
    let r = f();
    CALLBACK_ALLOC.fetch_add(ALLOC.load(Ordering::Relaxed) - n, Ordering::Relaxed);
    r
}
fn floats(c: &Value, k: &str) -> Vec<f64> {
    c[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}
type LinearAction = Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync>;

fn problem(c: &Value) -> OdeProblem {
    let id = c["id"].as_str().unwrap();
    if id == "coupled" || id == "stiff_coupled" {
        let l = c["lambda"].as_f64().unwrap();
        return OdeProblem::new(
            id,
            3,
            Arc::new(move |_, y, o| {
                o[0] = l * (y[0] - y[2].cos()) - y[2].sin() + y[1] * y[1];
                o[1] = (y[0] - 1.) * y[1];
                o[2] = 1.;
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_, y, v, o| {
                o[0] = l * v[0] + 2. * y[1] * v[1] + (l * y[2].sin() - y[2].cos()) * v[2];
                o[1] = y[1] * v[0] + (y[0] - 1.) * v[1];
                o[2] = 0.;
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .unwrap();
    }
    let n = c["n"].as_u64().unwrap() as usize;
    let action: LinearAction = match id {
        "stiff" => {
            let d = floats(c, "rates");
            Arc::new(move |y, o| {
                for i in 0..n {
                    o[i] = d[i] * y[i]
                }
            })
        }
        "osc" => {
            let a = floats(c, "damp");
            let w = floats(c, "freq");
            Arc::new(move |y, o| {
                for j in 0..n / 2 {
                    let i = 2 * j;
                    o[i] = -a[j] * y[i] - w[j] * y[i + 1];
                    o[i + 1] = w[j] * y[i] - a[j] * y[i + 1]
                }
            })
        }
        "nonnormal" => {
            let a = c["decay"].as_f64().unwrap();
            let b = c["coupling"].as_f64().unwrap();
            Arc::new(move |y, o| {
                for i in 0..n - 1 {
                    o[i] = -a * y[i] + b * y[i + 1]
                }
                o[n - 1] = -a * y[n - 1]
            })
        }
        _ => panic!(),
    };
    let rhs = action.clone();
    OdeProblem::new(
        id,
        n,
        Arc::new(move |_, y, o| {
            call(|| rhs(y, o));
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, o| {
            call(|| action(v, o));
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap()
}
fn policy(a: &str) -> MfStageSolvePolicy {
    match a {
        "S" => MfStageSolvePolicy::Shipped,
        "P1" => MfStageSolvePolicy::ColumnTested,
        "P2" => MfStageSolvePolicy::ColumnTestedDoubling,
        _ => panic!(),
    }
}
fn work(p: &OdeProblem, a: &str, ls: bool) -> Rodas5pMfFastWorkspace {
    let linear = RoutingOptions::default().matrix_free;
    let mut w = Rodas5pMfFastWorkspace::new(p, &linear).unwrap();
    w.set_gmres_into(true);
    w.set_gcrodr_policy(GcrodrRecyclePolicy::Legacy);
    w.set_ls_workspace(ls);
    if ls {
        w.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())
            .unwrap();
    }
    w.set_stage_solve_policy(policy(a)).unwrap();
    w
}
fn backend(arm: &str, tol: f64, atol: f64, fixed: bool) -> LinearBackend {
    if arm == "PeerD1" {
        LinearBackend::Dense
    } else {
        let (r, a) = if fixed {
            (1e-13, 1e-15)
        } else {
            ((1e-10_f64).min(tol * 1e-3), (1e-13_f64).min(atol * 1e-3))
        };
        LinearBackend::MatrixFree(MatrixFreeConfig::independent(GmresConfig {
            restart: 40,
            max_arnoldi: 200,
            rtol: r,
            atol: a,
        }))
    }
}
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let data: Value = serde_json::from_str(&std::fs::read_to_string(arg).unwrap()).unwrap();
    for c in data["cases"].as_array().unwrap() {
        let p = problem(c);
        let y = floats(c, "y0");
        let id = c["id"].as_str().unwrap();
        let mut w = WorkCounters::default();
        let norm = ppsw1::jacobian_norm_bound(&p, 0., &y, &mut w).unwrap();
        let h = ppsw1::select_h0(norm, 0.02_f64.min(c["tf"].as_f64().unwrap() / 4.)).unwrap();
        for a in ["S", "P1", "Exp1", "Exp4", "PeerD1", "PeerM1", "PeerM4"] {
            let (m, ok) = if a == "S" || a == "P1" {
                let mut ws = work(&p, a, true);
                let mut ct = WorkCounters::default();
                let _ = ws.attempt(&p, 0., &y, h, true, None, 1e-8, 1e-5, &mut ct);
                let (r, m) = measure(|| ws.attempt(&p, 0., &y, h, true, None, 1e-8, 1e-5, &mut ct));
                (m, r.is_ok())
            } else if a.starts_with("Exp") {
                let ex = ParallelExecution::rayon(if a == "Exp4" { 4 } else { 1 }).unwrap();
                let _ = pexprb54s4_fused_step(&p, 0., &y, h, FusedPhiKrylovConfig::default(), &ex);
                let (r, m) = measure(|| {
                    pexprb54s4_fused_step(&p, 0., &y, h, FusedPhiKrylovConfig::default(), &ex)
                });
                (m, r.is_ok())
            } else {
                let st = ppsw1::start(&p, 0., &y, h, &mut w).unwrap();
                let make = || {
                    ppsw1::Session::new(
                        &p,
                        st.clone(),
                        Default::default(),
                        ParallelExecution::rayon(if a == "PeerM4" { 4 } else { 1 }).unwrap(),
                    )
                    .unwrap()
                    .with_linear_backend(backend(a, 1e-5, 1e-8, false))
                    .unwrap()
                };
                let tol = ppsw1::Tolerances {
                    rtol: 1e-5,
                    atol: 1e-8,
                };
                let mut warm = make();
                let _ = warm.try_step(h, &tol);
                let mut s = make();
                let (r, m) = measure(|| s.try_step(h, &tol));
                (m, r.is_ok())
            };
            println!(
                "VR3A_PROBE {}",
                json!({"case":id,"arm":a,"h":h,"success":ok,"allocation":m,"scope":"one warmed method attempt/step including returned report/history"})
            );
        }
    }
}
