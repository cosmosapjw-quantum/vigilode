//! Track A4 frozen holdout qualification, historical MOL / UC-S1 regression,
//! and pre-callback support-scope audit runner.
//!
//! Pure evaluation binary: evaluates locked `a3_cand1_static_tx` and
//! `a3_cand2_stage0probe_tx` alongside comparators without altering any
//! default solver (`Rodas5p::solve`, `VigilODE::solve`, `VigilODE::solve_sparse`,
//! `VigilODE::solve_method`, or `MethodRegistry`).

#[path = "../tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::{CoreError, CoreResult, SparseLuPath, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_preconditioned_with_probe,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use uc_sphere_problems::{Variable as UcVariable, field as uc_field};
use vigilode::WorkRecord;
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::A1Geometry;
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::routing_a3::{
    A3SelectedArm, CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace,
    CausalRoutedSolution, RoutePermission,
};
use vigilode::spatial::mol::{
    AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid,
    SphereLaplacian,
};
use vigilode::spatial::{
    BoxTransform, DiffusionGrid, SeparableMode, SeparablePreconditioner, SeparableStages,
    SpatialRows,
};
use vigilode::{
    Atol, CallbackError, Direction, Jacobian, Options, Problem, Rodas5p, Solution, SolveError,
    VigilODE,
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
// Frozen Holdout Cases (A-H1..A-H8) & Historical UC-S1 Sphere Cases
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
        let rate = -DECAY - self.potential_mean();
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
    area: Vec<f64>,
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
        let area: Vec<f64> = (0..n).map(|i| grid.cell_measure(i).unwrap()).collect();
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
            area,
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
enum EvalCase {
    Box(BoxModel),
    Sphere(SphereModel),
    UcSphere(UcSphereModel),
}

impl EvalCase {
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
            "UC_S1_64x128" | "UC-S1-variable-64x128" => {
                Self::UcSphere(UcSphereModel::new("UC_S1_64x128", 64, 128))
            }
            "UC_S1_96x192" | "UC-S1-variable-96x192" => {
                Self::UcSphere(UcSphereModel::new("UC_S1_96x192", 96, 192))
            }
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

    fn shape(&self) -> Vec<usize> {
        match self {
            Self::Box(b) => b.shape.clone(),
            Self::Sphere(s) => vec![s.nt, s.np],
            Self::UcSphere(u) => vec![u.nt, u.np],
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

    fn area(&self) -> Option<&[f64]> {
        match self {
            Self::Sphere(s) => Some(&s.area),
            Self::UcSphere(u) => Some(&u.area),
            Self::Box(_) => None,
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
            Self::Box(b) => -DECAY - b.potential_mean(),
            Self::Sphere(s) => -DECAY - s.potential_mean(),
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
                let rate = -DECAY - s.potential_mean();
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
            other => panic!("unknown dual_a4_holdout arm `{other}`"),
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
        }
    }
}

struct CaseBundle {
    case: Arc<EvalCase>,
    pattern: SparsityPattern,
    pc: SeparablePreconditioner,
    stages: Option<SeparableStages>,
    longitude_grid: Option<(DiffusionGrid, f64)>,
}

impl CaseBundle {
    fn new(case_id: &str) -> Self {
        let case = Arc::new(EvalCase::from_id(case_id));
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
    case: &Arc<EvalCase>,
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
            rc.fetch_add(1, Ordering::Relaxed);
            c_r.rhs(y, out)
        })
    })
    .autonomous();
    let jvp_fn = move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
        track_callback(|| {
            jc.fetch_add(1, Ordering::Relaxed);
            c_j.jvp(y, v, out)
        })
    };
    if with_pattern {
        let p = pat.cloned().unwrap_or_else(|| case.pattern());
        base.jacobian(Jacobian::sparse_jvp(p, jvp_fn))
    } else {
        base.jacobian(Jacobian::jvp(jvp_fn))
    }
}

fn cb_to_core(e: CallbackError) -> CoreError {
    match e {
        CallbackError::Recoverable(s) => CoreError::NonFinite(s),
        CallbackError::Fatal(s) => CoreError::InvalidInput(s),
        other => CoreError::InvalidInput(other.to_string()),
    }
}

