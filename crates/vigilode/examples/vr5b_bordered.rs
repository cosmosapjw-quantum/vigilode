//! Source-bound low-rank adaptive comparison.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::stage_clients::krylov::{ResidualAuditClient, StageStoppingRule};
use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions, StageLinearSystem,
    integrate_rodas5p_fast_client_observed_with_atol,
};
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};
use vigilode::low_rank_endpoint::LowRankLinearSource;
use vigilode::{Atol, Jacobian, Options, Problem, Rodas5p};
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
fn err(y: &[f64], r: &[f64]) -> f64 {
    y.iter()
        .zip(r)
        .map(|(a, b)| (a - b).abs() / (1. + b.abs()))
        .fold(0., f64::max)
}
fn source(c: &Value) -> Arc<LowRankLinearSource> {
    let n = c["n"].as_u64().unwrap() as usize;
    let m = c["m"].as_u64().unwrap() as usize;
    let r = c["r"].as_u64().unwrap() as usize;
    Arc::new(
        LowRankLinearSource::new(
            n,
            m,
            r,
            floats(c, "a"),
            floats(c, "b"),
            floats(c, "c"),
            floats(c, "d"),
            floats(c, "u"),
            floats(c, "v"),
        )
        .unwrap(),
    )
}
fn problem(s: &Arc<LowRankLinearSource>) -> OdeProblem {
    let a = s.clone();
    let b = s.clone();
    OdeProblem::new(
        "source",
        s.dimension(),
        Arc::new(move |_, y, o| a.apply_into(y, o)),
        None,
        None,
        Some(Arc::new(move |_, _, v, o| b.apply_into(v, o))),
        None,
        true,
        None,
        None,
    )
    .unwrap()
}
fn main() {
    let (v, ctl) = measure(|| black_box(vec![5u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    let doc: Value =
        serde_json::from_str(&std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap())
            .unwrap();
    for c in doc["cases"].as_array().unwrap() {
        let s = source(c);
        let n = s.dimension();
        let y = floats(c, "y0");
        let refy = floats(c, "reference");
        let j = floats(c, "dense");
        let tf = c["tf"].as_f64().unwrap();
        let span = (0., tf);
        let mut got = vec![0.; n];
        s.apply_into(&y, &mut got).unwrap();
        let dense: Vec<_> = (0..n)
            .map(|i| {
                j[i * n..(i + 1) * n]
                    .iter()
                    .zip(&y)
                    .map(|(a, b)| a * b)
                    .sum::<f64>()
            })
            .collect();
        assert!(err(&got, &dense) < 1e-12);
        let (p, mut cl, h) = s.bind().unwrap();
        let mut w = WorkCounters::default();
        let mut rhs = vec![0.2; n];
        cl.linearize(&p, 0., &y, &mut w).unwrap();
        cl.factor(1000., &mut w).unwrap();
        cl.solve_in_place(&mut rhs, &mut w).unwrap();
        let mut rhs = vec![0.2; n];
        let (_q, alloc) = measure(|| {
            cl.linearize(&p, 0., &y, &mut w).unwrap();
            cl.factor(1000., &mut w).unwrap();
            cl.solve_in_place(&mut rhs, &mut w).unwrap();
        });
        let res = (0..n)
            .map(|i| {
                (1000. * rhs[i]
                    - j[i * n..(i + 1) * n]
                        .iter()
                        .zip(&rhs)
                        .map(|(a, b)| a * b)
                        .sum::<f64>()
                    - 0.2)
                    .abs()
            })
            .fold(0., f64::max);
        println!(
            "VR5B_PROBE {}",
            json!({"case":c["id"],"alloc":alloc,"dense_residual_inf":res,"stages":h.snapshot()})
        );
        assert!(res < 1e-10);
        assert_eq!(alloc["requests"], 0);
        let arms = if n <= 146 {
            vec!["LR", "P1", "DENSE"]
        } else {
            vec!["LR", "P1"]
        };
        for tol in [1e-4, 1e-6, 1e-8] {
            let cfg = AdaptiveStepConfig {
                rtol: tol,
                atol: tol * 1e-3,
                initial_step: 0.125,
                max_attempts: 100000,
                ..Default::default()
            };
            let at = vec![cfg.atol; n];
            let grid = OutputSchedule::new(vec![0., tf]).unwrap();
            let mut prev: Vec<Option<Value>> = vec![None; arms.len()];
            for rep in 0..3 {
                for k in 0..arms.len() {
                    let i = (rep + k) % arms.len();
                    let arm = arms[i];
                    let start = Instant::now();
                    let (r, elapsed) = match arm {
                        "LR" => {
                            let r = s.solve(span, &y, &cfg, &at).unwrap();
                            let ns = start.elapsed().as_nanos() as u64;
                            let o = &r.integration.observed;
                            let last = r
                                .partial
                                .as_ref()
                                .map(|x| x.y.as_slice())
                                .or_else(|| o.y.last().map(Vec::as_slice))
                                .unwrap();
                            (
                                json!({"success":o.success&&o.t.last()==Some(&tf),"state":last,"error":err(last,&refy),"attempts":r.integration.attempts,"work":o.counters,"stages":r.stages,"message":o.message}),
                                ns,
                            )
                        }
                        "P1" => {
                            let p = problem(&s);
                            let mut w = Rodas5pMfFastWorkspace::new(
                                &p,
                                &RoutingOptions::default().matrix_free,
                            )
                            .unwrap();
                            w.set_gmres_into(true);
                            w.set_gcrodr_policy(GcrodrRecyclePolicy::Legacy);
                            w.set_ls_workspace(true);
                            w.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())
                                .unwrap();
                            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
                                .unwrap();
                            let r = w.integrate_observed(&p, span, &y, &cfg, &grid).unwrap();
                            let ns = start.elapsed().as_nanos() as u64;
                            let o = &r.observed;
                            let last = o.y.last().unwrap();
                            (
                                json!({"success":o.success&&o.t.last()==Some(&tf),"state":last,"error":err(last,&refy),"attempts":r.attempts,"work":o.counters,"message":o.message}),
                                ns,
                            )
                        }
                        "DENSE" => {
                            let a = s.clone();
                            let j = j.clone();
                            let p = Problem::new(n, move |_, y, z| {
                                a.apply_into(y, z)
                                    .map_err(|e| vigilode::CallbackError::Fatal(e.to_string()))
                            })
                            .jacobian(Jacobian::dense(move |_, _, o| {
                                o.copy_from_slice(&j);
                                Ok(())
                            }))
                            .autonomous();
                            let opt = Options {
                                rtol: tol,
                                atol: Atol::Scalar(cfg.atol),
                                h0: cfg.initial_step,
                                max_steps: cfg.max_attempts,
                                ..Default::default()
                            };
                            let r = Rodas5p::solve(&p, span, &y, &opt).unwrap();
                            let ns = start.elapsed().as_nanos() as u64;
                            let last = r.final_state().unwrap();
                            (
                                json!({"success":r.is_success()&&r.t.last()==Some(&tf),"state":last,"error":err(last,&refy),"attempts":r.stats.attempts,"work":r.stats.counters,"message":r.stats.driver_message}),
                                ns,
                            )
                        }
                        _ => unreachable!(),
                    };
                    let parity = prev[i].as_ref().map(|v| v == &r);
                    if prev[i].is_none() {
                        prev[i] = Some(r.clone());
                    }
                    println!(
                        "VR5B_LR {}",
                        json!({"case":c["id"],"arm":arm,"rtol":tol,"rep":rep,"ns":elapsed,"result":r,"parity":parity})
                    );
                }
            }
            // Actual independent audit wrapper, one untimed original W check per successful stage.
            let (p, client, h) = s.bind().unwrap();
            let audit = ResidualAuditClient::new(
                client,
                StageStoppingRule::protected_production().unwrap(),
            );
            let ah = audit.handle();
            let (r, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
                &p,
                Box::new(audit),
                span,
                &y,
                &cfg,
                &grid,
                &at,
            )
            .unwrap();
            let a = ah.snapshot();
            let orig = prev[0].as_ref().unwrap();
            assert_eq!(orig["state"], json!(r.observed.y.last().unwrap()));
            assert_eq!(orig["work"], json!(r.observed.counters));
            assert_eq!(orig["stages"], json!(h.snapshot()));
            println!(
                "VR5B_AUDIT {}",
                json!({"case":c["id"],"rtol":tol,"checks":a.checks,"failures":a.failures,"max_ratio":a.max_ratio,"audit_jvp":a.jvp_calls,"success":r.observed.success})
            );
        }
    }
}
