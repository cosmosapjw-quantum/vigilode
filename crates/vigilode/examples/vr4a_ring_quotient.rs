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
const T: f64 = 0.08;
const K: usize = 8;
fn grid(case: &str) -> (DiffusionGrid, usize, usize, usize) {
    match case {
        "box2" => (
            DiffusionGrid::periodic_box([20, 12], [1.2, 1.1], [0.12, 0.07]).unwrap(),
            20,
            12,
            1,
        ),
        "box3" => (
            DiffusionGrid::periodic_box([10, 8, 6], [1.2, 1.1, 0.9], [0.12, 0.07, 0.09]).unwrap(),
            10,
            8,
            6,
        ),
        "sphere" => (DiffusionGrid::sphere(13, 30, 1.2, 0.09).unwrap(), 30, 13, 1),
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
        let off = [0., 0.1, 10., 1000., 1., 0., 10., 1000.][j];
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
use rodas5p_core::{
    CoreError,
    directed::{add_up, mul_up},
};
struct RingPlan {
    nt: usize,
    np: usize,
    rate_error: f64,
    ws: SpatialAdjointBatchWorkspace,
    goal: Vec<f64>,
    grad: Vec<Iv>,
    initial: Vec<f64>,
    zeros: Vec<f64>,
    receipts: Vec<SpatialAdjointWork>,
    shifts: [f64; K],
    input_error: [f64; K],
    input_norm: [f64; K],
    represented_norm: [f64; K],
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
struct RingReceipt {
    actions: usize,
    rate_error: f64,
    goal_reconstruction_error: f64,
    max_bound: f64,
    accepted: usize,
}
fn err(s: &str) -> CoreError {
    CoreError::InvalidInput(s.into())
}
impl RingPlan {
    fn new(g: &DiffusionGrid, nt: usize, np: usize) -> CoreResult<Self> {
        if g.dimension() != nt * np {
            return Err(err("ring dimension"));
        }
        let aux = DiffusionGrid::sphere(nt, 2, 1.2, 0.09).map_err(|e| err(&e.to_string()))?;
        // Check the represented edge identities, not just the aggregated row sums:
        // both meridional edges keep longitude; the two azimuth rates are the
        // same at every longitude in a ring. Then averaging commutes exactly.
        fn rates(g: &DiffusionGrid, nt: usize, np: usize, i: usize) -> CoreResult<[f64; 2]> {
            let mut result = [0.; 2];
            let mut az = 0.;
            for x in 0..np {
                let at = i * np + x;
                let e = g
                    .represented_row(at)
                    .ok_or_else(|| err("missing ring source row"))?;
                let west = i * np + (x + np - 1) % np;
                let east = i * np + (x + 1) % np;
                if e[0].0 != west || e[1].0 != east || e[0].1.to_bits() != e[1].1.to_bits() {
                    return Err(err("azimuth symmetry mismatch"));
                }
                if x == 0 {
                    az = e[0].1;
                } else if e[0].1.to_bits() != az.to_bits() {
                    return Err(err("azimuth rate mismatch"));
                }
                let expected = [
                    if i == 0 { at } else { (i - 1) * np + x },
                    if i + 1 == nt { at } else { (i + 1) * np + x },
                ];
                let mut current = [0.; 2];
                for k in 0..2 {
                    let (j, r) = e[k + 2];
                    if j != expected[k] || (j == at && r != 0.) {
                        return Err(err("meridional identity mismatch"));
                    }
                    current[k] = r;
                }
                for &(j, r) in &e[4..] {
                    if j != at || r != 0. {
                        return Err(err("unexpected edge"));
                    }
                }
                if x == 0 {
                    result = current;
                } else if current.map(f64::to_bits) != result.map(f64::to_bits) {
                    return Err(err("meridional rate mismatch"));
                }
            }
            Ok(result)
        }
        let mut rate_error = 0_f64;
        for i in 0..nt {
            let full = rates(g, nt, np, i)?;
            let other = rates(&aux, nt, 2, i)?;
            let mut diff = 0.;
            for k in 0..2 {
                diff = add_up(diff, Iv::point(full[k])?.sub(Iv::point(other[k])?)?.mag())?;
            }
            rate_error = rate_error.max(mul_up(2., diff)?);
        }
        Ok(Self {
            nt,
            np,
            rate_error,
            ws: SpatialAdjointBatchWorkspace::new(&aux, K)?,
            goal: vec![0.; 2 * nt],
            grad: vec![Z; 2 * nt],
            initial: vec![0.; K * 2 * nt],
            zeros: vec![0.; K * 2 * nt],
            receipts: vec![Default::default(); K],
            shifts: [0.; K],
            input_error: [0.; K],
            input_norm: [0.; K],
            represented_norm: [0.; K],
        })
    }
    fn run(
        &mut self,
        c: &[f64],
        u: &[f64],
        out: &mut [Iv],
        budget: f64,
    ) -> CoreResult<RingReceipt> {
        let n = self.nt * self.np;
        let k = out.len();
        if c.len() != n
            || u.len() != k * n
            || k == 0
            || k > K
            || c.iter().chain(u).any(|v| !v.is_finite())
        {
            return Err(err("ring input"));
        }
        let mut goal_err = 0.;
        let mut goal_norm = 0.;
        let mut sumc = Z;
        for (i, r) in c.chunks_exact(self.np).enumerate() {
            if r.iter().any(|x| x.to_bits() != r[0].to_bits()) {
                return Err(err("goal not bitwise ring constant"));
            }
            let v = Iv::point(r[0])?.scale(self.np as f64 / 2.)?;
            let (m, e) = midpoint_bound(v)?;
            self.goal[2 * i] = m;
            self.goal[2 * i + 1] = m;
            goal_err = add_up(goal_err, mul_up(2., e)?)?;
            goal_norm = add_up(goal_norm, mul_up(2., m.abs())?)?;
            sumc = sumc.add(v.scale(2.)?)?;
        }
        for (ic, v) in u.chunks_exact(n).enumerate() {
            let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let s = 0.5 * lo + 0.5 * hi;
            self.shifts[ic] = s;
            self.input_error[ic] = 0.;
            self.input_norm[ic] = 0.;
            self.represented_norm[ic] = 0.;
            for (j, row) in v.chunks_exact(self.np).enumerate() {
                let mut sum = Z;
                for &x in row {
                    sum = sum.add(Iv::point(x)?.sub(Iv::point(s)?)?)?;
                }
                let avg = sum.div(Iv::point(self.np as f64)?)?;
                let (m, e) = midpoint_bound(avg)?;
                self.initial[2 * (ic * self.nt + j)] = m;
                self.initial[2 * (ic * self.nt + j) + 1] = m;
                self.input_error[ic] = self.input_error[ic].max(e);
                self.input_norm[ic] = self.input_norm[ic].max(avg.mag());
                self.represented_norm[ic] = self.represented_norm[ic].max(m.abs());
            }
        }
        let w = self.ws.certify_batch_into(
            &self.goal,
            &self.initial[..k * 2 * self.nt],
            &self.zeros[..k * 2 * self.nt],
            T,
            SpatialAdjointRoute::PoissonWideDecay,
            SpatialBatchPlan::SharedCenteredIntersect,
            &mut self.grad,
            &mut self.receipts[..k],
        )?;
        let mut r = RingReceipt {
            actions: w.actions,
            rate_error: self.rate_error,
            goal_reconstruction_error: goal_err,
            max_bound: 0.,
            accepted: 0,
        };
        for j in 0..k {
            let x = self.receipts[j].exact_goal;
            let p = Iv::new(x[0], x[1])?.add(sumc.scale(self.shifts[j])?)?;
            let rate = mul_up(mul_up(T, self.rate_error)?, self.represented_norm[j])?;
            let radius = add_up(
                mul_up(goal_err, self.input_norm[j])?,
                mul_up(goal_norm, add_up(self.input_error[j], rate)?)?,
            )?;
            out[j] = p.add(Iv::new(-radius, radius)?)?;
            let (_, e) = midpoint_bound(out[j])?;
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
    let (g, nx, ny, nz) = grid("sphere");
    let i = input(&g, "sphere", nx, ny, nz);
    let n = g.dimension();
    let s = Instant::now();
    let mut q = RingPlan::new(&g, ny, nx).unwrap();
    let setup = s.elapsed().as_nanos() as u64;
    println!(
        "VR4R_SETUP {}",
        json!({"setup_ns":setup,"rate_error":q.rate_error,"reduced_dimension":2*ny,"quotient_dimension":ny,"original_dimension":n})
    );
    for (j, c) in i.goals.iter().enumerate() {
        for k in [1, 8] {
            for budget in [1e-8, 1e-10] {
                let u = &i.initial[..n * k];
                let mut out = vec![Z; k];
                let mut prev = None;
                for rep in 0..3 {
                    let st = Instant::now();
                    let r = q.run(c, u, &mut out, budget);
                    let ns = st.elapsed().as_nanos() as u64;
                    match r {
                        Ok(r) => {
                            let v = out.iter().map(|x| x.as_pair()).collect::<Vec<_>>();
                            let m = out
                                .iter()
                                .map(|x| midpoint_bound(*x).unwrap())
                                .collect::<Vec<_>>();
                            let rr = serde_json::to_value(r).unwrap();
                            let parity = prev.as_ref().map(|(x, y)| *x == v && *y == rr);
                            if prev.is_none() {
                                prev = Some((v.clone(), rr.clone()));
                            }
                            println!(
                                "VR4R_RUN {}",
                                json!({"goal":(["mass","mode","mix","local"][j]),"k":k,"budget":budget,"rep":rep,"ok":true,"ns":ns,"intervals":v,"mid_bound":m,"receipt":rr,"parity":parity})
                            );
                        }
                        Err(e) => println!(
                            "VR4R_RUN {}",
                            json!({"goal":(["mass","mode","mix","local"][j]),"k":k,"budget":budget,"rep":rep,"ok":false,"ns":ns,"error":e.to_string()})
                        ),
                    }
                }
                let (r, a) = measure(|| q.run(c, u, &mut out, budget));
                println!(
                    "VR4R_ALLOC {}",
                    json!({"goal":(["mass","mode","mix","local"][j]),"k":k,"budget":budget,"ok":r.is_ok(),"allocation":a})
                );
            }
        }
    }
}
