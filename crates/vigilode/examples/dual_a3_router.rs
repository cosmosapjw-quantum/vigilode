//! Track A3 explicit causal routing benchmark, parity, and audit runner
//! on the 18 non-holdout Track A training cases (`E2..SPH_32x64_V`) plus
//! deterministic transaction-fallback and permission-boundary audits.
//!
//! Does not alter any default solver (`Rodas5p::solve`, `VigilODE::solve`,
//! `VigilODE::solve_sparse`, `VigilODE::solve_method`, or `MethodRegistry`),
//! and contains ZERO `A_holdout` cases.

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::{CoreResult, SparseLuPath, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_preconditioned_with_probe,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use vigilode::WorkRecord;
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::A1Geometry;
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::routing_a3::{
    A3SelectedArm, CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace,
    CausalRoutedSolution,
};
use vigilode::spatial::{
    BoxTransform, DiffusionGrid, SeparableMode, SeparablePreconditioner, SeparableStages,
    SpatialRows,
};
use vigilode::{
    Atol, CallbackError, Direction, FailureReason, Jacobian, Options, Problem, Rodas5p, Solution,
    SolveError, Status, VigilODE,
};

// ---------------------------------------------------------------------------
// Allocation tracking (strictly gated OFF during timed bench blocks)
// ---------------------------------------------------------------------------

struct CountingAlloc;

static TRACK_ALLOC: AtomicBool = AtomicBool::new(false);
static ALLOC_REQUESTS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE_BYTES: AtomicU64 = AtomicU64::new(0);
static PEAK_BYTES: AtomicU64 = AtomicU64::new(0);
static CALLBACK_ALLOC_REQUESTS: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
fn note_alloc(bytes: usize) {
    if TRACK_ALLOC.load(Ordering::Relaxed) {
        ALLOC_REQUESTS.fetch_add(1, Ordering::Relaxed);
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

#[derive(Clone, Copy, Debug)]
struct AllocSnapshot {
    allocation_count: u64,
    requested_bytes: u64,
    peak_bytes: u64,
    callback_allocations: u64,
}

fn with_alloc_tracking<T>(enabled: bool, f: impl FnOnce() -> T) -> (T, Option<AllocSnapshot>) {
    if !enabled {
        TRACK_ALLOC.store(false, Ordering::SeqCst);
        let out = f();
        return (out, None);
    }
    ALLOC_REQUESTS.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    LIVE_BYTES.store(0, Ordering::SeqCst);
    PEAK_BYTES.store(0, Ordering::SeqCst);
    CALLBACK_ALLOC_REQUESTS.store(0, Ordering::SeqCst);
    TRACK_ALLOC.store(true, Ordering::SeqCst);
    let out = f();
    TRACK_ALLOC.store(false, Ordering::SeqCst);
    let snap = AllocSnapshot {
        allocation_count: ALLOC_REQUESTS.load(Ordering::SeqCst),
        requested_bytes: ALLOC_BYTES.load(Ordering::SeqCst),
        peak_bytes: PEAK_BYTES.load(Ordering::SeqCst),
        callback_allocations: CALLBACK_ALLOC_REQUESTS.load(Ordering::SeqCst),
    };
    (out, Some(snap))
}

#[inline(always)]
fn track_callback<T>(f: impl FnOnce() -> T) -> T {
    if !TRACK_ALLOC.load(Ordering::Relaxed) {
        return f();
    }
    let before = ALLOC_REQUESTS.load(Ordering::Relaxed);
    let out = f();
    let after = ALLOC_REQUESTS.load(Ordering::Relaxed);
    CALLBACK_ALLOC_REQUESTS.fetch_add(after.saturating_sub(before), Ordering::Relaxed);
    out
}

// ---------------------------------------------------------------------------
// Linux CPU clock and peak RSS (VmHWM)
// ---------------------------------------------------------------------------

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

fn peak_rss_kb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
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

// ---------------------------------------------------------------------------
// 18 Non-Holdout Training Cases (exact match to dual_a2_backend.rs)
// ---------------------------------------------------------------------------

const DECAY: f64 = 0.5;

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
            let mut total = DECAY;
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

    fn preconditioner(&self) -> SeparablePreconditioner {
        let rate = -DECAY - self.potential_mean();
        if self.periodic {
            assert_eq!(self.shape.len(), 2);
            DiffusionGrid::periodic_box::<2>(
                [self.shape[0], self.shape[1]],
                [1.0, 1.0],
                [self.diff, self.diff],
            )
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
            out[i] += -DECAY * u[i] + self.q[i] * u[i] * (1.0 - u[i]);
        }
    }

    fn jvp(&self, u: &[f64], v: &[f64], out: &mut [f64]) {
        self.diffusion_only(v, out);
        for i in 0..self.n {
            out[i] += (-DECAY + self.q[i] * (1.0 - 2.0 * u[i])) * v[i];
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
        let rate = -DECAY - self.potential_mean();
        DiffusionGrid::sphere(self.nt, self.np, 1.0, self.diff)
            .unwrap()
            .separable_stages(rate)
            .unwrap()
            .as_preconditioner()
    }
}

#[derive(Clone)]
enum TrainingCase {
    Box(BoxModel),
    Sphere(SphereModel),
}

impl TrainingCase {
    fn from_id(id: &str) -> Self {
        match id {
            "E2" => Self::Box(BoxModel::new(id, vec![28, 36], 1.0, 0.03, 0.2, 0.0, false)),
            "E3" => Self::Box(BoxModel::new(
                id,
                vec![10, 12, 14],
                1.0,
                0.03,
                0.2,
                0.0,
                false,
            )),
            "W2" => Self::Box(BoxModel::new(id, vec![28, 36], 1.05, 0.03, 0.2, 1.0, false)),
            "W3" => Self::Box(BoxModel::new(
                id,
                vec![10, 12, 14],
                1.05,
                0.03,
                0.2,
                1.0,
                false,
            )),
            "N2" => Self::Box(BoxModel::new(id, vec![28, 36], 1.0, 0.03, 0.2, 1.0, false)),
            "N3" => Self::Box(BoxModel::new(
                id,
                vec![10, 12, 14],
                1.0,
                0.03,
                0.2,
                1.0,
                false,
            )),
            "X2" => Self::Box(BoxModel::new(id, vec![28, 36], 1.5, 0.03, 0.2, 1.0, false)),
            "R3" => Self::Box(BoxModel::new(
                id,
                vec![10, 12, 14],
                1.0,
                0.015,
                0.1,
                32.0,
                false,
            )),
            "S03_A2" => Self::Box(BoxModel::new(id, vec![28, 36], 1.5, 0.03, 0.2, 1.0, false)),
            "S03_A4" => Self::Box(BoxModel::new(id, vec![28, 36], 2.0, 0.03, 0.2, 1.0, false)),
            "S03_C1" => Self::Box(BoxModel::new(id, vec![28, 36], 1.0, 0.03, 0.1, 64.0, false)),
            "S03_D1" => Self::Box(BoxModel::new(
                id,
                vec![48, 8, 4],
                2.0,
                0.06,
                0.1,
                1.0,
                false,
            )),
            "PER_E2" => Self::Box(BoxModel::new(id, vec![24, 32], 1.0, 0.03, 0.2, 0.0, true)),
            "PER_W2" => Self::Box(BoxModel::new(id, vec![24, 32], 2.0, 0.03, 0.2, 2.0, true)),
            "SPH_16x32_E" => Self::Sphere(SphereModel::new(id, 16, 32, 1.0, 0.03, 0.2, 0.0)),
            "SPH_16x32_V" => Self::Sphere(SphereModel::new(id, 16, 32, 2.0, 0.03, 0.2, 1.0)),
            "SPH_32x64_E" => Self::Sphere(SphereModel::new(id, 32, 64, 1.0, 0.03, 0.2, 0.0)),
            "SPH_32x64_V" => Self::Sphere(SphereModel::new(id, 32, 64, 2.0, 0.03, 0.2, 1.0)),
            other => panic!("unsupported Track A non-holdout case id: {other}"),
        }
    }

    fn id(&self) -> &str {
        match self {
            Self::Box(b) => &b.id,
            Self::Sphere(s) => &s.id,
        }
    }

    fn geometry_label(&self) -> &'static str {
        match self {
            Self::Box(b) if b.periodic => "cartesian_periodic",
            Self::Box(_) => "cartesian_dirichlet",
            Self::Sphere(_) => "sphere",
        }
    }

    fn shape(&self) -> Vec<usize> {
        match self {
            Self::Box(b) => b.shape.clone(),
            Self::Sphere(s) => vec![s.nt, s.np],
        }
    }

    fn n(&self) -> usize {
        match self {
            Self::Box(b) => b.n,
            Self::Sphere(s) => s.n,
        }
    }

    fn duration(&self) -> f64 {
        match self {
            Self::Box(b) => b.duration,
            Self::Sphere(s) => s.duration,
        }
    }

    fn k(&self) -> f64 {
        match self {
            Self::Box(b) => b.k,
            Self::Sphere(s) => s.k,
        }
    }

    fn q_scale(&self) -> f64 {
        match self {
            Self::Box(b) => b.q_scale,
            Self::Sphere(s) => s.q_scale,
        }
    }

    fn y0(&self) -> &[f64] {
        match self {
            Self::Box(b) => &b.y0,
            Self::Sphere(s) => &s.y0,
        }
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) {
        match self {
            Self::Box(b) => b.rhs(y, out),
            Self::Sphere(s) => s.rhs(y, out),
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        match self {
            Self::Box(b) => b.jvp(y, v, out),
            Self::Sphere(s) => s.jvp(y, v, out),
        }
    }

    fn pattern(&self) -> SparsityPattern {
        match self {
            Self::Box(b) => b.pattern(),
            Self::Sphere(s) => s.pattern(),
        }
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        match self {
            Self::Box(b) => b.preconditioner(),
            Self::Sphere(s) => s.preconditioner(),
        }
    }

    fn separable_stages(&self, transform: BoxTransform) -> Result<SeparableStages, SolveError> {
        let rate = match self {
            Self::Box(b) => -DECAY - b.potential_mean(),
            Self::Sphere(s) => -DECAY - s.potential_mean(),
        };
        let grid = match self {
            Self::Box(b) if b.periodic => DiffusionGrid::periodic_box::<2>(
                [b.shape[0], b.shape[1]],
                [1.0, 1.0],
                [b.diff, b.diff],
            )?,
            Self::Box(_) => {
                return Err(SolveError::Unsupported(
                    vigilode::Unsupported::SeparableStagesRequireMatrixFreeRoute,
                ));
            }
            Self::Sphere(s) => DiffusionGrid::sphere(s.nt, s.np, 1.0, s.diff)?,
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
                let rate = -DECAY - s.potential_mean();
                Ok((grid, rate))
            }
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
        }
    }
}

// ---------------------------------------------------------------------------
// Arm Parsing & Execution
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RouterCliArm {
    Rc2Banded,
    FixedSimpleRule,
    SparseLuColdFlop,
    SparseLuSymReuse,
    P2,
    PcReuse,
    S04Dc1,
    SeparableVerifiedPaired,
    LongitudePcReuse,
    A3Cand1StaticTx,
    A3Cand2Stage0ProbeTx,
    A3Cand1StaticTxCold,
    A3Cand2Stage0ProbeTxCold,
}

impl RouterCliArm {
    fn from_str(s: &str) -> Self {
        match s {
            "rc2_banded" => Self::Rc2Banded,
            "fixed_simple_rule" => Self::FixedSimpleRule,
            "sparse_lu_cold_flop" => Self::SparseLuColdFlop,
            "sparse_lu_sym_reuse" => Self::SparseLuSymReuse,
            "p2" => Self::P2,
            "pc_reuse" => Self::PcReuse,
            "s04_dc1" => Self::S04Dc1,
            "separable_verified_paired" => Self::SeparableVerifiedPaired,
            "longitude_pc_reuse" => Self::LongitudePcReuse,
            "a3_cand1_static_tx" => Self::A3Cand1StaticTx,
            "a3_cand2_stage0probe_tx" | "a3_cand2_stage0_probe_tx" => Self::A3Cand2Stage0ProbeTx,
            "a3_cand1_static_tx_cold" => Self::A3Cand1StaticTxCold,
            "a3_cand2_stage0probe_tx_cold" | "a3_cand2_stage0_probe_tx_cold" => {
                Self::A3Cand2Stage0ProbeTxCold
            }
            other => panic!("unknown dual_a3_router arm `{other}`"),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Rc2Banded => "rc2_banded",
            Self::FixedSimpleRule => "fixed_simple_rule",
            Self::SparseLuColdFlop => "sparse_lu_cold_flop",
            Self::SparseLuSymReuse => "sparse_lu_sym_reuse",
            Self::P2 => "p2",
            Self::PcReuse => "pc_reuse",
            Self::S04Dc1 => "s04_dc1",
            Self::SeparableVerifiedPaired => "separable_verified_paired",
            Self::LongitudePcReuse => "longitude_pc_reuse",
            Self::A3Cand1StaticTx => "a3_cand1_static_tx",
            Self::A3Cand2Stage0ProbeTx => "a3_cand2_stage0probe_tx",
            Self::A3Cand1StaticTxCold => "a3_cand1_static_tx_cold",
            Self::A3Cand2Stage0ProbeTxCold => "a3_cand2_stage0probe_tx_cold",
        }
    }

    fn is_cold_only(self) -> bool {
        matches!(
            self,
            Self::A3Cand1StaticTxCold | Self::A3Cand2Stage0ProbeTxCold
        )
    }
}

struct CaseBundle {
    case: Arc<TrainingCase>,
    pattern: SparsityPattern,
    pc: SeparablePreconditioner,
    stages: Option<SeparableStages>,
    longitude_grid: Option<(DiffusionGrid, f64)>,
}

impl CaseBundle {
    fn new(case_id: &str) -> Self {
        let case = Arc::new(TrainingCase::from_id(case_id));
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

fn build_problem(
    case: &Arc<TrainingCase>,
    with_pattern: bool,
    pat: Option<&SparsityPattern>,
    rhs_calls: &Arc<AtomicU64>,
    jvp_calls: &Arc<AtomicU64>,
) -> Problem {
    let n = case.n();
    let c_r = Arc::clone(case);
    let c_j = Arc::clone(case);
    let rc = Arc::clone(rhs_calls);
    let jc = Arc::clone(jvp_calls);
    let base = Problem::new(n, move |_, y, out| {
        track_callback(|| {
            c_r.rhs(y, out);
            rc.fetch_add(1, Ordering::Relaxed);
            Ok::<(), CallbackError>(())
        })
    })
    .autonomous();
    let jvp_fn = move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
        track_callback(|| {
            c_j.jvp(y, v, out);
            jc.fetch_add(1, Ordering::Relaxed);
            Ok::<(), CallbackError>(())
        })
    };
    if with_pattern {
        let p = pat.cloned().unwrap_or_else(|| case.pattern());
        base.jacobian(Jacobian::sparse_jvp(p, jvp_fn))
    } else {
        base.jacobian(Jacobian::jvp(jvp_fn))
    }
}

fn build_ode_problem(
    case: &Arc<TrainingCase>,
    rhs_calls: &Arc<AtomicU64>,
    jvp_calls: &Arc<AtomicU64>,
) -> OdeProblem {
    let n = case.n();
    let c_r = Arc::clone(case);
    let c_j = Arc::clone(case);
    let rc = Arc::clone(rhs_calls);
    let jc = Arc::clone(jvp_calls);
    OdeProblem::new(
        "dual-a3-mf",
        n,
        Arc::new(
            move |_: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                track_callback(|| {
                    c_r.rhs(y, out);
                    rc.fetch_add(1, Ordering::Relaxed);
                    Ok(())
                })
            },
        ),
        None,
        None,
        Some(Arc::new(
            move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                track_callback(|| {
                    c_j.jvp(y, v, out);
                    jc.fetch_add(1, Ordering::Relaxed);
                    Ok(())
                })
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("valid OdeProblem")
}

fn work_json(
    c: &WorkRecord,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    fallback_attempts: usize,
    fallback_triggered: bool,
    alloc: Option<AllocSnapshot>,
) -> Value {
    let avg_depth = if c.linear_solves > 0 {
        c.linear_iterations as f64 / c.linear_solves as f64
    } else {
        0.0
    };
    let fallback_fraction = if fallback_triggered && attempts > 0 {
        fallback_attempts as f64 / attempts as f64
    } else {
        0.0
    };
    json!({
        "rhs_calls": c.rhs_calls,
        "jvp_calls": c.jvp_calls,
        "jacobian_builds": c.jacobian_builds,
        "linear_solves": c.linear_solves,
        "linear_iterations": c.linear_iterations,
        "linear_matvecs": c.linear_matvecs,
        "preconditioner_apps": c.preconditioner_apps,
        "direct_factorizations": c.direct_factorizations,
        "direct_solve_calls": c.direct_solve_calls,
        "ft_calls": c.ft_calls,
        "accepted_steps": accepted_steps,
        "rejected_steps": rejected_steps,
        "attempts": attempts,
        "allocation_count": alloc.map(|a| json!(a.allocation_count)).unwrap_or(Value::Null),
        "requested_bytes": alloc.map(|a| json!(a.requested_bytes)).unwrap_or(Value::Null),
        "peak_bytes": alloc.map(|a| json!(a.peak_bytes)).unwrap_or(Value::Null),
        "callback_allocations": alloc.map(|a| json!(a.callback_allocations)).unwrap_or(Value::Null),
        "depth_median": avg_depth,
        "depth_p95": avg_depth,
        "fallback_fraction": fallback_fraction,
    })
}

fn work_counters_to_record(c: &WorkCounters) -> WorkRecord {
    WorkRecord::from(c)
}

#[derive(Clone)]
struct SingleExecutionOut {
    status: String,
    success: bool,
    y: Option<Vec<f64>>,
    work: WorkRecord,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    fallback_attempts: usize,
    decision: Value,
    fallback_triggered: bool,
    typed_failure: Option<Value>,
}

fn format_routed_out(routed: CausalRoutedSolution, duration: f64) -> SingleExecutionOut {
    let sol = &routed.solution;
    let end_t = sol.t.last().copied();
    let ok = sol.is_success()
        && end_t == Some(duration)
        && sol
            .final_state()
            .is_some_and(|y| y.iter().all(|v| v.is_finite()));
    let fallback_attempts = if routed.fallback_triggered {
        routed.attempt_ledger.get(1).map_or(0, |rec| rec.attempts)
    } else {
        0
    };
    SingleExecutionOut {
        status: if ok {
            "success".into()
        } else {
            "numerical_failure".into()
        },
        success: ok,
        y: sol.final_state().map(|s| s.to_vec()),
        work: routed.total_charged_work,
        accepted_steps: sol.stats.accepted_steps,
        rejected_steps: sol.stats.rejected_steps,
        attempts: sol.stats.attempts,
        fallback_attempts,
        decision: serde_json::to_value(&routed.decision).unwrap(),
        fallback_triggered: routed.fallback_triggered,
        typed_failure: None,
    }
}

fn format_solution_out(sol: Solution, duration: f64, arm: &str) -> SingleExecutionOut {
    let end_t = sol.t.last().copied();
    let ok = sol.is_success()
        && end_t == Some(duration)
        && sol
            .final_state()
            .is_some_and(|y| y.iter().all(|v| v.is_finite()));
    SingleExecutionOut {
        status: if ok {
            "success".into()
        } else {
            "numerical_failure".into()
        },
        success: ok,
        y: sol.final_state().map(|s| s.to_vec()),
        work: sol.stats.counters,
        accepted_steps: sol.stats.accepted_steps,
        rejected_steps: sol.stats.rejected_steps,
        attempts: sol.stats.attempts,
        fallback_attempts: 0,
        decision: json!({
            "arm": arm,
            "abstained": false,
            "reason": format!("direct execution of {arm}"),
            "permission": Value::Null,
            "feature_cost": Value::Null,
        }),
        fallback_triggered: false,
        typed_failure: None,
    }
}

fn format_err_out(e: SolveError, arm: &str) -> SingleExecutionOut {
    SingleExecutionOut {
        status: "typed_failure".into(),
        success: false,
        y: None,
        work: WorkRecord::default(),
        accepted_steps: 0,
        rejected_steps: 0,
        attempts: 0,
        fallback_attempts: 0,
        decision: json!({
            "arm": arm,
            "abstained": false,
            "reason": e.to_string(),
            "permission": Value::Null,
            "feature_cost": Value::Null,
        }),
        fallback_triggered: false,
        typed_failure: Some(json!({
            "kind": match &e {
                SolveError::Unsupported(_) => "unsupported",
                SolveError::InvalidInput(_) => "invalid_input",
                SolveError::StructureRefused(_) => "structure_refused",
                SolveError::Driver(_) => "driver",
                _ => "other",
            },
            "message": e.to_string(),
        })),
    }
}

fn execute_once(
    bundle: &CaseBundle,
    arm: RouterCliArm,
    rtol: f64,
    atol: f64,
    cold: bool,
    sparse_cache: &mut Option<PreparedSparseCache>,
    a3_ws: &mut CausalRouteWorkspace,
) -> SingleExecutionOut {
    let duration = bundle.case.duration();
    let span = (0.0, duration);
    let y0 = bundle.case.y0();
    let h0 = 1.0e-6;
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0,
        max_steps: 10_000,
        ..Options::default()
    };
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));

    match arm {
        RouterCliArm::Rc2Banded => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            match Rodas5p::solve(&p, span, y0, &opts) {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str()),
                Err(e) => format_err_out(e, arm.as_str()),
            }
        }
        RouterCliArm::SparseLuColdFlop => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            match VigilODE::solve_sparse(&p, span, y0, &opts, SparseLuPath::FlopThreshold) {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str()),
                Err(e) => format_err_out(e, arm.as_str()),
            }
        }
        RouterCliArm::SparseLuSymReuse => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            if cold || sparse_cache.is_none() {
                match PreparedSparseCache::new(&bundle.pattern, SparseLuPath::FlopThreshold) {
                    Ok(c) => *sparse_cache = Some(c),
                    Err(e) => return format_err_out(e, arm.as_str()),
                }
            }
            match sparse_cache
                .as_mut()
                .expect("populated")
                .solve(&p, span, y0, &opts)
            {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str()),
                Err(e) => format_err_out(e, arm.as_str()),
            }
        }
        RouterCliArm::P2 => {
            let p = build_problem(&bundle.case, false, None, &rhs_calls, &jvp_calls);
            match VigilODE::solve_matrix_free(
                &p,
                span,
                y0,
                &opts,
                MfStageSolvePolicy::ColumnTestedDoubling,
            ) {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str()),
                Err(e) => format_err_out(e, arm.as_str()),
            }
        }
        RouterCliArm::SeparableVerifiedPaired => {
            let p = build_problem(&bundle.case, false, None, &rhs_calls, &jvp_calls);
            match bundle.stages.as_ref() {
                Some(stages) => match VigilODE::solve_separable(&p, span, y0, &opts, stages) {
                    Ok(sol) => format_solution_out(sol, duration, arm.as_str()),
                    Err(e) => format_err_out(e, arm.as_str()),
                },
                None => format_err_out(
                    SolveError::Unsupported(
                        vigilode::Unsupported::SeparableStagesRequireMatrixFreeRoute,
                    ),
                    arm.as_str(),
                ),
            }
        }
        RouterCliArm::PcReuse | RouterCliArm::S04Dc1 | RouterCliArm::LongitudePcReuse => {
            let pc_res: Result<Box<dyn rodas5p_integrators::StagePreconditioner>, SolveError> =
                if arm == RouterCliArm::LongitudePcReuse {
                    match &bundle.longitude_grid {
                        Some((grid, _)) => grid.longitude_stage_preconditioner(SpatialRows::Serial),
                        None => Err(SolveError::InvalidInput(
                            "longitude lines require a spherical diffusion grid".into(),
                        )),
                    }
                } else {
                    Ok(bundle.pc.operator())
                };
            let pc = match pc_res {
                Ok(p) => p,
                Err(e) => return format_err_out(e, arm.as_str()),
            };
            let ode = build_ode_problem(&bundle.case, &rhs_calls, &jvp_calls);
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                initial_step: h0,
                max_attempts: 10_000,
                ..AdaptiveStepConfig::default()
            };
            let schedule = OutputSchedule::new(vec![0.0, duration]).unwrap();
            let dc = if arm == RouterCliArm::S04Dc1 { 1 } else { 0 };
            match integrate_rodas5p_mf_fast_observed_preconditioned_with_probe(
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
                dc,
                ResidualAccounting::ReuseConfirmed,
                None,
            ) {
                Ok(r) => {
                    let s = r.inner.result;
                    let end_t = s.observed.t.last().copied();
                    let ok = s.observed.success
                        && end_t == Some(duration)
                        && s.observed
                            .y
                            .last()
                            .is_some_and(|y| y.iter().all(|v| v.is_finite()));
                    SingleExecutionOut {
                        status: if ok {
                            "success".into()
                        } else {
                            "numerical_failure".into()
                        },
                        success: ok,
                        y: s.observed.y.last().cloned(),
                        work: work_counters_to_record(&s.observed.counters),
                        accepted_steps: s.accepted_steps,
                        rejected_steps: s.rejected_steps,
                        attempts: s.attempts,
                        fallback_attempts: 0,
                        decision: json!({
                            "arm": arm.as_str(),
                            "abstained": false,
                            "reason": format!("direct execution of {}", arm.as_str()),
                            "permission": Value::Null,
                            "feature_cost": Value::Null,
                        }),
                        fallback_triggered: false,
                        typed_failure: None,
                    }
                }
                Err(e) => format_err_out(SolveError::Driver(e.to_string()), arm.as_str()),
            }
        }
        RouterCliArm::FixedSimpleRule => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            let desc = bundle.descriptor();
            match VigilODE::solve_routed_causal(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::FixedSimpleRule,
                &desc,
            ) {
                Ok(routed) => format_routed_out(routed, duration),
                Err(e) => format_err_out(e, arm.as_str()),
            }
        }
        RouterCliArm::A3Cand1StaticTx | RouterCliArm::A3Cand1StaticTxCold => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            let desc = bundle.descriptor();
            if cold || arm.is_cold_only() {
                a3_ws.clear();
            }
            match VigilODE::solve_routed_causal_with_workspace(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::Cand1StaticTx,
                &desc,
                a3_ws,
            ) {
                Ok(routed) => format_routed_out(routed, duration),
                Err(e) => format_err_out(e, arm.as_str()),
            }
        }
        RouterCliArm::A3Cand2Stage0ProbeTx | RouterCliArm::A3Cand2Stage0ProbeTxCold => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            let desc = bundle.descriptor();
            if cold || arm.is_cold_only() {
                a3_ws.clear();
            }
            match VigilODE::solve_routed_causal_with_workspace(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::Cand2Stage0ProbeTx,
                &desc,
                a3_ws,
            ) {
                Ok(routed) => format_routed_out(routed, duration),
                Err(e) => format_err_out(e, arm.as_str()),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Subcommands
// ---------------------------------------------------------------------------

fn cmd_source(case_id: &str) -> Value {
    let case = TrainingCase::from_id(case_id);
    let pat = case.pattern();
    let n = case.n();
    let y0 = case.y0();
    let states = [y0.to_vec(), y0.iter().map(|x| 0.8 * x).collect()];
    let v: Vec<f64> = (0..n).map(|i| ((i % 17) as f64 - 8.0) / 16.0).collect();
    let dirs = [vec![1.0; n], v];
    let mut probes = Vec::new();
    for y in &states {
        let mut rhs = vec![0.0; n];
        case.rhs(y, &mut rhs);
        let mut jvps = Vec::new();
        for d in &dirs {
            let mut out = vec![0.0; n];
            case.jvp(y, d, &mut out);
            jvps.push(out);
        }
        probes.push(json!({"y": y, "rhs": rhs, "jvps": jvps}));
    }
    json!({
        "case_id": case.id(),
        "geometry": case.geometry_label(),
        "shape": case.shape(),
        "n": n,
        "nnz": pat.nnz(),
        "y0": y0,
        "directions": dirs,
        "probes": probes,
    })
}

fn cmd_run(args: &[String]) -> Value {
    let mut case_id: Option<String> = None;
    let mut arm_str: Option<String> = None;
    let mut rtol: f64 = 1.0e-6;
    let mut atol_opt: Option<f64> = None;
    let mut alloc_flag = false;

    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--case" => {
                idx += 1;
                case_id = Some(args[idx].clone());
            }
            "--arm" => {
                idx += 1;
                arm_str = Some(args[idx].clone());
            }
            "--rtol" => {
                idx += 1;
                rtol = args[idx].parse().expect("valid rtol");
            }
            "--atol" => {
                idx += 1;
                atol_opt = Some(args[idx].parse().expect("valid atol"));
            }
            "--alloc" | "--alloc-audit" => alloc_flag = true,
            other => panic!("unknown run flag: {other}"),
        }
        idx += 1;
    }

    let bundle = CaseBundle::new(case_id.as_deref().expect("--case required"));
    let arm = RouterCliArm::from_str(arm_str.as_deref().expect("--arm required"));
    let atol = atol_opt.unwrap_or(1.0e-3 * rtol);
    let cold = arm.is_cold_only();
    let mut sparse_cache: Option<PreparedSparseCache> = None;
    let mut a3_ws = CausalRouteWorkspace::new();

    let w0 = Instant::now();
    let c0 = process_cpu_ns();
    let (out, alloc_snap) = with_alloc_tracking(alloc_flag, || {
        execute_once(
            &bundle,
            arm,
            rtol,
            atol,
            cold,
            &mut sparse_cache,
            &mut a3_ws,
        )
    });
    let wall_ms = w0.elapsed().as_nanos() as f64 * 1.0e-6;
    let cpu_ms = process_cpu_ns().saturating_sub(c0) as f64 * 1.0e-6;

    json!({
        "schema": "vigilode-dual-a3-run-v1",
        "timing_authority": "diagnostic_only",
        "case": bundle.case.id(),
        "geometry": bundle.case.geometry_label(),
        "n": bundle.case.n(),
        "arm": arm.as_str(),
        "rtol": rtol,
        "atol": atol,
        "status": out.status,
        "success": out.success,
        "y": out.y,
        "work": work_json(
            &out.work,
            out.accepted_steps,
            out.rejected_steps,
            out.attempts,
            out.fallback_attempts,
            out.fallback_triggered,
            alloc_snap,
        ),
        "decision": out.decision,
        "fallback_triggered": out.fallback_triggered,
        "typed_failure": out.typed_failure,
        "wall_ms": wall_ms,
        "cpu_ms": cpu_ms,
        "peak_rss_kb": peak_rss_kb(),
    })
}

