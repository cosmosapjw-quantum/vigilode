//! Unified Step 6 (`WS-5`) Non-Regression + Stiff IMEX PDE + Expanded Order Ladders Suite.
//!
//! Pure, honest evaluation harness reusing the exact model definitions from
//! `dual_a4_holdout.rs` and `dual_g4_holdout.rs` plus 6 stiff IMEX PDE models (`IMEX-1..IMEX-6`)
//! and expanded `Endpoints` + `Uniform(11)` fixed-step order ladders.
//!
//! Run pinned to Core-0:
//!   CARGO_TARGET_DIR=/tmp/vigilode-target-imex-frg cargo build --locked --offline --release -p vigilode --example imex_frg_unified_suite
//!   taskset -c 0 env RAYON_NUM_THREADS=1 /tmp/vigilode-target-imex-frg/release/examples/imex_frg_unified_suite --suite <track_a|track_g|imex_pde|order_ladders> [--out path.json]

#[path = "../tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::{PI, TAU};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, InitialGuess, LinearMethod, LinearSolverConfig,
    PreconditionerKind, SparseLuPath, WorkCounters, safe_l2,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCompositeConfig, FrgCompositeWorkspace, FrgCurrentWConfig,
    G3CompositeConfig, G3CurrentWConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace,
    ImexSplitProblem, ImexStiffLinear, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem,
    OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions, SparseDirectImexLinear,
    SparseLinearPart, integrate_g3_composite_fastlane_observed,
    integrate_rodas5p_fast_observed_with_atol,
    integrate_rodas5p_mf_fast_observed_preconditioned_with_probe,
    integrate_rodas5p_routed_observed_with_options,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use uc_sphere_problems::{Variable as UcVariable, field as uc_field};
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::A1Geometry;
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::routing_a3::{
    CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace, CausalRoutedSolution,
};
use vigilode::spatial::{
    BoxTransform, DiffusionGrid, SeparableMode, SeparablePreconditioner, SeparableStages,
    SpatialRows,
};
use vigilode::{
    Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, SeparableBlockImexLinear,
    SeparableImexLinear, Solution, SolveError, VigilODE, WorkRecord,
};

// ---------------------------------------------------------------------------
// Allocation tracking (strictly disabled during timed blocks)
// ---------------------------------------------------------------------------

struct CountingAlloc;

static TRACK_ALLOC: AtomicBool = AtomicBool::new(false);
static IN_CALLBACK: AtomicBool = AtomicBool::new(false);
static ALLOC_REQUESTS: AtomicU64 = AtomicU64::new(0);
static CALLBACK_ALLOC_REQUESTS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE_BYTES: AtomicU64 = AtomicU64::new(0);
static PEAK_BYTES: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
fn note_alloc(bytes: usize) {
    if TRACK_ALLOC.load(Ordering::Relaxed) {
        ALLOC_REQUESTS.fetch_add(1, Ordering::Relaxed);
        if IN_CALLBACK.load(Ordering::Relaxed) {
            CALLBACK_ALLOC_REQUESTS.fetch_add(1, Ordering::Relaxed);
        }
        let b = bytes as u64;
        ALLOC_BYTES.fetch_add(b, Ordering::Relaxed);
        let live = LIVE_BYTES.fetch_add(b, Ordering::Relaxed).saturating_add(b);
        PEAK_BYTES.fetch_max(live, Ordering::Relaxed);
    }
}

#[inline(always)]
fn note_dealloc(bytes: usize) {
    if TRACK_ALLOC.load(Ordering::Relaxed) {
        let b = bytes as u64;
        let _ = LIVE_BYTES.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |cur| {
            Some(cur.saturating_sub(b))
        });
    }
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_alloc(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note_alloc(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note_dealloc(layout.size());
        note_alloc(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note_dealloc(layout.size());
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

#[derive(Clone, Copy, Debug, Default)]
struct AllocSnapshot {
    allocation_count: u64,
    callback_allocation_count: u64,
}

impl AllocSnapshot {
    fn solver_allocation_count(self) -> u64 {
        self.allocation_count
            .saturating_sub(self.callback_allocation_count)
    }
}

struct InCallbackGuard(bool);

impl InCallbackGuard {
    fn enter() -> Self {
        let prev = IN_CALLBACK.swap(true, Ordering::SeqCst);
        Self(prev)
    }
}

impl Drop for InCallbackGuard {
    fn drop(&mut self) {
        IN_CALLBACK.store(self.0, Ordering::SeqCst);
    }
}

fn wrap_ode_for_cb_alloc_tracking(ode: &OdeProblem) -> OdeProblem {
    let raw_r = ode.clone();
    let raw_t = ode.clone();
    let auto = ode.autonomous;
    type DfDtCb = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
    let df_dt_cb: Option<DfDtCb> = if auto {
        None
    } else {
        Some(Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            let _g = InCallbackGuard::enter();
            let mut tmp = WorkCounters::default();
            raw_t.eval_partial_t_into(t, y, out, &mut tmp)
        }))
    };
    OdeProblem::new(
        ode.name.clone(),
        ode.dimension,
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            let _g = InCallbackGuard::enter();
            let mut tmp = WorkCounters::default();
            raw_r.eval_rhs_into(t, y, out, &mut tmp)
        }),
        None,
        None,
        ode.jvp_callback().cloned().map(|f| {
            Arc::new(move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                let _g = InCallbackGuard::enter();
                f(t, y, v, out)
            }) as _
        }),
        df_dt_cb,
        auto,
        None,
        None,
    )
    .unwrap()
}

fn with_alloc_tracking<T>(f: impl FnOnce() -> T) -> (T, AllocSnapshot) {
    ALLOC_REQUESTS.store(0, Ordering::SeqCst);
    CALLBACK_ALLOC_REQUESTS.store(0, Ordering::SeqCst);
    IN_CALLBACK.store(false, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    LIVE_BYTES.store(0, Ordering::SeqCst);
    PEAK_BYTES.store(0, Ordering::SeqCst);
    TRACK_ALLOC.store(true, Ordering::SeqCst);
    let out = f();
    TRACK_ALLOC.store(false, Ordering::SeqCst);
    IN_CALLBACK.store(false, Ordering::SeqCst);
    let snap = AllocSnapshot {
        allocation_count: ALLOC_REQUESTS.load(Ordering::SeqCst),
        callback_allocation_count: CALLBACK_ALLOC_REQUESTS.load(Ordering::SeqCst),
    };
    (out, snap)
}

// ---------------------------------------------------------------------------
// Timing, Timeout Guard, & Statistical Helpers
// ---------------------------------------------------------------------------

const PER_CALL_WALL_CAP_S: f64 = 30.0;
const BENCH_WARMUPS: usize = 2;
const BENCH_BLOCKS: usize = 7;

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

const CLOCK_PROCESS_CPUTIME_ID: i32 = 2;

unsafe extern "C" {
    fn clock_gettime(clk_id: i32, tp: *mut Timespec) -> i32;
}

fn process_cpu_ns() -> u64 {
    let mut ts = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let rc = unsafe { clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &mut ts) };
    if rc == 0 && ts.tv_sec >= 0 && ts.tv_nsec >= 0 {
        (ts.tv_sec as u64)
            .saturating_mul(1_000_000_000)
            .saturating_add(ts.tv_nsec as u64)
    } else {
        0
    }
}

fn median_f64(vals: &[f64]) -> Option<f64> {
    if vals.is_empty() {
        return None;
    }
    let mut s: Vec<f64> = vals.iter().copied().filter(|v| v.is_finite()).collect();
    if s.is_empty() {
        return None;
    }
    s.sort_by(|a, b| a.total_cmp(b));
    let m = s.len() / 2;
    if s.len().is_multiple_of(2) {
        Some(0.5 * (s[m - 1] + s[m]))
    } else {
        Some(s[m])
    }
}

fn geomean_f64(vals: &[f64]) -> Option<f64> {
    let valid: Vec<f64> = vals
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .collect();
    if valid.is_empty() {
        return None;
    }
    let mean_log = valid.iter().map(|v| v.ln()).sum::<f64>() / valid.len() as f64;
    Some(mean_log.exp())
}

fn median_ms(samples_ns: &[u64]) -> f64 {
    if samples_ns.is_empty() {
        return 0.0;
    }
    let mut sorted = samples_ns.to_vec();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    let ns = if sorted.len().is_multiple_of(2) {
        0.5 * (sorted[mid - 1] as f64 + sorted[mid] as f64)
    } else {
        sorted[mid] as f64
    };
    ns * 1.0e-6
}

#[derive(Clone)]
struct WallCapGuard {
    start: Instant,
    calls: Arc<AtomicU64>,
    cap_s: f64,
}

impl WallCapGuard {
    fn new(cap_s: f64) -> Self {
        Self {
            start: Instant::now(),
            calls: Arc::new(AtomicU64::new(0)),
            cap_s,
        }
    }

    #[inline(always)]
    fn check_cb(&self) -> Result<(), CallbackError> {
        let n = self.calls.fetch_add(1, Ordering::Relaxed);
        if (n & 63) == 63 && self.start.elapsed().as_secs_f64() > self.cap_s {
            return Err(CallbackError::Fatal(format!(
                "wall cap {:.1}s exceeded",
                self.cap_s
            )));
        }
        Ok(())
    }

    #[inline(always)]
    fn check_core(&self) -> CoreResult<()> {
        let n = self.calls.fetch_add(1, Ordering::Relaxed);
        if (n & 63) == 63 && self.start.elapsed().as_secs_f64() > self.cap_s {
            return Err(CoreError::FatalCallback(format!(
                "wall cap {:.1}s exceeded",
                self.cap_s
            )));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Shared Norms & Schedules
// ---------------------------------------------------------------------------

fn uniform11_times(tf: f64) -> Vec<f64> {
    (0..=10)
        .map(|k| if k == 10 { tf } else { tf * (k as f64) / 10.0 })
        .collect()
}

fn non_nodal_dense_times(tf: f64) -> Vec<f64> {
    let mut ts = Vec::with_capacity(12);
    ts.push(0.0);
    for k in 0..10 {
        ts.push(tf * ((k as f64) + 0.371) / 10.0);
    }
    ts.push(tf);
    ts
}

fn rel_l2_err(a: &[f64], b: &[f64]) -> f64 {
    let diff_sq: f64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| {
            let d = x - y;
            d * d
        })
        .sum();
    let norm_b = b.iter().map(|y| y * y).sum::<f64>().sqrt();
    if !diff_sq.is_finite() || !norm_b.is_finite() {
        return f64::INFINITY;
    }
    diff_sq.sqrt() / norm_b.max(1.0)
}

fn rel_inf_vr5a(y: &[f64], r: &[f64]) -> f64 {
    y.iter()
        .zip(r)
        .map(|(a, b)| {
            let d = (a - b).abs() / (1.0 + b.abs());
            if d.is_finite() { d } else { f64::INFINITY }
        })
        .fold(0.0_f64, f64::max)
}

fn traj_weighted_err(u: &[Vec<f64>], u_ref: &[Vec<f64>], a_k: f64) -> f64 {
    if u.len() != u_ref.len() {
        return f64::INFINITY;
    }
    let mut m = 0.0_f64;
    for (row, ref_row) in u.iter().zip(u_ref.iter()) {
        if row.len() != ref_row.len() {
            return f64::INFINITY;
        }
        for (&yi, &ri) in row.iter().zip(ref_row.iter()) {
            if !yi.is_finite() || !ri.is_finite() {
                return f64::INFINITY;
            }
            m = m.max((yi - ri).abs() / (a_k + ri.abs()));
        }
    }
    m
}

fn traj_rel_l2_err(u: &[Vec<f64>], u_ref: &[Vec<f64>]) -> f64 {
    if u.len() != u_ref.len() {
        return f64::INFINITY;
    }
    u.iter()
        .zip(u_ref.iter())
        .map(|(a, b)| rel_l2_err(a, b))
        .fold(0.0_f64, f64::max)
}

fn work_counters_to_record(c: &WorkCounters) -> WorkRecord {
    WorkRecord::from(c)
}

// ===========================================================================
// PART 1: Track A Models (exact definitions from dual_a4_holdout.rs)
// ===========================================================================

const A_DECAY: f64 = 0.5;

#[derive(Clone)]
struct BoxModel {
    id: String,
    shape: Vec<usize>,
    n: usize,
    k: f64,
    diff: f64,
    duration: f64,
    q_scale: f64,
    periodic: bool,
    rows: Vec<Vec<(usize, f64)>>,
    diag: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
}

impl BoxModel {
    fn new(
        id: &str,
        shape: Vec<usize>,
        k: f64,
        diff: f64,
        duration: f64,
        q_scale: f64,
        periodic: bool,
    ) -> Self {
        assert!(matches!(shape.len(), 2 | 3) && shape.iter().all(|m| *m >= 4 && m % 2 == 0));
        let n: usize = shape.iter().product();
        let d = shape.len();
        let stride: Vec<usize> = (0..d)
            .map(|a| shape[..a].iter().product::<usize>())
            .collect();
        let coord = |i: usize, a: usize| (i / stride[a]) % shape[a];
        let coeff = |i: usize| {
            if (0..d).filter(|&a| coord(i, a) >= shape[a] / 2).count() % 2 == 0 {
                2.0 / (k + 1.0)
            } else {
                2.0 * k / (k + 1.0)
            }
        };
        let mut rows = Vec::with_capacity(n);
        let mut diag = Vec::with_capacity(n);
        let mut y0 = Vec::with_capacity(n);
        let mut q = Vec::with_capacity(n);
        for i in 0..n {
            let mut row: Vec<(usize, f64)> = Vec::new();
            let mut total = A_DECAY;
            let mut bump = 1.0;
            let mut parity = 0usize;
            for a in 0..d {
                let j = coord(i, a);
                let h = if periodic {
                    1.0 / shape[a] as f64
                } else {
                    1.0 / (shape[a] + 1) as f64
                };
                let rate = diff / (h * h);
                if periodic {
                    bump *= (TAU * j as f64 / shape[a] as f64).cos();
                } else {
                    bump *= (PI * (j + 1) as f64 * h).sin();
                }
                parity += j;
                for side in [-1i32, 1] {
                    if !periodic && ((side < 0 && j == 0) || (side > 0 && j + 1 == shape[a])) {
                        total += rate * coeff(i);
                    } else {
                        let nj = if side < 0 {
                            (j + shape[a] - 1) % shape[a]
                        } else {
                            (j + 1) % shape[a]
                        };
                        let o = i + nj * stride[a] - j * stride[a];
                        let f = rate * 0.5 * (coeff(i) + coeff(o));
                        total += f;
                        if let Some(entry) = row.iter_mut().find(|(col, _)| *col == o) {
                            entry.1 += f;
                        } else {
                            row.push((o, f));
                        }
                    }
                }
            }
            row.sort_by_key(|x| x.0);
            rows.push(row);
            diag.push(-total);
            let amp = if periodic { 0.25 * bump } else { bump };
            y0.push(
                0.1 + amp
                    + if parity.is_multiple_of(2) {
                        0.03
                    } else {
                        -0.03
                    },
            );
            q.push(if q_scale == 0.0 {
                0.0
            } else if coord(i, 0) < shape[0] / 2 {
                q_scale * 1.125
            } else {
                q_scale * 1.875
            });
        }
        Self {
            id: id.to_string(),
            shape,
            n,
            k,
            diff,
            duration,
            q_scale,
            periodic,
            rows,
            diag,
            q,
            y0,
        }
    }

    fn action(&self, x: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut v = self.diag[i] * x[i];
            for &(j, a) in &self.rows[i] {
                v += a * x[j];
            }
            out[i] = v;
        }
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) {
        self.action(y, out);
        for i in 0..self.n {
            out[i] += self.q[i] * y[i] * (1.0 - y[i]);
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        self.action(v, out);
        for i in 0..self.n {
            out[i] += self.q[i] * (1.0 - 2.0 * y[i]) * v[i];
        }
    }

    fn pattern(&self) -> SparsityPattern {
        let rows: Vec<Vec<usize>> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut cols: Vec<usize> = row.iter().map(|v| v.0).collect();
                cols.push(i);
                cols.sort_unstable();
                cols
            })
            .collect();
        SparsityPattern::from_rows(self.n, &rows).expect("valid pattern")
    }

    fn potential_mean(&self) -> f64 {
        let sum: f64 = (0..self.n)
            .map(|i| -self.q[i] * (1.0 - 2.0 * self.y0[i]))
            .sum();
        sum / self.n as f64
    }

    fn periodic_grid(&self) -> Result<DiffusionGrid, SolveError> {
        if self.shape.len() == 2 {
            DiffusionGrid::periodic_box::<2>(
                [self.shape[0], self.shape[1]],
                [1.0, 1.0],
                [self.diff, self.diff],
            )
        } else {
            DiffusionGrid::periodic_box::<3>(
                [self.shape[0], self.shape[1], self.shape[2]],
                [1.0, 1.0, 1.0],
                [self.diff, self.diff, self.diff],
            )
        }
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        let rate = -A_DECAY - self.potential_mean();
        if self.periodic {
            self.periodic_grid()
                .unwrap()
                .separable_stages(rate)
                .unwrap()
                .as_preconditioner()
        } else {
            let h: Vec<f64> = self.shape.iter().map(|&m| 1.0 / (m + 1) as f64).collect();
            if self.shape.len() == 2 {
                SeparablePreconditioner::dirichlet_box::<2>(
                    self.shape.clone().try_into().unwrap(),
                    h.try_into().unwrap(),
                    [self.diff; 2],
                    rate,
                )
                .unwrap()
            } else {
                SeparablePreconditioner::dirichlet_box::<3>(
                    self.shape.clone().try_into().unwrap(),
                    h.try_into().unwrap(),
                    [self.diff; 3],
                    rate,
                )
                .unwrap()
            }
        }
    }
}

#[derive(Clone)]
struct SphereModel {
    id: String,
    nt: usize,
    np: usize,
    n: usize,
    k: f64,
    diff: f64,
    duration: f64,
    q_scale: f64,
    area: Vec<f64>,
    south: Vec<f64>,
    east: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
}

impl SphereModel {
    fn new(
        id: &str,
        nt: usize,
        np: usize,
        contrast: f64,
        diff: f64,
        duration: f64,
        q_scale: f64,
    ) -> Self {
        let grid = DiffusionGrid::sphere(nt, np, 1.0, diff).expect("valid sphere grid");
        let n = nt * np;
        let dt = PI / nt as f64;
        let dp = TAU / np as f64;
        let a: Vec<f64> = (0..n)
            .map(|i| {
                let r = i / np;
                let x = i % np;
                let parity = (r >= nt / 2) as usize + (x >= np / 2) as usize;
                if parity.is_multiple_of(2) {
                    2.0 / (contrast + 1.0)
                } else {
                    2.0 * contrast / (contrast + 1.0)
                }
            })
            .collect();
        let face = |i: usize, j: usize| 0.5 * (a[i] + a[j]);
        let area: Vec<f64> = (0..n)
            .map(|i| grid.cell_measure(i).expect("cell measure"))
            .collect();
        let south: Vec<f64> = (0..n)
            .map(|i| {
                let r = i / np;
                if r + 1 == nt {
                    0.0
                } else {
                    diff * face(i, i + np) * (((r + 1) as f64 * dt).sin() * dp / dt)
                }
            })
            .collect();
        let east: Vec<f64> = (0..n)
            .map(|i| {
                let r = i / np;
                let next = r * np + (i % np + 1) % np;
                diff * face(i, next) * (dt / (((r as f64 + 0.5) * dt).sin() * dp))
            })
            .collect();
        let q: Vec<f64> = (0..n)
            .map(|i| {
                let x = i % np;
                if q_scale == 0.0 {
                    0.0
                } else if x < np / 2 {
                    q_scale * 1.125
                } else {
                    q_scale * 1.875
                }
            })
            .collect();
        let y0: Vec<f64> = (0..n)
            .map(|i| {
                let r = i / np;
                let x = i % np;
                let theta = (r as f64 + 0.5) * dt;
                let phi = x as f64 * dp;
                0.3 + 0.1 * theta.sin() * phi.cos() + 0.03 * (2.0 * theta).cos()
            })
            .collect();
        Self {
            id: id.to_string(),
            nt,
            np,
            n,
            k: contrast,
            diff,
            duration,
            q_scale,
            area,
            south,
            east,
            q,
            y0,
        }
    }

    fn diffusion_only(&self, v: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        for i in 0..self.n {
            let r = i / self.np;
            let x = i % self.np;
            let next = r * self.np + (x + 1) % self.np;
            let ef = self.east[i] * (v[i] - v[next]);
            out[i] -= ef / self.area[i];
            out[next] += ef / self.area[next];
            if r + 1 < self.nt {
                let s = i + self.np;
                let sf = self.south[i] * (v[i] - v[s]);
                out[i] -= sf / self.area[i];
                out[s] += sf / self.area[s];
            }
        }
    }

    fn rhs(&self, u: &[f64], out: &mut [f64]) {
        self.diffusion_only(u, out);
        for i in 0..self.n {
            out[i] += -A_DECAY * u[i] + self.q[i] * u[i] * (1.0 - u[i]);
        }
    }

    fn jvp(&self, u: &[f64], v: &[f64], out: &mut [f64]) {
        self.diffusion_only(v, out);
        for i in 0..self.n {
            out[i] += (-A_DECAY + self.q[i] * (1.0 - 2.0 * u[i])) * v[i];
        }
    }

    fn pattern(&self) -> SparsityPattern {
        DiffusionGrid::sphere(self.nt, self.np, 1.0, self.diff)
            .unwrap()
            .sparsity_pattern()
            .unwrap()
    }

    fn potential_mean(&self) -> f64 {
        let sum: f64 = (0..self.n)
            .map(|i| -self.q[i] * (1.0 - 2.0 * self.y0[i]))
            .sum();
        sum / self.n as f64
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        let rate = -A_DECAY - self.potential_mean();
        DiffusionGrid::sphere(self.nt, self.np, 1.0, self.diff)
            .unwrap()
            .separable_stages(rate)
            .unwrap()
            .as_preconditioner()
    }
}

#[derive(Clone)]
struct UcSphereModel {
    id: String,
    nt: usize,
    np: usize,
    n: usize,
    rho: f64,
    contrast: f64,
    rate: f64,
    duration: f64,
    grid: DiffusionGrid,
    y0: Vec<f64>,
    pattern: SparsityPattern,
    rhs_fn: vigilode::RhsFn,
    jvp_fn: vigilode::JvpFn,
}

