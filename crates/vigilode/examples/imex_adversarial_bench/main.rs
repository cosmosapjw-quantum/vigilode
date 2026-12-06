//! Step 1 (`ADV-WS1`) Adversarial & Peer IMEX Benchmark Runner + Shared Fixture Exporter.
//!
//! Build:
//!   CARGO_TARGET_DIR=/tmp/vigilode-target-imex-frg cargo build --release --locked --offline -p vigilode --example imex_adversarial_bench
//!
//! Usage:
//!   imex_adversarial_bench --export-fixtures <dir>
//!   imex_adversarial_bench --run-rust --fixtures <dir> --out <json>

mod cases;
mod peers;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use cases::{
    ImexBenchCase, WallCapGuard, build_all_cases, non_nodal_dense_times, rel_l2_err,
    traj_rel_l2_err,
};
use peers::{
    ARK3_2_4L2SA_TABLEAU, ARK5_4_8L2SA_TABLEAU, ARS_4_4_3_TABLEAU, ArkPeerWorkspace,
    BPR_3_5_3_TABLEAU, IMEX_SSP3_4_3_3_TABLEAU, SbdfPeerWorkspace,
};
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreError, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, OutputSchedule,
};
use rodas5p_krylov::GmresConfig;
use serde::Deserialize;
use serde_json::{Value, json};
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::{Atol, Options, WorkRecord};

// ---------------------------------------------------------------------------
// Thread-local CountingAlloc with explicit positive control
// ---------------------------------------------------------------------------

struct CountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
    static THREAD_ALLOC_COUNT: Cell<u64> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, u64) {
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    THREAD_ALLOC_COUNT.with(|cnt| cnt.set(0));
    COUNT_THIS_THREAD.with(|flag| flag.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    let count = THREAD_ALLOC_COUNT.with(|cnt| cnt.get());
    (out, count)
}

fn positive_alloc_control() -> u64 {
    let (_v, allocs) = count_allocs_on_thread(|| {
        let v = Vec::<f64>::with_capacity(8);
        black_box(v)
    });
    assert!(
        allocs > 0,
        "CountingAlloc positive control failed: expected > 0 allocations, got {allocs}"
    );
    allocs
}

// ---------------------------------------------------------------------------
// Timing Helpers
// ---------------------------------------------------------------------------

const PER_CALL_WALL_CAP_S: f64 = 10.0;
const MAX_ADAPTIVE_ATTEMPTS: usize = 50_000;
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
// Binary Little-Endian Fixture I/O
// ---------------------------------------------------------------------------

fn write_f64_le(path: &Path, data: &[f64]) {
    let mut bytes = Vec::with_capacity(data.len() * 8);
    for &x in data {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    fs::write(path, bytes).expect("write f64 fixture");
}

fn write_i64_le(path: &Path, data: &[i64]) {
    let mut bytes = Vec::with_capacity(data.len() * 8);
    for &x in data {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    fs::write(path, bytes).expect("write i64 fixture");
}

fn read_f64_le(path: &Path) -> Vec<f64> {
    let bytes = fs::read(path).expect("read f64 fixture");
    assert_eq!(bytes.len() % 8, 0, "corrupt f64 fixture {:?}", path);
    bytes
        .chunks_exact(8)
        .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

// ---------------------------------------------------------------------------
// Arm Execution Abstraction
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ArmId {
    VigilodeRosImexArk43,
    VigilodeRosImexArk43Dc,
    RustPeerArk324L2Sa,
    RustPeerArk548L2Sa,
    RustPeerArs443,
    RustPeerImexSsp3433,
    RustPeerBpr353,
    RustPeerSbdf2,
    RustPeerSbdf3,
    VigilodeMfKrylovCurrentWv2,
    VigilodeMfKrylovNoRecycling,
}

impl ArmId {
    fn main_adaptive() -> [Self; 4] {
        [
            Self::VigilodeRosImexArk43,
            Self::VigilodeRosImexArk43Dc,
            Self::RustPeerArk324L2Sa,
            Self::RustPeerArk548L2Sa,
        ]
    }

    fn main_fixed() -> [Self; 5] {
        [
            Self::RustPeerArs443,
            Self::RustPeerImexSsp3433,
            Self::RustPeerBpr353,
            Self::RustPeerSbdf2,
            Self::RustPeerSbdf3,
        ]
    }

    fn krylov_track() -> [Self; 2] {
        [
            Self::VigilodeMfKrylovCurrentWv2,
            Self::VigilodeMfKrylovNoRecycling,
        ]
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::VigilodeRosImexArk43 => "vigilode_ros_imex_ark43",
            Self::VigilodeRosImexArk43Dc => "vigilode_ros_imex_ark43_dc",
            Self::RustPeerArk324L2Sa => "rust_peer_ark324l2sa",
            Self::RustPeerArk548L2Sa => "rust_peer_ark548l2sa",
            Self::RustPeerArs443 => "rust_peer_ars443",
            Self::RustPeerImexSsp3433 => "rust_peer_imex_ssp3_433",
            Self::RustPeerBpr353 => "rust_peer_bpr353",
            Self::RustPeerSbdf2 => "rust_peer_sbdf2",
            Self::RustPeerSbdf3 => "rust_peer_sbdf3",
            Self::VigilodeMfKrylovCurrentWv2 => "vigilode_mf_krylov_current_w_v2",
            Self::VigilodeMfKrylovNoRecycling => "vigilode_mf_krylov_no_recycling",
        }
    }

    fn is_adaptive(self) -> bool {
        matches!(
            self,
            Self::VigilodeRosImexArk43
                | Self::VigilodeRosImexArk43Dc
                | Self::RustPeerArk324L2Sa
                | Self::RustPeerArk548L2Sa
                | Self::VigilodeMfKrylovCurrentWv2
                | Self::VigilodeMfKrylovNoRecycling
        )
    }
}

#[derive(Clone, Copy, Debug)]
enum SweepParam {
    Adaptive { rtol: f64, atol: f64 },
    Fixed { n_steps: usize },
}

#[derive(Clone, Debug)]
struct SolveOutcome {
    success: bool,
    status: String,
    error_message: Option<String>,
    err_dense_l2: f64,
    err_endpoint_l2: f64,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    defect_sweeps_applied: u64,
    work: WorkRecord,
}

fn krylov_gmres_config() -> GmresConfig {
    GmresConfig {
        restart: 40,
        max_arnoldi: 400,
        rtol: 1.0e-8,
        atol: 1.0e-12,
    }
}

fn eval_errors(flat_y: &[f64], y_ref: &[Vec<f64>], n: usize) -> (f64, f64) {
    let m = y_ref.len();
    if flat_y.len() != m * n {
        return (f64::INFINITY, f64::INFINITY);
    }
    let mut dense_max = 0.0_f64;
    for k in 0..m {
        let e = rel_l2_err(&flat_y[k * n..(k + 1) * n], &y_ref[k]);
        dense_max = dense_max.max(e);
    }
    let ep = rel_l2_err(&flat_y[(m - 1) * n..m * n], &y_ref[m - 1]);
    (dense_max, ep)
}

type DenseRunOutcome = (Vec<f64>, usize, usize, usize, u64, WorkRecord);
type DenseRunError = (String, String);

#[expect(
    clippy::too_many_arguments,
    reason = "preserve flat benchmark driver parameters in imex_adversarial_bench runner"
)]
fn run_imex_rosenbrock_dense(
    case: &ImexBenchCase,
    y0: &[f64],
    times: &[f64],
    rtol: f64,
    atol: f64,
    initial_step: f64,
    max_attempts: usize,
    enable_dc: bool,
    krylov_recycling: Option<bool>,
    cap_s: f64,
) -> Result<DenseRunOutcome, DenseRunError> {
    let guard = WallCapGuard::new(cap_s);
    let prob = case.build_imex_problem(&guard);
    let mut lin = match krylov_recycling {
        Some(recycling) => case
            .build_krylov_linear(recycling, krylov_gmres_config())
            .expect("krylov track supported"),
        None => case.build_linear(),
    };
    let mut ws = ImexRosenbrockWorkspace::new(case.n)
        .map_err(|e| ("typed_failure".into(), e.to_string()))?;
    let sched = OutputSchedule::new(vec![0.0, case.tf]).unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step,
        max_attempts,
        ..AdaptiveStepConfig::default()
    };
    let cfg = ImexRosenbrockConfig {
        linear_rtol_factor: 0.005,
        enable_ros_defect_sweep: enable_dc,
    };
    match ws.integrate_dense_observed(
        &prob,
        lin.as_mut(),
        (0.0, case.tf),
        y0,
        &adaptive,
        &sched,
        &cfg,
    ) {
        Ok((res, segs)) => {
            if !res.observed.success {
                let status = if res.observed.message.contains("wall cap") {
                    "timeout"
                } else {
                    "numerical_failure"
                };
                return Err((status.into(), res.observed.message));
            }
            let mut flat = vec![0.0; times.len() * case.n];
            for (k, &tk) in times.iter().enumerate() {
                segs.evaluate_into(tk, &mut flat[k * case.n..(k + 1) * case.n])
                    .map_err(|e| ("numerical_failure".into(), e.to_string()))?;
            }
            Ok((
                flat,
                res.accepted_steps,
                res.rejected_steps,
                res.attempts,
                res.defect_sweeps_applied,
                WorkRecord::from(&res.observed.counters),
            ))
        }
        Err(CoreError::FatalCallback(msg)) => {
            let status = if msg.contains("wall cap") {
                "timeout"
            } else {
                "typed_failure"
            };
            Err((status.into(), msg))
        }
        Err(e) => Err(("typed_failure".into(), e.to_string())),
    }
}

