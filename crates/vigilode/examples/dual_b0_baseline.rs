//! B0 read-only common work-precision baseline and contract verification wrapper.
//! Does not mutate any solver source, defaults, or routing policies.

use rodas5p_core::{
    CoreResult, LinearMethod, LinearSolverConfig, PreconditionerKind, WorkCounters,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace,
    RoutedRun, RoutingOptions, integrate_rodas5p_routed_observed_with_options,
    integrate_sequential_matrix_free_adaptive_observed,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    f64::consts::{PI, TAU},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::{DiffusionGrid, SeparablePreconditioner, SpatialRows};
use vigilode::{
    Atol, CallbackError, DriverWork, Jacobian, Options, Problem, Rodas5p, Solution, SolveError,
    SparseLuPath, Unsupported, VigilODE,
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
// S04 Cartesian Dirichlet-Logistic grid (exact source match to structured_routing_s04.rs)
// ---------------------------------------------------------------------------

const DECAY: f64 = 0.5;

#[derive(Clone)]
struct S04Grid {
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

impl S04Grid {
    fn from_s04_id(id: &str) -> Self {
        match id {
            "E2" => Self::new(id, vec![28, 36], 1.0, 0.03, 0.2, 0.0, false),
            "W2" => Self::new(id, vec![28, 36], 1.05, 0.03, 0.2, 1.0, false),
            "E3" => Self::new(id, vec![10, 12, 14], 1.0, 0.03, 0.2, 0.0, false),
            "R3" => Self::new(id, vec![10, 12, 14], 1.0, 0.015, 0.1, 32.0, false),
            other => panic!("unsupported B0 S04 pilot id: {other}"),
        }
    }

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
        let rows = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut cols: Vec<usize> = row.iter().map(|v| v.0).collect();
                cols.push(i);
                cols.sort_unstable();
                cols
            })
            .collect::<Vec<_>>();
        SparsityPattern::from_rows(self.n, &rows).expect("valid pattern")
    }

    fn potential_mean(&self) -> f64 {
        let sum: f64 = (0..self.n)
            .map(|i| -self.q[i] * (1.0 - 2.0 * self.y0[i]))
            .sum();
        sum / self.n as f64
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        assert!(!self.periodic, "S04 preconditioner is Dirichlet box");
        let h: Vec<f64> = self.shape.iter().map(|&m| 1.0 / (m + 1) as f64).collect();
        let rate = -DECAY - self.potential_mean();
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

// ---------------------------------------------------------------------------
// Sphere variable-contrast operator (CORPUS.json A_holdout sphere contract)
// ---------------------------------------------------------------------------

struct SphereModel {
    nt: usize,
    np: usize,
    n: usize,
    area: Vec<f64>,
    south: Vec<f64>,
    east: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
}

impl SphereModel {
    fn new(nt: usize, np: usize, contrast: f64, diff: f64, q_scale: f64) -> Self {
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
            nt,
            np,
            n,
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
}

// ---------------------------------------------------------------------------
// FRG Analytic Pilots P1, P3, P8, P9 (exact source match to N13 native_control.rs.txt)
// ---------------------------------------------------------------------------

const MAX_N: usize = 8;

#[derive(Clone, Copy)]
struct AnalyticModel {
    id: usize,
    n: usize,
    a: [[f64; MAX_N]; MAX_N],
    b: [f64; MAX_N],
    initial: [f64; MAX_N],
    quadratic: bool,
}

impl AnalyticModel {
    fn new(id: usize) -> Self {
        assert!(
            matches!(id, 1 | 3 | 8 | 9),
            "B0 analytic pilot id must be 1, 3, 8, or 9"
        );
        let (n, k) = match id {
            1 | 9 => (1, 0.0),
            3 => (4, 0.0),
            8 => (8, 2.0),
            _ => unreachable!(),
        };
        let mut m = Self {
            id,
            n,
            a: [[0.0; MAX_N]; MAX_N],
            b: [0.0; MAX_N],
            initial: [0.0; MAX_N],
            quadratic: id >= 9,
        };
        if id == 8 {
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
        for i in 0..self.n {
            let mut s = 0.0;
            for (j, &yj) in y.iter().enumerate().take(self.n) {
                s += self.a[i][j] * yj;
            }
            out[i] = s + self.b[i];
            if self.quadratic {
                out[i] += y[i] * y[i];
            }
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut s = 0.0;
            for (j, &vj) in v.iter().enumerate().take(self.n) {
                let mut aij = self.a[i][j];
                if self.quadratic && i == j {
                    aij += 2.0 * y[i];
                }
                s += aij * vj;
            }
            out[i] = s;
        }
    }
}

// ---------------------------------------------------------------------------
// Track G Model Families (non-holdout n=8 verification fixtures)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct GModel {
    family: String,
    n: usize,
    rate: f64,
    omega: f64,
    coupling: f64,
    duration: f64,
}

impl GModel {
    fn is_autonomous(&self) -> bool {
        !matches!(
            self.family.as_str(),
            "nonlinear_tracking" | "reentrant_tracking"
        )
    }

    fn y_star(&self, t: f64, out: &mut [f64]) {
        for (i, slot) in out.iter_mut().enumerate().take(self.n) {
            let freq = (1 + (i % 5)) as f64;
            let phase = 0.2 * (i % 7) as f64;
            *slot = 1.0 + 0.1 * (freq * t + phase).sin();
        }
    }

    fn dy_star(&self, t: f64, out: &mut [f64]) {
        for (i, slot) in out.iter_mut().enumerate().take(self.n) {
            let freq = (1 + (i % 5)) as f64;
            let phase = 0.2 * (i % 7) as f64;
            *slot = 0.1 * freq * (freq * t + phase).cos();
        }
    }

    fn d2y_star(&self, t: f64, out: &mut [f64]) {
        for (i, slot) in out.iter_mut().enumerate().take(self.n) {
            let freq = (1 + (i % 5)) as f64;
            let phase = 0.2 * (i % 7) as f64;
            *slot = -0.1 * freq * freq * (freq * t + phase).sin();
        }
    }

    fn y0(&self, manufactured: bool) -> Vec<f64> {
        if self.is_autonomous() {
            (0..self.n)
                .map(|i| (0.1 * (i + 1) as f64).sin() + 0.25 * (0.17 * (i + 1) as f64).cos())
                .collect()
        } else {
            let mut y = vec![0.0; self.n];
            self.y_star(0.0, &mut y);
            if !manufactured {
                for (i, slot) in y.iter_mut().enumerate().take(self.n) {
                    *slot += 0.02 * (i as f64).cos();
                }
            }
            y
        }
    }

    fn apply_l0(&self, v: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        match self.family.as_str() {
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
            other => panic!("unknown Track G family: {other}"),
        }
    }

    fn scale(&self, t: f64) -> f64 {
        if self.family == "reentrant_tracking" {
            let s = (TAU * t / self.duration).sin();
            1.0 + 9.0 * s * s
        } else {
            1.0
        }
    }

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
        let mut ys = vec![0.0; self.n];
        let mut dys = vec![0.0; self.n];
        let mut diff = vec![0.0; self.n];
        self.y_star(t, &mut ys);
        self.dy_star(t, &mut dys);
        for i in 0..self.n {
            diff[i] = u[i] - ys[i];
        }
        self.apply_l0(&diff, out);
        let sc = self.scale(t);
        for i in 0..self.n {
            let e = diff[i];
            out[i] = dys[i] + sc * out[i] - self.coupling * e * e * e;
        }
    }

    fn jvp(&self, t: f64, u: &[f64], v: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            self.apply_l0(v, out);
            return;
        }
        let mut ys = vec![0.0; self.n];
        self.y_star(t, &mut ys);
        self.apply_l0(v, out);
        let sc = self.scale(t);
        for i in 0..self.n {
            let e = u[i] - ys[i];
            out[i] = sc * out[i] - 3.0 * self.coupling * e * e * v[i];
        }
    }

    fn df_dt(&self, t: f64, u: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            out.fill(0.0);
            return;
        }
        let mut ys = vec![0.0; self.n];
        let mut dys = vec![0.0; self.n];
        let mut d2ys = vec![0.0; self.n];
        let mut diff = vec![0.0; self.n];
        let mut l0_diff = vec![0.0; self.n];
        let mut l0_dys = vec![0.0; self.n];
        self.y_star(t, &mut ys);
        self.dy_star(t, &mut dys);
        self.d2y_star(t, &mut d2ys);
        for i in 0..self.n {
            diff[i] = u[i] - ys[i];
        }
        self.apply_l0(&diff, &mut l0_diff);
        self.apply_l0(&dys, &mut l0_dys);
        let sc = self.scale(t);
        let dsc = self.dscale(t);
        for i in 0..self.n {
            let e = diff[i];
            out[i] =
                d2ys[i] + dsc * l0_diff[i] - sc * l0_dys[i] + 3.0 * self.coupling * e * e * dys[i];
        }
    }
}