impl UcSphereModel {
    fn new(id: &str, nt: usize, np: usize) -> Self {
        let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).expect("valid UC sphere grid");
        let n = nt * np;
        let rho = 1.5;
        let op = UcVariable::new(&grid, nt, np, 0.0, rho);
        let y0 = uc_field(&grid, np);
        let pattern = grid.sparsity_pattern().expect("valid UC pattern");
        let prob = op.problem(Some(pattern.clone()));
        let rhs_fn = Arc::clone(prob.rhs_fn());
        let jvp_fn = match prob.jacobian_provider() {
            Jacobian::SparseJvp { jvp, .. } => Arc::clone(jvp),
            _ => unreachable!("UcVariable::problem(Some(_)) produces SparseJvp"),
        };
        let dt = PI / nt as f64;
        let dp = TAU / np as f64;
        let mut min_a = f64::INFINITY;
        let mut max_a = 0.0_f64;
        for i in 0..n {
            let theta = (i / np) as f64 * dt + 0.5 * dt;
            let phi = (i % np) as f64 * dp;
            let a = 1.0 + 0.8 * (2.0 * phi + 1.0).sin() * theta.sin() + 0.15 * (3.0 * theta).cos();
            min_a = min_a.min(a);
            max_a = max_a.max(a);
        }
        let mean_y0 = y0.iter().sum::<f64>() / n as f64;
        let rate = rho * (1.0 - 2.0 * mean_y0);
        Self {
            id: id.to_string(),
            nt,
            np,
            n,
            rho,
            contrast: (max_a / min_a.max(1.0e-12)).max(1.0),
            rate,
            duration: 0.2,
            grid,
            y0,
            pattern,
            rhs_fn,
            jvp_fn,
        }
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) -> Result<(), CallbackError> {
        (self.rhs_fn)(0.0, y, out)
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) -> Result<(), CallbackError> {
        (self.jvp_fn)(0.0, y, v, out)
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        self.grid
            .separable_stages(self.rate)
            .unwrap()
            .as_preconditioner()
    }
}

#[derive(Clone)]
enum TrackACase {
    Box(BoxModel),
    Sphere(SphereModel),
    UcSphere(UcSphereModel),
}

impl TrackACase {
    fn from_id(id: &str) -> Self {
        match id {
            "A-H1" => Self::Box(BoxModel::new(
                id,
                vec![36, 44],
                1.0,
                0.025,
                0.25,
                0.0,
                false,
            )),
            "A-H2" => Self::Box(BoxModel::new(
                id,
                vec![36, 44],
                1.12,
                0.04,
                0.15,
                2.0,
                false,
            )),
            "A-H3" => Self::Box(BoxModel::new(id, vec![40, 48], 2.5, 0.02, 0.3, 1.0, true)),
            "A-H4" => Self::Box(BoxModel::new(
                id,
                vec![18, 14, 10],
                1.15,
                0.025,
                0.2,
                4.0,
                false,
            )),
            "A-H5" => Self::Box(BoxModel::new(
                id,
                vec![64, 10, 6],
                2.0,
                0.035,
                0.15,
                2.0,
                false,
            )),
            "A-H6" => Self::Box(BoxModel::new(
                id,
                vec![20, 16, 12],
                4.0,
                0.02,
                0.2,
                1.0,
                true,
            )),
            "A-H7" => Self::Sphere(SphereModel::new(id, 48, 96, 1.0, 0.03, 0.2, 0.0)),
            "A-H8" => Self::Sphere(SphereModel::new(id, 80, 160, 2.0, 0.03, 0.2, 1.0)),
            "UC_S1_64x128" => Self::UcSphere(UcSphereModel::new(id, 64, 128)),
            "UC_S1_96x192" => Self::UcSphere(UcSphereModel::new(id, 96, 192)),
            other => panic!("unsupported A4 case id: {other}"),
        }
    }

    fn id(&self) -> &str {
        match self {
            Self::Box(b) => &b.id,
            Self::Sphere(s) => &s.id,
            Self::UcSphere(u) => &u.id,
        }
    }

    fn geometry_label(&self) -> &'static str {
        match self {
            Self::Box(b) if b.periodic => "cartesian_periodic",
            Self::Box(_) => "cartesian_dirichlet",
            Self::Sphere(_) | Self::UcSphere(_) => "sphere",
        }
    }

    fn n(&self) -> usize {
        match self {
            Self::Box(b) => b.n,
            Self::Sphere(s) => s.n,
            Self::UcSphere(u) => u.n,
        }
    }

    fn duration(&self) -> f64 {
        match self {
            Self::Box(b) => b.duration,
            Self::Sphere(s) => s.duration,
            Self::UcSphere(u) => u.duration,
        }
    }

    fn k(&self) -> f64 {
        match self {
            Self::Box(b) => b.k,
            Self::Sphere(s) => s.k,
            Self::UcSphere(u) => u.contrast,
        }
    }

    fn q_scale(&self) -> f64 {
        match self {
            Self::Box(b) => b.q_scale,
            Self::Sphere(s) => s.q_scale,
            Self::UcSphere(u) => u.rho,
        }
    }

    fn y0(&self) -> &[f64] {
        match self {
            Self::Box(b) => &b.y0,
            Self::Sphere(s) => &s.y0,
            Self::UcSphere(u) => &u.y0,
        }
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) -> Result<(), CallbackError> {
        match self {
            Self::Box(b) => {
                b.rhs(y, out);
                Ok(())
            }
            Self::Sphere(s) => {
                s.rhs(y, out);
                Ok(())
            }
            Self::UcSphere(u) => u.rhs(y, out),
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) -> Result<(), CallbackError> {
        match self {
            Self::Box(b) => {
                b.jvp(y, v, out);
                Ok(())
            }
            Self::Sphere(s) => {
                s.jvp(y, v, out);
                Ok(())
            }
            Self::UcSphere(u) => u.jvp(y, v, out),
        }
    }

    fn pattern(&self) -> SparsityPattern {
        match self {
            Self::Box(b) => b.pattern(),
            Self::Sphere(s) => s.pattern(),
            Self::UcSphere(u) => u.pattern.clone(),
        }
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        match self {
            Self::Box(b) => b.preconditioner(),
            Self::Sphere(s) => s.preconditioner(),
            Self::UcSphere(u) => u.preconditioner(),
        }
    }

    fn separable_stages(&self, transform: BoxTransform) -> Result<SeparableStages, SolveError> {
        let rate = match self {
            Self::Box(b) => -A_DECAY - b.potential_mean(),
            Self::Sphere(s) => -A_DECAY - s.potential_mean(),
            Self::UcSphere(_) => {
                return Err(SolveError::Unsupported(
                    vigilode::Unsupported::SeparableStagesRequireMatrixFreeRoute,
                ));
            }
        };
        let grid = match self {
            Self::Box(b) if b.periodic => b.periodic_grid()?,
            Self::Box(_) => {
                return Err(SolveError::Unsupported(
                    vigilode::Unsupported::SeparableStagesRequireMatrixFreeRoute,
                ));
            }
            Self::Sphere(s) => DiffusionGrid::sphere(s.nt, s.np, 1.0, s.diff)?,
            Self::UcSphere(_) => unreachable!(),
        };
        Ok(grid
            .separable_stages(rate)?
            .with_mode(SeparableMode::Verified {
                max_corrections: 4,
                tolerance: 1.0e-10,
            })?
            .with_box_transform(transform))
    }

    fn longitude_pc_parts(&self) -> Result<(DiffusionGrid, f64), SolveError> {
        match self {
            Self::Sphere(s) => {
                let grid = DiffusionGrid::sphere(s.nt, s.np, 1.0, s.diff)?;
                let rate = -A_DECAY - s.potential_mean();
                Ok((grid, rate))
            }
            Self::UcSphere(u) => Ok((u.grid.clone(), u.rate)),
            Self::Box(_) => Err(SolveError::InvalidInput(
                "longitude lines require a spherical diffusion grid".into(),
            )),
        }
    }

    fn a1_geometry(&self) -> A1Geometry {
        match self {
            Self::Box(b) if b.periodic => A1Geometry::CartesianPeriodic {
                shape: b.shape.clone(),
            },
            Self::Box(b) => A1Geometry::CartesianDirichlet {
                shape: b.shape.clone(),
            },
            Self::Sphere(s) => A1Geometry::Sphere { nt: s.nt, np: s.np },
            Self::UcSphere(u) => A1Geometry::Sphere { nt: u.nt, np: u.np },
        }
    }
}

struct TrackABundle {
    case: Arc<TrackACase>,
    pattern: SparsityPattern,
    pc: SeparablePreconditioner,
    stages: Option<SeparableStages>,
    longitude_grid: Option<(DiffusionGrid, f64)>,
}

impl TrackABundle {
    fn new(case_id: &str) -> Self {
        let case = Arc::new(TrackACase::from_id(case_id));
        let pattern = case.pattern();
        let pc = case.preconditioner();
        let stages = case.separable_stages(BoxTransform::PairedReal).ok();
        let longitude_grid = case.longitude_pc_parts().ok();
        Self {
            case,
            pattern,
            pc,
            stages,
            longitude_grid,
        }
    }

    fn descriptor(&self) -> CausalRouteDescriptor<'_> {
        let mut d = CausalRouteDescriptor::new()
            .with_separable_pc(&self.pc)
            .with_declared_contrast(self.case.k())
            .with_declared_q_scale(self.case.q_scale())
            .with_geometry_hint(self.case.a1_geometry());
        if let Some(ref st) = self.stages {
            d = d.with_separable_stages(st);
        }
        if let Some((ref grid, rate)) = self.longitude_grid {
            d = d.with_longitude_pc(grid, rate);
        }
        d
    }
}

fn cb_to_core(e: CallbackError) -> CoreError {
    match e {
        CallbackError::Recoverable(s) => CoreError::NonFinite(s),
        CallbackError::Fatal(s) => CoreError::FatalCallback(s),
        other => CoreError::InvalidInput(other.to_string()),
    }
}

fn build_track_a_problem(
    case: &Arc<TrackACase>,
    pat: Option<&SparsityPattern>,
    guard: &WallCapGuard,
) -> Problem {
    let n = case.n();
    let c_r = Arc::clone(case);
    let c_j = Arc::clone(case);
    let g_r = guard.clone();
    let g_j = guard.clone();
    let base = Problem::new(n, move |_, y, out| {
        g_r.check_cb()?;
        c_r.rhs(y, out)
    })
    .autonomous();
    let jvp_fn = move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
        g_j.check_cb()?;
        c_j.jvp(y, v, out)
    };
    if let Some(p) = pat {
        base.jacobian(Jacobian::sparse_jvp(p.clone(), jvp_fn))
    } else {
        base.jacobian(Jacobian::jvp(jvp_fn))
    }
}

fn build_track_a_ode(case: &Arc<TrackACase>, guard: &WallCapGuard) -> OdeProblem {
    let n = case.n();
    let c_r = Arc::clone(case);
    let c_j = Arc::clone(case);
    let g_r = guard.clone();
    let g_j = guard.clone();
    OdeProblem::new(
        case.id(),
        n,
        Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
            g_r.check_core()?;
            c_r.rhs(y, out).map_err(cb_to_core)
        }),
        None,
        None,
        Some(Arc::new(
            move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                g_j.check_core()?;
                c_j.jvp(y, v, out).map_err(cb_to_core)
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("valid OdeProblem")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackAArm {
    FrgImexPencilTx,
    A3Cand1StaticTx,
    SparseLuSymReuse,
    S04Dc1,
    Rc2Banded,
}

impl TrackAArm {
    fn all() -> [Self; 5] {
        [
            Self::FrgImexPencilTx,
            Self::A3Cand1StaticTx,
            Self::SparseLuSymReuse,
            Self::S04Dc1,
            Self::Rc2Banded,
        ]
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::FrgImexPencilTx => "frg_imex_pencil_tx",
            Self::A3Cand1StaticTx => "a3_cand1_static_tx",
            Self::SparseLuSymReuse => "sparse_lu_sym_reuse",
            Self::S04Dc1 => "s04_dc1",
            Self::Rc2Banded => "rc2_banded",
        }
    }
}

struct TrackAExecOut {
    success: bool,
    status: String,
    error_message: Option<String>,
    y_final: Option<Vec<f64>>,
    solution: Option<Solution>,
    work: WorkRecord,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    selected_arm: String,
    theta_lon_hi: Option<f64>,
    theta_sep_hi: Option<f64>,
}

fn execute_track_a_arm(
    bundle: &TrackABundle,
    arm: TrackAArm,
    rtol: f64,
    atol: f64,
    dense_output: bool,
    sparse_cache: &mut Option<PreparedSparseCache>,
    a3_ws: &mut CausalRouteWorkspace,
) -> TrackAExecOut {
    let tf = bundle.case.duration();
    let span = (0.0, tf);
    let y0 = bundle.case.y0();
    let h0 = 1.0e-6;
    let guard = WallCapGuard::new(PER_CALL_WALL_CAP_S);
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0,
        max_steps: 10_000,
        dense_output,
        ..Options::default()
    };

    let from_sol = |res: Result<Solution, SolveError>, arm_name: &str| -> TrackAExecOut {
        match res {
            Ok(sol) => {
                let ok = sol.is_success();
                let yf = sol.final_state().map(|s| s.to_vec());
                TrackAExecOut {
                    success: ok,
                    status: if ok {
                        "success".into()
                    } else {
                        format!("{:?}", sol.status)
                    },
                    error_message: if ok {
                        None
                    } else {
                        Some(format!("{:?}", sol.status))
                    },
                    y_final: yf,
                    work: sol.stats.counters,
                    accepted_steps: sol.stats.accepted_steps,
                    rejected_steps: sol.stats.rejected_steps,
                    attempts: sol.stats.attempts,
                    selected_arm: arm_name.into(),
                    theta_lon_hi: None,
                    theta_sep_hi: None,
                    solution: Some(sol),
                }
            }
            Err(e) => {
                let msg = e.to_string();
                let status = if msg.contains("wall cap") {
                    "timeout".into()
                } else {
                    "typed_failure".into()
                };
                TrackAExecOut {
                    success: false,
                    status,
                    error_message: Some(msg),
                    y_final: None,
                    solution: None,
                    work: WorkRecord::default(),
                    accepted_steps: 0,
                    rejected_steps: 0,
                    attempts: 0,
                    selected_arm: arm_name.into(),
                    theta_lon_hi: None,
                    theta_sep_hi: None,
                }
            }
        }
    };

    let from_routed = |res: Result<CausalRoutedSolution, SolveError>| -> TrackAExecOut {
        match res {
            Ok(routed) => {
                let ok = routed.solution.is_success();
                let yf = routed.solution.final_state().map(|s| s.to_vec());
                let selected_arm = routed.decision.arm.as_str().to_string();
                let theta_lon_hi = routed
                    .decision
                    .pencil_probe
                    .as_ref()
                    .and_then(|p| p.theta_lon_hi);
                let theta_sep_hi = routed
                    .decision
                    .pencil_probe
                    .as_ref()
                    .and_then(|p| p.theta_sep_hi);
                let sol_clone = routed.solution.clone();
                let work = routed.total_charged_work;
                let acc = sol_clone.stats.accepted_steps;
                let rej = sol_clone.stats.rejected_steps;
                let att = sol_clone.stats.attempts;
                TrackAExecOut {
                    success: ok,
                    status: if ok {
                        "success".into()
                    } else {
                        format!("{:?}", sol_clone.status)
                    },
                    error_message: if ok {
                        None
                    } else {
                        Some(format!("{:?}", sol_clone.status))
                    },
                    y_final: yf,
                    solution: Some(sol_clone),
                    work,
                    accepted_steps: acc,
                    rejected_steps: rej,
                    attempts: att,
                    selected_arm,
                    theta_lon_hi,
                    theta_sep_hi,
                }
            }
            Err(e) => {
                let msg = e.to_string();
                let status = if msg.contains("wall cap") {
                    "timeout".into()
                } else {
                    "typed_failure".into()
                };
                TrackAExecOut {
                    success: false,
                    status,
                    error_message: Some(msg),
                    y_final: None,
                    solution: None,
                    work: WorkRecord::default(),
                    accepted_steps: 0,
                    rejected_steps: 0,
                    attempts: 0,
                    selected_arm: arm.as_str().into(),
                    theta_lon_hi: None,
                    theta_sep_hi: None,
                }
            }
        }
    };

    match arm {
        TrackAArm::FrgImexPencilTx => {
            let p = build_track_a_problem(&bundle.case, Some(&bundle.pattern), &guard);
            let desc = bundle.descriptor();
            let res = VigilODE::solve_routed_causal_with_workspace(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::FrgImexPencilTx,
                &desc,
                a3_ws,
            );
            from_routed(res)
        }
        TrackAArm::A3Cand1StaticTx => {
            let p = build_track_a_problem(&bundle.case, Some(&bundle.pattern), &guard);
            let desc = bundle.descriptor();
            let res = VigilODE::solve_routed_causal_with_workspace(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::Cand1StaticTx,
                &desc,
                a3_ws,
            );
            from_routed(res)
        }
        TrackAArm::SparseLuSymReuse => {
            let p = build_track_a_problem(&bundle.case, Some(&bundle.pattern), &guard);
            if sparse_cache.is_none() {
                match PreparedSparseCache::new(&bundle.pattern, SparseLuPath::FlopThreshold) {
                    Ok(c) => *sparse_cache = Some(c),
                    Err(e) => return from_sol(Err(e), arm.as_str()),
                }
            }
            let res = sparse_cache
                .as_mut()
                .expect("populated")
                .solve(&p, span, y0, &opts);
            from_sol(res, arm.as_str())
        }
        TrackAArm::S04Dc1 => {
            if dense_output {
                return from_sol(
                    Err(SolveError::Unsupported(
                        vigilode::Unsupported::StagePreconditionerRequiresMatrixFreeRoute,
                    )),
                    arm.as_str(),
                );
            }
            let pc = bundle.pc.operator();
            let ode = build_track_a_ode(&bundle.case, &guard);
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                initial_step: h0,
                max_attempts: 10_000,
                ..AdaptiveStepConfig::default()
            };
            let schedule = OutputSchedule::new(vec![0.0, tf]).unwrap();
            let res = integrate_rodas5p_mf_fast_observed_preconditioned_with_probe(
                &ode,
                span,
                y0,
                &adaptive,
                &schedule,
                MfPreconditionedOptions {
                    linear: RoutingOptions::default().matrix_free,
                    policy: MfStageSolvePolicy::ColumnTestedDoubling,
                    preconditioner: pc,
                },
                1,
                ResidualAccounting::ReuseConfirmed,
                None,
            );
            match res {
                Ok(r) => {
                    let s = r.inner.result;
                    let ok = s.observed.success
                        && s.observed.t.last() == Some(&tf)
                        && s.observed
                            .y
                            .last()
                            .is_some_and(|y| y.iter().all(|v| v.is_finite()));
                    TrackAExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok {
                            None
                        } else {
                            Some(s.observed.message.clone())
                        },
                        y_final: s.observed.y.last().cloned(),
                        solution: None,
                        work: work_counters_to_record(&s.observed.counters),
                        accepted_steps: s.accepted_steps,
                        rejected_steps: s.rejected_steps,
                        attempts: s.attempts,
                        selected_arm: arm.as_str().into(),
                        theta_lon_hi: None,
                        theta_sep_hi: None,
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    TrackAExecOut {
                        success: false,
                        status: if msg.contains("wall cap") {
                            "timeout".into()
                        } else {
                            "typed_failure".into()
                        },
                        error_message: Some(msg),
                        y_final: None,
                        solution: None,
                        work: WorkRecord::default(),
                        accepted_steps: 0,
                        rejected_steps: 0,
                        attempts: 0,
                        selected_arm: arm.as_str().into(),
                        theta_lon_hi: None,
                        theta_sep_hi: None,
                    }
                }
            }
        }
        TrackAArm::Rc2Banded => {
            let p = build_track_a_problem(&bundle.case, Some(&bundle.pattern), &guard);
            let res = Rodas5p::solve(&p, span, y0, &opts);
            from_sol(res, arm.as_str())
        }
    }
}

fn track_a_reference_endpoint(bundle: &TrackABundle) -> (Vec<f64>, &'static str) {
    let tf = bundle.case.duration();
    let y0 = bundle.case.y0();
    let guard = WallCapGuard::new(120.0);
    let opts = Options {
        rtol: 1.0e-9,
        atol: Atol::Scalar(1.0e-11),
        h0: 1.0e-6,
        max_steps: 40_000,
        ..Options::default()
    };
    if bundle.case.k() == 1.0
        && bundle.case.q_scale() == 0.0
        && let Some(stages) = bundle.stages.as_ref()
    {
        let p = build_track_a_problem(&bundle.case, None, &guard);
        let sol = VigilODE::solve_separable(&p, (0.0, tf), y0, &opts, stages)
            .expect("separable reference solve");
        assert!(
            sol.is_success(),
            "separable ref failed on {}",
            bundle.case.id()
        );
        return (
            sol.final_state().unwrap().to_vec(),
            "separable_verified_paired(1e-9,1e-11)",
        );
    }
    let p = build_track_a_problem(&bundle.case, Some(&bundle.pattern), &guard);
    let mut cache = PreparedSparseCache::new(&bundle.pattern, SparseLuPath::FlopThreshold)
        .expect("sparse ref cache");
    let sol = cache
        .solve(&p, (0.0, tf), y0, &opts)
        .expect("sparse ref solve");
    assert!(
        sol.is_success(),
        "sparse ref failed on {}",
        bundle.case.id()
    );
    (
        sol.final_state().unwrap().to_vec(),
        "sparse_lu_sym_reuse(1e-9,1e-11)",
    )
}

