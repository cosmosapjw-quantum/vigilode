//! Dual-Track G1 physical-coordinate right-preconditioned GMRES benchmark & audit binary.
//! Evaluates G1 candidates against frozen controls on non-holdout training families ONLY.

use rodas5p_core::{
    CoreError, CoreResult, LinearSolverConfig, WorkCounters, rodas5p_coefficients, safe_l2,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, PhysicalKrylovConfig,
    Rodas5pMfFastWorkspace, RoutedRun, RoutingOptions, StagePreconditioner,
    integrate_rodas5p_routed_observed_with_options,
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
use vigilode::spatial::SeparablePreconditioner;

// ---------------------------------------------------------------------------
// Allocation tracking (gated off during pure timed runs / warm blocks)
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
// S04 Cartesian Dirichlet-Logistic grid (all 8 S04 cases)
// ---------------------------------------------------------------------------

const DECAY: f64 = 0.5;

#[derive(Clone)]
struct S04Grid {
    id: String,
    shape: Vec<usize>,
    n: usize,
    diff: f64,
    duration: f64,
    rows: Vec<Vec<(usize, f64)>>,
    diag: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
}

impl S04Grid {
    fn from_s04_id(id: &str) -> Option<Self> {
        match id {
            "E2" => Some(Self::new(id, vec![28, 36], 1.0, 0.03, 0.2, 0.0)),
            "E3" => Some(Self::new(id, vec![10, 12, 14], 1.0, 0.03, 0.2, 0.0)),
            "W2" => Some(Self::new(id, vec![28, 36], 1.05, 0.03, 0.2, 1.0)),
            "W3" => Some(Self::new(id, vec![10, 12, 14], 1.05, 0.03, 0.2, 1.0)),
            "N2" => Some(Self::new(id, vec![28, 36], 1.0, 0.03, 0.2, 1.0)),
            "N3" => Some(Self::new(id, vec![10, 12, 14], 1.0, 0.03, 0.2, 1.0)),
            "X2" => Some(Self::new(id, vec![28, 36], 1.5, 0.03, 0.2, 1.0)),
            "R3" => Some(Self::new(id, vec![10, 12, 14], 1.0, 0.015, 0.1, 32.0)),
            _ => None,
        }
    }

    fn new(id: &str, shape: Vec<usize>, k: f64, diff: f64, duration: f64, q_scale: f64) -> Self {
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
                let h = 1.0 / (shape[a] + 1) as f64;
                let rate = diff / (h * h);
                bump *= (PI * (j + 1) as f64 * h).sin();
                parity += j;
                for side in [-1i32, 1] {
                    if (side < 0 && j == 0) || (side > 0 && j + 1 == shape[a]) {
                        total += rate * coeff(i);
                    } else {
                        let nj = if side < 0 { j - 1 } else { j + 1 };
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
            y0.push(
                0.1 + bump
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
            diff,
            duration,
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

    fn potential_mean(&self) -> f64 {
        let sum: f64 = (0..self.n)
            .map(|i| -self.q[i] * (1.0 - 2.0 * self.y0[i]))
            .sum();
        sum / self.n as f64
    }

    fn preconditioner(&self) -> Box<dyn StagePreconditioner> {
        let h: Vec<f64> = self.shape.iter().map(|&m| 1.0 / (m + 1) as f64).collect();
        let rate = -DECAY - self.potential_mean();
        let sep = if self.shape.len() == 2 {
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
        };
        sep.operator()
    }
}

// ---------------------------------------------------------------------------
// 5 non-holdout generic stiff training cases (n=48, distinct from holdout)
// + JVP-free constant-shift diagonal StagePreconditioner
// ---------------------------------------------------------------------------

struct ConstantDiagonalStagePc {
    id: &'static str,
    diag: Vec<f64>,
    shift: f64,
}

impl ConstantDiagonalStagePc {
    fn boxed(id: &'static str, diag: Vec<f64>) -> Box<dyn StagePreconditioner> {
        Box::new(Self {
            id,
            diag,
            shift: f64::NAN,
        })
    }
}

impl StagePreconditioner for ConstantDiagonalStagePc {
    fn dimension(&self) -> usize {
        self.diag.len()
    }
    fn id(&self) -> &'static str {
        self.id
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite()
            || self
                .diag
                .iter()
                .any(|d| !(shift - d).is_finite() || shift == *d)
        {
            return Err(CoreError::LinearSolve(
                "singular or non-finite shift in ConstantDiagonalStagePc".into(),
            ));
        }
        self.shift = shift;
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        for (v, d) in x.iter_mut().zip(&self.diag) {
            *v /= self.shift - d;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(Self {
            id: self.id,
            diag: self.diag.clone(),
            shift: f64::NAN,
        })
    }
}

#[derive(Clone)]
struct GTrainModel {
    id: &'static str,
    family: &'static str,
    n: usize,
    rate: f64,
    omega: f64,
    coupling: f64,
    duration: f64,
}

impl GTrainModel {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "G_TR_DIAG_48" => Some(Self {
                id: "G_TR_DIAG_48",
                family: "linear_diagonal",
                n: 48,
                rate: 1000.0,
                omega: 0.0,
                coupling: 0.0,
                duration: 0.5,
            }),
            "G_TR_ROT_48" => Some(Self {
                id: "G_TR_ROT_48",
                family: "damped_rotation",
                n: 48,
                rate: 2.0,
                omega: 60.0,
                coupling: 0.0,
                duration: 0.5,
            }),
            "G_TR_NONNORMAL_48" => Some(Self {
                id: "G_TR_NONNORMAL_48",
                family: "nonnormal_chain",
                n: 48,
                rate: 80.0,
                omega: 0.0,
                coupling: 60.0,
                duration: 0.4,
            }),
            "G_TR_REENTRANT_48" => Some(Self {
                id: "G_TR_REENTRANT_48",
                family: "reentrant_tracking",
                n: 48,
                rate: 150.0,
                omega: 10.0,
                coupling: 0.1,
                duration: 0.6,
            }),
            "G_TR_MIXED_48" => Some(Self {
                id: "G_TR_MIXED_48",
                family: "mixed_blocks",
                n: 48,
                rate: 120.0,
                omega: 50.0,
                coupling: 12.0,
                duration: 0.4,
            }),
            _ => None,
        }
    }

    fn is_autonomous(&self) -> bool {
        self.family != "reentrant_tracking"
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

    fn y0(&self) -> Vec<f64> {
        if self.is_autonomous() {
            (0..self.n)
                .map(|i| (0.1 * (i + 1) as f64).sin() + 0.25 * (0.17 * (i + 1) as f64).cos())
                .collect()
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
            "damped_rotation" | "mixed_blocks" => {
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
            "reentrant_tracking" => {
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
            other => panic!("unknown GTrainModel family: {other}"),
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

    fn preconditioner(&self) -> Box<dyn StagePreconditioner> {
        let diag: Vec<f64> = match self.family {
            "linear_diagonal" => (0..self.n)
                .map(|i| {
                    let expo = if self.n > 1 {
                        i as f64 / (self.n - 1) as f64
                    } else {
                        0.0
                    };
                    -self.rate.powf(expo)
                })
                .collect(),
            "reentrant_tracking" => (0..self.n)
                .map(|i| {
                    let frac = if self.n > 1 {
                        i as f64 / (self.n - 1) as f64
                    } else {
                        0.0
                    };
                    -self.rate * (0.2 + 0.8 * frac)
                })
                .collect(),
            _ => vec![-self.rate; self.n],
        };
        ConstantDiagonalStagePc::boxed("g-train-constant-diagonal", diag)
    }
}

// ---------------------------------------------------------------------------
// 4 B0 analytic cases (P1, P3, P8, P9)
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
    fn from_id(id: &str) -> Option<Self> {
        let num = match id {
            "P1" => 1,
            "P3" => 3,
            "P8" => 8,
            "P9" => 9,
            _ => return None,
        };
        Some(Self::new(num))
    }

    fn new(id: usize) -> Self {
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
// Unified case builder (non-holdout training cases ONLY)
// ---------------------------------------------------------------------------

type TimeDerivCallback = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

#[expect(
    clippy::large_enum_variant,
    reason = "preserve inline stack layout in zero-allocation historical benchmark driver"
)]
enum CaseSpec {
    S04(Arc<S04Grid>),
    GTrain(Arc<GTrainModel>),
    Analytic(AnalyticModel),
}

impl CaseSpec {
    fn from_id(id: &str) -> Self {
        if let Some(g) = S04Grid::from_s04_id(id) {
            Self::S04(Arc::new(g))
        } else if let Some(m) = GTrainModel::from_id(id) {
            Self::GTrain(Arc::new(m))
        } else if let Some(a) = AnalyticModel::from_id(id) {
            Self::Analytic(a)
        } else {
            panic!("unsupported non-holdout case_id: {id}");
        }
    }

    fn case_id(&self) -> String {
        match self {
            Self::S04(g) => g.id.clone(),
            Self::GTrain(m) => m.id.to_string(),
            Self::Analytic(a) => format!("P{}", a.id),
        }
    }

    fn dimension(&self) -> usize {
        match self {
            Self::S04(g) => g.n,
            Self::GTrain(m) => m.n,
            Self::Analytic(a) => a.n,
        }
    }

    fn duration(&self) -> f64 {
        match self {
            Self::S04(g) => g.duration,
            Self::GTrain(m) => m.duration,
            Self::Analytic(_) => 1.0,
        }
    }

    fn y0(&self) -> Vec<f64> {
        match self {
            Self::S04(g) => g.y0.clone(),
            Self::GTrain(m) => m.y0(),
            Self::Analytic(a) => a.y0(),
        }
    }

    fn output_times(&self) -> Vec<f64> {
        let tf = self.duration();
        match self {
            Self::S04(_) => vec![0.0, tf],
            Self::GTrain(_) | Self::Analytic(_) => uniform11_times(tf),
        }
    }

    fn initial_step(&self) -> f64 {
        match self {
            Self::S04(_) => 1.0e-6,
            Self::GTrain(_) => 1.0e-4,
            Self::Analytic(_) => 1.0e-3,
        }
    }

    fn max_attempts(&self) -> usize {
        match self {
            Self::S04(_) => 10_000,
            Self::GTrain(_) => 50_000,
            Self::Analytic(_) => 100_000,
        }
    }

    fn preconditioner(&self) -> Option<Box<dyn StagePreconditioner>> {
        match self {
            Self::S04(g) => Some(g.preconditioner()),
            Self::GTrain(m) => Some(m.preconditioner()),
            Self::Analytic(_) => None,
        }
    }

    fn build_ode(&self) -> OdeProblem {
        match self {
            Self::S04(g) => {
                let gr = Arc::clone(g);
                let gj = Arc::clone(g);
                OdeProblem::new(
                    g.id.clone(),
                    g.n,
                    Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
                        track_callback(|| {
                            gr.rhs(y, out);
                            Ok(())
                        })
                    }),
                    None,
                    None,
                    Some(Arc::new(
                        move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                            track_callback(|| {
                                gj.jvp(y, v, out);
                                Ok(())
                            })
                        },
                    )),
                    None,
                    true,
                    None,
                    None,
                )
                .unwrap()
            }
            Self::GTrain(m) => {
                let mr = Arc::clone(m);
                let mj = Arc::clone(m);
                let mt = Arc::clone(m);
                let auto = m.is_autonomous();
                let df_dt_cb: Option<TimeDerivCallback> = if auto {
                    None
                } else {
                    Some(Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                        track_callback(|| {
                            mt.df_dt(t, y, out);
                            Ok(())
                        })
                    }))
                };
                OdeProblem::new(
                    m.id,
                    m.n,
                    Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                        track_callback(|| {
                            mr.rhs(t, y, out);
                            Ok(())
                        })
                    }),
                    None,
                    None,
                    Some(Arc::new(
                        move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                            track_callback(|| {
                                mj.jvp(t, y, v, out);
                                Ok(())
                            })
                        },
                    )),
                    df_dt_cb,
                    auto,
                    None,
                    None,
                )
                .unwrap()
            }
            Self::Analytic(a) => {
                let a1 = *a;
                let a2 = *a;
                OdeProblem::new(
                    format!("P{}", a.id),
                    a.n,
                    Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
                        track_callback(|| {
                            a1.rhs(y, out);
                            Ok(())
                        })
                    }),
                    None,
                    None,
                    Some(Arc::new(
                        move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                            track_callback(|| {
                                a2.jvp(y, v, out);
                                Ok(())
                            })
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
    }

    fn eval_probe(&self, t: f64, y: &[f64], v: &[f64]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let n = self.dimension();
        let mut rhs = vec![0.0; n];
        let mut jvp = vec![0.0; n];
        let mut dfdt = vec![0.0; n];
        match self {
            Self::S04(g) => {
                g.rhs(y, &mut rhs);
                g.jvp(y, v, &mut jvp);
            }
            Self::GTrain(m) => {
                m.rhs(t, y, &mut rhs);
                m.jvp(t, y, v, &mut jvp);
                m.df_dt(t, y, &mut dfdt);
            }
            Self::Analytic(a) => {
                a.rhs(y, &mut rhs);
                a.jvp(y, v, &mut jvp);
            }
        }
        (rhs, jvp, dfdt)
    }
}

fn uniform11_times(tf: f64) -> Vec<f64> {
    (0..=10)
        .map(|k| if k == 10 { tf } else { tf * (k as f64) / 10.0 })
        .collect()
}

// ---------------------------------------------------------------------------
// Arm configuration and execution
// ---------------------------------------------------------------------------

fn linear_config() -> LinearSolverConfig {
    RoutingOptions::default().matrix_free
}

fn arm_uses_pc(arm: &str) -> bool {
    matches!(
        arm,
        "pc" | "pc_reuse"
            | "s04_dc1"
            | "s04_dc2"
            | "g1_cand1_phys_exit_r40"
            | "g1_cand2_phys_zero_r40"
    )
}

fn configure_mf_workspace(
    ws: &mut Rodas5pMfFastWorkspace,
    arm: &str,
    pc: Option<Box<dyn StagePreconditioner>>,
) -> CoreResult<()> {
    match arm {
        "p2" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::RecomputeFinal);
        }
        "p2_reuse" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        }
        "pc" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::RecomputeFinal);
            ws.set_stage_preconditioner(pc)?;
        }
        "pc_reuse" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            ws.set_stage_preconditioner(pc)?;
        }
        "s04_dc1" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            ws.set_stage_preconditioner(pc)?;
            ws.set_defect_corrections(1)?;
        }
        "s04_dc2" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            ws.set_stage_preconditioner(pc)?;
            ws.set_defect_corrections(2)?;
        }
        "g1_cand1_phys_exit_r40" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            ws.set_stage_preconditioner(pc)?;
            ws.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(40),
            }))?;
        }
        "g1_cand2_phys_zero_r40" => {
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            ws.set_stage_preconditioner(pc)?;
            ws.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: false,
                restart_cap: Some(40),
            }))?;
        }
        other => {
            return Err(CoreError::InvalidInput(format!(
                "unsupported workspace arm: {other}"
            )));
        }
    }
    Ok(())
}

