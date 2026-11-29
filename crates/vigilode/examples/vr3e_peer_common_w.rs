//! VR3E: immutable peer tables and actual common-W diagnostic. No production route.
use rodas5p_core::{
    ApplyCategory, ClosureOperator, CoreError, CoreResult, IdentityPreconditioner, LinearOperator,
    OperatorApplicationWork, WorkCounters, apply_counted, next_operator_token, safe_l2, sha256_hex,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, OutputSchedule, ParallelExecution, Rodas5pMfFastResult, Rodas5pMfFastWorkspace,
    RoutingOptions, raw_absolute_residual_budget,
};
use rodas5p_krylov::{
    BlockGmresConfig, GmresConfig, ResidualAccounting, SeededGmresConfig, StagedGmresWorkspace,
    solve_block_gmres, solve_seeded_gmres,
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
#[allow(dead_code)]
mod bank {
    include!("../../../docs/vigilode_vr3e_peer_modal_mutations_20261129/STATIC_TABLES.rs");
}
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
struct W<'a> {
    p: &'a OdeProblem,
    t: f64,
    y: &'a [f64],
    hg: f64,
    token: u64,
}
impl LinearOperator for W<'_> {
    fn dimension(&self) -> usize {
        self.y.len()
    }
    fn token(&self) -> u64 {
        self.token
    }
    fn application_work(&self) -> OperatorApplicationWork {
        OperatorApplicationWork {
            jvp_calls: 1,
            jvp_vectors: 1,
            ..Default::default()
        }
    }
    fn apply(&self, x: &[f64], o: &mut [f64]) -> CoreResult<()> {
        self.p.jvp_callback().expect("validated JVP")(self.t, self.y, x, o)?;
        for (v, a) in o.iter_mut().zip(x) {
            *v = *a - self.hg * *v;
        }
        if o.iter().all(|x| x.is_finite()) {
            Ok(())
        } else {
            Err(CoreError::NonFinite("W output".into()))
        }
    }
    fn apply_with_work(
        &self,
        x: &[f64],
        o: &mut [f64],
        w: &mut OperatorApplicationWork,
    ) -> CoreResult<()> {
        w.accumulate(self.application_work());
        self.apply(x, o)
    }
}
fn tables() -> [&'static bank::StaticTable; 6] {
    [
        &bank::P6B,
        &bank::P6C,
        &bank::R110,
        &bank::M1,
        &bank::M2,
        &bank::SC1,
    ]
}
fn verify_table(tab: &bank::StaticTable) {
    let mut bytes = Vec::new();
    for v in std::iter::once(&tab.gamma)
        .chain(tab.nodes.iter())
        .chain(tab.banks.iter().flatten().flatten())
    {
        bytes.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    assert_eq!(sha256_hex(&bytes), tab.digest);
}
fn config(g: f64) -> GmresConfig {
    let lin = RoutingOptions::default().matrix_free;
    GmresConfig {
        restart: lin.restart,
        max_arnoldi: lin.maxiter.max(lin.restart),
        rtol: lin.rtol,
        atol: raw_absolute_residual_budget(lin.atol, g).unwrap(),
    }
}
#[repr(align(64))]
struct Lane {
    solver: StagedGmresWorkspace,
    rhs: Vec<f64>,
    u: Vec<f64>,
    theta: Vec<f64>,
    work: WorkCounters,
    err: Option<CoreError>,
}
impl Lane {
    fn new(n: usize, cfg: &GmresConfig) -> Self {
        let mut s = Self {
            solver: Default::default(),
            rhs: vec![0.; n],
            u: vec![0.; n],
            theta: vec![0.; n],
            work: Default::default(),
            err: None,
        };
        let id = ClosureOperator::new(n, |x, y| {
            y.copy_from_slice(x);
            Ok(())
        });
        s.solver
            .solve_column_tested_into(
                &id,
                &s.rhs,
                None,
                cfg,
                cfg.restart,
                ResidualAccounting::RecomputeFinal,
                &mut s.u,
                &mut s.work,
                None,
            )
            .unwrap();
        s.work = Default::default();
        s
    }
}
#[derive(Clone, Copy, Default, Debug, serde::Serialize, PartialEq)]
struct Audit {
    raw_checks: u64,
    raw_violations: u64,
    raw_max: f64,
    anchor_checks: u64,
    anchor_violations: u64,
    anchor_max: f64,
    rounded_anchor_violations: u64,
    rounded_anchor_max: f64,
}
struct Peer {
    tab: &'static bank::StaticTable,
    cfg: GmresConfig,
    exec: ParallelExecution,
    lanes: [Lane; 6],
    y: [Vec<f64>; 6],
    f: [Vec<f64>; 6],
    yn: [Vec<f64>; 6],
    fnn: [Vec<f64>; 6],
    scratch: Vec<f64>,
    aux: Vec<f64>,
    audit: Audit,
    completed: usize,
    attempted_stages: u64,
}
impl Peer {
    fn new(
        p: &OdeProblem,
        tab: &'static bank::StaticTable,
        threads: usize,
        y: [Vec<f64>; 6],
        times: &[f64; 6],
        w: &mut WorkCounters,
    ) -> CoreResult<Self> {
        verify_table(tab);
        let n = p.dimension;
        let cfg = config(tab.gamma);
        let mut f = std::array::from_fn(|_| vec![0.; n]);
        for i in 0..6 {
            p.eval_rhs_into(times[i], &y[i], &mut f[i], w)?;
        }
        Ok(Self {
            tab,
            cfg: cfg.clone(),
            exec: ParallelExecution::rayon(threads)?,
            lanes: std::array::from_fn(|_| Lane::new(n, &cfg)),
            y,
            f,
            yn: std::array::from_fn(|_| vec![0.; n]),
            fnn: std::array::from_fn(|_| vec![0.; n]),
            scratch: vec![0.; n],
            aux: vec![0.; n],
            audit: Default::default(),
            completed: 0,
            attempted_stages: 0,
        })
    }
    fn prepare(&mut self, h: f64, bank_index: usize) {
        let [th, a, hh] = &self.tab.banks[bank_index];
        let anchor = &self.y[5];
        for (i, l) in self.lanes.iter_mut().enumerate() {
            l.rhs.fill(0.);
            l.theta.fill(0.);
            for j in 0..6 {
                for k in 0..anchor.len() {
                    let d = self.y[j][k] - anchor[k];
                    l.theta[k] += th[6 * i + j] * d;
                    l.rhs[k] += hh[6 * i + j] * d + h * a[6 * i + j] * self.f[j][k];
                }
            }
        }
    }
    fn step(
        &mut self,
        p: &OdeProblem,
        t: f64,
        h: f64,
        bank_index: usize,
        w: &mut WorkCounters,
        audit: bool,
    ) -> CoreResult<()> {
        self.prepare(h, bank_index);
        let anchor = &self.y[5];
        let op = W {
            p,
            t,
            y: anchor,
            hg: h * self.tab.gamma,
            token: next_operator_token(),
        };
        let cfg = &self.cfg;
        self.attempted_stages += 6;
        self.exec
            .try_for_each_ordered_mut(&[0usize, 1, 2, 3, 4, 5], &mut self.lanes, |_, l| {
                l.work = Default::default();
                l.err = l
                    .solver
                    .solve_column_tested_into(
                        &op,
                        &l.rhs,
                        None,
                        cfg,
                        cfg.restart,
                        ResidualAccounting::RecomputeFinal,
                        &mut l.u,
                        &mut l.work,
                        None,
                    )
                    .err();
                Ok(())
            })?;
        let mut failure = None;
        for l in &mut self.lanes {
            w.accumulate(l.work);
            if let Some(e) = l.err.take() {
                if failure.is_none() || matches!(e, CoreError::FatalCallback(_)) {
                    failure = Some(e)
                }
            }
        }
        if let Some(e) = failure {
            return Err(e);
        }
        for i in 0..6 {
            let l = &self.lanes[i];
            for k in 0..anchor.len() {
                self.yn[i][k] = anchor[k] + (l.theta[k] + l.u[k]);
            }
            if !self.yn[i].iter().all(|x| x.is_finite() && x.abs() <= 1e100) {
                return Err(CoreError::NonFinite("peer stage magnitude".into()));
            }
            if audit {
                // Raw target and the original anchored peer equation, independently formed.
                op.apply(&l.u, &mut self.scratch)?;
                for k in 0..anchor.len() {
                    self.scratch[k] = l.rhs[k] - self.scratch[k];
                }
                let tau = cfg.atol.max(cfg.rtol * safe_l2(&l.rhs));
                let norm = safe_l2(&self.scratch);
                self.audit.raw_checks += 1;
                if norm > tau || !norm.is_finite() {
                    self.audit.raw_violations += 1
                }
                self.audit.raw_max = self.audit.raw_max.max(norm / tau);
                p.jvp_callback().unwrap()(t, anchor, &l.theta, &mut self.scratch)?;
                let [th, a, hh] = &self.tab.banks[bank_index];
                for k in 0..anchor.len() {
                    let mut b = 0.;
                    let mut hf = 0.;
                    for j in 0..6 {
                        b += (th[6 * i + j] + hh[6 * i + j]) * (self.y[j][k] - anchor[k]);
                        hf += h * a[6 * i + j] * self.f[j][k];
                    }
                    self.aux[k] = b + hf - op.hg * self.scratch[k];
                    self.scratch[k] = l.theta[k] + l.u[k];
                }
                // original equation, algebraically assembled increment and actual stored-state increment
                let tau0 = cfg.atol.max(cfg.rtol * safe_l2(&self.aux));
                let mut jout = vec![0.; anchor.len()]; // audit-only, outside timing/allocation probe
                op.apply(&self.scratch, &mut jout)?;
                for k in 0..anchor.len() {
                    jout[k] = self.aux[k] - jout[k];
                }
                let e = safe_l2(&jout) / tau0;
                self.audit.anchor_checks += 1;
                self.audit.anchor_max = self.audit.anchor_max.max(e);
                if !e.is_finite() || e > 1. {
                    self.audit.anchor_violations += 1
                }
                for k in 0..anchor.len() {
                    self.scratch[k] = self.yn[i][k] - anchor[k];
                }
                op.apply(&self.scratch, &mut jout)?;
                for k in 0..anchor.len() {
                    jout[k] = self.aux[k] - jout[k];
                }
                let e = safe_l2(&jout) / tau0;
                self.audit.rounded_anchor_max = self.audit.rounded_anchor_max.max(e);
                if !e.is_finite() || e > 1. {
                    self.audit.rounded_anchor_violations += 1
                }
            }
        }
        for i in 0..6 {
            p.eval_rhs_into(t + h * self.tab.nodes[i], &self.yn[i], &mut self.fnn[i], w)?;
        }
        std::mem::swap(&mut self.y, &mut self.yn);
        std::mem::swap(&mut self.f, &mut self.fnn);
        self.completed += 1;
        w.accepted_steps += 1;
        Ok(())
    }
}
fn starter(
    p: &OdeProblem,
    y: &[f64],
    h: f64,
    tab: &bank::StaticTable,
    w: &mut WorkCounters,
) -> CoreResult<([Vec<f64>; 6], [f64; 6], usize)> {
    let times = tab.nodes.map(|c| h * (1. + c));
    let cfg = AdaptiveStepConfig {
        rtol: 1e-11,
        atol: 1e-14,
        initial_step: (h / 2.).min(0.02),
        max_attempts: 10000,
        ..Default::default()
    };
    let mut ws = work(p, "P1", true);
    let out = OutputSchedule::new(times.to_vec())?;
    let r = ws.integrate_observed(p, (0., 2. * h), y, &cfg, &out)?;
    w.accumulate(r.observed.counters);
    if !r.observed.success || r.observed.y.len() != 6 {
        return Err(CoreError::InvalidInput(
            "actual P1 starter incomplete".into(),
        ));
    }
    let a: [Vec<f64>; 6] = r
        .observed
        .y
        .try_into()
        .map_err(|_| CoreError::Dimension("starter history shape".into()))?;
    Ok((a, times, r.attempts))
}
#[derive(Clone)]
struct Run {
    state: Vec<f64>,
    w: WorkCounters,
    row: Value,
}
fn result(
    c: &Value,
    y: Vec<f64>,
    t: f64,
    ok: bool,
    w: WorkCounters,
    details: Value,
    stop: Option<String>,
) -> Run {
    let tf = c["tf"].as_f64().unwrap();
    let success =
        ok && (t - tf).abs() <= 64. * f64::EPSILON * tf.max(1.) && y.iter().all(|x| x.is_finite());
    let e = success.then(|| error(&y, &floats(c, "reference")));
    Run {
        state: y,
        w,
        row: json!({"success":success,"final_time":t,"error":e,"work":w,"detail":details,"stop":stop}),
    }
}
fn run_peer(
    p: &OdeProblem,
    c: &Value,
    y: &[f64],
    tab: &'static bank::StaticTable,
    n: usize,
    threads: usize,
    audit: bool,
) -> (Run, Audit, Option<Value>) {
    let tf = c["tf"].as_f64().unwrap();
    let h = tf / n as f64;
    let mut w = WorkCounters::default();
    let (hist, times, starter_attempts) = match starter(p, y, h, tab, &mut w) {
        Ok(x) => x,
        Err(e) => {
            return (
                result(
                    c,
                    y.to_vec(),
                    0.,
                    false,
                    w,
                    json!({"starter_failed":true}),
                    Some(e.to_string()),
                ),
                Default::default(),
                None,
            );
        }
    };
    let starter_work = w;
    let mut peer = Peer::new(p, tab, threads, hist, &times, &mut w).unwrap();
    let mut t = 2. * h;
    let mut stop = None;
    let mut alloc = None;
    for k in 2..n {
        if audit && k == 3 {
            let (r, a) = measure(|| peer.step(p, t, h, 3, &mut w, false)); // warm attempt only, independent audit skipped for this probe
            alloc = Some(json!({"allocation":a,"success":r.is_ok()}));
            match r {
                Ok(()) => t = (k + 1) as f64 * h,
                Err(e) => {
                    stop = Some(e.to_string());
                    break;
                }
            }
        } else {
            match peer.step(p, t, h, 3, &mut w, audit) {
                Ok(()) => t = (k + 1) as f64 * h,
                Err(e) => {
                    stop = Some(e.to_string());
                    break;
                }
            }
        }
    }
    (
        result(
            c,
            peer.y[5].clone(),
            t,
            stop.is_none() && peer.completed == n - 2,
            w,
            json!({"starter_work":starter_work,"starter_attempts":starter_attempts,"peer_steps":peer.completed,"attempted_stages":peer.attempted_stages,"depth":1}),
            stop,
        ),
        peer.audit,
        alloc,
    )
}
fn baseline(p: &OdeProblem, c: &Value, y: &[f64], a: &str, tol: f64) -> Run {
    let tf = c["tf"].as_f64().unwrap();
    let cfg = AdaptiveStepConfig {
        rtol: tol,
        atol: tol * 1e-3,
        initial_step: 0.02,
        max_attempts: 1000,
        ..Default::default()
    };
    let out = OutputSchedule::new(vec![0., tf]).unwrap();
    let mut ws = work(p, a, true);
    let r = ws.integrate_observed(p, (0., tf), y, &cfg, &out).unwrap();
    result(
        c,
        state(&r).to_vec(),
        *r.observed.t.last().unwrap(),
        r.observed.success,
        r.observed.counters,
        json!({"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps}),
        Some(r.observed.message),
    )
}
fn same(a: &Run, b: &Run) -> bool {
    exact_bits(&a.state, &b.state) && a.w == b.w && a.row == b.row
}
fn check_batch(op: &W, rhs: &[Vec<f64>], x: &[Vec<f64>], cfg: &GmresConfig) -> (usize, f64) {
    let mut v = vec![0.; op.dimension()];
    let mut bad = 0;
    let mut mx = 0.0_f64;
    for (b, u) in rhs.iter().zip(x) {
        op.apply(u, &mut v).unwrap();
        for (r, b) in v.iter_mut().zip(b) {
            *r = *b - *r;
        }
        let q = safe_l2(&v) / cfg.atol.max(cfg.rtol * safe_l2(b));
        if q > 1. || !q.is_finite() {
            bad += 1
        }
        mx = mx.max(q);
    }
    (bad, mx)
}
fn independent(
    op: &W,
    rhs: &[Vec<f64>],
    cfg: &GmresConfig,
    w: &mut WorkCounters,
) -> CoreResult<Vec<Vec<f64>>> {
    let mut solver = StagedGmresWorkspace::default();
    let mut out = vec![vec![0.; op.dimension()]; rhs.len()];
    for (b, x) in rhs.iter().zip(&mut out) {
        solver.solve_column_tested_into(
            op,
            b,
            None,
            cfg,
            cfg.restart,
            ResidualAccounting::RecomputeFinal,
            x,
            w,
            None,
        )?;
    }
    Ok(out)
}
fn proj(
    op: &W,
    rhs: &[Vec<f64>],
    cfg: &GmresConfig,
    w: &mut WorkCounters,
) -> CoreResult<Vec<Vec<f64>>> {
    let n = op.dimension();
    let m = rhs.len();
    let mut solver = StagedGmresWorkspace::default();
    let mut out = vec![vec![0.; n]; m];
    let mut order = (0..m).collect::<Vec<_>>();
    order.sort_by(|&i, &j| {
        safe_l2(&rhs[j])
            .total_cmp(&safe_l2(&rhs[i]))
            .then(i.cmp(&j))
    });
    let (mut c, mut x) = (
        Vec::<Vec<f64>>::with_capacity(m),
        Vec::<Vec<f64>>::with_capacity(m),
    );
    let mut guess = vec![0.; n];
    let mut r = vec![0.; n];
    let mut image = vec![0.; n];
    let mut pair = vec![0.; n];
    for i in order {
        guess.fill(0.);
        r.copy_from_slice(&rhs[i]);
        for (q, v) in c.iter().zip(&x) {
            let a = q.iter().zip(&rhs[i]).map(|(a, b)| a * b).sum::<f64>();
            w.orthogonalization_inner_products += 1;
            w.orthogonalization_vector_updates += 2;
            for k in 0..n {
                guess[k] += a * v[k];
                r[k] -= a * q[k];
            }
        }
        let start = if safe_l2(&r) < 0.9 * safe_l2(&rhs[i]) {
            Some(guess.as_slice())
        } else {
            None
        };
        solver.solve_column_tested_into(
            op,
            &rhs[i],
            start,
            cfg,
            cfg.restart,
            ResidualAccounting::RecomputeFinal,
            &mut out[i],
            w,
            None,
        )?;
        apply_counted(op, &out[i], &mut image, w, ApplyCategory::Refresh)?;
        pair.copy_from_slice(&out[i]);
        let orig = safe_l2(&image);
        for _ in 0..2 {
            for (q, v) in c.iter().zip(&x) {
                let a = q.iter().zip(&image).map(|(a, b)| a * b).sum::<f64>();
                w.orthogonalization_inner_products += 1;
                w.orthogonalization_vector_updates += 2;
                for k in 0..n {
                    image[k] -= a * q[k];
                    pair[k] -= a * v[k];
                }
            }
        }
        let norm = safe_l2(&image);
        if norm > 64. * f64::EPSILON * orig && norm > 0. {
            for k in 0..n {
                image[k] /= norm;
                pair[k] /= norm;
            }
            c.push(image.clone());
            x.push(pair.clone());
        }
    }
    Ok(out)
}
fn batch_diag(p: &OdeProblem, c: &Value, peer: &mut Peer, t: f64, h: f64, n: usize, k: usize) {
    peer.prepare(h, 3);
    let rhs = peer.lanes.iter().map(|l| l.rhs.clone()).collect::<Vec<_>>();
    let op = W {
        p,
        t,
        y: &peer.y[5],
        hg: h * peer.tab.gamma,
        token: next_operator_token(),
    };
    let pc = IdentityPreconditioner::new(p.dimension);
    let cfg = &peer.cfg;
    for a in ["IND", "BLOCK", "SEED", "PROJ"] {
        for rep in 0..3 {
            let mut w = WorkCounters::default();
            let start = Instant::now();
            let (res, alloc) = measure(|| match a {
                "IND" => independent(&op, &rhs, cfg, &mut w),
                "BLOCK" => solve_block_gmres(
                    &op,
                    &pc,
                    &rhs,
                    &BlockGmresConfig {
                        max_basis: 200,
                        rtol: cfg.rtol,
                        atol: cfg.atol,
                        rank_tolerance: 1e-12,
                    },
                    &mut w,
                )
                .map(|r| r.solutions),
                "SEED" => solve_seeded_gmres(
                    &op,
                    &pc,
                    &rhs,
                    &SeededGmresConfig {
                        shared_basis: 12,
                        restart: cfg.restart,
                        max_arnoldi: cfg.max_arnoldi,
                        rtol: cfg.rtol,
                        atol: cfg.atol,
                        rank_tolerance: 1e-12,
                    },
                    &mut w,
                )
                .map(|r| r.solutions),
                _ => proj(&op, &rhs, cfg, &mut w),
            });
            let ns = start.elapsed().as_nanos() as u64;
            let (ok, bad, mx, stop) = match res {
                Ok(x) => {
                    let (b, m) = check_batch(&op, &rhs, &x, cfg);
                    (b == 0, b, m, None)
                }
                Err(e) => (false, 0, 0., Some(e.to_string())),
            };
            println!(
                "VR3E_BATCH {}",
                json!({"case":c["id"],"table":peer.tab.id,"N":n,"step":k,"arm":a,"rep":rep,"ns":ns,"success":ok,"violations":bad,"ratio":mx,"work":w,"allocation":alloc,"stop":stop})
            );
        }
    }
}
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let mode = std::env::args().nth(2).unwrap_or("main".into());
    let data: Value = serde_json::from_str(&std::fs::read_to_string(arg).unwrap()).unwrap();
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    println!("VR3E_CONTROL {}", ctl);
    for tab in tables() {
        verify_table(tab);
    }
    for c in data["cases"].as_array().unwrap() {
        let p = problem(c);
        let y = floats(c, "y0");
        let dir = floats(c, "direction");
        let mut v = vec![0.; y.len()];
        let mut w = WorkCounters::default();
        p.eval_rhs_into(0., &y, &mut v, &mut w).unwrap();
        let rhs = normdiff(&v, &floats(c, "rhs0"));
        p.jvp_callback().unwrap()(0., &y, &dir, &mut v).unwrap();
        let jvp = normdiff(&v, &floats(c, "jvp0"));
        assert!(rhs <= 1e-12 && jvp <= 1e-12);
        println!(
            "VR3E_SOURCE {}",
            json!({"case":c["id"],"rhs":rhs,"jvp":jvp})
        );
        if mode == "batch" {
            for tab in [&bank::M1, &bank::SC1] {
                for n in [32, 128] {
                    let tf = c["tf"].as_f64().unwrap();
                    let h = tf / n as f64;
                    let mut w = WorkCounters::default();
                    if let Ok((hist, times, _)) = starter(&p, &y, h, tab, &mut w) {
                        let mut peer = Peer::new(&p, tab, 1, hist, &times, &mut w).unwrap();
                        for k in 2..=7 {
                            let t = k as f64 * h;
                            if k == 2 || k == 7 {
                                batch_diag(&p, c, &mut peer, t, h, n, k);
                            }
                            if peer.step(&p, t, h, 3, &mut w, false).is_err() {
                                break;
                            }
                        }
                    }
                }
            }
            continue;
        }
        for tol in [1e-3, 1e-5, 1e-7, 1e-9] {
            for a in ["S", "P1"] {
                let mut base = None;
                for rep in 0..3 {
                    let t = Instant::now();
                    let r = baseline(&p, c, &y, a, tol);
                    let ns = t.elapsed().as_nanos() as u64;
                    let parity = base.as_ref().map(|x| same(x, &r));
                    if base.is_none() {
                        base = Some(r.clone());
                    }
                    println!(
                        "VR3E_BASE {}",
                        json!({"case":c["id"],"arm":a,"rtol":tol,"rep":rep,"ns":ns,"parity":parity,"result":r.row})
                    );
                }
            }
        }
        for n in [16, 32, 64, 128] {
            for tab in tables() {
                let mut serial = None;
                for threads in if tab.id == "M1" || tab.id == "SC1" {
                    vec![1, 3]
                } else {
                    vec![1]
                } {
                    let mut base = None;
                    for rep in 0..3 {
                        let t = Instant::now();
                        let (r, _, _) = run_peer(&p, c, &y, tab, n, threads, false);
                        let ns = t.elapsed().as_nanos() as u64;
                        let parity = base.as_ref().map(|x| same(x, &r));
                        if base.is_none() {
                            base = Some(r.clone());
                        }
                        println!(
                            "VR3E_RUN {}",
                            json!({"case":c["id"],"table":tab.id,"N":n,"threads":threads,"rep":rep,"ns":ns,"parity":parity,"result":r.row})
                        );
                    }
                    let b = base.unwrap();
                    let (r, a, alloc) = run_peer(&p, c, &y, tab, n, threads, true);
                    println!(
                        "VR3E_AUDIT {}",
                        json!({"case":c["id"],"table":tab.id,"N":n,"threads":threads,"parity":same(&b,&r),"audit":a,"alloc":alloc,"result_success":r.row["success"]})
                    );
                    if threads == 1 {
                        serial = Some(b);
                    } else {
                        println!(
                            "VR3E_THREAD {}",
                            json!({"case":c["id"],"table":tab.id,"N":n,"same":same(serial.as_ref().unwrap(),&b)})
                        );
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_tables_and_anchored_scalar_recurrence() {
        for tab in tables() {
            verify_table(tab);
        }
        let t = rodas5p_integrators::ppsw1::tableau(1.).unwrap();
        let [th, a, h] = &bank::P6B.banks[3];
        for i in 0..6 {
            for j in 0..6 {
                assert!((th[i * 6 + j] + h[i * 6 + j] - t.b_matrix[i][j]).abs() < 1e-10);
                assert!((a[i * 6 + j] - t.a_matrix[i][j]).abs() < 1e-10);
            }
        }
        let tab = &bank::M1;
        let [th, a, h] = &tab.banks[3];
        let old = [1.2, 1.1, 1., 0.9, 0.8, 0.7];
        let z = -0.1_f64;
        let gamma = tab.gamma;
        let anchor = old[5];
        for i in 0..6 {
            let mut direct = 0.;
            let mut td = 0.;
            let mut r = 0.;
            for j in 0..6 {
                direct +=
                    (th[i * 6 + j] + h[i * 6 + j] + z * (a[i * 6 + j] - gamma * th[i * 6 + j]))
                        * old[j];
                td += th[i * 6 + j] * (old[j] - anchor);
                r += h[i * 6 + j] * (old[j] - anchor) + z * a[i * 6 + j] * old[j];
            }
            assert!(
                (direct / (1. - gamma * z) - (anchor + td + r / (1. - gamma * z))).abs() < 1e-12
            );
        }
    }
}