fn run_suite_track_a() -> Value {
    let ladder = [
        1.0e-2_f64, 3.0e-3, 1.0e-3, 3.0e-4, 1.0e-4, 3.0e-5, 1.0e-5, 3.0e-6, 1.0e-6, 3.0e-7, 1.0e-7,
    ];
    let mut specs: Vec<(&'static str, Vec<f64>)> = Vec::new();
    for id in [
        "A-H1", "A-H2", "A-H3", "A-H4", "A-H5", "A-H6", "A-H7", "A-H8",
    ] {
        specs.push((id, vec![1.0e-4, 1.0e-6]));
    }
    specs.push(("UC_S1_64x128", vec![1.0e-3, 1.0e-5]));
    specs.push(("UC_S1_96x192", vec![1.0e-3, 1.0e-5]));

    let mut rows = Vec::new();
    let mut dense_specs: Vec<(&'static str, f64, f64, f64)> = Vec::new();
    let mut speedups_vs_cand1 = Vec::new();
    let mut speedups_vs_sparse = Vec::new();
    let mut speedups_vs_s04 = Vec::new();
    let mut speedups_vs_rc2 = Vec::new();
    let mut frg_matched = 0usize;

    for (case_id, targets) in &specs {
        eprintln!("[track_a] preparing {case_id}...");
        let bundle = TrackABundle::new(case_id);
        let (y_ref, ref_method) = track_a_reference_endpoint(&bundle);

        // Calibrate each arm across the fixed tolerance ladder once per case.
        struct CalibEntry {
            rtol: f64,
            atol: f64,
            rel_l2_err: f64,
            rel_inf_err: f64,
            selected_arm: String,
            theta_lon_hi: Option<f64>,
            theta_sep_hi: Option<f64>,
            work: WorkRecord,
            accepted_steps: usize,
            rejected_steps: usize,
            attempts: usize,
        }
        let mut arm_calibs: Vec<(TrackAArm, Vec<CalibEntry>, Option<String>)> = Vec::new();

        for arm in TrackAArm::all() {
            let mut entries = Vec::new();
            let mut stop_reason: Option<String> = None;
            let mut sparse_cache: Option<PreparedSparseCache> = None;
            let mut a3_ws = CausalRouteWorkspace::new();
            for &rtol in &ladder {
                let atol = 1.0e-3 * rtol;
                let out = execute_track_a_arm(
                    &bundle,
                    arm,
                    rtol,
                    atol,
                    false,
                    &mut sparse_cache,
                    &mut a3_ws,
                );
                if out.success
                    && let Some(ref yf) = out.y_final
                {
                    let err_l2 = rel_l2_err(yf, &y_ref);
                    let err_inf = rel_inf_vr5a(yf, &y_ref);
                    entries.push(CalibEntry {
                        rtol,
                        atol,
                        rel_l2_err: err_l2,
                        rel_inf_err: err_inf,
                        selected_arm: out.selected_arm,
                        theta_lon_hi: out.theta_lon_hi,
                        theta_sep_hi: out.theta_sep_hi,
                        work: out.work,
                        accepted_steps: out.accepted_steps,
                        rejected_steps: out.rejected_steps,
                        attempts: out.attempts,
                    });
                } else {
                    stop_reason = Some(format!(
                        "{}: {}",
                        out.status,
                        out.error_message.unwrap_or_default()
                    ));
                    break;
                }
            }
            arm_calibs.push((arm, entries, stop_reason));
        }

        for &target in targets {
            let mut matched_arms: Vec<(TrackAArm, &CalibEntry)> = Vec::new();
            let mut arm_summary = serde_json::Map::new();

            for (arm, entries, stop_reason) in &arm_calibs {
                let best = entries
                    .iter()
                    .filter(|e| e.rel_l2_err <= target)
                    .max_by(|a, b| a.rtol.total_cmp(&b.rtol));
                if let Some(b) = best {
                    matched_arms.push((*arm, b));
                    arm_summary.insert(
                        arm.as_str().into(),
                        json!({
                            "status": "matched",
                            "rtol": b.rtol,
                            "atol": b.atol,
                            "rel_l2_err": b.rel_l2_err,
                            "rel_inf_err": b.rel_inf_err,
                            "selected_arm": b.selected_arm,
                            "theta_lon_hi": b.theta_lon_hi,
                            "theta_sep_hi": b.theta_sep_hi,
                            "accepted_steps": b.accepted_steps,
                            "rejected_steps": b.rejected_steps,
                            "attempts": b.attempts,
                            "work": b.work,
                        }),
                    );
                } else {
                    arm_summary.insert(
                        arm.as_str().into(),
                        json!({
                            "status": "unmatched",
                            "stop_reason": stop_reason,
                            "best_rel_l2_err": entries.iter().map(|e| e.rel_l2_err).fold(f64::INFINITY, f64::min),
                        }),
                    );
                }
            }

            // Paired Core-0 timing across matched arms
            if !matched_arms.is_empty() {
                let k = matched_arms.len();
                let mut sc: Vec<Option<PreparedSparseCache>> = (0..k)
                    .map(|i| {
                        if matched_arms[i].0 == TrackAArm::SparseLuSymReuse {
                            PreparedSparseCache::new(&bundle.pattern, SparseLuPath::FlopThreshold)
                                .ok()
                        } else {
                            None
                        }
                    })
                    .collect();
                let mut wss: Vec<CausalRouteWorkspace> =
                    (0..k).map(|_| CausalRouteWorkspace::new()).collect();

                TRACK_ALLOC.store(false, Ordering::SeqCst);
                for _ in 0..BENCH_WARMUPS {
                    for i in 0..k {
                        let (arm, ce) = matched_arms[i];
                        let _ = execute_track_a_arm(
                            &bundle,
                            arm,
                            ce.rtol,
                            ce.atol,
                            false,
                            &mut sc[i],
                            &mut wss[i],
                        );
                    }
                }
                let mut wall_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
                let mut cpu_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
                for b in 0..BENCH_BLOCKS {
                    for off in 0..k {
                        let i = (b + off) % k;
                        let (arm, ce) = matched_arms[i];
                        let w0 = Instant::now();
                        let c0 = process_cpu_ns();
                        let out = execute_track_a_arm(
                            &bundle,
                            arm,
                            ce.rtol,
                            ce.atol,
                            false,
                            &mut sc[i],
                            &mut wss[i],
                        );
                        let dt = w0.elapsed().as_nanos() as u64;
                        let dc = process_cpu_ns().saturating_sub(c0);
                        if out.success {
                            wall_ns[i].push(dt);
                            cpu_ns[i].push(dc);
                        }
                    }
                }
                for i in 0..k {
                    let name = matched_arms[i].0.as_str();
                    if let Some(obj) = arm_summary.get_mut(name).and_then(|v| v.as_object_mut()) {
                        obj.insert("median_wall_ms".into(), json!(median_ms(&wall_ns[i])));
                        obj.insert("median_cpu_ms".into(), json!(median_ms(&cpu_ns[i])));
                        obj.insert("timing_authority".into(), json!("diagnostic_only"));
                    }
                }
            }

            let frg_ms = arm_summary
                .get("frg_imex_pencil_tx")
                .and_then(|v| v["median_wall_ms"].as_f64());
            let speedup_vs = |other: &str| -> Option<f64> {
                let f = frg_ms?;
                let o = arm_summary
                    .get(other)
                    .and_then(|v| v["median_wall_ms"].as_f64())?;
                if f > 0.0 && o > 0.0 {
                    Some(o / f)
                } else {
                    None
                }
            };
            let sp_cand1 = speedup_vs("a3_cand1_static_tx");
            let sp_sparse = speedup_vs("sparse_lu_sym_reuse");
            let sp_s04 = speedup_vs("s04_dc1");
            let sp_rc2 = speedup_vs("rc2_banded");

            if let Some(sp) = sp_cand1 {
                speedups_vs_cand1.push(sp);
            }
            if let Some(sp) = sp_sparse {
                speedups_vs_sparse.push(sp);
            }
            if let Some(sp) = sp_s04 {
                speedups_vs_s04.push(sp);
            }
            if let Some(sp) = sp_rc2 {
                speedups_vs_rc2.push(sp);
            }

            let frg_entry = &arm_summary["frg_imex_pencil_tx"];
            if frg_entry["status"].as_str() == Some("matched") {
                frg_matched += 1;
                if let (Some(mr), Some(ma)) =
                    (frg_entry["rtol"].as_f64(), frg_entry["atol"].as_f64())
                {
                    dense_specs.push((case_id, target, mr, ma));
                }
            } else {
                dense_specs.push((case_id, target, target, 1.0e-3 * target));
            }

            rows.push(json!({
                "case_id": case_id,
                "geometry": bundle.case.geometry_label(),
                "n": bundle.case.n(),
                "target": target,
                "reference_method": ref_method,
                "frg_selected_arm": frg_entry.get("selected_arm").cloned().unwrap_or(Value::Null),
                "theta_lon_hi": frg_entry.get("theta_lon_hi").cloned().unwrap_or(Value::Null),
                "theta_sep_hi": frg_entry.get("theta_sep_hi").cloned().unwrap_or(Value::Null),
                "frg_rel_l2_err": frg_entry.get("rel_l2_err").cloned().unwrap_or(Value::Null),
                "frg_median_wall_ms": frg_entry.get("median_wall_ms").cloned().unwrap_or(Value::Null),
                "speedup_vs_a3_cand1_static_tx": sp_cand1,
                "speedup_vs_sparse_lu_sym_reuse": sp_sparse,
                "speedup_vs_s04_dc1": sp_s04,
                "speedup_vs_rc2_banded": sp_rc2,
                "timing_authority": "diagnostic_only",
                "arms": arm_summary,
            }));
        }
    }

    // Dense-output Uniform(11) verification on ALL 20 Track A rows at matched tolerances.
    struct DenseRefEntry {
        bundle: TrackABundle,
        times: Vec<f64>,
        ref_states: Vec<Vec<f64>>,
    }
    let mut dense_rows = Vec::new();
    let mut ref_cache_map: std::collections::BTreeMap<&'static str, DenseRefEntry> =
        std::collections::BTreeMap::new();
    for &(case_id, target, rtol_m, atol_m) in &dense_specs {
        eprintln!("[track_a] dense_output check on {case_id} (target={target:.0e})...");
        if !ref_cache_map.contains_key(case_id) {
            let bundle = TrackABundle::new(case_id);
            let tf = bundle.case.duration();
            let times = uniform11_times(tf);
            let y0 = bundle.case.y0().to_vec();
            let guard = WallCapGuard::new(120.0);
            let ref_opts = Options {
                rtol: 1.0e-9,
                atol: Atol::Scalar(1.0e-11),
                h0: 1.0e-6,
                max_steps: 40_000,
                ..Options::default()
            };
            let mut ref_cache =
                PreparedSparseCache::new(&bundle.pattern, SparseLuPath::FlopThreshold)
                    .expect("sparse ref cache");
            let mut ref_states = Vec::with_capacity(11);
            ref_states.push(y0.clone());
            for &tk in times.iter().skip(1) {
                let p_ref = build_track_a_problem(&bundle.case, Some(&bundle.pattern), &guard);
                let sol_k = ref_cache
                    .solve(&p_ref, (0.0, tk), &y0, &ref_opts)
                    .expect("dense ref solve");
                assert!(sol_k.is_success());
                ref_states.push(sol_k.final_state().unwrap().to_vec());
            }
            ref_cache_map.insert(
                case_id,
                DenseRefEntry {
                    bundle,
                    times,
                    ref_states,
                },
            );
        }
        let DenseRefEntry {
            bundle,
            times,
            ref_states,
        } = &ref_cache_map[case_id];
        let tf = bundle.case.duration();
        let mut sc = None;
        let mut ws = CausalRouteWorkspace::new();
        let out = execute_track_a_arm(
            bundle,
            TrackAArm::FrgImexPencilTx,
            rtol_m,
            atol_m,
            true,
            &mut sc,
            &mut ws,
        );
        let (max_u11_l2, max_u11_inf, at_into_allocs) = if out.success
            && let Some(ref sol) = out.solution
        {
            let mut ml2 = 0.0_f64;
            let mut minf = 0.0_f64;
            for (k, &tk) in times.iter().enumerate() {
                if let Some(yk) = sol.at(tk) {
                    ml2 = ml2.max(rel_l2_err(&yk, &ref_states[k]));
                    minf = minf.max(rel_inf_vr5a(&yk, &ref_states[k]));
                } else {
                    ml2 = f64::INFINITY;
                    minf = f64::INFINITY;
                }
            }
            let mut buf = vec![0.0; bundle.case.n()];
            let (_, snap) = with_alloc_tracking(|| sol.at_into(0.5 * tf, &mut buf));
            (ml2, minf, snap.allocation_count)
        } else {
            (f64::INFINITY, f64::INFINITY, u64::MAX)
        };

        dense_rows.push(json!({
            "case_id": case_id,
            "n": bundle.case.n(),
            "target": target,
            "rtol": rtol_m,
            "atol": atol_m,
            "success": out.success,
            "selected_arm": out.selected_arm,
            "theta_lon_hi": out.theta_lon_hi,
            "theta_sep_hi": out.theta_sep_hi,
            "uniform11_max_rel_l2_err": max_u11_l2,
            "uniform11_max_rel_inf_err": max_u11_inf,
            "at_into_allocs": at_into_allocs,
            "accepted_steps": out.accepted_steps,
            "work": out.work,
        }));
    }

    json!({
        "schema": "vigilode-imex-frg-track-a-nonregression-v1",
        "timing_authority": "diagnostic_only",
        "warmups": BENCH_WARMUPS,
        "blocks": BENCH_BLOCKS,
        "tolerance_ladder": ladder,
        "endpoint_rows_total": rows.len(),
        "frg_matched_rows": frg_matched,
        "summary": {
            "median_speedup_vs_a3_cand1_static_tx": median_f64(&speedups_vs_cand1),
            "geomean_speedup_vs_a3_cand1_static_tx": geomean_f64(&speedups_vs_cand1),
            "median_speedup_vs_sparse_lu_sym_reuse": median_f64(&speedups_vs_sparse),
            "geomean_speedup_vs_sparse_lu_sym_reuse": geomean_f64(&speedups_vs_sparse),
            "median_speedup_vs_s04_dc1": median_f64(&speedups_vs_s04),
            "geomean_speedup_vs_s04_dc1": geomean_f64(&speedups_vs_s04),
            "median_speedup_vs_rc2_banded": median_f64(&speedups_vs_rc2),
            "geomean_speedup_vs_rc2_banded": geomean_f64(&speedups_vs_rc2),
        },
        "rows": rows,
        "dense_output_uniform11": dense_rows,
    })
}

// ===========================================================================
// PART 2: Track G Models (exact definitions from dual_g4_holdout.rs)
// ===========================================================================

#[derive(Clone)]
struct GHoldoutModel {
    id: &'static str,
    family: &'static str,
    n: usize,
    rate: f64,
    omega: f64,
    coupling: f64,
    duration: f64,
    manufactured: bool,
}

impl GHoldoutModel {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "G-H1" => Some(Self {
                id: "G-H1",
                family: "linear_diagonal",
                n: 32,
                rate: 100.0,
                omega: 0.0,
                coupling: 0.0,
                duration: 1.0,
                manufactured: false,
            }),
            "G-H2" => Some(Self {
                id: "G-H2",
                family: "linear_diagonal",
                n: 128,
                rate: 10_000.0,
                omega: 0.0,
                coupling: 0.0,
                duration: 0.2,
                manufactured: false,
            }),
            "G-H3" => Some(Self {
                id: "G-H3",
                family: "damped_rotation",
                n: 32,
                rate: 1.0,
                omega: 30.0,
                coupling: 0.0,
                duration: 1.0,
                manufactured: false,
            }),
            "G-H4" => Some(Self {
                id: "G-H4",
                family: "damped_rotation",
                n: 128,
                rate: 3.0,
                omega: 250.0,
                coupling: 0.0,
                duration: 0.4,
                manufactured: false,
            }),
            "G-H5" => Some(Self {
                id: "G-H5",
                family: "nonnormal_chain",
                n: 64,
                rate: 40.0,
                omega: 0.0,
                coupling: 35.0,
                duration: 0.5,
                manufactured: false,
            }),
            "G-H6" => Some(Self {
                id: "G-H6",
                family: "nonnormal_chain",
                n: 128,
                rate: 200.0,
                omega: 0.0,
                coupling: 180.0,
                duration: 0.2,
                manufactured: false,
            }),
            "G-H7" => Some(Self {
                id: "G-H7",
                family: "nonlinear_tracking",
                n: 64,
                rate: 80.0,
                omega: 3.0,
                coupling: 0.1,
                duration: 1.0,
                manufactured: false,
            }),
            "G-H8" => Some(Self {
                id: "G-H8",
                family: "nonlinear_tracking",
                n: 128,
                rate: 800.0,
                omega: 12.0,
                coupling: 0.1,
                duration: 0.4,
                manufactured: false,
            }),
            "G-H9" => Some(Self {
                id: "G-H9",
                family: "reentrant_tracking",
                n: 64,
                rate: 100.0,
                omega: 8.0,
                coupling: 0.1,
                duration: 1.0,
                manufactured: false,
            }),
            "G-H10" => Some(Self {
                id: "G-H10",
                family: "reentrant_tracking",
                n: 128,
                rate: 500.0,
                omega: 20.0,
                coupling: 0.1,
                duration: 0.5,
                manufactured: false,
            }),
            "G-H11" => Some(Self {
                id: "G-H11",
                family: "mixed_blocks",
                n: 128,
                rate: 200.0,
                omega: 80.0,
                coupling: 15.0,
                duration: 0.5,
                manufactured: false,
            }),
            "G-H12" => Some(Self {
                id: "G-H12",
                family: "nonstiff_control",
                n: 32,
                rate: 1.0,
                omega: 2.0,
                coupling: 0.0,
                duration: 1.0,
                manufactured: false,
            }),
            "G-H12-N16" => Some(Self {
                id: "G-H12-N16",
                family: "nonstiff_control",
                n: 16,
                rate: 1.0,
                omega: 2.0,
                coupling: 0.0,
                duration: 1.0,
                manufactured: false,
            }),
            _ => None,
        }
    }

    fn is_autonomous(&self) -> bool {
        !matches!(self.family, "nonlinear_tracking" | "reentrant_tracking")
    }

    #[inline(always)]
    fn star_terms(i: usize, t: f64) -> (f64, f64, f64) {
        let freq = (1 + (i % 5)) as f64;
        let phase = 0.2 * (i % 7) as f64;
        let arg = freq * t + phase;
        let (s, c) = arg.sin_cos();
        let ys = 1.0 + 0.1 * s;
        let dys = 0.1 * freq * c;
        let d2ys = -0.1 * freq * freq * s;
        (ys, dys, d2ys)
    }

    fn y_star_vec(&self, t: f64) -> Vec<f64> {
        (0..self.n).map(|i| Self::star_terms(i, t).0).collect()
    }

    fn y0(&self) -> Vec<f64> {
        if self.is_autonomous() {
            (0..self.n)
                .map(|i| (0.1 * (i + 1) as f64).sin() + 0.25 * (0.17 * (i + 1) as f64).cos())
                .collect()
        } else if self.manufactured {
            self.y_star_vec(0.0)
        } else {
            (0..self.n)
                .map(|i| Self::star_terms(i, 0.0).0 + 0.02 * (i as f64).cos())
                .collect()
        }
    }

    fn apply_l0(&self, v: &[f64], out: &mut [f64]) {
        match self.family {
            "linear_diagonal" => {
                for i in 0..self.n {
                    let expo = if self.n > 1 {
                        i as f64 / (self.n - 1) as f64
                    } else {
                        0.0
                    };
                    out[i] = -self.rate.powf(expo) * v[i];
                }
            }
            "damped_rotation" | "nonstiff_control" | "mixed_blocks" => {
                let blocks = self.n / 2;
                for j in 0..blocks {
                    let scale = if blocks > 1 {
                        0.2 + 0.8 * (j as f64 / (blocks - 1) as f64)
                    } else {
                        1.0
                    };
                    let w = self.omega * scale;
                    let a = 2 * j;
                    let b = a + 1;
                    out[a] = -self.rate * v[a] - w * v[b];
                    out[b] = w * v[a] - self.rate * v[b];
                }
                if self.family == "mixed_blocks" {
                    for i in 0..self.n.saturating_sub(2) {
                        out[i] += self.coupling * v[i + 2];
                    }
                }
            }
            "nonnormal_chain" => {
                for i in 0..self.n {
                    out[i] = -self.rate * v[i];
                    if i + 1 < self.n {
                        out[i] += self.coupling * v[i + 1];
                    }
                }
            }
            "nonlinear_tracking" | "reentrant_tracking" => {
                for i in 0..self.n {
                    let frac = if self.n > 1 {
                        i as f64 / (self.n - 1) as f64
                    } else {
                        0.0
                    };
                    out[i] = -self.rate * (0.2 + 0.8 * frac) * v[i];
                }
                for j in 0..(self.n / 2) {
                    let a = 2 * j;
                    let b = a + 1;
                    out[a] -= self.omega * v[b];
                    out[b] += self.omega * v[a];
                }
            }
            other => panic!("unknown GHoldoutModel family: {other}"),
        }
    }

    #[inline(always)]
    fn scale(&self, t: f64) -> f64 {
        if self.family == "reentrant_tracking" {
            let s = (TAU * t / self.duration).sin();
            1.0 + 9.0 * s * s
        } else {
            1.0
        }
    }

    #[inline(always)]
    fn dscale(&self, t: f64) -> f64 {
        if self.family == "reentrant_tracking" {
            (18.0 * PI / self.duration) * (2.0 * TAU * t / self.duration).sin()
        } else {
            0.0
        }
    }

    fn rhs(&self, t: f64, u: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            self.apply_l0(u, out);
            return;
        }
        let sc = self.scale(t);
        for j in 0..(self.n / 2) {
            let a = 2 * j;
            let b = a + 1;
            let (ysa, dysa, _) = Self::star_terms(a, t);
            let (ysb, dysb, _) = Self::star_terms(b, t);
            let ea = u[a] - ysa;
            let eb = u[b] - ysb;
            let fa = if self.n > 1 {
                a as f64 / (self.n - 1) as f64
            } else {
                0.0
            };
            let fb = if self.n > 1 {
                b as f64 / (self.n - 1) as f64
            } else {
                0.0
            };
            let l0a = -self.rate * (0.2 + 0.8 * fa) * ea - self.omega * eb;
            let l0b = -self.rate * (0.2 + 0.8 * fb) * eb + self.omega * ea;
            out[a] = dysa + sc * l0a - self.coupling * ea * ea * ea;
            out[b] = dysb + sc * l0b - self.coupling * eb * eb * eb;
        }
    }

    fn jvp(&self, t: f64, u: &[f64], v: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            self.apply_l0(v, out);
            return;
        }
        self.apply_l0(v, out);
        let sc = self.scale(t);
        for i in 0..self.n {
            let ys = Self::star_terms(i, t).0;
            let e = u[i] - ys;
            out[i] = sc * out[i] - 3.0 * self.coupling * e * e * v[i];
        }
    }

    fn df_dt(&self, t: f64, u: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            out.fill(0.0);
            return;
        }
        let sc = self.scale(t);
        let dsc = self.dscale(t);
        for j in 0..(self.n / 2) {
            let a = 2 * j;
            let b = a + 1;
            let (ysa, dysa, d2ysa) = Self::star_terms(a, t);
            let (ysb, dysb, d2ysb) = Self::star_terms(b, t);
            let ea = u[a] - ysa;
            let eb = u[b] - ysb;
            let fa = if self.n > 1 {
                a as f64 / (self.n - 1) as f64
            } else {
                0.0
            };
            let fb = if self.n > 1 {
                b as f64 / (self.n - 1) as f64
            } else {
                0.0
            };
            let la = -self.rate * (0.2 + 0.8 * fa);
            let lb = -self.rate * (0.2 + 0.8 * fb);
            let l0_diff_a = la * ea - self.omega * eb;
            let l0_diff_b = lb * eb + self.omega * ea;
            let l0_dys_a = la * dysa - self.omega * dysb;
            let l0_dys_b = lb * dysb + self.omega * dysa;
            out[a] = d2ysa + dsc * l0_diff_a - sc * l0_dys_a + 3.0 * self.coupling * ea * ea * dysa;
            out[b] = d2ysb + dsc * l0_diff_b - sc * l0_dys_b + 3.0 * self.coupling * eb * eb * dysb;
        }
    }

    fn dense_jacobian(&self, t: f64, u: &[f64]) -> DenseMatrix {
        let mut jac = DenseMatrix::zeros(self.n, self.n);
        match self.family {
            "linear_diagonal" => {
                for i in 0..self.n {
                    let expo = if self.n > 1 {
                        i as f64 / (self.n - 1) as f64
                    } else {
                        0.0
                    };
                    jac[(i, i)] = -self.rate.powf(expo);
                }
            }
            "damped_rotation" | "nonstiff_control" | "mixed_blocks" => {
                let blocks = self.n / 2;
                for j in 0..blocks {
                    let scale = if blocks > 1 {
                        0.2 + 0.8 * (j as f64 / (blocks - 1) as f64)
                    } else {
                        1.0
                    };
                    let w = self.omega * scale;
                    let a = 2 * j;
                    let b = a + 1;
                    jac[(a, a)] = -self.rate;
                    jac[(a, b)] = -w;
                    jac[(b, a)] = w;
                    jac[(b, b)] = -self.rate;
                }
                if self.family == "mixed_blocks" {
                    for i in 0..self.n.saturating_sub(2) {
                        jac[(i, i + 2)] = self.coupling;
                    }
                }
            }
            "nonnormal_chain" => {
                for i in 0..self.n {
                    jac[(i, i)] = -self.rate;
                    if i + 1 < self.n {
                        jac[(i, i + 1)] = self.coupling;
                    }
                }
            }
            "nonlinear_tracking" | "reentrant_tracking" => {
                let sc = self.scale(t);
                for i in 0..self.n {
                    let frac = if self.n > 1 {
                        i as f64 / (self.n - 1) as f64
                    } else {
                        0.0
                    };
                    let ys = Self::star_terms(i, t).0;
                    let e = u[i] - ys;
                    jac[(i, i)] =
                        sc * (-self.rate * (0.2 + 0.8 * frac)) - 3.0 * self.coupling * e * e;
                }
                for j in 0..(self.n / 2) {
                    let a = 2 * j;
                    let b = a + 1;
                    jac[(a, b)] = -sc * self.omega;
                    jac[(b, a)] = sc * self.omega;
                }
            }
            other => panic!("unknown family: {other}"),
        }
        jac
    }

    fn build_ode(&self, guard: &WallCapGuard) -> OdeProblem {
        let mr = Arc::new(self.clone());
        let mj = Arc::clone(&mr);
        let mt = Arc::clone(&mr);
        let g_r = guard.clone();
        let g_j = guard.clone();
        let g_t = guard.clone();
        let auto = self.is_autonomous();
        type DfDtCb = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
        let df_dt_cb: Option<DfDtCb> = if auto {
            None
        } else {
            Some(Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                g_t.check_core()?;
                mt.df_dt(t, y, out);
                Ok(())
            }))
        };
        OdeProblem::new(
            self.id,
            self.n,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                g_r.check_core()?;
                mr.rhs(t, y, out);
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(
                move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    g_j.check_core()?;
                    mj.jvp(t, y, v, out);
                    Ok(())
                },
            )),
            df_dt_cb,
            auto,
            None,
            None,
        )
        .unwrap()
    }

    fn build_dense_ref_ode(&self) -> OdeProblem {
        let mr = Arc::new(self.clone());
        let mjac = Arc::clone(&mr);
        let mjvp = Arc::clone(&mr);
        let mt = Arc::clone(&mr);
        let auto = self.is_autonomous();
        type DfDtCb = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
        let df_dt_cb: Option<DfDtCb> = if auto {
            None
        } else {
            Some(Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                mt.df_dt(t, y, out);
                Ok(())
            }))
        };
        OdeProblem::new(
            self.id,
            self.n,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                mr.rhs(t, y, out);
                Ok(())
            }),
            None,
            Some(Arc::new(move |t: f64, y: &[f64]| {
                Ok(mjac.dense_jacobian(t, y))
            })),
            Some(Arc::new(
                move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    mjvp.jvp(t, y, v, out);
                    Ok(())
                },
            )),
            df_dt_cb,
            auto,
            None,
            None,
        )
        .unwrap()
    }
}