fn workspace_bytes_json(ws: &Rodas5pMfFastWorkspace) -> Value {
    let kb = ws.krylov_workspace_bytes();
    json!({
        "gmres_bytes": kb.gmres_bytes,
        "lgmres_bytes": kb.lgmres_bytes,
        "gcrodr_bytes": kb.gcrodr_bytes,
        "staged_bytes": kb.staged_bytes,
        "lgmres_into_bytes": kb.lgmres_into_bytes,
        "attempt_snapshot_bytes": kb.attempt_snapshot_bytes,
        "driver_scratch_bytes": kb.driver_scratch_bytes,
        "cached_state_bytes": kb.cached_state_bytes,
        "least_squares_bytes": kb.least_squares_bytes,
        "total": kb.total(),
    })
}

fn run_solve_once(case: &CaseSpec, arm: &str, rtol: f64, track_alloc: bool) -> Value {
    let tf = case.duration();
    let y0 = case.y0();
    let times = case.output_times();
    let lin = linear_config();

    let wall_t0 = Instant::now();
    let cpu_t0 = process_cpu_ns();

    let (body, alloc) = with_alloc_tracking(track_alloc, || {
        let adaptive = AdaptiveStepConfig {
            atol: 1.0e-3 * rtol,
            rtol,
            initial_step: case.initial_step(),
            max_attempts: case.max_attempts(),
            ..AdaptiveStepConfig::default()
        };
        let schedule = OutputSchedule::new(times.clone()).unwrap();
        let ode = case.build_ode();

        match arm {
            "protected_jf" => {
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
                        let (attempts, accepted, rejected, driver) = match &routed.run {
                            RoutedRun::MatrixFree(r) => {
                                (r.attempts, r.accepted_steps, r.rejected_steps, r.driver)
                            }
                            RoutedRun::Dense(r) => {
                                (r.attempts, r.accepted_steps, r.rejected_steps, r.driver)
                            }
                            RoutedRun::Banded(r) => (
                                r.fast.attempts,
                                r.fast.accepted_steps,
                                r.fast.rejected_steps,
                                r.fast.driver,
                            ),
                        };
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "times": obs.t,
                            "y_out": obs.y,
                            "endpoint": obs.y.last(),
                            "attempts": attempts,
                            "accepted_steps": accepted,
                            "rejected_steps": rejected,
                            "driver": driver,
                            "work": obs.counters,
                            "stage_stats": Value::Null,
                            "physical_stats": Value::Null,
                            "defect_stats": Value::Null,
                            "pc_work": Value::Null,
                            "workspace_bytes": Value::Null,
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                        "times": Value::Null,
                        "y_out": Value::Null,
                        "work": Value::Null,
                        "stage_stats": Value::Null,
                        "physical_stats": Value::Null,
                        "defect_stats": Value::Null,
                        "workspace_bytes": Value::Null,
                    }),
                }
            }
            "sequential_mf_ref" => {
                match integrate_sequential_matrix_free_adaptive_observed(
                    &ode,
                    (0.0, tf),
                    &y0,
                    &lin,
                    &adaptive,
                    &schedule,
                ) {
                    Ok(r) => {
                        let obs = &r.observed;
                        let ok = obs.success
                            && obs.t.len() == times.len()
                            && obs.t.last() == Some(&tf)
                            && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "times": obs.t,
                            "y_out": obs.y,
                            "endpoint": obs.y.last(),
                            "work": obs.counters,
                            "diagnostics": r.diagnostics,
                            "stage_stats": Value::Null,
                            "physical_stats": Value::Null,
                            "defect_stats": Value::Null,
                            "pc_work": Value::Null,
                            "workspace_bytes": Value::Null,
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                        "times": Value::Null,
                        "y_out": Value::Null,
                        "work": Value::Null,
                        "stage_stats": Value::Null,
                        "physical_stats": Value::Null,
                        "defect_stats": Value::Null,
                        "workspace_bytes": Value::Null,
                    }),
                }
            }
            _ => {
                let mut ws = Rodas5pMfFastWorkspace::new(&ode, &lin).unwrap();
                let pc = case.preconditioner();
                if arm_uses_pc(arm)
                    && pc.is_none()
                    && !matches!(arm, "g1_cand1_phys_exit_r40" | "g1_cand2_phys_zero_r40")
                {
                    return json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": format!("arm {arm} requires a stage preconditioner, none available for {}", case.case_id()),
                        "times": Value::Null,
                        "y_out": Value::Null,
                        "work": Value::Null,
                        "stage_stats": Value::Null,
                        "physical_stats": Value::Null,
                        "defect_stats": Value::Null,
                        "workspace_bytes": workspace_bytes_json(&ws),
                    });
                }
                if let Err(e) = configure_mf_workspace(&mut ws, arm, pc) {
                    return json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                        "times": Value::Null,
                        "y_out": Value::Null,
                        "work": Value::Null,
                        "stage_stats": Value::Null,
                        "physical_stats": Value::Null,
                        "defect_stats": Value::Null,
                        "workspace_bytes": workspace_bytes_json(&ws),
                    });
                }
                match ws.integrate_observed(&ode, (0.0, tf), &y0, &adaptive, &schedule) {
                    Ok(s) => {
                        let obs = &s.observed;
                        let ok = obs.success
                            && obs.t.len() == times.len()
                            && obs.t.last() == Some(&tf)
                            && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "times": obs.t,
                            "y_out": obs.y,
                            "endpoint": obs.y.last(),
                            "attempts": s.attempts,
                            "accepted_steps": s.accepted_steps,
                            "rejected_steps": s.rejected_steps,
                            "driver": s.driver,
                            "work": obs.counters,
                            "stage_stats": ws.stage_solve_policy_statistics(),
                            "physical_stats": ws.physical_krylov_statistics(),
                            "defect_stats": ws.defect_correction_statistics(),
                            "pc_work": ws.stage_preconditioner_work(),
                            "workspace_bytes": workspace_bytes_json(&ws),
                        })
                    }
                    Err(e) => json!({
                        "status": "typed_failure",
                        "success": false,
                        "error": e.to_string(),
                        "times": Value::Null,
                        "y_out": Value::Null,
                        "work": Value::Null,
                        "stage_stats": ws.stage_solve_policy_statistics(),
                        "physical_stats": ws.physical_krylov_statistics(),
                        "defect_stats": ws.defect_correction_statistics(),
                        "pc_work": ws.stage_preconditioner_work(),
                        "workspace_bytes": workspace_bytes_json(&ws),
                    }),
                }
            }
        }
    });

    let wall_ns = wall_t0.elapsed().as_nanos() as u64;
    let cpu_ns = process_cpu_ns().saturating_sub(cpu_t0);

    json!({
        "case_id": case.case_id(),
        "n": case.dimension(),
        "arm": arm,
        "rtol": rtol,
        "status": body["status"],
        "success": body["success"],
        "error": body.get("error").cloned().unwrap_or(Value::Null),
        "times": body["times"],
        "y_out": body["y_out"],
        "endpoint": body.get("endpoint").cloned().unwrap_or(Value::Null),
        "wall_ns": wall_ns,
        "cpu_ns": cpu_ns,
        "attempts": body.get("attempts").cloned().unwrap_or(Value::Null),
        "accepted_steps": body.get("accepted_steps").cloned().unwrap_or(Value::Null),
        "rejected_steps": body.get("rejected_steps").cloned().unwrap_or(Value::Null),
        "diagnostics": body.get("diagnostics").cloned().unwrap_or(Value::Null),
        "work": body["work"],
        "stage_stats": body["stage_stats"],
        "physical_stats": body["physical_stats"],
        "defect_stats": body["defect_stats"],
        "pc_work": body.get("pc_work").cloned().unwrap_or(Value::Null),
        "workspace_bytes": body["workspace_bytes"],
        "alloc": alloc,
        "peak_rss_bytes": peak_rss_bytes(),
    })
}

