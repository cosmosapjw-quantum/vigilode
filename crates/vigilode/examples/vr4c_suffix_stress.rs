//! VR4C identical-certified-output state/goal research comparison.
#[path = "vr4a_support/modal.rs"]
mod modal;
#[path = "vr4c_support/screen.rs"]
mod screen;
use modal::{ModePlan, Z, midpoint_bound};
use rodas5p_core::{CoreResult, directed::Interval as Iv};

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
        for (j, slot) in out.iter_mut().enumerate().take(k) {
            let x = self.receipts[j].exact_goal;
            let p = Iv::new(x[0], x[1])?.add(sumc.scale(self.shifts[j])?)?;
            let rate = mul_up(mul_up(T, self.rate_error)?, self.represented_norm[j])?;
            let radius = add_up(
                mul_up(goal_err, self.input_norm[j])?,
                mul_up(goal_norm, add_up(self.input_error[j], rate)?)?,
            )?;
            *slot = p.add(Iv::new(-radius, radius)?)?;
            let (_, e) = midpoint_bound(*slot)?;
            r.max_bound = r.max_bound.max(e);
            r.accepted += usize::from(e <= budget);
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodas5p_integrators::{
        AdaptiveStepConfig, FastArenaPlan, FastDenseCapture, FastFlatOutputArena, OdeProblem,
        OutputSchedule, ReusableFastClientWorkspace,
        stage_clients::krylov::{
            KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, StageStoppingRule,
        },
    };
    use std::sync::Arc;
    use vigilode::spatial::{DiffusionGrid, SpatialRows};
    #[test]
    fn sufficient_raw_bound_skips_moments_on_actual_packet() {
        let g = DiffusionGrid::periodic_box([4, 4], [4., 4.], [0.125, 0.25]).unwrap();
        let a = g.clone();
        let b = g.clone();
        let p = OdeProblem::new(
            "screen test",
            16,
            Arc::new(move |_, y, o| {
                a.apply(y, o, SpatialRows::Serial)
                    .map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, o| {
                b.apply(v, o, SpatialRows::Serial)
                    .map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))
            })),
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let client = KrylovStageClient::per_stage(
            16,
            StageStoppingRule::protected_production().unwrap(),
            PerStageGmresOptions::baseline(),
            KrylovPreconditioner::None,
        )
        .unwrap();
        let mut ws = ReusableFastClientWorkspace::new(Box::new(client)).unwrap();
        let mut arena = FastFlatOutputArena::new(16, 2).unwrap();
        let mut capture = FastDenseCapture::new(16, 32).unwrap();
        let t = 0.03125;
        let schedule = OutputSchedule::new(vec![0., t]).unwrap();
        let y = (0..16)
            .map(|i| [1., 0., -1., 0.][i % 4])
            .collect::<Vec<_>>();
        let cfg = AdaptiveStepConfig {
            rtol: 1e-5,
            atol: 1e-8,
            initial_step: t,
            ..Default::default()
        };
        let r = ws
            .solve_flat_dense_into(
                &p,
                (0., t),
                &y,
                &cfg,
                &schedule,
                &[1e-8; 16],
                FastArenaPlan::Legacy,
                &mut arena,
                &mut capture,
            )
            .unwrap();
        assert!(r.receipt.success);
        let mut g = screen::Guard::new(&g).unwrap();
        let s = capture.segments();
        let q = g.bound(s, 0, 3, Some(1.)).unwrap();
        let e = g.bound(s, 0, 3, None).unwrap();
        assert_eq!(q.evaluated, 0);
        assert_eq!(q.best, e.raw);
        let q = g.bound(s, 0, 3, Some(0.)).unwrap();
        assert_eq!(q.best, e.best);
        assert_eq!(q.evaluated, 3);
    }
}
use rodas5p_core::{
    CoreError, WorkCounters,
    directed::{add_up, mul_up},
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastArenaPlan, FastDenseCapture, FastFlatOutputArena, OdeProblem,
    OutputSchedule, ReusableFastClientWorkspace,
    physical_error_budget::{
        Amplification, BoundProvenance, BudgetIdentity, Contribution, ErrorComponent,
        ErrorMagnitude, PhysicalErrorBudget,
    },
    stage_clients::krylov::{
        KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, StageStoppingRule,
    },
};
use screen::Guard;
use std::sync::Arc;
fn cfg(tol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol: tol,
        atol: tol * 1e-3,
        initial_step: 0.02,
        max_attempts: 10000,
        ..Default::default()
    }
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize, PartialEq)]
struct Cell {
    steps: usize,
    actions: usize,
    evaluated: [usize; 4],
    best_orders: [usize; 4],
    end: f64,
    continuous: f64,
    restore: f64,
    terminal_restore: f64,
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize, PartialEq)]
struct CertWork {
    packets: usize,
    actions: usize,
    evaluated: [usize; 4],
}
struct Engine {
    n: usize,
    p: OdeProblem,
    driver: ReusableFastClientWorkspace,
    arena: FastFlatOutputArena,
    captures: [FastDenseCapture; 4],
    schedules: [OutputSchedule; 4],
    atol: Vec<f64>,
    states: Vec<f64>,
    guard: Guard,
    cells: [Cell; 4],
    scales: [f64; 4],
}
impl Engine {
    fn new(g: &DiffusionGrid) -> CoreResult<Self> {
        let n = g.dimension();
        let a = g.clone();
        let b = g.clone();
        let p = OdeProblem::new(
            "represented diffusion",
            n,
            Arc::new(move |_, y, o| {
                a.apply(y, o, SpatialRows::Serial)
                    .map_err(|e| err(&e.to_string()))
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, o| {
                b.apply(v, o, SpatialRows::Serial)
                    .map_err(|e| err(&e.to_string()))
            })),
            None,
            true,
            None,
            None,
        )?;
        let client = KrylovStageClient::per_stage(
            n,
            StageStoppingRule::protected_production()?,
            PerStageGmresOptions::baseline(),
            KrylovPreconditioner::None,
        )?;
        Ok(Self {
            n,
            p,
            driver: ReusableFastClientWorkspace::new(Box::new(client))?,
            arena: FastFlatOutputArena::new(n, 2)?,
            captures: [
                FastDenseCapture::new(n, 256)?,
                FastDenseCapture::new(n, 256)?,
                FastDenseCapture::new(n, 256)?,
                FastDenseCapture::new(n, 256)?,
            ],
            schedules: std::array::from_fn(|k| {
                OutputSchedule::new(vec![T * k as f64 / 4., T * (k + 1) as f64 / 4.]).unwrap()
            }),
            atol: vec![0.; n],
            states: vec![0.; 5 * n],
            guard: Guard::new(g)?,
            cells: [Cell::default(); 4],
            scales: [1.; 4],
        })
    }
    fn certify_cell(&mut self, k: usize, screen: bool, sb: f64, anchor: f64) -> CoreResult<Cell> {
        let seg = self.captures[k].segments();
        let mut c = Cell::default();
        for j in 0..seg.len() {
            let allow = if screen {
                Some(sb * (seg.t_new(j) - seg.t_old(j)) / T)
            } else {
                None
            };
            let b = self.guard.bound(seg, j, 3, allow)?;
            c.steps += 1;
            c.actions += 5 + b.evaluated * b.evaluated.saturating_sub(1) / 2;
            c.evaluated[b.evaluated] += 1;
            c.best_orders[b.order] += 1;
            c.continuous = c.continuous.max(add_up(c.end, b.raw)?);
            c.end = add_up(c.end, b.best)?;
            // Account actual f64 restoration at every stored endpoint.
            for &v in seg.state(j + 1) {
                let e = Iv::point(anchor)?
                    .add(Iv::point(v)?)?
                    .sub(Iv::point(anchor + v)?)?
                    .mag();
                c.restore = c.restore.max(e);
                if j + 1 == seg.len() {
                    c.terminal_restore = c.terminal_restore.max(e);
                }
            }
        }
        Ok(c)
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "preserve flat caller-owned slices in historical zero-alloc benchmark helper"
    )]
    fn integrate_suffix(
        &mut self,
        start: usize,
        tol: f64,
        sb: f64,
        anchor: f64,
        screen: bool,
        w: &mut WorkCounters,
        cert: &mut CertWork,
        calls: &mut usize,
    ) -> CoreResult<bool> {
        let n = self.n;
        for k in start..4 {
            let adaptive = cfg(tol * self.scales[k]);
            self.atol.fill(adaptive.atol);
            let (lo, hi) = self.states.split_at_mut((k + 1) * n);
            let u = &lo[k * n..(k + 1) * n];
            let span = (T * k as f64 / 4., T * (k + 1) as f64 / 4.);
            let r = self.driver.solve_flat_dense_into(
                &self.p,
                span,
                u,
                &adaptive,
                &self.schedules[k],
                &self.atol,
                FastArenaPlan::Legacy,
                &mut self.arena,
                &mut self.captures[k],
            )?;
            w.accumulate(r.receipt.counters);
            *calls += 1;
            if !r.receipt.success {
                return Ok(false);
            }
            let seg = self.captures[k].segments();
            if seg.is_empty()
                || seg.len() != r.receipt.accepted_steps
                || seg.state(0) != u
                || seg.state(seg.len()) != r.last_state
                || seg.times()[0] != span.0
                || seg.times()[seg.len()] != span.1
            {
                return Err(err("actual native packet identity"));
            }
            hi[..n].copy_from_slice(r.last_state);
            let c = self.certify_cell(k, screen, sb, anchor)?;
            self.cells[k] = c;
            cert.packets += c.steps;
            cert.actions += c.actions;
            for j in 0..4 {
                cert.evaluated[j] += c.evaluated[j];
            }
        }
        Ok(true)
    }
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
struct GoalRef {
    interval: [f64; 2],
    route: &'static str,
    actions: usize,
    mode_tail: f64,
}
struct GoalPlan {
    modal: ModePlan,
    ring: Option<RingPlan>,
    full: SpatialAdjointBatchWorkspace,
    gradient: Vec<Iv>,
    zeros: Vec<f64>,
    receipt: [SpatialAdjointWork; 1],
}
impl GoalPlan {
    fn new(
        g: &DiffusionGrid,
        q: &[Vec<f64>; 3],
        case: &str,
        nx: usize,
        ny: usize,
    ) -> CoreResult<Self> {
        Ok(Self {
            modal: ModePlan::new(g, q, T)?,
            ring: if case == "sphere" {
                Some(RingPlan::new(g, ny, nx)?)
            } else {
                None
            },
            full: SpatialAdjointBatchWorkspace::new(g, 1)?,
            gradient: vec![Z; g.dimension()],
            zeros: vec![0.; g.dimension()],
            receipt: [Default::default(); 1],
        })
    }
    fn prepare(&mut self, c: &[f64], u: &[f64], gb: f64) -> CoreResult<GoalRef> {
        let mut out = [Z];
        let tail = self.modal.solve(c, u, &mut out)?;
        let mut actions = 3;
        if midpoint_bound(out[0])?.1 <= gb / 8. {
            return Ok(GoalRef {
                interval: out[0].as_pair(),
                route: "MODAL",
                actions,
                mode_tail: tail,
            });
        }
        if let Some(r) = &mut self.ring {
            // Only call if bitwise invariant; no approximation of local window.
            if c.chunks_exact(r.np)
                .all(|q| q.iter().all(|x| x.to_bits() == q[0].to_bits()))
            {
                let w = r.run(c, u, &mut out, gb / 8.)?;
                actions += w.actions;
                if w.accepted == 1 {
                    return Ok(GoalRef {
                        interval: out[0].as_pair(),
                        route: "RING",
                        actions,
                        mode_tail: tail,
                    });
                }
            }
        }
        let w = self.full.certify_batch_into(
            c,
            u,
            &self.zeros,
            T,
            SpatialAdjointRoute::PoissonWideDecay,
            SpatialBatchPlan::SharedCenteredIntersect,
            &mut self.gradient,
            &mut self.receipt,
        )?;
        actions += w.actions;
        Ok(GoalRef {
            interval: self.receipt[0].exact_goal,
            route: "POISSON",
            actions,
            mode_tail: tail,
        })
    }
}
#[derive(Clone, Copy, Debug, serde::Serialize, PartialEq)]
struct Joint {
    state: f64,
    continuous: f64,
    goal: [f64; 2],
    goal_upper: f64,
    restoration: f64,
    ledger_ok: bool,
    accepted: bool,
}
fn joint(
    e: &Engine,
    g: GoalRef,
    c: &[f64],
    ie: f64,
    sb: f64,
    gb: f64,
    epoch: u64,
) -> CoreResult<Joint> {
    let mut sum = ie;
    let mut cont = ie;
    let mut restore = 0_f64;
    for r in e.cells {
        cont = cont.max(add_up(sum, r.continuous)?);
        sum = add_up(sum, r.end)?;
        restore = restore.max(r.restore);
    }
    let state = add_up(sum, restore)?;
    let mut goal = Iv::new(g.interval[0], g.interval[1])?;
    let mut cn = 0.;
    for (&x, &v) in c.iter().zip(&e.states[4 * e.n..]) {
        goal = goal.sub(Iv::point(x)?.scale(v)?)?;
        cn = add_up(cn, x.abs())?;
    }
    let rad = mul_up(cn, add_up(ie, e.cells[3].terminal_restore)?)?;
    goal = goal.add(Iv::new(-rad, rad)?)?;
    let id = BudgetIdentity {
        physical_norm: 1,
        model_epoch: epoch,
        output_horizon: T.to_bits(),
    };
    let mut ledger = PhysicalErrorBudget::<6>::new(id, sb, [sb; 6]).unwrap();
    let v = [
        ie,
        e.cells[0].end,
        e.cells[1].end,
        e.cells[2].end,
        e.cells[3].end,
        restore,
    ];
    let ch = std::array::from_fn::<_, 6, _>(|i| Contribution {
        perturbation_id: (i + 1) as u64,
        component: match i {
            0 => ErrorComponent::Initial,
            5 => ErrorComponent::Roundoff,
            _ => ErrorComponent::TimeResidual,
        },
        magnitude: ErrorMagnitude::bounded(v[i], BoundProvenance::new((i + 1) as u64).unwrap())
            .unwrap(),
        amplification: Amplification::bounded(1., BoundProvenance::new(7).unwrap()).unwrap(),
    });
    let ledger_ok = ledger.commit(id, &ch).is_ok();
    assert_eq!(
        ledger.charged_perturbations(),
        if ledger_ok { 6 } else { 0 }
    );
    Ok(Joint {
        state,
        continuous: cont,
        goal: goal.as_pair(),
        goal_upper: goal.mag(),
        restoration: restore,
        ledger_ok,
        accepted: ledger_ok && state <= sb && goal.mag() <= gb,
    })
}
fn choose(cells: &[Cell; 4], g: Joint, gb: f64, ie: f64, sb: f64, suffix: bool) -> usize {
    if !suffix || g.goal_upper > gb {
        return 0;
    }
    // Preserve only a prefix whose existing certified cost leaves room to repair.
    let mut k = 0;
    for i in 1..4 {
        if cells[i].end > cells[k].end {
            k = i
        }
    }
    let mut prefix = ie;
    for (i, cell) in cells.iter().enumerate().take(k) {
        prefix += cell.end;
        if prefix >= sb {
            return i;
        }
    }
    k
}
fn main() {
    let (v, ctl) = measure(|| black_box(vec![7u64; 16]));
    black_box(v);
    assert!(ctl["requests"].as_u64().unwrap() > 0);
    println!("VR4S_CONTROL {}", ctl);
    for (epoch, case) in ["box2", "box3", "sphere"].into_iter().enumerate() {
        let (g, nx, ny, nz) = grid(case);
        let n = g.dimension();
        let inp = input(&g, case, nx, ny, nz);
        println!(
            "VR4S_SOURCE {}",
            json!({"case":case,"n":n,"shape":[nx,ny,nz],"duration":T,"rows":(0..n).map(|k|g.represented_row(k).unwrap()).collect::<Vec<_>>(),"initial":inp.initial,"goals":inp.goals,"direction":inp.direction,"rhs":inp.rhs})
        );
        for ic in 0..K {
            let u = &inp.initial[ic * n..(ic + 1) * n];
            let lo = u.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = u.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let anchor = 0.5 * lo + 0.5 * hi;
            let mut y = vec![0.; n];
            let mut ie = 0_f64;
            for (o, &x) in y.iter_mut().zip(u) {
                let (m, e) = midpoint_bound(
                    Iv::point(x)
                        .unwrap()
                        .sub(Iv::point(anchor).unwrap())
                        .unwrap(),
                )
                .unwrap();
                *o = m;
                ie = ie.max(e);
            }
            for (goal_id, goal) in [(2, "mix"), (3, "local")] {
                let c = &inp.goals[goal_id];
                for (gb, sb, tol) in [(1e-8, 1e-4 / 32., 1e-5), (1e-10, 1e-6 / 32., 1e-7)] {
                    assert!(
                        y.iter()
                            .zip(u)
                            .all(|(v, x)| (anchor + v).to_bits() == x.to_bits())
                    );
                    let arms = ["GE", "GS", "SE", "SS"];
                    let mut prev: [Option<Value>; 4] = [None, None, None, None];
                    for rep in 0..3 {
                        for k in 0..4 {
                            let a = (k + rep) % 4;
                            let arm = arms[a];
                            let screen = a % 2 == 1;
                            let suffix = a >= 2;
                            let st = Instant::now();
                            let mut e = Engine::new(&g).unwrap();
                            let mut gp = GoalPlan::new(&g, &inp.basis, case, nx, ny).unwrap();
                            let setup_ns = st.elapsed().as_nanos() as u64;
                            e.states[..n].copy_from_slice(&y);
                            let st = Instant::now();
                            let gr = gp.prepare(c, &y, gb).unwrap();
                            let goal_ns = st.elapsed().as_nanos() as u64;
                            let mut work = WorkCounters::default();
                            let mut cert = CertWork::default();
                            let mut calls = 0;
                            let mut preserved = 0;
                            let mut start = 0;
                            let mut completed = false;
                            let mut last = None;
                            let mut trials = Vec::with_capacity(3);
                            let mut checked_prefix = 0usize;
                            let st = Instant::now();
                            for round in 0..3 {
                                let prefix_snapshot = e.states[..(start + 1) * n].to_vec();
                                let prefix_cert = e.cells;
                                let complete = e
                                    .integrate_suffix(
                                        start, tol, sb, anchor, screen, &mut work, &mut cert,
                                        &mut calls,
                                    )
                                    .unwrap();
                                assert!(
                                    e.states[..(start + 1) * n]
                                        .iter()
                                        .zip(&prefix_snapshot)
                                        .all(|(a, b)| a.to_bits() == b.to_bits())
                                );
                                assert_eq!(&e.cells[..start], &prefix_cert[..start]);
                                checked_prefix += start;
                                if !complete {
                                    completed = false;
                                    break;
                                }
                                completed = true;
                                let j = joint(&e, gr, c, ie, sb, gb, epoch as u64 + 1).unwrap();
                                last = Some(j);
                                trials.push((start, e.scales, e.cells, j));
                                if j.accepted || round == 2 {
                                    break;
                                }
                                start = choose(&e.cells, j, gb, ie, sb, suffix);
                                preserved += start;
                                for v in &mut e.scales[start..] {
                                    *v /= 16.;
                                }
                            }
                            let solve_ns = st.elapsed().as_nanos() as u64;
                            let mut states = vec![];
                            if completed {
                                states = e.states.iter().map(|v| anchor + v).collect();
                            }
                            let result = json!({"complete":completed,"accepted":completed&&last.is_some_and(|j|j.accepted),"last":last,"work":work,"certificate":cert,"calls":calls,"prefix_cells_reused":preserved,"checked_prefix_cells":checked_prefix,"trials":trials,"goal_reference":gr,"initial_error":ie,"states":states});
                            let parity = prev[a].as_ref().map(|q| q == &result);
                            if prev[a].is_none() {
                                prev[a] = Some(result.clone());
                            }
                            println!(
                                "VR4S_RUN {}",
                                json!({"case":case,"ic":ic,"goal":goal,"gb":gb,"sb":sb,"arm":arm,"rep":rep,"ns":setup_ns+goal_ns+solve_ns,"setup_ns":setup_ns,"goal_ns":goal_ns,"solve_ns":solve_ns,"result":result,"parity":parity})
                            );
                            if rep == 0 && completed {
                                let mut prefix = ie;
                                for cell in 0..4 {
                                    // Actual retained output states, not the discarded trajectory. Recompute same local certificate.
                                    let seg = e.captures[cell].segments();
                                    for j in 0..seg.len() {
                                        let allow = if screen {
                                            Some(sb * (seg.t_new(j) - seg.t_old(j)) / T)
                                        } else {
                                            None
                                        };
                                        let b = e.guard.bound(seg, j, 3, allow).unwrap();
                                        let before = prefix;
                                        prefix = add_up(prefix, b.best).unwrap();
                                        let t0 = seg.t_old(j);
                                        let t1 = seg.t_new(j);
                                        let tm = 0.5 * t0 + 0.5 * t1;
                                        let mut mid = vec![0.; n];
                                        seg.evaluate_into(tm, &mut mid).unwrap();
                                        println!(
                                            "VR4S_STEP {}",
                                            json!({"case":case,"ic":ic,"goal":goal,"gb":gb,"arm":arm,"cell":cell,"k":j,"t0":t0,"t1":t1,"tm":tm,"anchor":anchor,"y0":seg.state(j),"y1":seg.state(j+1),"ym":mid,"bound":b,"prefix":prefix,"continuous":add_up(before,b.raw).unwrap()})
                                        );
                                    }
                                }
                                let (z, al) = measure(|| e.certify_cell(0, screen, sb, anchor));
                                assert!(z.is_ok());
                                assert_eq!(z.unwrap(), e.cells[0]);
                                println!(
                                    "VR4S_ALLOC {}",
                                    json!({"case":case,"ic":ic,"goal":goal,"gb":gb,"arm":arm,"allocation":al})
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
