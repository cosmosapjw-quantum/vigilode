//! M21 Standalone Serial CPU-8 Williams Block Timing Benchmark Binary.
//!
//! Modes:
//!   --check              Deterministic non-timing verification of accuracy, counters,
//!                        and allocation profile (SAFE during parallel Wave 3 execution).
//!   --timing-cpu8        Full Williams-balanced 6-arm serial timing (MUST be run serially
//!                        on `taskset -c 8` after Wave 3 parallel workers finish).
//!   --blocks <N>         Number of Williams blocks (default 6; multiple of 6 gives exact
//!                        first-order carryover balance across all 6 arms).
//!   --out <PATH>         Output JSON path (default: $RUN/m21_cpu8_timing.json for --timing-cpu8).
#![allow(dead_code)]

use rodas5p_core::{CoreResult, InitialGuess, LinearMethod, PreconditionerKind};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions, StagePreconditioner,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

// Thread-local counting allocator used ONLY in `--check` mode (disabled/zero-overhead in `--timing-cpu8`).
struct CountingAlloc;

thread_local! {
    static COUNT_ENABLED: Cell<bool> = const { Cell::new(false) };
    static ALLOC_COUNT: Cell<u64> = const { Cell::new(0) };
    static ALLOC_BYTES: Cell<u64> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_ENABLED.try_with(|en| {
            if en.get() {
                let _ = ALLOC_COUNT.try_with(|c| c.set(c.get() + 1));
                let _ = ALLOC_BYTES.try_with(|b| b.set(b.get() + layout.size() as u64));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_ENABLED.try_with(|en| {
            if en.get() {
                let _ = ALLOC_COUNT.try_with(|c| c.set(c.get() + 1));
                let _ = ALLOC_BYTES.try_with(|b| b.set(b.get() + layout.size() as u64));
            }
        });
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = COUNT_ENABLED.try_with(|en| {
            if en.get() {
                let _ = ALLOC_COUNT.try_with(|c| c.set(c.get() + 1));
                let _ = ALLOC_BYTES.try_with(|b| b.set(b.get() + new_size as u64));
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

fn measure_allocs<T>(f: impl FnOnce() -> T) -> (T, u64, u64) {
    COUNT_ENABLED.with(|e| e.set(false));
    ALLOC_COUNT.with(|c| c.set(0));
    ALLOC_BYTES.with(|b| b.set(0));
    COUNT_ENABLED.with(|e| e.set(true));
    let out = f();
    COUNT_ENABLED.with(|e| e.set(false));
    let cnt = ALLOC_COUNT.with(|c| c.get());
    let bytes = ALLOC_BYTES.with(|b| b.get());
    (out, cnt, bytes)
}

/// Zero-allocation diagonal three-quarters preconditioner with optional deterministic
/// extra arithmetic sweeps to model an expensive preconditioner (e.g. ILU / line-Thomas / MG)
/// while preserving the exact mathematical inverse action `x_i <- x_i / (z - 0.75 * d_i)`.
#[derive(Clone)]
struct BenchDiagPc {
    j_diag: Vec<f64>,
    inv_buf: Vec<f64>,
    extra_work_iters: usize,
    scratch: Vec<f64>,
}

impl BenchDiagPc {
    fn new(j_diag: Vec<f64>, extra_work_iters: usize) -> Self {
        let n = j_diag.len();
        Self {
            j_diag,
            inv_buf: vec![1.0; n],
            extra_work_iters,
            scratch: vec![0.0; n],
        }
    }
}

impl StagePreconditioner for BenchDiagPc {
    fn dimension(&self) -> usize {
        self.j_diag.len()
    }
    fn id(&self) -> &'static str {
        if self.extra_work_iters == 0 {
            "declared-three-quarters-diagonal"
        } else {
            "declared-three-quarters-diagonal-expensive-model"
        }
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        for (dst, &d) in self.inv_buf.iter_mut().zip(&self.j_diag) {
            *dst = 1.0 / (shift - 0.75 * d);
        }
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        let n = x.len();
        if self.extra_work_iters > 0 {
            // Zero-allocation deterministic tridiagonal-like synthetic work loop
            // representing an expensive preconditioner (e.g., multi-sweep Gauss-Seidel / ILU).
            // Preserves exact mathematical output of the diagonal PC so JVP/PC counts are
            // bit-for-bit identical while real wall-clock c_PC / c_JVP > 1.
            self.scratch.copy_from_slice(x);
            let mut acc = 0.0_f64;
            for _ in 0..self.extra_work_iters {
                for i in 0..n {
                    let prev = if i > 0 { self.scratch[i - 1] } else { 0.0 };
                    let next = if i + 1 < n { self.scratch[i + 1] } else { 0.0 };
                    let v = 0.5 * self.scratch[i] + 0.25 * (prev + next);
                    self.scratch[i] = v;
                    acc += v;
                }
            }
            black_box(acc);
        }
        for (xi, &inv) in x.iter_mut().zip(&self.inv_buf) {
            *xi *= inv;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

#[derive(Clone, Copy, Debug)]
enum BenchArm {
    Candidate002a8c19,
    FrgDefault,
    PolyDegree1,
    ProjectionOff,
    PcOff,
    ExactExitOff,
}

const ARMS: [BenchArm; 6] = [
    BenchArm::Candidate002a8c19,
    BenchArm::FrgDefault,
    BenchArm::PolyDegree1,
    BenchArm::ProjectionOff,
    BenchArm::PcOff,
    BenchArm::ExactExitOff,
];

impl BenchArm {
    fn name(self) -> &'static str {
        match self {
            BenchArm::Candidate002a8c19 => "candidate_002a8c19",
            BenchArm::FrgDefault => "frg_default",
            BenchArm::PolyDegree1 => "poly_degree_1",
            BenchArm::ProjectionOff => "projection_off",
            BenchArm::PcOff => "pc_off",
            BenchArm::ExactExitOff => "exact_exit_off",
        }
    }
}

/// Exact 6-arm Williams balanced Latin square (balances all first-order carryovers).
const WILLIAMS_6: [[usize; 6]; 6] = [
    [0, 1, 5, 2, 4, 3],
    [1, 2, 0, 3, 5, 4],
    [2, 3, 1, 4, 0, 5],
    [3, 4, 2, 5, 1, 0],
    [4, 5, 3, 0, 2, 1],
    [5, 0, 4, 1, 3, 2],
];

struct CaseSpec {
    name: &'static str,
    n: usize,
    t_span: (f64, f64),
    clock: Vec<f64>,
    y0: Vec<f64>,
    ode: OdeProblem,
    pc_diag: Vec<f64>,
    extra_pc_work: usize,
    description: &'static str,
}

fn make_paired_24_case(name: &'static str, s: f64, desc: &'static str) -> CoreResult<CaseSpec> {
    let n = 24usize;
    let ode = OdeProblem::new(
        name,
        n,
        Arc::new(move |_, x, out| {
            for i in 0..12 {
                let d = (i + 1) as f64;
                out[2 * i] = -d * x[2 * i] + s * x[2 * i + 1];
                out[2 * i + 1] = -d * x[2 * i + 1];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, out| {
            for i in 0..12 {
                let d = (i + 1) as f64;
                out[2 * i] = -d * v[2 * i] + s * v[2 * i + 1];
                out[2 * i + 1] = -d * v[2 * i + 1];
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;
    let pc_diag: Vec<f64> = (0..n).map(|i| -((i / 2 + 1) as f64)).collect();
    Ok(CaseSpec {
        name,
        n,
        t_span: (0.0, 0.25),
        clock: vec![0.0, 0.0625, 0.125, 0.1875, 0.25],
        y0: vec![1.0; n],
        ode,
        pc_diag,
        extra_pc_work: 0,
        description: desc,
    })
}

fn make_coupled_case(
    name: &'static str,
    n: usize,
    extra_pc_work: usize,
    desc: &'static str,
) -> CoreResult<CaseSpec> {
    let half = n / 2;
    let mut diag = vec![0.0_f64; n];
    for b in 0..half {
        let d = 1.0 + 48.0 * (b as f64) / (half.max(1) as f64);
        diag[2 * b] = -d;
        diag[2 * b + 1] = -d;
    }
    let diag_arc = Arc::new(diag.clone());
    let d1 = diag_arc.clone();
    let d2 = diag_arc.clone();
    // Sparse O(n) matrix-free apply matching Axis 1 operator exactly
    let ode = OdeProblem::new(
        name,
        n,
        Arc::new(move |_, x, out| {
            for b in 0..half {
                let i0 = 2 * b;
                let i1 = 2 * b + 1;
                let mut v0 = d1[i0] * x[i0] + 16.0 * x[i1];
                let mut v1 = d1[i1] * x[i1];
                if b + 1 < half {
                    v0 += 3.5 * x[i0 + 2];
                    v1 += 1.8 * x[i1 + 2];
                }
                if b > 0 {
                    v0 -= 2.5 * x[i0 - 2];
                }
                out[i0] = v0;
                out[i1] = v1;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, x, out| {
            for b in 0..half {
                let i0 = 2 * b;
                let i1 = 2 * b + 1;
                let mut v0 = d2[i0] * x[i0] + 16.0 * x[i1];
                let mut v1 = d2[i1] * x[i1];
                if b + 1 < half {
                    v0 += 3.5 * x[i0 + 2];
                    v1 += 1.8 * x[i1 + 2];
                }
                if b > 0 {
                    v0 -= 2.5 * x[i0 - 2];
                }
                out[i0] = v0;
                out[i1] = v1;
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;
    Ok(CaseSpec {
        name,
        n,
        t_span: (0.0, 0.25),
        clock: vec![0.0, 0.0625, 0.125, 0.1875, 0.25],
        y0: vec![1.0; n],
        ode,
        pc_diag: diag,
        extra_pc_work,
        description: desc,
    })
}

fn make_convdiff_64_case() -> CoreResult<CaseSpec> {
    let n = 64usize;
    let dx = 1.0 / (n as f64);
    let diff_c = 0.02 / (dx * dx);
    let adv_c = 14.0 / dx;
    let diag_val = -2.0 * diff_c - adv_c;
    let sub_val = diff_c + adv_c;
    let sup_val = diff_c;

    let ode = OdeProblem::new(
        "n64_nonnormal_convdiff",
        n,
        Arc::new(move |_, x, out| {
            for i in 0..n {
                let mut v = diag_val * x[i];
                if i > 0 {
                    v += sub_val * x[i - 1];
                }
                if i + 1 < n {
                    v += sup_val * x[i + 1];
                }
                out[i] = v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, x, out| {
            for i in 0..n {
                let mut v = diag_val * x[i];
                if i > 0 {
                    v += sub_val * x[i - 1];
                }
                if i + 1 < n {
                    v += sup_val * x[i + 1];
                }
                out[i] = v;
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;
    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = (i as f64 + 0.5) * dx;
            (-(x - 0.25).powi(2) / 0.01).exp()
        })
        .collect();
    Ok(CaseSpec {
        name: "n64_nonnormal_convdiff",
        n,
        t_span: (0.0, 0.08),
        clock: vec![0.0, 0.02, 0.04, 0.06, 0.08],
        y0,
        ode,
        pc_diag: vec![diag_val; n],
        extra_pc_work: 0,
        description: "64D high-Peclet convection-diffusion Toeplitz shift (Axis 2b nonnormal falsifier)",
    })
}

fn build_workspace(case: &CaseSpec, arm: BenchArm) -> CoreResult<Rodas5pMfFastWorkspace> {
    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;
    lin.restart = 16;

    let mut w = Rodas5pMfFastWorkspace::new(&case.ode, &lin)?;
    w.set_gmres_into(true);
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
    w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);

    let cand_cfg = FrgCurrentWConfig {
        projection_dim: 16,
        min_projection_cosine: 0.1,
        max_basis_amplification: 1000.0,
        transpose_adaptive_tol: false,
        stage_safety: 0.001,
        poly_degree: 4,
        contraction_gate: 0.5,
    };

    match arm {
        BenchArm::Candidate002a8c19 => {
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                case.pc_diag.clone(),
                case.extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(cand_cfg))?;
        }
        BenchArm::FrgDefault => {
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                case.pc_diag.clone(),
                case.extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(FrgCurrentWConfig::default()))?;
        }
        BenchArm::PolyDegree1 => {
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                case.pc_diag.clone(),
                case.extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            let mut c = cand_cfg;
            c.poly_degree = 1;
            w.set_frg_current_w(Some(c))?;
        }
        BenchArm::ProjectionOff => {
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                case.pc_diag.clone(),
                case.extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            let mut c = cand_cfg;
            c.projection_dim = 0;
            w.set_frg_current_w(Some(c))?;
        }
        BenchArm::PcOff => {
            w.set_frg_current_w(Some(cand_cfg))?;
        }
        BenchArm::ExactExitOff => {
            w.set_stage_preconditioner(Some(Box::new(BenchDiagPc::new(
                case.pc_diag.clone(),
                case.extra_pc_work,
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: false,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(cand_cfg))?;
        }
    }
    w.preallocate_krylov_basis();
    Ok(w)
}

fn median_f64(vals: &mut [f64]) -> f64 {
    vals.sort_by(|a, b| a.total_cmp(b));
    let m = vals.len();
    if m % 2 == 1 {
        vals[m / 2]
    } else {
        0.5 * (vals[m / 2 - 1] + vals[m / 2])
    }
}

fn read_cpus_allowed() -> String {
    if let Ok(text) = fs::read_to_string("/proc/self/status") {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("Cpus_allowed_list:") {
                return rest.trim().to_string();
            }
        }
    }
    "unknown".to_string()
}

fn main() -> CoreResult<()> {
    let args: Vec<String> = std::env::args().collect();
    let mode_check = args.iter().any(|a| a == "--check");
    let mode_timing = args.iter().any(|a| a == "--timing-cpu8");
    if !mode_check && !mode_timing {
        eprintln!("Usage: m21_timing_bench (--check | --timing-cpu8) [--blocks N] [--out PATH]");
        std::process::exit(2);
    }
    let blocks: usize = args
        .windows(2)
        .find(|w| w[0] == "--blocks")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(6);
    let out_path: Option<String> = args
        .windows(2)
        .find(|w| w[0] == "--out")
        .map(|w| w[1].clone());

    let cases = vec![
        make_paired_24_case("n24_regular_s0", 0.0, "24D regular paired s=0 (DIAGNOSTIC.json baseline)")?,
        make_paired_24_case("n24_nonnormal_s16", 16.0, "24D nonnormal paired s=16 (DIAGNOSTIC.json baseline)")?,
        make_convdiff_64_case()?,
        make_coupled_case("n64_regular_coupled", 64, 0, "64D coupled stiff blocks, cheap diagonal PC")?,
        make_coupled_case("n128_regular_coupled", 128, 0, "128D coupled stiff blocks, cheap diagonal PC")?,
        make_coupled_case("n64_expensive_pc", 64, 10, "64D coupled stiff blocks, expensive PC model (10 sweeps/apply)")?,
        make_coupled_case("n128_expensive_pc", 128, 10, "128D coupled stiff blocks, expensive PC model (10 sweeps/apply)")?,
    ];

    let opt = AdaptiveStepConfig {
        atol: 1.0e-8,
        rtol: 1.0e-6,
        initial_step: 1.0e-3,
        max_attempts: 512,
        ..Default::default()
    };

    if mode_check {
        let mut check_cases = Vec::new();
        for case in &cases {
            let sched = OutputSchedule::new(case.clock.clone())?;
            let mut arm_rows = Vec::new();
            for &arm in &ARMS {
                let mut ws = build_workspace(case, arm)?;
                // Warmup once so lazy buffers settle, then measure deterministic counters & allocs
                let _ = ws.integrate_observed(&case.ode, case.t_span, &case.y0, &opt, &sched)?;
                let (res, alloc_count, alloc_bytes) = measure_allocs(|| {
                    ws.integrate_observed(&case.ode, case.t_span, &case.y0, &opt, &sched)
                });
                let r = res?;
                let c = &r.observed.counters;
                let g3 = ws.g3_current_w_statistics();
                let pc_w = ws.stage_preconditioner_work();
                let growth = ws.krylov_workspace_growth();
                let growth_total = growth.gmres_growth
                    + growth.least_squares_growth
                    + growth.lgmres_into_inner_growth
                    + growth.lgmres_into_snapshot_growth
                    + growth.lgmres_into_pool_growth
                    + growth.attempt_snapshot_growth;
                arm_rows.push(json!({
                    "arm": arm.name(),
                    "ok": r.observed.success,
                    "attempts": r.attempts,
                    "accepted": r.accepted_steps,
                    "rejected": r.rejected_steps,
                    "jvp_calls": c.jvp_calls,
                    "rhs_calls": c.rhs_calls,
                    "pc_calls": pc_w.applications,
                    "poly_steps": g3.poly_steps,
                    "projection_hits": g3.projection_exact_exits + g3.projection_warm_starts,
                    "krylov_workspace_growth_events": growth_total,
                    "integrate_observed_alloc_count": alloc_count,
                    "integrate_observed_alloc_bytes": alloc_bytes,
                    "y_end_bits_head": r.observed.y.last().and_then(|v| v.first()).map(|x| x.to_bits()),
                }));
            }
            check_cases.push(json!({
                "case": case.name,
                "n": case.n,
                "extra_pc_work": case.extra_pc_work,
                "description": case.description,
                "arms": arm_rows,
            }));
        }
        let report = json!({
            "schema": "vigilode.rc.dag_exec.m21_timing_bench_check.v1",
            "mode": "check_no_wall_clock_timing",
            "williams_design": "6-arm balanced Williams Latin square",
            "cases": check_cases,
        });
        let text = serde_json::to_string_pretty(&report).unwrap();
        if let Some(path) = out_path {
            fs::write(&path, format!("{text}\n"))
                .map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))?;
        } else {
            println!("{text}");
        }
        return Ok(());
    }

    // --timing-cpu8 mode: serial Williams-balanced timing!
    let cpus_allowed = read_cpus_allowed();
    let reps_per_block = 3usize;
    let warmups = 3usize;
    let mut timed_cases = Vec::new();

    for case in &cases {
        let sched = OutputSchedule::new(case.clock.clone())?;
        // Pre-build one reusable workspace per arm
        let mut workspaces: Vec<Rodas5pMfFastWorkspace> = ARMS
            .iter()
            .map(|&arm| build_workspace(case, arm))
            .collect::<CoreResult<Vec<_>>>()?;

        // Warmup all 6 arms 3 times and capture deterministic witness counters + output bits
        let mut witnesses = Vec::new();
        for (idx, ws) in workspaces.iter_mut().enumerate() {
            let mut last_res = None;
            for _ in 0..warmups {
                last_res = Some(ws.integrate_observed(&case.ode, case.t_span, &case.y0, &opt, &sched)?);
            }
            let r = last_res.unwrap();
            let c = &r.observed.counters;
            let g3 = ws.g3_current_w_statistics();
            let pc_w = ws.stage_preconditioner_work();
            let bits: Vec<u64> = r.observed.y.iter().flatten().map(|v| v.to_bits()).collect();
            witnesses.push((ARMS[idx].name(), r.observed.success, c.jvp_calls, pc_w.applications, g3.poly_steps, bits));
        }

        // Timed Williams blocks: block_medians[arm][b]
        let mut block_medians = vec![vec![0.0_f64; blocks]; ARMS.len()];
        let mut raw_blocks = Vec::new();
        let mut witness_mismatches = 0u64;

        for b in 0..blocks {
            let order = WILLIAMS_6[b % 6];
            let mut order_names = Vec::with_capacity(6);
            for &arm_idx in &order {
                order_names.push(ARMS[arm_idx].name());
                let ws = &mut workspaces[arm_idx];
                let mut rep_ns = [0.0_f64; 3];
                for rep in 0..reps_per_block {
                    let t0 = Instant::now();
                    let r = ws.integrate_observed(&case.ode, case.t_span, &case.y0, &opt, &sched)?;
                    let elapsed = t0.elapsed().as_nanos() as f64;
                    black_box(&r.observed.y);
                    // Witness parity check outside timing window
                    let bits: Vec<u64> = r.observed.y.iter().flatten().map(|v| v.to_bits()).collect();
                    if bits != witnesses[arm_idx].5 || r.observed.counters.jvp_calls != witnesses[arm_idx].2 {
                        witness_mismatches += 1;
                    }
                    rep_ns[rep] = elapsed;
                }
                block_medians[arm_idx][b] = median_f64(&mut rep_ns);
            }
            raw_blocks.push(json!({
                "block": b,
                "order": order_names,
                "medians_ns": (0..ARMS.len()).map(|i| (ARMS[i].name().to_string(), json!(block_medians[i][b]))).collect::<serde_json::Map<String, Value>>(),
            }));
        }

        let mut arm_summary = serde_json::Map::new();
        for i in 0..ARMS.len() {
            let mut med_vec = block_medians[i].clone();
            let med_ns = median_f64(&mut med_vec);
            let mut ratios: Vec<f64> = (0..blocks)
                .map(|b| block_medians[0][b] / block_medians[i][b])
                .collect();
            let faster_blocks = ratios.iter().filter(|&&r| r < 1.0).count();
            let worst_ratio = ratios.iter().copied().fold(0.0_f64, f64::max);
            let best_ratio = ratios.iter().copied().fold(f64::INFINITY, f64::min);
            let med_ratio = median_f64(&mut ratios);
            arm_summary.insert(
                ARMS[i].name().to_string(),
                json!({
                    "median_ns": med_ns,
                    "jvp_calls": witnesses[i].2,
                    "pc_calls": witnesses[i].3,
                    "poly_steps": witnesses[i].4,
                    "cand_over_arm_median_ratio": med_ratio,
                    "cand_over_arm_best_ratio": best_ratio,
                    "cand_over_arm_worst_ratio": worst_ratio,
                    "cand_faster_blocks": faster_blocks,
                    "total_blocks": blocks,
                }),
            );
        }

        timed_cases.push(json!({
            "case": case.name,
            "n": case.n,
            "extra_pc_work": case.extra_pc_work,
            "description": case.description,
            "witness_mismatches": witness_mismatches,
            "arms": arm_summary,
            "blocks": raw_blocks,
        }));
    }

    let report = json!({
        "schema": "vigilode.rc.dag_exec.m21_cpu8_timing.v1",
        "mode": "timing_cpu8_williams_serial",
        "cpus_allowed_list": cpus_allowed,
        "williams_blocks": blocks,
        "reps_per_block": reps_per_block,
        "warmups": warmups,
        "arms": ARMS.iter().map(|a| a.name()).collect::<Vec<_>>(),
        "timing_authority_note": "Diagnostic serial CPU-8 measurement; timing_authority_registry remains HOLD (L-0007/L-0010/L-0025).",
        "cases": timed_cases,
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    let dest = out_path.unwrap_or_else(|| {
        "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M21/m21_cpu8_timing.json"
            .to_string()
    });
    fs::write(&dest, format!("{text}\n"))
        .map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))?;
    println!("Wrote serial CPU-8 timing JSON to {dest} (cpus_allowed_list={cpus_allowed}, blocks={blocks})");
    Ok(())
}
