//! Track A2 backend economy, symbolic reuse, and bounded reusable Stage-0
//! probe runner on the 18 non-holdout Track A training cases.
//!
//! Does not alter any default solver, `Rodas5p::solve`, `VigilODE::solve`,
//! `VigilODE::solve_sparse`, or `MethodRegistry`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::{PI, TAU};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::{CoreResult, SparseLuPath, WorkCounters, rodas5p_coefficients, safe_l2};
use rodas5p_integrators::stage_clients::{
    SparseLuStageClient, VerifiedCurrentSparseClient, VerifiedCurrentSparseStats,
    assembly::SparsityPattern as ClientPattern,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    Rodas5pMfFastWorkspace, RoutingOptions, Stage0ProbeReceipt, Stage0ProbeStatistics,
    StageLinearSystem, integrate_rodas5p_mf_fast_observed_preconditioned_with_probe,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use vigilode::WorkRecord;
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::{
    A1Arm, A1CostModel, A1Declaration, A1FillFeature, A1Geometry, A1PolicyKind, A1ProbeInput,
    A1ProbeMode, extract_features,
};
use vigilode::routing_a2::{A2BackendArm, A2CandidatePolicy, A2ProbeInput, PreparedSparseCache};
use vigilode::spatial::{
    BoxTransform, DiffusionGrid, SeparableMode, SeparablePreconditioner, SeparableReport,
    SeparableStages, SpatialRows,
};
use vigilode::{
    Atol, CallbackError, DriverWork, Jacobian, Options, Problem, Rodas5p, Solution, SolveError,
    VigilODE,
};

// ---------------------------------------------------------------------------
// Allocation tracking (gated off during timed blocks)
// ---------------------------------------------------------------------------

struct CountingAlloc;

static TRACK_ALLOC: AtomicBool = AtomicBool::new(false);
static ALLOC_REQUESTS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static CALLBACK_ALLOC_REQUESTS: AtomicU64 = AtomicU64::new(0);

#[inline(always)]
fn note_alloc(bytes: usize) {
    if TRACK_ALLOC.load(Ordering::Relaxed) {
        ALLOC_REQUESTS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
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
        note_alloc(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

fn with_alloc_tracking<T>(enabled: bool, f: impl FnOnce() -> T) -> (T, Value) {
    if !enabled {
        TRACK_ALLOC.store(false, Ordering::SeqCst);
        let out = f();
        return (out, Value::Null);
    }
    ALLOC_REQUESTS.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    CALLBACK_ALLOC_REQUESTS.store(0, Ordering::SeqCst);
    TRACK_ALLOC.store(true, Ordering::SeqCst);
    let out = f();
    TRACK_ALLOC.store(false, Ordering::SeqCst);
    let stats = json!({
        "allocation_count": ALLOC_REQUESTS.load(Ordering::SeqCst),
        "requested_bytes": ALLOC_BYTES.load(Ordering::SeqCst),
        "callback_allocations": CALLBACK_ALLOC_REQUESTS.load(Ordering::SeqCst),
    });
    (out, stats)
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

// ---------------------------------------------------------------------------
// 18 Non-Holdout Training Cases (exact match to dual_a1_routing.rs)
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

    fn has_separable_direct(&self) -> bool {
        matches!(self, Self::Box(b) if b.periodic) || matches!(self, Self::Sphere(_))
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

    fn longitude_stage_preconditioner(
        &self,
    ) -> Result<Box<dyn rodas5p_integrators::StagePreconditioner>, SolveError> {
        match self {
            Self::Sphere(s) => DiffusionGrid::sphere(s.nt, s.np, 1.0, s.diff)?
                .longitude_stage_preconditioner(SpatialRows::Serial),
            Self::Box(_) => Err(SolveError::InvalidInput(
                "longitude lines require a spherical diffusion grid".into(),
            )),
        }
    }

    fn cell_measures(&self) -> Vec<f64> {
        match self {
            Self::Box(b) => vec![1.0; b.n],
            Self::Sphere(s) => s.area.clone(),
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

    fn declaration<'a>(&self, pattern: &'a SparsityPattern) -> A1Declaration<'a> {
        let duration = self.duration();
        A1Declaration {
            dimension: self.n(),
            identity_mass: true,
            endpoint_only: true,
            scalar_atol: true,
            geometry: self.a1_geometry(),
            pattern: Some(pattern),
            has_jvp: true,
            has_separable_pc: true,
            has_separable_direct: self.has_separable_direct(),
            declared_contrast: Some(self.k()),
            declared_q_scale: Some(self.q_scale()),
            representative_h: 0.05 * duration,
            t_span_len: duration,
        }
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
    let c_r = case.clone();
    let c_j = case.clone();
    let rc = rhs_calls.clone();
    let jc = jvp_calls.clone();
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
    let c_r = case.clone();
    let c_j = case.clone();
    let rc = rhs_calls.clone();
    let jc = jvp_calls.clone();
    OdeProblem::new(
        "dual-a2-mf",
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

fn counters_json(
    c: &WorkCounters,
    actual_rhs: u64,
    actual_jvp: u64,
    probe_work: &WorkCounters,
) -> Value {
    json!({
        "rhs_calls": c.rhs_calls + probe_work.rhs_calls,
        "jvp_calls": c.jvp_calls + probe_work.jvp_calls,
        "actual_rhs_calls": actual_rhs,
        "actual_jvp_calls": actual_jvp,
        "probe_rhs_calls": probe_work.rhs_calls,
        "probe_jvp_calls": probe_work.jvp_calls,
        "probe_pc_apps": probe_work.preconditioner_apps,
        "jacobian_builds": c.jacobian_builds + probe_work.jacobian_builds,
        "direct_factorizations": c.direct_factorizations + probe_work.direct_factorizations,
        "direct_solve_calls": c.direct_solve_calls + probe_work.direct_solve_calls,
        "linear_iterations": c.linear_iterations + probe_work.linear_iterations,
        "linear_matvecs": c.linear_matvecs + probe_work.linear_matvecs,
        "solver_preconditioner_apps": c.preconditioner_apps,
        "preconditioner_apps": c.preconditioner_apps + probe_work.preconditioner_apps,
        "linear_solve_failures": c.linear_solve_failures + probe_work.linear_solve_failures,
        "ft_calls": c.ft_calls + probe_work.ft_calls,
    })
}

fn work_record_to_counters(w: &WorkRecord) -> WorkCounters {
    WorkCounters {
        rhs_calls: w.rhs_calls,
        rhs_evaluations: w.rhs_calls,
        jvp_calls: w.jvp_calls,
        jvp_vectors: w.jvp_calls,
        jacobian_builds: w.jacobian_builds,
        direct_factorizations: w.direct_factorizations,
        direct_solve_calls: w.direct_solve_calls,
        linear_iterations: w.linear_iterations,
        preconditioner_apps: w.preconditioner_apps,
        linear_solve_failures: w.linear_solve_failures,
        ft_calls: w.ft_calls,
        ..WorkCounters::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn run_single_arm_execution(
    case: &Arc<TrainingCase>,
    arm: A2BackendArm,
    rtol: f64,
    atol: f64,
    cold: bool,
    shared_pat: &SparsityPattern,
    sparse_cache: &mut Option<PreparedSparseCache>,
    probe_receipt: Option<Stage0ProbeReceipt>,
    probe_work: &WorkCounters,
    decision_json: Value,
    rhs_calls: &Arc<AtomicU64>,
    jvp_calls: &Arc<AtomicU64>,
) -> Value {
    let duration = case.duration();
    let span = (0.0, duration);
    let y0 = case.y0();
    let h0 = 1.0e-6;
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0,
        max_steps: 10_000,
        ..Options::default()
    };
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: h0,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, duration]).unwrap();

    match arm {
        A2BackendArm::Rc2Banded
        | A2BackendArm::SparseLuGreedy
        | A2BackendArm::SparseLuColdFlop
        | A2BackendArm::SparseLuSymReuse
        | A2BackendArm::VerifiedCurrentSparse
        | A2BackendArm::SeparableVerifiedPaired
        | A2BackendArm::SeparableVerifiedComplex
        | A2BackendArm::P2 => {
            let with_pattern = matches!(
                arm,
                A2BackendArm::Rc2Banded
                    | A2BackendArm::SparseLuGreedy
                    | A2BackendArm::SparseLuColdFlop
                    | A2BackendArm::SparseLuSymReuse
                    | A2BackendArm::VerifiedCurrentSparse
            );
            let problem = build_problem(case, with_pattern, Some(shared_pat), rhs_calls, jvp_calls);
            let mut verified_stats_handle: Option<
                Arc<std::sync::Mutex<VerifiedCurrentSparseStats>>,
            > = None;
            let sol_res: Result<Solution, SolveError> = match arm {
                A2BackendArm::Rc2Banded => Rodas5p::solve(&problem, span, y0, &opts),
                A2BackendArm::SparseLuGreedy => {
                    VigilODE::solve_sparse(&problem, span, y0, &opts, SparseLuPath::LibraryDefault)
                }
                A2BackendArm::SparseLuColdFlop => {
                    VigilODE::solve_sparse(&problem, span, y0, &opts, SparseLuPath::FlopThreshold)
                }
                A2BackendArm::SparseLuSymReuse => {
                    if cold || sparse_cache.is_none() {
                        match PreparedSparseCache::new(shared_pat, SparseLuPath::FlopThreshold) {
                            Ok(c) => *sparse_cache = Some(c),
                            Err(e) => {
                                return json!({
                                    "status": "typed_failure",
                                    "success": false,
                                    "typed_failure": {"kind": "invalid_input", "message": e.to_string()},
                                    "decision": decision_json,
                                    "work": counters_json(&WorkCounters::default(), rhs_calls.load(Ordering::Relaxed), jvp_calls.load(Ordering::Relaxed), probe_work),
                                });
                            }
                        }
                    }
                    sparse_cache
                        .as_mut()
                        .expect("cache populated")
                        .solve(&problem, span, y0, &opts)
                }
                A2BackendArm::VerifiedCurrentSparse => {
                    if cold || sparse_cache.is_none() {
                        match PreparedSparseCache::new(shared_pat, SparseLuPath::FlopThreshold) {
                            Ok(c) => *sparse_cache = Some(c),
                            Err(e) => {
                                return json!({
                                    "status": "typed_failure",
                                    "success": false,
                                    "typed_failure": {"kind": "invalid_input", "message": e.to_string()},
                                    "decision": decision_json,
                                    "work": counters_json(&WorkCounters::default(), rhs_calls.load(Ordering::Relaxed), jvp_calls.load(Ordering::Relaxed), probe_work),
                                });
                            }
                        }
                    }
                    let inner = sparse_cache
                        .as_mut()
                        .expect("cache populated")
                        .take_client()
                        .expect("sparse cache inner");
                    let vc = match VerifiedCurrentSparseClient::new(inner, 1.0e-10, 1.0e-14) {
                        Ok(c) => c,
                        Err(e) => {
                            return json!({
                                "status": "typed_failure",
                                "success": false,
                                "typed_failure": {"kind": "invalid_input", "message": e.to_string()},
                                "decision": decision_json,
                                "work": counters_json(&WorkCounters::default(), rhs_calls.load(Ordering::Relaxed), jvp_calls.load(Ordering::Relaxed), probe_work),
                            });
                        }
                    };
                    verified_stats_handle = Some(vc.stats_handle());
                    match Rodas5p::solve_verified_current_sparse(&problem, span, y0, &opts, vc) {
                        Ok((sol, returned)) => {
                            if !cold && let Some(cache) = sparse_cache.as_mut() {
                                cache.restore_client(returned.into_inner());
                            }
                            Ok(sol)
                        }
                        Err(e) => Err(e),
                    }
                }
                A2BackendArm::SeparableVerifiedPaired => {
                    match case.separable_stages(BoxTransform::PairedReal) {
                        Ok(stages) => VigilODE::solve_separable(&problem, span, y0, &opts, &stages),
                        Err(e) => Err(e),
                    }
                }
                A2BackendArm::SeparableVerifiedComplex => {
                    match case.separable_stages(BoxTransform::Complex) {
                        Ok(stages) => VigilODE::solve_separable(&problem, span, y0, &opts, &stages),
                        Err(e) => Err(e),
                    }
                }
                A2BackendArm::P2 => VigilODE::solve_matrix_free(
                    &problem,
                    span,
                    y0,
                    &opts,
                    MfStageSolvePolicy::ColumnTestedDoubling,
                ),
                _ => unreachable!(),
            };
            let actual_rhs = rhs_calls.load(Ordering::Relaxed);
            let actual_jvp = jvp_calls.load(Ordering::Relaxed);
            let vc_stats = verified_stats_handle
                .map(|h| *h.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
            match sol_res {
                Ok(s) => {
                    let end_t = s.t.last().copied();
                    let ok = s.is_success()
                        && end_t == Some(duration)
                        && s.final_state()
                            .is_some_and(|y| y.iter().all(|v| v.is_finite()));
                    let c = work_record_to_counters(&s.stats.counters);
                    let sep_report: Option<SeparableReport> = match &s.stats.driver_work {
                        DriverWork::SeparableClient { report, .. } => Some(*report),
                        _ => None,
                    };
                    json!({
                        "status": if ok { "success" } else { "numerical_failure" },
                        "success": ok,
                        "end_t": end_t,
                        "final_state": s.final_state(),
                        "attempts": s.stats.attempts,
                        "accepted_steps": s.stats.accepted_steps,
                        "rejected_steps": s.stats.rejected_steps,
                        "driver": s.stats.route.driver_id,
                        "work": counters_json(&c, actual_rhs, actual_jvp, probe_work),
                        "probe_stats": Value::Null,
                        "verified_sparse_stats": vc_stats,
                        "separable_report": sep_report,
                        "decision": decision_json,
                        "typed_failure": Value::Null,
                    })
                }
                Err(e) => json!({
                    "status": "typed_failure",
                    "success": false,
                    "final_state": Value::Null,
                    "work": counters_json(&WorkCounters::default(), actual_rhs, actual_jvp, probe_work),
                    "probe_stats": Value::Null,
                    "verified_sparse_stats": vc_stats,
                    "separable_report": Value::Null,
                    "decision": decision_json,
                    "typed_failure": {
                        "kind": match &e {
                            SolveError::Unsupported(_) => "unsupported",
                            SolveError::InvalidInput(_) => "invalid_input",
                            SolveError::StructureRefused(_) => "structure_refused",
                            SolveError::Driver(_) => "driver",
                            _ => "other",
                        },
                        "message": e.to_string(),
                    },
                }),
            }
        }
        A2BackendArm::PcReuse | A2BackendArm::S04Dc1 | A2BackendArm::LongitudePcReuse => {
            let pc_res: Result<Box<dyn rodas5p_integrators::StagePreconditioner>, SolveError> =
                if arm == A2BackendArm::LongitudePcReuse {
                    case.longitude_stage_preconditioner()
                } else {
                    Ok(case.preconditioner().operator())
                };
            let pc = match pc_res {
                Ok(p) => p,
                Err(e) => {
                    return json!({
                        "status": "typed_failure",
                        "success": false,
                        "final_state": Value::Null,
                        "work": counters_json(&WorkCounters::default(), rhs_calls.load(Ordering::Relaxed), jvp_calls.load(Ordering::Relaxed), probe_work),
                        "probe_stats": Value::Null,
                        "verified_sparse_stats": Value::Null,
                        "separable_report": Value::Null,
                        "decision": decision_json,
                        "typed_failure": {
                            "kind": "unsupported_geometry",
                            "message": e.to_string(),
                        },
                    });
                }
            };
            let ode = build_ode_problem(case, rhs_calls, jvp_calls);
            let dc = if arm == A2BackendArm::S04Dc1 { 1 } else { 0 };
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
                probe_receipt,
            );
            let actual_rhs = rhs_calls.load(Ordering::Relaxed);
            let actual_jvp = jvp_calls.load(Ordering::Relaxed);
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
                    let probe_stats: Stage0ProbeStatistics = r.probe_stats;
                    json!({
                        "status": if ok { "success" } else { "numerical_failure" },
                        "success": ok,
                        "end_t": end_t,
                        "final_state": s.observed.y.last(),
                        "attempts": s.attempts,
                        "accepted_steps": s.accepted_steps,
                        "rejected_steps": s.rejected_steps,
                        "driver": s.driver,
                        "work": counters_json(&s.observed.counters, actual_rhs, actual_jvp, probe_work),
                        "probe_stats": probe_stats,
                        "verified_sparse_stats": Value::Null,
                        "separable_report": Value::Null,
                        "decision": decision_json,
                        "typed_failure": Value::Null,
                    })
                }
                Err(e) => json!({
                    "status": "typed_failure",
                    "success": false,
                    "final_state": Value::Null,
                    "work": counters_json(&WorkCounters::default(), actual_rhs, actual_jvp, probe_work),
                    "probe_stats": Value::Null,
                    "verified_sparse_stats": Value::Null,
                    "separable_report": Value::Null,
                    "decision": decision_json,
                    "typed_failure": {
                        "kind": "driver",
                        "message": e.to_string(),
                    },
                }),
            }
        }
        A2BackendArm::A1Cand2Separator
        | A2BackendArm::A2Cand1SymReuseSep
        | A2BackendArm::A2Cand2SymReuseSepStage0Probe => {
            unreachable!("policy arms resolve before run_single_arm_execution")
        }
    }
}

fn execute_arm_once(
    case: &Arc<TrainingCase>,
    arm: A2BackendArm,
    rtol: f64,
    atol: f64,
    cold: bool,
    shared_pat: &SparsityPattern,
    sparse_cache: &mut Option<PreparedSparseCache>,
) -> Value {
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));
    let mut probe_work = WorkCounters::default();

    let (effective_arm, probe_receipt, decision_json) = match arm {
        A2BackendArm::A1Cand2Separator => {
            let mut decl = case.declaration(shared_pat);
            // Match A1's locked dual_a1_routing.rs declaration (A1CostModel does not gate
            // SeparableDirect on exact_declared/probe_rho_sep).
            decl.has_separable_direct = false;
            let pc = case.preconditioner();
            let c_r = case.clone();
            let c_j = case.clone();
            let rc = rhs_calls.clone();
            let jc = jvp_calls.clone();
            let rhs_cb = move |_: f64, y: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
                track_callback(|| {
                    c_r.rhs(y, out);
                    rc.fetch_add(1, Ordering::Relaxed);
                    Ok(())
                })
            };
            let jvp_cb =
                move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
                    track_callback(|| {
                        c_j.jvp(y, v, out);
                        jc.fetch_add(1, Ordering::Relaxed);
                        Ok(())
                    })
                };
            let feat = extract_features(
                &decl,
                A1FillFeature::Separator,
                A1ProbeMode::OneReusableStage,
                Some(A1ProbeInput {
                    t0: 0.0,
                    y0: case.y0(),
                    rhs: &rhs_cb,
                    jvp: Some(&jvp_cb),
                    pc: Some(&pc),
                }),
            )
            .expect("valid A1 declaration");
            probe_work.rhs_calls += feat.probe_rhs_calls;
            probe_work.rhs_evaluations += feat.probe_rhs_calls;
            probe_work.jvp_calls += feat.probe_jvp_calls;
            probe_work.jvp_vectors += feat.probe_jvp_calls;
            probe_work.preconditioner_apps += feat.probe_pc_apps;
            probe_work.preconditioner_vectors += feat.probe_pc_apps;
            let dec = A1CostModel::default().decide(
                A1PolicyKind::CostAbstention {
                    fill_feature: A1FillFeature::Separator,
                    probe: A1ProbeMode::OneReusableStage,
                    margin: 0.15,
                },
                &decl,
                &feat,
            );
            let mapped = match dec.chosen_arm {
                A1Arm::Rc2Banded | A1Arm::Abstain => A2BackendArm::Rc2Banded,
                A1Arm::SparseLu => A2BackendArm::SparseLuColdFlop,
                A1Arm::P2 => A2BackendArm::P2,
                A1Arm::PcReuse => A2BackendArm::PcReuse,
                A1Arm::S04Dc1 => A2BackendArm::S04Dc1,
                A1Arm::SeparableDirect => A2BackendArm::SeparableVerifiedPaired,
            };
            (
                mapped,
                None,
                json!({
                    "policy": "a1_cand2_separator",
                    "chosen_arm": mapped.as_str(),
                    "abstained": dec.abstained,
                    "probe_rho_sep": feat.probe_rho_sep,
                    "probe_cost_us": dec.probe_cost_us,
                }),
            )
        }
        A2BackendArm::A2Cand1SymReuseSep => {
            if cold {
                *sparse_cache = None;
            }
            let decl = case.declaration(shared_pat);
            let policy = A2CandidatePolicy::cand1_symreuse_sep();
            let dec = policy
                .decide_cand1(&decl, sparse_cache)
                .expect("valid A2 cand1 decision");
            (dec.chosen_arm, None, serde_json::to_value(&dec).unwrap())
        }
        A2BackendArm::A2Cand2SymReuseSepStage0Probe => {
            if cold {
                *sparse_cache = None;
            }
            let decl = case.declaration(shared_pat);
            let policy = A2CandidatePolicy::cand2_symreuse_sep_stage0probe();
            let pc = case.preconditioner();
            let ode = build_ode_problem(case, &rhs_calls, &jvp_calls);
            let (dec, rcpt) = policy
                .decide_cand2(
                    &decl,
                    sparse_cache,
                    Some(A2ProbeInput {
                        t0: 0.0,
                        y0: case.y0(),
                        h0: 1.0e-6,
                        ode: &ode,
                        preconditioner: &pc,
                    }),
                    &mut probe_work,
                )
                .expect("valid A2 cand2 decision");
            (dec.chosen_arm, rcpt, serde_json::to_value(&dec).unwrap())
        }
        other => (other, None, Value::Null),
    };

    run_single_arm_execution(
        case,
        effective_arm,
        rtol,
        atol,
        cold,
        shared_pat,
        sparse_cache,
        probe_receipt,
        &probe_work,
        decision_json,
        &rhs_calls,
        &jvp_calls,
    )
}

fn cmd_physics_check() -> Value {
    let mut rows = Vec::new();
    for case_id in ["PER_E2", "SPH_16x32_E", "SPH_32x64_E"] {
        let case = Arc::new(TrainingCase::from_id(case_id));
        let measures = case.cell_measures();
        let n = case.n();
        let mut lv = vec![0.0; n];
        let v: Vec<f64> = (0..n).map(|i| ((i % 19) as f64 - 9.0) * 0.1).collect();
        match &*case {
            TrainingCase::Box(b) => b.action(&v, &mut lv),
            TrainingCase::Sphere(s) => s.diffusion_only(&v, &mut lv),
        }
        // On BoxModel action includes -DECAY*v, so remove -DECAY*v for pure diffusion check
        let mut pure_mass_sum = 0.0;
        let mut pure_rayleigh = 0.0;
        for i in 0..n {
            let diff_i = match &*case {
                TrainingCase::Box(_) => lv[i] + DECAY * v[i],
                TrainingCase::Sphere(_) => lv[i],
            };
            pure_mass_sum += measures[i] * diff_i;
            pure_rayleigh += measures[i] * v[i] * diff_i;
        }

        let rhs_calls = Arc::new(AtomicU64::new(0));
        let jvp_calls = Arc::new(AtomicU64::new(0));
        let problem = build_problem(&case, false, None, &rhs_calls, &jvp_calls);
        let stages = case
            .separable_stages(BoxTransform::PairedReal)
            .expect("periodic/sphere separable stages");
        let opts = Options {
            rtol: 1.0e-8,
            atol: Atol::Scalar(1.0e-11),
            h0: 1.0e-6,
            max_steps: 10_000,
            ..Options::default()
        };
        let sol =
            VigilODE::solve_separable(&problem, (0.0, case.duration()), case.y0(), &opts, &stages)
                .expect("separable solve");
        let sep_report = match &sol.stats.driver_work {
            DriverWork::SeparableClient { report, .. } => *report,
            other => panic!("expected SeparableClient, got {other:?}"),
        };
        let m0: f64 = measures.iter().zip(case.y0()).map(|(a, y)| a * y).sum();
        let mf: f64 = measures
            .iter()
            .zip(sol.final_state().unwrap())
            .map(|(a, y)| a * y)
            .sum();
        let expected_mf = m0 * (-DECAY * case.duration()).exp();
        let traj_mass_rel_err = (mf - expected_mf).abs() / expected_mf.abs().max(1e-30);
        rows.push(json!({
            "case_id": case_id,
            "operator_mass_sum": pure_mass_sum,
            "rayleigh_quotient": pure_rayleigh,
            "max_stage_mass_defect": sep_report.max_mass_defect,
            "separable_corrections": sep_report.corrections,
            "m0": m0,
            "mf": mf,
            "expected_mf": expected_mf,
            "trajectory_mass_rel_error": traj_mass_rel_err,
        }));
    }

    let mut dirichlet_rows = Vec::new();
    for case_id in ["E2", "E3"] {
        let case = Arc::new(TrainingCase::from_id(case_id));
        let rhs_calls = Arc::new(AtomicU64::new(0));
        let jvp_calls = Arc::new(AtomicU64::new(0));
        let problem = build_problem(&case, true, None, &rhs_calls, &jvp_calls);
        let opts = Options {
            rtol: 1.0e-7,
            atol: Atol::Scalar(1.0e-10),
            h0: 1.0e-6,
            max_steps: 10_000,
            ..Options::default()
        };
        let sol = Rodas5p::solve(&problem, (0.0, case.duration()), case.y0(), &opts)
            .expect("dirichlet solve");
        let norm0 = safe_l2(case.y0());
        let normf = safe_l2(sol.final_state().unwrap());
        dirichlet_rows.push(json!({
            "case_id": case_id,
            "norm_y0": norm0,
            "norm_yf": normf,
            "decayed": normf < norm0,
        }));
    }

    json!({
        "schema": "vigilode-dual-a2-physics-check-v1",
        "conservative_separable": rows,
        "dirichlet_decay": dirichlet_rows,
    })
}

fn cmd_stage_econ() -> Value {
    let rep_cases = [
        "E2",
        "W2",
        "R3",
        "E3",
        "S03_C1",
        "S03_D1",
        "PER_E2",
        "PER_W2",
        "SPH_16x32_E",
        "SPH_16x32_V",
        "SPH_32x64_E",
        "SPH_32x64_V",
    ];
    let gamma = rodas5p_coefficients().map(|c| c.gamma).unwrap_or(0.25);
    let mut rows = Vec::new();
    for case_id in rep_cases {
        let case = Arc::new(TrainingCase::from_id(case_id));
        let n = case.n();
        let pat = case.pattern();
        let rhs_calls = Arc::new(AtomicU64::new(0));
        let jvp_calls = Arc::new(AtomicU64::new(0));
        let ode = build_ode_problem(&case, &rhs_calls, &jvp_calls);

        let sym_t0 = Instant::now();
        let rows_vec: Vec<Vec<usize>> = (0..n).map(|i| pat.row(i).to_vec()).collect();
        let client_pat = ClientPattern::from_rows(n, &rows_vec).unwrap();
        let mut sparse_client =
            SparseLuStageClient::with_path(&client_pat, SparseLuPath::FlopThreshold).unwrap();
        let csc_cpr_symbolic_ns = sym_t0.elapsed().as_nanos() as u64;

        let mut ctrs = WorkCounters::default();
        let lin_t0 = Instant::now();
        sparse_client
            .linearize(&ode, 0.0, case.y0(), &mut ctrs)
            .unwrap();
        let linearize_jvp_ns = lin_t0.elapsed().as_nanos() as u64;

        let z_rep = 1.0 / (0.05 * case.duration() * gamma);
        let fac_t0 = Instant::now();
        sparse_client.factor(z_rep, &mut ctrs).unwrap();
        let numeric_factor_ns = fac_t0.elapsed().as_nanos() as u64;

        let mut rhs_buf = vec![0.0; n];
        case.rhs(case.y0(), &mut rhs_buf);
        let tri_t0 = Instant::now();
        sparse_client
            .solve_in_place(&mut rhs_buf, &mut ctrs)
            .unwrap();
        let tri_solve_ns = tri_t0.elapsed().as_nanos() as u64;

        let rst_t0 = Instant::now();
        sparse_client.reset_numeric_state();
        let reset_numeric_ns = rst_t0.elapsed().as_nanos() as u64;

        let separable_paired_solve_ns = if case.has_separable_direct() {
            let st = case.separable_stages(BoxTransform::PairedReal).unwrap();
            let mut solver = st.stage_solver(z_rep).unwrap();
            let mut b = vec![0.0; n];
            case.rhs(case.y0(), &mut b);
            let t0 = Instant::now();
            solver(&mut b).unwrap();
            Some(t0.elapsed().as_nanos() as u64)
        } else {
            None
        };

        let separable_complex_solve_ns = if matches!(&*case, TrainingCase::Box(b) if b.periodic) {
            let st = case.separable_stages(BoxTransform::Complex).unwrap();
            let mut solver = st.stage_solver(z_rep).unwrap();
            let mut b = vec![0.0; n];
            case.rhs(case.y0(), &mut b);
            let t0 = Instant::now();
            solver(&mut b).unwrap();
            Some(t0.elapsed().as_nanos() as u64)
        } else {
            None
        };

        let longitude_pc_apply_ns = if let TrainingCase::Sphere(_) = &*case {
            let mut pc = case.longitude_stage_preconditioner().unwrap();
            pc.prepare(z_rep).unwrap();
            let mut b = vec![0.0; n];
            case.rhs(case.y0(), &mut b);
            let t0 = Instant::now();
            pc.apply(&mut b).unwrap();
            Some(t0.elapsed().as_nanos() as u64)
        } else {
            None
        };

        let mut ws =
            Rodas5pMfFastWorkspace::new(&ode, &RoutingOptions::default().matrix_free).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
            .unwrap();
        ws.set_stage_preconditioner(Some(case.preconditioner().operator()))
            .unwrap();
        let h0 = 1.0e-6;
        let mut probe_ctrs = WorkCounters::default();
        let pr_t0 = Instant::now();
        let rcpt = ws
            .probe_stage0_reusable(&ode, 0.0, case.y0(), h0, &mut probe_ctrs)
            .unwrap();
        let stage0_probe_ns = pr_t0.elapsed().as_nanos() as u64;
        let z0 = 1.0 / (h0 * gamma);
        let h_rep = 0.05 * case.duration();
        rows.push(json!({
            "case_id": case_id,
            "geometry": case.geometry_label(),
            "n": n,
            "colours": sparse_client.colours(),
            "stored_entries": sparse_client.stored_entries(),
            "symbolic_report": sparse_client.symbolic_report(),
            "sparse_retained_bytes": sparse_client.retained_bytes(),
            "csc_cpr_symbolic_ns": csc_cpr_symbolic_ns,
            "reset_numeric_ns": reset_numeric_ns,
            "linearize_jvp_ns": linearize_jvp_ns,
            "numeric_factor_ns": numeric_factor_ns,
            "tri_solve_ns": tri_solve_ns,
            "separable_paired_solve_ns": separable_paired_solve_ns,
            "separable_complex_solve_ns": separable_complex_solve_ns,
            "longitude_pc_apply_ns": longitude_pc_apply_ns,
            "stage0_probe_ns": stage0_probe_ns,
            "stage0_probe_receipt": {
                "h0": h0,
                "z0": z0,
                "b0_norm": rcpt.b0_norm,
                "r0_norm": rcpt.r0_norm,
                "rel_defect": rcpt.rel_defect,
                "effective_defect_rate": rcpt.rel_defect / (h0 * gamma),
                "extrapolated_defect_h_rep": rcpt.rel_defect * (h_rep / h0),
                "stage0_satisfied": rcpt.stage0_satisfied,
                "retained_bytes": rcpt.retained_bytes,
            },
        }));
    }
    json!({
        "schema": "vigilode-dual-a2-stage-econ-v1",
        "timing_authority": "diagnostic_only",
        "cases": rows,
    })
}

fn cmd_run_case(args: &[String]) -> Value {
    let mut case_id: Option<String> = None;
    let mut arm_str: Option<String> = None;
    let mut rtol: f64 = 1.0e-6;
    let mut atol_opt: Option<f64> = None;
    let mut warmups: usize = 1;
    let mut blocks: usize = 5;
    let mut alloc_audit = false;
    let mut cold = false;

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
            "--warmups" => {
                idx += 1;
                warmups = args[idx].parse().expect("valid warmups");
            }
            "--blocks" => {
                idx += 1;
                blocks = args[idx].parse().expect("valid blocks");
            }
            "--alloc-audit" => alloc_audit = true,
            "--cold" => cold = true,
            other => panic!("unknown run-case flag: {other}"),
        }
        idx += 1;
    }

    let case = Arc::new(TrainingCase::from_id(
        case_id.as_deref().expect("--case required"),
    ));
    let arm =
        A2BackendArm::from_str(arm_str.as_deref().expect("--arm required")).expect("valid A2 arm");
    let atol = atol_opt.unwrap_or(1.0e-3 * rtol);
    let shared_pat = case.pattern();
    let mut sparse_cache: Option<PreparedSparseCache> = None;

    // Warm up prepared symbolic cache once before warmups/blocks unless --cold is requested
    let mut initial_setup_ns: Option<u64> = None;
    let mut initial_retained_bytes: Option<usize> = None;
    if !cold
        && matches!(
            arm,
            A2BackendArm::SparseLuSymReuse
                | A2BackendArm::VerifiedCurrentSparse
                | A2BackendArm::A2Cand1SymReuseSep
                | A2BackendArm::A2Cand2SymReuseSepStage0Probe
        )
        && matches!(
            arm,
            A2BackendArm::SparseLuSymReuse | A2BackendArm::VerifiedCurrentSparse
        )
    {
        let c = PreparedSparseCache::new(&shared_pat, SparseLuPath::FlopThreshold)
            .expect("valid sparse cache");
        initial_setup_ns = Some(c.prepare_ns());
        initial_retained_bytes = Some(c.retained_bytes());
        sparse_cache = Some(c);
    }

    for _ in 0..warmups {
        let _ = execute_arm_once(&case, arm, rtol, atol, cold, &shared_pat, &mut sparse_cache);
    }

    let mut wall_ns_samples = Vec::with_capacity(blocks);
    let mut cpu_ns_samples = Vec::with_capacity(blocks);
    let mut last_out = Value::Null;
    for _ in 0..blocks.max(1) {
        let w0 = Instant::now();
        let c0 = process_cpu_ns();
        let out = execute_arm_once(&case, arm, rtol, atol, cold, &shared_pat, &mut sparse_cache);
        let wall_ns = w0.elapsed().as_nanos() as u64;
        let cpu_ns = process_cpu_ns().saturating_sub(c0);
        wall_ns_samples.push(wall_ns);
        cpu_ns_samples.push(cpu_ns);
        last_out = out;
    }

    let alloc_audit_json = if alloc_audit {
        let (_out, stats) = with_alloc_tracking(true, || {
            execute_arm_once(&case, arm, rtol, atol, cold, &shared_pat, &mut sparse_cache)
        });
        stats
    } else {
        Value::Null
    };

    json!({
        "schema": "vigilode-dual-a2-run-case-v1",
        "timing_authority": "diagnostic_only",
        "case": case.id(),
        "geometry": case.geometry_label(),
        "n": case.n(),
        "arm": arm.as_str(),
        "rtol": rtol,
        "atol": atol,
        "cold": cold,
        "warmups": warmups,
        "blocks": blocks,
        "initial_setup_ns": initial_setup_ns,
        "initial_retained_bytes": initial_retained_bytes,
        "status": last_out["status"],
        "success": last_out["success"],
        "final_state": last_out["final_state"],
        "wall_ns_samples": wall_ns_samples,
        "cpu_ns_samples": cpu_ns_samples,
        "work": last_out["work"],
        "attempts": last_out["attempts"],
        "accepted_steps": last_out["accepted_steps"],
        "rejected_steps": last_out["rejected_steps"],
        "driver": last_out["driver"],
        "decision": last_out["decision"],
        "probe_stats": last_out["probe_stats"],
        "verified_sparse_stats": last_out["verified_sparse_stats"],
        "separable_report": last_out["separable_report"],
        "typed_failure": last_out["typed_failure"],
        "alloc_audit": alloc_audit_json,
        "peak_rss_kb": peak_rss_kb(),
    })
}