fn cmd_bench(args: &[String]) -> Value {
    let mut case_id: Option<String> = None;
    let mut arms_csv: Option<String> = None;
    let mut rtols_csv: Option<String> = None;
    let mut atols_csv: Option<String> = None;
    let mut warmups: usize = 1;
    let mut blocks: usize = 5;
    let mut cold = false;

    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--case" => {
                idx += 1;
                case_id = Some(args[idx].clone());
            }
            "--arms" => {
                idx += 1;
                arms_csv = Some(args[idx].clone());
            }
            "--rtols" => {
                idx += 1;
                rtols_csv = Some(args[idx].clone());
            }
            "--atols" => {
                idx += 1;
                atols_csv = Some(args[idx].clone());
            }
            "--warmups" => {
                idx += 1;
                warmups = args[idx].parse().expect("valid warmups");
            }
            "--blocks" => {
                idx += 1;
                blocks = args[idx].parse().expect("valid blocks");
            }
            "--cold" => cold = true,
            other => panic!("unknown bench flag: {other}"),
        }
        idx += 1;
    }

    let bundle = CaseBundle::new(case_id.as_deref().expect("--case required"));
    let arms: Vec<RouterCliArm> = arms_csv
        .as_deref()
        .expect("--arms required")
        .split(',')
        .map(RouterCliArm::from_str)
        .collect();
    let k = arms.len();
    assert!(k > 0, "--arms must be non-empty");
    let rtols: Vec<f64> = match rtols_csv {
        Some(ref s) => s
            .split(',')
            .map(|x| x.parse().expect("valid rtol"))
            .collect(),
        None => vec![1.0e-6; k],
    };
    let atols: Vec<f64> = match atols_csv {
        Some(ref s) => s
            .split(',')
            .map(|x| x.parse().expect("valid atol"))
            .collect(),
        None => rtols.iter().map(|r| 1.0e-3 * r).collect(),
    };
    assert_eq!(rtols.len(), k, "--rtols count must match --arms");
    assert_eq!(atols.len(), k, "--atols count must match --arms");

    let mut sparse_caches: Vec<Option<PreparedSparseCache>> = (0..k)
        .map(|i| {
            if !cold && arms[i] == RouterCliArm::SparseLuSymReuse {
                Some(
                    PreparedSparseCache::new(&bundle.pattern, SparseLuPath::FlopThreshold)
                        .expect("valid sparse cache"),
                )
            } else {
                None
            }
        })
        .collect();
    let mut a3_workspaces: Vec<CausalRouteWorkspace> =
        (0..k).map(|_| CausalRouteWorkspace::new()).collect();

    // Warmup all arms with CountingAlloc strictly OFF.
    TRACK_ALLOC.store(false, Ordering::SeqCst);
    for _ in 0..warmups {
        for idx in 0..k {
            let is_cold = cold || arms[idx].is_cold_only();
            let _ = execute_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                is_cold,
                &mut sparse_caches[idx],
                &mut a3_workspaces[idx],
            );
        }
    }

    let mut wall_ns_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut cpu_ns_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut last_outs: Vec<Option<SingleExecutionOut>> = vec![None; k];
    let mut block_orders: Vec<Vec<String>> = Vec::with_capacity(blocks);

    // Timed blocks in rotated interleaved order (CountingAlloc strictly OFF!).
    for b in 0..blocks.max(1) {
        let mut order = Vec::with_capacity(k);
        for offset in 0..k {
            let idx = (b + offset) % k;
            let is_cold = cold || arms[idx].is_cold_only();
            order.push(arms[idx].as_str().to_string());
            let w0 = Instant::now();
            let c0 = process_cpu_ns();
            let out = execute_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                is_cold,
                &mut sparse_caches[idx],
                &mut a3_workspaces[idx],
            );
            let wall_ns = w0.elapsed().as_nanos() as u64;
            let cpu_ns = process_cpu_ns().saturating_sub(c0);
            assert!(
                out.success,
                "interleaved bench failed for {} on {}: status={}, typed_failure={:?}",
                arms[idx].as_str(),
                bundle.case.id(),
                out.status,
                out.typed_failure
            );
            wall_ns_samples[idx].push(wall_ns);
            cpu_ns_samples[idx].push(cpu_ns);
            last_outs[idx] = Some(out);
        }
        block_orders.push(order);
    }

    // Separate post-timing allocation audit pass (does not contaminate wall/cpu timing).
    let mut arms_map = serde_json::Map::new();
    for idx in 0..k {
        let is_cold = cold || arms[idx].is_cold_only();
        let (_alloc_out, alloc_snap) = with_alloc_tracking(true, || {
            execute_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                is_cold,
                &mut sparse_caches[idx],
                &mut a3_workspaces[idx],
            )
        });
        let last = last_outs[idx].take().expect("block ran");
        let wall_ms_vec: Vec<f64> = wall_ns_samples[idx]
            .iter()
            .map(|&x| x as f64 * 1e-6)
            .collect();
        let cpu_ms_vec: Vec<f64> = cpu_ns_samples[idx]
            .iter()
            .map(|&x| x as f64 * 1e-6)
            .collect();
        arms_map.insert(
            arms[idx].as_str().to_string(),
            json!({
                "arm": arms[idx].as_str(),
                "rtol": rtols[idx],
                "atol": atols[idx],
                "status": last.status,
                "success": last.success,
                "wall_ms_samples": wall_ms_vec,
                "cpu_ms_samples": cpu_ms_vec,
                "median_wall_ms": median_ms(&wall_ns_samples[idx]),
                "median_cpu_ms": median_ms(&cpu_ns_samples[idx]),
                "y": last.y,
                "work": work_json(
                    &last.work,
                    last.accepted_steps,
                    last.rejected_steps,
                    last.attempts,
                    last.fallback_attempts,
                    last.fallback_triggered,
                    alloc_snap,
                ),
                "decision": last.decision,
                "fallback_triggered": last.fallback_triggered,
            }),
        );
    }

    json!({
        "schema": "vigilode-dual-a3-bench-v1",
        "timing_authority": "diagnostic_only",
        "case": bundle.case.id(),
        "geometry": bundle.case.geometry_label(),
        "n": bundle.case.n(),
        "cold": cold,
        "warmups": warmups,
        "blocks": blocks,
        "block_orders": block_orders,
        "arms": arms_map,
        "peak_rss_kb": peak_rss_kb(),
    })
}