const MAX_ANA_N: usize = 8;

#[derive(Clone, Copy)]
struct AnalyticModel {
    id: usize,
    n: usize,
    a: [[f64; MAX_ANA_N]; MAX_ANA_N],
    b: [f64; MAX_ANA_N],
    initial: [f64; MAX_ANA_N],
    quadratic: bool,
}

impl AnalyticModel {
    fn from_id(id: &str) -> Option<Self> {
        let rest = id.strip_prefix('P')?;
        let num: usize = rest.parse().ok()?;
        if (1..=12).contains(&num) {
            Some(Self::new(num))
        } else {
            None
        }
    }

    fn new(id: usize) -> Self {
        let (n, k) = match id {
            1 | 9 => (1, 0.0),
            2 | 10 => (2, 0.0),
            3 | 11 => (4, 0.0),
            4 | 12 => (8, 0.0),
            5 => (2, 4.0),
            6 => (2, 16.0),
            7 => (4, 4.0),
            8 => (8, 2.0),
            _ => unreachable!(),
        };
        let mut m = Self {
            id,
            n,
            a: [[0.0; MAX_ANA_N]; MAX_ANA_N],
            b: [0.0; MAX_ANA_N],
            initial: [0.0; MAX_ANA_N],
            quadratic: id >= 9,
        };
        if (5..=8).contains(&id) {
            for i in 0..n {
                m.a[i][i] = -1.0;
                if i + 1 < n {
                    m.a[i][i + 1] = k;
                }
            }
            m.initial[n - 1] = 1.0;
        } else {
            let lams = [1.0, 10.0, 100.0, 1000.0];
            for i in 0..n {
                let l = lams[i % 4];
                m.a[i][i] = -l;
                if m.quadratic {
                    m.initial[i] = 1.0 / (4.0 * (i + 1) as f64);
                } else {
                    m.b[i] = l / ((i + 2) as f64);
                    m.initial[i] = 1.0 / ((i + 1) as f64);
                }
            }
        }
        m
    }

    fn y0(&self) -> Vec<f64> {
        self.initial[..self.n].to_vec()
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) {
        for (i, o) in out.iter_mut().enumerate().take(self.n) {
            let mut s = 0.0;
            for (&aij, &yj) in self.a[i].iter().zip(y.iter()) {
                s += aij * yj;
            }
            *o = s + self.b[i];
            if self.quadratic {
                *o += y[i] * y[i];
            }
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        for (i, o) in out.iter_mut().enumerate().take(self.n) {
            let mut s = 0.0;
            for (j, (&aij_base, &vj)) in self.a[i].iter().zip(v.iter()).enumerate() {
                let mut aij = aij_base;
                if self.quadratic && i == j {
                    aij += 2.0 * y[i];
                }
                s += aij * vj;
            }
            *o = s;
        }
    }

    fn exact_at(&self, t: f64) -> Vec<f64> {
        let lams = [1.0_f64, 10.0, 100.0, 1000.0];
        if (1..=4).contains(&self.id) {
            (0..self.n)
                .map(|i| {
                    let lam = lams[i % 4];
                    1.0 / (i + 2) as f64 + (-lam * t).exp() / ((i + 1) * (i + 2)) as f64
                })
                .collect()
        } else if (5..=8).contains(&self.id) {
            let k = match self.id {
                5 => 4.0,
                6 => 16.0,
                7 => 4.0,
                8 => 2.0,
                _ => unreachable!(),
            };
            let em = (-t).exp();
            let mut out = vec![0.0; self.n];
            for (i, slot) in out.iter_mut().enumerate() {
                let deg = self.n - 1 - i;
                let mut term = em;
                for m in 1..=deg {
                    term *= (k * t) / (m as f64);
                }
                *slot = term;
            }
            out
        } else {
            (0..self.n)
                .map(|i| {
                    let lam = lams[i % 4];
                    let c = 4.0 * (i + 1) as f64 * lam - 1.0;
                    lam / (1.0 + c * (lam * t).exp())
                })
                .collect()
        }
    }

    fn build_ode(&self, guard: &WallCapGuard) -> OdeProblem {
        let a1 = *self;
        let a2 = *self;
        let g_r = guard.clone();
        let g_j = guard.clone();
        OdeProblem::new(
            format!("P{}", self.id),
            self.n,
            Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
                g_r.check_core()?;
                a1.rhs(y, out);
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(
                move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    g_j.check_core()?;
                    a2.jvp(y, v, out);
                    Ok(())
                },
            )),
            None,
            true,
            None,
            None,
        )
        .unwrap()
    }
}

#[derive(Clone)]
struct Ig3Case {
    id: &'static str,
    tf: f64,
    y0: Vec<f64>,
    ode: OdeProblem,
}

impl Ig3Case {
    fn from_id(id: &str) -> Option<Self> {
        use rodas5p_integrators::{
            complex_dahlquist_problem, oscillatory_prothero_robinson_problem,
            semilinear_advection_diffusion_problem,
        };
        match id {
            "IG3_QUADRATIC" => {
                let ode = OdeProblem::new(
                    "quadratic",
                    1,
                    Arc::new(|_: f64, y: &[f64], out: &mut [f64]| {
                        out[0] = y[0] * y[0];
                        Ok(())
                    }),
                    None,
                    None,
                    Some(Arc::new(|_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                        out[0] = 2.0 * y[0] * v[0];
                        Ok(())
                    })),
                    None,
                    true,
                    None,
                    Some(Arc::new(|t: f64| vec![1.0 / (1.0 - t)])),
                )
                .unwrap();
                Some(Self {
                    id: "IG3_QUADRATIC",
                    tf: 0.25,
                    y0: vec![1.0],
                    ode,
                })
            }
            "IG3_COMPLEX_DAHLQUIST" => {
                let (raw_ode, y0) = complex_dahlquist_problem(4, 5.0, 20.0, 0.0).unwrap();
                let ode = raw_ode.jvp_only_clone().unwrap();
                Some(Self {
                    id: "IG3_COMPLEX_DAHLQUIST",
                    tf: 0.2,
                    y0,
                    ode,
                })
            }
            "IG3_OSC_PR" => {
                let (raw_ode, y0) =
                    oscillatory_prothero_robinson_problem(-1_000.0, 100.0, 20.0, 0.0).unwrap();
                let ode = raw_ode.jvp_only_clone().unwrap();
                Some(Self {
                    id: "IG3_OSC_PR",
                    tf: 0.2,
                    y0,
                    ode,
                })
            }
            "IG3_ADV_DIFF" => {
                let (raw_ode, y0) =
                    semilinear_advection_diffusion_problem(16, 0.02, 3.0, -1.0, 10.0, 0.0).unwrap();
                let ode = raw_ode.jvp_only_clone().unwrap();
                Some(Self {
                    id: "IG3_ADV_DIFF",
                    tf: 0.1,
                    y0,
                    ode,
                })
            }
            _ => None,
        }
    }
}

enum TrackGCase {
    GHoldout(Arc<GHoldoutModel>),
    Analytic(Box<AnalyticModel>),
    Ig3(Arc<Ig3Case>),
}

impl TrackGCase {
    fn from_id(id: &str) -> Self {
        if let Some(m) = GHoldoutModel::from_id(id) {
            Self::GHoldout(Arc::new(m))
        } else if let Some(a) = AnalyticModel::from_id(id) {
            Self::Analytic(Box::new(a))
        } else if let Some(ig) = Ig3Case::from_id(id) {
            Self::Ig3(Arc::new(ig))
        } else {
            panic!("unsupported Track G case: {id}");
        }
    }

    fn n(&self) -> usize {
        match self {
            Self::GHoldout(m) => m.n,
            Self::Analytic(a) => a.n,
            Self::Ig3(ig) => ig.ode.dimension,
        }
    }

    fn duration(&self) -> f64 {
        match self {
            Self::GHoldout(m) => m.duration,
            Self::Analytic(_) => 1.0,
            Self::Ig3(ig) => ig.tf,
        }
    }

    fn is_autonomous(&self) -> bool {
        match self {
            Self::GHoldout(m) => m.is_autonomous(),
            Self::Analytic(_) => true,
            Self::Ig3(ig) => ig.ode.autonomous,
        }
    }

    fn y0(&self) -> Vec<f64> {
        match self {
            Self::GHoldout(m) => m.y0(),
            Self::Analytic(a) => a.y0(),
            Self::Ig3(ig) => ig.y0.clone(),
        }
    }

    fn initial_step(&self) -> f64 {
        match self {
            Self::GHoldout(_) => 1.0e-4,
            Self::Analytic(_) => 1.0e-3,
            Self::Ig3(ig) => (ig.tf / 4.0).max(1.0e-6),
        }
    }

    fn max_attempts(&self) -> usize {
        match self {
            Self::GHoldout(_) => 50_000,
            Self::Analytic(_) => 100_000,
            Self::Ig3(_) => 10_000,
        }
    }

