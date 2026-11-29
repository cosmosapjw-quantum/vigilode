//! Goal-only research experiment. All results refer to represented semidiscrete L.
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
const T: f64 = 0.25;
const K: usize = 8;
fn grid(case: &str) -> (DiffusionGrid, usize, usize, usize) {
    match case {
        "box2" => (
            DiffusionGrid::periodic_box([28, 19], [1.2, 1.1], [0.12, 0.07]).unwrap(),
            28,
            19,
            1,
        ),
        "box3" => (
            DiffusionGrid::periodic_box([12, 8, 6], [1.2, 1.1, 0.9], [0.12, 0.07, 0.09]).unwrap(),
            12,
            8,
            6,
        ),
        "sphere" => (DiffusionGrid::sphere(17, 32, 1.2, 0.09).unwrap(), 32, 17, 1),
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
        .map(|i| 0.75 * q[0][i] + 0.25 * q[1][i] - 0.125 * q[2][i] + 1e-5 * local[i])
        .collect();
    let goals = [q[0].clone(), q[1].clone(), mix, local];
    let mut initial = vec![0.; K * n];
    for j in 0..K {
        let off = [0., 0.1, 10., 10000., 1., 0., 10., 10000.][j];
        let amp = [0.6, 1., 0.3, 0.02, 0.5, 0., 0.2, 0.01][j];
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
struct Direct {
    modes: ModePlan,
    existing: SpatialAdjointBatchWorkspace,
    gradient: Vec<Iv>,
    receipts: Vec<SpatialAdjointWork>,
    zero: Vec<f64>,
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
struct Receipt {
    actions: usize,
    mode_preparation_actions: usize,
    projection_tail: f64,
    fallback: bool,
    accepted: usize,
    max_bound: f64,
}
impl Direct {
    fn new(g: &DiffusionGrid, q: &[Vec<f64>; 3]) -> CoreResult<Self> {
        let n = g.dimension();
        Ok(Self {
            modes: ModePlan::new(g, q, T)?,
            existing: SpatialAdjointBatchWorkspace::new(g, K)?,
            gradient: vec![Z; n],
            receipts: vec![Default::default(); K],
            zero: vec![0.; K * n],
        })
    }
    fn existing(
        &mut self,
        c: &[f64],
        u: &[f64],
        out: &mut [Iv],
        route: SpatialAdjointRoute,
        plan: SpatialBatchPlan,
    ) -> CoreResult<usize> {
        let w = self.existing.certify_batch_into(
            c,
            u,
            &self.zero[..u.len()],
            T,
            route,
            plan,
            &mut self.gradient,
            &mut self.receipts[..out.len()],
        )?;
        for (x, r) in out.iter_mut().zip(&self.receipts) {
            *x = Iv::new(r.exact_goal[0], r.exact_goal[1])?;
        }
        Ok(w.actions)
    }
    fn run(
        &mut self,
        arm: &str,
        c: &[f64],
        u: &[f64],
        out: &mut [Iv],
        budget: f64,
    ) -> CoreResult<Receipt> {
        let mut r = Receipt {
            actions: 0,
            mode_preparation_actions: 0,
            projection_tail: 0.,
            fallback: false,
            accepted: 0,
            max_bound: 0.,
        };
        match arm {
            "SINGLE" => {
                r.actions = self.existing(
                    c,
                    u,
                    out,
                    SpatialAdjointRoute::ModeResidual,
                    SpatialBatchPlan::SharedCenteredIntersect,
                )?
            }
            "POISSON" => {
                r.actions = self.existing(
                    c,
                    u,
                    out,
                    SpatialAdjointRoute::PoissonWideDecay,
                    SpatialBatchPlan::SharedCenteredIntersect,
                )?
            }
            "REPEAT" => {
                r.actions = self.existing(
                    c,
                    u,
                    out,
                    SpatialAdjointRoute::PoissonWideDecay,
                    SpatialBatchPlan::Repeated,
                )?
            }
            "MULTI" | "AUTO" => {
                r.mode_preparation_actions = 3; // once per cold source/duration workspace
                r.projection_tail = self.modes.solve(c, u, out)?;
                if arm == "AUTO"
                    && out
                        .iter()
                        .any(|v| midpoint_bound(*v).map(|x| x.1 > budget).unwrap_or(true))
                {
                    r.fallback = true;
                    r.actions = self.existing(
                        c,
                        u,
                        out,
                        SpatialAdjointRoute::PoissonWideDecay,
                        SpatialBatchPlan::SharedCenteredIntersect,
                    )?;
                }
            }
            _ => panic!("unknown arm"),
        }
        for &v in out.iter() {
            let (_, e) = midpoint_bound(v)?;
            r.max_bound = r.max_bound.max(e);
            r.accepted += usize::from(e <= budget);
        }
        Ok(r)
    }
}
fn main() {
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    println!("VR4A_CONTROL {}", ctl);
    for case in ["box2", "box3", "sphere"] {
        let (g, nx, ny, nz) = grid(case);
        let n = g.dimension();
        let i = input(&g, case, nx, ny, nz);
        let rows = (0..n)
            .map(|k| g.represented_row(k).unwrap())
            .collect::<Vec<_>>();
        println!(
            "VR4A_SOURCE {}",
            json!({"case":case,"n":n,"shape":[nx,ny,nz],"duration":T,"rows":rows,"basis":i.basis,"goals":i.goals,"initial":i.initial,"direction":i.direction,"rhs":i.rhs})
        );
        let s = Instant::now();
        let mut direct = Direct::new(&g, &i.basis).unwrap();
        let setup = s.elapsed().as_nanos() as u64;
        println!(
            "VR4A_SETUP {}",
            json!({"case":case,"combined_setup_ns":setup,"modes":direct.modes.evidence})
        );
        // Separate actual direct and AUTO timings; AUTO always runs a fresh proposal and, if needed, fallback.
        let names = ["mass", "mode", "mix", "local"];
        let arms = ["SINGLE", "POISSON", "REPEAT", "MULTI", "AUTO"];
        for (j, c) in i.goals.iter().enumerate() {
            for k in [1, 8] {
                for budget in [1e-8, 1e-10] {
                    let u = &i.initial[..k * n];
                    let mut out = vec![Z; k];
                    let mut base: Vec<Option<(Vec<[f64; 2]>, Value)>> = vec![None; arms.len()];
                    for rep in 0..3 {
                        for kk in 0..arms.len() {
                            let aidx = (kk + rep) % arms.len();
                            let arm = arms[aidx];
                            let st = Instant::now();
                            let res = direct.run(arm, c, u, &mut out, budget);
                            let ns = st.elapsed().as_nanos() as u64;
                            match res {
                                Ok(r) => {
                                    let vv = out.iter().map(|v| v.as_pair()).collect::<Vec<_>>();
                                    let mid = out
                                        .iter()
                                        .map(|v| midpoint_bound(*v).unwrap())
                                        .collect::<Vec<_>>();
                                    let rr = serde_json::to_value(r).unwrap();
                                    let parity =
                                        base[aidx].as_ref().map(|(v, r)| *v == vv && *r == rr);
                                    if base[aidx].is_none() {
                                        base[aidx] = Some((vv.clone(), rr.clone()));
                                    }
                                    println!(
                                        "VR4A_RUN {}",
                                        json!({"case":case,"goal":names[j],"k":k,"budget":budget,"arm":arm,"rep":rep,"ns":ns,"ok":true,"receipt":rr,"intervals":vv,"mid_bound":mid,"parity":parity})
                                    );
                                }
                                Err(e) => println!(
                                    "VR4A_RUN {}",
                                    json!({"case":case,"goal":names[j],"k":k,"budget":budget,"arm":arm,"rep":rep,"ns":ns,"ok":false,"error":e.to_string()})
                                ),
                            }
                        }
                    }
                    for arm in arms {
                        let (res, alloc) = measure(|| direct.run(arm, c, u, &mut out, budget));
                        println!(
                            "VR4A_ALLOC {}",
                            json!({"case":case,"goal":names[j],"k":k,"budget":budget,"arm":arm,"ok":res.is_ok(),"allocation":alloc})
                        );
                    }
                }
            }
        }
        let p = g.problem(SpatialRows::Serial);
        let stages = g.separable_stages(0.).unwrap();
        for tol in [1e-3, 1e-5, 1e-7, 1e-9] {
            for j in 0..K {
                let y = &i.initial[j * n..(j + 1) * n];
                let opts = Options {
                    rtol: tol,
                    atol: Atol::Scalar(tol * 1e-3),
                    h0: 0.02,
                    max_steps: 10000,
                    tier: Tier::Performance,
                    ..Default::default()
                };
                for rep in 0..3 {
                    for kk in 0..2 {
                        let arm = if (kk + rep) % 2 == 0 { "P1" } else { "FFT" };
                        let st = Instant::now();
                        let r = if arm == "P1" {
                            VigilODE::solve_matrix_free(
                                &p,
                                (0., T),
                                y,
                                &opts,
                                MfStageSolvePolicy::ColumnTested,
                            )
                        } else {
                            VigilODE::solve_separable(&p, (0., T), y, &opts, &stages)
                        };
                        let ns = st.elapsed().as_nanos() as u64;
                        match r {
                            Ok(s) => {
                                let ok = s.is_success() && s.t.last() == Some(&T);
                                let vals = s.final_state().map(|v| {
                                    i.goals
                                        .iter()
                                        .map(|c| c.iter().zip(v).map(|(x, y)| x * y).sum::<f64>())
                                        .collect::<Vec<_>>()
                                });
                                println!(
                                    "VR4A_FORWARD {}",
                                    json!({"case":case,"ic":j,"rtol":tol,"arm":arm,"rep":rep,"ns":ns,"ok":ok,"goals":vals,"work":s.stats.counters,"driver":s.stats.route,"accepted":s.stats.accepted_steps,"attempts":s.stats.attempts})
                                );
                            }
                            Err(e) => println!(
                                "VR4A_FORWARD {}",
                                json!({"case":case,"ic":j,"rtol":tol,"arm":arm,"rep":rep,"ns":ns,"ok":false,"error":e.to_string()})
                            ),
                        }
                    }
                }
            }
        }
    }
}