fn run_stage_audit(case: &CaseSpec, arm: &str, h: f64) -> Value {
    let n = case.dimension();
    let y0 = case.y0();
    let lin = linear_config();
    let ode = case.build_ode();
    let mut ws = Rodas5pMfFastWorkspace::new(&ode, &lin).unwrap();
    let pc = case.preconditioner();
    if arm == "protected_jf" {
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(MfStageSolvePolicy::Shipped)
            .unwrap();
    } else {
        configure_mf_workspace(&mut ws, arm, pc).unwrap();
    }
    ws.set_stage_solve_records(true);
    let mut counters = WorkCounters::default();
    let err_norm = ws
        .attempt(&ode, 0.0, &y0, h, true, None, 1e-8, 1e-5, &mut counters)
        .unwrap();
    let cf = rodas5p_coefficients().unwrap();
    let stages: Vec<Vec<f64>> = (0..8).map(|i| ws.stage(i).to_vec()).collect();
    let records: Vec<Value> = ws
        .stage_solve_records()
        .unwrap_or(&[])
        .iter()
        .map(|r| {
            json!({
                "stage": r.stage,
                "right_norm": r.right_norm,
                "threshold": r.threshold,
                "residual_norm": r.residual_norm,
                "projected_residual": r.projected_residual,
                "columns": r.columns,
                "cycles": r.cycles,
                "failed_confirmations": r.failed_confirmations,
            })
        })
        .collect();
    json!({
        "case_id": case.case_id(),
        "arm": arm,
        "n": n,
        "h": h,
        "gamma": cf.gamma,
        "linear_rtol": lin.rtol,
        "linear_atol": lin.atol,
        "y0": y0,
        "y0_norm": safe_l2(&y0),
        "error_norm": err_norm,
        "stages": stages,
        "stage_records": records,
        "work": counters,
        "stage_stats": ws.stage_solve_policy_statistics(),
        "physical_stats": ws.physical_krylov_statistics(),
        "defect_stats": ws.defect_correction_statistics(),
        "pc_work": ws.stage_preconditioner_work(),
        "workspace_bytes": workspace_bytes_json(&ws),
    })
}

