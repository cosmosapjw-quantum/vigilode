//! VR2-C: prospective source-aware line benchmark, diagnostic only.
use rodas5p_core::{CoreResult, WorkCounters, rodas5p_coefficients};
use rodas5p_integrators::stage_clients::krylov::{
    KrylovPreconditioner, KrylovStageClient, KrylovStats, LineAxisPolicy, PerStageGmresOptions,
    ResidualAuditClient, StageStoppingRule,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, OutputSchedule, Rodas5pMfFastResult, Rodas5pMfFastWorkspace, RoutingOptions,
    StageLinearSystem, integrate_rodas5p_fast_client_observed_with_atol,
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
fn make_source(c: &Value) -> MolEndpointSource {
    let id = c["id"].as_str().unwrap();
    let n = ints(c, "cells");
    let d = floats(c, "D");
    if id == "sphere" {
        return MolEndpointSource::Sphere(Arc::new(
            SphereLaplacian::new(
                SphereGrid::new(n[0], n[1], c["radius"].as_f64().unwrap()).unwrap(),
                d[0],
            )
            .unwrap(),
        ));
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
        MolEndpointSource::Autonomous(Arc::new(AllenCahn::new(g, d[0]).unwrap()))
    } else {
        MolEndpointSource::Cartesian(Arc::new(CartesianLaplacian::new(g, &d).unwrap()))
    }
}
fn op(c: &Value) -> Arc<dyn MolOperator> {
    match make_source(c) {
        MolEndpointSource::Cartesian(x) => x,
        MolEndpointSource::Sphere(x) => x,
        MolEndpointSource::Autonomous(x) => x,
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
fn client(op: Arc<dyn MolOperator>, arm: &str) -> KrylovStageClient {
    let rule = StageStoppingRule::protected_production().unwrap();
    let mut opts = PerStageGmresOptions::baseline();
    opts.recompute_final = true;
    if arm == "C0" {
        KrylovStageClient::per_stage(op.dimension(), rule, opts, KrylovPreconditioner::None)
            .unwrap()
    } else if arm.starts_with("LP") {
        KrylovStageClient::per_stage_line(op, arm[2..].parse().unwrap(), rule, opts).unwrap()
    } else {
        let pol = if arm == "AQ" {
            LineAxisPolicy::MinBound
        } else {
            LineAxisPolicy::CostAware
        };
        KrylovStageClient::per_stage_line_auto(
            op,
            rule,
            opts,
            pol,
            arm == "AD" || arm == "AR",
            arm == "AR",
        )
        .unwrap()
    }
}
fn stats(s: KrylovStats) -> Value {
    json!({"linearizations":s.linearizations,"attempts":s.attempts,"solves":s.solves,"failed_solves":s.failed_solves,"columns":s.krylov_vectors,"residual_jvps":s.residual_jvps,"restart_passes":s.restart_passes,"max_solve_vectors":s.max_solve_vectors,"line_value_evaluations":s.line_value_evaluations,"line_factorizations":s.line_factorizations,"gmres_storage_bytes":s.gmres_storage_bytes,"line_axis_attempts":s.line_axis_attempts,"line_last_axis":s.line_last_axis,"line_selections":s.line_selections,"line_row_entries":s.line_row_entries,"line_value_comparisons":s.line_value_comparisons,"line_factor_requests":s.line_factor_requests,"line_factor_reuses":s.line_factor_reuses,"line_direct_attempts":s.line_direct_attempts,"line_direct_accepts":s.line_direct_accepts,"line_direct_refusals":s.line_direct_refusals})
}
#[derive(Clone)]
struct Run {
    state: Vec<f64>,
    work: WorkCounters,
    row: Value,
}
fn from_p1(r: Rodas5pMfFastResult, w: &Rodas5pMfFastWorkspace, c: &Value) -> Run {
    let v = state(&r).to_vec();
    let e = r
        .observed
        .success
        .then(|| error(&v, &floats(c, "reference")));
    let ss = w.stage_solve_policy_statistics();
    Run {
        state: v,
        work: r.observed.counters,
        row: json!({"success":r.observed.success,"final_time":r.observed.t.last(),"error":e,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,"driver":r.driver,"work":r.observed.counters,"stage_stats":ss,"linear_failures":r.observed.counters.linear_solve_failures,"completed_solves":ss.completed_solves}),
    }
}
fn from_client(r: rodas5p_integrators::Rodas5pFastResult, s: KrylovStats, c: &Value) -> Run {
    let v = r.observed.y.last().unwrap().clone();
    let e = r
        .observed
        .success
        .then(|| error(&v, &floats(c, "reference")));
    Run {
        state: v,
        work: r.observed.counters,
        row: json!({"success":r.observed.success,"final_time":r.observed.t.last(),"error":e,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,"driver":r.driver,"work":r.observed.counters,"client_stats":stats(s),"linear_failures":r.observed.counters.linear_solve_failures,"completed_solves":s.solves-s.failed_solves}),
    }
}
fn same(a: &Run, b: &Run) -> bool {
    exact_bits(&a.state, &b.state) && a.work == b.work && a.row == b.row
}
fn solve_client(
    p: &OdeProblem,
    cl: KrylovStageClient,
    span: (f64, f64),
    y: &[f64],
    cfg: &AdaptiveStepConfig,
    out: &OutputSchedule,
    atol: &[f64],
    c: &Value,
) -> Run {
    let handle = cl.stats_handle();
    let (r, _, _) =
        integrate_rodas5p_fast_client_observed_with_atol(p, Box::new(cl), span, y, cfg, out, atol)
            .unwrap();
    from_client(r, handle.snapshot(), c)
}
fn audit_p1(
    p: &OdeProblem,
    y: &[f64],
    span: (f64, f64),
    cfg: &AdaptiveStepConfig,
    out: &OutputSchedule,
    c: &Value,
) -> (Run, Value) {
    let lin = RoutingOptions::default().matrix_free;
    let mut w = work(p, "P1", true);
    w.set_solve_log(true);
    w.set_stage_solve_records(true);
    let mut a = v17::ProtectedAudit::new(p.dimension, lin.rtol, lin.atol).unwrap();
    let mut observer = |t: f64, y: &[f64], h: f64, _e: Option<f64>, w: &Rodas5pMfFastWorkspace| {
        a.observe(p, t, y, h, w)
    };
    let (r, _, _, _) = w
        .integrate_observed_with_observer(p, span, y, cfg, out, &mut observer)
        .unwrap();
    let s = a.summary;
    let records = w.stage_solve_records().unwrap();
    let bad = records
        .iter()
        .filter(|r| !r.residual_norm.is_finite() || r.residual_norm > r.threshold)
        .count();
    (
        from_p1(r, &w, c),
        json!({"checks":s.checks,"failures":s.failures,"max_ratio":s.max_ratio,"jvp_calls":s.jvp_calls,"kernel_records":records.len(),"kernel_failures":bad}),
    )
}
fn audit_client(
    p: &OdeProblem,
    cl: KrylovStageClient,
    span: (f64, f64),
    y: &[f64],
    cfg: &AdaptiveStepConfig,
    out: &OutputSchedule,
    atol: &[f64],
    c: &Value,
) -> (Run, Value) {
    let sh = cl.stats_handle();
    let audit = ResidualAuditClient::new(cl, StageStoppingRule::protected_production().unwrap());
    let ah = audit.handle();
    let (r, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        p,
        Box::new(audit),
        span,
        y,
        cfg,
        out,
        atol,
    )
    .unwrap();
    let a = ah.snapshot();
    (
        from_client(r, sh.snapshot(), c),
        json!({"checks":a.checks,"failures":a.failures,"max_ratio":a.max_ratio,"jvp_calls":a.jvp_calls}),
    )
}
use std::sync::Mutex;
use vigilode::spatial::{DiffusionGrid, SeparableStages, autonomous_mol_problem};
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, VigilODE};
fn cb(e: rodas5p_core::CoreError) -> CallbackError {
    match e {
        rodas5p_core::CoreError::NonFinite(s) => CallbackError::Recoverable(s),
        _ => CallbackError::Fatal(e.to_string()),
    }
}
fn band_problem(op: Arc<dyn MolOperator>) -> Problem {
    let n = op.dimension();
    let (l, u) = op.structure().bandwidth();
    assert!(l <= 1 && u <= 1);
    let rhs = op.clone();
    let vals = Mutex::new(vec![0.; op.structure().pattern().nnz()]);
    Problem::new(n, move |t, y, o| rhs.apply_into(t, y, o).map_err(cb))
        .jacobian(Jacobian::banded(l, u, move |t, y, o| {
            let mut v = vals
                .lock()
                .map_err(|_| CallbackError::Fatal("coefficient scratch lock".into()))?;
            op.jacobian_values_into(t, y, &mut v).map_err(cb)?;
            let p = op.structure().pattern();
            let w = l + u + 1;
            if o.len() != n * w {
                return Err(CallbackError::Fatal("band shape".into()));
            }
            o.fill(0.);
            for j in 0..n {
                for k in p.col_ptr()[j]..p.col_ptr()[j + 1] {
                    let i = p.row_idx()[k];
                    let z = (j as isize + l as isize - i as isize) as usize;
                    if z >= w {
                        return Err(CallbackError::Fatal("source outside band".into()));
                    }
                    o[i * w + z] += v[k];
                }
            }
            Ok(())
        }))
        .autonomous()
}
fn is_sep(c: &Value, o: &dyn MolOperator) -> bool {
    o.structure().is_linear()
        && (c.get("radius").is_some()
            || (ints(c, "cells").len() >= 2
                && c["bc"]
                    .as_array()
                    .is_some_and(|v| v.iter().all(|x| x == "P"))))
}
fn eligible_band(c: &Value, o: &dyn MolOperator) -> bool {
    ints(c, "cells").len() == 1
        && o.structure().species() == 1
        && o.structure().bandwidth().0 <= 1
        && o.structure().bandwidth().1 <= 1
        && c["bc"][0] != "P"
}
fn select(c: &Value, o: &dyn MolOperator) -> &'static str {
    if ints(c, "cells").len() == 1 {
        "AD"
    } else if is_sep(c, o) {
        "FFT"
    } else {
        "AQ"
    }
}
fn stages(c: &Value) -> SeparableStages {
    let n = ints(c, "cells");
    let d = floats(c, "D");
    if c.get("radius").is_some() {
        return DiffusionGrid::sphere(n[0], n[1], c["radius"].as_f64().unwrap(), d[0])
            .unwrap()
            .separable_stages(0.)
            .unwrap();
    }
    let l = floats(c, "lengths");
    match n.len() {
        2 => DiffusionGrid::periodic_box::<2>(
            n.try_into().unwrap(),
            l.try_into().unwrap(),
            d.try_into().unwrap(),
        )
        .unwrap()
        .separable_stages(0.)
        .unwrap(),
        3 => DiffusionGrid::periodic_box::<3>(
            n.try_into().unwrap(),
            l.try_into().unwrap(),
            d.try_into().unwrap(),
        )
        .unwrap()
        .separable_stages(0.)
        .unwrap(),
        _ => unreachable!(),
    }
}

use vigilode::release_endpoint::ReleaseEndpoint;
use vigilode::release_mol::{MolEndpointOutcome, MolEndpointRoute, MolEndpointSource};
fn key(route: MolEndpointRoute) -> &'static str {
    match route {
        MolEndpointRoute::Band => "BAND",
        MolEndpointRoute::Fourier => "FFT",
        MolEndpointRoute::LineDirect => "AD",
        MolEndpointRoute::LineMinBound => "AQ",
        MolEndpointRoute::Unpreconditioned => "C0",
        MolEndpointRoute::MatrixFree => "P1",
    }
}
fn facade_row(r: vigilode::Solution, tf: f64, c: &Value) -> Value {
    let ok = r.is_success() && r.t.last() == Some(&tf);
    json!({"success":ok,"final_time":r.t.last(),"error":ok.then(||error(r.final_state().unwrap(),&floats(c,"reference"))),"attempts":r.stats.attempts,"accepted":r.stats.accepted_steps,"rejected":r.stats.rejected_steps,"work":WorkCounters::from(&r.stats.counters),"state":r.final_state()})
}
fn native_row(r: Run) -> Value {
    let mut v = r.row;
    v["state"] = json!(r.state);
    v
}
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let d: Value = serde_json::from_str(&std::fs::read_to_string(arg).unwrap()).unwrap();
    let (z, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(z);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    for c in d["cases"].as_array().unwrap() {
        let o = op(c);
        let p = mol::ode_problem(o.clone()).unwrap();
        let y = floats(c, "y0");
        let v = floats(c, "direction");
        let n = y.len();
        let tf = c["tf"].as_f64().unwrap();
        let span = (0., tf);
        let out = OutputSchedule::new(vec![0., tf]).unwrap();
        let mut a = vec![0.; n];
        let mut w = WorkCounters::default();
        p.eval_rhs_into(0., &y, &mut a, &mut w).unwrap();
        assert!(normdiff(&a, &floats(c, "rhs0")) <= 1e-12);
        p.jvp_callback().unwrap()(0., &y, &v, &mut a).unwrap();
        assert!(normdiff(&a, &floats(c, "jvp0")) <= 1e-12);
        assert!(normdiff(o.structure().weights(), &floats(c, "weights")) <= 1e-12);
        let mut arms = vec!["P1", "AQ", "AD", "C0", "RELEASE"];
        if is_sep(c, o.as_ref()) {
            arms.push("FFT");
        }
        if eligible_band(c, o.as_ref()) {
            arms.push("BAND");
        }
        for tol in [1e-3, 1e-5, 1e-7, 1e-9] {
            let cfg = AdaptiveStepConfig {
                rtol: tol,
                atol: tol * 1e-3,
                initial_step: 0.02,
                max_attempts: 10000,
                ..Default::default()
            };
            let at = vec![cfg.atol; n];
            let opts = Options {
                rtol: tol,
                atol: Atol::Scalar(cfg.atol),
                h0: cfg.initial_step,
                max_steps: cfg.max_attempts,
                ..Default::default()
            };
            let mut prev: Vec<Option<Value>> = vec![None; arms.len()];
            let mut chosen = "unresolved";
            for rep in 0..3 {
                for k in 0..arms.len() {
                    let j = (k + rep) % arms.len();
                    let arm = arms[j];
                    let st = Instant::now();
                    let r = match arm {
                        "RELEASE" => {
                            match ReleaseEndpoint::solve_mol(make_source(c), span, &y, &opts) {
                                Ok(r) => {
                                    chosen = key(r.route());
                                    match r {
                                        MolEndpointOutcome::Facade { solution, .. } => {
                                            facade_row(solution, tf, c)
                                        }
                                        MolEndpointOutcome::Client {
                                            integration,
                                            stages,
                                            ..
                                        } => native_row(from_client(integration, stages, c)),
                                        MolEndpointOutcome::MatrixFree(r) => {
                                            json!({"success":r.observed.success,"final_time":r.observed.t.last(),"error":error(r.observed.y.last().unwrap(),&floats(c,"reference")),"work":r.observed.counters,"attempts":r.attempts,"state":r.observed.y.last()})
                                        }
                                    }
                                }
                                Err(e) => {
                                    json!({"success":false,"error":null,"message":e.to_string()})
                                }
                            }
                        }
                        "P1" => {
                            let mut ws = work(&p, "P1", true);
                            let r = ws.integrate_observed(&p, span, &y, &cfg, &out).unwrap();
                            native_row(from_p1(r, &ws, c))
                        }
                        "FFT" | "BAND" => {
                            let pp = if arm == "BAND" {
                                band_problem(o.clone())
                            } else {
                                autonomous_mol_problem(o.clone())
                            };
                            let r = if arm == "BAND" {
                                Rodas5p::solve(&pp, span, &y, &opts)
                            } else {
                                let ss = stages(c);
                                VigilODE::solve_separable(&pp, span, &y, &opts, &ss)
                            };
                            match r {
                                Ok(r) => facade_row(r, tf, c),
                                Err(e) => {
                                    json!({"success":false,"error":null,"message":e.to_string()})
                                }
                            }
                        }
                        _ => native_row(solve_client(
                            &p,
                            client(o.clone(), arm),
                            span,
                            &y,
                            &cfg,
                            &out,
                            &at,
                            c,
                        )),
                    };
                    let ns = st.elapsed().as_nanos() as u64;
                    let parity = prev[j].as_ref().map(|v| v == &r);
                    if prev[j].is_none() {
                        prev[j] = Some(r.clone());
                    }
                    println!(
                        "VR5C_MOL {}",
                        json!({"case":c["id"],"arm":arm,"route":if arm=="RELEASE"{chosen}else{arm},"rtol":tol,"rep":rep,"ns":ns,"result":r,"parity":parity})
                    );
                }
            }
            if matches!(chosen, "AD" | "AQ" | "C0") {
                let (r, a) =
                    audit_client(&p, client(o.clone(), chosen), span, &y, &cfg, &out, &at, c);
                let row = native_row(r);
                let i = arms.iter().position(|a| *a == "RELEASE").unwrap();
                let main = prev[i].as_ref().unwrap();
                println!(
                    "VR5C_AUDIT {}",
                    json!({"case":c["id"],"route":chosen,"rtol":tol,"audit":a,"state_work_parity":row["state"]==main["state"]&&row["work"]==main["work"]})
                );
            }
        }
    }
}
