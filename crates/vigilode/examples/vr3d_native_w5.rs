//! VR3D immutable raw-U benchmark. Research-only endpoint driver.
#[path = "vr3d_support/frozen.rs"]
mod frozen;
use rodas5p_core::{CoreError, WorkCounters};
use rodas5p_integrators::{
    AdaptiveControllerState, AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions,
    MfStageSolvePolicy, OdeProblem, OutputSchedule, Rodas5pMfFastResult, Rodas5pMfFastWorkspace,
    RoutingOptions, adaptive_next_step_after_attempt,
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
#[derive(Clone)]
struct Run {
    state: Vec<f64>,
    row: Value,
    work: WorkCounters,
}
fn same(a: &Run, b: &Run) -> bool {
    exact_bits(&a.state, &b.state) && a.work == b.work && a.row == b.row
}
#[expect(
    clippy::too_many_arguments,
    reason = "preserve flat caller-owned slices in historical zero-alloc benchmark helper"
)]
fn row(
    c: &Value,
    y: Vec<f64>,
    t: f64,
    success: bool,
    attempts: usize,
    accepted: usize,
    rejected: usize,
    w: WorkCounters,
    detail: Value,
    stop: Option<String>,
) -> Run {
    let tf = c["tf"].as_f64().unwrap();
    let ok = success && t == tf && y.iter().all(|v| v.is_finite());
    let rf = floats(c, "reference");
    let e = ok.then(|| error(&y, &rf));
    let (mut amp, mut phase) = (None, None);
    if ok && c["id"] == "osc" {
        let (mut a, mut p) = (0.0_f64, 0.0_f64);
        for (x, z) in y.chunks_exact(2).zip(rf.chunks_exact(2)) {
            a = a.max((x[0].hypot(x[1]) / z[0].hypot(z[1]) - 1.).abs());
            p = p.max(
                (x[1] * z[0] - x[0] * z[1])
                    .atan2(x[0] * z[0] + x[1] * z[1])
                    .abs(),
            );
        }
        amp = Some(a);
        phase = Some(p);
    }
    Run {
        state: y,
        work: w,
        row: json!({"success":ok,"final_time":t,"error":e,"amplitude_relative":amp,"phase_abs_rad":phase,"attempts":attempts,"accepted":accepted,"rejected":rejected,"work":w,"detail":detail,"stop":stop}),
    }
}
fn arm(a: &str) -> (frozen::Table, usize) {
    let (k, t) = a.rsplit_once('T').unwrap();
    (frozen::table(k), t.parse().unwrap())
}
fn detail(ws: &frozen::Workspace) -> Value {
    json!({"depth":ws.tab.depth,"stages":ws.tab.stages,"layers_total":ws.depth_layers,"attempted_stages":ws.attempted_stages,"failed_stages":ws.failed_stages,"completed_stages":ws.stage_checks,"kernel_violations":ws.kernel_violations,"max_kernel_ratio":ws.max_kernel_ratio,"retained_solver_bytes":ws.retained_solver_bytes()})
}
fn run(
    p: &OdeProblem,
    c: &Value,
    y0: &[f64],
    tol: f64,
    a: &str,
    audit: bool,
) -> (Run, Option<frozen::Audit>) {
    let tf = c["tf"].as_f64().unwrap();
    let cfg = AdaptiveStepConfig {
        rtol: tol,
        atol: tol * 1e-3,
        initial_step: 0.02,
        max_attempts: 1000,
        ..Default::default()
    };
    if a == "S" || a == "P1" {
        let out = OutputSchedule::new(vec![0., tf]).unwrap();
        let mut ws = work(p, a, true);
        let r = ws.integrate_observed(p, (0., tf), y0, &cfg, &out).unwrap();
        return (
            row(
                c,
                state(&r).to_vec(),
                *r.observed.t.last().unwrap(),
                r.observed.success,
                r.attempts,
                r.accepted_steps,
                r.rejected_steps,
                r.observed.counters,
                json!({"depth":8,"stages":8,"stage_stats":ws.stage_solve_policy_statistics()}),
                Some(r.observed.message),
            ),
            None,
        );
    }
    let (tab, threads) = arm(a);
    let mut ws = frozen::Workspace::new(p, tab, threads).unwrap();
    let mut y = y0.to_vec();
    let (mut t, mut h) = (0.0_f64, cfg.initial_step);
    let mut w = WorkCounters::default();
    let (mut attempts, mut accepted, mut rejected) = (0, 0, 0);
    let mut ctrl = AdaptiveControllerState::default();
    let mut stop = None;
    while t < tf && attempts < cfg.max_attempts {
        let trial = h.min(tf - t);
        if trial < cfg.min_step && trial < tf - t
            || !trial.is_finite()
            || trial <= 0.
            || t + trial <= t
        {
            stop = Some("step floor".into());
            break;
        }
        let clipped = trial < h;
        attempts += 1;
        let outcome = ws.attempt(p, t, &y, trial, cfg.atol, cfg.rtol, &mut w, audit);
        let err = match outcome {
            Ok(e) => e,
            Err(CoreError::FatalCallback(s)) => {
                rejected += 1;
                w.rejected_steps += 1;
                w.nonfinite_step_failures += 1;
                stop = Some(s);
                break;
            }
            Err(CoreError::LinearSolve(_)) => {
                w.linear_solve_failures += 1;
                f64::INFINITY
            }
            Err(CoreError::NonFinite(_)) => {
                w.nonfinite_step_failures += 1;
                f64::INFINITY
            }
            Err(e) => {
                stop = Some(e.to_string());
                break;
            }
        };
        let ok = err.is_finite() && err <= 1.;
        if ok {
            t += trial;
            y.copy_from_slice(&ws.y_new);
            accepted += 1;
            w.accepted_steps += 1;
            w.fast_accepts += 1;
        } else {
            rejected += 1;
            w.rejected_steps += 1;
            if err.is_finite() {
                w.local_error_failures += 1;
            }
        }
        if t == tf {
            break;
        }
        match adaptive_next_step_after_attempt(&mut ctrl, &cfg, h, trial, err, 5, ok, clipped) {
            Ok(v) => h = v,
            Err(e) => {
                stop = Some(e.to_string());
                break;
            }
        }
    }
    if t != tf && stop.is_none() {
        stop = Some("attempt cap or incomplete".into());
    }
    (
        row(
            c,
            y,
            t,
            t == tf,
            attempts,
            accepted,
            rejected,
            w,
            detail(&ws),
            stop,
        ),
        Some(ws.audit),
    )
}
fn fixed(p: &OdeProblem, c: &Value, y0: &[f64], a: &str, nsteps: usize) -> Run {
    let tf = c["tf"].as_f64().unwrap();
    let h = tf / nsteps as f64;
    let (tab, threads) = arm(a);
    let mut ws = frozen::Workspace::new(p, tab, threads).unwrap();
    let mut y = y0.to_vec();
    let mut w = WorkCounters::default();
    let mut n = 0;
    let mut stop = None;
    for i in 0..nsteps {
        match ws.attempt(p, i as f64 * h, &y, h, 1e-13, 1e-10, &mut w, true) {
            Ok(_) => {
                y.copy_from_slice(&ws.y_new);
                n += 1;
            }
            Err(e) => {
                stop = Some(e.to_string());
                break;
            }
        }
    }
    row(
        c,
        y,
        if n == nsteps { tf } else { n as f64 * h },
        n == nsteps,
        n + usize::from(stop.is_some()),
        n,
        0,
        w,
        json!({"kernel":detail(&ws),"audit":ws.audit}),
        stop,
    )
}
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let mode = std::env::args().nth(2).unwrap_or("main".into());
    let data: Value = serde_json::from_str(&std::fs::read_to_string(arg).unwrap()).unwrap();
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    println!("VR3D_CONTROL {}", ctl);
    let arms = [
        "S", "P1", "RADAUT1", "RADAUT3", "GAUSST1", "GAUSST3", "D6T1", "D6T3",
    ];
    for c in data["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let p = problem(c);
        let y = floats(c, "y0");
        let dir = floats(c, "direction");
        let mut v = vec![0.; y.len()];
        let mut count = WorkCounters::default();
        p.eval_rhs_into(0., &y, &mut v, &mut count).unwrap();
        let rhs = normdiff(&v, &floats(c, "rhs0"));
        p.jvp_callback().unwrap()(0., &y, &dir, &mut v).unwrap();
        let jvp = normdiff(&v, &floats(c, "jvp0"));
        assert!(rhs <= 1e-12 && jvp <= 1e-12);
        println!(
            "VR3D_SOURCE {}",
            json!({"case":id,"rhs_relative":rhs,"jvp_relative":jvp})
        );
        if mode == "fixed" {
            if !id.contains("coupled") {
                continue;
            }
            for a in ["RADAUT1", "GAUSST1", "D6T1"] {
                for n in [10, 20, 40, 80, 160] {
                    let r = fixed(&p, c, &y, a, n);
                    println!(
                        "VR3D_FIXED {}",
                        json!({"case":id,"arm":a,"N":n,"result":r.row})
                    );
                }
            }
            continue;
        }
        for tol in [1e-3, 1e-5, 1e-7, 1e-9] {
            let mut base: Vec<Option<Run>> = vec![None; arms.len()];
            for rep in 0..3 {
                for k in 0..arms.len() {
                    let i = (k + rep) % arms.len();
                    let a = arms[i];
                    let t = Instant::now();
                    let (r, _) = run(&p, c, &y, tol, a, false);
                    let ns = t.elapsed().as_nanos() as u64;
                    let parity = base[i].as_ref().map(|b| same(b, &r));
                    if base[i].is_none() {
                        base[i] = Some(r.clone());
                    }
                    println!(
                        "VR3D_RUN {}",
                        json!({"case":id,"arm":a,"rtol":tol,"rep":rep,"elapsed_ns":ns,"parity":parity,"result":r.row})
                    );
                }
            }
            for k in [2, 4, 6] {
                let x = base[k].as_ref().unwrap();
                let z = base[k + 1].as_ref().unwrap();
                println!(
                    "VR3D_THREAD {}",
                    json!({"case":id,"rtol":tol,"arms":[arms[k],arms[k+1]],"bits":exact_bits(&x.state,&z.state),"work":x.work==z.work,"both_success":x.row["success"]==true&&z.row["success"]==true})
                );
            }
            for i in 2..arms.len() {
                let a = arms[i];
                let (r, au) = run(&p, c, &y, tol, a, true);
                let b = base[i].as_ref().unwrap();
                let (tab, threads) = arm(a);
                let mut ws = frozen::Workspace::new(&p, tab, threads).unwrap();
                let mut w = WorkCounters::default();
                let h = 0.02_f64.min(c["tf"].as_f64().unwrap() / 4.);
                let _ = ws.attempt(&p, 0., &y, h, tol * 1e-3, tol, &mut w, false);
                let (rr, alloc) =
                    measure(|| ws.attempt(&p, 0., &y, h, tol * 1e-3, tol, &mut w, false));
                println!(
                    "VR3D_AUDIT {}",
                    json!({"case":id,"arm":a,"rtol":tol,"parity":same(b,&r),"audit":au.unwrap(),"warm_success":rr.is_ok(),"allocation":alloc,"warm_error":rr.err().map(|e|e.to_string())})
                );
            }
        }
    }
}