    fn schedule_kind(&self) -> &'static str {
        match self {
            Self::GHoldout(_) | Self::Analytic(_) => "uniform11",
            Self::Ig3(_) => "endpoint",
        }
    }

    fn output_times(&self) -> Vec<f64> {
        let tf = self.duration();
        match self.schedule_kind() {
            "uniform11" => uniform11_times(tf),
            "endpoint" => vec![0.0, tf],
            _ => unreachable!(),
        }
    }

    fn build_ode(&self, guard: &WallCapGuard) -> OdeProblem {
        match self {
            Self::GHoldout(m) => m.build_ode(guard),
            Self::Analytic(a) => a.build_ode(guard),
            Self::Ig3(ig) => {
                let raw_r = ig.ode.clone();
                let raw_t = ig.ode.clone();
                let g_r = guard.clone();
                let g_j = guard.clone();
                let g_t = guard.clone();
                let auto = ig.ode.autonomous;
                type DfDtCb = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
                let df_dt_cb: Option<DfDtCb> = if auto {
                    None
                } else {
                    Some(Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                        g_t.check_core()?;
                        let mut tmp = WorkCounters::default();
                        raw_t.eval_partial_t_into(t, y, out, &mut tmp)
                    }))
                };
                OdeProblem::new(
                    ig.id,
                    ig.ode.dimension,
                    Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                        g_r.check_core()?;
                        let mut tmp = WorkCounters::default();
                        raw_r.eval_rhs_into(t, y, out, &mut tmp)
                    }),
                    None,
                    None,
                    ig.ode.jvp_callback().cloned().map(|f| {
                        Arc::new(move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                            g_j.check_core()?;
                            f(t, y, v, out)
                        }) as _
                    }),
                    df_dt_cb,
                    auto,
                    None,
                    None,
                )
                .unwrap()
            }
        }
    }

    fn reference_states(&self) -> (Vec<Vec<f64>>, String, f64) {
        let times = self.output_times();
        let tf = self.duration();
        match self {
            Self::GHoldout(m) => {
                let ode = m.build_dense_ref_ode();
                let sched = OutputSchedule::new(times.clone()).unwrap();
                let atol_vec = vec![1.0e-14; m.n];
                let cfg = AdaptiveStepConfig {
                    rtol: 1.0e-12,
                    atol: 1.0e-14,
                    initial_step: 1.0e-4,
                    max_attempts: 200_000,
                    ..AdaptiveStepConfig::default()
                };
                let (res, _) = integrate_rodas5p_fast_observed_with_atol(
                    &ode,
                    (0.0, tf),
                    &m.y0(),
                    &cfg,
                    &sched,
                    &atol_vec,
                )
                .expect("dense ref solve");
                assert!(res.observed.success, "dense ref failed on {}", m.id);
                let cfg2 = AdaptiveStepConfig {
                    rtol: 1.0e-11,
                    atol: 1.0e-13,
                    ..cfg
                };
                let atol_vec2 = vec![1.0e-13; m.n];
                let (res2, _) = integrate_rodas5p_fast_observed_with_atol(
                    &ode,
                    (0.0, tf),
                    &m.y0(),
                    &cfg2,
                    &sched,
                    &atol_vec2,
                )
                .expect("dense ref2 solve");
                let proxy = traj_weighted_err(&res.observed.y, &res2.observed.y, 0.001);
                (
                    res.observed.y,
                    "direct_dense_rodas5p(1e-12,1e-14)".into(),
                    proxy,
                )
            }
            Self::Analytic(a) => {
                let states: Vec<Vec<f64>> = times.iter().map(|&t| a.exact_at(t)).collect();
                (states, "analytic_closed_form".into(), 0.0)
            }
            Self::Ig3(ig) => {
                let y0 = ig.y0.clone();
                let yf = ig.ode.exact(ig.tf).expect("exact IG3");
                (vec![y0, yf], "analytic_exact_from_problem".into(), 0.0)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackGArm {
    FrgCurrentWv2,
    FrgCompositeFastlane,
    G3Cand1CurrentWPoly,
    G3Cand2CompositeFastlane,
    P2Reuse,
    ProtectedJf,
}

impl TrackGArm {
    fn all() -> [Self; 6] {
        [
            Self::FrgCurrentWv2,
            Self::FrgCompositeFastlane,
            Self::G3Cand1CurrentWPoly,
            Self::G3Cand2CompositeFastlane,
            Self::P2Reuse,
            Self::ProtectedJf,
        ]
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::FrgCurrentWv2 => "frg_current_w_v2",
            Self::FrgCompositeFastlane => "frg_composite_fastlane",
            Self::G3Cand1CurrentWPoly => "g3_cand1_current_w_poly",
            Self::G3Cand2CompositeFastlane => "g3_cand2_composite_fastlane",
            Self::P2Reuse => "p2_reuse",
            Self::ProtectedJf => "protected_jf",
        }
    }
}

fn mf_linear_config() -> LinearSolverConfig {
    let mut cfg = RoutingOptions::default().matrix_free;
    cfg.method = LinearMethod::Gmres;
    cfg.preconditioner = PreconditionerKind::None;
    cfg.x0_strategy = InitialGuess::Zero;
    cfg
}

struct TrackGExecOut {
    success: bool,
    status: String,
    error_message: Option<String>,
    y_out: Option<Vec<Vec<f64>>>,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    work: WorkCounters,
    fallback_fraction: f64,
    phase_switches: u64,
}

fn execute_track_g_arm(case: &TrackGCase, arm: TrackGArm, rtol: f64, atol: f64) -> TrackGExecOut {
    let tf = case.duration();
    let y0 = case.y0();
    let times = case.output_times();
    let guard = WallCapGuard::new(PER_CALL_WALL_CAP_S);
    let ode = case.build_ode(&guard);
    let adaptive = AdaptiveStepConfig {
        atol,
        rtol,
        initial_step: case.initial_step(),
        max_attempts: case.max_attempts(),
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(times.clone()).unwrap();
    let lin = mf_linear_config();

    let err_out = |msg: String| -> TrackGExecOut {
        let status = if msg.contains("wall cap") {
            "timeout".into()
        } else {
            "typed_failure".into()
        };
        TrackGExecOut {
            success: false,
            status,
            error_message: Some(msg),
            y_out: None,
            accepted_steps: 0,
            rejected_steps: 0,
            attempts: 0,
            work: WorkCounters::default(),
            fallback_fraction: 0.0,
            phase_switches: 0,
        }
    };

    match arm {
        TrackGArm::P2Reuse | TrackGArm::G3Cand1CurrentWPoly | TrackGArm::FrgCurrentWv2 => {
            let mut ws = match Rodas5pMfFastWorkspace::new(&ode, &lin) {
                Ok(w) => w,
                Err(e) => return err_out(e.to_string()),
            };
            ws.set_gmres_into(true);
            if let Err(e) = ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling) {
                return err_out(e.to_string());
            }
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            match arm {
                TrackGArm::G3Cand1CurrentWPoly => {
                    if let Err(e) = ws.set_g3_current_w(Some(G3CurrentWConfig::default())) {
                        return err_out(e.to_string());
                    }
                }
                TrackGArm::FrgCurrentWv2 => {
                    if let Err(e) = ws.set_frg_current_w(Some(FrgCurrentWConfig::default())) {
                        return err_out(e.to_string());
                    }
                }
                _ => {}
            }
            match ws.integrate_observed(&ode, (0.0, tf), &y0, &adaptive, &schedule) {
                Ok(r) => {
                    let obs = &r.observed;
                    let ok = obs.success
                        && obs.t.len() == times.len()
                        && obs.t.last() == Some(&tf)
                        && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                    TrackGExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok { None } else { Some(obs.message.clone()) },
                        y_out: if ok { Some(obs.y.clone()) } else { None },
                        accepted_steps: r.accepted_steps,
                        rejected_steps: r.rejected_steps,
                        attempts: r.attempts,
                        work: obs.counters,
                        fallback_fraction: 0.0,
                        phase_switches: 0,
                    }
                }
                Err(e) => err_out(e.to_string()),
            }
        }
        TrackGArm::FrgCompositeFastlane => {
            let cfg = FrgCompositeConfig::for_rtol(rtol);
            let mut ws = match FrgCompositeWorkspace::new(&ode, &cfg, None) {
                Ok(w) => w,
                Err(e) => return err_out(e.to_string()),
            };
            match ws.integrate_observed(&ode, (0.0, tf), &y0, &adaptive, &schedule) {
                Ok(r) => {
                    let obs = &r.observed;
                    let diag = &r.diagnostics;
                    let ok = obs.success
                        && obs.t.len() == times.len()
                        && obs.t.last() == Some(&tf)
                        && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                    let acc = (diag.fastlane_steps_accepted + diag.rodas_steps_accepted) as usize;
                    let rej = (diag.fastlane_steps_rejected + diag.rodas_steps_rejected) as usize;
                    TrackGExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok { None } else { Some(obs.message.clone()) },
                        y_out: if ok { Some(obs.y.clone()) } else { None },
                        accepted_steps: acc,
                        rejected_steps: rej,
                        attempts: acc + rej,
                        work: obs.counters,
                        fallback_fraction: diag.fallback_fraction,
                        phase_switches: diag.phase_switches,
                    }
                }
                Err(e) => err_out(e.to_string()),
            }
        }
        TrackGArm::G3Cand2CompositeFastlane => {
            let cfg = G3CompositeConfig::for_rtol(rtol);
            match integrate_g3_composite_fastlane_observed(
                &ode,
                (0.0, tf),
                &y0,
                &adaptive,
                &schedule,
                &cfg,
                None,
            ) {
                Ok(r) => {
                    let obs = &r.observed;
                    let diag = &r.diagnostics;
                    let ok = obs.success
                        && obs.t.len() == times.len()
                        && obs.t.last() == Some(&tf)
                        && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                    let acc = (diag.phi_steps_accepted + diag.rodas_steps_accepted) as usize;
                    let rej = (diag.phi_steps_rejected + diag.rodas_steps_rejected) as usize;
                    TrackGExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok { None } else { Some(obs.message.clone()) },
                        y_out: if ok { Some(obs.y.clone()) } else { None },
                        accepted_steps: acc,
                        rejected_steps: rej,
                        attempts: acc + rej,
                        work: obs.counters,
                        fallback_fraction: diag.fallback_fraction,
                        phase_switches: diag.phase_switches,
                    }
                }
                Err(e) => err_out(e.to_string()),
            }
        }
        TrackGArm::ProtectedJf => {
            let routing = RoutingOptions {
                krylov_ls_workspace: true,
                matrix_free_policy: MfStageSolvePolicy::Shipped,
                ..RoutingOptions::default()
            };
            match integrate_rodas5p_routed_observed_with_options(
                &ode,
                (0.0, tf),
                &y0,
                &adaptive,
                &schedule,
                &routing,
            ) {
                Ok(routed) => {
                    let obs = routed.run.observed();
                    let ok = obs.success
                        && obs.t.len() == times.len()
                        && obs.t.last() == Some(&tf)
                        && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                    let (attempts, accepted_steps, rejected_steps) = match &routed.run {
                        rodas5p_integrators::RoutedRun::MatrixFree(r) => {
                            (r.attempts, r.accepted_steps, r.rejected_steps)
                        }
                        rodas5p_integrators::RoutedRun::Dense(r) => {
                            (r.attempts, r.accepted_steps, r.rejected_steps)
                        }
                        rodas5p_integrators::RoutedRun::Banded(r) => (
                            r.fast.attempts,
                            r.fast.accepted_steps,
                            r.fast.rejected_steps,
                        ),
                    };
                    TrackGExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok { None } else { Some(obs.message.clone()) },
                        y_out: if ok { Some(obs.y.clone()) } else { None },
                        accepted_steps,
                        rejected_steps,
                        attempts,
                        work: obs.counters,
                        fallback_fraction: 0.0,
                        phase_switches: 0,
                    }
                }
                Err(e) => err_out(e.to_string()),
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct TrackGAllocReport {
    hot_loop_solver_allocs: Option<u64>,
    hot_loop_callback_allocs: Option<u64>,
    cold_hot_loop_solver_allocs: Option<u64>,
    whole_solve_solver_allocs: u64,
    whole_solve_callback_allocs: u64,
}

fn measure_track_g_allocs(
    case: &TrackGCase,
    arm: TrackGArm,
    rtol: f64,
    atol: f64,
) -> TrackGAllocReport {
    let tf = case.duration();
    let y0 = case.y0();
    let guard = WallCapGuard::new(PER_CALL_WALL_CAP_S);
    let ode_raw = case.build_ode(&guard);
    let ode = wrap_ode_for_cb_alloc_tracking(&ode_raw);
    let adaptive = AdaptiveStepConfig {
        atol,
        rtol,
        initial_step: case.initial_step(),
        max_attempts: case.max_attempts(),
        ..AdaptiveStepConfig::default()
    };
    let lin = mf_linear_config();

    let (_, whole_snap) = with_alloc_tracking(|| {
        let times = case.output_times();
        let schedule = OutputSchedule::new(times).unwrap();
        match arm {
            TrackGArm::FrgCurrentWv2 => {
                let mut ws = Rodas5pMfFastWorkspace::new(&ode, &lin).unwrap();
                ws.set_gmres_into(true);
                ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                    .unwrap();
                ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
                ws.set_frg_current_w(Some(FrgCurrentWConfig::default()))
                    .unwrap();
                let _ = ws.integrate_observed(&ode, (0.0, tf), &y0, &adaptive, &schedule);
            }
            TrackGArm::FrgCompositeFastlane => {
                let cfg = FrgCompositeConfig::for_rtol(rtol);
                let mut ws = FrgCompositeWorkspace::new(&ode, &cfg, None).unwrap();
                let _ = ws.integrate_observed(&ode, (0.0, tf), &y0, &adaptive, &schedule);
            }
            _ => {
                let _ = execute_track_g_arm(case, arm, rtol, atol);
            }
        }
    });

    let (hot_solver, hot_cb, cold_solver) = match arm {
        TrackGArm::FrgCurrentWv2 | TrackGArm::G3Cand1CurrentWPoly | TrackGArm::P2Reuse => {
            let mut ws = Rodas5pMfFastWorkspace::new(&ode, &lin).unwrap();
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .unwrap();
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            if arm == TrackGArm::FrgCurrentWv2 {
                ws.set_frg_current_w(Some(FrgCurrentWConfig::default()))
                    .unwrap();
            } else if arm == TrackGArm::G3Cand1CurrentWPoly {
                ws.set_g3_current_w(Some(G3CurrentWConfig::default()))
                    .unwrap();
            }
            let h = case.initial_step().min(0.05 * tf);
            let mut ctr = WorkCounters::default();
            let (_, cold_snap) = with_alloc_tracking(|| {
                let _ = ws.attempt(&ode, 0.0, &y0, h, true, None, atol, rtol, &mut ctr);
            });
            let mut y = ws.y_new().to_vec();
            let (_, snap) = with_alloc_tracking(|| {
                for step in 1..=3 {
                    let t = (step as f64) * h;
                    if t >= tf {
                        break;
                    }
                    let _ = ws.attempt(&ode, t, &y, h, false, None, atol, rtol, &mut ctr);
                    y.copy_from_slice(ws.y_new());
                }
            });
            (
                Some(snap.solver_allocation_count()),
                Some(snap.callback_allocation_count),
                Some(cold_snap.solver_allocation_count()),
            )
        }
        TrackGArm::FrgCompositeFastlane => {
            let cfg = FrgCompositeConfig::for_rtol(rtol);
            let mut ws_cold = FrgCompositeWorkspace::new(&ode, &cfg, None).unwrap();
            let mut y_out_cold = vec![0.0; ode.dimension];
            let mut ctr_cold = WorkCounters::default();
            let (_, cold_snap) = with_alloc_tracking(|| {
                ws_cold.integrate_endpoints_into(
                    &ode,
                    (0.0, tf),
                    &y0,
                    &adaptive,
                    &mut y_out_cold,
                    &mut ctr_cold,
                )
            });

            let mut ws = FrgCompositeWorkspace::new(&ode, &cfg, None).unwrap();
            let mut y_out = vec![0.0; ode.dimension];
            let mut ctr = WorkCounters::default();
            let span_warm = (0.0, (0.1 * tf).min(tf));
            let _ =
                ws.integrate_endpoints_into(&ode, span_warm, &y0, &adaptive, &mut y_out, &mut ctr);
            let (_, snap) = with_alloc_tracking(|| {
                ws.integrate_endpoints_into(&ode, (0.0, tf), &y0, &adaptive, &mut y_out, &mut ctr)
            });
            (
                Some(snap.solver_allocation_count()),
                Some(snap.callback_allocation_count),
                Some(cold_snap.solver_allocation_count()),
            )
        }
        _ => (None, None, None),
    };

    TrackGAllocReport {
        hot_loop_solver_allocs: hot_solver,
        hot_loop_callback_allocs: hot_cb,
        cold_hot_loop_solver_allocs: cold_solver,
        whole_solve_solver_allocs: whole_snap.solver_allocation_count(),
        whole_solve_callback_allocs: whole_snap.callback_allocation_count,
    }
}

fn run_suite_track_g() -> Value {
    let ladder = vec![
        1.0e-2_f64, 5.623e-3, 3.162e-3, 1.778e-3, 1.0e-3, 5.623e-4, 3.162e-4, 1.778e-4, 1.0e-4,
        5.623e-5, 3.162e-5, 1.778e-5, 1.0e-5, 5.623e-6, 3.162e-6, 1.778e-6, 1.0e-6, 5.623e-7,
        3.162e-7, 1.778e-7, 1.0e-7, 5.623e-8, 3.162e-8, 1.778e-8, 1.0e-8, 5.623e-9, 3.162e-9,
        1.778e-9, 1.0e-9, 5.623e-10, 3.162e-10, 1.778e-10, 1.0e-10, 5.623e-11, 3.162e-11,
    ];
    let g_ids = [
        "G-H1", "G-H2", "G-H3", "G-H4", "G-H5", "G-H6", "G-H7", "G-H8", "G-H9", "G-H10", "G-H11",
        "G-H12",
    ];
    let p_ids = [
        "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9", "P10", "P11", "P12",
    ];
    let ig3_ids = [
        "IG3_QUADRATIC",
        "IG3_COMPLEX_DAHLQUIST",
        "IG3_OSC_PR",
        "IG3_ADV_DIFF",
    ];

    let all_groups: Vec<(&'static str, Vec<&str>, Vec<f64>)> = vec![
        ("g_holdout", g_ids.to_vec(), vec![1.0e-4, 1.0e-6, 1.0e-8]),
        (
            "analytic_p1_p12",
            p_ids.to_vec(),
            vec![1.0e-4, 1.0e-6, 1.0e-8],
        ),
        ("ig3", ig3_ids.to_vec(), vec![1.0e-3, 1.0e-5, 1.0e-7]),
    ];

    let mut rows = Vec::new();
    let mut g_1e8_reached: std::collections::BTreeMap<&'static str, usize> =
        std::collections::BTreeMap::new();
    let mut g_matched_counts: std::collections::BTreeMap<&'static str, usize> =
        std::collections::BTreeMap::new();
    for arm in TrackGArm::all() {
        g_1e8_reached.insert(arm.as_str(), 0);
        g_matched_counts.insert(arm.as_str(), 0);
    }

    let mut sp_cw_vs_pjf = Vec::new();
    let mut sp_cw_vs_p2 = Vec::new();
    let mut sp_cw_vs_g3c1 = Vec::new();
    let mut sp_cw_vs_g3c2 = Vec::new();
    let mut sp_comp_vs_pjf = Vec::new();
    let mut sp_comp_vs_p2 = Vec::new();
    let mut sp_comp_vs_g3c1 = Vec::new();
    let mut sp_comp_vs_g3c2 = Vec::new();
    let mut g08_ratios_cw = Vec::new();
    let mut g08_ratios_comp = Vec::new();
    let mut g08_gate_records: std::collections::BTreeMap<&'static str, Vec<Value>> =
        std::collections::BTreeMap::new();
    let mut g08_gate_ratios: std::collections::BTreeMap<&'static str, Vec<f64>> =
        std::collections::BTreeMap::new();
    for arm_name in [
        "frg_current_w_v2",
        "frg_composite_fastlane",
        "p2_reuse",
        "g3_cand1_current_w_poly",
        "g3_cand2_composite_fastlane",
    ] {
        g08_gate_records.insert(arm_name, Vec::new());
        g08_gate_ratios.insert(arm_name, Vec::new());
    }
    let mut n128_auto_rows = Vec::new();

    for (group_name, case_ids, targets) in &all_groups {
        for &cid in case_ids {
            eprintln!("[track_g] running {group_name} / {cid}...");
            let case = TrackGCase::from_id(cid);
            let (u_ref, ref_method, ref_proxy) = case.reference_states();

            struct GCalib {
                rtol: f64,
                atol: f64,
                weighted_err: f64,
                rel_l2_err: f64,
                accepted_steps: usize,
                rejected_steps: usize,
                attempts: usize,
                work: WorkRecord,
                fallback_fraction: f64,
                phase_switches: u64,
            }

            let mut arm_calibs: Vec<(TrackGArm, Vec<GCalib>, Option<String>)> = Vec::new();
            for arm in TrackGArm::all() {
                let mut entries = Vec::new();
                let mut stop_reason: Option<String> = None;
                for &rtol in &ladder {
                    let atol = 0.01 * rtol;
                    let out = execute_track_g_arm(&case, arm, rtol, atol);
                    if out.success
                        && let Some(ref y_out) = out.y_out
                    {
                        let werr = traj_weighted_err(y_out, &u_ref, 0.001);
                        let l2err = traj_rel_l2_err(y_out, &u_ref);
                        entries.push(GCalib {
                            rtol,
                            atol,
                            weighted_err: werr,
                            rel_l2_err: l2err,
                            accepted_steps: out.accepted_steps,
                            rejected_steps: out.rejected_steps,
                            attempts: out.attempts,
                            work: WorkRecord::from(&out.work),
                            fallback_fraction: out.fallback_fraction,
                            phase_switches: out.phase_switches,
                        });
                    } else {
                        stop_reason = Some(format!(
                            "{}: {}",
                            out.status,
                            out.error_message.unwrap_or_default()
                        ));
                        break;
                    }
                }
                arm_calibs.push((arm, entries, stop_reason));
            }

            // Record 1e-8 reachability on g_holdout
            if *group_name == "g_holdout" {
                for (arm, entries, _) in &arm_calibs {
                    if entries.iter().any(|e| e.weighted_err <= 1.0e-8) {
                        *g_1e8_reached.get_mut(arm.as_str()).unwrap() += 1;
                    }
                }
            }

            for &target in targets {
                let mut matched_arms: Vec<(TrackGArm, &GCalib)> = Vec::new();
                let mut arm_map = serde_json::Map::new();

                for (arm, entries, stop_reason) in &arm_calibs {
                    let best = entries
                        .iter()
                        .filter(|e| e.weighted_err <= target)
                        .max_by(|a, b| a.rtol.total_cmp(&b.rtol));
                    if let Some(b) = best {
                        if *group_name == "g_holdout" {
                            *g_matched_counts.get_mut(arm.as_str()).unwrap() += 1;
                        }
                        let alloc_rep = if matches!(
                            arm,
                            TrackGArm::FrgCurrentWv2 | TrackGArm::FrgCompositeFastlane
                        ) {
                            Some(measure_track_g_allocs(&case, *arm, b.rtol, b.atol))
                        } else {
                            None
                        };
                        matched_arms.push((*arm, b));
                        arm_map.insert(
                            arm.as_str().into(),
                            json!({
                                "status": "matched",
                                "rtol": b.rtol,
                                "atol": b.atol,
                                "weighted_err": b.weighted_err,
                                "rel_l2_err": b.rel_l2_err,
                                "accepted_steps": b.accepted_steps,
                                "rejected_steps": b.rejected_steps,
                                "attempts": b.attempts,
                                "work": b.work,
                                "phase_switch_fallback_fraction": b.fallback_fraction,
                                "phase_switches": b.phase_switches,
                                "hot_loop_allocations": alloc_rep.and_then(|r| r.hot_loop_solver_allocs),
                                "solver_hot_loop_allocations": alloc_rep.and_then(|r| r.hot_loop_solver_allocs),
                                "callback_hot_loop_allocations": alloc_rep.and_then(|r| r.hot_loop_callback_allocs),
                                "cold_hot_loop_solver_allocations": alloc_rep.and_then(|r| r.cold_hot_loop_solver_allocs),
                                "whole_solve_allocations": alloc_rep.map(|r| r.whole_solve_solver_allocs + r.whole_solve_callback_allocs),
                                "whole_solve_solver_allocations": alloc_rep.map(|r| r.whole_solve_solver_allocs),
                                "whole_solve_callback_allocations": alloc_rep.map(|r| r.whole_solve_callback_allocs),
                            }),
                        );
                    } else {
                        arm_map.insert(
                            arm.as_str().into(),
                            json!({
                                "status": "unmatched",
                                "stop_reason": stop_reason,
                                "best_weighted_err": entries.iter().map(|e| e.weighted_err).fold(f64::INFINITY, f64::min),
                            }),
                        );
                    }
                }

                // Interleaved Core-0 timing across matched arms
                if !matched_arms.is_empty() {
                    let k = matched_arms.len();
                    TRACK_ALLOC.store(false, Ordering::SeqCst);
                    for _ in 0..BENCH_WARMUPS {
                        for &(arm, ce) in &matched_arms {
                            let _ = execute_track_g_arm(&case, arm, ce.rtol, ce.atol);
                        }
                    }
                    let mut wall_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
                    let mut cpu_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
                    for b in 0..BENCH_BLOCKS {
                        for off in 0..k {
                            let i = (b + off) % k;
                            let (arm, ce) = matched_arms[i];
                            let w0 = Instant::now();
                            let c0 = process_cpu_ns();
                            let out = execute_track_g_arm(&case, arm, ce.rtol, ce.atol);
                            let dt = w0.elapsed().as_nanos() as u64;
                            let dc = process_cpu_ns().saturating_sub(c0);
                            if out.success {
                                wall_ns[i].push(dt);
                                cpu_ns[i].push(dc);
                            }
                        }
                    }
                    for i in 0..k {
                        let name = matched_arms[i].0.as_str();
                        if let Some(obj) = arm_map.get_mut(name).and_then(|v| v.as_object_mut()) {
                            obj.insert("median_wall_ms".into(), json!(median_ms(&wall_ns[i])));
                            obj.insert("median_cpu_ms".into(), json!(median_ms(&cpu_ns[i])));
                            obj.insert("timing_authority".into(), json!("diagnostic_only"));
                        }
                    }
                }

                // Collect G_holdout summary metrics
                if *group_name == "g_holdout" {
                    let ms_of = |a: &str| arm_map.get(a).and_then(|v| v["median_wall_ms"].as_f64());
                    let steps_of =
                        |a: &str| arm_map.get(a).and_then(|v| v["accepted_steps"].as_u64());
                    let pjf_steps = steps_of("protected_jf");

                    if let (Some(cw_s), Some(ps)) = (steps_of("frg_current_w_v2"), pjf_steps)
                        && ps > 0
                    {
                        g08_ratios_cw.push(cw_s as f64 / ps as f64);
                    }
                    if let (Some(comp_s), Some(ps)) =
                        (steps_of("frg_composite_fastlane"), pjf_steps)
                        && ps > 0
                    {
                        g08_ratios_comp.push(comp_s as f64 / ps as f64);
                    }
                    for arm_name in [
                        "frg_current_w_v2",
                        "frg_composite_fastlane",
                        "p2_reuse",
                        "g3_cand1_current_w_poly",
                        "g3_cand2_composite_fastlane",
                    ] {
                        if let (Some(s), Some(ps)) = (steps_of(arm_name), pjf_steps)
                            && ps > 0
                        {
                            let ratio = s as f64 / ps as f64;
                            g08_gate_ratios.get_mut(arm_name).unwrap().push(ratio);
                            if ratio > 1.20 {
                                g08_gate_records.get_mut(arm_name).unwrap().push(json!({
                                    "case_id": cid,
                                    "target": target,
                                    "accepted_steps": s,
                                    "protected_jf_steps": ps,
                                    "ratio": ratio,
                                    "status": "FAIL",
                                }));
                            }
                        } else {
                            g08_gate_records.get_mut(arm_name).unwrap().push(json!({
                                "case_id": cid,
                                "target": target,
                                "accepted_steps": steps_of(arm_name),
                                "protected_jf_steps": pjf_steps,
                                "ratio": Value::Null,
                                "status": "UNMATCHED_FAIL",
                            }));
                        }
                    }

                    let push_sp = |dst: &mut Vec<f64>, cand: &str, base: &str| {
                        if let (Some(c), Some(b)) = (ms_of(cand), ms_of(base))
                            && c > 0.0
                            && b > 0.0
                        {
                            dst.push(b / c);
                        }
                    };
                    push_sp(&mut sp_cw_vs_pjf, "frg_current_w_v2", "protected_jf");
                    push_sp(&mut sp_cw_vs_p2, "frg_current_w_v2", "p2_reuse");
                    push_sp(
                        &mut sp_cw_vs_g3c1,
                        "frg_current_w_v2",
                        "g3_cand1_current_w_poly",
                    );
                    push_sp(
                        &mut sp_cw_vs_g3c2,
                        "frg_current_w_v2",
                        "g3_cand2_composite_fastlane",
                    );
                    push_sp(
                        &mut sp_comp_vs_pjf,
                        "frg_composite_fastlane",
                        "protected_jf",
                    );
                    push_sp(&mut sp_comp_vs_p2, "frg_composite_fastlane", "p2_reuse");
                    push_sp(
                        &mut sp_comp_vs_g3c1,
                        "frg_composite_fastlane",
                        "g3_cand1_current_w_poly",
                    );
                    push_sp(
                        &mut sp_comp_vs_g3c2,
                        "frg_composite_fastlane",
                        "g3_cand2_composite_fastlane",
                    );

                    if matches!(cid, "G-H2" | "G-H4" | "G-H6" | "G-H11") {
                        let sp_ratio = |cand: &str, base: &str| -> Option<f64> {
                            let c = ms_of(cand)?;
                            let b = ms_of(base)?;
                            if c > 0.0 && b > 0.0 {
                                Some(b / c)
                            } else {
                                None
                            }
                        };
                        n128_auto_rows.push(json!({
                            "case_id": cid,
                            "target": target,
                            "frg_composite_vs_protected_jf_speedup": sp_ratio("frg_composite_fastlane", "protected_jf"),
                            "frg_composite_vs_p2_reuse_speedup": sp_ratio("frg_composite_fastlane", "p2_reuse"),
                            "frg_current_w_v2_vs_protected_jf_speedup": sp_ratio("frg_current_w_v2", "protected_jf"),
                            "frg_composite_fallback_fraction": arm_map["frg_composite_fastlane"].get("phase_switch_fallback_fraction").cloned().unwrap_or(Value::Null),
                            "frg_composite_hot_loop_allocs": arm_map["frg_composite_fastlane"].get("hot_loop_allocations").cloned().unwrap_or(Value::Null),
                            "frg_composite_whole_solve_allocs": arm_map["frg_composite_fastlane"].get("whole_solve_allocations").cloned().unwrap_or(Value::Null),
                            "frg_current_w_v2_hot_loop_allocs": arm_map["frg_current_w_v2"].get("hot_loop_allocations").cloned().unwrap_or(Value::Null),
                            "frg_current_w_v2_whole_solve_allocs": arm_map["frg_current_w_v2"].get("whole_solve_allocations").cloned().unwrap_or(Value::Null),
                        }));
                    }
                }

                rows.push(json!({
                    "group": group_name,
                    "case_id": cid,
                    "n": case.n(),
                    "autonomous": case.is_autonomous(),
                    "schedule": case.schedule_kind(),
                    "target": target,
                    "reference_method": ref_method,
                    "reference_proxy_err": ref_proxy,
                    "timing_authority": "diagnostic_only",
                    "arms": arm_map,
                }));
            }
        }
    }

    let n128_comp_pjf: Vec<f64> = n128_auto_rows
        .iter()
        .filter_map(|r| r["frg_composite_vs_protected_jf_speedup"].as_f64())
        .collect();
    let n128_comp_p2: Vec<f64> = n128_auto_rows
        .iter()
        .filter_map(|r| r["frg_composite_vs_p2_reuse_speedup"].as_f64())
        .collect();

    let mut g08_gate_arms = serde_json::Map::new();
    for (arm_name, exc) in &g08_gate_records {
        let ratios = &g08_gate_ratios[arm_name];
        let failed = exc.len();
        let checked = ratios.len().max(36);
        let status = if failed == 0 && ratios.len() == 36 {
            "PASS"
        } else {
            "FAIL"
        };
        g08_gate_arms.insert(
            (*arm_name).into(),
            json!({
                "status": status,
                "threshold": 1.20,
                "rows_total": 36,
                "rows_matched": ratios.len(),
                "rows_passed": ratios.iter().filter(|&&r| r <= 1.20).count(),
                "rows_failed": failed,
                "median_ratio": median_f64(ratios),
                "max_ratio": ratios.iter().copied().fold(0.0_f64, f64::max),
                "exceeding_rows": exc,
                "checked_note": format!("{checked} G_holdout rows evaluated under strict <= 1.20 rule"),
            }),
        );
    }

    json!({
        "schema": "vigilode-imex-frg-track-g-nonregression-v1",
        "timing_authority": "diagnostic_only",
        "warmups": BENCH_WARMUPS,
        "blocks": BENCH_BLOCKS,
        "calibration_ladder": ladder,
        "atol_rule": "0.01 * rtol",
        "total_rows": rows.len(),
        "summary": {
            "g_holdout_1e8_reachability_out_of_12": g_1e8_reached,
            "g_holdout_matched_out_of_36": g_matched_counts,
            "g0_8_gate_table": {
                "threshold": 1.20,
                "rule": "accepted_steps / protected_jf.accepted_steps <= 1.20 across all 36 G_holdout rows (no tolerance widening)",
                "arms": g08_gate_arms,
            },
            "frg_current_w_v2": {
                "speedup_vs_protected_jf": { "median": median_f64(&sp_cw_vs_pjf), "geomean": geomean_f64(&sp_cw_vs_pjf) },
                "speedup_vs_p2_reuse": { "median": median_f64(&sp_cw_vs_p2), "geomean": geomean_f64(&sp_cw_vs_p2) },
                "speedup_vs_g3_cand1_current_w_poly": { "median": median_f64(&sp_cw_vs_g3c1), "geomean": geomean_f64(&sp_cw_vs_g3c1) },
                "speedup_vs_g3_cand2_composite_fastlane": { "median": median_f64(&sp_cw_vs_g3c2), "geomean": geomean_f64(&sp_cw_vs_g3c2) },
                "g0_8_accepted_step_ratio_vs_protected_jf": {
                    "median": median_f64(&g08_ratios_cw),
                    "max": g08_ratios_cw.iter().copied().fold(0.0_f64, f64::max),
                },
            },
            "frg_composite_fastlane": {
                "speedup_vs_protected_jf": { "median": median_f64(&sp_comp_vs_pjf), "geomean": geomean_f64(&sp_comp_vs_pjf) },
                "speedup_vs_p2_reuse": { "median": median_f64(&sp_comp_vs_p2), "geomean": geomean_f64(&sp_comp_vs_p2) },
                "speedup_vs_g3_cand1_current_w_poly": { "median": median_f64(&sp_comp_vs_g3c1), "geomean": geomean_f64(&sp_comp_vs_g3c1) },
                "speedup_vs_g3_cand2_composite_fastlane": { "median": median_f64(&sp_comp_vs_g3c2), "geomean": geomean_f64(&sp_comp_vs_g3c2) },
                "g0_8_accepted_step_ratio_vs_protected_jf": {
                    "median": median_f64(&g08_ratios_comp),
                    "max": g08_ratios_comp.iter().copied().fold(0.0_f64, f64::max),
                },
            },
            "n128_autonomous_subset": {
                "median_composite_vs_protected_jf_speedup": median_f64(&n128_comp_pjf),
                "geomean_composite_vs_protected_jf_speedup": geomean_f64(&n128_comp_pjf),
                "median_composite_vs_p2_reuse_speedup": median_f64(&n128_comp_p2),
                "geomean_composite_vs_p2_reuse_speedup": geomean_f64(&n128_comp_p2),
                "rows": n128_auto_rows,
            },
        },
        "rows": rows,
    })
}

// ===========================================================================
// PART 3: Stiff IMEX PDE Benchmark Suite (IMEX-1..IMEX-6)
// ===========================================================================

enum ImexLinearKind {
    Separable(DiffusionGrid, f64),
    SeparableBlock(Vec<(DiffusionGrid, f64)>),
    Sparse(SparseLinearPart),
}

type ImexRhsFn = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
type ImexJvpFn = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

struct ImexPdeCase {
    id: &'static str,
    description: &'static str,
    n: usize,
    tf: f64,
    autonomous: bool,
    y0: Vec<f64>,
    pattern: SparsityPattern,
    linear_kind: ImexLinearKind,
    nonlinear_fn: ImexRhsFn,
    nonlinear_jvp_fn: ImexJvpFn,
    full_rhs_fn: ImexRhsFn,
    full_jvp_fn: ImexJvpFn,
    full_df_dt_fn: Option<ImexRhsFn>,
}

fn periodic_2d_pattern(nx: usize, ny: usize) -> Vec<Vec<usize>> {
    let n = nx * ny;
    let mut rows = Vec::with_capacity(n);
    for iy in 0..ny {
        for ix in 0..nx {
            let i = iy * nx + ix;
            let xm = iy * nx + (ix + nx - 1) % nx;
            let xp = iy * nx + (ix + 1) % nx;
            let ym = ((iy + ny - 1) % ny) * nx + ix;
            let yp = ((iy + 1) % ny) * nx + ix;
            let mut cols = vec![i, xm, xp, ym, yp];
            cols.sort_unstable();
            cols.dedup();
            rows.push(cols);
        }
    }
    rows
}

fn two_species_2d_pattern(nx: usize, ny: usize) -> SparsityPattern {
    let ncell = nx * ny;
    let base = periodic_2d_pattern(nx, ny);
    let mut rows = Vec::with_capacity(2 * ncell);
    for (i, r) in base.iter().enumerate() {
        let mut cols = r.clone();
        cols.push(i + ncell);
        cols.sort_unstable();
        rows.push(cols);
    }
    for (i, r) in base.iter().enumerate() {
        let mut cols: Vec<usize> = r.iter().map(|&c| c + ncell).collect();
        cols.push(i);
        cols.sort_unstable();
        rows.push(cols);
    }
    SparsityPattern::from_rows(2 * ncell, &rows).unwrap()
}

fn build_imex_pde_cases() -> Vec<ImexPdeCase> {
    let mut cases = Vec::new();

    // IMEX-1: 2D Periodic Gray-Scott (64x64, n=8192, D_u=2e-5*3000=0.06, D_v=1e-5*3000=0.03 -> ~1e3 stiff diffusion)
    {
        let (nx, ny) = (64usize, 64usize);
        let ncell = nx * ny;
        let n = 2 * ncell;
        let du = 2.0e-5 * 3000.0; // 0.06 -> 4*0.06*4096*2 ~ 1966
        let dv = 1.0e-5 * 3000.0; // 0.03
        let f_rate = 0.04;
        let k_rate = 0.06;
        let grid_u = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [du, du]).unwrap();
        let grid_v = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [dv, dv]).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                let y = iy as f64 / ny as f64;
                let s = (PI * x).sin().powi(2) * (PI * y).sin().powi(2);
                let idx = iy * nx + ix;
                y0[idx] = 1.0 - 0.25 * s + 0.05 * (TAU * x).cos();
                y0[ncell + idx] = 0.25 * s + 0.05 * (TAU * y).sin().powi(2);
            }
        }
        let pattern = two_species_2d_pattern(nx, ny);
        let gu = grid_u.clone();
        let gv = grid_v.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let uv2 = u * v * v;
                out[i] = -uv2 + f_rate;
                out[ncell + i] = uv2;
            }
            Ok(())
        });
        let nonlinear_jvp_fn =
            Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
                for i in 0..ncell {
                    let u = y[i];
                    let v = y[ncell + i];
                    let duv = v * v * vvec[i] + 2.0 * u * v * vvec[ncell + i];
                    out[i] = -duv;
                    out[ncell + i] = duv;
                }
                Ok(())
            });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            gu.apply(&y[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv.apply(&y[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let uv2 = u * v * v;
                out[i] += -uv2 + f_rate * (1.0 - u);
                out[ncell + i] += uv2 - (f_rate + k_rate) * v;
            }
            Ok(())
        });
        let gu2 = grid_u.clone();
        let gv2 = grid_v.clone();
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
            gu2.apply(&vvec[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv2.apply(&vvec[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let duv = v * v * vvec[i] + 2.0 * u * v * vvec[ncell + i];
                out[i] += -duv - f_rate * vvec[i];
                out[ncell + i] += duv - (f_rate + k_rate) * vvec[ncell + i];
            }
            Ok(())
        });
        cases.push(ImexPdeCase {
            id: "IMEX-1",
            description: "2D Periodic Gray-Scott (64x64, n=8192, scaled stiff diffusion ~1e3)",
            n,
            tf: 0.5,
            autonomous: true,
            y0,
            pattern,
            linear_kind: ImexLinearKind::SeparableBlock(vec![
                (grid_u, -f_rate),
                (grid_v, -(f_rate + k_rate)),
            ]),
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
        });
    }

    // IMEX-2: 2D Periodic Brusselator (64x64, n=8192, D_u=0.02, D_v=0.04 on [0,1]^2)
    {
        let (nx, ny) = (64usize, 64usize);
        let ncell = nx * ny;
        let n = 2 * ncell;
        let a_param = 1.0;
        let b_param = 2.5;
        let grid_u = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [0.02, 0.02]).unwrap();
        let grid_v = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [0.04, 0.04]).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                let y = iy as f64 / ny as f64;
                let idx = iy * nx + ix;
                y0[idx] = a_param + 0.15 * (TAU * x).sin() * (TAU * y).cos();
                y0[ncell + idx] = b_param / a_param + 0.15 * (TAU * x).cos() * (TAU * y).sin();
            }
        }
        let pattern = two_species_2d_pattern(nx, ny);
        let gu = grid_u.clone();
        let gv = grid_v.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let u2v = u * u * v;
                out[i] = a_param + u2v;
                out[ncell + i] = b_param * u - u2v;
            }
            Ok(())
        });
        let nonlinear_jvp_fn =
            Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
                for i in 0..ncell {
                    let u = y[i];
                    let v = y[ncell + i];
                    let du2v = 2.0 * u * v * vvec[i] + u * u * vvec[ncell + i];
                    out[i] = du2v;
                    out[ncell + i] = b_param * vvec[i] - du2v;
                }
                Ok(())
            });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            gu.apply(&y[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv.apply(&y[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let u2v = u * u * v;
                out[i] += a_param - (b_param + 1.0) * u + u2v;
                out[ncell + i] += b_param * u - u2v;
            }
            Ok(())
        });
        let gu2 = grid_u.clone();
        let gv2 = grid_v.clone();
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
            gu2.apply(&vvec[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv2.apply(&vvec[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let du2v = 2.0 * u * v * vvec[i] + u * u * vvec[ncell + i];
                out[i] += -(b_param + 1.0) * vvec[i] + du2v;
                out[ncell + i] += b_param * vvec[i] - du2v;
            }
            Ok(())
        });
        cases.push(ImexPdeCase {
            id: "IMEX-2",
            description: "2D Periodic Brusselator (64x64, n=8192, D_u=0.02, D_v=0.04)",
            n,
            tf: 0.5,
            autonomous: true,
            y0,
            pattern,
            linear_kind: ImexLinearKind::SeparableBlock(vec![
                (grid_u, -(b_param + 1.0)),
                (grid_v, 0.0),
            ]),
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
        });
    }

    // IMEX-3: 2D Periodic Allen-Cahn (64x64, n=4096, D=0.01, N(u) = 5*(u - u^3))
    {
        let (nx, ny) = (64usize, 64usize);
        let n = nx * ny;
        let grid = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [0.01, 0.01]).unwrap();
        let pattern = SparsityPattern::from_rows(n, &periodic_2d_pattern(nx, ny)).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                let y = iy as f64 / ny as f64;
                y0[iy * nx + ix] =
                    0.4 * (TAU * x).sin() * (TAU * y).cos() + 0.2 * (2.0 * TAU * x + TAU * y).cos();
            }
        }
        let g1 = grid.clone();
        let g2 = grid.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = 5.0 * (y[i] - y[i] * y[i] * y[i]);
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = 5.0 * (1.0 - 3.0 * y[i] * y[i]) * v[i];
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            g1.apply(y, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..n {
                out[i] += 5.0 * (y[i] - y[i] * y[i] * y[i]);
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            g2.apply(v, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..n {
                out[i] += 5.0 * (1.0 - 3.0 * y[i] * y[i]) * v[i];
            }
            Ok(())
        });
        cases.push(ImexPdeCase {
            id: "IMEX-3",
            description: "2D Periodic Allen-Cahn (64x64, n=4096, D=0.01, N(u)=5*(u-u^3))",
            n,
            tf: 0.5,
            autonomous: true,
            y0,
            pattern,
            linear_kind: ImexLinearKind::Separable(grid, 0.0),
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
        });
    }

    // IMEX-4: Sphere Advection-Reaction-Diffusion (48x96, n=4608, diff=0.05)
    {
        let (nt, np) = (48usize, 96usize);
        let n = nt * np;
        let grid = DiffusionGrid::sphere(nt, np, 1.0, 0.05).unwrap();
        let pattern = grid.sparsity_pattern().unwrap();
        let dt = PI / nt as f64;
        let dp = TAU / np as f64;
        let linear_rate = -0.5;
        let mut y0 = vec![0.0; n];
        let mut q = vec![0.0; n];
        for r in 0..nt {
            let theta = (r as f64 + 0.5) * dt;
            for x in 0..np {
                let phi = x as f64 * dp;
                let idx = r * np + x;
                y0[idx] = 0.4 + 0.2 * theta.sin() * phi.cos() + 0.1 * (2.0 * theta).cos();
                q[idx] = 1.2 + 0.6 * theta.sin() * (2.0 * phi).sin();
            }
        }
        let q1 = Arc::new(q.clone());
        let q2 = Arc::clone(&q1);
        let q3 = Arc::clone(&q1);
        let q4 = Arc::clone(&q1);
        let adv_coeff = 0.5 / (2.0 * dp);
        let g1 = grid.clone();
        let g2 = grid.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (y[next] - y[prev]);
                    out[i] = adv + q1[i] * y[i] * (1.0 - y[i]);
                }
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (v[next] - v[prev]);
                    out[i] = adv + q2[i] * (1.0 - 2.0 * y[i]) * v[i];
                }
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            g1.apply(y, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (y[next] - y[prev]);
                    out[i] += linear_rate * y[i] + adv + q3[i] * y[i] * (1.0 - y[i]);
                }
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            g2.apply(v, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (v[next] - v[prev]);
                    out[i] += linear_rate * v[i] + adv + q4[i] * (1.0 - 2.0 * y[i]) * v[i];
                }
            }
            Ok(())
        });
        cases.push(ImexPdeCase {
            id: "IMEX-4",
            description: "Sphere Advection-Reaction-Diffusion (48x96, n=4608, diff=0.05)",
            n,
            tf: 0.2,
            autonomous: true,
            y0,
            pattern,
            linear_kind: ImexLinearKind::Separable(grid, linear_rate),
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
        });
    }

    // IMEX-5: 1D Stiff Viscous Burgers-Reaction (n=512, D=0.05 on [0,1] periodic, SparseDirectImexLinear)
    {
        let n = 512usize;
        let dx = 1.0 / n as f64;
        let diff = 0.05;
        let c = diff / (dx * dx);
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(3 * n);
        let mut values = Vec::with_capacity(3 * n);
        let mut pat_rows = Vec::with_capacity(n);
        col_ptr.push(0);
        for col in 0..n {
            let prev = (col + n - 1) % n;
            let next = (col + 1) % n;
            let mut entries = vec![(prev, c), (col, -2.0 * c), (next, c)];
            entries.sort_by_key(|e| e.0);
            for (r, v) in entries {
                row_idx.push(r);
                values.push(v);
            }
            col_ptr.push(row_idx.len());
            let mut prows = vec![prev, col, next];
            prows.sort_unstable();
            pat_rows.push(prows);
        }
        let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap();
        let pattern = SparsityPattern::from_rows(n, &pat_rows).unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| {
                let x = i as f64 * dx;
                0.5 + 0.3 * (TAU * x).sin() + 0.1 * (2.0 * TAU * x).cos()
            })
            .collect();
        let lp1 = lp.clone();
        let lp2 = lp.clone();
        let burg_scale = 0.5 / (2.0 * dx);
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * (y[next] * y[next] - y[prev] * y[prev]);
                out[i] = adv + 1.0 * y[i] * (1.0 - y[i]);
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * 2.0 * (y[next] * v[next] - y[prev] * v[prev]);
                out[i] = adv + 1.0 * (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &yc) in y.iter().enumerate() {
                for k in lp1.col_ptr[col]..lp1.col_ptr[col + 1] {
                    out[lp1.row_idx[k]] += lp1.values[k] * yc;
                }
            }
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * (y[next] * y[next] - y[prev] * y[prev]);
                out[i] += adv + 1.0 * y[i] * (1.0 - y[i]);
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &vc) in v.iter().enumerate() {
                for k in lp2.col_ptr[col]..lp2.col_ptr[col + 1] {
                    out[lp2.row_idx[k]] += lp2.values[k] * vc;
                }
            }
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * 2.0 * (y[next] * v[next] - y[prev] * v[prev]);
                out[i] += adv + 1.0 * (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok(())
        });
        cases.push(ImexPdeCase {
            id: "IMEX-5",
            description: "1D Stiff Viscous Burgers-Reaction (n=512, D=0.05 periodic)",
            n,
            tf: 0.2,
            autonomous: true,
            y0,
            pattern,
            linear_kind: ImexLinearKind::Sparse(lp),
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
        });
    }

    // IMEX-6: Noncommuting Stiff Prothero-Robinson-Reaction (n=256, tridiagonal L ~1e5 + noncommuting N(t, y))
    {
        let n = 256usize;
        // Symmetrized tridiagonal L with stiffness ~1e5 (s_i in [10, 50010], max |eig| ~ 2e5)
        let mut s_off = vec![0.0; n.saturating_sub(1)];
        for (i, slot) in s_off.iter_mut().enumerate() {
            let frac = i as f64 / (n - 2).max(1) as f64;
            *slot = 10.0 + 50_000.0 * frac;
        }
        let mut diag = vec![0.0; n];
        for i in 0..n {
            let left = if i > 0 { s_off[i - 1] } else { 0.0 };
            let right = if i + 1 < n { s_off[i] } else { 0.0 };
            let damp = 1.0 + 0.5 * (PI * i as f64 / n as f64).cos();
            diag[i] = -(left + right + damp);
        }
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(3 * n);
        let mut values = Vec::with_capacity(3 * n);
        let mut pat_rows = Vec::with_capacity(n);
        col_ptr.push(0);
        for col in 0..n {
            let mut prows = Vec::with_capacity(3);
            if col > 0 {
                row_idx.push(col - 1);
                values.push(s_off[col - 1]);
                prows.push(col - 1);
            }
            row_idx.push(col);
            values.push(diag[col]);
            prows.push(col);
            if col + 1 < n {
                row_idx.push(col + 1);
                values.push(s_off[col]);
                prows.push(col + 1);
            }
            col_ptr.push(row_idx.len());
            pat_rows.push(prows);
        }
        let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap();
        let pattern = SparsityPattern::from_rows(n, &pat_rows).unwrap();
        let q: Vec<f64> = (0..n)
            .map(|i| 1.5 + 0.8 * (0.17 * i as f64).sin())
            .collect();

        let y_star_at = |t: f64, out: &mut [f64]| {
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = 1.0 + 0.2 * (2.0 * t + 0.1 * i as f64).sin();
            }
        };
        let dy_star_at = |t: f64, out: &mut [f64]| {
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = 0.4 * (2.0 * t + 0.1 * i as f64).cos();
            }
        };
        let d2y_star_at = |t: f64, out: &mut [f64]| {
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = -0.8 * (2.0 * t + 0.1 * i as f64).sin();
            }
        };

        let mut y0 = vec![0.0; n];
        y_star_at(0.0, &mut y0);
        for (i, yi) in y0.iter_mut().enumerate() {
            *yi += 0.02 * (0.3 * i as f64).sin();
        }

        let apply_lp = |lp: &SparseLinearPart, x: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &xc) in x.iter().enumerate() {
                for k in lp.col_ptr[col]..lp.col_ptr[col + 1] {
                    out[lp.row_idx[k]] += lp.values[k] * xc;
                }
            }
        };

        let lp1 = lp.clone();
        let lp2 = lp.clone();
        let lp3 = lp.clone();
        let lp4 = lp.clone();
        let q1 = Arc::new(q.clone());
        let q2 = Arc::clone(&q1);
        let q3 = Arc::clone(&q1);
        let q4 = Arc::clone(&q1);
        let q5 = Arc::clone(&q1);

        let nonlinear_fn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let ys = 1.0 + 0.2 * (2.0 * t + 0.1 * i as f64).sin();
                let dys = 0.4 * (2.0 * t + 0.1 * i as f64).cos();
                let ys_prev = if i > 0 {
                    1.0 + 0.2 * (2.0 * t + 0.1 * (i - 1) as f64).sin()
                } else {
                    0.0
                };
                let ys_next = if i + 1 < n {
                    1.0 + 0.2 * (2.0 * t + 0.1 * (i + 1) as f64).sin()
                } else {
                    0.0
                };
                let mut l_ys = diag[i] * ys;
                if i > 0 {
                    l_ys += s_off[i - 1] * ys_prev;
                }
                if i + 1 < n {
                    l_ys += s_off[i] * ys_next;
                }
                out[i] = dys - l_ys - q1[i] * (y[i] * y[i] * y[i] - ys * ys * ys);
            }
            Ok(())
        });

        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = -3.0 * q2[i] * y[i] * y[i] * v[i];
            }
            Ok(())
        });

        let nl_rhs = Arc::clone(&nonlinear_fn);
        let full_rhs_fn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            apply_lp(&lp1, y, out);
            let mut ys_l = vec![0.0; n];
            nl_rhs(t, y, &mut ys_l)?;
            for i in 0..n {
                out[i] += ys_l[i];
            }
            Ok(())
        });

        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            apply_lp(&lp2, v, out);
            for i in 0..n {
                out[i] += -3.0 * q3[i] * y[i] * y[i] * v[i];
            }
            Ok(())
        });

        let full_df_dt_fn = Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| {
            let mut dys = vec![0.0; n];
            let mut d2ys = vec![0.0; n];
            let mut l_dys = vec![0.0; n];
            dy_star_at(t, &mut dys);
            d2y_star_at(t, &mut d2ys);
            apply_lp(&lp3, &dys, &mut l_dys);
            for i in 0..n {
                let ys = 1.0 + 0.2 * (2.0 * t + 0.1 * i as f64).sin();
                out[i] = d2ys[i] - l_dys[i] + 3.0 * q4[i] * ys * ys * dys[i];
            }
            Ok(())
        });
        let _ = (lp4, q5);

        cases.push(ImexPdeCase {
            id: "IMEX-6",
            description: "Noncommuting Stiff Prothero-Robinson-Reaction (n=256, tridiagonal L ~1e5 + N(t,y))",
            n,
            tf: 0.5,
            autonomous: false,
            y0,
            pattern,
            linear_kind: ImexLinearKind::Sparse(lp),
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: Some(full_df_dt_fn),
        });
    }

    cases
}