fn build_ode_problem(
    case: &Arc<EvalCase>,
    rhs_calls: &Arc<AtomicU64>,
    jvp_calls: &Arc<AtomicU64>,
) -> OdeProblem {
    let n = case.n();
    let c_r = Arc::clone(case);
    let c_j = Arc::clone(case);
    let rc = Arc::clone(rhs_calls);
    let jc = Arc::clone(jvp_calls);
    OdeProblem::new(
        "dual-a4-mf",
        n,
        Arc::new(
            move |_: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                track_callback(|| {
                    rc.fetch_add(1, Ordering::Relaxed);
                    c_r.rhs(y, out).map_err(cb_to_core)
                })
            },
        ),
        None,
        None,
        Some(Arc::new(
            move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                track_callback(|| {
                    jc.fetch_add(1, Ordering::Relaxed);
                    c_j.jvp(y, v, out).map_err(cb_to_core)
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

#[allow(clippy::too_many_arguments)]
fn work_json(
    c: &WorkRecord,
    actual_rhs_calls: u64,
    actual_jvp_calls: u64,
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
        "actual_rhs_calls": actual_rhs_calls,
        "actual_jvp_calls": actual_jvp_calls,
        "jacobian_builds": c.jacobian_builds,
        "linear_solves": c.linear_solves,
        "linear_iterations": c.linear_iterations,
        "linear_matvecs": c.linear_matvecs,
        "preconditioner_apps": c.preconditioner_apps,
        "direct_factorizations": c.direct_factorizations,
        "direct_solve_calls": c.direct_solve_calls,
        "linear_solve_failures": c.linear_solve_failures,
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
    actual_rhs_calls: u64,
    actual_jvp_calls: u64,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    fallback_attempts: usize,
    decision: Value,
    fallback_triggered: bool,
    typed_failure: Option<Value>,
}

fn format_routed_out(
    routed: CausalRoutedSolution,
    duration: f64,
    actual_rhs_calls: u64,
    actual_jvp_calls: u64,
) -> SingleExecutionOut {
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
        actual_rhs_calls,
        actual_jvp_calls,
        accepted_steps: sol.stats.accepted_steps,
        rejected_steps: sol.stats.rejected_steps,
        attempts: sol.stats.attempts,
        fallback_attempts,
        decision: serde_json::to_value(&routed.decision).unwrap(),
        fallback_triggered: routed.fallback_triggered,
        typed_failure: None,
    }
}

fn format_solution_out(
    sol: Solution,
    duration: f64,
    arm: &str,
    actual_rhs_calls: u64,
    actual_jvp_calls: u64,
) -> SingleExecutionOut {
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
        actual_rhs_calls,
        actual_jvp_calls,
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

fn format_err_out(
    e: SolveError,
    arm: &str,
    actual_rhs_calls: u64,
    actual_jvp_calls: u64,
) -> SingleExecutionOut {
    SingleExecutionOut {
        status: "typed_failure".into(),
        success: false,
        y: None,
        work: WorkRecord::default(),
        actual_rhs_calls,
        actual_jvp_calls,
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
            let res = Rodas5p::solve(&p, span, y0, &opts);
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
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
            let res = VigilODE::solve_sparse(&p, span, y0, &opts, SparseLuPath::FlopThreshold);
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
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
                    Err(e) => return format_err_out(e, arm.as_str(), 0, 0),
                }
            }
            let res = sparse_cache
                .as_mut()
                .expect("populated")
                .solve(&p, span, y0, &opts);
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::P2 => {
            let p = build_problem(&bundle.case, false, None, &rhs_calls, &jvp_calls);
            let res = VigilODE::solve_matrix_free(
                &p,
                span,
                y0,
                &opts,
                MfStageSolvePolicy::ColumnTestedDoubling,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, duration, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::SeparableVerifiedPaired => {
            let p = build_problem(&bundle.case, false, None, &rhs_calls, &jvp_calls);
            match bundle.stages.as_ref() {
                Some(stages) => {
                    let res = VigilODE::solve_separable(&p, span, y0, &opts, stages);
                    let (ar, aj) = (
                        rhs_calls.load(Ordering::Relaxed),
                        jvp_calls.load(Ordering::Relaxed),
                    );
                    match res {
                        Ok(sol) => format_solution_out(sol, duration, arm.as_str(), ar, aj),
                        Err(e) => format_err_out(e, arm.as_str(), ar, aj),
                    }
                }
                None => format_err_out(
                    SolveError::Unsupported(
                        vigilode::Unsupported::SeparableStagesRequireMatrixFreeRoute,
                    ),
                    arm.as_str(),
                    0,
                    0,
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
                Err(e) => return format_err_out(e, arm.as_str(), 0, 0),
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
                dc,
                ResidualAccounting::ReuseConfirmed,
                None,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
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
                        actual_rhs_calls: ar,
                        actual_jvp_calls: aj,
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
                Err(e) => format_err_out(SolveError::Driver(e.to_string()), arm.as_str(), ar, aj),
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
            let res = VigilODE::solve_routed_causal(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::FixedSimpleRule,
                &desc,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(routed) => format_routed_out(routed, duration, ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::A3Cand1StaticTx => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            let desc = bundle.descriptor();
            if cold {
                a3_ws.clear();
            }
            let res = VigilODE::solve_routed_causal_with_workspace(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::Cand1StaticTx,
                &desc,
                a3_ws,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(routed) => format_routed_out(routed, duration, ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::A3Cand2Stage0ProbeTx => {
            let p = build_problem(
                &bundle.case,
                true,
                Some(&bundle.pattern),
                &rhs_calls,
                &jvp_calls,
            );
            let desc = bundle.descriptor();
            if cold {
                a3_ws.clear();
            }
            let res = VigilODE::solve_routed_causal_with_workspace(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::Cand2Stage0ProbeTx,
                &desc,
                a3_ws,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(routed) => format_routed_out(routed, duration, ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Historical MOL Support (docs/vigilode_vr5a_release_switcher_20261129/MOL_REFERENCES.json)
// ---------------------------------------------------------------------------

fn json_floats(c: &Value, k: &str) -> Vec<f64> {
    c[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

fn json_ints(c: &Value, k: &str) -> Vec<usize> {
    c[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}

fn build_mol_operator(c: &Value) -> Arc<dyn MolOperator> {
    let id = c["id"].as_str().unwrap();
    let n = json_ints(c, "cells");
    let d = json_floats(c, "D");
    if id == "sphere" {
        return Arc::new(
            SphereLaplacian::new(
                SphereGrid::new(n[0], n[1], c["radius"].as_f64().unwrap()).unwrap(),
                d[0],
            )
            .unwrap(),
        );
    }
    let l = json_floats(c, "lengths");
    let bc: Vec<_> = c["bc"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| match x.as_str().unwrap() {
            "P" => Boundary::Periodic,
            "N" => Boundary::NeumannZero,
            "D" => Boundary::DirichletZero,
            other => panic!("unknown MOL bc `{other}`"),
        })
        .collect();
    let g = CartesianGrid::new(&n, &l, &bc).unwrap();
    if id == "allen" {
        Arc::new(AllenCahn::new(g, d[0]).unwrap())
    } else {
        Arc::new(CartesianLaplacian::new(g, &d).unwrap())
    }
}

fn csc_to_vigilode_pattern(op: &dyn MolOperator) -> SparsityPattern {
    let p = op.structure().pattern();
    let n = op.dimension();
    let mut rows = vec![Vec::new(); n];
    for j in 0..n {
        for &i in &p.row_idx()[p.col_ptr()[j]..p.col_ptr()[j + 1]] {
            rows[i].push(j);
        }
    }
    for row in &mut rows {
        row.sort_unstable();
        row.dedup();
    }
    SparsityPattern::from_rows(n, &rows).expect("valid mol sparsity pattern")
}

struct MolBundle {
    id: String,
    op: Arc<dyn MolOperator>,
    pattern: SparsityPattern,
    y0: Vec<f64>,
    direction: Vec<f64>,
    rhs0: Vec<f64>,
    jvp0: Vec<f64>,
    weights: Vec<f64>,
    reference: Vec<f64>,
    tf: f64,
    is_linear: bool,
    stages: Option<SeparableStages>,
    pc: Option<SeparablePreconditioner>,
    longitude_grid: Option<(DiffusionGrid, f64)>,
    geometry: A1Geometry,
    q_scale: f64,
}

impl MolBundle {
    fn from_json(c: &Value) -> Self {
        let id = c["id"].as_str().unwrap().to_string();
        let op = build_mol_operator(c);
        let pattern = csc_to_vigilode_pattern(op.as_ref());
        let y0 = json_floats(c, "y0");
        let direction = json_floats(c, "direction");
        let rhs0 = json_floats(c, "rhs0");
        let jvp0 = json_floats(c, "jvp0");
        let weights = json_floats(c, "weights");
        let reference = json_floats(c, "reference");
        let tf = c["tf"].as_f64().unwrap();
        let is_linear = op.structure().is_linear();
        let cells = json_ints(c, "cells");
        let d = json_floats(c, "D");

        let (stages, pc, longitude_grid, geometry) = if id == "sphere" {
            let radius = c["radius"].as_f64().unwrap();
            let grid = DiffusionGrid::sphere(cells[0], cells[1], radius, d[0]).unwrap();
            let st = grid
                .separable_stages(0.0)
                .unwrap()
                .with_mode(SeparableMode::Verified {
                    max_corrections: 4,
                    tolerance: 1.0e-10,
                })
                .unwrap();
            let pc = st.as_preconditioner();
            (
                Some(st),
                Some(pc),
                Some((grid, 0.0)),
                A1Geometry::Sphere {
                    nt: cells[0],
                    np: cells[1],
                },
            )
        } else {
            let is_periodic_all = c["bc"]
                .as_array()
                .is_some_and(|v| v.iter().all(|x| x == "P"));
            if is_linear && is_periodic_all && (cells.len() == 2 || cells.len() == 3) {
                let l = json_floats(c, "lengths");
                let grid = if cells.len() == 2 {
                    DiffusionGrid::periodic_box::<2>(
                        cells.clone().try_into().unwrap(),
                        l.try_into().unwrap(),
                        d.try_into().unwrap(),
                    )
                    .unwrap()
                } else {
                    DiffusionGrid::periodic_box::<3>(
                        cells.clone().try_into().unwrap(),
                        l.try_into().unwrap(),
                        d.try_into().unwrap(),
                    )
                    .unwrap()
                };
                let st = grid
                    .separable_stages(0.0)
                    .unwrap()
                    .with_mode(SeparableMode::Verified {
                        max_corrections: 4,
                        tolerance: 1.0e-10,
                    })
                    .unwrap()
                    .with_box_transform(BoxTransform::PairedReal);
                let pc = st.as_preconditioner();
                (
                    Some(st),
                    Some(pc),
                    None,
                    A1Geometry::CartesianPeriodic { shape: cells },
                )
            } else {
                (None, None, None, A1Geometry::GeneralSparse)
            }
        };
        let q_scale = if is_linear { 0.0 } else { 1.0 };
        Self {
            id,
            op,
            pattern,
            y0,
            direction,
            rhs0,
            jvp0,
            weights,
            reference,
            tf,
            is_linear,
            stages,
            pc,
            longitude_grid,
            geometry,
            q_scale,
        }
    }

    fn descriptor(&self) -> CausalRouteDescriptor<'_> {
        let mut desc = CausalRouteDescriptor::new()
            .with_declared_contrast(1.0)
            .with_declared_q_scale(self.q_scale)
            .with_geometry_hint(self.geometry.clone());
        if let Some(ref st) = self.stages {
            desc = desc.with_separable_stages(st);
        }
        if let Some(ref pc) = self.pc {
            desc = desc.with_separable_pc(pc);
        }
        if let Some((ref grid, rate)) = self.longitude_grid {
            desc = desc.with_longitude_pc(grid, rate);
        }
        desc
    }

    fn build_problem(
        &self,
        with_pattern: bool,
        rhs_calls: &Arc<AtomicU64>,
        jvp_calls: &Arc<AtomicU64>,
    ) -> Problem {
        let n = self.op.dimension();
        let op_r = Arc::clone(&self.op);
        let op_j = Arc::clone(&self.op);
        let rc = Arc::clone(rhs_calls);
        let jc = Arc::clone(jvp_calls);
        let cb_err = |e: CoreError| match e {
            CoreError::NonFinite(s) => CallbackError::Recoverable(s),
            other => CallbackError::Fatal(other.to_string()),
        };
        let base = Problem::new(n, move |t, y, out| {
            track_callback(|| {
                rc.fetch_add(1, Ordering::Relaxed);
                op_r.apply_into(t, y, out).map_err(cb_err)
            })
        })
        .autonomous();
        let jvp_fn = move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            track_callback(|| {
                jc.fetch_add(1, Ordering::Relaxed);
                op_j.jvp_into(t, y, v, out).map_err(cb_err)
            })
        };
        if with_pattern {
            base.jacobian(Jacobian::sparse_jvp(self.pattern.clone(), jvp_fn))
        } else {
            base.jacobian(Jacobian::jvp(jvp_fn))
        }
    }
}

fn error_vr5a(y: &[f64], r: &[f64]) -> f64 {
    y.iter()
        .zip(r)
        .map(|(a, b)| (a - b).abs() / (1.0 + b.abs()))
        .fold(0.0_f64, f64::max)
}

fn execute_mol_once(
    bundle: &MolBundle,
    arm: RouterCliArm,
    rtol: f64,
    atol: f64,
    sparse_cache: &mut Option<PreparedSparseCache>,
    a3_ws: &mut CausalRouteWorkspace,
) -> SingleExecutionOut {
    let span = (0.0, bundle.tf);
    let y0 = &bundle.y0;
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0: 0.02,
        max_steps: 10_000,
        ..Options::default()
    };
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));

    match arm {
        RouterCliArm::Rc2Banded => {
            let p = bundle.build_problem(true, &rhs_calls, &jvp_calls);
            let res = Rodas5p::solve(&p, span, y0, &opts);
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, bundle.tf, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::SparseLuColdFlop => {
            let p = bundle.build_problem(true, &rhs_calls, &jvp_calls);
            let res = VigilODE::solve_sparse(&p, span, y0, &opts, SparseLuPath::FlopThreshold);
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, bundle.tf, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::SparseLuSymReuse => {
            let p = bundle.build_problem(true, &rhs_calls, &jvp_calls);
            if sparse_cache.is_none() {
                match PreparedSparseCache::new(&bundle.pattern, SparseLuPath::FlopThreshold) {
                    Ok(c) => *sparse_cache = Some(c),
                    Err(e) => return format_err_out(e, arm.as_str(), 0, 0),
                }
            }
            let res = sparse_cache
                .as_mut()
                .expect("populated")
                .solve(&p, span, y0, &opts);
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, bundle.tf, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::P2 => {
            let p = bundle.build_problem(false, &rhs_calls, &jvp_calls);
            let res = VigilODE::solve_matrix_free(
                &p,
                span,
                y0,
                &opts,
                MfStageSolvePolicy::ColumnTestedDoubling,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(sol) => format_solution_out(sol, bundle.tf, arm.as_str(), ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::FixedSimpleRule => {
            let p = bundle.build_problem(true, &rhs_calls, &jvp_calls);
            let desc = bundle.descriptor();
            let res = VigilODE::solve_routed_causal(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::FixedSimpleRule,
                &desc,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(routed) => format_routed_out(routed, bundle.tf, ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::A3Cand1StaticTx => {
            let p = bundle.build_problem(true, &rhs_calls, &jvp_calls);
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
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(routed) => format_routed_out(routed, bundle.tf, ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        RouterCliArm::A3Cand2Stage0ProbeTx => {
            let p = bundle.build_problem(true, &rhs_calls, &jvp_calls);
            let desc = bundle.descriptor();
            let res = VigilODE::solve_routed_causal_with_workspace(
                &p,
                span,
                y0,
                &opts,
                CausalRoutePolicy::Cand2Stage0ProbeTx,
                &desc,
                a3_ws,
            );
            let (ar, aj) = (
                rhs_calls.load(Ordering::Relaxed),
                jvp_calls.load(Ordering::Relaxed),
            );
            match res {
                Ok(routed) => format_routed_out(routed, bundle.tf, ar, aj),
                Err(e) => format_err_out(e, arm.as_str(), ar, aj),
            }
        }
        other => format_err_out(
            SolveError::InvalidInput(format!("unsupported MOL arm `{}`", other.as_str())),
            arm.as_str(),
            0,
            0,
        ),
    }
}

// ---------------------------------------------------------------------------
// Subcommands
// ---------------------------------------------------------------------------

fn cmd_source(case_id: &str) -> Value {
    let case = EvalCase::from_id(case_id);
    let pat = case.pattern();
    let bw = pat.bandwidth();
    let n = case.n();
    let y0 = case.y0();
    let states = [y0.to_vec(), y0.iter().map(|x| 0.8 * x).collect()];
    let v: Vec<f64> = (0..n).map(|i| ((i % 17) as f64 - 8.0) / 16.0).collect();
    let dirs = [vec![1.0; n], v];
    let mut probes = Vec::new();
    for y in &states {
        let mut rhs = vec![0.0; n];
        case.rhs(y, &mut rhs).expect("valid rhs");
        let mut jvps = Vec::new();
        for d in &dirs {
            let mut out = vec![0.0; n];
            case.jvp(y, d, &mut out).expect("valid jvp");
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
        "bandwidth": [bw.0, bw.1],
        "is_banded": pat.is_banded(),
        "area": case.area(),
        "y0": y0,
        "directions": dirs,
        "probes": probes,
    })
}

fn cmd_run(args: &[String]) -> Value {
    let mut case_id: Option<String> = None;
    let mut arm_str: Option<String> = None;
    let mut rtol: f64 = 1.0e-5;
    let mut atol_opt: Option<f64> = None;
    let mut cold = false;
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
            "--cold" => cold = true,
            "--alloc" | "--alloc-audit" => alloc_flag = true,
            other => panic!("unknown run flag: {other}"),
        }
        idx += 1;
    }

    let bundle = CaseBundle::new(case_id.as_deref().expect("--case required"));
    let arm = RouterCliArm::from_str(arm_str.as_deref().expect("--arm required"));
    let atol = atol_opt.unwrap_or(1.0e-3 * rtol);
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
        "schema": "vigilode-dual-a4-run-v1",
        "timing_authority": "diagnostic_only",
        "case": bundle.case.id(),
        "geometry": bundle.case.geometry_label(),
        "n": bundle.case.n(),
        "arm": arm.as_str(),
        "rtol": rtol,
        "atol": atol,
        "cold": cold,
        "status": out.status,
        "success": out.success,
        "y": out.y,
        "work": work_json(
            &out.work,
            out.actual_rhs_calls,
            out.actual_jvp_calls,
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
    let mut warmups: usize = 3;
    let mut blocks: usize = 15;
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
        None => vec![1.0e-5; k],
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

    TRACK_ALLOC.store(false, Ordering::SeqCst);
    for _ in 0..warmups {
        for idx in 0..k {
            let _ = execute_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                cold,
                &mut sparse_caches[idx],
                &mut a3_workspaces[idx],
            );
        }
    }

    let mut wall_ns_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut cpu_ns_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut last_outs: Vec<Option<SingleExecutionOut>> = vec![None; k];
    let mut block_orders: Vec<Vec<String>> = Vec::with_capacity(blocks);

    for b in 0..blocks.max(1) {
        let mut order = Vec::with_capacity(k);
        for offset in 0..k {
            let idx = (b + offset) % k;
            order.push(arms[idx].as_str().to_string());
            let w0 = Instant::now();
            let c0 = process_cpu_ns();
            let out = execute_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                cold,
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

    let mut arms_map = serde_json::Map::new();
    for idx in 0..k {
        let (_alloc_out, alloc_snap) = with_alloc_tracking(true, || {
            execute_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                cold,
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
                    last.actual_rhs_calls,
                    last.actual_jvp_calls,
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
        "schema": "vigilode-dual-a4-bench-v1",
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

fn load_mol_case(json_path: &str, case_id: &str) -> MolBundle {
    let data: Value = serde_json::from_str(
        &std::fs::read_to_string(json_path).expect("read MOL_REFERENCES.json"),
    )
    .expect("parse MOL_REFERENCES.json");
    let c = data["cases"]
        .as_array()
        .expect("cases array")
        .iter()
        .find(|item| item["id"].as_str() == Some(case_id))
        .unwrap_or_else(|| panic!("MOL case `{case_id}` not found in {json_path}"));
    MolBundle::from_json(c)
}

fn rel_max_diff(a: &[f64], b: &[f64]) -> f64 {
    let denom = b.iter().map(|x| x.abs()).fold(1.0_f64, f64::max);
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
        / denom
}

fn cmd_mol_source(args: &[String]) -> Value {
    let mut json_path: Option<String> = None;
    let mut case_id: Option<String> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--json" => {
                idx += 1;
                json_path = Some(args[idx].clone());
            }
            "--case" => {
                idx += 1;
                case_id = Some(args[idx].clone());
            }
            other => panic!("unknown mol_source flag: {other}"),
        }
        idx += 1;
    }
    let b = load_mol_case(
        json_path.as_deref().expect("--json required"),
        case_id.as_deref().expect("--case required"),
    );
    let n = b.op.dimension();
    let mut rhs = vec![0.0; n];
    let mut jvp = vec![0.0; n];
    b.op.apply_into(0.0, &b.y0, &mut rhs).unwrap();
    b.op.jvp_into(0.0, &b.y0, &b.direction, &mut jvp).unwrap();
    let rhs_diff = rel_max_diff(&rhs, &b.rhs0);
    let jvp_diff = rel_max_diff(&jvp, &b.jvp0);
    let weight_diff = rel_max_diff(b.op.structure().weights(), &b.weights);
    let bw = b.pattern.bandwidth();
    json!({
        "case": b.id,
        "n": n,
        "nnz": b.pattern.nnz(),
        "bandwidth": [bw.0, bw.1],
        "is_banded": b.pattern.is_banded(),
        "is_linear": b.is_linear,
        "has_separable_stages": b.stages.is_some(),
        "rhs0_rel_diff": rhs_diff,
        "jvp0_rel_diff": jvp_diff,
        "weights_rel_diff": weight_diff,
        "source_parity_ok": rhs_diff <= 1.0e-12 && jvp_diff <= 1.0e-12 && weight_diff <= 1.0e-12,
    })
}

fn cmd_mol_run(args: &[String]) -> Value {
    let mut json_path: Option<String> = None;
    let mut case_id: Option<String> = None;
    let mut arm_str: Option<String> = None;
    let mut rtol: f64 = 1.0e-5;
    let mut atol_opt: Option<f64> = None;
    let mut alloc_flag = false;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--json" => {
                idx += 1;
                json_path = Some(args[idx].clone());
            }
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
            other => panic!("unknown mol_run flag: {other}"),
        }
        idx += 1;
    }
    let bundle = load_mol_case(
        json_path.as_deref().expect("--json required"),
        case_id.as_deref().expect("--case required"),
    );
    let arm = RouterCliArm::from_str(arm_str.as_deref().expect("--arm required"));
    let atol = atol_opt.unwrap_or(1.0e-3 * rtol);
    let mut sparse_cache: Option<PreparedSparseCache> = None;
    let mut a3_ws = CausalRouteWorkspace::new();

    let w0 = Instant::now();
    let c0 = process_cpu_ns();
    let (out, alloc_snap) = with_alloc_tracking(alloc_flag, || {
        execute_mol_once(&bundle, arm, rtol, atol, &mut sparse_cache, &mut a3_ws)
    });
    let wall_ms = w0.elapsed().as_nanos() as f64 * 1.0e-6;
    let cpu_ms = process_cpu_ns().saturating_sub(c0) as f64 * 1.0e-6;
    let err_vr5a = out
        .success
        .then(|| out.y.as_deref().map(|y| error_vr5a(y, &bundle.reference)))
        .flatten();

    json!({
        "schema": "vigilode-dual-a4-mol-run-v1",
        "timing_authority": "diagnostic_only",
        "case": bundle.id,
        "n": bundle.op.dimension(),
        "arm": arm.as_str(),
        "rtol": rtol,
        "atol": atol,
        "status": out.status,
        "success": out.success,
        "error_vr5a": err_vr5a,
        "y": out.y,
        "work": work_json(
            &out.work,
            out.actual_rhs_calls,
            out.actual_jvp_calls,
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

fn cmd_mol_bench(args: &[String]) -> Value {
    let mut json_path: Option<String> = None;
    let mut case_id: Option<String> = None;
    let mut arms_csv: Option<String> = None;
    let mut rtols_csv: Option<String> = None;
    let mut atols_csv: Option<String> = None;
    let mut warmups: usize = 2;
    let mut blocks: usize = 5;

    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--json" => {
                idx += 1;
                json_path = Some(args[idx].clone());
            }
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
            other => panic!("unknown mol_bench flag: {other}"),
        }
        idx += 1;
    }

    let bundle = load_mol_case(
        json_path.as_deref().expect("--json required"),
        case_id.as_deref().expect("--case required"),
    );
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
        None => vec![1.0e-5; k],
    };
    let atols: Vec<f64> = match atols_csv {
        Some(ref s) => s
            .split(',')
            .map(|x| x.parse().expect("valid atol"))
            .collect(),
        None => rtols.iter().map(|r| 1.0e-3 * r).collect(),
    };
    assert_eq!(rtols.len(), k);
    assert_eq!(atols.len(), k);

    let mut sparse_caches: Vec<Option<PreparedSparseCache>> = (0..k)
        .map(|i| {
            if arms[i] == RouterCliArm::SparseLuSymReuse {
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

    TRACK_ALLOC.store(false, Ordering::SeqCst);
    for _ in 0..warmups {
        for idx in 0..k {
            let _ = execute_mol_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                &mut sparse_caches[idx],
                &mut a3_workspaces[idx],
            );
        }
    }

    let mut wall_ns_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut cpu_ns_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut last_outs: Vec<Option<SingleExecutionOut>> = vec![None; k];

    for b in 0..blocks.max(1) {
        for offset in 0..k {
            let idx = (b + offset) % k;
            let w0 = Instant::now();
            let c0 = process_cpu_ns();
            let out = execute_mol_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                &mut sparse_caches[idx],
                &mut a3_workspaces[idx],
            );
            let wall_ns = w0.elapsed().as_nanos() as u64;
            let cpu_ns = process_cpu_ns().saturating_sub(c0);
            assert!(
                out.success,
                "MOL bench failed for {} on {}: status={}, typed_failure={:?}",
                arms[idx].as_str(),
                bundle.id,
                out.status,
                out.typed_failure
            );
            wall_ns_samples[idx].push(wall_ns);
            cpu_ns_samples[idx].push(cpu_ns);
            last_outs[idx] = Some(out);
        }
    }

    let mut arms_map = serde_json::Map::new();
    for idx in 0..k {
        let (_alloc_out, alloc_snap) = with_alloc_tracking(true, || {
            execute_mol_once(
                &bundle,
                arms[idx],
                rtols[idx],
                atols[idx],
                &mut sparse_caches[idx],
                &mut a3_workspaces[idx],
            )
        });
        let last = last_outs[idx].take().expect("block ran");
        let err_vr5a = last
            .y
            .as_deref()
            .map(|y| error_vr5a(y, &bundle.reference))
            .unwrap_or(f64::INFINITY);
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
                "error_vr5a": err_vr5a,
                "wall_ms_samples": wall_ms_vec,
                "cpu_ms_samples": cpu_ms_vec,
                "median_wall_ms": median_ms(&wall_ns_samples[idx]),
                "median_cpu_ms": median_ms(&cpu_ns_samples[idx]),
                "y": last.y,
                "work": work_json(
                    &last.work,
                    last.actual_rhs_calls,
                    last.actual_jvp_calls,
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
        "schema": "vigilode-dual-a4-mol-bench-v1",
        "timing_authority": "diagnostic_only",
        "case": bundle.id,
        "n": bundle.op.dimension(),
        "warmups": warmups,
        "blocks": blocks,
        "arms": arms_map,
        "peak_rss_kb": peak_rss_kb(),
    })
}

fn cmd_scope_audit() -> Value {
    // Audit 0-callback pre-callback refusals and causal permissions on holdout A-H1
    let bundle = CaseBundle::new("A-H1");
    let n = bundle.case.n();
    let y0 = bundle.case.y0().to_vec();
    let duration = bundle.case.duration();

    let cb_calls = Arc::new(AtomicU64::new(0));
    let cc_r = Arc::clone(&cb_calls);
    let cc_j = Arc::clone(&cb_calls);
    let c_r = Arc::clone(&bundle.case);
    let c_j = Arc::clone(&bundle.case);
    let pat = bundle.pattern.clone();

    let p_counted = Problem::new(n, move |_, y, out| {
        cc_r.fetch_add(1, Ordering::Relaxed);
        c_r.rhs(y, out)
    })
    .autonomous()
    .jacobian(Jacobian::sparse_jvp(pat, move |_, y, v, out| {
        cc_j.fetch_add(1, Ordering::Relaxed);
        c_j.jvp(y, v, out)
    }));

    let desc_ok = bundle.descriptor();
    let opts_dense = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        dense_output: true,
        ..Options::default()
    };
    let r_dense = VigilODE::solve_routed_causal(
        &p_counted,
        (0.0, duration),
        &y0,
        &opts_dense,
        CausalRoutePolicy::Cand1StaticTx,
        &desc_ok,
    );
    let r_events = VigilODE::solve_routed_causal(
        &p_counted.clone().event(|_, y| y[0], Direction::Either),
        (0.0, duration),
        &y0,
        &Options::default(),
        CausalRoutePolicy::Cand1StaticTx,
        &desc_ok,
    );
    let r_mass = VigilODE::solve_routed_causal(
        &p_counted.clone().mass(vec![0.0; n * n]),
        (0.0, duration),
        &y0,
        &Options::default(),
        CausalRoutePolicy::Cand1StaticTx,
        &desc_ok,
    );
    let trusted_stages = DiffusionGrid::periodic_box::<2>([36, 44], [1.0, 1.0], [0.025, 0.025])
        .unwrap()
        .separable_stages(-DECAY)
        .unwrap()
        .with_mode(SeparableMode::Trusted)
        .unwrap();
    let r_trusted = VigilODE::solve_routed_causal(
        &p_counted,
        (0.0, duration),
        &y0,
        &Options::default(),
        CausalRoutePolicy::Cand1StaticTx,
        &CausalRouteDescriptor::new().with_separable_stages(&trusted_stages),
    );
    let zero_callbacks_on_refusals = cb_calls.load(Ordering::SeqCst) == 0;

    // Permission boundary on A-H1: RhsOnlyFd (0 JVPs) and JvpMatrixFreeOnly (0 jacobian_builds)
    let rhs_fd_count = Arc::new(AtomicU64::new(0));
    let c_fd = Arc::clone(&bundle.case);
    let rc_fd = Arc::clone(&rhs_fd_count);
    let p_fd = Problem::new(n, move |_, y, out| {
        rc_fd.fetch_add(1, Ordering::Relaxed);
        c_fd.rhs(y, out)
    })
    .autonomous();
    let opts_perm = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-6,
        max_steps: 10_000,
        ..Options::default()
    };
    let out_fd = VigilODE::solve_routed_causal(
        &p_fd,
        (0.0, duration),
        &y0,
        &opts_perm,
        CausalRoutePolicy::Cand1StaticTx,
        &desc_ok,
    )
    .unwrap();

    let p_mf = build_problem(
        &bundle.case,
        false,
        None,
        &Arc::new(AtomicU64::new(0)),
        &Arc::new(AtomicU64::new(0)),
    );
    let out_mf = VigilODE::solve_routed_causal(
        &p_mf,
        (0.0, duration),
        &y0,
        &opts_perm,
        CausalRoutePolicy::Cand1StaticTx,
        &desc_ok,
    )
    .unwrap();

    let all_passed = matches!(r_dense, Err(SolveError::Unsupported(_)))
        && matches!(r_events, Err(SolveError::Unsupported(_)))
        && matches!(r_mass, Err(SolveError::Unsupported(_)))
        && matches!(r_trusted, Err(SolveError::InvalidInput(_)))
        && zero_callbacks_on_refusals
        && out_fd.decision.permission == RoutePermission::RhsOnlyFd
        && out_fd.decision.arm == A3SelectedArm::Rc2Banded
        && out_fd.total_charged_work.jvp_calls == 0
        && out_fd.solution.is_success()
        && out_mf.decision.permission == RoutePermission::JvpMatrixFreeOnly
        && out_mf.total_charged_work.jacobian_builds == 0
        && out_mf.solution.is_success();

    json!({
        "schema": "vigilode-dual-a4-scope-audit-v1",
        "case": "A-H1",
        "all_passed": all_passed,
        "zero_callback_refusals": {
            "dense_output_11pt_refused": matches!(r_dense, Err(SolveError::Unsupported(_))),
            "events_refused": matches!(r_events, Err(SolveError::Unsupported(_))),
            "mass_refused": matches!(r_mass, Err(SolveError::Unsupported(_))),
            "separable_trusted_refused": matches!(r_trusted, Err(SolveError::InvalidInput(_))),
            "callbacks_entered": cb_calls.load(Ordering::SeqCst),
            "zero_callbacks_on_refusals": zero_callbacks_on_refusals,
        },
        "permission_boundaries": {
            "rhs_only_fd": {
                "permission": out_fd.decision.permission,
                "arm": out_fd.decision.arm.as_str(),
                "jvp_calls": out_fd.total_charged_work.jvp_calls,
                "success": out_fd.solution.is_success(),
            },
            "jvp_matrix_free_only": {
                "permission": out_mf.decision.permission,
                "arm": out_mf.decision.arm.as_str(),
                "jacobian_builds": out_mf.total_charged_work.jacobian_builds,
                "success": out_mf.solution.is_success(),
            },
        },
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        !args.is_empty(),
        "subcommand required: source|run|bench|mol_source|mol_run|mol_bench|scope_audit"
    );
    match args[0].as_str() {
        "source" => {
            assert_eq!(args.len(), 2, "usage: source <CASE_ID>");
            println!("{}", cmd_source(&args[1]));
        }
        "run" => println!("{}", cmd_run(&args[1..])),
        "bench" => println!("{}", cmd_bench(&args[1..])),
        "mol_source" => println!("{}", cmd_mol_source(&args[1..])),
        "mol_run" => println!("{}", cmd_mol_run(&args[1..])),
        "mol_bench" => println!("{}", cmd_mol_bench(&args[1..])),
        "scope_audit" => println!("{}", cmd_scope_audit()),
        other => panic!("unknown subcommand `{other}`"),
    }
}