fn run_source(case: &CaseSpec) -> Value {
    let n = case.dimension();
    let y0 = case.y0();
    let t_probe = match case {
        CaseSpec::GTrain(_) => 0.17,
        _ => 0.0,
    };
    let y_alt: Vec<f64> = y0.iter().map(|x| 0.8 * x).collect();
    let v_alt: Vec<f64> = (0..n).map(|i| ((i % 17) as f64 - 8.0) / 16.0).collect();
    let dirs = [vec![1.0; n], v_alt];
    let mut probes = Vec::new();
    for (t, y) in [(0.0, &y0), (t_probe, &y_alt)] {
        let mut jvps = Vec::new();
        let mut rhs_out = Vec::new();
        let mut dfdt_out = Vec::new();
        for (idx, d) in dirs.iter().enumerate() {
            let (r, j, dt) = case.eval_probe(t, y, d);
            if idx == 0 {
                rhs_out = r;
                dfdt_out = dt;
            }
            jvps.push(j);
        }
        probes.push(json!({
            "t": t,
            "y": y,
            "rhs": rhs_out,
            "df_dt": dfdt_out,
            "jvps": jvps,
        }));
    }
    json!({
        "case_id": case.case_id(),
        "n": n,
        "T": case.duration(),
        "output_times": case.output_times(),
        "y0": y0,
        "directions": dirs,
        "probes": probes,
    })
}

