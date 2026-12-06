//! VR2-A: opt-in projection against existing P1; diagnostic only.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, OutputSchedule, Rodas5pMfFastResult, Rodas5pMfFastWorkspace, RoutingOptions,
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
use vigilode::spatial::mol::{
    self, AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid,
    SphereLaplacian,
};
#[path = "../../rodas5p-integrators/tests/stage_clients_krylov_v17_problems.rs"]
mod v17;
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
fn ints(c: &Value, k: &str) -> Vec<usize> {
    c[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}
fn op(c: &Value) -> Arc<dyn MolOperator> {
    let id = c["id"].as_str().unwrap();
    let n = ints(c, "cells");
    let d = floats(c, "D");
    if id == "sphere" {
        return Arc::new(
            SphereLaplacian::new(
                SphereGrid::new(n[0], n[1], c["radius"].as_f64().unwrap()).unwrap(),
                d[0],
            )
            .unwrap(),
        );
    }
    let l = floats(c, "lengths");
    let bc: Vec<_> = c["bc"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| match x.as_str().unwrap() {
            "P" => Boundary::Periodic,
            "N" => Boundary::NeumannZero,
            "D" => Boundary::DirichletZero,
            _ => panic!(),
        })
        .collect();
    let g = CartesianGrid::new(&n, &l, &bc).unwrap();
    if id == "allen" {
        Arc::new(AllenCahn::new(g, d[0]).unwrap())
    } else {
        Arc::new(CartesianLaplacian::new(g, &d).unwrap())
    }
}
type LinearAction = Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync>;

fn problem(c: &Value) -> OdeProblem {
    let id = c["id"].as_str().unwrap();
    if c.get("matrix").is_none() {
        return mol::ode_problem(op(c)).unwrap();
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
        "P1" | "R1G9" | "R3G9" | "R7G9" | "R3G5" => MfStageSolvePolicy::ColumnTested,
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
    let cfg = match a {
        "P1" => None,
        "R1G9" => Some((1, 0.9)),
        "R3G9" => Some((3, 0.9)),
        "R7G9" => Some((7, 0.9)),
        "R3G5" => Some((3, 0.5)),
        _ => panic!(),
    };
    w.set_current_w_projection(cfg).unwrap();
    w
}
fn error(y: &[f64], r: &[f64]) -> f64 {
    y.iter()
        .zip(r)
        .map(|(a, b)| (a - b).abs() / (1. + b.abs()))
        .fold(0., f64::max)
}
fn normdiff(y: &[f64], r: &[f64]) -> f64 {
    y.iter()
        .zip(r)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f64::max)
        / r.iter().map(|x| x.abs()).fold(1., f64::max)
}
fn state(r: &Rodas5pMfFastResult) -> &[f64] {
    r.observed.y.last().unwrap()
}
fn exact_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}
fn runrow(r: &Rodas5pMfFastResult, w: &Rodas5pMfFastWorkspace, c: Option<&Value>) -> Value {
    let ok = r.observed.success && state(r).iter().all(|v| v.is_finite());
    let e = c
        .filter(|_| ok)
        .map(|c| error(state(r), &floats(c, "reference")));
    let mut amp: Option<f64> = None;
    let mut phase: Option<f64> = None;
    if ok && c.is_some_and(|c| c["id"] == "osc") {
        let rf = floats(c.unwrap(), "reference");
        let mut a: f64 = 0.;
        let mut p: f64 = 0.;
        for (x, y) in state(r).chunks_exact(2).zip(rf.chunks_exact(2)) {
            a = a.max((x[0].hypot(x[1]) / y[0].hypot(y[1]) - 1.).abs());
            p = p.max(
                (x[1] * y[0] - x[0] * y[1])
                    .atan2(x[0] * y[0] + x[1] * y[1])
                    .abs(),
            );
        }
        amp = Some(a);
        phase = Some(p);
    }
    json!({"success":ok,"error":e,"amplitude_relative":amp,"phase_abs_rad":phase,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,"final_time":r.observed.t.last(),"driver":r.driver,"work":r.observed.counters,"stage_stats":w.stage_solve_policy_statistics(),"projection_bytes":w.current_w_projection_bytes(),"stop":r.observed.message})
}
fn audit(
    p: &OdeProblem,
    y: &[f64],
    span: (f64, f64),
    cfg: &AdaptiveStepConfig,
    out: &OutputSchedule,
    a: &str,
    ls: bool,
) -> (Rodas5pMfFastResult, Value, Value) {
    let linear = RoutingOptions::default().matrix_free;
    let mut w = work(p, a, ls);
    w.set_solve_log(true);
    w.set_stage_solve_records(true);
    let mut audit = v17::ProtectedAudit::new(p.dimension, linear.rtol, linear.atol).unwrap();
    let mut observer = |t: f64, y: &[f64], h: f64, _e: Option<f64>, w: &Rodas5pMfFastWorkspace| {
        audit.observe(p, t, y, h, w)
    };
    let (r, _, _, _) = w
        .integrate_observed_with_observer(p, span, y, cfg, out, &mut observer)
        .unwrap();
    let records = w.stage_solve_records().unwrap();
    let mut bad = 0;
    let mut max_ratio: f64 = 0.;
    for x in records {
        if !x.residual_norm.is_finite() || x.residual_norm > x.threshold {
            bad += 1;
        }
        if x.threshold > 0. {
            max_ratio = max_ratio.max(x.residual_norm / x.threshold);
        }
    }
    let s = audit.summary;
    let q = json!({"reconstructed_checks":s.checks,"reconstructed_failures":s.failures,"reconstructed_max_ratio":s.max_ratio,"first_failure":s.first_failure,"audit_jvp":s.jvp_calls,"audit_rhs":s.rhs_calls,"kernel_records":records.len(),"kernel_violations":bad,"kernel_max_ratio":max_ratio,"statistics":w.stage_solve_policy_statistics()});
    (r, q, json!(w.stage_solve_policy_statistics()))
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "cusp" {
        let a = &args[2];
        let f = v17::declared("cusp1d").unwrap();
        let cfg = v17::adaptive(&f, 1e-6);
        let out = OutputSchedule::new(vec![f.span.0, f.span.1]).unwrap();
        let (r, au, st) = audit(&f.problem, &f.y0, f.span, &cfg, &out, a, false);
        println!(
            "VR2A_CUSP {}",
            json!({"arm":a,"n":f.problem.dimension,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,"success":r.observed.success,"final_time":r.observed.t.last(),"work":r.observed.counters,"audit":au,"stage_stats":st})
        );
        return;
    }
    let data: Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() >= 1);
    println!("VR2A_CONTROL {}", ctl);
    let arms = ["P1", "R1G9", "R3G9", "R7G9", "R3G5"];
    for c in data["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let p = problem(c);
        let y = floats(c, "y0");
        let dir = floats(c, "direction");
        let tf = c["tf"].as_f64().unwrap();
        let span = (0., tf);
        let out = OutputSchedule::new(vec![0., tf]).unwrap();
        let mut buf = vec![0.; y.len()];
        let mut count = WorkCounters::default();
        p.eval_rhs_into(0., &y, &mut buf, &mut count).unwrap();
        let rhs = normdiff(&buf, &floats(c, "rhs0"));
        p.jvp_callback().unwrap()(0., &y, &dir, &mut buf).unwrap();
        let jvp = normdiff(&buf, &floats(c, "jvp0"));
        assert!(rhs <= 1e-12 && jvp <= 1e-12);
        println!(
            "VR2A_SOURCE {}",
            json!({"case":id,"n":y.len(),"rhs_relative":rhs,"jvp_relative":jvp})
        );
        for tol in [1e-3, 1e-5, 1e-7, 1e-9] {
            let cfg = AdaptiveStepConfig {
                rtol: tol,
                atol: tol * 1e-3,
                initial_step: 0.02,
                max_attempts: 10000,
                ..Default::default()
            };
            let mut baseline: Vec<Option<Rodas5pMfFastResult>> = vec![None; arms.len()];
            for rep in 0..3 {
                for k in 0..arms.len() {
                    let i = (k + rep) % arms.len();
                    let a = arms[i];
                    let start = Instant::now();
                    let mut w = work(&p, a, true);
                    let setup = start.elapsed().as_nanos() as u64;
                    let start = Instant::now();
                    let r = w.integrate_observed(&p, span, &y, &cfg, &out).unwrap();
                    let solve = start.elapsed().as_nanos() as u64;
                    if let Some(b) = &baseline[i] {
                        assert!(exact_bits(state(b), state(&r)));
                        assert_eq!(b.observed.counters, r.observed.counters);
                    } else {
                        baseline[i] = Some(r.clone());
                    }
                    println!(
                        "VR2A_RUN {}",
                        json!({"case":id,"arm":a,"rtol":tol,"rep":rep,"setup_ns":setup,"solve_ns":solve,"result":runrow(&r,&w,Some(c))})
                    );
                }
            }
            for (i, a) in arms.iter().enumerate() {
                let b = baseline[i].as_ref().unwrap();
                let (r, au, _) = audit(&p, &y, span, &cfg, &out, a, true);
                let parity = exact_bits(state(b), state(&r))
                    && b.observed.counters == r.observed.counters
                    && b.attempts == r.attempts;
                let (mut w, setup) = measure(|| work(&p, a, true));
                let (r2, alloc) =
                    measure(|| w.integrate_observed(&p, span, &y, &cfg, &out).unwrap());
                let alloc_parity =
                    exact_bits(state(b), state(&r2)) && b.observed.counters == r2.observed.counters;
                let mut w = work(&p, a, true);
                let mut workc = WorkCounters::default();
                let _warm = w.attempt(&p, 0., &y, 0.02, true, None, cfg.atol, cfg.rtol, &mut workc);
                let mut probes = vec![];
                for fresh in [true, false] {
                    let (res, meas) = measure(|| {
                        w.attempt(
                            &p, 0., &y, 0.02, fresh, None, cfg.atol, cfg.rtol, &mut workc,
                        )
                    });
                    probes.push(json!({"fresh":fresh,"allocation":meas,"success":res.is_ok(),"error_norm":res.as_ref().ok(),"failure":res.err().map(|e|e.to_string())}));
                }
                println!(
                    "VR2A_AUDIT {}",
                    json!({"case":id,"arm":a,"rtol":tol,"audit":au,"audit_parity":parity,"allocation_parity":alloc_parity,"setup":setup,"solve":alloc,"attempt_probes":probes})
                );
                assert!(parity && alloc_parity);
            }
        }
    }
}