impl ImexPdeCase {
    fn build_linear(&self) -> Box<dyn ImexStiffLinear> {
        match &self.linear_kind {
            ImexLinearKind::Separable(grid, rate) => {
                Box::new(SeparableImexLinear::new(grid, *rate, SpatialRows::Serial).unwrap())
            }
            ImexLinearKind::SeparableBlock(specs) => {
                let blocks = specs
                    .iter()
                    .map(|(g, r)| SeparableImexLinear::new(g, *r, SpatialRows::Serial).unwrap())
                    .collect();
                Box::new(SeparableBlockImexLinear::new(blocks).unwrap())
            }
            ImexLinearKind::Sparse(lp) => {
                Box::new(SparseDirectImexLinear::new(lp, SparseLuPath::FlopThreshold).unwrap())
            }
        }
    }

    fn build_imex_problem(&self, guard: &WallCapGuard) -> ImexSplitProblem {
        let nl = Arc::clone(&self.nonlinear_fn);
        let jvp = Arc::clone(&self.nonlinear_jvp_fn);
        let g1 = guard.clone();
        let g2 = guard.clone();
        ImexSplitProblem::new(
            self.id,
            self.n,
            self.autonomous,
            Arc::new(move |t, y, out| {
                g1.check_core()?;
                nl(t, y, out)
            }),
        )
        .unwrap()
        .with_nonlinear_jvp(Arc::new(move |t, y, v, out| {
            g2.check_core()?;
            jvp(t, y, v, out)
        }))
    }