fn parse_arm_rtol_spec(spec: &str) -> (String, f64) {
    let (arm, tol) = spec
        .split_once(':')
        .or_else(|| spec.split_once('='))
        .expect("arm:rtol pair");
    (arm.to_string(), tol.parse::<f64>().expect("valid rtol"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(!args.is_empty(), "subcommand required");
    match args[0].as_str() {
        "source" => {
            assert_eq!(args.len(), 2, "usage: source <case_id>");
            let case = CaseSpec::from_id(&args[1]);
            println!("{}", run_source(&case));
        }
        "stage-audit" => {
            assert_eq!(args.len(), 4, "usage: stage-audit <case_id> <arm> <h>");
            let case = CaseSpec::from_id(&args[1]);
            let arm = args[2].as_str();
            let h: f64 = args[3].parse().expect("valid h");
            println!("{}", run_stage_audit(&case, arm, h));
        }
        "solve" => {
            assert!(
                args.len() == 4 || (args.len() == 5 && args[4] == "--track-alloc"),
                "usage: solve <case_id> <arm> <rtol> [--track-alloc]"
            );
            let case = CaseSpec::from_id(&args[1]);
            let arm = args[2].as_str();
            let rtol: f64 = args[3].parse().expect("valid rtol");
            let track_alloc = args.len() == 5;
            println!("{}", run_solve_once(&case, arm, rtol, track_alloc));
        }
        "bench" => {
            assert!(
                args.len() >= 5,
                "usage: bench <case_id> <warmups> <blocks> <arm1:rtol1> [<arm2:rtol2> ...]"
            );
            let case = CaseSpec::from_id(&args[1]);
            let warmups: usize = args[2].parse().expect("valid warmups");
            let blocks: usize = args[3].parse().expect("valid blocks");
            let pairs: Vec<(String, f64)> =
                args[4..].iter().map(|s| parse_arm_rtol_spec(s)).collect();

            for _ in 0..warmups {
                for (arm, rtol) in &pairs {
                    let _ = run_solve_once(&case, arm, *rtol, false);
                }
            }

            let k = pairs.len();
            let mut block_rows = Vec::with_capacity(blocks);
            for b in 0..blocks {
                let mut order = Vec::with_capacity(k);
                let mut results = serde_json::Map::new();
                for offset in 0..k {
                    let (arm, rtol) = &pairs[(b + offset) % k];
                    order.push(arm.clone());
                    let r = run_solve_once(&case, arm, *rtol, false);
                    assert_eq!(
                        r["success"].as_bool(),
                        Some(true),
                        "warm bench block failed for {arm} on {}: {}",
                        case.case_id(),
                        r
                    );
                    results.insert(
                        arm.clone(),
                        json!({
                            "rtol": rtol,
                            "wall_ns": r["wall_ns"],
                            "cpu_ns": r["cpu_ns"],
                            "work": r["work"],
                            "workspace_bytes": r["workspace_bytes"],
                        }),
                    );
                }
                block_rows.push(json!({
                    "block": b,
                    "order": order,
                    "arms": results,
                }));
            }
            println!(
                "{}",
                json!({
                    "case_id": case.case_id(),
                    "n": case.dimension(),
                    "warmups": warmups,
                    "blocks": block_rows,
                    "peak_rss_bytes": peak_rss_bytes(),
                })
            );
        }
        other => panic!("unknown subcommand: {other}"),
    }
}
