//! Dual-Track G4 frozen holdout qualification & original-G0 decision harness.
//!
//! Pure measurement wrapper (zero edits to solver crates, defaults, or policies).
//! Implements:
//! - All 12 G_holdout cases (G-H1..G-H12) + G-H9-MFG (manufactured order control)
//! - All 12 N13 analytic problems (P1..P12)
//! - All 4 internal G3 gate problems (IG3_QUADRATIC, IG3_COMPLEX_DAHLQUIST, IG3_OSC_PR, IG3_ADV_DIFF)
//! - Arms: protected_jf, p2_reuse, g3_cand1_current_w_poly, g3_cand2_composite_fastlane,
//!   sequential_mf_ref, rhs_only_fd

use rodas5p_core::{
    CoreResult, InitialGuess, LinearMethod, LinearSolverConfig, PreconditionerKind, WorkCounters,
    safe_l2,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FusedOrthogonalization, FusedPhiKrylovConfig, G3CompositeConfig,
    G3CurrentWConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, ParallelExecution,
    Rodas5pMfFastWorkspace, RoutedRun, RoutingOptions, complex_dahlquist_problem,
    integrate_g3_composite_fastlane_observed, integrate_rodas5p_routed_observed_with_options,
    integrate_sequential_matrix_free_adaptive_observed, oscillatory_prothero_robinson_problem,
    pexprb54s4_fused_step, semilinear_advection_diffusion_problem,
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
use vigilode::{Atol, CallbackError, Options, Problem, Rodas5p};

// ---------------------------------------------------------------------------
// Allocation tracking (gated strictly OFF during timed runs / warm blocks)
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
// G_holdout models G-H1..G-H12 + G-H9-MFG (zero-allocation callbacks)
// ---------------------------------------------------------------------------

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
            "G-H9-MFG" => Some(Self {
                id: "G-H9-MFG",
                family: "reentrant_tracking",
                n: 64,
                rate: 100.0,
                omega: 8.0,
                coupling: 0.1,
                duration: 1.0,
                manufactured: true,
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

    fn build_ode(&self) -> OdeProblem {
        let mr = Arc::new(self.clone());
        let mj = Arc::clone(&mr);
        let mt = Arc::clone(&mr);
        let auto = self.is_autonomous();
        type DfDtCallback = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
        let df_dt_cb: Option<DfDtCallback> = if auto {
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
            self.id,
            self.n,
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
}

// ---------------------------------------------------------------------------
// All 12 N13 Analytic models P1..P12 (zero-allocation callbacks)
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
            a: [[0.0; MAX_N]; MAX_N],
            b: [0.0; MAX_N],
            initial: [0.0; MAX_N],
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

    fn build_ode(&self) -> OdeProblem {
        let a1 = *self;
        let a2 = *self;
        OdeProblem::new(
            format!("P{}", self.id),
            self.n,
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

// ---------------------------------------------------------------------------
// 4 internal G3 fused adaptive gate cases (exact g3_fused_adaptive_gate.rs defs)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Ig3Case {
    id: &'static str,
    tf: f64,
    y0: Vec<f64>,
    ode: OdeProblem,
}

impl Ig3Case {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "IG3_QUADRATIC" => {
                let ode = OdeProblem::new(
                    "quadratic",
                    1,
                    Arc::new(|_: f64, y: &[f64], out: &mut [f64]| {
                        track_callback(|| {
                            out[0] = y[0] * y[0];
                            Ok(())
                        })
                    }),
                    None,
                    None,
                    Some(Arc::new(|_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                        track_callback(|| {
                            out[0] = 2.0 * y[0] * v[0];
                            Ok(())
                        })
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

// ---------------------------------------------------------------------------
// Unified case spec
// ---------------------------------------------------------------------------

enum CaseSpec {
    GHoldout(Arc<GHoldoutModel>),
    Analytic(Box<AnalyticModel>),
    Ig3(Arc<Ig3Case>),
}

impl CaseSpec {
    fn from_id(id: &str) -> Self {
        if let Some(m) = GHoldoutModel::from_id(id) {
            Self::GHoldout(Arc::new(m))
        } else if let Some(a) = AnalyticModel::from_id(id) {
            Self::Analytic(Box::new(a))
        } else if let Some(ig) = Ig3Case::from_id(id) {
            Self::Ig3(Arc::new(ig))
        } else {
            panic!("unsupported G4 case_id: {id}");
        }
    }

    fn case_id(&self) -> String {
        match self {
            Self::GHoldout(m) => m.id.to_string(),
            Self::Analytic(a) => format!("P{}", a.id),
            Self::Ig3(ig) => ig.id.to_string(),
        }
    }

    fn dimension(&self) -> usize {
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

    fn default_schedule(&self) -> &'static str {
        match self {
            Self::GHoldout(_) | Self::Analytic(_) => "uniform11",
            Self::Ig3(_) => "endpoint",
        }
    }

    fn output_times(&self, schedule_kind: &str) -> Vec<f64> {
        let tf = self.duration();
        match schedule_kind {
            "endpoint" => vec![0.0, tf],
            "uniform11" => uniform11_times(tf),
            other => panic!("unsupported schedule: {other}"),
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

    fn build_ode(&self) -> OdeProblem {
        match self {
            Self::GHoldout(m) => m.build_ode(),
            Self::Analytic(a) => a.build_ode(),
            Self::Ig3(ig) => ig.ode.clone(),
        }
    }

    fn exact_endpoint(&self) -> Option<Vec<f64>> {
        match self {
            Self::GHoldout(m) if m.manufactured => Some(m.y_star_vec(m.duration)),
            Self::Ig3(ig) => ig.ode.exact(ig.tf),
            _ => None,
        }
    }

    fn eval_probe(&self, t: f64, y: &[f64], v: &[f64]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let n = self.dimension();
        let mut rhs = vec![0.0; n];
        let mut jvp = vec![0.0; n];
        let mut dfdt = vec![0.0; n];
        match self {
            Self::GHoldout(m) => {
                m.rhs(t, y, &mut rhs);
                m.jvp(t, y, v, &mut jvp);
                m.df_dt(t, y, &mut dfdt);
            }
            Self::Analytic(a) => {
                a.rhs(y, &mut rhs);
                a.jvp(y, v, &mut jvp);
            }
            Self::Ig3(ig) => {
                let mut tmp = WorkCounters::default();
                ig.ode.eval_rhs_into(t, y, &mut rhs, &mut tmp).unwrap();
                if let Some(jvp_cb) = ig.ode.jvp_callback() {
                    jvp_cb(t, y, v, &mut jvp).unwrap();
                }
                ig.ode
                    .eval_partial_t_into(t, y, &mut dfdt, &mut tmp)
                    .unwrap();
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
// Arm execution & diagnostics
// ---------------------------------------------------------------------------

fn linear_config() -> LinearSolverConfig {
    let mut cfg = RoutingOptions::default().matrix_free;
    cfg.method = LinearMethod::Gmres;
    cfg.preconditioner = PreconditionerKind::None;
    cfg.x0_strategy = InitialGuess::Zero;
    cfg
}

fn mf_workspace_bytes_json(ws: &Rodas5pMfFastWorkspace) -> Value {
    let kb = ws.krylov_workspace_bytes();
    let cw = ws.current_w_projection_bytes();
    json!({
        "gmres_bytes": kb.gmres_bytes,
        "staged_bytes": kb.staged_bytes,
        "driver_scratch_bytes": kb.driver_scratch_bytes,
        "current_w_bytes": cw,
        "total": kb.total() + cw,
    })
}

fn typed_failure(error: impl Into<String>, workspace_bytes: Value) -> Value {
    json!({
        "status": "typed_failure",
        "success": false,
        "error": error.into(),
        "times": Value::Null,
        "y_out": Value::Null,
        "endpoint": Value::Null,
        "attempts": Value::Null,
        "accepted_steps": Value::Null,
        "rejected_steps": Value::Null,
        "driver": Value::Null,
        "work": Value::Null,
        "depth_stats": Value::Null,
        "current_w_stats": Value::Null,
        "composite_diagnostics": Value::Null,
        "workspace_bytes": workspace_bytes,
    })
}

fn fixed_depth_stats_json(depth: usize, stages: usize, attempts: u64, exact_exits: u64) -> Value {
    json!({
        "theoretical_critical_depth": depth,
        "stages_per_attempt": stages,
        "attempts_executed": attempts,
        "depth_median": depth,
        "depth_p95": depth,
        "fallback_fraction": 0.0,
        "phase_switch_fallback_fraction": 0.0,
        "non_shared_phi_fraction": 1.0,
        "exact_exit_stages": exact_exits,
    })
}

#[allow(clippy::too_many_arguments)]
fn run_rodas_arm(
    ode: &OdeProblem,
    tf: f64,
    y0: &[f64],
    times: &[f64],
    adaptive: &AdaptiveStepConfig,
    schedule: &OutputSchedule,
    g3_cw: Option<G3CurrentWConfig>,
) -> Value {
    let lin = linear_config();
    let mut ws = Rodas5pMfFastWorkspace::new(ode, &lin).unwrap();
    ws.set_gmres_into(true);
    if let Err(e) = ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling) {
        return typed_failure(e.to_string(), mf_workspace_bytes_json(&ws));
    }
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    if let Err(e) = ws.set_g3_current_w(g3_cw) {
        return typed_failure(e.to_string(), mf_workspace_bytes_json(&ws));
    }

    match ws.integrate_observed(ode, (0.0, tf), y0, adaptive, schedule) {
        Ok(s) => {
            let obs = &s.observed;
            let ok = obs.success
                && obs.t.len() == times.len()
                && obs.t.last() == Some(&tf)
                && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
            let cw_stats = ws.g3_current_w_statistics();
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
                "depth_stats": fixed_depth_stats_json(8, 8, s.attempts as u64, cw_stats.projection_exact_exits),
                "current_w_stats": cw_stats,
                "composite_diagnostics": Value::Null,
                "workspace_bytes": mf_workspace_bytes_json(&ws),
            })
        }
        Err(e) => typed_failure(e.to_string(), mf_workspace_bytes_json(&ws)),
    }
}

fn run_rhs_only_fd(
    case: &CaseSpec,
    tf: f64,
    y0: &[f64],
    times: &[f64],
    rtol: f64,
    atol: f64,
    schedule_kind: &str,
) -> Value {
    let n = case.dimension();
    let mut prob = match case {
        CaseSpec::GHoldout(m) => {
            let mc = Arc::clone(m);
            Problem::new(n, move |t: f64, y: &[f64], out: &mut [f64]| {
                track_callback(|| {
                    mc.rhs(t, y, out);
                    Ok::<(), CallbackError>(())
                })
            })
        }
        CaseSpec::Analytic(a) => {
            let ac = **a;
            Problem::new(n, move |_: f64, y: &[f64], out: &mut [f64]| {
                track_callback(|| {
                    ac.rhs(y, out);
                    Ok::<(), CallbackError>(())
                })
            })
        }
        CaseSpec::Ig3(ig) => {
            let igc = Arc::clone(ig);
            Problem::new(n, move |t: f64, y: &[f64], out: &mut [f64]| {
                track_callback(|| {
                    let mut tmp = WorkCounters::default();
                    igc.ode
                        .eval_rhs_into(t, y, out, &mut tmp)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))
                })
            })
        }
    };
    if case.is_autonomous() {
        prob = prob.autonomous();
    }
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0: case.initial_step(),
        max_steps: case.max_attempts(),
        dense_output: schedule_kind == "uniform11",
        ..Options::default()
    };

    match Rodas5p::solve(&prob, (0.0, tf), y0, &opts) {
        Ok(sol) => {
            let mut ok = sol.is_success();
            let ys: Vec<Vec<f64>> = if schedule_kind == "uniform11" {
                let mut rows = Vec::with_capacity(times.len());
                for &ti in times {
                    match sol.at(ti) {
                        Some(row) if row.iter().all(|v| v.is_finite()) => rows.push(row),
                        _ => {
                            ok = false;
                            break;
                        }
                    }
                }
                rows
            } else {
                match sol.final_state() {
                    Some(yf) if yf.iter().all(|v| v.is_finite()) => {
                        vec![y0.to_vec(), yf.to_vec()]
                    }
                    _ => {
                        ok = false;
                        Vec::new()
                    }
                }
            };
            let endpoint = ys.last().cloned();
            json!({
                "status": if ok { "success" } else { "numerical_failure" },
                "success": ok,
                "times": times,
                "y_out": ys,
                "endpoint": endpoint,
                "attempts": sol.stats.attempts,
                "accepted_steps": sol.stats.accepted_steps,
                "rejected_steps": sol.stats.rejected_steps,
                "driver": sol.stats.route.driver_id,
                "work": sol.stats.counters,
                "depth_stats": fixed_depth_stats_json(8, 8, sol.stats.attempts as u64, 0),
                "current_w_stats": Value::Null,
                "composite_diagnostics": Value::Null,
                "workspace_bytes": Value::Null,
            })
        }
        Err(e) => typed_failure(e.to_string(), Value::Null),
    }
}

fn run_solve_once(
    case: &CaseSpec,
    arm: &str,
    rtol: f64,
    atol: f64,
    schedule_kind: &str,
    track_alloc: bool,
) -> Value {
    let tf = case.duration();
    let y0 = case.y0();
    let times = case.output_times(schedule_kind);

    let wall_t0 = Instant::now();
    let cpu_t0 = process_cpu_ns();

    let (body, alloc) = with_alloc_tracking(track_alloc, || {
        let adaptive = AdaptiveStepConfig {
            atol,
            rtol,
            initial_step: case.initial_step(),
            max_attempts: case.max_attempts(),
            ..AdaptiveStepConfig::default()
        };
        let schedule = OutputSchedule::new(times.clone()).unwrap();

        if arm == "rhs_only_fd" {
            return run_rhs_only_fd(case, tf, &y0, &times, rtol, atol, schedule_kind);
        }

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
                            "depth_stats": fixed_depth_stats_json(8, 8, attempts as u64, 0),
                            "current_w_stats": Value::Null,
                            "composite_diagnostics": Value::Null,
                            "workspace_bytes": Value::Null,
                        })
                    }
                    Err(e) => typed_failure(e.to_string(), Value::Null),
                }
            }
            "p2_reuse" => run_rodas_arm(&ode, tf, &y0, &times, &adaptive, &schedule, None),
            "g3_cand1_current_w_poly" => run_rodas_arm(
                &ode,
                tf,
                &y0,
                &times,
                &adaptive,
                &schedule,
                Some(G3CurrentWConfig::default()),
            ),
            "g3_cand2_composite_fastlane" => {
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
                    Ok(res) => {
                        let obs = &res.observed;
                        let diag = &res.diagnostics;
                        let ok = obs.success
                            && obs.t.len() == times.len()
                            && obs.t.last() == Some(&tf)
                            && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                        let attempts = diag.phi_steps_accepted
                            + diag.phi_steps_rejected
                            + diag.rodas_steps_accepted
                            + diag.rodas_steps_rejected;
                        let phi_steps = diag.phi_steps_accepted;
                        let rodas_steps = diag.rodas_steps_accepted;
                        let total_exec = phi_steps + rodas_steps;
                        let non_shared_phi_fraction = if total_exec > 0 {
                            rodas_steps as f64 / total_exec as f64
                        } else {
                            0.0
                        };
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "times": obs.t,
                            "y_out": obs.y,
                            "endpoint": obs.y.last(),
                            "attempts": attempts,
                            "accepted_steps": total_exec,
                            "rejected_steps": diag.phi_steps_rejected + diag.rodas_steps_rejected,
                            "driver": "g3-composite-fastlane-v1",
                            "work": obs.counters,
                            "depth_stats": {
                                "depth_median": diag.depth_median,
                                "depth_p95": diag.depth_p95,
                                "phase_switches": diag.phase_switches,
                                "initial_phase": diag.initial_phase,
                                "shared_phi_steps": phi_steps,
                                "rodas_steps": rodas_steps,
                                "fallback_fraction": diag.fallback_fraction,
                                "phase_switch_fallback_fraction": diag.fallback_fraction,
                                "non_shared_phi_fraction": non_shared_phi_fraction,
                            },
                            "current_w_stats": res.current_w_stats,
                            "composite_diagnostics": diag,
                            "workspace_bytes": {"total": diag.workspace_bytes},
                        })
                    }
                    Err(e) => typed_failure(e.to_string(), Value::Null),
                }
            }
            "sequential_mf_ref" => {
                let n = case.dimension();
                let linear = LinearSolverConfig {
                    method: LinearMethod::Gmres,
                    restart: n,
                    maxiter: (2 * n).max(8),
                    preconditioner: PreconditionerKind::None,
                    ..LinearSolverConfig::default()
                };
                match integrate_sequential_matrix_free_adaptive_observed(
                    &ode,
                    (0.0, tf),
                    &y0,
                    &linear,
                    &adaptive,
                    &schedule,
                ) {
                    Ok(r) => {
                        let obs = &r.observed;
                        let ok = obs.success
                            && obs.t.len() == times.len()
                            && obs.t.last() == Some(&tf)
                            && obs.y.iter().all(|row| row.iter().all(|v| v.is_finite()));
                        let acc = r.diagnostics.accepted_macro_steps;
                        let rej = r.diagnostics.rejected_macro_steps;
                        let attempts = acc + rej;
                        json!({
                            "status": if ok { "success" } else { "numerical_failure" },
                            "success": ok,
                            "times": obs.t,
                            "y_out": obs.y,
                            "endpoint": obs.y.last(),
                            "attempts": attempts,
                            "accepted_steps": acc,
                            "rejected_steps": rej,
                            "driver": "sequential-mf-ref-v1",
                            "work": obs.counters,
                            "depth_stats": fixed_depth_stats_json(8, 8, attempts as u64, 0),
                            "current_w_stats": Value::Null,
                            "composite_diagnostics": Value::Null,
                            "workspace_bytes": Value::Null,
                        })
                    }
                    Err(e) => typed_failure(e.to_string(), Value::Null),
                }
            }
            other => typed_failure(format!("unsupported arm: {other}"), Value::Null),
        }
    });

    let wall_ns = wall_t0.elapsed().as_nanos() as u64;
    let cpu_ns = process_cpu_ns().saturating_sub(cpu_t0);

    json!({
        "case_id": case.case_id(),
        "n": case.dimension(),
        "arm": arm,
        "schedule": schedule_kind,
        "rtol": rtol,
        "atol": atol,
        "status": body["status"],
        "success": body["success"],
        "error": body.get("error").cloned().unwrap_or(Value::Null),
        "driver": body.get("driver").cloned().unwrap_or(Value::Null),
        "times": body["times"],
        "y_out": body["y_out"],
        "endpoint": body.get("endpoint").cloned().unwrap_or(Value::Null),
        "wall_ns": wall_ns,
        "cpu_ns": cpu_ns,
        "attempts": body.get("attempts").cloned().unwrap_or(Value::Null),
        "accepted_steps": body.get("accepted_steps").cloned().unwrap_or(Value::Null),
        "rejected_steps": body.get("rejected_steps").cloned().unwrap_or(Value::Null),
        "work": body["work"],
        "depth_stats": body["depth_stats"],
        "current_w_stats": body.get("current_w_stats").cloned().unwrap_or(Value::Null),
        "composite_diagnostics": body.get("composite_diagnostics").cloned().unwrap_or(Value::Null),
        "workspace_bytes": body["workspace_bytes"],
        "alloc": alloc,
        "peak_rss_bytes": peak_rss_bytes(),
    })
}

// ---------------------------------------------------------------------------
// Fixed-step convergence order ladders (C7)
// ---------------------------------------------------------------------------

fn run_order_ladder() -> Value {
    let case_ids = ["G-H1", "G-H3", "G-H5", "G-H9-MFG", "P8", "P11"];
    let tight_lin = LinearSolverConfig {
        rtol: 1.0e-13,
        atol: 1.0e-15,
        ..linear_config()
    };
    let steps_list = [8_usize, 16, 32, 64, 128];
    let mut case_rows = Vec::with_capacity(case_ids.len());

    for &cid in &case_ids {
        let case = CaseSpec::from_id(cid);
        let ode = case.build_ode();
        let tf = case.duration();
        let y0 = case.y0();
        let exact = case.exact_endpoint();
        let mut arm_rows = serde_json::Map::new();

        for arm_name in [
            "p2_reuse",
            "g3_cand1_current_w_poly",
            "g3_cand2_composite_fastlane",
        ] {
            let composite_cfg = G3CompositeConfig::for_rtol(1.0e-12);
            let phi_cfg = FusedPhiKrylovConfig {
                minimum_dimension: 2,
                maximum_dimension: (ode.dimension + 6).clamp(12, 48),
                dimension_increment: 2,
                relative_tolerance: 1.0e-12,
                absolute_tolerance: 1.0e-14,
                orthogonalization: FusedOrthogonalization::FullMgs,
                maximum_substeps: 16,
            };
            let exec = ParallelExecution::sequential();

            let mut entries = Vec::with_capacity(steps_list.len());
            for &n_steps in &steps_list {
                let h = tf / (n_steps as f64);
                let mut y = y0.clone();
                let mut counters = WorkCounters::default();
                let mut ok = true;
                let mut err_msg: Option<String> = None;

                let mut use_shared_phi = arm_name == "g3_cand2_composite_fastlane"
                    && ode.autonomous
                    && ode.dimension >= composite_cfg.min_shared_phi_dimension;

                let mut ws = Rodas5pMfFastWorkspace::new(&ode, &tight_lin).unwrap();
                ws.set_gmres_into(true);
                ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                    .unwrap();
                ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
                if matches!(
                    arm_name,
                    "g3_cand1_current_w_poly" | "g3_cand2_composite_fastlane"
                ) {
                    ws.set_g3_current_w(Some(G3CurrentWConfig::default()))
                        .unwrap();
                }

                for step in 0..n_steps {
                    let t = (step as f64) * h;
                    let step_h = if step + 1 == n_steps { tf - t } else { h };
                    if use_shared_phi {
                        match pexprb54s4_fused_step(&ode, t, &y, step_h, phi_cfg, &exec) {
                            Ok(rep) => {
                                counters.accumulate(rep.work);
                                counters.accepted_steps += 1;
                                y = rep.y_new;
                                let substeps: usize =
                                    rep.fused_phi_reports.iter().map(|e| e.substeps).sum();
                                if substeps > composite_cfg.max_phi_substeps_before_switch
                                    || rep.work.jvp_calls > composite_cfg.max_phi_jvps_before_switch
                                {
                                    use_shared_phi = false;
                                }
                            }
                            Err(_) => {
                                use_shared_phi = false;
                                match ws.attempt(
                                    &ode,
                                    t,
                                    &y,
                                    step_h,
                                    true,
                                    None,
                                    1e-12,
                                    1e-12,
                                    &mut counters,
                                ) {
                                    Ok(_) => {
                                        y.copy_from_slice(ws.y_new());
                                        counters.accepted_steps += 1;
                                    }
                                    Err(e) => {
                                        ok = false;
                                        err_msg = Some(e.to_string());
                                        break;
                                    }
                                }
                            }
                        }
                    } else {
                        match ws.attempt(
                            &ode,
                            t,
                            &y,
                            step_h,
                            true,
                            None,
                            1e-12,
                            1e-12,
                            &mut counters,
                        ) {
                            Ok(_) => {
                                y.copy_from_slice(ws.y_new());
                                counters.accepted_steps += 1;
                            }
                            Err(e) => {
                                ok = false;
                                err_msg = Some(e.to_string());
                                break;
                            }
                        }
                    }
                }
                let err_l2 = if ok {
                    exact.as_ref().map(|ex| {
                        let d: Vec<f64> = y.iter().zip(ex).map(|(a, b)| a - b).collect();
                        safe_l2(&d)
                    })
                } else {
                    None
                };
                entries.push(json!({
                    "n_steps": n_steps,
                    "h": h,
                    "success": ok,
                    "error": err_msg,
                    "y_out": if ok { json!([y0, y]) } else { Value::Null },
                    "y_final": if ok { json!(y) } else { Value::Null },
                    "error_l2": err_l2,
                    "work": counters,
                }));
            }
            arm_rows.insert(arm_name.into(), json!(entries));
        }

        if ode.autonomous {
            let n = ode.dimension;
            let phi_cfg = FusedPhiKrylovConfig {
                minimum_dimension: 2,
                maximum_dimension: (n + 6).clamp(12, 48),
                dimension_increment: 2,
                relative_tolerance: 1.0e-12,
                absolute_tolerance: 1.0e-14,
                orthogonalization: FusedOrthogonalization::FullMgs,
                maximum_substeps: 16,
            };
            let exec = ParallelExecution::sequential();
            let mut entries = Vec::with_capacity(steps_list.len());
            for &n_steps in &steps_list {
                let h = tf / (n_steps as f64);
                let mut y = y0.clone();
                let mut counters = WorkCounters::default();
                let mut ok = true;
                let mut err_msg: Option<String> = None;
                for step in 0..n_steps {
                    let t = (step as f64) * h;
                    let step_h = if step + 1 == n_steps { tf - t } else { h };
                    match pexprb54s4_fused_step(&ode, t, &y, step_h, phi_cfg, &exec) {
                        Ok(rep) => {
                            counters.accumulate(rep.work);
                            counters.accepted_steps += 1;
                            y = rep.y_new;
                        }
                        Err(e) => {
                            ok = false;
                            err_msg = Some(e.to_string());
                            break;
                        }
                    }
                }
                let err_l2 = if ok {
                    exact.as_ref().map(|ex| {
                        let d: Vec<f64> = y.iter().zip(ex).map(|(a, b)| a - b).collect();
                        safe_l2(&d)
                    })
                } else {
                    None
                };
                entries.push(json!({
                    "n_steps": n_steps,
                    "h": h,
                    "success": ok,
                    "error": err_msg,
                    "y_out": if ok { json!([y0, y]) } else { Value::Null },
                    "y_final": if ok { json!(y) } else { Value::Null },
                    "error_l2": err_l2,
                    "work": counters,
                }));
            }
            arm_rows.insert("pexprb54s4_fused".into(), json!(entries));
        } else {
            arm_rows.insert(
                "pexprb54s4_fused".into(),
                json!({"status": "skipped_nonautonomous", "autonomous": false}),
            );
        }

        case_rows.push(json!({
            "case_id": cid,
            "n": ode.dimension,
            "autonomous": ode.autonomous,
            "T": tf,
            "exact": exact,
            "arms": arm_rows,
        }));
    }

    json!({
        "schema": "vigilode-dual-g4-order-ladder-v1",
        "steps": steps_list,
        "cases": case_rows,
    })
}

// ---------------------------------------------------------------------------
// Source & CLI dispatch
// ---------------------------------------------------------------------------

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i] == name {
            return Some(args[i + 1].as_str());
        }
        i += 1;
    }
    None
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn parse_csv_f64(raw: &str, expected_len: usize) -> Vec<f64> {
    let vals: Vec<f64> = raw
        .split(',')
        .map(|s| s.trim().parse::<f64>().expect("valid float in csv"))
        .collect();
    if vals.len() == 1 && expected_len > 1 {
        vec![vals[0]; expected_len]
    } else {
        assert_eq!(vals.len(), expected_len, "csv float list length mismatch");
        vals
    }
}