fn execute_case_arm(
    case: &ImexBenchCase,
    arm: ArmId,
    param: SweepParam,
    y0: &[f64],
    times: &[f64],
    y_ref: &[Vec<f64>],
    cap_s: f64,
) -> SolveOutcome {
    let n = case.n;
    let err_outcome = |status: String, msg: String| SolveOutcome {
        success: false,
        status,
        error_message: Some(msg),
        err_dense_l2: f64::INFINITY,
        err_endpoint_l2: f64::INFINITY,
        accepted_steps: 0,
        rejected_steps: 0,
        attempts: 0,
        defect_sweeps_applied: 0,
        work: WorkRecord::default(),
    };

    match (arm, param) {
        (
            ArmId::VigilodeRosImexArk43
            | ArmId::VigilodeRosImexArk43Dc
            | ArmId::VigilodeMfKrylovCurrentWv2
            | ArmId::VigilodeMfKrylovNoRecycling,
            SweepParam::Adaptive { rtol, atol },
        ) => {
            let enable_dc = arm == ArmId::VigilodeRosImexArk43Dc;
            let krylov = match arm {
                ArmId::VigilodeMfKrylovCurrentWv2 => Some(true),
                ArmId::VigilodeMfKrylovNoRecycling => Some(false),
                _ => None,
            };
            match run_imex_rosenbrock_dense(
                case,
                y0,
                times,
                rtol,
                atol,
                1.0e-4,
                MAX_ADAPTIVE_ATTEMPTS,
                enable_dc,
                krylov,
                cap_s,
            ) {
                Ok((flat, acc, rej, att, sweeps, work)) => {
                    let (ed, ee) = eval_errors(&flat, y_ref, n);
                    let ok = ed.is_finite() && ee.is_finite();
                    SolveOutcome {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "nonfinite".into()
                        },
                        error_message: if ok {
                            None
                        } else {
                            Some("nonfinite trajectory".into())
                        },
                        err_dense_l2: ed,
                        err_endpoint_l2: ee,
                        accepted_steps: acc,
                        rejected_steps: rej,
                        attempts: att,
                        defect_sweeps_applied: sweeps,
                        work,
                    }
                }
                Err((status, msg)) => err_outcome(status, msg),
            }
        }
        (ArmId::RustPeerArk324L2Sa, SweepParam::Adaptive { rtol, atol }) => {
            let guard = WallCapGuard::new(cap_s);
            let prob = case.build_imex_problem(&guard);
            let mut lin = case.build_linear();
            let mut ws = ArkPeerWorkspace::<4>::new(n).unwrap();
            let mut flat = vec![0.0; times.len() * n];
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                initial_step: 1.0e-4,
                max_attempts: MAX_ADAPTIVE_ATTEMPTS,
                ..AdaptiveStepConfig::default()
            };
            match ws.integrate_adaptive_into(
                &ARK3_2_4L2SA_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, case.tf),
                y0,
                &adaptive,
                times,
                &mut flat,
            ) {
                Ok(st) if st.success => {
                    let (ed, ee) = eval_errors(&flat, y_ref, n);
                    let ok = ed.is_finite() && ee.is_finite();
                    SolveOutcome {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "nonfinite".into()
                        },
                        error_message: if ok {
                            None
                        } else {
                            Some("nonfinite trajectory".into())
                        },
                        err_dense_l2: ed,
                        err_endpoint_l2: ee,
                        accepted_steps: st.accepted_steps,
                        rejected_steps: st.rejected_steps,
                        attempts: st.attempts,
                        defect_sweeps_applied: 0,
                        work: WorkRecord::from(&st.counters),
                    }
                }
                Ok(st) => {
                    let status = if st.message.contains("wall cap") {
                        "timeout"
                    } else {
                        "numerical_failure"
                    };
                    err_outcome(status.into(), st.message.into_owned())
                }
                Err(e) => err_outcome("typed_failure".into(), e.to_string()),
            }
        }
        (ArmId::RustPeerArk548L2Sa, SweepParam::Adaptive { rtol, atol }) => {
            let guard = WallCapGuard::new(cap_s);
            let prob = case.build_imex_problem(&guard);
            let mut lin = case.build_linear();
            let mut ws = ArkPeerWorkspace::<8>::new(n).unwrap();
            let mut flat = vec![0.0; times.len() * n];
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                initial_step: 1.0e-4,
                max_attempts: MAX_ADAPTIVE_ATTEMPTS,
                ..AdaptiveStepConfig::default()
            };
            match ws.integrate_adaptive_into(
                &ARK5_4_8L2SA_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, case.tf),
                y0,
                &adaptive,
                times,
                &mut flat,
            ) {
                Ok(st) if st.success => {
                    let (ed, ee) = eval_errors(&flat, y_ref, n);
                    let ok = ed.is_finite() && ee.is_finite();
                    SolveOutcome {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "nonfinite".into()
                        },
                        error_message: if ok {
                            None
                        } else {
                            Some("nonfinite trajectory".into())
                        },
                        err_dense_l2: ed,
                        err_endpoint_l2: ee,
                        accepted_steps: st.accepted_steps,
                        rejected_steps: st.rejected_steps,
                        attempts: st.attempts,
                        defect_sweeps_applied: 0,
                        work: WorkRecord::from(&st.counters),
                    }
                }
                Ok(st) => {
                    let status = if st.message.contains("wall cap") {
                        "timeout"
                    } else {
                        "numerical_failure"
                    };
                    err_outcome(status.into(), st.message.into_owned())
                }
                Err(e) => err_outcome("typed_failure".into(), e.to_string()),
            }
        }
        (ArmId::RustPeerArs443, SweepParam::Fixed { n_steps }) => {
            run_fixed_ark_arm(case, &ARS_4_4_3_TABLEAU, y0, times, y_ref, n_steps, cap_s)
        }
        (ArmId::RustPeerImexSsp3433, SweepParam::Fixed { n_steps }) => run_fixed_ark_arm(
            case,
            &IMEX_SSP3_4_3_3_TABLEAU,
            y0,
            times,
            y_ref,
            n_steps,
            cap_s,
        ),
        (ArmId::RustPeerBpr353, SweepParam::Fixed { n_steps }) => {
            run_fixed_ark_arm(case, &BPR_3_5_3_TABLEAU, y0, times, y_ref, n_steps, cap_s)
        }
        (ArmId::RustPeerSbdf2 | ArmId::RustPeerSbdf3, SweepParam::Fixed { n_steps }) => {
            let order = if arm == ArmId::RustPeerSbdf2 { 2 } else { 3 };
            let guard = WallCapGuard::new(cap_s);
            let prob = case.build_imex_problem(&guard);
            let mut lin = case.build_linear();
            let mut ws = SbdfPeerWorkspace::new(n).unwrap();
            let mut flat = vec![0.0; times.len() * n];
            match ws.integrate_fixed_steps_into(
                order,
                &prob,
                lin.as_mut(),
                (0.0, case.tf),
                y0,
                n_steps,
                times,
                &mut flat,
            ) {
                Ok(st) if st.success => {
                    let (ed, ee) = eval_errors(&flat, y_ref, n);
                    let ok = ed.is_finite() && ee.is_finite();
                    SolveOutcome {
                        success: ok,
                        status: if ok {
                            "success".into()
                        } else {
                            "nonfinite".into()
                        },
                        error_message: if ok {
                            None
                        } else {
                            Some("nonfinite trajectory".into())
                        },
                        err_dense_l2: ed,
                        err_endpoint_l2: ee,
                        accepted_steps: st.accepted_steps,
                        rejected_steps: st.rejected_steps,
                        attempts: st.attempts,
                        defect_sweeps_applied: 0,
                        work: WorkRecord::from(&st.counters),
                    }
                }
                Ok(st) => {
                    let status = if st.message.contains("wall cap") {
                        "timeout"
                    } else {
                        "numerical_failure"
                    };
                    err_outcome(status.into(), st.message.into_owned())
                }
                Err(e) => err_outcome("typed_failure".into(), e.to_string()),
            }
        }
        _ => unreachable!("mismatched arm and param"),
    }
}