    fn build_ode(&self, guard: &WallCapGuard) -> OdeProblem {
        let rhs = Arc::clone(&self.full_rhs_fn);
        let jvp = Arc::clone(&self.full_jvp_fn);
        let dt = self.full_df_dt_fn.clone();
        let g1 = guard.clone();
        let g2 = guard.clone();
        let g3 = guard.clone();
        OdeProblem::new(
            self.id,
            self.n,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                g1.check_core()?;
                rhs(t, y, out)
            }),
            None,
            None,
            Some(Arc::new(
                move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    g2.check_core()?;
                    jvp(t, y, v, out)
                },
            )),
            dt.map(|f| {
                Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                    g3.check_core()?;
                    f(t, y, out)
                }) as _
            }),
            self.autonomous,
            None,
            None,
        )
        .unwrap()
    }

    fn build_vigilode_problem(&self, guard: &WallCapGuard) -> Problem {
        let rhs = Arc::clone(&self.full_rhs_fn);
        let jvp = Arc::clone(&self.full_jvp_fn);
        let dt = self.full_df_dt_fn.clone();
        let g1 = guard.clone();
        let g2 = guard.clone();
        let g3 = guard.clone();
        let core_to_cb = |e: CoreError| -> CallbackError {
            match e {
                CoreError::FatalCallback(s) => CallbackError::Fatal(s),
                other => CallbackError::Fatal(other.to_string()),
            }
        };
        let mut p = Problem::new(self.n, move |t, y, out| {
            g1.check_cb()?;
            rhs(t, y, out).map_err(core_to_cb)
        })
        .jacobian(Jacobian::sparse_jvp(
            self.pattern.clone(),
            move |t, y, v, out| {
                g2.check_cb()?;
                jvp(t, y, v, out).map_err(core_to_cb)
            },
        ));
        if self.autonomous {
            p = p.autonomous();
        } else if let Some(ft_fn) = dt {
            p = p.time_derivative(move |t, y, out| {
                g3.check_cb()?;
                ft_fn(t, y, out).map_err(core_to_cb)
            });
        }
        p
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImexArm {
    RosImexArk43,
    FrgCurrentWv2,
    P2Reuse,
    SparseLuSymReuse,
}

impl ImexArm {
    fn all() -> [Self; 4] {
        [
            Self::RosImexArk43,
            Self::FrgCurrentWv2,
            Self::P2Reuse,
            Self::SparseLuSymReuse,
        ]
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::RosImexArk43 => "ros_imex_ark43",
            Self::FrgCurrentWv2 => "frg_current_w_v2",
            Self::P2Reuse => "p2_reuse",
            Self::SparseLuSymReuse => "sparse_lu_sym_reuse",
        }
    }
}

struct ImexExecOut {
    success: bool,
    status: String,
    error_message: Option<String>,
    y_out: Option<Vec<Vec<f64>>>,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    critical_depth: usize,
    work: WorkRecord,
}

fn execute_imex_arm(
    case: &ImexPdeCase,
    arm: ImexArm,
    rtol: f64,
    atol: f64,
    times: &[f64],
    sparse_cache: &mut Option<PreparedSparseCache>,
) -> ImexExecOut {
    let tf = case.tf;
    let guard = WallCapGuard::new(PER_CALL_WALL_CAP_S);
    let err_out = |msg: String| -> ImexExecOut {
        ImexExecOut {
            success: false,
            status: if msg.contains("wall cap") {
                "timeout".into()
            } else {
                "typed_failure".into()
            },
            error_message: Some(msg),
            y_out: None,
            accepted_steps: 0,
            rejected_steps: 0,
            attempts: 0,
            critical_depth: 0,
            work: WorkRecord::default(),
        }
    };

    match arm {
        ImexArm::RosImexArk43 => {
            let prob = case.build_imex_problem(&guard);
            let mut lin = case.build_linear();
            let mut ws = ImexRosenbrockWorkspace::new(case.n).unwrap();
            let sched = OutputSchedule::new(times.to_vec()).unwrap();
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                h0: 1.0e-4,
                max_steps: 20_000,
                ..Options::default()
            };
            let cfg = ImexRosenbrockConfig::default();
            match VigilODE::solve_imex_with_schedule(
                &prob,
                lin.as_mut(),
                (0.0, tf),
                &case.y0,
                &opts,
                &cfg,
                &sched,
                &mut ws,
            ) {
                Ok(sol) => {
                    let ok = sol.is_success() && sol.y.len() == times.len();
                    ImexExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok {
                            None
                        } else {
                            Some(format!("{:?}", sol.status))
                        },
                        y_out: if ok { Some(sol.y) } else { None },
                        accepted_steps: sol.stats.accepted_steps,
                        rejected_steps: sol.stats.rejected_steps,
                        attempts: sol.stats.attempts,
                        critical_depth: sol.critical_depth,
                        work: sol.stats.counters,
                    }
                }
                Err(e) => err_out(e.to_string()),
            }
        }
        ImexArm::FrgCurrentWv2 | ImexArm::P2Reuse => {
            let ode = case.build_ode(&guard);
            let lin = mf_linear_config();
            let mut ws = match Rodas5pMfFastWorkspace::new(&ode, &lin) {
                Ok(w) => w,
                Err(e) => return err_out(e.to_string()),
            };
            ws.set_gmres_into(true);
            if let Err(e) = ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling) {
                return err_out(e.to_string());
            }
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            if arm == ImexArm::FrgCurrentWv2
                && let Err(e) = ws.set_frg_current_w(Some(FrgCurrentWConfig::default()))
            {
                return err_out(e.to_string());
            }
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                initial_step: 1.0e-4,
                max_attempts: 20_000,
                ..AdaptiveStepConfig::default()
            };
            let sched = OutputSchedule::new(times.to_vec()).unwrap();
            match ws.integrate_observed(&ode, (0.0, tf), &case.y0, &adaptive, &sched) {
                Ok(r) => {
                    let obs = &r.observed;
                    let ok = obs.success
                        && obs.t.len() == times.len()
                        && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                    ImexExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok { None } else { Some(obs.message.clone()) },
                        y_out: if ok { Some(obs.y.clone()) } else { None },
                        accepted_steps: r.accepted_steps,
                        rejected_steps: r.rejected_steps,
                        attempts: r.attempts,
                        critical_depth: 8,
                        work: WorkRecord::from(&obs.counters),
                    }
                }
                Err(e) => err_out(e.to_string()),
            }
        }
        ImexArm::SparseLuSymReuse => {
            if sparse_cache.is_none() {
                match PreparedSparseCache::new(&case.pattern, SparseLuPath::FlopThreshold) {
                    Ok(c) => *sparse_cache = Some(c),
                    Err(e) => return err_out(e.to_string()),
                }
            }
            let p = case.build_vigilode_problem(&guard);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                h0: 1.0e-4,
                max_steps: 20_000,
                dense_output: true,
                ..Options::default()
            };
            let cache = sparse_cache.as_mut().expect("populated");
            match cache.solve(&p, (0.0, tf), &case.y0, &opts) {
                Ok(sol) => {
                    let mut ok = sol.is_success();
                    let mut ys = Vec::with_capacity(times.len());
                    if ok {
                        for &tk in times {
                            if let Some(yk) = sol.at(tk) {
                                ys.push(yk);
                            } else {
                                ok = false;
                                break;
                            }
                        }
                    }
                    ImexExecOut {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        error_message: if ok {
                            None
                        } else {
                            Some(format!("{:?}", sol.status))
                        },
                        y_out: if ok { Some(ys) } else { None },
                        accepted_steps: sol.stats.accepted_steps,
                        rejected_steps: sol.stats.rejected_steps,
                        attempts: sol.stats.attempts,
                        critical_depth: 8,
                        work: sol.stats.counters,
                    }
                }
                Err(e) => err_out(e.to_string()),
            }
        }
    }
}

fn run_suite_imex_pde() -> Value {
    let cases = build_imex_pde_cases();
    let targets = [1.0e-4_f64, 1.0e-6, 1.0e-8];
    let ladder = [
        1.0e-2_f64, 3.0e-3, 1.0e-3, 3.0e-4, 1.0e-4, 3.0e-5, 1.0e-5, 3.0e-6, 1.0e-6, 3.0e-7, 1.0e-7,
        3.0e-8, 1.0e-8, 3.0e-9, 1.0e-9,
    ];
    let mut rows = Vec::new();
    let mut sp_vs_frg = Vec::new();
    let mut sp_vs_p2 = Vec::new();
    let mut sp_vs_sparse = Vec::new();

    for case in &cases {
        eprintln!("[imex_pde] running {} ({})...", case.id, case.description);
        let times = uniform11_times(case.tf);

        // Tight Uniform(11) reference: ros_imex_ark43 on IMEX-1..IMEX-5, sparse_lu_sym_reuse on IMEX-6
        let ref_guard = WallCapGuard::new(180.0);
        let ref_cfg = ImexRosenbrockConfig::default();
        let (ref_y, ref_proxy): (Vec<Vec<f64>>, f64) = if case.id == "IMEX-6" {
            let p_ref = case.build_vigilode_problem(&ref_guard);
            let mut ref_cache =
                PreparedSparseCache::new(&case.pattern, SparseLuPath::FlopThreshold)
                    .expect("imex-6 sparse ref cache");
            let s1 = ref_cache
                .solve(
                    &p_ref,
                    (0.0, case.tf),
                    &case.y0,
                    &Options {
                        rtol: 1.0e-12,
                        atol: Atol::Scalar(1.0e-14),
                        h0: 1.0e-5,
                        max_steps: 100_000,
                        dense_output: true,
                        ..Options::default()
                    },
                )
                .expect("imex-6 sparse ref1");
            assert!(s1.is_success(), "imex-6 sparse ref1 failed");
            let y1: Vec<Vec<f64>> = times.iter().map(|&t| s1.at(t).unwrap()).collect();
            let s2 = ref_cache
                .solve(
                    &p_ref,
                    (0.0, case.tf),
                    &case.y0,
                    &Options {
                        rtol: 1.0e-11,
                        atol: Atol::Scalar(1.0e-13),
                        h0: 1.0e-5,
                        max_steps: 100_000,
                        dense_output: true,
                        ..Options::default()
                    },
                )
                .expect("imex-6 sparse ref2");
            assert!(s2.is_success(), "imex-6 sparse ref2 failed");
            let y2: Vec<Vec<f64>> = times.iter().map(|&t| s2.at(t).unwrap()).collect();
            let px = traj_rel_l2_err(&y1, &y2);
            (y1, px)
        } else {
            let ref_prob = case.build_imex_problem(&ref_guard);
            let mut ref_lin = case.build_linear();
            let mut ref_ws = ImexRosenbrockWorkspace::new(case.n).unwrap();
            let ref_sched = OutputSchedule::new(times.clone()).unwrap();
            let ref_sol = VigilODE::solve_imex_with_schedule(
                &ref_prob,
                ref_lin.as_mut(),
                (0.0, case.tf),
                &case.y0,
                &Options {
                    rtol: 1.0e-12,
                    atol: Atol::Scalar(1.0e-14),
                    h0: 1.0e-5,
                    max_steps: 100_000,
                    ..Options::default()
                },
                &ref_cfg,
                &ref_sched,
                &mut ref_ws,
            )
            .expect("imex reference solve");
            assert!(ref_sol.is_success(), "imex ref failed on {}", case.id);
            let ref_sol_2 = VigilODE::solve_imex_with_schedule(
                &ref_prob,
                ref_lin.as_mut(),
                (0.0, case.tf),
                &case.y0,
                &Options {
                    rtol: 1.0e-11,
                    atol: Atol::Scalar(1.0e-13),
                    h0: 1.0e-5,
                    max_steps: 100_000,
                    ..Options::default()
                },
                &ref_cfg,
                &ref_sched,
                &mut ref_ws,
            )
            .expect("imex reference2 solve");
            let px = traj_rel_l2_err(&ref_sol.y, &ref_sol_2.y);
            (ref_sol.y, px)
        };

        // Prewarmed hot-loop zero-alloc audit for ros_imex_ark43
        let alloc_guard = WallCapGuard::new(30.0);
        let alloc_prob = case.build_imex_problem(&alloc_guard);
        let mut alloc_lin = case.build_linear();
        let mut alloc_ws = ImexRosenbrockWorkspace::new(case.n).unwrap();
        let mut y_warm = vec![0.0; case.n];
        let mut alloc_ctr = WorkCounters::default();
        let adapt_warm = AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol: 1.0e-8,
            initial_step: 1.0e-4,
            max_attempts: 20_000,
            ..AdaptiveStepConfig::default()
        };
        let _ = alloc_ws
            .integrate_endpoints_into(
                &alloc_prob,
                alloc_lin.as_mut(),
                (0.0, (0.05 * case.tf).min(case.tf)),
                &case.y0,
                &adapt_warm,
                &ref_cfg,
                &mut y_warm,
                &mut alloc_ctr,
            )
            .unwrap();
        let (hot_res, hot_snap) = with_alloc_tracking(|| {
            alloc_ws.integrate_endpoints_into(
                &alloc_prob,
                alloc_lin.as_mut(),
                (0.0, (0.15 * case.tf).min(case.tf)),
                &case.y0,
                &adapt_warm,
                &ref_cfg,
                &mut y_warm,
                &mut alloc_ctr,
            )
        });
        assert!(hot_res.is_ok());

        struct ImexCalib {
            rtol: f64,
            atol: f64,
            rel_l2_err: f64,
            weighted_err: f64,
            accepted_steps: usize,
            rejected_steps: usize,
            attempts: usize,
            critical_depth: usize,
            work: WorkRecord,
        }

        let mut arm_calibs: Vec<(ImexArm, Vec<ImexCalib>, Option<String>)> = Vec::new();
        for arm in ImexArm::all() {
            let mut entries = Vec::new();
            let mut stop_reason: Option<String> = None;
            let mut sc: Option<PreparedSparseCache> = None;
            for &rtol in &ladder {
                let atol = 0.01 * rtol;
                let out = execute_imex_arm(case, arm, rtol, atol, &times, &mut sc);
                if out.success
                    && let Some(ref y_out) = out.y_out
                {
                    let l2err = traj_rel_l2_err(y_out, &ref_y);
                    let werr = traj_weighted_err(y_out, &ref_y, 0.001);
                    entries.push(ImexCalib {
                        rtol,
                        atol,
                        rel_l2_err: l2err,
                        weighted_err: werr,
                        accepted_steps: out.accepted_steps,
                        rejected_steps: out.rejected_steps,
                        attempts: out.attempts,
                        critical_depth: out.critical_depth,
                        work: out.work,
                    });
                } else {
                    stop_reason = Some(format!(
                        "{}: {}",
                        out.status,
                        out.error_message.unwrap_or_default()
                    ));
                    break;
                }
            }
            arm_calibs.push((arm, entries, stop_reason));
        }

        for &target in &targets {
            let mut matched_arms: Vec<(ImexArm, &ImexCalib)> = Vec::new();
            let mut arm_map = serde_json::Map::new();

            for (arm, entries, stop_reason) in &arm_calibs {
                let best = entries
                    .iter()
                    .filter(|e| e.rel_l2_err <= target)
                    .max_by(|a, b| a.rtol.total_cmp(&b.rtol));
                if let Some(b) = best {
                    matched_arms.push((*arm, b));
                    arm_map.insert(
                        arm.as_str().into(),
                        json!({
                            "status": "matched",
                            "rtol": b.rtol,
                            "atol": b.atol,
                            "rel_l2_err": b.rel_l2_err,
                            "weighted_err": b.weighted_err,
                            "accepted_steps": b.accepted_steps,
                            "rejected_steps": b.rejected_steps,
                            "attempts": b.attempts,
                            "critical_depth": b.critical_depth,
                            "hot_loop_allocations": if *arm == ImexArm::RosImexArk43 { Some(hot_snap.allocation_count) } else { None },
                            "work": b.work,
                        }),
                    );
                } else {
                    arm_map.insert(
                        arm.as_str().into(),
                        json!({
                            "status": "unmatched",
                            "stop_reason": stop_reason,
                            "best_rel_l2_err": entries.iter().map(|e| e.rel_l2_err).fold(f64::INFINITY, f64::min),
                        }),
                    );
                }
            }

            // Paired Core-0 timing
            if !matched_arms.is_empty() {
                let k = matched_arms.len();
                let mut scs: Vec<Option<PreparedSparseCache>> = (0..k)
                    .map(|i| {
                        if matched_arms[i].0 == ImexArm::SparseLuSymReuse {
                            PreparedSparseCache::new(&case.pattern, SparseLuPath::FlopThreshold)
                                .ok()
                        } else {
                            None
                        }
                    })
                    .collect();
                TRACK_ALLOC.store(false, Ordering::SeqCst);
                for _ in 0..BENCH_WARMUPS {
                    for i in 0..k {
                        let (arm, ce) = matched_arms[i];
                        let _ = execute_imex_arm(case, arm, ce.rtol, ce.atol, &times, &mut scs[i]);
                    }
                }
                let mut wall_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
                let mut cpu_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
                for b in 0..BENCH_BLOCKS {
                    for off in 0..k {
                        let i = (b + off) % k;
                        let (arm, ce) = matched_arms[i];
                        let w0 = Instant::now();
                        let c0 = process_cpu_ns();
                        let out =
                            execute_imex_arm(case, arm, ce.rtol, ce.atol, &times, &mut scs[i]);
                        let dt = w0.elapsed().as_nanos() as u64;
                        let dc = process_cpu_ns().saturating_sub(c0);
                        if out.success {
                            wall_ns[i].push(dt);
                            cpu_ns[i].push(dc);
                        }
                    }
                }
                for i in 0..k {
                    let name = matched_arms[i].0.as_str();
                    if let Some(obj) = arm_map.get_mut(name).and_then(|v| v.as_object_mut()) {
                        obj.insert("median_wall_ms".into(), json!(median_ms(&wall_ns[i])));
                        obj.insert("median_cpu_ms".into(), json!(median_ms(&cpu_ns[i])));
                        obj.insert("timing_authority".into(), json!("diagnostic_only"));
                    }
                }
            }

            let ros_ms = arm_map
                .get("ros_imex_ark43")
                .and_then(|v| v["median_wall_ms"].as_f64());
            let sp = |other: &str| -> Option<f64> {
                let r = ros_ms?;
                let o = arm_map
                    .get(other)
                    .and_then(|v| v["median_wall_ms"].as_f64())?;
                if r > 0.0 && o > 0.0 {
                    Some(o / r)
                } else {
                    None
                }
            };
            let s_frg = sp("frg_current_w_v2");
            let s_p2 = sp("p2_reuse");
            let s_sparse = sp("sparse_lu_sym_reuse");
            if let Some(v) = s_frg {
                sp_vs_frg.push(v);
            }
            if let Some(v) = s_p2 {
                sp_vs_p2.push(v);
            }
            if let Some(v) = s_sparse {
                sp_vs_sparse.push(v);
            }

            rows.push(json!({
                "case_id": case.id,
                "description": case.description,
                "n": case.n,
                "autonomous": case.autonomous,
                "target": target,
                "reference_proxy_err": ref_proxy,
                "ros_imex_hot_loop_allocs": hot_snap.allocation_count,
                "speedup_vs_frg_current_w_v2": s_frg,
                "speedup_vs_p2_reuse": s_p2,
                "speedup_vs_sparse_lu_sym_reuse": s_sparse,
                "timing_authority": "diagnostic_only",
                "arms": arm_map,
            }));
        }
    }

    let ros_matched = rows
        .iter()
        .filter(|r| r["arms"]["ros_imex_ark43"]["status"].as_str() == Some("matched"))
        .count();
    let frg_matched = rows
        .iter()
        .filter(|r| r["arms"]["frg_current_w_v2"]["status"].as_str() == Some("matched"))
        .count();
    let p2_matched = rows
        .iter()
        .filter(|r| r["arms"]["p2_reuse"]["status"].as_str() == Some("matched"))
        .count();
    let sparse_matched = rows
        .iter()
        .filter(|r| r["arms"]["sparse_lu_sym_reuse"]["status"].as_str() == Some("matched"))
        .count();

    json!({
        "schema": "vigilode-imex-frg-imex-pde-suite-v1",
        "timing_authority": "diagnostic_only",
        "warmups": BENCH_WARMUPS,
        "blocks": BENCH_BLOCKS,
        "total_rows": rows.len(),
        "summary": {
            "matched_counts_out_of_18": {
                "ros_imex_ark43": ros_matched,
                "frg_current_w_v2": frg_matched,
                "p2_reuse": p2_matched,
                "sparse_lu_sym_reuse": sparse_matched,
            },
            "ros_imex_speedup_vs_frg_current_w_v2": { "median": median_f64(&sp_vs_frg), "geomean": geomean_f64(&sp_vs_frg) },
            "ros_imex_speedup_vs_p2_reuse": { "median": median_f64(&sp_vs_p2), "geomean": geomean_f64(&sp_vs_p2) },
            "ros_imex_speedup_vs_sparse_lu_sym_reuse": { "median": median_f64(&sp_vs_sparse), "geomean": geomean_f64(&sp_vs_sparse) },
        },
        "rows": rows,
    })
}

