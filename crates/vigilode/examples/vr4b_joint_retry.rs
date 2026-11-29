//! Native trajectory defect transport research. Represented semidiscrete L only.
#[path = "vr4b_support/defect.rs"]
mod defect;
#[path = "vr4a_support/modal.rs"]
mod modal;
use modal::{ModePlan, Z, midpoint_bound};
use rodas5p_core::{CoreResult, directed::Interval as Iv};
use rodas5p_integrators::MfStageSolvePolicy;
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    f64::consts::PI,
    hint::black_box,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Instant,
};
use vigilode::spatial::{
    DiffusionGrid, SpatialAdjointBatchWorkspace, SpatialAdjointRoute, SpatialAdjointWork,
    SpatialBatchPlan, SpatialRows,
};
use vigilode::{Atol, Options, Tier, VigilODE};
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
const T: f64 = 0.125;
const K: usize = 2;
fn grid(case: &str) -> (DiffusionGrid, usize, usize, usize) {
    match case {
        "box2" => (
            DiffusionGrid::periodic_box([16, 10], [1.2, 1.1], [0.12, 0.07]).unwrap(),
            16,
            10,
            1,
        ),
        "box3" => (
            DiffusionGrid::periodic_box([8, 6, 5], [1.2, 1.1, 0.9], [0.12, 0.07, 0.09]).unwrap(),
            8,
            6,
            5,
        ),
        "sphere" => (DiffusionGrid::sphere(11, 18, 1.2, 0.09).unwrap(), 18, 11, 1),
        _ => panic!("case"),
    }
}
struct Input {
    basis: [Vec<f64>; 3],
    goals: [Vec<f64>; 4],
    initial: Vec<f64>,
    direction: Vec<f64>,
    rhs: Vec<f64>,
}
fn input(g: &DiffusionGrid, case: &str, nx: usize, ny: usize, nz: usize) -> Input {
    let n = g.dimension();
    let mut weight = (0..n)
        .map(|i| g.cell_measure(i).unwrap())
        .collect::<Vec<_>>();
    let s: f64 = weight.iter().sum();
    for w in &mut weight {
        *w /= s;
    }
    let mut q = [weight.clone(), vec![0.; n], vec![0.; n]];
    let mut local = vec![0.; n];
    for i in 0..n {
        let x = i % nx;
        let y = (i / nx) % ny;
        let z = i / (nx * ny);
        let a = if case == "sphere" {
            ((y as f64 + 0.5) * PI / ny as f64).cos()
        } else {
            (2. * PI * x as f64 / nx as f64).cos()
        };
        let b = if case == "sphere" {
            0.5 * (3. * a * a - 1.)
        } else if nz > 1 {
            (2. * PI * z as f64 / nz as f64).cos()
        } else {
            (2. * PI * y as f64 / ny as f64).cos()
        };
        q[1][i] = weight[i] * a;
        q[2][i] = weight[i] * b;
        if x >= nx / 5 && x < nx / 2 && y >= ny / 5 && y < ny / 2 && (nz == 1 || z < nz / 2) {
            local[i] = weight[i];
        }
    }
    let s: f64 = local.iter().sum();
    for v in &mut local {
        *v /= s;
    }
    let mix = (0..n)
        .map(|i| 0.75 * q[0][i] + 0.25 * q[1][i] - 0.125 * q[2][i])
        .collect();
    let goals = [q[0].clone(), q[1].clone(), mix, local];
    let mut initial = vec![0.; K * n];
    for j in 0..K {
        let off = [0., 1000.][j];
        let amp = [0.6, 0.02][j];
        for i in 0..n {
            let x = (i % nx) as f64;
            let y = ((i / nx) % ny) as f64;
            let z = (i / (nx * ny)) as f64;
            initial[j * n + i] = off
                + amp
                    * (0.5
                        + 0.24 * (2. * PI * x / nx as f64 + 0.17 * j as f64).cos()
                        + 0.19 * (PI * (y + 0.5) / ny as f64 + 0.21 * j as f64).sin()
                        + 0.04 * (0.63 * i as f64 + z).cos());
        }
    }
    let direction = (0..n)
        .map(|i| (0.317 * i as f64).cos() - 0.2 * (1.83 * i as f64).sin())
        .collect::<Vec<_>>();
    let mut rhs = vec![0.; n];
    g.apply(&direction, &mut rhs, SpatialRows::Serial).unwrap();
    Input {
        basis: q,
        goals,
        initial,
        direction,
        rhs,
    }
}
use defect::Guard;
use rodas5p_core::{
    WorkCounters,
    directed::{add_up, mul_up},
};
use rodas5p_integrators::{
    AdaptiveStepConfig,
    physical_error_budget::{
        Amplification, BoundProvenance, BudgetIdentity, Contribution, ErrorComponent,
        ErrorMagnitude, EvidenceStatus, PhysicalErrorBudget,
    },
};
use vigilode::spatial::{
    SpatialLocalReplayPlan, SpatialLocalReplayPolicy, SpatialLocalReplayWorkspace,
};
#[derive(Clone, Copy, Debug, serde::Serialize, Default)]
struct StateReceipt {
    steps: usize,
    operator_actions: usize,
    raw_end: f64,
    signed_end: f64,
    raw_continuous: f64,
    signed_continuous: f64,
    best_orders: [usize; 4],
    macro_raw: [f64; 4],
    macro_signed: [f64; 4],
    macro_prefix: [f64; 4],
    ledger_ok: bool,
    ledger_spent: f64,
}
fn guard_run(
    ws: &SpatialLocalReplayWorkspace,
    g: &mut Guard,
    cap: f64,
    ord: usize,
    epoch: u64,
) -> CoreResult<StateReceipt> {
    let mut r = StateReceipt::default();
    for c in 0..4 {
        let seg = ws.dense_cell(c).expect("completed source packet");
        let (mut a, mut b) = (0., 0.);
        for k in 0..seg.len() {
            let q = g.bound(seg, k, ord)?;
            r.steps += 1;
            r.operator_actions += 5 + ord * (ord.saturating_sub(1)) / 2;
            r.best_orders[q.order] += 1;
            r.raw_continuous = r.raw_continuous.max(add_up(r.raw_end, q.raw)?);
            r.signed_continuous = r.signed_continuous.max(add_up(r.signed_end, q.raw)?);
            r.raw_end = add_up(r.raw_end, q.raw)?;
            r.signed_end = add_up(r.signed_end, q.best)?;
            a = add_up(a, q.raw)?;
            b = add_up(b, q.best)?;
        }
        r.macro_raw[c] = a;
        r.macro_signed[c] = b;
        r.macro_prefix[c] = r.signed_end;
    }
    // Separate ledger from signed goal. Each macro residual contribution is charged once.
    let id = BudgetIdentity {
        physical_norm: 1,
        model_epoch: epoch,
        output_horizon: T.to_bits(),
    };
    let mut ledger = PhysicalErrorBudget::<4>::new(id, cap, [cap; 6]).unwrap();
    let charges = std::array::from_fn::<_, 4, _>(|i| Contribution {
        perturbation_id: (i + 1) as u64,
        component: ErrorComponent::TimeResidual,
        magnitude: ErrorMagnitude::bounded(
            r.macro_signed[i],
            BoundProvenance::new((i + 1) as u64).unwrap(),
        )
        .unwrap(),
        amplification: Amplification::bounded(1., BoundProvenance::new(5).unwrap()).unwrap(),
    });
    r.ledger_ok = ledger.commit(id, &charges).is_ok();
    r.ledger_spent = ledger.total_spent().unwrap();
    assert_eq!(ledger.status(), EvidenceStatus::Bounded);
    if r.ledger_ok {
        assert_eq!(ledger.charged_perturbations(), 4);
    } else {
        assert_eq!(ledger.charged_perturbations(), 0);
    }
    Ok(r)
}
struct ModalTransport {
    plans: [ModePlan; 4],
    scratch: Vec<f64>,
}
impl ModalTransport {
    fn new(g: &DiffusionGrid, q: &[Vec<f64>; 3]) -> CoreResult<Self> {
        Ok(Self {
            plans: [
                ModePlan::new(g, q, T)?,
                ModePlan::new(g, q, 0.75 * T)?,
                ModePlan::new(g, q, 0.5 * T)?,
                ModePlan::new(g, q, 0.25 * T)?,
            ],
            scratch: vec![0.; g.dimension()],
        })
    }
    fn project(
        &mut self,
        ws: &SpatialLocalReplayWorkspace,
        c: &[f64],
    ) -> CoreResult<([Iv; 5], [Iv; 4])> {
        let n = c.len();
        let mut p = [Z; 5];
        let mut d = [Z; 4];
        let y0 = &ws.states()[..n];
        let lo = y0.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = y0.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let anchor = 0.5 * lo + 0.5 * hi;
        let mut cn = 0.;
        for &v in c {
            cn = add_up(cn, v.abs())?;
        }
        for (j, u) in ws.states().chunks_exact(n).enumerate() {
            assert_eq!(ws.times()[j], j as f64 * T / 4.);
            let mut re = 0_f64;
            for (k, &x) in u.iter().enumerate() {
                let v = Iv::point(x)?.sub(Iv::point(anchor)?)?;
                let (m, e) = midpoint_bound(v)?;
                self.scratch[k] = m;
                re = re.max(e);
            }
            if j < 4 {
                let mut out = [Z];
                self.plans[j].solve(c, &self.scratch, &mut out)?;
                let rad = mul_up(cn, re)?;
                p[j] = out[0].add(Iv::new(-rad, rad)?)?;
            } else {
                for (&x, &v) in u.iter().zip(c) {
                    p[j] = p[j].add(Iv::point(x)?.sub(Iv::point(anchor)?)?.scale(v)?)?;
                }
            }
            if j > 0 {
                d[j - 1] = p[j - 1].sub(p[j])?;
            }
        }
        Ok((p, d))
    }
}
fn cfg(tol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol: tol,
        atol: tol * 1e-3,
        initial_step: 0.02,
        max_attempts: 10000,
        ..Default::default()
    }
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
struct Joint {
    initial_error: f64,
    restoration_error: f64,
    terminal_restore: f64,
    state_upper: f64,
    continuous_upper: f64,
    goal_interval: [f64; 2],
    goal_upper: f64,
    ledger_ok: bool,
    joint: bool,
}
fn joint_check(
    ws: &SpatialLocalReplayWorkspace,
    u: &[f64],
    c: &[f64],
    anchor: f64,
    input_error: f64,
    r: &StateReceipt,
    sb: f64,
    gb: f64,
    epoch: u64,
    out: &mut [f64],
) -> CoreResult<Joint> {
    let n = u.len();
    let mut restore = 0_f64;
    let mut term = 0_f64;
    // Actual represented floating restored state, not exact real addition.
    for cell in 0..4 {
        let seg = ws.dense_cell(cell).unwrap();
        for k in 0..=seg.len() {
            for &v in seg.state(k) {
                let y = anchor + v;
                let e = Iv::point(anchor)?
                    .add(Iv::point(v)?)?
                    .sub(Iv::point(y)?)?
                    .mag();
                restore = restore.max(e);
                if cell == 3 && k == seg.len() {
                    term = term.max(e);
                }
            }
        }
    }
    for (i, &v) in ws.states().iter().enumerate() {
        out[i] = anchor + v;
    }
    let state = add_up(add_up(input_error, r.signed_end)?, restore)?;
    let continuous = add_up(input_error, r.signed_continuous)?;
    let mut cn = 0.;
    for &x in c {
        cn = add_up(cn, x.abs())?;
    }
    let p = ws.projections();
    let rad = mul_up(cn, add_up(input_error, term)?)?;
    let goal = p[0].sub(p[4])?.add(Iv::new(-rad, rad)?)?;
    let id = BudgetIdentity {
        physical_norm: 1,
        model_epoch: epoch,
        output_horizon: T.to_bits(),
    };
    let mut ledger = PhysicalErrorBudget::<6>::new(id, sb, [sb; 6]).unwrap();
    let values = [
        input_error,
        r.macro_signed[0],
        r.macro_signed[1],
        r.macro_signed[2],
        r.macro_signed[3],
        restore,
    ];
    let ch = std::array::from_fn::<_, 6, _>(|i| Contribution {
        perturbation_id: (i + 1) as u64,
        component: match i {
            0 => ErrorComponent::Initial,
            5 => ErrorComponent::Roundoff,
            _ => ErrorComponent::TimeResidual,
        },
        magnitude: ErrorMagnitude::bounded(
            values[i],
            BoundProvenance::new((i + 1) as u64).unwrap(),
        )
        .unwrap(),
        amplification: Amplification::bounded(1., BoundProvenance::new(7).unwrap()).unwrap(),
    });
    let ledger_ok = ledger.commit(id, &ch).is_ok();
    assert_eq!(
        ledger.charged_perturbations(),
        if ledger_ok { 6 } else { 0 }
    );
    Ok(Joint {
        initial_error: input_error,
        restoration_error: restore,
        terminal_restore: term,
        state_upper: state,
        continuous_upper: continuous,
        goal_interval: goal.as_pair(),
        goal_upper: goal.mag(),
        ledger_ok,
        joint: ledger_ok && state <= sb && goal.mag() <= gb,
    })
}
fn main() {
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    for (epoch, case) in ["box2", "box3", "sphere"].into_iter().enumerate() {
        let (g, nx, ny, nz) = grid(case);
        let n = g.dimension();
        let i = input(&g, case, nx, ny, nz);
        let mut guard = Guard::new(&g).unwrap();
        let mut y = vec![0.; n];
        let mut out = vec![0.; 5 * n];
        let mut end = vec![0.; n];
        let mut receipt = SpatialAdjointWork::default();
        for ic in 0..K {
            let u = &i.initial[ic * n..(ic + 1) * n];
            let lo = u.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = u.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let center = 0.5 * lo + 0.5 * hi;
            for (j, goal_name) in [(2, "mix"), (3, "local")] {
                let c = &i.goals[j];
                for (gb, sb, tol) in [(1e-8, 1e-4, 1e-5), (1e-10, 1e-6, 1e-7)] {
                    let mut prev: [Option<Value>; 2] = [None, None];
                    for rep in 0..3 {
                        for k in 0..2 {
                            let a = (k + rep) % 2;
                            let arm = if a == 0 { "UNCTR" } else { "CTR" };
                            let mut work = WorkCounters::default();
                            let mut calls = 0;
                            let mut accepted = false;
                            let mut records = Vec::with_capacity(3);
                            let mut final_result = None;
                            let mut actions = 0usize;
                            let st = Instant::now();
                            for (trial, scale) in [1., 1. / 16., 1. / 256.].into_iter().enumerate()
                            {
                                let anchor = if a == 1 && trial > 0 { center } else { 0. };
                                let mut ie = 0_f64;
                                for (i, &v) in u.iter().enumerate() {
                                    let p = Iv::point(v)
                                        .unwrap()
                                        .sub(Iv::point(anchor).unwrap())
                                        .unwrap();
                                    let (m, e) = midpoint_bound(p).unwrap();
                                    y[i] = m;
                                    ie = ie.max(e);
                                }
                                let mut ws = SpatialLocalReplayWorkspace::new(&g, T, 256).unwrap();
                                let pol = SpatialLocalReplayPolicy {
                                    budget: gb,
                                    max_replays: 0,
                                    min_scale: 1. / 64.,
                                    plan: SpatialLocalReplayPlan::Uniform,
                                };
                                let w = ws
                                    .solve_into(
                                        &y,
                                        c,
                                        &cfg(tol * scale),
                                        pol,
                                        &mut end,
                                        &mut receipt,
                                    )
                                    .unwrap();
                                work.accumulate(w.counters);
                                calls += w.solves;
                                actions += w.adjoint_actions;
                                if !w.completed {
                                    records.push(json!({"trial":trial,"scale":scale,"anchor":anchor,"completed":false,"work":w}));
                                    continue;
                                }
                                let r =
                                    guard_run(&ws, &mut guard, sb, 3, epoch as u64 + 1).unwrap();
                                actions += r.operator_actions;
                                let joint = joint_check(
                                    &ws,
                                    u,
                                    c,
                                    anchor,
                                    ie,
                                    &r,
                                    sb,
                                    gb,
                                    epoch as u64 + 1,
                                    &mut out,
                                )
                                .unwrap();
                                records.push(json!({"trial":trial,"scale":scale,"anchor":anchor,"completed":true,"work":w,"state":r,"joint":joint}));
                                final_result =
                                    Some(json!({"joint":joint,"states":out,"times":ws.times()}));
                                if joint.joint {
                                    accepted = true;
                                    break;
                                }
                            }
                            let ns = st.elapsed().as_nanos() as u64;
                            let result = json!({"accepted":accepted,"calls":calls,"work":work,"certificate_actions":actions,"trials":records,"final":final_result});
                            let parity = prev[a].as_ref().map(|v| v == &result);
                            if prev[a].is_none() {
                                prev[a] = Some(result.clone());
                            }
                            println!(
                                "VR4J_RUN {}",
                                json!({"case":case,"ic":ic,"goal":goal_name,"gb":gb,"sb":sb,"arm":arm,"rep":rep,"ns":ns,"result":result,"parity":parity})
                            );
                        }
                    }
                }
            }
        }
    }
}