// ---------------------------------------------------------------------------
// S04 Pilot execution across all 7 existing baseline/comparator arms
// ---------------------------------------------------------------------------

fn counters_json(c: &WorkCounters) -> Value {
    json!({
        "rhs_calls": c.rhs_calls,
        "jvp_calls": c.jvp_calls,
        "jacobian_builds": c.jacobian_builds,
        "direct_factorizations": c.direct_factorizations,
        "direct_solve_calls": c.direct_solve_calls,
        "linear_iterations": c.linear_iterations,
        "preconditioner_apps": c.preconditioner_apps,
        "linear_solve_failures": c.linear_solve_failures,
        "ft_calls": c.ft_calls,
    })
}

fn solution_summary(sol: Result<Solution, SolveError>, expected_tf: f64) -> Value {
    match sol {
        Ok(s) => {
            let end_t = s.t.last().copied();
            let final_ok = s.is_success()
                && end_t == Some(expected_tf)
                && s.final_state()
                    .is_some_and(|y| y.iter().all(|v| v.is_finite()));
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
                "status": if final_ok { "success" } else { "numerical_failure" },
                "success": final_ok,
                "end_t": end_t,
                "endpoint": s.final_state(),
                "attempts": s.stats.attempts,
                "accepted_steps": s.stats.accepted_steps,
                "rejected_steps": s.stats.rejected_steps,
                "route": s.stats.route,
                "work": s.stats.counters,
                "driver_work": s.stats.driver_work,
                "sparse_info": sparse_info,
                "callbacks": s.stats.callbacks,
                "stop": s.stats.stop,
            })
        }
        Err(e) => {
            let status = match &e {
                SolveError::Unsupported(_) => "unsupported",
                _ => "typed_failure",
            };
            json!({
                "status": status,
                "success": false,
                "error": e.to_string(),
            })
        }
    }
}