fn run_fixed_ark_arm<const S: usize>(
    case: &ImexBenchCase,
    tab: &peers::ArkTableau<S>,
    y0: &[f64],
    times: &[f64],
    y_ref: &[Vec<f64>],
    n_steps: usize,
    cap_s: f64,
) -> SolveOutcome {
    let n = case.n;
    let guard = WallCapGuard::new(cap_s);
    let prob = case.build_imex_problem(&guard);
    let mut lin = case.build_linear();
    let mut ws = ArkPeerWorkspace::<S>::new(n).unwrap();
    let mut flat = vec![0.0; times.len() * n];
    match ws.integrate_fixed_steps_into(
        tab,
        &prob,
        lin.as_mut(),
        (0.0, case.tf),
        y0,
        n_steps,
        times,
        &mut flat,
    ) {
        Ok(st) if st.success => {
            let (ed, ee) = eval_errors(&flat, y_ref, n);
            let ok = ed.is_finite() && ee.is_finite();
            SolveOutcome {
                success: ok,
                status: if ok {
                    "success".into()
                } else {
                    "nonfinite".into()
                },
                error_message: if ok {
                    None
                } else {
                    Some("nonfinite trajectory".into())
                },
                err_dense_l2: ed,
                err_endpoint_l2: ee,
                accepted_steps: st.accepted_steps,
                rejected_steps: st.rejected_steps,
                attempts: st.attempts,
                defect_sweeps_applied: 0,
                work: WorkRecord::from(&st.counters),
            }
        }
        Ok(st) => {
            let status = if st.message.contains("wall cap") {
                "timeout"
            } else {
                "numerical_failure"
            };
            SolveOutcome {
                success: false,
                status: status.into(),
                error_message: Some(st.message.into_owned()),
                err_dense_l2: f64::INFINITY,
                err_endpoint_l2: f64::INFINITY,
                accepted_steps: st.accepted_steps,
                rejected_steps: 0,
                attempts: st.attempts,
                defect_sweeps_applied: 0,
                work: WorkRecord::from(&st.counters),
            }
        }
        Err(e) => SolveOutcome {
            success: false,
            status: "typed_failure".into(),
            error_message: Some(e.to_string()),
            err_dense_l2: f64::INFINITY,
            err_endpoint_l2: f64::INFINITY,
            accepted_steps: 0,
            rejected_steps: 0,
            attempts: 0,
            defect_sweeps_applied: 0,
            work: WorkRecord::default(),
        },
    }
}

// ---------------------------------------------------------------------------
// Prewarmed Hot-Loop Zero-Allocation Audit for EVERY (case, arm)
// ---------------------------------------------------------------------------

