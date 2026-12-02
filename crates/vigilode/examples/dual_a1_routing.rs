//! Track A1 opt-in routing and cost-abstention runner on the 18 non-holdout training cases.
//! Does not alter any default solver, `Rodas5p::solve`, `VigilODE::solve`, or `MethodRegistry`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace,
    RoutingOptions,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use vigilode::WorkRecord;
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::{
    A1Arm, A1CostModel, A1Declaration, A1FillFeature, A1Geometry, A1PolicyKind, A1ProbeInput,
    A1ProbeMode, extract_features,
};
use vigilode::spatial::{DiffusionGrid, SeparablePreconditioner};
use vigilode::{
    Atol, CallbackError, DriverWork, Jacobian, Options, Problem, Rodas5p, Solution, SolveError,
    SparseLuPath, VigilODE,
};

// ---------------------------------------------------------------------------
// Allocation tracking (gated off during pure timed blocks)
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
// Linux CPU clock and peak RSS (VmHWM) without external crates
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

fn peak_rss_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 18 Non-Holdout Training Cases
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
            // 8 S04 Dirichlet cases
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
            // 4 S03 Dirichlet discriminators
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
            // 2 Non-holdout Periodic Cartesian cases
            "PER_E2" => Self::Box(BoxModel::new(id, vec![24, 32], 1.0, 0.03, 0.2, 0.0, true)),
            "PER_W2" => Self::Box(BoxModel::new(id, vec![24, 32], 2.0, 0.03, 0.2, 2.0, true)),
            // 4 Non-holdout Sphere training cases
            "SPH_16x32_E" => Self::Sphere(SphereModel::new(id, 16, 32, 1.0, 0.03, 0.2, 0.0)),
            "SPH_16x32_V" => Self::Sphere(SphereModel::new(id, 16, 32, 2.0, 0.03, 0.2, 1.0)),
            "SPH_32x64_E" => Self::Sphere(SphereModel::new(id, 32, 64, 1.0, 0.03, 0.2, 0.0)),
            "SPH_32x64_V" => Self::Sphere(SphereModel::new(id, 32, 64, 2.0, 0.03, 0.2, 1.0)),
            other => panic!("unsupported A1 non-holdout case id: {other}"),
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
            has_separable_direct: false,
            declared_contrast: Some(self.k()),
            declared_q_scale: Some(self.q_scale()),
            representative_h: 0.05 * duration,
            t_span_len: duration,
        }
    }
}

fn parse_policy(name: &str) -> Option<A1PolicyKind> {
    match name {
        "simple_structural" => Some(A1PolicyKind::SimpleStructural),
        "a1_cand1_symbolic" => Some(A1PolicyKind::CostAbstention {
            fill_feature: A1FillFeature::ActualSymbolic,
            probe: A1ProbeMode::OneReusableStage,
            margin: 0.15,
        }),
        "a1_cand2_separator" => Some(A1PolicyKind::CostAbstention {
            fill_feature: A1FillFeature::Separator,
            probe: A1ProbeMode::OneReusableStage,
            margin: 0.15,
        }),
        _ => None,
    }
}

struct WorkFields {
    rhs_calls: u64,
    jvp_calls: u64,
    jacobian_builds: u64,
    direct_factorizations: u64,
    direct_solve_calls: u64,
    linear_iterations: u64,
    preconditioner_apps: u64,
    linear_solve_failures: u64,
    ft_calls: u64,
}

impl From<&WorkCounters> for WorkFields {
    fn from(c: &WorkCounters) -> Self {
        Self {
            rhs_calls: c.rhs_calls,
            jvp_calls: c.jvp_calls,
            jacobian_builds: c.jacobian_builds,
            direct_factorizations: c.direct_factorizations,
            direct_solve_calls: c.direct_solve_calls,
            linear_iterations: c.linear_iterations,
            preconditioner_apps: c.preconditioner_apps,
            linear_solve_failures: c.linear_solve_failures,
            ft_calls: c.ft_calls,
        }
    }
}