fn run_s04_once(grid: &Arc<S04Grid>, arm: &str, rtol: f64, calibrate: bool) -> Value {
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));
    let rhs_ns = Arc::new(AtomicU64::new(0));
    let jvp_ns = Arc::new(AtomicU64::new(0));
    let setup_ns = AtomicU64::new(0);

    let wall_t0 = Instant::now();
    let cpu_t0 = process_cpu_ns();

    let (body, alloc) = with_alloc_tracking(calibrate, || {
        let setup_start = Instant::now();
        let n = grid.n;
        let opts = Options {
            rtol,
            atol: Atol::Scalar(1.0e-3 * rtol),
            h0: 1.0e-6,
            max_steps: 10_000,
            ..Options::default()
        };
        let span = (0.0, grid.duration);

        match arm {
            "rc2_banded" | "sparse_lu" | "protected_jf" | "p2" | "pc" => {
                let g_r = grid.clone();
                let g_j = grid.clone();
                let rc = rhs_calls.clone();
                let jc = jvp_calls.clone();
                let rns = rhs_ns.clone();
                let jns = jvp_ns.clone();
                let base_problem = Problem::new(n, move |_, y, out| {
                    track_callback(|| {
                        if calibrate {
                            let t0 = Instant::now();
                            g_r.rhs(y, out);
                            rns.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
                        } else {
                            g_r.rhs(y, out);
                        }
                        rc.fetch_add(1, Ordering::Relaxed);
                        Ok::<(), CallbackError>(())
                    })
                })
                .autonomous();

                let jvp_fn = move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    track_callback(|| {
                        if calibrate {
                            let t0 = Instant::now();
                            g_j.jvp(y, v, out);
                            jns.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
                        } else {
                            g_j.jvp(y, v, out);
                        }
                        jc.fetch_add(1, Ordering::Relaxed);
                        Ok::<(), CallbackError>(())
                    })
                };

                let (problem, precond) = match arm {
                    "rc2_banded" | "sparse_lu" => {
                        let pat = grid.pattern();
                        (
                            base_problem.jacobian(Jacobian::sparse_jvp(pat, jvp_fn)),
                            None,
                        )
                    }
                    "pc" => (
                        base_problem.jacobian(Jacobian::jvp(jvp_fn)),
                        Some(grid.preconditioner()),
                    ),
                    _ => (base_problem.jacobian(Jacobian::jvp(jvp_fn)), None),
                };
                setup_ns.store(setup_start.elapsed().as_nanos() as u64, Ordering::Relaxed);

                let sol = match arm {
                    "rc2_banded" | "protected_jf" => {
                        Rodas5p::solve(&problem, span, &grid.y0, &opts)
                    }
                    "sparse_lu" => VigilODE::solve_sparse(
                        &problem,
                        span,
                        &grid.y0,
                        &opts,
                        SparseLuPath::FlopThreshold,
                    ),
                    "p2" => VigilODE::solve_matrix_free(
                        &problem,
                        span,
                        &grid.y0,
                        &opts,
                        MfStageSolvePolicy::ColumnTestedDoubling,
                    ),
                    "pc" => VigilODE::solve_matrix_free_preconditioned(
                        &problem,
                        span,
                        &grid.y0,
                        &opts,
                        MfStageSolvePolicy::ColumnTestedDoubling,
                        precond.as_ref().unwrap(),
                    ),
                    _ => unreachable!(),
                };
                solution_summary(sol, grid.duration)
            }
            "pc_reuse" | "s04_dc1" => {
                let g_r = grid.clone();
                let g_j = grid.clone();
                let rc = rhs_calls.clone();
                let jc = jvp_calls.clone();
                let rns = rhs_ns.clone();
                let jns = jvp_ns.clone();
                let ode = OdeProblem::new(
                    "b0-s04-dirichlet-logistic",
                    n,
                    Arc::new(
                        move |_: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                            track_callback(|| {
                                if calibrate {
                                    let t0 = Instant::now();
                                    g_r.rhs(y, out);
                                    rns.fetch_add(
                                        t0.elapsed().as_nanos() as u64,
                                        Ordering::Relaxed,
                                    );
                                } else {
                                    g_r.rhs(y, out);
                                }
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
                                if calibrate {
                                    let t0 = Instant::now();
                                    g_j.jvp(y, v, out);
                                    jns.fetch_add(
                                        t0.elapsed().as_nanos() as u64,
                                        Ordering::Relaxed,
                                    );
                                } else {
                                    g_j.jvp(y, v, out);
                                }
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
                let mut ws =
                    Rodas5pMfFastWorkspace::new(&ode, &RoutingOptions::default().matrix_free)
                        .unwrap();
                ws.set_gmres_into(true);
                ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                    .unwrap();
                ws.set_stage_preconditioner(Some(grid.preconditioner().operator()))
                    .unwrap();
                ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
                ws.set_defect_corrections(if arm == "s04_dc1" { 1 } else { 0 })
                    .unwrap();
                let adaptive = AdaptiveStepConfig {
                    atol: 1.0e-3 * rtol,
                    rtol,
                    initial_step: 1.0e-6,
                    max_attempts: 10_000,
                    ..Default::default()
                };
                let schedule = OutputSchedule::new(vec![0.0, grid.duration]).unwrap();
                setup_ns.store(setup_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                match ws.integrate_observed(&ode, span, &grid.y0, &adaptive, &schedule) {
                    Ok(s) => {
                        let end_t = s.observed.t.last().copied();
                        let ok = s.observed.success
                            && end_t == Some(grid.duration)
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
                            "work": counters_json(&s.observed.counters),
                            "defect": ws.defect_correction_statistics(),
                            "pc_work": ws.stage_preconditioner_work(),
                            "stage_solves": ws.stage_solve_policy_statistics(),
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                    }),
                }
            }
            other => panic!("unsupported S04 arm: {other}"),
        }
    });

    let wall_ns = wall_t0.elapsed().as_nanos() as u64;
    let cpu_ns = process_cpu_ns().saturating_sub(cpu_t0);
    let r_ns = rhs_ns.load(Ordering::Relaxed);
    let j_ns = jvp_ns.load(Ordering::Relaxed);
    let s_ns = setup_ns.load(Ordering::Relaxed);
    let other_ns = wall_ns.saturating_sub(s_ns.saturating_add(r_ns).saturating_add(j_ns));

    let mut out = json!({
        "case": grid.id,
        "shape": grid.shape,
        "n": grid.n,
        "arm": arm,
        "rtol": rtol,
        "mode": if calibrate { "calibrate" } else { "timed" },
        "wall_ns": wall_ns,
        "cpu_ns": cpu_ns,
        "peak_bytes": peak_rss_bytes(),
        "actual_rhs_calls": rhs_calls.load(Ordering::Relaxed),
        "actual_jvp_calls": jvp_calls.load(Ordering::Relaxed),
        "result": body,
    });
    if calibrate {
        out["alloc"] = alloc;
        out["phase_ns"] = json!({
            "setup_ns": s_ns,
            "rhs_ns": r_ns,
            "jvp_ns": j_ns,
            "solver_other_ns": other_ns,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Analytic Pilot execution (P1, P3, P8, P9)
// ---------------------------------------------------------------------------

fn uniform11_times(tf: f64) -> Vec<f64> {
    (0..=10)
        .map(|k| if k == 10 { tf } else { tf * (k as f64) / 10.0 })
        .collect()
}

fn run_analytic_once(
    model: AnalyticModel,
    arm: &str,
    rtol: f64,
    schedule_kind: &str,
    calibrate: bool,
) -> Value {
    let tf = 1.0;
    let y0 = model.y0();
    let times = match schedule_kind {
        "endpoint" => vec![0.0, tf],
        "uniform11" => uniform11_times(tf),
        other => panic!("unknown schedule: {other}"),
    };
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));
    let rhs_ns = Arc::new(AtomicU64::new(0));
    let jvp_ns = Arc::new(AtomicU64::new(0));
    let setup_ns = AtomicU64::new(0);

    let wall_t0 = Instant::now();
    let cpu_t0 = process_cpu_ns();

    let (body, alloc) = with_alloc_tracking(calibrate, || {
        let setup_start = Instant::now();
        let adaptive = AdaptiveStepConfig {
            atol: 1.0e-3 * rtol,
            rtol,
            initial_step: 1.0e-3,
            max_attempts: 100_000,
            ..Default::default()
        };
        let out_sched = OutputSchedule::new(times.clone()).unwrap();
        let rc = rhs_calls.clone();
        let jc = jvp_calls.clone();
        let rns = rhs_ns.clone();
        let jns = jvp_ns.clone();

        match (arm, schedule_kind) {
            ("protected_jf", "endpoint") | ("p2", "endpoint") | ("rhs_only_fd", "endpoint") => {
                let mut prob = Problem::new(model.n, move |_, y, out| {
                    track_callback(|| {
                        if calibrate {
                            let t0 = Instant::now();
                            model.rhs(y, out);
                            rns.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
                        } else {
                            model.rhs(y, out);
                        }
                        rc.fetch_add(1, Ordering::Relaxed);
                        Ok::<(), CallbackError>(())
                    })
                })
                .autonomous();
                if arm != "rhs_only_fd" {
                    prob = prob.jacobian(Jacobian::jvp(move |_, y, v, out| {
                        track_callback(|| {
                            if calibrate {
                                let t0 = Instant::now();
                                model.jvp(y, v, out);
                                jns.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
                            } else {
                                model.jvp(y, v, out);
                            }
                            jc.fetch_add(1, Ordering::Relaxed);
                            Ok::<(), CallbackError>(())
                        })
                    }));
                }
                let opts = Options {
                    rtol,
                    atol: Atol::Scalar(1.0e-3 * rtol),
                    h0: 1.0e-3,
                    max_steps: 100_000,
                    ..Options::default()
                };
                setup_ns.store(setup_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                let sol = match arm {
                    "p2" => VigilODE::solve_matrix_free(
                        &prob,
                        (0.0, tf),
                        &y0,
                        &opts,
                        MfStageSolvePolicy::ColumnTestedDoubling,
                    ),
                    _ => Rodas5p::solve(&prob, (0.0, tf), &y0, &opts),
                };
                solution_summary(sol, tf)
            }
            ("protected_jf", "uniform11") | ("p2", "uniform11") => {
                let ode = OdeProblem::new(
                    format!("B0-P{}", model.id),
                    model.n,
                    Arc::new(
                        move |_: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                            track_callback(|| {
                                if calibrate {
                                    let t0 = Instant::now();
                                    model.rhs(y, out);
                                    rns.fetch_add(
                                        t0.elapsed().as_nanos() as u64,
                                        Ordering::Relaxed,
                                    );
                                } else {
                                    model.rhs(y, out);
                                }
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
                                if calibrate {
                                    let t0 = Instant::now();
                                    model.jvp(y, v, out);
                                    jns.fetch_add(
                                        t0.elapsed().as_nanos() as u64,
                                        Ordering::Relaxed,
                                    );
                                } else {
                                    model.jvp(y, v, out);
                                }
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
                let routing = RoutingOptions {
                    krylov_ls_workspace: true,
                    matrix_free_policy: if arm == "p2" {
                        MfStageSolvePolicy::ColumnTestedDoubling
                    } else {
                        MfStageSolvePolicy::Shipped
                    },
                    ..RoutingOptions::default()
                };
                setup_ns.store(setup_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                match integrate_rodas5p_routed_observed_with_options(
                    &ode,
                    (0.0, tf),
                    &y0,
                    &adaptive,
                    &out_sched,
                    &routing,
                ) {
                    Ok(routed) => {
                        let (obs, attempts, accepted, rejected, driver) = match &routed.run {
                            RoutedRun::MatrixFree(r) => (
                                &r.observed,
                                r.attempts,
                                r.accepted_steps,
                                r.rejected_steps,
                                r.driver,
                            ),
                            RoutedRun::Dense(r) => (
                                &r.observed,
                                r.attempts,
                                r.accepted_steps,
                                r.rejected_steps,
                                r.driver,
                            ),
                            RoutedRun::Banded(r) => (
                                &r.fast.observed,
                                r.fast.attempts,
                                r.fast.accepted_steps,
                                r.fast.rejected_steps,
                                r.fast.driver,
                            ),
                        };
                        let ok = obs.success
                            && obs.t.len() == times.len()
                            && obs.t.last() == Some(&tf)
                            && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "t": obs.t,
                            "y": obs.y,
                            "endpoint": obs.y.last(),
                            "attempts": attempts,
                            "accepted_steps": accepted,
                            "rejected_steps": rejected,
                            "driver": driver,
                            "work": counters_json(&obs.counters),
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                    }),
                }
            }
            ("sequential_mf_ref", _) => {
                let ode = OdeProblem::new(
                    format!("B0-P{}", model.id),
                    model.n,
                    Arc::new(
                        move |_: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                            track_callback(|| {
                                if calibrate {
                                    let t0 = Instant::now();
                                    model.rhs(y, out);
                                    rns.fetch_add(
                                        t0.elapsed().as_nanos() as u64,
                                        Ordering::Relaxed,
                                    );
                                } else {
                                    model.rhs(y, out);
                                }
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
                                if calibrate {
                                    let t0 = Instant::now();
                                    model.jvp(y, v, out);
                                    jns.fetch_add(
                                        t0.elapsed().as_nanos() as u64,
                                        Ordering::Relaxed,
                                    );
                                } else {
                                    model.jvp(y, v, out);
                                }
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
                let linear = LinearSolverConfig {
                    method: LinearMethod::Gmres,
                    restart: model.n,
                    maxiter: (2 * model.n).max(8),
                    preconditioner: PreconditionerKind::None,
                    ..Default::default()
                };
                setup_ns.store(setup_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                match integrate_sequential_matrix_free_adaptive_observed(
                    &ode,
                    (0.0, tf),
                    &y0,
                    &linear,
                    &adaptive,
                    &out_sched,
                ) {
                    Ok(r) => {
                        let ok = r.observed.success
                            && r.observed.t.len() == times.len()
                            && r.observed.t.last() == Some(&tf)
                            && r.observed
                                .y
                                .iter()
                                .all(|row| row.iter().all(|v| v.is_finite()));
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "t": r.observed.t,
                            "y": r.observed.y,
                            "endpoint": r.observed.y.last(),
                            "diagnostics": r.diagnostics,
                            "work": counters_json(&r.observed.counters),
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                    }),
                }
            }
            ("rhs_only_fd", "uniform11") => {
                // Evaluate RHS-only dense-output trajectory at uniform11 via public facade
                let prob = Problem::new(model.n, move |_, y, out| {
                    track_callback(|| {
                        if calibrate {
                            let t0 = Instant::now();
                            model.rhs(y, out);
                            rns.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
                        } else {
                            model.rhs(y, out);
                        }
                        rc.fetch_add(1, Ordering::Relaxed);
                        Ok::<(), CallbackError>(())
                    })
                })
                .autonomous();
                let opts = Options {
                    rtol,
                    atol: Atol::Scalar(1.0e-3 * rtol),
                    h0: 1.0e-3,
                    max_steps: 100_000,
                    dense_output: true,
                    ..Options::default()
                };
                setup_ns.store(setup_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
                match Rodas5p::solve(&prob, (0.0, tf), &y0, &opts) {
                    Ok(sol) => {
                        let mut ys = Vec::with_capacity(times.len());
                        let mut ok = sol.is_success();
                        for &ti in &times {
                            match sol.at(ti) {
                                Some(row) if row.iter().all(|v| v.is_finite()) => ys.push(row),
                                _ => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "t": times,
                            "y": ys,
                            "endpoint": sol.final_state(),
                            "attempts": sol.stats.attempts,
                            "accepted_steps": sol.stats.accepted_steps,
                            "rejected_steps": sol.stats.rejected_steps,
                            "route": sol.stats.route,
                            "work": sol.stats.counters,
                            "finite_difference": sol.stats.finite_difference,
                            "callbacks": sol.stats.callbacks,
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                    }),
                }
            }
            other => panic!("unsupported analytic combination: {other:?}"),
        }
    });

    let wall_ns = wall_t0.elapsed().as_nanos() as u64;
    let cpu_ns = process_cpu_ns().saturating_sub(cpu_t0);
    let r_ns = rhs_ns.load(Ordering::Relaxed);
    let j_ns = jvp_ns.load(Ordering::Relaxed);
    let s_ns = setup_ns.load(Ordering::Relaxed);
    let other_ns = wall_ns.saturating_sub(s_ns.saturating_add(r_ns).saturating_add(j_ns));

    let mut body = body;
    if arm == "protected_jf"
        && schedule_kind == "endpoint"
        && calibrate
        && body["success"].as_bool() == Some(true)
    {
        // Post-timing, post-allocation-tracking bit-identity check between facade Rodas5p::solve
        // and integrate_rodas5p_routed_observed_with_options (Shipped)
        let ode = OdeProblem::new(
            format!("B0-P{}", model.id),
            model.n,
            Arc::new(
                move |_: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    model.rhs(y, out);
                    Ok(())
                },
            ),
            None,
            None,
            Some(Arc::new(
                move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    model.jvp(y, v, out);
                    Ok(())
                },
            )),
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let adaptive = AdaptiveStepConfig {
            atol: 1.0e-3 * rtol,
            rtol,
            initial_step: 1.0e-3,
            max_attempts: 100_000,
            ..Default::default()
        };
        let out_sched = OutputSchedule::new(vec![0.0, tf]).unwrap();
        let routing = RoutingOptions {
            krylov_ls_workspace: true,
            matrix_free_policy: MfStageSolvePolicy::Shipped,
            ..RoutingOptions::default()
        };
        let routed = integrate_rodas5p_routed_observed_with_options(
            &ode,
            (0.0, tf),
            &y0,
            &adaptive,
            &out_sched,
            &routing,
        )
        .unwrap();
        let y_routed = routed.run.observed().y.last().unwrap();
        let y_facade: Vec<f64> = body["endpoint"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect();
        let bit_identical = y_routed.len() == y_facade.len()
            && y_routed
                .iter()
                .zip(&y_facade)
                .all(|(a, b)| a.to_bits() == b.to_bits());
        body["facade_vs_routed_bit_identical"] = json!(bit_identical);
    }

    let mut out = json!({
        "case": format!("P{}", model.id),
        "id": model.id,
        "n": model.n,
        "arm": arm,
        "schedule": schedule_kind,
        "rtol": rtol,
        "mode": if calibrate { "calibrate" } else { "timed" },
        "wall_ns": wall_ns,
        "cpu_ns": cpu_ns,
        "peak_bytes": peak_rss_bytes(),
        "actual_rhs_calls": rhs_calls.load(Ordering::Relaxed),
        "actual_jvp_calls": jvp_calls.load(Ordering::Relaxed),
        "result": body,
    });
    if calibrate {
        out["alloc"] = alloc;
        out["phase_ns"] = json!({
            "setup_ns": s_ns,
            "rhs_ns": r_ns,
            "jvp_ns": j_ns,
            "solver_other_ns": other_ns,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Non-holdout verification fixtures (R5, R6, C6, C7)
// ---------------------------------------------------------------------------

fn verify_fixture(kind: &str) -> Value {
    match kind {
        "dirichlet_8x10" => {
            let g = S04Grid::new(kind, vec![8, 10], 2.5, 0.025, 0.2, 2.0, false);
            let pat = g.pattern();
            let v: Vec<f64> = (0..g.n).map(|i| ((i % 13) as f64 - 6.0) / 10.0).collect();
            let mut rhs = vec![0.0; g.n];
            let mut jvp = vec![0.0; g.n];
            g.rhs(&g.y0, &mut rhs);
            g.jvp(&g.y0, &v, &mut jvp);
            json!({
                "fixture": kind,
                "geometry": "dirichlet",
                "shape": g.shape,
                "contrast": g.k,
                "D": g.diff,
                "q_scale": g.q_scale,
                "n": g.n,
                "nnz": pat.nnz(),
                "bandwidth": pat.bandwidth(),
                "is_banded": pat.is_banded(),
                "y0": g.y0,
                "v": v,
                "rhs": rhs,
                "jvp": jvp,
            })
        }
        "periodic_8x10" => {
            let g = S04Grid::new(kind, vec![8, 10], 2.5, 0.02, 0.2, 1.5, true);
            let pat = g.pattern();
            let v: Vec<f64> = (0..g.n).map(|i| ((i % 13) as f64 - 6.0) / 10.0).collect();
            let mut rhs = vec![0.0; g.n];
            let mut jvp = vec![0.0; g.n];
            let mut flux_ones = vec![0.0; g.n];
            g.rhs(&g.y0, &mut rhs);
            g.jvp(&g.y0, &v, &mut jvp);
            // Constant vector action should equal -DECAY * 1 everywhere for periodic diffusion
            g.action(&vec![1.0; g.n], &mut flux_ones);
            let periodic_const_defect = flux_ones
                .iter()
                .map(|x| (x + DECAY).abs())
                .fold(0.0_f64, f64::max);
            json!({
                "fixture": kind,
                "geometry": "periodic",
                "shape": g.shape,
                "contrast": g.k,
                "D": g.diff,
                "q_scale": g.q_scale,
                "n": g.n,
                "nnz": pat.nnz(),
                "bandwidth": pat.bandwidth(),
                "is_banded": pat.is_banded(),
                "periodic_const_defect": periodic_const_defect,
                "y0": g.y0,
                "v": v,
                "rhs": rhs,
                "jvp": jvp,
            })
        }
        "sphere_8x16" | "sphere_exact_8x16" => {
            let (nt, np, contrast, diff, q_scale) = if kind == "sphere_exact_8x16" {
                (8, 16, 1.0, 0.03, 0.0)
            } else {
                (8, 16, 2.0, 0.03, 1.0)
            };
            let s = SphereModel::new(nt, np, contrast, diff, q_scale);
            let grid = DiffusionGrid::sphere(nt, np, 1.0, diff).unwrap();
            let pat = grid.sparsity_pattern().unwrap();
            let v: Vec<f64> = (0..s.n).map(|i| ((i % 11) as f64 - 5.0) / 8.0).collect();
            let mut diff_out = vec![0.0; s.n];
            let mut rhs = vec![0.0; s.n];
            let mut jvp = vec![0.0; s.n];
            s.diffusion_only(&s.y0, &mut diff_out);
            s.rhs(&s.y0, &mut rhs);
            s.jvp(&s.y0, &v, &mut jvp);
            let mass_flux: f64 = diff_out
                .iter()
                .zip(&s.area)
                .map(|(d, a)| d * a)
                .sum::<f64>()
                .abs();
            let mut dg_out = vec![0.0; s.n];
            grid.apply(&s.y0, &mut dg_out, SpatialRows::Serial).unwrap();
            let dg_match_rel = if contrast == 1.0 {
                let num = diff_out
                    .iter()
                    .zip(&dg_out)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0_f64, f64::max);
                let den = dg_out.iter().map(|x| x.abs()).fold(1.0_f64, f64::max);
                Some(num / den)
            } else {
                None
            };
            json!({
                "fixture": kind,
                "geometry": "sphere",
                "shape": [nt, np],
                "contrast": contrast,
                "D": diff,
                "q_scale": q_scale,
                "n": s.n,
                "nnz": pat.nnz(),
                "bandwidth": pat.bandwidth(),
                "is_banded": pat.is_banded(),
                "sphere_mass_conservation_defect": mass_flux,
                "diffusion_grid_match_rel": dg_match_rel,
                "area": s.area,
                "y0": s.y0,
                "v": v,
                "rhs": rhs,
                "jvp": jvp,
            })
        }
        "g_diag_8" | "g_rot_8" | "g_nonnormal_8" | "g_nltrack_8" | "g_reentrant_8"
        | "g_mixed_8" | "g_nonstiff_8" | "g_manufactured_8" => {
            let (family, rate, omega, coupling, duration, manufactured) = match kind {
                "g_diag_8" => ("linear_diagonal", 100.0, 0.0, 0.0, 0.5, false),
                "g_rot_8" => ("damped_rotation", 1.5, 20.0, 0.0, 0.5, false),
                "g_nonnormal_8" => ("nonnormal_chain", 30.0, 0.0, 25.0, 0.4, false),
                "g_nltrack_8" => ("nonlinear_tracking", 50.0, 4.0, 0.1, 0.5, false),
                "g_reentrant_8" => ("reentrant_tracking", 60.0, 6.0, 0.1, 0.5, false),
                "g_mixed_8" => ("mixed_blocks", 80.0, 25.0, 10.0, 0.4, false),
                "g_nonstiff_8" => ("nonstiff_control", 1.0, 2.0, 0.0, 0.5, false),
                "g_manufactured_8" => ("reentrant_tracking", 60.0, 6.0, 0.1, 0.5, true),
                _ => unreachable!(),
            };
            let m = GModel {
                family: family.to_string(),
                n: 8,
                rate,
                omega,
                coupling,
                duration,
            };
            let t_probe = 0.17;
            let y0 = m.y0(manufactured);
            let v: Vec<f64> = (0..m.n).map(|i| ((i as f64) - 3.5) / 4.0).collect();
            let mut rhs = vec![0.0; m.n];
            let mut jvp = vec![0.0; m.n];
            let mut dfdt = vec![0.0; m.n];
            m.rhs(t_probe, &y0, &mut rhs);
            m.jvp(t_probe, &y0, &v, &mut jvp);
            m.df_dt(t_probe, &y0, &mut dfdt);
            let mut res = json!({
                "fixture": kind,
                "family": family,
                "n": m.n,
                "rate": rate,
                "omega": omega,
                "coupling": coupling,
                "T": duration,
                "manufactured": manufactured,
                "t_probe": t_probe,
                "y0": y0,
                "v": v,
                "rhs": rhs,
                "jvp": jvp,
                "df_dt": dfdt,
            });
            if manufactured {
                // Solve manufactured exact control on uniform11 at rtol=1e-6 and 1e-8
                let mut ladder = Vec::new();
                for rtol in [1e-4, 1e-6, 1e-8] {
                    let m_r = m.clone();
                    let m_j = m.clone();
                    let m_t = m.clone();
                    let ode = OdeProblem::new(
                        "b0-g-manufactured-8",
                        m.n,
                        Arc::new(
                            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                                m_r.rhs(t, y, out);
                                Ok(())
                            },
                        ),
                        None,
                        None,
                        Some(Arc::new(
                            move |t: f64,
                                  y: &[f64],
                                  v: &[f64],
                                  out: &mut [f64]|
                                  -> CoreResult<()> {
                                m_j.jvp(t, y, v, out);
                                Ok(())
                            },
                        )),
                        Some(Arc::new(
                            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                                m_t.df_dt(t, y, out);
                                Ok(())
                            },
                        )),
                        false,
                        None,
                        None,
                    )
                    .unwrap();
                    let times = uniform11_times(duration);
                    let sched = OutputSchedule::new(times.clone()).unwrap();
                    let adaptive = AdaptiveStepConfig {
                        atol: 1.0e-3 * rtol,
                        rtol,
                        initial_step: 1.0e-4,
                        max_attempts: 50_000,
                        ..Default::default()
                    };
                    let routing = RoutingOptions {
                        krylov_ls_workspace: true,
                        matrix_free_policy: MfStageSolvePolicy::Shipped,
                        ..RoutingOptions::default()
                    };
                    let routed = integrate_rodas5p_routed_observed_with_options(
                        &ode,
                        (0.0, duration),
                        &y0,
                        &adaptive,
                        &sched,
                        &routing,
                    )
                    .unwrap();
                    let obs = routed.run.observed();
                    let mut max_err = 0.0_f64;
                    let mut ys = vec![0.0; m.n];
                    for (ti, yi) in obs.t.iter().zip(&obs.y) {
                        m.y_star(*ti, &mut ys);
                        for k in 0..m.n {
                            let e = (yi[k] - ys[k]).abs() / (0.001 + ys[k].abs());
                            max_err = max_err.max(e);
                        }
                    }
                    ladder.push(json!({
                        "rtol": rtol,
                        "success": obs.success,
                        "output_len": obs.t.len(),
                        "max_weighted_error": max_err,
                        "work": counters_json(&obs.counters),
                    }));
                }
                res["manufactured_convergence"] = json!(ladder);
            }
            res
        }
        other => panic!("unknown verify-fixture kind: {other}"),
    }
}

// ---------------------------------------------------------------------------
// C6 Negative & Contract Self-Tests
// ---------------------------------------------------------------------------

fn run_negative_self_tests() -> Value {
    // 1. Intentional wrong sparsity pattern passed to VigilODE::solve_sparse:
    //    rows: 0 -> [0, 1], 1 -> [0, 1], 2 -> [2] => col 0: c0, col 1: c1, col 2: c0.
    //    Colour 1 (seed = [0, 1, 0]) declares no entry in row 2, so an undeclared (2, 1)
    //    coupling contradicts the pattern in row 2 and must return SolveError::Driver.
    let wrong_pat = SparsityPattern::from_rows(3, &[vec![0, 1], vec![0, 1], vec![2]]).unwrap();
    let p_wrong_pat = Problem::new(3, |_t, y, out| {
        out[0] = -2.0 * y[0] + y[1];
        out[1] = y[0] - 2.0 * y[1];
        out[2] = y[1] - 2.0 * y[2];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(wrong_pat, |_t, _y, v, out| {
        out[0] = -2.0 * v[0] + v[1];
        out[1] = v[0] - 2.0 * v[1];
        out[2] = v[1] - 2.0 * v[2];
        Ok(())
    }))
    .autonomous();
    let opts = Options {
        rtol: 1e-6,
        atol: Atol::Scalar(1e-9),
        h0: 1e-3,
        ..Options::default()
    };
    let wrong_pat_res = VigilODE::solve_sparse(
        &p_wrong_pat,
        (0.0, 0.1),
        &[1.0, 0.5, 0.25],
        &opts,
        SparseLuPath::FlopThreshold,
    );
    let wrong_pat_rejected = matches!(wrong_pat_res, Err(SolveError::Driver(_)));
    let wrong_pat_msg = wrong_pat_res.err().map(|e| e.to_string());

    // 2. Intentional wrong JVP (2x scaled) caught by directional FD probe
    let m_p9 = AnalyticModel::new(9);
    let y0 = m_p9.y0();
    let dir = vec![1.0];
    let eps = 1e-7;
    let mut f0 = vec![0.0];
    let mut f1 = vec![0.0];
    let mut y1 = y0.clone();
    y1[0] += eps * dir[0];
    m_p9.rhs(&y0, &mut f0);
    m_p9.rhs(&y1, &mut f1);
    let fd_jvp = (f1[0] - f0[0]) / eps;
    let mut true_jvp = vec![0.0];
    m_p9.jvp(&y0, &dir, &mut true_jvp);
    let bad_jvp = 2.0 * true_jvp[0];
    let true_jvp_fd_rel = (true_jvp[0] - fd_jvp).abs() / fd_jvp.abs().max(1.0);
    let bad_jvp_fd_rel = (bad_jvp - fd_jvp).abs() / fd_jvp.abs().max(1.0);
    let bad_jvp_detected = true_jvp_fd_rel < 1e-6 && bad_jvp_fd_rel > 1e-2;

    // 3. RHS-only problem refused pre-callback by VigilODE::solve_matrix_free
    let cb_count = Arc::new(AtomicU64::new(0));
    let cb_clone = cb_count.clone();
    let p_rhs_only = Problem::new(1, move |_, y, out| {
        cb_clone.fetch_add(1, Ordering::Relaxed);
        out[0] = -y[0] + 0.5;
        Ok::<(), CallbackError>(())
    })
    .autonomous();
    let mf_refusal = VigilODE::solve_matrix_free(
        &p_rhs_only,
        (0.0, 1.0),
        &[1.0],
        &opts,
        MfStageSolvePolicy::ColumnTestedDoubling,
    );
    let cb_after_refusal = cb_count.load(Ordering::Relaxed);
    let mf_refused_pre_callback = matches!(
        mf_refusal,
        Err(SolveError::Unsupported(
            Unsupported::MatrixFreePolicyRequiresJvpRoute
        ))
    ) && cb_after_refusal == 0;

    // 4. RHS-only problem solved via Rodas5p::solve has jvp_calls == 0 and nonzero FD work
    let rhs_only_sol = Rodas5p::solve(&p_rhs_only, (0.0, 1.0), &[1.0], &opts).unwrap();
    let rhs_only_permission_ok = rhs_only_sol.is_success()
        && rhs_only_sol.stats.counters.jvp_calls == 0
        && rhs_only_sol.stats.finite_difference.jacobian_builds > 0;

    // 5. Non-finite RHS returns non-success or error (never finite-claiming NaN success)
    let p_nan = Problem::new(1, |t, y, out| {
        if t > 0.05 {
            out[0] = f64::NAN;
        } else {
            out[0] = -y[0];
        }
        Ok::<(), CallbackError>(())
    })
    .autonomous();
    let nan_res = Rodas5p::solve(&p_nan, (0.0, 0.2), &[1.0], &opts);
    let nan_handled_safely = match &nan_res {
        Err(_) => true,
        Ok(s) => !s.is_success(),
    };

    // 6. Exact clock landing on uniform11 for P1
    let p1_u11 = run_analytic_once(
        AnalyticModel::new(1),
        "protected_jf",
        1e-6,
        "uniform11",
        false,
    );
    let t_arr: Vec<f64> = p1_u11["result"]["t"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let expected_t = uniform11_times(1.0);
    let clock_exact = t_arr.len() == 11
        && t_arr
            .iter()
            .zip(&expected_t)
            .all(|(a, b)| (a - b).abs() == 0.0);

    let all_pass = wrong_pat_rejected
        && bad_jvp_detected
        && mf_refused_pre_callback
        && rhs_only_permission_ok
        && nan_handled_safely
        && clock_exact;

    json!({
        "all_pass": all_pass,
        "wrong_sparse_pattern": {
            "pass": wrong_pat_rejected,
            "error": wrong_pat_msg,
        },
        "wrong_jvp_fd_probe": {
            "pass": bad_jvp_detected,
            "true_jvp_fd_rel": true_jvp_fd_rel,
            "bad_jvp_fd_rel": bad_jvp_fd_rel,
        },
        "rhs_only_mf_pre_callback_refusal": {
            "pass": mf_refused_pre_callback,
            "callbacks_invoked": cb_after_refusal,
        },
        "rhs_only_rodas5p_zero_jvp": {
            "pass": rhs_only_permission_ok,
            "jvp_calls": rhs_only_sol.stats.counters.jvp_calls,
            "fd_jacobian_builds": rhs_only_sol.stats.finite_difference.jacobian_builds,
            "fd_rhs_calls": rhs_only_sol.stats.finite_difference.rhs_calls,
        },
        "nonfinite_rhs_guard": {
            "pass": nan_handled_safely,
            "outcome": match nan_res {
                Err(e) => format!("Err({e})"),
                Ok(s) => format!("Ok(success={})", s.is_success()),
            },
        },
        "uniform11_clock_exact": {
            "pass": clock_exact,
            "times": t_arr,
        },
    })
}

fn parse_arm_rtol_pairs(csv: &str) -> Vec<(String, f64)> {
    csv.split(',')
        .filter(|s| !s.is_empty())
        .map(|pair| {
            let (arm, tol) = pair.split_once('=').expect("arm=rtol pair");
            (arm.to_string(), tol.parse::<f64>().expect("valid rtol"))
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(!args.is_empty(), "subcommand required");
    match args[0].as_str() {
        "source-s04" => {
            assert_eq!(args.len(), 2);
            let g = S04Grid::from_s04_id(&args[1]);
            let pat = g.pattern();
            let states = [g.y0.clone(), g.y0.iter().map(|x| 0.8 * x).collect()];
            let v: Vec<f64> = (0..g.n).map(|i| ((i % 17) as f64 - 8.0) / 16.0).collect();
            let dirs = [vec![1.0; g.n], v];
            let mut probes = Vec::new();
            for y in &states {
                let mut rhs = vec![0.0; g.n];
                g.rhs(y, &mut rhs);
                let mut jvps = Vec::new();
                for d in &dirs {
                    let mut out = vec![0.0; g.n];
                    g.jvp(y, d, &mut out);
                    jvps.push(out);
                }
                probes.push(json!({"y": y, "rhs": rhs, "jvps": jvps}));
            }
            println!(
                "{}",
                json!({
                    "id": g.id,
                    "shape": g.shape,
                    "K": g.k,
                    "D": g.diff,
                    "T": g.duration,
                    "q_scale": g.q_scale,
                    "n": g.n,
                    "nnz": pat.nnz(),
                    "bandwidth": pat.bandwidth(),
                    "is_banded": pat.is_banded(),
                    "y0": g.y0,
                    "directions": dirs,
                    "probes": probes,
                })
            );
        }
        "pilot-s04" => {
            assert_eq!(args.len(), 5);
            let g = Arc::new(S04Grid::from_s04_id(&args[1]));
            let arm = args[2].as_str();
            let rtol: f64 = args[3].parse().unwrap();
            let calibrate = args[4] == "calibrate";
            println!("{}", run_s04_once(&g, arm, rtol, calibrate));
        }
        "pilot-s04-warm-blocks" => {
            assert_eq!(args.len(), 5);
            let g = Arc::new(S04Grid::from_s04_id(&args[1]));
            let pairs = parse_arm_rtol_pairs(&args[2]);
            let warmups: usize = args[3].parse().unwrap();
            let blocks: usize = args[4].parse().unwrap();
            for _ in 0..warmups {
                for (arm, rtol) in &pairs {
                    let _ = run_s04_once(&g, arm, *rtol, false);
                }
            }
            let k = pairs.len();
            let mut block_rows = Vec::with_capacity(blocks);
            for b in 0..blocks {
                let mut wall_map = serde_json::Map::new();
                let mut cpu_map = serde_json::Map::new();
                let mut order = Vec::with_capacity(k);
                for offset in 0..k {
                    let (arm, rtol) = &pairs[(b + offset) % k];
                    order.push(arm.clone());
                    let r = run_s04_once(&g, arm, *rtol, false);
                    assert_eq!(
                        r["result"]["success"].as_bool(),
                        Some(true),
                        "warm block failed for {arm}"
                    );
                    wall_map.insert(arm.clone(), r["wall_ns"].clone());
                    cpu_map.insert(arm.clone(), r["cpu_ns"].clone());
                }
                block_rows.push(json!({
                    "block": b,
                    "order": order,
                    "wall_ns": wall_map,
                    "cpu_ns": cpu_map,
                }));
            }
            println!(
                "{}",
                json!({
                    "case": g.id,
                    "warmups": warmups,
                    "blocks": block_rows,
                    "peak_bytes": peak_rss_bytes(),
                })
            );
        }
        "pilot-analytic" => {
            assert_eq!(args.len(), 6);
            let id: usize = args[1].parse().unwrap();
            let arm = args[2].as_str();
            let rtol: f64 = args[3].parse().unwrap();
            let sched = args[4].as_str();
            let calibrate = args[5] == "calibrate";
            println!(
                "{}",
                run_analytic_once(AnalyticModel::new(id), arm, rtol, sched, calibrate)
            );
        }
        "pilot-analytic-warm-blocks" => {
            assert_eq!(args.len(), 6);
            let id: usize = args[1].parse().unwrap();
            let sched = args[2].as_str();
            let pairs = parse_arm_rtol_pairs(&args[3]);
            let warmups: usize = args[4].parse().unwrap();
            let blocks: usize = args[5].parse().unwrap();
            let m = AnalyticModel::new(id);
            for _ in 0..warmups {
                for (arm, rtol) in &pairs {
                    let _ = run_analytic_once(m, arm, *rtol, sched, false);
                }
            }
            let k = pairs.len();
            let mut block_rows = Vec::with_capacity(blocks);
            for b in 0..blocks {
                let mut wall_map = serde_json::Map::new();
                let mut cpu_map = serde_json::Map::new();
                let mut order = Vec::with_capacity(k);
                for offset in 0..k {
                    let (arm, rtol) = &pairs[(b + offset) % k];
                    order.push(arm.clone());
                    let r = run_analytic_once(m, arm, *rtol, sched, false);
                    assert_eq!(
                        r["result"]["success"].as_bool(),
                        Some(true),
                        "warm analytic block failed for {arm}"
                    );
                    wall_map.insert(arm.clone(), r["wall_ns"].clone());
                    cpu_map.insert(arm.clone(), r["cpu_ns"].clone());
                }
                block_rows.push(json!({
                    "block": b,
                    "order": order,
                    "wall_ns": wall_map,
                    "cpu_ns": cpu_map,
                }));
            }
            println!(
                "{}",
                json!({
                    "case": format!("P{id}"),
                    "schedule": sched,
                    "warmups": warmups,
                    "blocks": block_rows,
                    "peak_bytes": peak_rss_bytes(),
                })
            );
        }
        "verify-fixture" => {
            assert_eq!(args.len(), 2);
            println!("{}", verify_fixture(&args[1]));
        }
        "self-test-negative" => {
            let out = run_negative_self_tests();
            println!("{out}");
            assert_eq!(
                out["all_pass"].as_bool(),
                Some(true),
                "self-test-negative failed"
            );
        }
        other => panic!("unknown subcommand: {other}"),
    }
}
