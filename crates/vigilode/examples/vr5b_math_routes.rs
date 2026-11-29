//! Existing math routes exercised through the opt-in release endpoint API.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, LawsonDopri5Workspace,
    MfStageSolvePolicy, OdeProblem, OutputSchedule, QuotientWork, Rodas5pMfFastWorkspace,
    RoutingOptions, StageLinearSystem,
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
use vigilode::coloring::{SparsityPattern, column_coloring};
use vigilode::low_rank_endpoint::LowRankLinearSource;
use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
use vigilode::spatial::mol::{
    self, AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid,
    SphereLaplacian,
};
use vigilode::{
    Atol, CallbackError, DampedRotationBlock, DampedRotationFlow, DerivativeFallback, Dopri5,
    Jacobian, Options, Problem, ProblemRegime, Rodas5p,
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
fn work(p: &OdeProblem, _a: &str, ls: bool) -> Rodas5pMfFastWorkspace {
    let linear = RoutingOptions::default().matrix_free;
    let mut w = Rodas5pMfFastWorkspace::new(p, &linear).unwrap();
    w.set_gmres_into(true);
    w.set_gcrodr_policy(GcrodrRecyclePolicy::Legacy);
    w.set_ls_workspace(ls);
    if ls {
        w.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())
            .unwrap();
    }
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
        .unwrap();
    w
}
fn error(y: &[f64], r: &[f64]) -> f64 {
    y.iter()
        .zip(r)
        .map(|(a, b)| (a - b).abs() / (1. + b.abs()))
        .fold(0., f64::max)
}
fn opts(tol: f64, h: f64) -> Options {
    Options {
        rtol: tol,
        atol: Atol::Scalar(tol * 1e-3),
        h0: h,
        max_steps: 100000,
        ..Default::default()
    }
}
fn colored(op: Arc<dyn MolOperator>, calls: Arc<AtomicU64>) -> (Problem, usize) {
    let n = op.dimension();
    let p = op.structure().pattern();
    let mut rows = vec![vec![]; n];
    for j in 0..n {
        for k in p.col_ptr()[j]..p.col_ptr()[j + 1] {
            rows[p.row_idx()[k]].push(j);
        }
    }
    let pattern = SparsityPattern::from_rows(n, &rows).unwrap();
    let (_, k) = column_coloring(&pattern);
    let a = op.clone();
    let p = Problem::new(n, move |t, y, o| {
        a.apply_into(t, y, o)
            .map_err(|e| CallbackError::Fatal(e.to_string()))
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |t, y, v, o| {
        calls.fetch_add(1, Ordering::Relaxed);
        op.jvp_into(t, y, v, o)
            .map_err(|e| CallbackError::Fatal(e.to_string()))
    }))
    .autonomous();
    (p, k)
}
fn color_run(c: &Value) {
    let a = op(c);
    let y = floats(c, "y0");
    let reference = floats(c, "reference");
    let tf = c["tf"].as_f64().unwrap();
    let n = y.len();
    let grid = OutputSchedule::new(vec![0., tf]).unwrap();
    for tol in [1e-3, 1e-5, 1e-7, 1e-9] {
        let o = opts(tol, 0.02);
        let cfg = AdaptiveStepConfig {
            rtol: tol,
            atol: tol * 1e-3,
            initial_step: 0.02,
            max_attempts: 100000,
            ..Default::default()
        };
        let arms = ["COLOR", "BAND", "P1"];
        let mut prev: [Option<Value>; 3] = [None, None, None];
        for rep in 0..3 {
            for k in 0..3 {
                let i = (k + rep) % 3;
                let arm = arms[i];
                let start = Instant::now();
                let (r, ns) = match arm {
                    "COLOR" => {
                        let calls = Arc::new(AtomicU64::new(0));
                        let (p, colors) = colored(a.clone(), calls.clone());
                        let EndpointOutcome::Implicit(r) = ReleaseEndpoint::solve(
                            &p,
                            (0., tf),
                            &y,
                            &o,
                            EndpointPolicy {
                                derivatives: DerivativeFallback::ProvidedOnly,
                                regime: ProblemRegime::Stiff,
                                ..Default::default()
                            },
                        )
                        .unwrap() else {
                            panic!()
                        };
                        let ns = start.elapsed().as_nanos() as u64;
                        let j = calls.load(Ordering::Relaxed);
                        assert_eq!(j, colors as u64 * r.stats.counters.jacobian_builds);
                        (
                            json!({"success":r.is_success()&&r.t.last()==Some(&tf),"state":r.final_state(),"error":error(r.final_state().unwrap(),&reference),"attempts":r.stats.attempts,"work":r.stats.counters,"callback_jvp":j,"colors":colors}),
                            ns,
                        )
                    }
                    "BAND" => {
                        let EndpointOutcome::Implicit(r) =
                            ReleaseEndpoint::solve_autonomous_narrow_mol(
                                a.clone(),
                                (0., tf),
                                &y,
                                &o,
                            )
                            .unwrap()
                        else {
                            panic!()
                        };
                        let ns = start.elapsed().as_nanos() as u64;
                        (
                            json!({"success":r.is_success()&&r.t.last()==Some(&tf),"state":r.final_state(),"error":error(r.final_state().unwrap(),&reference),"attempts":r.stats.attempts,"work":r.stats.counters,"callback_jvp":0}),
                            ns,
                        )
                    }
                    _ => {
                        let p = mol::ode_problem(a.clone()).unwrap();
                        let mut w = work(&p, "P1", true);
                        let r = w.integrate_observed(&p, (0., tf), &y, &cfg, &grid).unwrap();
                        let ns = start.elapsed().as_nanos() as u64;
                        (
                            json!({"success":r.observed.success&&r.observed.t.last()==Some(&tf),"state":r.observed.y.last(),"error":error(r.observed.y.last().unwrap(),&reference),"attempts":r.attempts,"work":r.observed.counters,"callback_jvp":r.observed.counters.jvp_calls}),
                            ns,
                        )
                    }
                };
                let parity = prev[i].as_ref().map(|v| v == &r);
                if prev[i].is_none() {
                    prev[i] = Some(r.clone());
                }
                println!(
                    "VR5B_COLOR {}",
                    json!({"case":c["id"],"rtol":tol,"arm":arm,"rep":rep,"ns":ns,"result":r,"parity":parity,"n":n,"proxy":c["reference_uncertainty_proxy"]})
                );
            }
        }
    }
}
fn residual(g: f64, y: &[f64], out: &mut [f64]) {
    for (a, b) in y.chunks_exact(2).zip(out.chunks_exact_mut(2)) {
        let r2 = a[0] * a[0] + a[1] * a[1];
        b[0] = -g * r2 * a[0];
        b[1] = -g * r2 * a[1];
    }
}
fn lawson_run() {
    let d = 0.2_f64;
    let tf = 0.25_f64;
    let n = 16;
    let y: Vec<_> = (0..n)
        .map(|i| 0.6 * (i as f64 * 0.41).cos() + 0.1)
        .collect();
    for w in [1., 100., 3000.] {
        for g in [0., 0.3] {
            let f = DampedRotationFlow::repeated(
                DampedRotationBlock {
                    damping: d,
                    frequency: w,
                },
                n / 2,
            )
            .unwrap();
            let mut exact = vec![0.; n];
            let (sn, cs) = (w * tf).sin_cos();
            for (u, z) in y.chunks_exact(2).zip(exact.chunks_exact_mut(2)) {
                let a = (-d * tf).exp()
                    / (1. + (g / d) * (u[0] * u[0] + u[1] * u[1]) * (-(-2. * d * tf).exp_m1()))
                        .sqrt();
                z[0] = a * (cs * u[0] - sn * u[1]);
                z[1] = a * (sn * u[0] + cs * u[1]);
            }
            let p = Problem::new(n, move |_, y, o| {
                residual(g, y, o);
                Ok(())
            })
            .jacobian(Jacobian::dense(|_, _, _| panic!("lawson derivative used")));
            let full = Problem::new(n, move |_, y, o| {
                residual(g, y, o);
                for (a, b) in y.chunks_exact(2).zip(o.chunks_exact_mut(2)) {
                    b[0] += -d * a[0] - w * a[1];
                    b[1] += w * a[0] - d * a[1];
                }
                Ok(())
            })
            .jacobian(Jacobian::banded(1, 1, move |_, y, o| {
                o.fill(0.);
                for j in (0..n).step_by(2) {
                    let a = y[j];
                    let b = y[j + 1];
                    let r2 = a * a + b * b;
                    o[3 * j + 1] = -d - g * (r2 + 2. * a * a);
                    o[3 * j + 2] = -w - 2. * g * a * b;
                    o[3 * (j + 1)] = w - 2. * g * a * b;
                    o[3 * (j + 1) + 1] = -d - g * (r2 + 2. * b * b);
                }
                Ok(())
            }))
            .autonomous();
            let mut ws = LawsonDopri5Workspace::new(f.clone()).unwrap();
            let mut end = vec![0.; n];
            let mut e = vec![0.; n];
            let mut c = WorkCounters::default();
            let mut qw = QuotientWork::default();
            let rr = |_: f64, y: &[f64], o: &mut [f64]| {
                residual(g, y, o);
                Ok(())
            };
            ws.step_into(&rr, 0., &y, 0.01, &mut end, &mut e, &mut c, &mut qw)
                .unwrap();
            let (_, alloc) = measure(|| {
                ws.step_into(&rr, 0., &y, 0.01, &mut end, &mut e, &mut c, &mut qw)
                    .unwrap()
            });
            println!("VR5B_LPROBE {}", json!({"omega":w,"g":g,"alloc":alloc}));
            for tol in [1e-4, 1e-6, 1e-8] {
                let o = opts(tol, 0.01);
                let arms = ["LAWSON", "DOPRI", "DIRECT"];
                let mut prev: [Option<Value>; 3] = [None, None, None];
                for rep in 0..3 {
                    for k in 0..3 {
                        let i = (k + rep) % 3;
                        let arm = arms[i];
                        let start = Instant::now();
                        let (r, ns) = match arm {
                            "LAWSON" => {
                                let EndpointOutcome::Lawson(r) =
                                    ReleaseEndpoint::solve_lawson(&f, &p, (0., tf), &y, &o)
                                        .unwrap()
                                else {
                                    panic!()
                                };
                                let ns = start.elapsed().as_nanos() as u64;
                                let z = r.integration;
                                (
                                    json!({"success":z.success,"state":z.final_state,"error":error(&z.final_state,&exact),"attempts":z.stats.attempts,"work":z.stats.counters,"quotient":r.quotient_work}),
                                    ns,
                                )
                            }
                            "DOPRI" => {
                                let r = Dopri5::solve(&full, (0., tf), &y, &o).unwrap();
                                let ns = start.elapsed().as_nanos() as u64;
                                (
                                    json!({"success":r.success,"state":r.final_state,"error":error(&r.final_state,&exact),"attempts":r.stats.attempts,"work":r.stats.counters}),
                                    ns,
                                )
                            }
                            _ => {
                                let r = Rodas5p::solve(&full, (0., tf), &y, &o).unwrap();
                                let ns = start.elapsed().as_nanos() as u64;
                                (
                                    json!({"success":r.is_success(),"state":r.final_state(),"error":error(r.final_state().unwrap(),&exact),"attempts":r.stats.attempts,"work":r.stats.counters}),
                                    ns,
                                )
                            }
                        };
                        let parity = prev[i].as_ref().map(|v| v == &r);
                        if prev[i].is_none() {
                            prev[i] = Some(r.clone());
                        }
                        println!(
                            "VR5B_LAWSON {}",
                            json!({"omega":w,"g":g,"rtol":tol,"arm":arm,"rep":rep,"ns":ns,"result":r,"parity":parity})
                        );
                    }
                }
            }
        }
    }
}
fn fallback_probe() {
    let n = 4;
    let s = Arc::new(
        LowRankLinearSource::new(
            n,
            0,
            0,
            vec![0., -1., 20., -20., -1., 20., -20., -1., 20., -20., -1., 0.],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        )
        .unwrap(),
    );
    let (p, mut cl, h) = s.bind().unwrap();
    let y = [0.; 4];
    let mut b = [1., 2., -3., 4.];
    let mut c = WorkCounters::default();
    cl.linearize(&p, 0., &y, &mut c).unwrap();
    cl.factor(1., &mut c).unwrap();
    cl.solve_in_place(&mut b, &mut c).unwrap();
    let mut b = [1., 2., -3., 4.];
    let (_, alloc) = measure(|| {
        cl.linearize(&p, 0., &y, &mut c).unwrap();
        cl.factor(1., &mut c).unwrap();
        cl.solve_in_place(&mut b, &mut c).unwrap();
    });
    println!(
        "VR5B_FALLBACK_PROBE {}",
        json!({"alloc":alloc,"stages":h.snapshot(),"work":c})
    );
}
fn main() {
    let (v, ctl) = measure(|| black_box(vec![5u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    let p: Value =
        serde_json::from_str(&std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap())
            .unwrap();
    for c in p["cases"].as_array().unwrap() {
        if matches!(c["id"].as_str().unwrap(), "line_d97" | "allen") {
            color_run(c);
        }
    }
    lawson_run();
    fallback_probe();
}