fn parse_arm_rtol_spec(spec: &str) -> (A2BackendArm, f64) {
    let (arm_s, rtol_s) = spec
        .split_once(':')
        .or_else(|| spec.split_once('='))
        .expect("arm:rtol pair");
    let arm = A2BackendArm::from_str(arm_s).expect("valid A2 arm");
    let rtol: f64 = rtol_s.parse().expect("valid rtol");
    (arm, rtol)
}

fn cmd_bench(args: &[String]) -> Value {
    assert!(
        args.len() >= 4,
        "usage: bench <CASE_ID> <WARMUPS> <BLOCKS> <arm1:rtol1> [<arm2:rtol2> ...]"
    );
    let case = Arc::new(TrainingCase::from_id(&args[0]));
    let warmups: usize = args[1].parse().expect("valid warmups");
    let blocks: usize = args[2].parse().expect("valid blocks");
    let pairs: Vec<(A2BackendArm, f64)> =
        args[3..].iter().map(|s| parse_arm_rtol_spec(s)).collect();
    let shared_pat = case.pattern();
    let k = pairs.len();

    let mut caches: Vec<Option<PreparedSparseCache>> = pairs
        .iter()
        .map(|&(arm, _)| {
            if matches!(
                arm,
                A2BackendArm::SparseLuSymReuse | A2BackendArm::VerifiedCurrentSparse
            ) {
                Some(
                    PreparedSparseCache::new(&shared_pat, SparseLuPath::FlopThreshold)
                        .expect("valid sparse cache"),
                )
            } else {
                None
            }
        })
        .collect();

    // Warmup all arms in interleaved order to stabilize CPU frequency and caches.
    for _ in 0..warmups {
        for idx in 0..k {
            let (arm, rtol) = pairs[idx];
            let atol = 1.0e-3 * rtol;
            let _ = execute_arm_once(&case, arm, rtol, atol, false, &shared_pat, &mut caches[idx]);
        }
    }

    let mut wall_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut cpu_samples: Vec<Vec<u64>> = vec![Vec::with_capacity(blocks); k];
    let mut last_outs: Vec<Value> = vec![Value::Null; k];
    let mut block_orders: Vec<Vec<String>> = Vec::with_capacity(blocks);

    for b in 0..blocks.max(1) {
        let mut order = Vec::with_capacity(k);
        for offset in 0..k {
            let idx = (b + offset) % k;
            let (arm, rtol) = pairs[idx];
            let atol = 1.0e-3 * rtol;
            order.push(arm.as_str().to_string());
            let w0 = Instant::now();
            let c0 = process_cpu_ns();
            let out =
                execute_arm_once(&case, arm, rtol, atol, false, &shared_pat, &mut caches[idx]);
            let wall_ns = w0.elapsed().as_nanos() as u64;
            let cpu_ns = process_cpu_ns().saturating_sub(c0);
            assert_eq!(
                out["success"].as_bool(),
                Some(true),
                "interleaved bench block failed for {} on {}: {}",
                arm.as_str(),
                case.id(),
                out
            );
            wall_samples[idx].push(wall_ns);
            cpu_samples[idx].push(cpu_ns);
            last_outs[idx] = out;
        }
        block_orders.push(order);
    }

    let mut arms_map = serde_json::Map::new();
    for idx in 0..k {
        let (arm, rtol) = pairs[idx];
        let atol = 1.0e-3 * rtol;
        let (_out, alloc_stats) = with_alloc_tracking(true, || {
            execute_arm_once(&case, arm, rtol, atol, false, &shared_pat, &mut caches[idx])
        });
        let last = &last_outs[idx];
        arms_map.insert(
            arm.as_str().to_string(),
            json!({
                "arm": arm.as_str(),
                "rtol": rtol,
                "atol": atol,
                "status": last["status"],
                "success": last["success"],
                "wall_ns_samples": wall_samples[idx],
                "cpu_ns_samples": cpu_samples[idx],
                "work": last["work"],
                "attempts": last["attempts"],
                "accepted_steps": last["accepted_steps"],
                "rejected_steps": last["rejected_steps"],
                "driver": last["driver"],
                "decision": last["decision"],
                "probe_stats": last["probe_stats"],
                "verified_sparse_stats": last["verified_sparse_stats"],
                "separable_report": last["separable_report"],
                "alloc_audit": alloc_stats,
                "peak_rss_kb": peak_rss_kb(),
            }),
        );
    }

    json!({
        "schema": "vigilode-dual-a2-bench-v1",
        "timing_authority": "diagnostic_only",
        "case": case.id(),
        "geometry": case.geometry_label(),
        "n": case.n(),
        "warmups": warmups,
        "blocks": blocks,
        "block_orders": block_orders,
        "arms": arms_map,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        !args.is_empty(),
        "subcommand required: source|physics-check|stage-econ|run-case|bench"
    );
    match args[0].as_str() {
        "source" => {
            assert_eq!(args.len(), 2, "usage: source <CASE_ID>");
            let case = TrainingCase::from_id(&args[1]);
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
            println!(
                "{}",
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
            );
        }
        "physics-check" => println!("{}", cmd_physics_check()),
        "stage-econ" => println!("{}", cmd_stage_econ()),
        "run-case" => println!("{}", cmd_run_case(&args[1..])),
        "bench" => println!("{}", cmd_bench(&args[1..])),
        other => panic!("unknown subcommand: {other}"),
    }
}