impl From<&WorkRecord> for WorkFields {
    fn from(c: &WorkRecord) -> Self {
        Self {
            rhs_calls: c.rhs_calls,
            jvp_calls: c.jvp_calls,
            jacobian_builds: c.jacobian_builds,
            direct_factorizations: c.direct_factorizations,
            direct_solve_calls: c.direct_solve_calls,
            linear_iterations: c.linear_iterations,
            preconditioner_apps: c.preconditioner_apps,
            linear_solve_failures: c.linear_solve_failures,
            ft_calls: c.ft_calls,
        }
    }
}

fn counters_json(
    c: WorkFields,
    actual_rhs: u64,
    actual_jvp: u64,
    probe_rhs: u64,
    probe_jvp: u64,
    probe_pc: u64,
) -> Value {
    json!({
        "rhs_calls": c.rhs_calls,
        "jvp_calls": c.jvp_calls,
        "actual_rhs_calls": actual_rhs,
        "actual_jvp_calls": actual_jvp,
        "probe_rhs_calls": probe_rhs,
        "probe_jvp_calls": probe_jvp,
        "probe_pc_apps": probe_pc,
        "jacobian_builds": c.jacobian_builds,
        "direct_factorizations": c.direct_factorizations,
        "direct_solve_calls": c.direct_solve_calls,
        "linear_iterations": c.linear_iterations,
        "preconditioner_apps": c.preconditioner_apps,
        "linear_solve_failures": c.linear_solve_failures,
        "ft_calls": c.ft_calls,
    })
}