// ===========================================================================
// PART 4: Expanded Order Ladders (Endpoints + Uniform(11))
// ===========================================================================

fn compute_slopes(errs: &[f64]) -> Vec<f64> {
    errs.windows(2)
        .filter(|w| w[0].is_finite() && w[1].is_finite() && w[1] > 1.0e-13 && w[0] > 0.0)
        .map(|w| (w[0] / w[1]).log2())
        .collect()
}

fn noncommuting_tridiag_sparse(n: usize, diff: f64) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for col in 0..n {
        let prev = (col + n - 1) % n;
        let next = (col + 1) % n;
        let mut entries = vec![(prev, diff), (col, -2.0 * diff), (next, diff)];
        entries.sort_by_key(|e| e.0);
        for (r, v) in entries {
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

fn run_suite_order_ladders() -> Value {
    let tight_lin = LinearSolverConfig {
        rtol: 1.0e-13,
        atol: 1.0e-15,
        ..mf_linear_config()
    };

    // 1. frg_current_w_v2 on G-H1 (n=32), G-H5 (n=64), G-H12 (n=32), G-H12-N16 (n=16), G-H4 (n=128)
    let frg_specs: Vec<(&str, Vec<usize>)> = vec![
        ("G-H1", vec![10, 20, 40, 80, 160]),
        ("G-H5", vec![10, 20, 40, 80, 160]),
        ("G-H12", vec![10, 20, 40, 80, 160]),
        ("G-H12-N16", vec![10, 20, 40, 80, 160]),
        ("G-H4", vec![40, 80, 160, 320, 640]),
    ];

    let mut frg_ladders = Vec::new();
    for (cid, steps_list) in &frg_specs {
        eprintln!("[order_ladders] frg_current_w_v2 on {cid}...");
        let case = TrackGCase::from_id(cid);
        let (u_ref, ref_method, ref_proxy) = case.reference_states();
        let guard = WallCapGuard::new(60.0);
        let ode = case.build_ode(&guard);
        let tf = case.duration();
        let y0 = case.y0();

        let mut ep_errs = Vec::with_capacity(steps_list.len());
        let mut u11_errs = Vec::with_capacity(steps_list.len());
        let mut step_rows = Vec::with_capacity(steps_list.len());

        for &n_steps in steps_list {
            assert_eq!(
                n_steps % 10,
                0,
                "n_steps must be divisible by 10 for grid-node Uniform(11)"
            );
            let stride = n_steps / 10;
            let h = tf / n_steps as f64;
            let mut ws = Rodas5pMfFastWorkspace::new(&ode, &tight_lin).unwrap();
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .unwrap();
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            ws.set_frg_current_w(Some(FrgCurrentWConfig::default()))
                .unwrap();

            let mut y = y0.clone();
            let mut ctr = WorkCounters::default();
            let mut u11_y = Vec::with_capacity(11);
            u11_y.push(y.clone());
            let mut ok = true;
            let mut err_msg: Option<String> = None;

            for step in 0..n_steps {
                let t = step as f64 * h;
                let step_h = if step + 1 == n_steps { tf - t } else { h };
                match ws.attempt(&ode, t, &y, step_h, true, None, 1.0e-13, 1.0e-13, &mut ctr) {
                    Ok(_) => {
                        y.copy_from_slice(ws.y_new());
                        if (step + 1) % stride == 0 {
                            u11_y.push(y.clone());
                        }
                    }
                    Err(e) => {
                        ok = false;
                        err_msg = Some(e.to_string());
                        break;
                    }
                }
            }
            let (ep_err, u11_err) = if ok && u11_y.len() == 11 {
                let d_ep: Vec<f64> = y
                    .iter()
                    .zip(u_ref.last().unwrap())
                    .map(|(a, b)| a - b)
                    .collect();
                let mut max_u11 = 0.0_f64;
                for (yc, yr) in u11_y.iter().zip(&u_ref) {
                    let d: Vec<f64> = yc.iter().zip(yr).map(|(a, b)| a - b).collect();
                    max_u11 = max_u11.max(safe_l2(&d));
                }
                (safe_l2(&d_ep), max_u11)
            } else {
                (f64::INFINITY, f64::INFINITY)
            };
            ep_errs.push(ep_err);
            u11_errs.push(u11_err);
            step_rows.push(json!({
                "n_steps": n_steps,
                "h": h,
                "success": ok,
                "error": err_msg,
                "endpoint_err_l2": ep_err,
                "grid_node_uniform11_err_l2": u11_err,
                "work": WorkRecord::from(&ctr),
            }));
        }

        let ep_slopes = compute_slopes(&ep_errs);
        let u11_slopes = compute_slopes(&u11_errs);
        frg_ladders.push(json!({
            "case_id": cid,
            "n": case.n(),
            "arm": "frg_current_w_v2",
            "reference_method": ref_method,
            "reference_proxy_err": ref_proxy,
            "schedule_note": "Rodas5pMfFastWorkspace fixed-step ladder has no polynomial dense interpolant; grid-node samples coincide with endpoint-dominated step boundaries (adaptive runs use step-clipped OutputCollector).",
            "endpoint_slopes": ep_slopes,
            "grid_node_uniform11_slopes": u11_slopes,
            "max_endpoint_slope": ep_slopes.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            "max_grid_node_uniform11_slope": u11_slopes.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            "steps": step_rows,
        }));
    }

    // 2. ros_imex_ark43 on noncommuting nonlinear PDE (n=16, n=128) with NON-NODAL dense output
    let mut imex_noncomm_ladders = Vec::new();
    let tf_nc = 0.5_f64;
    let dense_nc_times = non_nodal_dense_times(tf_nc);
    let dense_nc = OutputSchedule::new(dense_nc_times.clone()).unwrap();
    let ep_nc = OutputSchedule::new(vec![0.0, tf_nc]).unwrap();
    let cfg_imex = ImexRosenbrockConfig::default();

    for n in [16usize, 128] {
        eprintln!("[order_ladders] ros_imex_ark43 noncommuting PDE n={n} (non-nodal dense)...");
        let lp = noncommuting_tridiag_sparse(n, 4.0);
        let prob = ImexSplitProblem::new(
            format!("noncommuting-imex-{n}"),
            n,
            false,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                for i in 0..n {
                    let next = (i + 1) % n;
                    let alpha = 0.4 + 0.5 * ((i + 1) as f64 / n as f64);
                    let drive = 0.2 * ((1.0 + 0.3 * (i % 5) as f64) * t).sin();
                    out[i] = -alpha * y[i] * y[i] + 0.35 * y[i] * y[next] + drive;
                }
                Ok(())
            }),
        )
        .unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| 0.5 + 0.3 * (0.4 * (i as f64 + 1.0)).cos())
            .collect();

        let mut ref_lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut ref_ws = ImexRosenbrockWorkspace::new(n).unwrap();
        let ref_res = ref_ws
            .integrate_fixed_steps_observed(
                &prob,
                &mut ref_lin,
                (0.0, tf_nc),
                &y0,
                1280,
                &dense_nc,
                &cfg_imex,
            )
            .unwrap();
        let ref_res2 = ref_ws
            .integrate_fixed_steps_observed(
                &prob,
                &mut ref_lin,
                (0.0, tf_nc),
                &y0,
                640,
                &dense_nc,
                &cfg_imex,
            )
            .unwrap();
        let mut nc_ref_proxy = 0.0_f64;
        for (a, b) in ref_res.observed.y.iter().zip(&ref_res2.observed.y) {
            let d: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - y).collect();
            nc_ref_proxy = nc_ref_proxy.max(safe_l2(&d));
        }

        let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
        let step_counts = [10usize, 20, 40, 80];
        let mut ep_errs = Vec::new();
        let mut dense_errs = Vec::new();
        let mut step_rows = Vec::new();

        for &steps in &step_counts {
            let res_ep = ws
                .integrate_fixed_steps_observed(
                    &prob,
                    &mut lin,
                    (0.0, tf_nc),
                    &y0,
                    steps,
                    &ep_nc,
                    &cfg_imex,
                )
                .unwrap();
            let d_ep: Vec<f64> = res_ep
                .observed
                .y
                .last()
                .unwrap()
                .iter()
                .zip(ref_res.observed.y.last().unwrap())
                .map(|(a, b)| a - b)
                .collect();
            let ep_err = safe_l2(&d_ep);

            let res_dense = ws
                .integrate_fixed_steps_observed(
                    &prob,
                    &mut lin,
                    (0.0, tf_nc),
                    &y0,
                    steps,
                    &dense_nc,
                    &cfg_imex,
                )
                .unwrap();
            let mut max_dense = 0.0_f64;
            for (yc, yr) in res_dense.observed.y.iter().zip(&ref_res.observed.y) {
                let d: Vec<f64> = yc.iter().zip(yr).map(|(a, b)| a - b).collect();
                max_dense = max_dense.max(safe_l2(&d));
            }
            ep_errs.push(ep_err);
            dense_errs.push(max_dense);
            step_rows.push(json!({
                "n_steps": steps,
                "h": tf_nc / steps as f64,
                "endpoint_err_l2": ep_err,
                "non_nodal_dense_err_l2": max_dense,
                "critical_depth": res_dense.critical_depth,
                "work": WorkRecord::from(&res_dense.observed.counters),
            }));
        }

        let ep_slopes = compute_slopes(&ep_errs);
        let dense_slopes = compute_slopes(&dense_errs);
        imex_noncomm_ladders.push(json!({
            "case_id": format!("noncommuting_pde_n{n}"),
            "n": n,
            "arm": "ros_imex_ark43",
            "reference_method": "ros_imex_ark43(n_steps=1280)",
            "reference_proxy_err_vs_640": nc_ref_proxy,
            "dense_timestamps_formula": "0.0 + [tf * (k + 0.371) / 10.0 for k=0..10] + tf (non-nodal)",
            "endpoint_slopes": ep_slopes,
            "non_nodal_dense_slopes": dense_slopes,
            "min_endpoint_slope": ep_slopes.iter().copied().fold(f64::INFINITY, f64::min),
            "min_non_nodal_dense_slope": dense_slopes.iter().copied().fold(f64::INFINITY, f64::min),
            "steps": step_rows,
        }));
    }

    // 3. ros_imex_ark43 on stiff Prothero-Robinson (lambda = -1e4) + Direct-LU reference parity (NON-NODAL dense)
    eprintln!(
        "[order_ladders] ros_imex_ark43 stiff Prothero-Robinson lambda=-1e4 (non-nodal dense)..."
    );
    let lambda = -1.0e4_f64;
    let tf_pr = 1.0_f64;
    let dense_pr_times = non_nodal_dense_times(tf_pr);
    let dense_pr = OutputSchedule::new(dense_pr_times.clone()).unwrap();
    let ep_pr = OutputSchedule::new(vec![0.0, tf_pr]).unwrap();
    let lp_pr = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![lambda]).unwrap();
    let prob_pr = ImexSplitProblem::new(
        "stiff-pr-1e4",
        1,
        false,
        Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| {
            out[0] = -lambda * t.sin() + t.cos();
            Ok(())
        }),
    )
    .unwrap();
    let y0_pr = [0.0_f64];
    let mut lin_pr = SparseDirectImexLinear::new(&lp_pr, SparseLuPath::FlopThreshold).unwrap();
    let mut ws_pr = ImexRosenbrockWorkspace::new(1).unwrap();

    // Direct-LU Rodas5p reference parity
    let direct_ode = OdeProblem::new(
        "stiff-pr-direct-lu",
        1,
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            out[0] = lambda * (y[0] - t.sin()) + t.cos();
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t: f64, _y: &[f64]| {
            let mut jac = DenseMatrix::zeros(1, 1);
            jac[(0, 0)] = lambda;
            Ok(jac)
        })),
        None,
        Some(Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| {
            out[0] = -lambda * t.cos() - t.sin();
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    let (direct_ref, _) = integrate_rodas5p_fast_observed_with_atol(
        &direct_ode,
        (0.0, tf_pr),
        &y0_pr,
        &AdaptiveStepConfig {
            rtol: 1.0e-11,
            atol: 1.0e-13,
            initial_step: 1.0e-4,
            max_attempts: 100_000,
            ..AdaptiveStepConfig::default()
        },
        &dense_pr,
        &[1.0e-13],
    )
    .unwrap();
    let direct_parity_vs_exact: f64 = direct_ref
        .observed
        .t
        .iter()
        .zip(&direct_ref.observed.y)
        .map(|(&t, y)| (y[0] - t.sin()).abs())
        .fold(0.0, f64::max);

    let pr_steps = [20usize, 40, 80, 160, 320];
    let mut pr_ep_errs = Vec::new();
    let mut pr_dense_errs = Vec::new();
    let mut pr_vs_direct_errs = Vec::new();
    let mut pr_rows = Vec::new();
    for &steps in &pr_steps {
        let res_ep = ws_pr
            .integrate_fixed_steps_observed(
                &prob_pr,
                &mut lin_pr,
                (0.0, tf_pr),
                &y0_pr,
                steps,
                &ep_pr,
                &cfg_imex,
            )
            .unwrap();
        let ep_err = (res_ep.observed.y.last().unwrap()[0] - tf_pr.sin()).abs();

        let res_dense = ws_pr
            .integrate_fixed_steps_observed(
                &prob_pr,
                &mut lin_pr,
                (0.0, tf_pr),
                &y0_pr,
                steps,
                &dense_pr,
                &cfg_imex,
            )
            .unwrap();
        let max_dense = res_dense
            .observed
            .t
            .iter()
            .zip(&res_dense.observed.y)
            .map(|(&t, y)| (y[0] - t.sin()).abs())
            .fold(0.0, f64::max);
        let max_vs_direct = res_dense
            .observed
            .y
            .iter()
            .zip(&direct_ref.observed.y)
            .map(|(a, b)| (a[0] - b[0]).abs())
            .fold(0.0, f64::max);

        pr_ep_errs.push(ep_err);
        pr_dense_errs.push(max_dense);
        pr_vs_direct_errs.push(max_vs_direct);
        pr_rows.push(json!({
            "n_steps": steps,
            "h": tf_pr / steps as f64,
            "lambda_h": lambda * (tf_pr / steps as f64),
            "endpoint_err_abs": ep_err,
            "non_nodal_dense_err_abs": max_dense,
            "non_nodal_dense_diff_vs_direct_lu_ref": max_vs_direct,
        }));
    }
    let pr_ep_monotone = pr_ep_errs
        .windows(2)
        .all(|w| w[1] < w[0] || w[1] <= 1.0e-12);
    let pr_dense_monotone = pr_dense_errs
        .windows(2)
        .all(|w| w[1] < w[0] || w[1] <= 1.0e-12);
    let pr_ep_slopes = compute_slopes(&pr_ep_errs);
    let pr_dense_slopes = compute_slopes(&pr_dense_errs);
    let pr_vs_direct_slopes = compute_slopes(&pr_vs_direct_errs);

    // Adaptive Direct-LU vs Adaptive ros_imex_ark43 parity at rtol=1e-6
    let imex_ad = ws_pr
        .integrate_observed(
            &prob_pr,
            &mut lin_pr,
            (0.0, tf_pr),
            &y0_pr,
            &AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-8,
                initial_step: 1.0e-3,
                max_attempts: 50_000,
                ..AdaptiveStepConfig::default()
            },
            &dense_pr,
            &cfg_imex,
        )
        .unwrap();
    let (direct_ad, _) = integrate_rodas5p_fast_observed_with_atol(
        &direct_ode,
        (0.0, tf_pr),
        &y0_pr,
        &AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol: 1.0e-8,
            initial_step: 1.0e-3,
            max_attempts: 50_000,
            ..AdaptiveStepConfig::default()
        },
        &dense_pr,
        &[1.0e-8],
    )
    .unwrap();
    let imex_ad_err = imex_ad
        .observed
        .t
        .iter()
        .zip(&imex_ad.observed.y)
        .map(|(&t, y)| (y[0] - t.sin()).abs())
        .fold(0.0, f64::max);
    let direct_ad_err = direct_ad
        .observed
        .t
        .iter()
        .zip(&direct_ad.observed.y)
        .map(|(&t, y)| (y[0] - t.sin()).abs())
        .fold(0.0, f64::max);
    let ad_parity = imex_ad
        .observed
        .y
        .iter()
        .zip(&direct_ad.observed.y)
        .map(|(a, b)| (a[0] - b[0]).abs())
        .fold(0.0, f64::max);

    json!({
        "schema": "vigilode-imex-frg-order-ladders-expanded-v1",
        "frg_current_w_v2_ladders": frg_ladders,
        "ros_imex_ark43_noncommuting_ladders": imex_noncomm_ladders,
        "ros_imex_ark43_stiff_prothero_robinson": {
            "lambda": lambda,
            "stage_order": 2,
            "stiff_order_reduction_note": "ARK4(3)6L[2]SA has stage order 2 (L-stable SDIRK implicit arm) and exhibits expected stiff order reduction (~1-2 order in |lambda*h| >> 1 regime) rather than classical order 4.",
            "dense_timestamps_formula": "0.0 + [tf * (k + 0.371) / 10.0 for k=0..10] + tf (non-nodal)",
            "endpoint_monotone_decrease": pr_ep_monotone,
            "non_nodal_dense_monotone_decrease": pr_dense_monotone,
            "endpoint_slopes": pr_ep_slopes,
            "non_nodal_dense_slopes": pr_dense_slopes,
            "vs_direct_lu_slopes": pr_vs_direct_slopes,
            "direct_lu_ref_err_vs_exact": direct_parity_vs_exact,
            "adaptive_1e6": {
                "imex_max_err_vs_exact": imex_ad_err,
                "direct_lu_max_err_vs_exact": direct_ad_err,
                "imex_vs_direct_lu_diff": ad_parity,
                "imex_accepted_steps": imex_ad.accepted_steps,
                "direct_lu_accepted_steps": direct_ad.accepted_steps,
            },
            "steps": pr_rows,
        },
    })
}

// H0 bounded baseline pilot; solver code and historical suites unchanged.
fn run_rdi_h0_pilot() -> Value {
    let mut rows = Vec::new();
    let mut cases = Vec::new();
    for case in build_imex_pde_cases()
        .iter()
        .filter(|c| c.id == "IMEX-5" || c.id == "IMEX-6")
    {
        let times = uniform11_times(case.tf);
        cases.push(json!({"case_id":case.id,"n":case.n,"times":times,"y0":case.y0}));
        for rtol in [1e-4_f64, 1e-5, 1e-6, 1e-7] {
            for rep in 0..2 {
                let mut arms = [ImexArm::RosImexArk43, ImexArm::SparseLuSymReuse];
                if rep == 1 {
                    arms.reverse();
                }
                for arm in arms {
                    let mut cache = None;
                    let t = Instant::now();
                    let o = execute_imex_arm(case, arm, rtol, 0.01 * rtol, &times, &mut cache);
                    let elapsed = t.elapsed().as_secs_f64();
                    eprintln!(
                        "H0 {} {} {} {} {} {:.6}s",
                        case.id,
                        arm.as_str(),
                        rtol,
                        rep,
                        o.status,
                        elapsed
                    );
                    rows.push(json!({"case_id":case.id,"arm":arm.as_str(),"rtol":rtol,"rep":rep,"elapsed_s":elapsed,"success":o.success,"status":o.status,"message":o.error_message,"y":o.y_out,"accepted":o.accepted_steps,"rejected":o.rejected_steps,"attempts":o.attempts,"depth":o.critical_depth,"work":o.work}));
                }
            }
        }
        if case.id == "IMEX-5" {
            for arm in [ImexArm::FrgCurrentWv2, ImexArm::P2Reuse] {
                let mut cache = None;
                let t = Instant::now();
                let o = execute_imex_arm(case, arm, 1e-4, 1e-6, &times, &mut cache);
                let elapsed = t.elapsed().as_secs_f64();
                eprintln!(
                    "H0 {} {} diagnostic {} {:.6}s",
                    case.id,
                    arm.as_str(),
                    o.status,
                    elapsed
                );
                rows.push(json!({"case_id":case.id,"arm":arm.as_str(),"rtol":1e-4,"rep":0,"elapsed_s":elapsed,"success":o.success,"status":o.status,"message":o.error_message,"y":o.y_out,"accepted":o.accepted_steps,"rejected":o.rejected_steps,"attempts":o.attempts,"depth":o.critical_depth,"work":o.work}));
            }
        }
    }
    json!({"schema":"rdi-h0-pilot-v1","timing_authority":"diagnostic_only","cases":cases,"rows":rows})
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut suite: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--suite" => {
                i += 1;
                suite = args.get(i).cloned();
            }
            "--out" => {
                i += 1;
                out_path = args.get(i).cloned();
            }
            other => panic!(
                "unknown flag `{other}`; expected --suite <track_a|track_g|imex_pde|order_ladders> [--out <path>]"
            ),
        }
        i += 1;
    }

    let val = match suite.as_deref() {
        Some("rdi_h0_pilot") => run_rdi_h0_pilot(),
        Some("track_a") => run_suite_track_a(),
        Some("track_g") => run_suite_track_g(),
        Some("imex_pde") => run_suite_imex_pde(),
        Some("order_ladders") => run_suite_order_ladders(),
        other => panic!("unsupported or missing --suite `{other:?}`"),
    };

    let serialized = serde_json::to_string_pretty(&val).expect("serialize JSON") + "\n";
    if let Some(p) = out_path {
        if let Some(parent) = Path::new(&p).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).expect("create output parent directory");
        }
        fs::write(&p, serialized).expect("write JSON file");
        eprintln!("[imex_frg_unified_suite] wrote {p}");
    } else {
        println!("{serialized}");
    }
}
