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

fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let data: Value = serde_json::from_str(&std::fs::read_to_string(arg).unwrap()).unwrap();
    for c in data["cases"].as_array().unwrap() {
        let o = op(c);
        let p = mol::ode_problem(o.clone()).unwrap();
        let y = floats(c, "y0");
        let tf = c["tf"].as_f64().unwrap();
        let span = (0., tf);
        let out = OutputSchedule::new(vec![0., tf]).unwrap();
        for (tol, cap) in [
            (1e-3, false),
            (1e-5, false),
            (1e-7, false),
            (1e-9, false),
            (1e-3, true),
        ] {
            let mut cfg = AdaptiveStepConfig {
                rtol: tol,
                atol: tol * 1e-3,
                initial_step: 0.02,
                max_attempts: 10000,
                ..Default::default()
            };
            if cap {
                cfg.initial_step = 0.005;
                cfg.max_step = 0.005;
            }
            let atol = vec![cfg.atol; y.len()];
            let t = Instant::now();
            let a = solve_client(&p, client(o.clone(), "AD"), span, &y, &cfg, &out, &atol, c);
            let ta = t.elapsed().as_nanos() as u64;
            let t = Instant::now();
            let b = solve_client(&p, client(o.clone(), "AR"), span, &y, &cfg, &out, &atol, c);
            let tb = t.elapsed().as_nanos() as u64;
            let (aa, au) =
                audit_client(&p, client(o.clone(), "AD"), span, &y, &cfg, &out, &atol, c);
            let (bb, bu) =
                audit_client(&p, client(o.clone(), "AR"), span, &y, &cfg, &out, &atol, c);
            let fa = a.work.direct_factorizations;
            let fb = b.work.direct_factorizations;
            let mut wa = a.work;
            let mut wb = b.work;
            wa.direct_factorizations = 0;
            wb.direct_factorizations = 0;
            let saved = fa.checked_sub(fb);
            let reported = b.row["client_stats"]["line_factor_reuses"]
                .as_u64()
                .unwrap();
            let bits = exact_bits(&a.state, &b.state);
            let ok = a.row["success"] == true
                && b.row["success"] == true
                && a.row["attempts"] == b.row["attempts"]
                && a.row["accepted"] == b.row["accepted"]
                && a.row["rejected"] == b.row["rejected"]
                && bits
                && wa == wb
                && saved == Some(reported)
                && same(&a, &aa)
                && same(&b, &bb)
                && au["failures"] == 0
                && bu["failures"] == 0;
            println!(
                "VR2C_CACHE {}",
                json!({"case":c["id"],"rtol":tol,"cap":cap,"verified":ok,"state_bit_identity":bits,"nonfactor_counters_identity":wa==wb,"AD_factors":fa,"AR_factors":fb,"reuses":reported,"AD_ns":ta,"AR_ns":tb,"AD":a.row,"AR":b.row,"AD_audit":au,"AR_audit":bu})
            );
            assert!(ok);
        }
    }
}