fn run_arm_or_policy(
    case: &Arc<TrainingCase>,
    arm_or_policy: &str,
    rtol: f64,
    track_alloc: bool,
) -> Value {
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));

    let wall_t0 = Instant::now();
    let cpu_t0 = process_cpu_ns();

    let (inner, alloc) = with_alloc_tracking(track_alloc, || {
        let mut feature_ns = 0u64;
        let mut chosen_arm_str = arm_or_policy.to_string();
        let mut abstained = false;
        let mut probe_rhs = 0u64;
        let mut probe_jvp = 0u64;
        let mut probe_pc = 0u64;
        let mut decision_json = Value::Null;

        // Pattern and preconditioner are problem declarations already held by the caller,
        // or constructed inside the timed policy dispatch when needed.
        let (effective_arm, prebuilt_pat, prebuilt_pc) = if let Some(policy) =
            parse_policy(arm_or_policy)
        {
            let feat_t0 = Instant::now();
            let pat = case.pattern();
            let decl = case.declaration(&pat);
            let (fill_feature, probe_mode) = match policy {
                A1PolicyKind::SimpleStructural => (A1FillFeature::Separator, A1ProbeMode::None),
                A1PolicyKind::CostAbstention {
                    fill_feature,
                    probe,
                    ..
                } => (fill_feature, probe),
            };
            let pc = if probe_mode == A1ProbeMode::OneReusableStage {
                Some(case.preconditioner())
            } else {
                None
            };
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
            let probe_input = if probe_mode == A1ProbeMode::OneReusableStage {
                Some(A1ProbeInput {
                    t0: 0.0,
                    y0: case.y0(),
                    rhs: &rhs_cb,
                    jvp: Some(&jvp_cb),
                    pc: pc.as_ref(),
                })
            } else {
                None
            };
            let feat = extract_features(&decl, fill_feature, probe_mode, probe_input)
                .expect("valid training case declaration");
            probe_rhs = feat.probe_rhs_calls;
            probe_jvp = feat.probe_jvp_calls;
            probe_pc = feat.probe_pc_apps;
            let decision = A1CostModel::default().decide(policy, &decl, &feat);
            feature_ns = feat_t0.elapsed().as_nanos() as u64;
            chosen_arm_str = decision.chosen_arm.as_str().to_string();
            abstained = decision.abstained;
            decision_json = json!({
                "chosen_arm": chosen_arm_str,
                "baseline_arm": decision.baseline_arm.as_str(),
                "abstained": abstained,
                "probe_rho_sep": feat.probe_rho_sep,
                "probe_cost_us": decision.probe_cost_us,
                "margin_used": decision.margin_used,
            });
            let arm_key = match decision.chosen_arm {
                A1Arm::Rc2Banded | A1Arm::Abstain => "rc2_banded",
                A1Arm::SparseLu => "sparse_lu",
                A1Arm::P2 => "p2",
                A1Arm::PcReuse => "pc_reuse",
                A1Arm::S04Dc1 => "s04_dc1",
                A1Arm::SeparableDirect => panic!("separable_direct not enabled in A1"),
            };
            (arm_key, Some(pat), pc)
        } else {
            (arm_or_policy, None, None)
        };

        let n = case.n();
        let duration = case.duration();
        let span = (0.0, duration);
        let y0 = case.y0();

        let solve_res = match effective_arm {
            "rc2_banded" | "sparse_lu" | "p2" => {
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
                let problem = match effective_arm {
                    "rc2_banded" | "sparse_lu" => {
                        let pat = prebuilt_pat.unwrap_or_else(|| case.pattern());
                        base.jacobian(Jacobian::sparse_jvp(pat, jvp_fn))
                    }
                    _ => base.jacobian(Jacobian::jvp(jvp_fn)),
                };
                let opts = Options {
                    rtol,
                    atol: Atol::Scalar(1.0e-3 * rtol),
                    h0: 1.0e-6,
                    max_steps: 10_000,
                    ..Options::default()
                };
                let sol: Result<Solution, SolveError> = match effective_arm {
                    "rc2_banded" => Rodas5p::solve(&problem, span, y0, &opts),
                    "sparse_lu" => VigilODE::solve_sparse(
                        &problem,
                        span,
                        y0,
                        &opts,
                        SparseLuPath::FlopThreshold,
                    ),
                    "p2" => VigilODE::solve_matrix_free(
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
                match sol {
                    Ok(s) => {
                        let end_t = s.t.last().copied();
                        let ok = s.is_success()
                            && end_t == Some(duration)
                            && s.final_state()
                                .is_some_and(|y| y.iter().all(|v| v.is_finite()));
                        let work = counters_json(
                            (&s.stats.counters).into(),
                            actual_rhs,
                            actual_jvp,
                            probe_rhs,
                            probe_jvp,
                            probe_pc,
                        );
                        let sparse_info = match &s.stats.driver_work {
                            DriverWork::SparseClient {
                                colours,
                                stored_entries,
                                lu_path,
                                client,
                                jacobian_reuses,
                            } => Some(json!({
                                "colours": colours,
                                "stored_entries": stored_entries,
                                "lu_path": format!("{lu_path:?}"),
                                "client": client,
                                "jacobian_reuses": jacobian_reuses,
                            })),
                            _ => None,
                        };
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "end_t": end_t,
                            "endpoint": s.final_state(),
                            "attempts": s.stats.attempts,
                            "accepted_steps": s.stats.accepted_steps,
                            "rejected_steps": s.stats.rejected_steps,
                            "driver": s.stats.route.driver_id,
                            "sparse_info": sparse_info,
                            "work": work,
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                        "work": counters_json(
                            (&WorkCounters::default()).into(),
                            actual_rhs,
                            actual_jvp,
                            probe_rhs,
                            probe_jvp,
                            probe_pc,
                        ),
                    }),
                }
            }
            "pc_reuse" | "s04_dc1" => {
                let c_r = case.clone();
                let c_j = case.clone();
                let rc = rhs_calls.clone();
                let jc = jvp_calls.clone();
                let ode = OdeProblem::new(
                    "a1-routing-mf-preconditioned",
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
                .unwrap();
                let pc = prebuilt_pc.unwrap_or_else(|| case.preconditioner());
                let mut ws =
                    Rodas5pMfFastWorkspace::new(&ode, &RoutingOptions::default().matrix_free)
                        .unwrap();
                ws.set_gmres_into(true);
                ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                    .unwrap();
                ws.set_stage_preconditioner(Some(pc.operator())).unwrap();
                ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
                ws.set_defect_corrections(if effective_arm == "s04_dc1" { 1 } else { 0 })
                    .unwrap();
                let adaptive = AdaptiveStepConfig {
                    atol: 1.0e-3 * rtol,
                    rtol,
                    initial_step: 1.0e-6,
                    max_attempts: 10_000,
                    ..Default::default()
                };
                let schedule = OutputSchedule::new(vec![0.0, duration]).unwrap();
                let res = ws.integrate_observed(&ode, span, y0, &adaptive, &schedule);
                let actual_rhs = rhs_calls.load(Ordering::Relaxed);
                let actual_jvp = jvp_calls.load(Ordering::Relaxed);
                match res {
                    Ok(s) => {
                        let end_t = s.observed.t.last().copied();
                        let ok = s.observed.success
                            && end_t == Some(duration)
                            && s.observed
                                .y
                                .last()
                                .is_some_and(|y| y.iter().all(|v| v.is_finite()));
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "end_t": end_t,
                            "endpoint": s.observed.y.last(),
                            "attempts": s.attempts,
                            "accepted_steps": s.accepted_steps,
                            "rejected_steps": s.rejected_steps,
                            "driver": s.driver,
                            "work": counters_json(
                                (&s.observed.counters).into(),
                                actual_rhs,
                                actual_jvp,
                                probe_rhs,
                                probe_jvp,
                                probe_pc,
                            ),
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                        "work": counters_json(
                            (&WorkCounters::default()).into(),
                            actual_rhs,
                            actual_jvp,
                            probe_rhs,
                            probe_jvp,
                            probe_pc,
                        ),
                    }),
                }
            }
            other => panic!("unsupported A1 solve arm: {other}"),
        };

        (
            feature_ns,
            chosen_arm_str,
            abstained,
            decision_json,
            solve_res,
        )
    });

    let wall_ns = wall_t0.elapsed().as_nanos() as u64;
    let cpu_ns = process_cpu_ns().saturating_sub(cpu_t0);
    let (feature_ns, chosen_arm, abstained, decision_json, solve_res) = inner;

    json!({
        "case": case.id(),
        "arm": arm_or_policy,
        "rtol": rtol,
        "status": solve_res["status"],
        "success": solve_res["success"],
        "endpoint": solve_res["endpoint"],
        "chosen_arm": chosen_arm,
        "abstained": abstained,
        "wall_ns": wall_ns,
        "cpu_ns": cpu_ns,
        "feature_ns": feature_ns,
        "actual_rhs_calls": rhs_calls.load(Ordering::Relaxed),
        "actual_jvp_calls": jvp_calls.load(Ordering::Relaxed),
        "work": solve_res["work"],
        "attempts": solve_res["attempts"],
        "accepted_steps": solve_res["accepted_steps"],
        "rejected_steps": solve_res["rejected_steps"],
        "driver": solve_res["driver"],
        "decision": decision_json,
        "alloc": alloc,
        "peak_rss_bytes": peak_rss_bytes(),
    })
}