fn run_source(case: &CaseSpec) -> Value {
    let n = case.dimension();
    let y0 = case.y0();
    let t_probe = (0.17 * case.duration()).min(0.17);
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
        "autonomous": case.is_autonomous(),
        "output_times": case.output_times(case.default_schedule()),
        "y0": y0,
        "directions": dirs,
        "probes": probes,
        "exact_endpoint": case.exact_endpoint(),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        !args.is_empty(),
        "subcommand required: source | run | bench | order"
    );
    match args[0].as_str() {
        "source" => {
            let case_id = flag_value(&args[1..], "--case")
                .or_else(|| args.get(1).map(String::as_str))
                .expect("usage: source <case_id>");
            let case = CaseSpec::from_id(case_id);
            println!("{}", run_source(&case));
        }
        "order" => {
            println!("{}", run_order_ladder());
        }
        "run" => {
            let case_id = flag_value(&args[1..], "--case").expect("--case required");
            let arm = flag_value(&args[1..], "--arm").expect("--arm required");
            let rtol: f64 = flag_value(&args[1..], "--rtol")
                .unwrap_or("1e-6")
                .parse()
                .expect("valid rtol");
            let atol: f64 = flag_value(&args[1..], "--atol")
                .map(|s| s.parse().expect("valid atol"))
                .unwrap_or(1.0e-3 * rtol);
            let case = CaseSpec::from_id(case_id);
            let schedule_kind =
                flag_value(&args[1..], "--schedule").unwrap_or_else(|| case.default_schedule());
            let track_alloc = has_flag(&args[1..], "--track-alloc");
            println!(
                "{}",
                run_solve_once(&case, arm, rtol, atol, schedule_kind, track_alloc)
            );
        }
        "bench" => {
            let case_id = flag_value(&args[1..], "--case").expect("--case required");
            let arms_raw = flag_value(&args[1..], "--arms").expect("--arms required");
            let arms: Vec<&str> = arms_raw.split(',').map(str::trim).collect();
            let rtols = parse_csv_f64(
                flag_value(&args[1..], "--rtols").unwrap_or("1e-6"),
                arms.len(),
            );
            let atols = match flag_value(&args[1..], "--atols") {
                Some(raw) => parse_csv_f64(raw, arms.len()),
                None => rtols.iter().map(|&r| 1.0e-3 * r).collect(),
            };
            let warmups: usize = flag_value(&args[1..], "--warmups")
                .unwrap_or("1")
                .parse()
                .expect("valid warmups");
            let blocks: usize = flag_value(&args[1..], "--blocks")
                .unwrap_or("2")
                .parse()
                .expect("valid blocks");

            let case = CaseSpec::from_id(case_id);
            let schedule_kind =
                flag_value(&args[1..], "--schedule").unwrap_or_else(|| case.default_schedule());
            let k = arms.len();

            for _ in 0..warmups {
                for idx in 0..k {
                    let _ = run_solve_once(
                        &case,
                        arms[idx],
                        rtols[idx],
                        atols[idx],
                        schedule_kind,
                        false,
                    );
                }
            }

            let mut block_rows = Vec::with_capacity(blocks);
            for b in 0..blocks {
                let mut order = Vec::with_capacity(k);
                let mut results = serde_json::Map::new();
                for offset in 0..k {
                    let idx = (b + offset) % k;
                    let arm = arms[idx];
                    order.push(arm.to_string());
                    let r =
                        run_solve_once(&case, arm, rtols[idx], atols[idx], schedule_kind, false);
                    assert_eq!(
                        r["success"].as_bool(),
                        Some(true),
                        "warm bench block failed for {arm} on {}: {}",
                        case.case_id(),
                        r
                    );
                    results.insert(
                        arm.to_string(),
                        json!({
                            "rtol": rtols[idx],
                            "atol": atols[idx],
                            "wall_ns": r["wall_ns"],
                            "cpu_ns": r["cpu_ns"],
                            "driver": r["driver"],
                            "work": r["work"],
                            "depth_stats": r["depth_stats"],
                            "current_w_stats": r["current_w_stats"],
                            "composite_diagnostics": r["composite_diagnostics"],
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
                    "schedule": schedule_kind,
                    "warmups": warmups,
                    "blocks": block_rows,
                    "peak_rss_bytes": peak_rss_bytes(),
                })
            );
        }
        other => panic!("unknown subcommand: {other}"),
    }
}
