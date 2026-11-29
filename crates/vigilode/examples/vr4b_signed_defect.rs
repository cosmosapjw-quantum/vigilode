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
fn main() {
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    println!("VR4B_CONTROL {}", ctl);
    for (epoch, case) in ["box2", "box3", "sphere"].into_iter().enumerate() {
        let (g, nx, ny, nz) = grid(case);
        let n = g.dimension();
        let i = input(&g, case, nx, ny, nz);
        let rows = (0..n)
            .map(|k| g.represented_row(k).unwrap())
            .collect::<Vec<_>>();
        println!(
            "VR4B_SOURCE {}",
            json!({"case":case,"n":n,"shape":[nx,ny,nz],"duration":T,"rows":rows,"basis":i.basis,"goals":i.goals,"initial":i.initial,"direction":i.direction,"rhs":i.rhs})
        );

        let st = Instant::now();
        let mut guard = Guard::new(&g).unwrap();
        let guard_setup = st.elapsed().as_nanos() as u64;
        let st = Instant::now();
        let mut mt = ModalTransport::new(&g, &i.basis).unwrap();
        let modal_setup = st.elapsed().as_nanos() as u64;
        println!(
            "VR4B_SETUP {}",
            json!({"case":case,"guard_ns":guard_setup,"modal_ns":modal_setup,"modal_source_actions":12})
        );
        let mut endpoint = vec![0.; n];
        let mut receipt = SpatialAdjointWork::default();
        for ic in 0..K {
            let u = &i.initial[ic * n..(ic + 1) * n];
            for (j, goal_name) in [(2, "mix"), (3, "local")] {
                let c = &i.goals[j];
                for (gb, sb, tol, tight) in [(1e-8, 1e-4, 1e-5, 1e-8), (1e-10, 1e-6, 1e-7, 1e-10)] {
                    let arms = ["UNIFORM", "SIGNED", "TIGHT"];
                    let mut base: Vec<Option<Value>> = vec![None; 3];
                    for rep in 0..3 {
                        for k in 0..3 {
                            let a = (k + rep) % 3;
                            let arm = arms[a];
                            let pol = SpatialLocalReplayPolicy {
                                budget: gb,
                                max_replays: if a == 2 { 0 } else { 2 },
                                min_scale: 1. / 64.,
                                plan: if a == 1 {
                                    SpatialLocalReplayPlan::SignedAligned
                                } else {
                                    SpatialLocalReplayPlan::Uniform
                                },
                            };
                            // Use fresh workspace per group run, not hidden cross-arm caching.
                            let st = Instant::now();
                            let mut local = SpatialLocalReplayWorkspace::new(&g, T, 256).unwrap();
                            let cold_setup = st.elapsed().as_nanos() as u64;
                            let st = Instant::now();
                            let w = local
                                .solve_into(
                                    u,
                                    c,
                                    &cfg(if a == 2 { tight } else { tol }),
                                    pol,
                                    &mut endpoint,
                                    &mut receipt,
                                )
                                .unwrap();
                            let native_ns = st.elapsed().as_nanos() as u64;
                            if !w.completed || local.states().len() != 5 * n {
                                println!(
                                    "VR4B_RUN {}",
                                    json!({"case":case,"ic":ic,"goal":goal_name,"gb":gb,"sb":sb,"arm":arm,"rep":rep,"ok":false,"work":w,"native_ns":native_ns,"setup_ns":cold_setup})
                                );
                                continue;
                            }
                            let st = Instant::now();
                            let raw =
                                guard_run(&local, &mut guard, sb, 0, epoch as u64 + 1).unwrap();
                            let raw_ns = st.elapsed().as_nanos() as u64;
                            let st = Instant::now();
                            let signed =
                                guard_run(&local, &mut guard, sb, 3, epoch as u64 + 1).unwrap();
                            let signed_ns = st.elapsed().as_nanos() as u64;
                            assert_eq!(raw.raw_end, signed.raw_end);
                            assert!(signed.signed_end <= raw.signed_end);
                            let st = Instant::now();
                            let (mp, md) = mt.project(&local, c).unwrap();
                            let modal_ns = st.elapsed().as_nanos() as u64;
                            let ms = mp[0].sub(mp[4]).unwrap();
                            let p = local.projections();
                            let ds = local.defects();
                            let overlaps =
                                md.iter().zip(ds).all(|(a, b)| a.lo <= b.hi && a.hi >= b.lo);
                            let original_signed = p[0].sub(p[4]).unwrap();
                            assert!(
                                ms.lo <= original_signed.hi
                                    && ms.hi >= original_signed.lo
                                    && overlaps
                            );
                            let states = local.states();
                            let state_gate = signed.ledger_ok && signed.signed_end <= sb;
                            let result = json!({"work":w,"raw":raw,"signed":signed,"goal_accepted":w.accepted,"state_accepted":state_gate,"joint":state_gate&&w.accepted,"raw_joint":raw.ledger_ok&&raw.signed_end<=sb&&w.accepted,"continuous_joint":signed.signed_continuous<=sb&&w.accepted,"modal_signed":ms.as_pair(),"modal_goal_accepted":ms.mag()<=gb,"modal_defects":md.map(|x|x.as_pair()),"original_signed":original_signed.as_pair(),"original_defects":ds.iter().map(|x|x.as_pair()).collect::<Vec<_>>(),"modal_overlap":overlaps,"states":states,"times":local.times()});
                            let parity = base[a].as_ref().map(|x| x == &result);
                            if base[a].is_none() {
                                base[a] = Some(result.clone());
                            }
                            println!(
                                "VR4B_RUN {}",
                                json!({"case":case,"ic":ic,"goal":goal_name,"gb":gb,"sb":sb,"arm":arm,"rep":rep,"ok":true,"result":result,"parity":parity,"native_ns":native_ns,"setup_ns":cold_setup,"raw_ns":raw_ns,"signed_ns":signed_ns,"modal_ns":modal_ns})
                            );
                            if rep == 0 {
                                // Audit actual retained native states and represented dense polynomial samples.
                                let mut prefix = 0.;
                                let mut sample = vec![0.; n];
                                for cell in 0..4 {
                                    let seg = local.dense_cell(cell).unwrap();
                                    for k in 0..seg.len() {
                                        let b = guard.bound(seg, k, 3).unwrap();
                                        let start = prefix;
                                        prefix = add_up(prefix, b.best).unwrap();
                                        let t = 0.5 * seg.t_old(k) + 0.5 * seg.t_new(k);
                                        seg.evaluate_into(t, &mut sample).unwrap();
                                        println!(
                                            "VR4B_STEP {}",
                                            json!({"case":case,"ic":ic,"goal":goal_name,"gb":gb,"arm":arm,"cell":cell,"k":k,"t0":seg.t_old(k),"t1":seg.t_new(k),"y0":seg.state(k),"y1":seg.state(k+1),"tm":t,"ym":sample,"bound":b,"prefix":prefix,"continuous":add_up(start,b.raw).unwrap()})
                                        );
                                    }
                                }
                                let (q, alloc) = measure(|| {
                                    guard_run(&local, &mut guard, sb, 3, epoch as u64 + 1)
                                });
                                assert!(q.is_ok());
                                let (m, ma) = measure(|| mt.project(&local, c));
                                assert!(m.is_ok());
                                println!(
                                    "VR4B_ALLOC {}",
                                    json!({"case":case,"ic":ic,"goal":goal_name,"gb":gb,"arm":arm,"guard":alloc,"modal":ma})
                                );
                            }
                        }
                    }
                }
            }
        }
        let p = g.problem(SpatialRows::Serial);
        let stages = g.separable_stages(0.).unwrap();
        for ic in 0..K {
            let u = &i.initial[ic * n..(ic + 1) * n];
            for tol in [1e-3, 1e-5, 1e-7, 1e-9] {
                for rep in 0..3 {
                    for k in 0..2 {
                        let a = if (k + rep) % 2 == 0 { "P1" } else { "FFT" };
                        let o = Options {
                            rtol: tol,
                            atol: Atol::Scalar(tol * 1e-3),
                            h0: 0.02,
                            max_steps: 10000,
                            tier: Tier::Performance,
                            ..Default::default()
                        };
                        let st = Instant::now();
                        let mut y = u.to_vec();
                        let mut hist = y.clone();
                        let mut work = WorkCounters::default();
                        let mut ok = true;
                        for cell in 0..4 {
                            let span = (T * cell as f64 / 4., T * (cell + 1) as f64 / 4.);
                            let r = if a == "P1" {
                                VigilODE::solve_matrix_free(
                                    &p,
                                    span,
                                    &y,
                                    &o,
                                    MfStageSolvePolicy::ColumnTested,
                                )
                            } else {
                                VigilODE::solve_separable(&p, span, &y, &o, &stages)
                            };
                            match r {
                                Ok(s) => {
                                    work.accumulate(s.stats.counters.into());
                                    if s.is_success() && s.t.last() == Some(&span.1) {
                                        y.copy_from_slice(s.final_state().unwrap());
                                        hist.extend_from_slice(&y);
                                    } else {
                                        ok = false;
                                        break;
                                    }
                                }
                                Err(_) => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        let ns = st.elapsed().as_nanos() as u64;
                        println!(
                            "VR4B_FORWARD {}",
                            json!({"case":case,"ic":ic,"rtol":tol,"arm":a,"rep":rep,"ns":ns,"ok":ok,"states":hist,"work":work})
                        );
                    }
                }
            }
        }
    }
}