fn run_extract(case: &TrainingCase, policy_name: &str) -> Value {
    let policy =
        parse_policy(policy_name).unwrap_or_else(|| panic!("unknown A1 policy: {policy_name}"));
    let t0 = Instant::now();
    let cpu0 = process_cpu_ns();
    let pat = case.pattern();
    let pc = case.preconditioner();
    let decl = case.declaration(&pat);
    let (fill_feature, probe_mode) = match policy {
        A1PolicyKind::SimpleStructural => (A1FillFeature::Separator, A1ProbeMode::None),
        A1PolicyKind::CostAbstention {
            fill_feature,
            probe,
            ..
        } => (fill_feature, probe),
    };
    let rhs_cb = |_: f64, y: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
        case.rhs(y, out);
        Ok(())
    };
    let jvp_cb = |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
        case.jvp(y, v, out);
        Ok(())
    };
    let probe_input = if probe_mode == A1ProbeMode::OneReusableStage {
        Some(A1ProbeInput {
            t0: 0.0,
            y0: case.y0(),
            rhs: &rhs_cb,
            jvp: Some(&jvp_cb),
            pc: Some(&pc),
        })
    } else {
        None
    };
    let features =
        extract_features(&decl, fill_feature, probe_mode, probe_input).expect("feature extraction");
    let decision = A1CostModel::default().decide(policy, &decl, &features);
    let wall_ns = t0.elapsed().as_nanos() as u64;
    let cpu_ns = process_cpu_ns().saturating_sub(cpu0);
    json!({
        "case_id": case.id(),
        "policy": policy_name,
        "geometry": case.geometry_label(),
        "shape": case.shape(),
        "n": case.n(),
        "wall_ns": wall_ns,
        "cpu_ns": cpu_ns,
        "features": features,
        "decision": decision,
    })
}