fn measure_hot_loop_allocs(case: &ImexBenchCase, arm: ArmId) -> u64 {
    let n = case.n;
    let tf = case.tf;
    let guard = WallCapGuard::new(30.0);
    let prob = case.build_imex_problem(&guard);
    let short_tf = (0.05 * tf).min(tf);
    let hot_tf = (0.15 * tf).min(tf);

    match arm {
        ArmId::VigilodeRosImexArk43
        | ArmId::VigilodeRosImexArk43Dc
        | ArmId::VigilodeMfKrylovCurrentWv2
        | ArmId::VigilodeMfKrylovNoRecycling => {
            let mut lin = match arm {
                ArmId::VigilodeMfKrylovCurrentWv2 => case
                    .build_krylov_linear(true, krylov_gmres_config())
                    .unwrap(),
                ArmId::VigilodeMfKrylovNoRecycling => case
                    .build_krylov_linear(false, krylov_gmres_config())
                    .unwrap(),
                _ => case.build_linear(),
            };
            let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
            let cfg = ImexRosenbrockConfig {
                linear_rtol_factor: 0.005,
                enable_ros_defect_sweep: arm == ArmId::VigilodeRosImexArk43Dc,
            };
            let adaptive = AdaptiveStepConfig {
                rtol: 1.0e-5,
                atol: 1.0e-7,
                initial_step: 1.0e-4,
                max_attempts: 20_000,
                ..AdaptiveStepConfig::default()
            };
            let mut y_out = vec![0.0; n];
            let mut dense_out = vec![0.0; n];
            let mut ctr = WorkCounters::default();
            let (_, _, _, ok_w) = ws
                .integrate_endpoints_into(
                    &prob,
                    lin.as_mut(),
                    (0.0, short_tf),
                    &case.y0,
                    &adaptive,
                    &cfg,
                    &mut y_out,
                    &mut ctr,
                )
                .unwrap();
            assert!(ok_w, "prewarm failed on ({}, {})", case.id, arm.as_str());

            let (res, allocs) = count_allocs_on_thread(|| {
                let r = ws.integrate_endpoints_into(
                    &prob,
                    lin.as_mut(),
                    (0.0, hot_tf),
                    &case.y0,
                    &adaptive,
                    &cfg,
                    &mut y_out,
                    &mut ctr,
                )?;
                ws.eval_dense_into(&case.y0, 0.5, 1.0e-4, &mut dense_out)?;
                Ok::<_, CoreError>(r)
            });
            let (_, _, _, ok) = res.unwrap();
            assert!(
                ok,
                "hot alloc check failed on ({}, {})",
                case.id,
                arm.as_str()
            );
            allocs
        }
        ArmId::RustPeerArk324L2Sa | ArmId::RustPeerArk548L2Sa => {
            let mut lin = case.build_linear();
            let adaptive = AdaptiveStepConfig {
                rtol: 1.0e-5,
                atol: 1.0e-7,
                initial_step: 1.0e-4,
                max_attempts: 20_000,
                ..AdaptiveStepConfig::default()
            };
            let warm_times = non_nodal_dense_times(short_tf);
            let hot_times = non_nodal_dense_times(hot_tf);
            let mut flat = vec![0.0; warm_times.len() * n];
            if arm == ArmId::RustPeerArk324L2Sa {
                let mut ws = ArkPeerWorkspace::<4>::new(n).unwrap();
                let st_w = ws
                    .integrate_adaptive_into(
                        &ARK3_2_4L2SA_TABLEAU,
                        &prob,
                        lin.as_mut(),
                        (0.0, short_tf),
                        &case.y0,
                        &adaptive,
                        &warm_times,
                        &mut flat,
                    )
                    .unwrap();
                assert!(st_w.success);
                let (st_h, allocs) = count_allocs_on_thread(|| {
                    ws.integrate_adaptive_into(
                        &ARK3_2_4L2SA_TABLEAU,
                        &prob,
                        lin.as_mut(),
                        (0.0, hot_tf),
                        &case.y0,
                        &adaptive,
                        &hot_times,
                        &mut flat,
                    )
                });
                assert!(st_h.unwrap().success);
                allocs
            } else {
                let mut ws = ArkPeerWorkspace::<8>::new(n).unwrap();
                let st_w = ws
                    .integrate_adaptive_into(
                        &ARK5_4_8L2SA_TABLEAU,
                        &prob,
                        lin.as_mut(),
                        (0.0, short_tf),
                        &case.y0,
                        &adaptive,
                        &warm_times,
                        &mut flat,
                    )
                    .unwrap();
                assert!(st_w.success);
                let (st_h, allocs) = count_allocs_on_thread(|| {
                    ws.integrate_adaptive_into(
                        &ARK5_4_8L2SA_TABLEAU,
                        &prob,
                        lin.as_mut(),
                        (0.0, hot_tf),
                        &case.y0,
                        &adaptive,
                        &hot_times,
                        &mut flat,
                    )
                });
                assert!(st_h.unwrap().success);
                allocs
            }
        }
        ArmId::RustPeerArs443 | ArmId::RustPeerImexSsp3433 | ArmId::RustPeerBpr353 => {
            let mut lin = case.build_linear();
            let warm_times = non_nodal_dense_times(short_tf);
            let hot_times = non_nodal_dense_times(hot_tf);
            let mut flat = vec![0.0; warm_times.len() * n];
            let steps = 20usize;
            match arm {
                ArmId::RustPeerArs443 => {
                    let mut ws = ArkPeerWorkspace::<5>::new(n).unwrap();
                    assert!(
                        ws.integrate_fixed_steps_into(
                            &ARS_4_4_3_TABLEAU,
                            &prob,
                            lin.as_mut(),
                            (0.0, short_tf),
                            &case.y0,
                            steps,
                            &warm_times,
                            &mut flat,
                        )
                        .unwrap()
                        .success
                    );
                    let (res, allocs) = count_allocs_on_thread(|| {
                        ws.integrate_fixed_steps_into(
                            &ARS_4_4_3_TABLEAU,
                            &prob,
                            lin.as_mut(),
                            (0.0, hot_tf),
                            &case.y0,
                            steps,
                            &hot_times,
                            &mut flat,
                        )
                    });
                    assert!(res.unwrap().success);
                    allocs
                }
                ArmId::RustPeerImexSsp3433 => {
                    let mut ws = ArkPeerWorkspace::<4>::new(n).unwrap();
                    assert!(
                        ws.integrate_fixed_steps_into(
                            &IMEX_SSP3_4_3_3_TABLEAU,
                            &prob,
                            lin.as_mut(),
                            (0.0, short_tf),
                            &case.y0,
                            steps,
                            &warm_times,
                            &mut flat,
                        )
                        .unwrap()
                        .success
                    );
                    let (res, allocs) = count_allocs_on_thread(|| {
                        ws.integrate_fixed_steps_into(
                            &IMEX_SSP3_4_3_3_TABLEAU,
                            &prob,
                            lin.as_mut(),
                            (0.0, hot_tf),
                            &case.y0,
                            steps,
                            &hot_times,
                            &mut flat,
                        )
                    });
                    assert!(res.unwrap().success);
                    allocs
                }
                ArmId::RustPeerBpr353 => {
                    let mut ws = ArkPeerWorkspace::<5>::new(n).unwrap();
                    assert!(
                        ws.integrate_fixed_steps_into(
                            &BPR_3_5_3_TABLEAU,
                            &prob,
                            lin.as_mut(),
                            (0.0, short_tf),
                            &case.y0,
                            steps,
                            &warm_times,
                            &mut flat,
                        )
                        .unwrap()
                        .success
                    );
                    let (res, allocs) = count_allocs_on_thread(|| {
                        ws.integrate_fixed_steps_into(
                            &BPR_3_5_3_TABLEAU,
                            &prob,
                            lin.as_mut(),
                            (0.0, hot_tf),
                            &case.y0,
                            steps,
                            &hot_times,
                            &mut flat,
                        )
                    });
                    assert!(res.unwrap().success);
                    allocs
                }
                _ => unreachable!(),
            }
        }
        ArmId::RustPeerSbdf2 | ArmId::RustPeerSbdf3 => {
            let order = if arm == ArmId::RustPeerSbdf2 { 2 } else { 3 };
            let mut lin = case.build_linear();
            let mut ws = SbdfPeerWorkspace::new(n).unwrap();
            let warm_times = non_nodal_dense_times(short_tf);
            let hot_times = non_nodal_dense_times(hot_tf);
            let mut flat = vec![0.0; warm_times.len() * n];
            let steps = 40usize;
            assert!(
                ws.integrate_fixed_steps_into(
                    order,
                    &prob,
                    lin.as_mut(),
                    (0.0, short_tf),
                    &case.y0,
                    steps,
                    &warm_times,
                    &mut flat,
                )
                .unwrap()
                .success
            );
            let (res, allocs) = count_allocs_on_thread(|| {
                ws.integrate_fixed_steps_into(
                    order,
                    &prob,
                    lin.as_mut(),
                    (0.0, hot_tf),
                    &case.y0,
                    steps,
                    &hot_times,
                    &mut flat,
                )
            });
            assert!(res.unwrap().success);
            allocs
        }
    }
}

