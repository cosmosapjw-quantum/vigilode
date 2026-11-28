//! VR3A source-bound existing-method comparison; no runtime changes.
use rodas5p_core::{CoreError, WorkCounters};
use rodas5p_integrators::ppsw1::linear_backend::{LinearBackend, MatrixFreeConfig};
use rodas5p_integrators::{
    AdaptiveStepConfig, FusedOrthogonalization, FusedPhiKrylovConfig, GcrodrRecyclePolicy,
    KrylovWorkspaceOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule, ParallelExecution,
    Rodas5pMfFastResult, Rodas5pMfFastWorkspace, RoutingOptions,
    integrate_pexprb54s4_fused_adaptive_observed, pexprb54s4_fused_step, ppsw1,
};
use rodas5p_krylov::GmresConfig;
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
fn ints(c: &Value, k: &str) -> Vec<usize> {
    c[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}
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
    let action: Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync> = match id {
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
    work: WorkCounters,
    row: Value,
}
fn row(
    c: &Value,
    y: Vec<f64>,
    tf: f64,
    success: bool,
    attempts: usize,
    accepted: usize,
    rejected: usize,
    work: WorkCounters,
    detail: Value,
    stop: Option<String>,
) -> Run {
    let expected = c["tf"].as_f64().unwrap();
    let ok = success
        && (tf - expected).abs() <= 32. * f64::EPSILON * expected.max(1.)
        && y.iter().all(|v| v.is_finite());
    let rf = floats(c, "reference");
    let e = ok.then(|| error(&y, &rf));
    let mut amp = None;
    let mut phase = None;
    if ok && c["id"] == "osc" {
        let mut a = 0.0_f64;
        let mut p = 0.0_f64;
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
        work,
        row: json!({"success":ok,"final_time":tf,"error":e,"amplitude_relative":amp,"phase_abs_rad":phase,"attempts":attempts,"accepted":accepted,"rejected":rejected,"work":work,"detail":detail,"stop":stop}),
    }
}
fn same(a: &Run, b: &Run) -> bool {
    exact_bits(&a.state, &b.state) && a.work == b.work && a.row == b.row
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
fn peer(
    p: &OdeProblem,
    c: &Value,
    y: &[f64],
    cfg: &AdaptiveStepConfig,
    arm: &str,
    exec: ParallelExecution,
) -> Run {
    let tf = c["tf"].as_f64().unwrap();
    let mut starter = WorkCounters::default();
    let mut h0 = 0.;
    let start = (|| {
        let norm = ppsw1::jacobian_norm_bound(p, 0., y, &mut starter)?;
        h0 = ppsw1::select_h0(norm, cfg.initial_step.min(tf / 4.))?;
        ppsw1::start(p, 0., y, h0, &mut starter)
    })();
    let s = match start {
        Ok(s) => s,
        Err(e) => {
            return row(
                c,
                y.to_vec(),
                0.,
                false,
                0,
                0,
                0,
                starter,
                json!({"starter_failed":true,"h0":h0}),
                Some(e.to_string()),
            );
        }
    };
    let mut s = ppsw1::Session::new(p, s, Default::default(), exec)
        .unwrap()
        .with_linear_backend(backend(arm, cfg.rtol, cfg.atol, false))
        .unwrap();
    let tol = ppsw1::Tolerances {
        rtol: cfg.rtol,
        atol: cfg.atol,
    };
    let mut h = h0;
    let mut attempts = 0;
    let mut accepted = 0;
    let mut rejected = 0;
    let mut failed = 0;
    let mut warns = 0;
    let mut checks = 0;
    let mut bad = 0;
    let mut max_ratio = 0.0_f64;
    let mut stop = None;
    while s.state().t < tf && attempts < cfg.max_attempts {
        let remaining = tf - s.state().t;
        h = h.min(remaining).min(s.state().h_prev * 1.10);
        if h <= 0. || s.state().t + h <= s.state().t {
            stop = Some("nonadvancing time".to_owned());
            break;
        }
        attempts += 1;
        let decision = s.try_step(h, &tol);
        let result = match decision {
            Ok(x) => x,
            Err(e) => {
                failed += 1;
                stop = Some(e.to_string());
                break;
            }
        };
        if let Some(r) = s.last_linear_report() {
            // A returned report is per most recent successfully solved stage set.
            // In the NonFinite-reject case last report could be stale; count only
            // accepted or finite-error rejected attempts here.
            let complete = match &result {
                ppsw1::Decision::Accepted { error_norm, .. }
                | ppsw1::Decision::Rejected { error_norm, .. } => error_norm.is_finite(),
            };
            if complete {
                for (&v, &tau) in r.true_residual_norms.iter().zip(&r.thresholds) {
                    checks += 1;
                    if tau > 0. {
                        max_ratio = max_ratio.max(v / tau);
                    }
                    if !v.is_finite() || v > 10. * tau {
                        bad += 1;
                    }
                }
            }
        }
        let ratio = match result {
            ppsw1::Decision::Accepted {
                next_ratio,
                rounding_floor_warning,
                ..
            } => {
                accepted += 1;
                warns += usize::from(rounding_floor_warning);
                next_ratio
            }
            ppsw1::Decision::Rejected {
                next_ratio,
                rounding_floor_warning,
                ..
            } => {
                rejected += 1;
                warns += usize::from(rounding_floor_warning);
                next_ratio
            }
        };
        h *= ratio;
    }
    let t = s.state().t;
    let ok = t >= tf && stop.is_none();
    if !ok && stop.is_none() {
        stop = Some("attempt cap or incomplete".to_owned());
    }
    let mut all = starter;
    all.accumulate(s.counters());
    row(
        c,
        s.state().y[5].clone(),
        t,
        ok,
        attempts + 1,
        accepted + 1,
        rejected,
        all,
        json!({"starter_work":starter,"starter_h0":h0,"starter_macro_intervals":1,"peer_attempts":attempts,"peer_accepted":accepted,"peer_rejected":rejected,"failed_attempts":failed,"rounding_warnings":warns,"backend_residual_checks":checks,"backend_residual_violations":bad,"backend_residual_max_ratio":max_ratio,"common_w_layer":1,"whole_run_jacobian_free":false}),
        stop,
    )
}
fn run(p: &OdeProblem, c: &Value, y: &[f64], tol: f64, arm: &str) -> Run {
    let tf = c["tf"].as_f64().unwrap();
    let cfg = AdaptiveStepConfig {
        rtol: tol,
        atol: tol * 1e-3,
        initial_step: 0.02,
        max_attempts: 1000,
        ..Default::default()
    };
    let out = OutputSchedule::new(vec![0., tf]).unwrap();
    match arm {
        "S" | "P1" => {
            let mut w = work(p, arm, true);
            match w.integrate_observed(p, (0., tf), y, &cfg, &out) {
                Ok(r) => row(
                    c,
                    state(&r).to_vec(),
                    *r.observed.t.last().unwrap(),
                    r.observed.success,
                    r.attempts,
                    r.accepted_steps,
                    r.rejected_steps,
                    r.observed.counters,
                    json!({"stage_stats":w.stage_solve_policy_statistics(),"common_w_layer":8}),
                    Some(r.observed.message),
                ),
                Err(e) => panic!("unexpected baseline outer error {e}"),
            }
        }
        "Exp1" | "Exp4" => {
            let exec = ParallelExecution::rayon(if arm == "Exp4" { 4 } else { 1 }).unwrap();
            let r = integrate_pexprb54s4_fused_adaptive_observed(
                p,
                (0., tf),
                y,
                &cfg,
                &out,
                FusedPhiKrylovConfig::default(),
                &exec,
            )
            .unwrap();
            let q = r.diagnostics;
            row(
                c,
                r.observed.y.last().unwrap().clone(),
                *r.observed.t.last().unwrap(),
                r.observed.success,
                q.attempts,
                q.accepted_steps,
                q.rejected_steps,
                r.observed.counters,
                json!({"logical_action_layers":3,"max_krylov_dim":q.maximum_krylov_dimensions.iter().max(),"phi_substeps_sum":q.phi_substeps.iter().sum::<usize>()}),
                Some(r.observed.message),
            )
        }
        _ => peer(
            p,
            c,
            y,
            &cfg,
            arm,
            ParallelExecution::rayon(if arm == "PeerM4" { 4 } else { 1 }).unwrap(),
        ),
    }
}
fn fixed(p: &OdeProblem, c: &Value, y0: &[f64], n: usize, arm: &str) -> Run {
    let tf = c["tf"].as_f64().unwrap();
    let h = tf / n as f64;
    let mut y = y0.to_vec();
    let mut w = WorkCounters::default();
    let mut completed = 0;
    let mut failure = None;
    let mut depth = 0;
    let mut t = 0.;
    if arm.starts_with("Peer") {
        match ppsw1::start(p, 0., y0, h, &mut w) {
            Ok(mut s) => {
                completed = 2;
                t = s.t;
                y = s.y[5].clone();
                let exec = ParallelExecution::sequential();
                let b = backend(arm, 1e-12, 1e-14, true);
                for _ in 2..n {
                    match ppsw1::advance_with_backend(p, &s, h, &b, &exec, &mut w) {
                        Ok((r, _)) => {
                            s = r.next;
                            completed += 1;
                            t = s.t;
                            y = s.y[5].clone();
                            depth = 1;
                        }
                        Err(e) => {
                            failure = Some(e.to_string());
                            break;
                        }
                    }
                }
            }
            Err(e) => failure = Some(e.to_string()),
        }
    } else if arm == "Exp1" {
        let exec = ParallelExecution::sequential();
        let ph = FusedPhiKrylovConfig {
            minimum_dimension: 1,
            maximum_dimension: 16,
            dimension_increment: 1,
            relative_tolerance: 1e-14,
            absolute_tolerance: 1e-16,
            orthogonalization: FusedOrthogonalization::FullMgs,
            maximum_substeps: 8,
        };
        for i in 0..n {
            match pexprb54s4_fused_step(p, i as f64 * h, &y, h, ph, &exec) {
                Ok(r) => {
                    w.accumulate(r.work);
                    depth = depth.max(r.logical_critical_depth);
                    y = r.y_new;
                    completed += 1;
                    t = completed as f64 * h;
                }
                Err(e) => {
                    failure = Some(e.to_string());
                    break;
                }
            }
        }
    } else {
        let mut ws = work(p, arm, true);
        for i in 0..n {
            match ws.attempt(p, i as f64 * h, &y, h, true, None, 1e-13, 1e-10, &mut w) {
                Ok(_) => {
                    y.copy_from_slice(ws.y_new());
                    completed += 1;
                    t = completed as f64 * h;
                    depth = 8;
                }
                Err(e) => {
                    failure = Some(e.to_string());
                    break;
                }
            }
        }
    }
    row(
        c,
        y,
        t,
        completed == n && failure.is_none(),
        completed + usize::from(failure.is_some()),
        completed,
        0,
        w,
        json!({"fixed_steps":n,"completed_uniform_intervals":completed,"logical_depth":depth,"failed_exp_step_work_not_exposed_if_error":arm=="Exp1"&&failure.is_some()}),
        failure,
    )
}
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let data: Value = serde_json::from_str(&std::fs::read_to_string(arg).unwrap()).unwrap();
    let mode = std::env::args().nth(2).unwrap_or("main".into());
    let arms = ["S", "P1", "Exp1", "Exp4", "PeerD1", "PeerM1", "PeerM4"];
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    println!("VR3A_CONTROL {}", ctl);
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
            "VR3A_SOURCE {}",
            json!({"case":id,"rhs_relative":rhs,"jvp_relative":jvp})
        );
        if mode == "fixed" {
            if !id.contains("coupled") {
                continue;
            }
            let ns = if id == "coupled" {
                [5, 10, 20, 40, 80]
            } else {
                [10, 20, 40, 80, 160]
            };
            for n in ns {
                for arm in ["S", "P1", "Exp1", "PeerD1", "PeerM1"] {
                    let r = fixed(&p, c, &y, n, arm);
                    println!(
                        "VR3A_FIXED {}",
                        json!({"case":id,"arm":arm,"N":n,"result":r.row})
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
                    let arm = arms[i];
                    let t = Instant::now();
                    let r = run(&p, c, &y, tol, arm);
                    let ns = t.elapsed().as_nanos() as u64;
                    let parity = base[i].as_ref().map(|b| same(b, &r));
                    if base[i].is_none() {
                        base[i] = Some(r.clone());
                    }
                    println!(
                        "VR3A_RUN {}",
                        json!({"case":id,"arm":arm,"rtol":tol,"rep":rep,"elapsed_ns":ns,"parity_to_first":parity,"result":r.row})
                    );
                }
            }
            for (a, b) in [("Exp1", "Exp4"), ("PeerM1", "PeerM4")] {
                let x = base[arms.iter().position(|q| q == &a).unwrap()]
                    .as_ref()
                    .unwrap();
                let z = base[arms.iter().position(|q| q == &b).unwrap()]
                    .as_ref()
                    .unwrap();
                println!(
                    "VR3A_THREAD {}",
                    json!({"case":id,"rtol":tol,"arms":[a,b],"state_bit_identity":exact_bits(&x.state,&z.state),"work_identity":x.work==z.work,"both_success":x.row["success"]==true&&z.row["success"]==true})
                );
            }
            if tol == 1e-5 {
                for (i, arm) in arms.iter().enumerate() {
                    let (r, alloc) = measure(|| run(&p, c, &y, tol, arm));
                    println!(
                        "VR3A_ALLOC {}",
                        json!({"case":id,"arm":arm,"rtol":tol,"allocation":alloc,"parity":same(base[i].as_ref().unwrap(),&r),"success":r.row["success"]})
                    );
                }
            }
        }
    }
}