fn parse_bench_pair(token: &str) -> (String, f64) {
    let (arm, rtol_str) = token
        .split_once(':')
        .or_else(|| token.split_once('='))
        .expect("expected <arm:rtol>");
    let rtol: f64 = rtol_str.parse().expect("valid rtol float");
    (arm.to_string(), rtol)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        !args.is_empty(),
        "subcommand required: source|extract|solve|bench"
    );
    match args[0].as_str() {
        "source" => {
            assert_eq!(args.len(), 2, "usage: source <case_id>");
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
        "extract" => {
            assert_eq!(args.len(), 3, "usage: extract <case_id> <policy>");
            let case = TrainingCase::from_id(&args[1]);
            println!("{}", run_extract(&case, &args[2]));
        }
        "solve" => {
            assert!(
                args.len() == 4 || args.len() == 5,
                "usage: solve <case_id> <arm> <rtol> [--track-alloc]"
            );
            let track_alloc = args.get(4).is_some_and(|s| s == "--track-alloc");
            if args.len() == 5 {
                assert!(track_alloc, "unknown flag: {}", args[4]);
            }
            let case = Arc::new(TrainingCase::from_id(&args[1]));
            let rtol: f64 = args[3].parse().expect("valid rtol");
            println!("{}", run_arm_or_policy(&case, &args[2], rtol, track_alloc));
        }
        "bench" => {
            assert!(
                args.len() >= 5,
                "usage: bench <case_id> <warmups> <blocks> <arm1:rtol1> [<arm2:rtol2> ...]"
            );
            let case = Arc::new(TrainingCase::from_id(&args[1]));
            let warmups: usize = args[2].parse().expect("valid warmups");
            let blocks: usize = args[3].parse().expect("valid blocks");
            let pairs: Vec<(String, f64)> = args[4..].iter().map(|t| parse_bench_pair(t)).collect();
            for _ in 0..warmups {
                for (arm, rtol) in &pairs {
                    let _ = run_arm_or_policy(&case, arm, *rtol, false);
                }
            }
            let k = pairs.len();
            let mut block_rows = Vec::with_capacity(blocks);
            for b in 0..blocks {
                let mut order = Vec::with_capacity(k);
                let mut wall_map = serde_json::Map::new();
                let mut cpu_map = serde_json::Map::new();
                let mut feature_map = serde_json::Map::new();
                let mut chosen_map = serde_json::Map::new();
                let mut work_map = serde_json::Map::new();
                for offset in 0..k {
                    let (arm, rtol) = &pairs[(b + offset) % k];
                    order.push(arm.clone());
                    let r = run_arm_or_policy(&case, arm, *rtol, false);
                    assert_eq!(
                        r["success"].as_bool(),
                        Some(true),
                        "warm bench block failed for {arm}: {r}"
                    );
                    wall_map.insert(arm.clone(), r["wall_ns"].clone());
                    cpu_map.insert(arm.clone(), r["cpu_ns"].clone());
                    feature_map.insert(arm.clone(), r["feature_ns"].clone());
                    chosen_map.insert(arm.clone(), r["chosen_arm"].clone());
                    work_map.insert(arm.clone(), r["work"].clone());
                }
                block_rows.push(json!({
                    "block": b,
                    "order": order,
                    "wall_ns": wall_map,
                    "cpu_ns": cpu_map,
                    "feature_ns": feature_map,
                    "chosen_arm": chosen_map,
                    "work": work_map,
                }));
            }
            println!(
                "{}",
                json!({
                    "case_id": case.id(),
                    "geometry": case.geometry_label(),
                    "shape": case.shape(),
                    "n": case.n(),
                    "warmups": warmups,
                    "blocks": block_rows,
                    "peak_rss_bytes": peak_rss_bytes(),
                })
            );
        }
        other => panic!("unknown subcommand: {other}"),
    }
}