fn cmd_audit() -> Value {
    // 1. Mid-trajectory reaction activation on periodic box
    let per_tx = {
        let (nx, ny) = (12, 16);
        let n = nx * ny;
        let diff = 0.03;
        let t_switch = 0.05;
        let t_end = 0.2;
        let grid = DiffusionGrid::periodic_box([nx, ny], [1.0, 1.0], [diff, diff]).unwrap();
        let stages = grid
            .separable_stages(-DECAY)
            .unwrap()
            .with_mode(SeparableMode::Verified {
                max_corrections: 0,
                tolerance: 1.0e-12,
            })
            .unwrap();
        let pat = grid.sparsity_pattern().unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| {
                0.2 + 0.15
                    * (TAU * (i % nx) as f64 / nx as f64).cos()
                    * (TAU * (i / nx) as f64 / ny as f64).sin()
            })
            .collect();
        let q_het: Vec<f64> = (0..n)
            .map(|i| {
                if (i % nx) < nx / 2 {
                    12_000.0
                } else {
                    24_000.0
                }
            })
            .collect();
        let rhs_calls = Arc::new(AtomicU64::new(0));
        let jvp_calls = Arc::new(AtomicU64::new(0));
        let rc = Arc::clone(&rhs_calls);
        let jc = Arc::clone(&jvp_calls);
        let g_r = grid.clone();
        let g_j = grid;
        let q_r = q_het.clone();
        let q_j = q_het;
        let problem = Problem::new(n, move |t, y, out| {
            rc.fetch_add(1, Ordering::Relaxed);
            g_r.apply(y, out, SpatialRows::Serial)?;
            let r = if t >= t_switch { 1.0 } else { 0.0 };
            for i in 0..n {
                out[i] -= DECAY * y[i];
                if r > 0.0 {
                    let d = y[i] - 0.25;
                    out[i] -= r * q_r[i] * (d + d.tanh());
                }
            }
            Ok(())
        })
        .jacobian(Jacobian::sparse_jvp(pat, move |t, y, v, out| {
            jc.fetch_add(1, Ordering::Relaxed);
            g_j.apply(v, out, SpatialRows::Serial)?;
            let r = if t >= t_switch { 1.0 } else { 0.0 };
            for i in 0..n {
                out[i] -= DECAY * v[i];
                if r > 0.0 {
                    let ch = (y[i] - 0.25).cosh();
                    out[i] -= r * q_j[i] * (1.0 + 1.0 / (ch * ch)) * v[i];
                }
            }
            Ok(())
        }))
        .time_derivative(|_, _, out| {
            out.fill(0.0);
            Ok(())
        });
        let opts = Options {
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-9),
            h0: 1.0e-4,
            max_steps: 5_000,
            ..Options::default()
        };
        let desc = CausalRouteDescriptor::new()
            .with_separable_stages(&stages)
            .with_declared_contrast(1.0)
            .with_declared_q_scale(0.0)
            .with_geometry_hint(A1Geometry::CartesianPeriodic {
                shape: vec![nx, ny],
            });
        let out = VigilODE::solve_routed_causal(
            &problem,
            (0.0, t_end),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &desc,
        )
        .unwrap();
        let routed_rhs_calls = rhs_calls.load(Ordering::SeqCst);
        let routed_jvp_calls = jvp_calls.load(Ordering::SeqCst);
        let ref_pre = VigilODE::solve_sparse(
            &problem,
            (0.0, t_switch),
            &y0,
            &opts,
            SparseLuPath::FlopThreshold,
        )
        .unwrap();
        let ref_sol = VigilODE::solve_sparse(
            &problem,
            (t_switch, t_end),
            ref_pre.final_state().unwrap(),
            &opts,
            SparseLuPath::FlopThreshold,
        )
        .unwrap();
        let rel_l2 = (out
            .solution
            .final_state()
            .unwrap()
            .iter()
            .zip(ref_sol.final_state().unwrap())
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            / ref_sol
                .final_state()
                .unwrap()
                .iter()
                .map(|b| b * b)
                .sum::<f64>()
                .max(1.0e-30))
        .sqrt();
        json!({
            "name": "periodic_mid_trajectory_reaction_tx",
            "success": out.solution.is_success(),
            "fallback_triggered": out.fallback_triggered,
            "primary_arm": out.decision.arm.as_str(),
            "fallback_arm": out.decision.fallback_arm.map(|a| a.as_str()),
            "t_acc": out.attempt_ledger[0].span.1,
            "accepted_steps_primary": out.attempt_ledger[0].accepted_steps,
            "attempts_total": out.solution.stats.attempts,
            "rhs_callback_conserved": routed_rhs_calls == out.total_charged_work.rhs_calls,
            "jvp_callback_conserved": routed_jvp_calls == out.total_charged_work.jvp_calls,
            "rel_l2_vs_sparse_ref": rel_l2,
        })
    };

    // 2. Mid-trajectory reaction activation on sphere grid
    let sph_tx = {
        let (nt, np) = (12, 24);
        let n = nt * np;
        let diff = 0.03;
        let t_switch = 0.05;
        let t_end = 0.2;
        let grid = DiffusionGrid::sphere(nt, np, 1.0, diff).unwrap();
        let stages = grid
            .separable_stages(-DECAY)
            .unwrap()
            .with_mode(SeparableMode::Verified {
                max_corrections: 0,
                tolerance: 1.0e-12,
            })
            .unwrap();
        let pat = grid.sparsity_pattern().unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| 0.3 + 0.1 * ((i % np) as f64 * TAU / np as f64).cos())
            .collect();
        let q_het: Vec<f64> = (0..n)
            .map(|i| {
                if (i % np) < np / 2 {
                    12_000.0
                } else {
                    24_000.0
                }
            })
            .collect();
        let rhs_calls = Arc::new(AtomicU64::new(0));
        let jvp_calls = Arc::new(AtomicU64::new(0));
        let rc = Arc::clone(&rhs_calls);
        let jc = Arc::clone(&jvp_calls);
        let g_r = grid.clone();
        let g_j = grid;
        let q_r = q_het.clone();
        let q_j = q_het;
        let problem = Problem::new(n, move |t, y, out| {
            rc.fetch_add(1, Ordering::Relaxed);
            g_r.apply(y, out, SpatialRows::Serial)?;
            let r = if t >= t_switch { 1.0 } else { 0.0 };
            for i in 0..n {
                out[i] -= DECAY * y[i];
                if r > 0.0 {
                    let d = y[i] - 0.25;
                    out[i] -= r * q_r[i] * (d + d.tanh());
                }
            }
            Ok(())
        })
        .jacobian(Jacobian::sparse_jvp(pat, move |t, y, v, out| {
            jc.fetch_add(1, Ordering::Relaxed);
            g_j.apply(v, out, SpatialRows::Serial)?;
            let r = if t >= t_switch { 1.0 } else { 0.0 };
            for i in 0..n {
                out[i] -= DECAY * v[i];
                if r > 0.0 {
                    let ch = (y[i] - 0.25).cosh();
                    out[i] -= r * q_j[i] * (1.0 + 1.0 / (ch * ch)) * v[i];
                }
            }
            Ok(())
        }))
        .time_derivative(|_, _, out| {
            out.fill(0.0);
            Ok(())
        });
        let opts = Options {
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-9),
            h0: 1.0e-4,
            max_steps: 5_000,
            ..Options::default()
        };
        let desc = CausalRouteDescriptor::new()
            .with_separable_stages(&stages)
            .with_declared_contrast(1.0)
            .with_declared_q_scale(0.0)
            .with_geometry_hint(A1Geometry::Sphere { nt, np });
        let out = VigilODE::solve_routed_causal(
            &problem,
            (0.0, t_end),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &desc,
        )
        .unwrap();
        json!({
            "name": "sphere_mid_trajectory_reaction_tx",
            "success": out.solution.is_success(),
            "fallback_triggered": out.fallback_triggered,
            "primary_arm": out.decision.arm.as_str(),
            "fallback_arm": out.decision.fallback_arm.map(|a| a.as_str()),
            "t_acc": out.attempt_ledger[0].span.1,
            "accepted_steps_primary": out.attempt_ledger[0].accepted_steps,
            "rhs_callback_conserved": rhs_calls.load(Ordering::SeqCst) == out.total_charged_work.rhs_calls,
            "jvp_callback_conserved": jvp_calls.load(Ordering::SeqCst) == out.total_charged_work.jvp_calls,
        })
    };

    // 3. Wrong separable declaration caught by Verified mode & recovered via transaction fallback
    let wrong_sep_verified = {
        let grid = DiffusionGrid::periodic_box([12, 16], [1.0, 1.0], [0.03, 0.03]).unwrap();
        let n = grid.dimension();
        let pat = grid.sparsity_pattern().unwrap();
        // Deliberately wrong separable declaration (linear_rate = -0.5, while true operator
        // has strong spatially varying diagonal -15000 / -25000).
        let stages = grid
            .separable_stages(-DECAY)
            .unwrap()
            .with_mode(SeparableMode::Verified {
                max_corrections: 0,
                tolerance: 1.0e-12,
            })
            .unwrap();
        let y0 = vec![0.3; n];
        let g_r = grid.clone();
        let g_j = grid;
        let p = Problem::new(n, move |_, y, out| {
            g_r.apply(y, out, SpatialRows::Serial)?;
            for i in 0..n {
                let q = if i % 2 == 0 { 15_000.0 } else { 25_000.0 };
                out[i] -= (DECAY + q) * y[i];
            }
            Ok(())
        })
        .autonomous()
        .jacobian(Jacobian::sparse_jvp(pat, move |_, _, v, out| {
            g_j.apply(v, out, SpatialRows::Serial)?;
            for i in 0..n {
                let q = if i % 2 == 0 { 15_000.0 } else { 25_000.0 };
                out[i] -= (DECAY + q) * v[i];
            }
            Ok(())
        }));
        let opts = Options {
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-9),
            h0: 1.0e-4,
            max_steps: 5_000,
            ..Options::default()
        };
        let desc = CausalRouteDescriptor::new()
            .with_separable_stages(&stages)
            .with_declared_contrast(1.0)
            .with_declared_q_scale(0.0);
        let out = VigilODE::solve_routed_causal(
            &p,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &desc,
        )
        .unwrap();
        json!({
            "name": "wrong_separable_declaration_verified_recovery",
            "success": out.solution.is_success(),
            "fallback_triggered": out.fallback_triggered,
            "primary_arm": out.decision.arm.as_str(),
            "fallback_arm": out.decision.fallback_arm.map(|a| a.as_str()),
            "primary_status": out.attempt_ledger[0].status,
            "ledger_len": out.attempt_ledger.len(),
        })
    };

    // 4. Permission boundary audit (RhsOnlyFd vs JvpMatrixFreeOnly vs DeclaredSparseJvpAssembly)
    let permission_audit = {
        let n = 16;
        let y0 = vec![1.0; n];
        let opts = Options {
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-9),
            h0: 1.0e-4,
            ..Options::default()
        };
        let grid = DiffusionGrid::periodic_box([4, 4], [1.0, 1.0], [0.03, 0.03]).unwrap();
        let stages = grid.separable_stages(-DECAY).unwrap();
        let pc = stages.as_preconditioner();
        let desc = CausalRouteDescriptor::new()
            .with_separable_stages(&stages)
            .with_separable_pc(&pc)
            .with_declared_contrast(1.0)
            .with_declared_q_scale(0.0);

        let p_fd = Problem::new(n, |_, y, out| {
            for (o, &yi) in out.iter_mut().zip(y) {
                *o = -DECAY * yi;
            }
            Ok(())
        })
        .autonomous();
        let out_fd = VigilODE::solve_routed_causal(
            &p_fd,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &desc,
        )
        .unwrap();

        let g_r = grid.clone();
        let g_j = grid.clone();
        let p_jvp = Problem::new(n, move |_, y, out| {
            g_r.apply(y, out, SpatialRows::Serial)?;
            for (o, &yi) in out.iter_mut().zip(y) {
                *o -= DECAY * yi;
            }
            Ok(())
        })
        .autonomous()
        .jacobian(Jacobian::jvp(move |_, _, v, out| {
            g_j.apply(v, out, SpatialRows::Serial)?;
            for (o, &vi) in out.iter_mut().zip(v) {
                *o -= DECAY * vi;
            }
            Ok(())
        }));
        let out_jvp = VigilODE::solve_routed_causal(
            &p_jvp,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &CausalRouteDescriptor::new().with_separable_pc(&pc),
        )
        .unwrap();

        let pat = grid.sparsity_pattern().unwrap();
        let g_r2 = grid.clone();
        let g_j2 = grid;
        let p_sparse = Problem::new(n, move |_, y, out| {
            g_r2.apply(y, out, SpatialRows::Serial)?;
            for (o, &yi) in out.iter_mut().zip(y) {
                *o -= DECAY * yi;
            }
            Ok(())
        })
        .autonomous()
        .jacobian(Jacobian::sparse_jvp(pat, move |_, _, v, out| {
            g_j2.apply(v, out, SpatialRows::Serial)?;
            for (o, &vi) in out.iter_mut().zip(v) {
                *o -= DECAY * vi;
            }
            Ok(())
        }));
        let out_sparse = VigilODE::solve_routed_causal(
            &p_sparse,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &CausalRouteDescriptor::new(),
        )
        .unwrap();

        json!({
            "rhs_only_fd": {
                "permission": out_fd.decision.permission,
                "arm": out_fd.decision.arm.as_str(),
                "jvp_calls": out_fd.total_charged_work.jvp_calls,
                "compliant": out_fd.decision.arm == A3SelectedArm::Rc2Banded && out_fd.total_charged_work.jvp_calls == 0,
            },
            "jvp_matrix_free_only": {
                "permission": out_jvp.decision.permission,
                "arm": out_jvp.decision.arm.as_str(),
                "jacobian_builds": out_jvp.total_charged_work.jacobian_builds,
                "compliant": !matches!(out_jvp.decision.arm, A3SelectedArm::Rc2Banded | A3SelectedArm::SparseLuSymReuse | A3SelectedArm::SparseLuColdFlop)
                    && out_jvp.total_charged_work.jacobian_builds == 0,
            },
            "declared_sparse_jvp_assembly": {
                "permission": out_sparse.decision.permission,
                "arm": out_sparse.decision.arm.as_str(),
                "compliant": out_sparse.solution.is_success(),
            }
        })
    };

    // 5. Pre-callback 0-callback refusal & fatal non-retry audit
    let refusal_and_fatal_audit = {
        let cb_calls = Arc::new(AtomicU64::new(0));
        let cc = Arc::clone(&cb_calls);
        let grid = DiffusionGrid::periodic_box([4, 4], [1.0, 1.0], [0.03, 0.03]).unwrap();
        let n = grid.dimension();
        let y0 = vec![0.5; n];
        let p = Problem::new(n, move |_, _, _| {
            cc.fetch_add(1, Ordering::Relaxed);
            Err(CallbackError::Fatal("fatal stop".into()))
        })
        .autonomous();
        let opts_dense = Options {
            dense_output: true,
            ..Options::default()
        };
        let r_dense = VigilODE::solve_routed_causal(
            &p,
            (0.0, 0.1),
            &y0,
            &opts_dense,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &CausalRouteDescriptor::new(),
        );
        let r_mass = VigilODE::solve_routed_causal(
            &p.clone().mass(vec![0.0; n * n]),
            (0.0, 0.1),
            &y0,
            &Options::default(),
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &CausalRouteDescriptor::new(),
        );
        let r_ev = VigilODE::solve_routed_causal(
            &p.clone().event(|_, y| y[0], Direction::Either),
            (0.0, 0.1),
            &y0,
            &Options::default(),
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &CausalRouteDescriptor::new(),
        );
        let trusted = grid
            .separable_stages(-DECAY)
            .unwrap()
            .with_mode(SeparableMode::Trusted)
            .unwrap();
        let r_trusted = VigilODE::solve_routed_causal(
            &p,
            (0.0, 0.1),
            &y0,
            &Options::default(),
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &CausalRouteDescriptor::new().with_separable_stages(&trusted),
        );
        let zero_callbacks_on_refusals = cb_calls.load(Ordering::SeqCst) == 0;

        let out_fatal = VigilODE::solve_routed_causal(
            &p,
            (0.0, 0.1),
            &y0,
            &Options::default(),
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &CausalRouteDescriptor::new(),
        )
        .unwrap();
        let fatal_no_retry = !out_fatal.fallback_triggered
            && matches!(
                out_fatal.solution.status,
                Status::Failed(FailureReason::CallbackFailed { .. })
            );

        json!({
            "dense_output_refused": matches!(r_dense, Err(SolveError::Unsupported(_))),
            "mass_refused": matches!(r_mass, Err(SolveError::Unsupported(_))),
            "events_refused": matches!(r_ev, Err(SolveError::Unsupported(_))),
            "separable_trusted_refused": matches!(r_trusted, Err(SolveError::InvalidInput(_))),
            "zero_callbacks_on_refusals": zero_callbacks_on_refusals,
            "fatal_callback_no_retry": fatal_no_retry,
        })
    };

    json!({
        "schema": "vigilode-dual-a3-audit-v1",
        "route_contract": {
            "permission_audit": permission_audit,
            "refusal_and_fatal_audit": refusal_and_fatal_audit,
        },
        "router_regressions": {
            "transaction_stress_tests": [
                per_tx,
                sph_tx,
                wrong_sep_verified,
            ],
        },
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        !args.is_empty(),
        "subcommand required: source|run|bench|audit"
    );
    match args[0].as_str() {
        "source" => {
            assert_eq!(args.len(), 2, "usage: source <CASE_ID>");
            println!("{}", cmd_source(&args[1]));
        }
        "run" => println!("{}", cmd_run(&args[1..])),
        "bench" => println!("{}", cmd_bench(&args[1..])),
        "audit" => println!("{}", cmd_audit()),
        other => panic!("unknown subcommand `{other}`"),
    }
}