// ---------------------------------------------------------------------------
// Export Fixtures (--export-fixtures <dir>)
// ---------------------------------------------------------------------------

fn unflatten(flat: &[f64], m: usize, n: usize) -> Vec<Vec<f64>> {
    assert_eq!(flat.len(), m * n);
    (0..m).map(|k| flat[k * n..(k + 1) * n].to_vec()).collect()
}

fn export_fixtures(dir: &Path) {
    fs::create_dir_all(dir).expect("create fixtures directory");
    let cases = build_all_cases();
    let mut manifest_cases = Vec::with_capacity(cases.len());

    for case in &cases {
        eprintln!("[export-fixtures] {} ({})...", case.id, case.description);
        let t_eval = non_nodal_dense_times(case.tf);

        // 1. Verify L(0.0) * y0 and N(0.0, y0) and CSC consistency
        let guard0 = WallCapGuard::new(30.0);
        let prob0 = case.build_imex_problem(&guard0);
        let mut lin0 = case.build_linear();
        let mut ctr0 = WorkCounters::default();
        let mut l_y0 = vec![0.0; case.n];
        let mut n_y0 = vec![0.0; case.n];
        lin0.apply_l(0.0, &case.y0, &mut l_y0, &mut ctr0).unwrap();
        prob0
            .eval_nonlinear_into(0.0, &case.y0, &mut n_y0, &mut ctr0)
            .unwrap();

        let mut csc_y0 = vec![0.0; case.n];
        case.csc_apply(&case.y0, &mut csc_y0);
        let csc_diff = rel_l2_err(&csc_y0, &l_y0);
        assert!(
            csc_diff < 1.0e-12,
            "{} CSC L*y0 mismatch: {csc_diff:e}",
            case.id
        );

        let (col_ptr, row_idx, values) = case.csc_slices();
        assert_eq!(col_ptr.len(), case.n + 1);
        for col in 0..case.n {
            let start = col_ptr[col] as usize;
            let end = col_ptr[col + 1] as usize;
            let rows = &row_idx[start..end];
            assert!(
                rows.windows(2).all(|w| w[0] < w[1]),
                "{} unsorted CSC col {col}",
                case.id
            );
            assert!(
                rows.binary_search(&(col as i64)).is_ok(),
                "{} missing diagonal at col {col}",
                case.id
            );
        }

        if let Some(ref meta) = case.sphere_grid_meta {
            let mut ring_l = vec![0.0; case.n];
            for r in 0..meta.nt {
                let row = r * meta.np;
                for x in 0..meta.np {
                    let c = case.y0[row + x];
                    let xm = row + (x + meta.np - 1) % meta.np;
                    let xp = row + (x + 1) % meta.np;
                    let prev_r = r.saturating_sub(1);
                    let next_r = (r + 1).min(meta.nt - 1);
                    ring_l[row + x] = meta.azimuth[r] * ((case.y0[xm] - c) + (case.y0[xp] - c))
                        + meta.north[r] * (case.y0[prev_r * meta.np + x] - c)
                        + meta.south[r] * (case.y0[next_r * meta.np + x] - c)
                        + meta.linear_rate * c;
                }
            }
            let sphere_diff = rel_l2_err(&ring_l, &l_y0);
            assert!(
                sphere_diff < 1.0e-14,
                "IMEX-4 sphere ring formula mismatch: {sphere_diff:e}"
            );
        }

        // 2. Reference solution cross-verification
        let guard_ref = WallCapGuard::new(180.0);
        let prob_ref = case.build_imex_problem(&guard_ref);
        let mut lin_ark5 = case.build_linear();
        let mut ws_ark5 = ArkPeerWorkspace::<8>::new(case.n).unwrap();
        let mut flat_ark5 = vec![0.0; t_eval.len() * case.n];
        let st_ark5 = ws_ark5
            .integrate_adaptive_into(
                &ARK5_4_8L2SA_TABLEAU,
                &prob_ref,
                lin_ark5.as_mut(),
                (0.0, case.tf),
                &case.y0,
                &AdaptiveStepConfig {
                    rtol: 1.0e-12,
                    atol: 1.0e-14,
                    initial_step: 1.0e-5,
                    max_attempts: 200_000,
                    ..AdaptiveStepConfig::default()
                },
                &t_eval,
                &mut flat_ark5,
            )
            .unwrap();
        assert!(
            st_ark5.success,
            "ARK548 reference failed on {}: {}",
            case.id, st_ark5.message
        );
        let y_ark5 = unflatten(&flat_ark5, t_eval.len(), case.n);

        let (flat_ark4, _, _, _, _, _) = run_imex_rosenbrock_dense(
            case, &case.y0, &t_eval, 1.0e-11, 1.0e-13, 1.0e-5, 200_000, false, None, 180.0,
        )
        .unwrap_or_else(|e| panic!("ARK43 reference failed on {}: {:?}", case.id, e));
        let y_ark4 = unflatten(&flat_ark4, t_eval.len(), case.n);

        let mut cross_disagreement = traj_rel_l2_err(&y_ark5, &y_ark4);
        let mut y_ref = y_ark5;
        let mut ref_method = "rust_peer_ark548l2sa(rtol=1e-12,atol=1e-14)".to_string();
        let mut ref_cross_method = "vigilode_ros_imex_ark43(rtol=1e-11,atol=1e-13)".to_string();

        if case.id == "IMEX-6" || cross_disagreement > 1.0e-10 {
            let p_ref = case.build_vigilode_problem(&guard_ref);
            let mut ref_cache =
                PreparedSparseCache::new(&case.pattern, SparseLuPath::FlopThreshold)
                    .expect("sparse ref cache");
            let s1 = ref_cache
                .solve(
                    &p_ref,
                    (0.0, case.tf),
                    &case.y0,
                    &Options {
                        rtol: 1.0e-12,
                        atol: Atol::Scalar(1.0e-14),
                        h0: 1.0e-5,
                        max_steps: 200_000,
                        dense_output: true,
                        ..Options::default()
                    },
                )
                .expect("RODAS5P ref1");
            assert!(s1.is_success(), "RODAS5P ref1 failed on {}", case.id);
            let y_r1: Vec<Vec<f64>> = t_eval.iter().map(|&t| s1.at(t).unwrap()).collect();

            let s2 = ref_cache
                .solve(
                    &p_ref,
                    (0.0, case.tf),
                    &case.y0,
                    &Options {
                        rtol: 1.0e-11,
                        atol: Atol::Scalar(1.0e-13),
                        h0: 1.0e-5,
                        max_steps: 200_000,
                        dense_output: true,
                        ..Options::default()
                    },
                )
                .expect("RODAS5P ref2");
            assert!(s2.is_success(), "RODAS5P ref2 failed on {}", case.id);
            let y_r2: Vec<Vec<f64>> = t_eval.iter().map(|&t| s2.at(t).unwrap()).collect();

            let r_vs_ark5 = traj_rel_l2_err(&y_r1, &y_ref);
            let r_vs_r2 = traj_rel_l2_err(&y_r1, &y_r2);
            eprintln!(
                "[export-fixtures] {} IMEX cross={cross_disagreement:e}, RODAS5P vs ARK548={r_vs_ark5:e}, RODAS5P(1e-12) vs (1e-11)={r_vs_r2:e}",
                case.id
            );
            y_ref = y_r1;
            if r_vs_ark5 <= 1.0e-10 {
                cross_disagreement = r_vs_ark5;
                ref_method = "rodas5p_sparse_lu(rtol=1e-12,atol=1e-14)".into();
                ref_cross_method = "rust_peer_ark548l2sa(rtol=1e-12,atol=1e-14)".into();
            } else {
                cross_disagreement = r_vs_r2;
                ref_method = "rodas5p_sparse_lu(rtol=1e-12,atol=1e-14)".into();
                ref_cross_method = "rodas5p_sparse_lu(rtol=1e-11,atol=1e-13)".into();
            }
        }

        let max_allowed = if case.id == "ADV-3" { 1.0e-10 } else { 1.0e-9 };
        assert!(
            cross_disagreement < max_allowed,
            "{} ref_cross_disagreement_l2 {cross_disagreement:e} >= {max_allowed:e}",
            case.id
        );
        eprintln!(
            "[export-fixtures] {} ref_cross_disagreement_l2 = {:.3e} ({ref_method} vs {ref_cross_method})",
            case.id, cross_disagreement
        );

        let mut flat_ref = Vec::with_capacity(t_eval.len() * case.n);
        for row in &y_ref {
            flat_ref.extend_from_slice(row);
        }

        let f_y0 = format!("{}_y0.f64", case.id);
        let f_ly0 = format!("{}_l_y0.f64", case.id);
        let f_ny0 = format!("{}_n_y0.f64", case.id);
        let f_yref = format!("{}_y_ref.f64", case.id);
        let f_colptr = format!("{}_col_ptr.i64", case.id);
        let f_rowidx = format!("{}_row_idx.i64", case.id);
        let f_values = format!("{}_values.f64", case.id);
        let f_extra = format!("{}_extra.f64", case.id);

        write_f64_le(&dir.join(&f_y0), &case.y0);
        write_f64_le(&dir.join(&f_ly0), &l_y0);
        write_f64_le(&dir.join(&f_ny0), &n_y0);
        write_f64_le(&dir.join(&f_yref), &flat_ref);
        write_i64_le(&dir.join(&f_colptr), col_ptr);
        write_i64_le(&dir.join(&f_rowidx), row_idx);
        write_f64_le(&dir.join(&f_values), values);
        write_f64_le(&dir.join(&f_extra), &case.extra_f64);

        manifest_cases.push(json!({
            "id": case.id,
            "description": case.description,
            "n": case.n,
            "tf": case.tf,
            "autonomous": case.autonomous,
            "linear_kind": case.linear_kind_name,
            "supports_krylov_track": case.supports_krylov_track,
            "targets": case.targets,
            "t_eval": t_eval,
            "nnz": values.len(),
            "extra_len": case.extra_f64.len(),
            "ref_method": ref_method,
            "ref_cross_method": ref_cross_method,
            "ref_cross_disagreement_l2": cross_disagreement,
            "sphere_grid_meta": case.sphere_grid_meta,
            "files": {
                "y0": f_y0,
                "l_y0": f_ly0,
                "n_y0": f_ny0,
                "y_ref": f_yref,
                "col_ptr": f_colptr,
                "row_idx": f_rowidx,
                "values": f_values,
                "extra": f_extra,
            },
        }));
    }

    let manifest = json!({
        "schema": "vigilode-imex-adversarial-fixtures-v1",
        "num_cases": manifest_cases.len(),
        "cases": manifest_cases,
    });
    let manifest_path = dir.join("manifest.json");
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap() + "\n",
    )
    .expect("write manifest.json");
    eprintln!("[export-fixtures] wrote {}", manifest_path.display());
}

// ---------------------------------------------------------------------------
// Benchmark Runner (--run-rust --fixtures <dir> --out <json>)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct Manifest {
    cases: Vec<ManifestCase>,
}

#[derive(Deserialize)]
struct ManifestCase {
    id: String,
    t_eval: Vec<f64>,
    targets: Vec<f64>,
    files: ManifestFiles,
}

#[derive(Deserialize)]
struct ManifestFiles {
    y0: String,
    y_ref: String,
}

#[derive(Clone, Debug)]
struct SweepPoint {
    param: SweepParam,
    outcome: SolveOutcome,
}

fn param_to_json(param: SweepParam) -> Value {
    match param {
        SweepParam::Adaptive { rtol, atol } => json!({ "rtol": rtol, "atol": atol }),
        SweepParam::Fixed { n_steps } => json!({ "n_steps": n_steps }),
    }
}

fn param_key(param: SweepParam) -> String {
    match param {
        SweepParam::Adaptive { rtol, .. } => format!("rtol={rtol:.6e}"),
        SweepParam::Fixed { n_steps } => format!("n_steps={n_steps}"),
    }
}

fn pick_dense_winner(points: &[SweepPoint], target: f64) -> Option<&SweepPoint> {
    let ok = points
        .iter()
        .filter(|p| p.outcome.success && p.outcome.err_dense_l2 <= target);
    ok.max_by(|a, b| match (a.param, b.param) {
        (SweepParam::Adaptive { rtol: ra, .. }, SweepParam::Adaptive { rtol: rb, .. }) => {
            ra.total_cmp(&rb)
        }
        (SweepParam::Fixed { n_steps: sa }, SweepParam::Fixed { n_steps: sb }) => sb.cmp(&sa),
        _ => std::cmp::Ordering::Equal,
    })
}

fn pick_endpoint_winner(points: &[SweepPoint], target: f64) -> Option<&SweepPoint> {
    let ok = points
        .iter()
        .filter(|p| p.outcome.success && p.outcome.err_endpoint_l2 <= target);
    ok.max_by(|a, b| match (a.param, b.param) {
        (SweepParam::Adaptive { rtol: ra, .. }, SweepParam::Adaptive { rtol: rb, .. }) => {
            ra.total_cmp(&rb)
        }
        (SweepParam::Fixed { n_steps: sa }, SweepParam::Fixed { n_steps: sb }) => sb.cmp(&sa),
        _ => std::cmp::Ordering::Equal,
    })
}

fn run_paired_timing(
    case: &ImexBenchCase,
    configs: &[(ArmId, SweepParam)],
    y0: &[f64],
    times: &[f64],
    y_ref: &[Vec<f64>],
) -> BTreeMap<(ArmId, String), (f64, f64)> {
    let k = configs.len();
    let mut results = BTreeMap::new();
    if k == 0 {
        return results;
    }
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    for _ in 0..BENCH_WARMUPS {
        for &(arm, param) in configs {
            let _ = execute_case_arm(case, arm, param, y0, times, y_ref, 30.0);
        }
    }
    let mut wall_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
    let mut cpu_ns = vec![Vec::with_capacity(BENCH_BLOCKS); k];
    for b in 0..BENCH_BLOCKS {
        for off in 0..k {
            let i = (b + off) % k;
            let (arm, param) = configs[i];
            let w0 = Instant::now();
            let c0 = process_cpu_ns();
            let out = execute_case_arm(case, arm, param, y0, times, y_ref, 30.0);
            let dt = w0.elapsed().as_nanos() as u64;
            let dc = process_cpu_ns().saturating_sub(c0);
            if out.success {
                wall_ns[i].push(dt);
                cpu_ns[i].push(dc);
            }
        }
    }
    for (i, &(arm, param)) in configs.iter().enumerate() {
        results.insert(
            (arm, param_key(param)),
            (median_ms(&wall_ns[i]), median_ms(&cpu_ns[i])),
        );
    }
    results
}

fn winner_to_json(
    winner: Option<&SweepPoint>,
    arm: ArmId,
    timings: &BTreeMap<(ArmId, String), (f64, f64)>,
    hot_allocs: u64,
    pos_ctrl: u64,
) -> Value {
    if let Some(w) = winner {
        let key = (arm, param_key(w.param));
        let (wall_ms, cpu_ms) = timings.get(&key).copied().unwrap_or((0.0, 0.0));
        json!({
            "status": "matched",
            "param": param_to_json(w.param),
            "err_dense_l2": w.outcome.err_dense_l2,
            "err_endpoint_l2": w.outcome.err_endpoint_l2,
            "accepted_steps": w.outcome.accepted_steps,
            "rejected_steps": w.outcome.rejected_steps,
            "attempts": w.outcome.attempts,
            "defect_sweeps_applied": w.outcome.defect_sweeps_applied,
            "hot_loop_allocations": hot_allocs,
            "positive_control_allocations": pos_ctrl,
            "median_wall_ms": wall_ms,
            "median_cpu_ms": cpu_ms,
            "timing_authority": "diagnostic_only",
            "work": w.outcome.work,
        })
    } else {
        json!({ "status": "unmatched" })
    }
}

fn run_rust_benchmark(fixtures_dir: &Path) -> Value {
    let pos_ctrl = positive_alloc_control();
    let manifest_bytes =
        fs::read_to_string(fixtures_dir.join("manifest.json")).expect("read manifest.json");
    let manifest: Manifest = serde_json::from_str(&manifest_bytes).expect("parse manifest.json");
    let cases = build_all_cases();

    let adaptive_rtols = [
        1.0e-2_f64, 3.0e-3, 1.0e-3, 3.0e-4, 1.0e-4, 3.0e-5, 1.0e-5, 3.0e-6, 1.0e-6, 3.0e-7, 1.0e-7,
        3.0e-8, 1.0e-8, 1.0e-9,
    ];
    let fixed_steps = [10usize, 20, 40, 80, 160, 320, 640, 1280, 2560, 5120, 10240];
    let krylov_rtols = [1.0e-3_f64, 1.0e-4, 1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8];

    let mut case_reports = Vec::with_capacity(cases.len());
    let mut krylov_reports = Vec::new();

    for case in &cases {
        let mc = manifest
            .cases
            .iter()
            .find(|c| c.id == case.id)
            .unwrap_or_else(|| panic!("missing {} in manifest.json", case.id));
        let y0 = read_f64_le(&fixtures_dir.join(&mc.files.y0));
        let flat_ref = read_f64_le(&fixtures_dir.join(&mc.files.y_ref));
        let times = &mc.t_eval;
        let y_ref = unflatten(&flat_ref, times.len(), case.n);
        assert_eq!(y0.len(), case.n);

        eprintln!("[run-rust] {} ({})...", case.id, case.description);

        // Main 9 arms
        let mut all_arms = Vec::new();
        all_arms.extend(ArmId::main_adaptive());
        all_arms.extend(ArmId::main_fixed());

        let mut arm_sweeps: BTreeMap<ArmId, Vec<SweepPoint>> = BTreeMap::new();
        let mut arm_allocs: BTreeMap<ArmId, u64> = BTreeMap::new();

        for &arm in &all_arms {
            let allocs = measure_hot_loop_allocs(case, arm);
            assert_eq!(
                allocs,
                0,
                "VG-1 failed: ({}, {}) allocated {allocs} times in hot loop",
                case.id,
                arm.as_str()
            );
            arm_allocs.insert(arm, allocs);

            let mut points = Vec::new();
            if arm.is_adaptive() {
                for &rtol in &adaptive_rtols {
                    let atol = 0.01 * rtol;
                    let param = SweepParam::Adaptive { rtol, atol };
                    let outcome =
                        execute_case_arm(case, arm, param, &y0, times, &y_ref, PER_CALL_WALL_CAP_S);
                    let stop = !outcome.success
                        && (outcome.status == "timeout"
                            || outcome
                                .error_message
                                .as_deref()
                                .unwrap_or("")
                                .contains("max_attempts"));
                    points.push(SweepPoint { param, outcome });
                    if stop {
                        break;
                    }
                }
            } else {
                for &n_steps in &fixed_steps {
                    let param = SweepParam::Fixed { n_steps };
                    let outcome =
                        execute_case_arm(case, arm, param, &y0, times, &y_ref, PER_CALL_WALL_CAP_S);
                    let stop = !outcome.success && outcome.status == "timeout";
                    points.push(SweepPoint { param, outcome });
                    if stop {
                        break;
                    }
                }
            }
            arm_sweeps.insert(arm, points);
        }

        // Collect all unique winning (arm, param) pairs across targets for paired timing
        let mut unique_winners: Vec<(ArmId, SweepParam)> = Vec::new();
        let mut seen_keys = std::collections::BTreeSet::new();
        for &target in &mc.targets {
            for &arm in &all_arms {
                let pts = &arm_sweeps[&arm];
                for w in [
                    pick_dense_winner(pts, target),
                    pick_endpoint_winner(pts, target),
                ]
                .into_iter()
                .flatten()
                {
                    let k = (arm, param_key(w.param));
                    if seen_keys.insert(k) {
                        unique_winners.push((arm, w.param));
                    }
                }
            }
        }
        let timings = run_paired_timing(case, &unique_winners, &y0, times, &y_ref);

        let mut frontier_rows = Vec::new();
        for &target in &mc.targets {
            let mut dense_map = serde_json::Map::new();
            let mut endpoint_map = serde_json::Map::new();
            for &arm in &all_arms {
                let pts = &arm_sweeps[&arm];
                let allocs = arm_allocs[&arm];
                dense_map.insert(
                    arm.as_str().into(),
                    winner_to_json(
                        pick_dense_winner(pts, target),
                        arm,
                        &timings,
                        allocs,
                        pos_ctrl,
                    ),
                );
                endpoint_map.insert(
                    arm.as_str().into(),
                    winner_to_json(
                        pick_endpoint_winner(pts, target),
                        arm,
                        &timings,
                        allocs,
                        pos_ctrl,
                    ),
                );
            }
            frontier_rows.push(json!({
                "target": target,
                "dense_winners": dense_map,
                "endpoint_winners": endpoint_map,
            }));
        }

        let mut sweep_json = serde_json::Map::new();
        for &arm in &all_arms {
            let pts_json: Vec<Value> = arm_sweeps[&arm]
                .iter()
                .map(|p| {
                    json!({
                        "param": param_to_json(p.param),
                        "success": p.outcome.success,
                        "status": p.outcome.status,
                        "error_message": p.outcome.error_message,
                        "err_dense_l2": if p.outcome.err_dense_l2.is_finite() { Some(p.outcome.err_dense_l2) } else { None },
                        "err_endpoint_l2": if p.outcome.err_endpoint_l2.is_finite() { Some(p.outcome.err_endpoint_l2) } else { None },
                        "accepted_steps": p.outcome.accepted_steps,
                        "rejected_steps": p.outcome.rejected_steps,
                        "attempts": p.outcome.attempts,
                        "defect_sweeps_applied": p.outcome.defect_sweeps_applied,
                        "work": p.outcome.work,
                    })
                })
                .collect();
            sweep_json.insert(
                arm.as_str().into(),
                json!({
                    "hot_loop_allocations": arm_allocs[&arm],
                    "positive_control_allocations": pos_ctrl,
                    "points": pts_json,
                }),
            );
        }

        case_reports.push(json!({
            "case_id": case.id,
            "description": case.description,
            "n": case.n,
            "tf": case.tf,
            "autonomous": case.autonomous,
            "linear_kind": case.linear_kind_name,
            "targets": mc.targets,
            "frontiers": frontier_rows,
            "sweeps": sweep_json,
        }));

        // Matrix-Free Krylov Track on supports_krylov_track cases
        if case.supports_krylov_track {
            eprintln!("[run-rust] krylov track on {}...", case.id);
            let k_arms = ArmId::krylov_track();
            let mut k_sweeps: BTreeMap<ArmId, Vec<SweepPoint>> = BTreeMap::new();
            let mut k_allocs: BTreeMap<ArmId, u64> = BTreeMap::new();

            for &arm in &k_arms {
                let allocs = measure_hot_loop_allocs(case, arm);
                assert_eq!(
                    allocs,
                    0,
                    "VG-1 failed on Krylov ({}, {}): allocated {allocs} times",
                    case.id,
                    arm.as_str()
                );
                k_allocs.insert(arm, allocs);
                let mut pts = Vec::new();
                for &rtol in &krylov_rtols {
                    let atol = 0.01 * rtol;
                    let param = SweepParam::Adaptive { rtol, atol };
                    let outcome =
                        execute_case_arm(case, arm, param, &y0, times, &y_ref, PER_CALL_WALL_CAP_S);
                    let stop = !outcome.success
                        && (outcome.status == "timeout"
                            || outcome
                                .error_message
                                .as_deref()
                                .unwrap_or("")
                                .contains("max_attempts"));
                    pts.push(SweepPoint { param, outcome });
                    if stop {
                        break;
                    }
                }
                k_sweeps.insert(arm, pts);
            }

            let mut k_winners = Vec::new();
            let mut k_seen = std::collections::BTreeSet::new();
            for &target in &mc.targets {
                for &arm in &k_arms {
                    let pts = &k_sweeps[&arm];
                    for w in [
                        pick_dense_winner(pts, target),
                        pick_endpoint_winner(pts, target),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        let k = (arm, param_key(w.param));
                        if k_seen.insert(k) {
                            k_winners.push((arm, w.param));
                        }
                    }
                }
            }
            let k_timings = run_paired_timing(case, &k_winners, &y0, times, &y_ref);

            let mut k_frontiers = Vec::new();
            for &target in &mc.targets {
                let mut d_map = serde_json::Map::new();
                let mut e_map = serde_json::Map::new();
                for &arm in &k_arms {
                    let pts = &k_sweeps[&arm];
                    let allocs = k_allocs[&arm];
                    d_map.insert(
                        arm.as_str().into(),
                        winner_to_json(
                            pick_dense_winner(pts, target),
                            arm,
                            &k_timings,
                            allocs,
                            pos_ctrl,
                        ),
                    );
                    e_map.insert(
                        arm.as_str().into(),
                        winner_to_json(
                            pick_endpoint_winner(pts, target),
                            arm,
                            &k_timings,
                            allocs,
                            pos_ctrl,
                        ),
                    );
                }
                k_frontiers.push(json!({
                    "target": target,
                    "dense_winners": d_map,
                    "endpoint_winners": e_map,
                }));
            }

            let mut k_sweep_json = serde_json::Map::new();
            for &arm in &k_arms {
                let pts_json: Vec<Value> = k_sweeps[&arm]
                    .iter()
                    .map(|p| {
                        json!({
                            "param": param_to_json(p.param),
                            "success": p.outcome.success,
                            "status": p.outcome.status,
                            "error_message": p.outcome.error_message,
                            "err_dense_l2": if p.outcome.err_dense_l2.is_finite() { Some(p.outcome.err_dense_l2) } else { None },
                            "err_endpoint_l2": if p.outcome.err_endpoint_l2.is_finite() { Some(p.outcome.err_endpoint_l2) } else { None },
                            "accepted_steps": p.outcome.accepted_steps,
                            "rejected_steps": p.outcome.rejected_steps,
                            "attempts": p.outcome.attempts,
                            "work": p.outcome.work,
                        })
                    })
                    .collect();
                k_sweep_json.insert(
                    arm.as_str().into(),
                    json!({
                        "hot_loop_allocations": k_allocs[&arm],
                        "positive_control_allocations": pos_ctrl,
                        "points": pts_json,
                    }),
                );
            }

            krylov_reports.push(json!({
                "case_id": case.id,
                "n": case.n,
                "frontiers": k_frontiers,
                "sweeps": k_sweep_json,
            }));
        }
    }

    json!({
        "schema": "vigilode-imex-adversarial-rust-bench-v1",
        "timing_authority": "diagnostic_only",
        "warmups": BENCH_WARMUPS,
        "blocks": BENCH_BLOCKS,
        "per_call_wall_cap_s": PER_CALL_WALL_CAP_S,
        "positive_control_allocations": pos_ctrl,
        "cases": case_reports,
        "krylov_track": krylov_reports,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut export_dir: Option<String> = None;
    let mut run_rust = false;
    let mut fixtures_dir: Option<String> = None;
    let mut out_path: Option<String> = None;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--export-fixtures" => {
                i += 1;
                export_dir = args.get(i).cloned();
            }
            "--run-rust" => {
                run_rust = true;
            }
            "--fixtures" => {
                i += 1;
                fixtures_dir = args.get(i).cloned();
            }
            "--out" => {
                i += 1;
                out_path = args.get(i).cloned();
            }
            other => {
                panic!(
                    "unknown flag `{other}`; expected `--export-fixtures <dir>` or `--run-rust --fixtures <dir> [--out <json>]`"
                );
            }
        }
        i += 1;
    }

    if let Some(dir) = export_dir {
        export_fixtures(Path::new(&dir));
        return;
    }

    if run_rust {
        let fdir = fixtures_dir.expect("--run-rust requires --fixtures <dir>");
        let report = run_rust_benchmark(Path::new(&fdir));
        let serialized = serde_json::to_string_pretty(&report).unwrap() + "\n";
        if let Some(p) = out_path {
            if let Some(parent) = Path::new(&p).parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).expect("create output parent directory");
            }
            fs::write(&p, serialized).expect("write benchmark output");
            eprintln!("[run-rust] wrote {p}");
        } else {
            println!("{serialized}");
        }
        return;
    }

    panic!("expected `--export-fixtures <dir>` or `--run-rust --fixtures <dir> [--out <json>]`");
}
