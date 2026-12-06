//! Phase-decomposed dense-row cache cost probe (`VIGILODE-REL-BLOCKERS-20261206`).
//!
//! Implements the predeclared 12-cell probe in
//! `research/vigilode_release/20261206_blockers/numerical_and_cost/cache_phase_probe/PROBE_PLAN.json`
//! without altering or overwriting `20261206_frg/cache/raw/**`.

use rodas5p_core::CoreResult;
use rodas5p_integrators::evo_wave02::ShiftedStructureBandLinear;
use rodas5p_integrators::{AdaptiveStepConfig, ImexSplitProblem, OdeProblem, SparseLinearPart};
use serde::Serialize;
use serde_json::{Value, json};
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;
use vigilode::evo_wave06::{
    ComposedJvpDiscreteQuinticConfig, ComposedJvpDiscreteQuinticWorkspace,
    ComposedResidualQuinticConfig, ComposedResidualQuinticWorkspace, DenseCachePhaseNanos,
};

const H: f64 = 1.0 / 32.0;

static TRACK_ALLOC: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ZEROED_COUNT: AtomicU64 = AtomicU64::new(0);
static REALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static REQUESTED_BYTES: AtomicU64 = AtomicU64::new(0);
static DEALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static DEALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Default, Serialize)]
struct AllocDelta {
    alloc: u64,
    zeroed: u64,
    realloc: u64,
    requested_bytes: u64,
    dealloc: u64,
    dealloc_bytes: u64,
}

impl AllocDelta {
    fn requests(self) -> u64 {
        self.alloc + self.zeroed + self.realloc
    }
}

struct GatedCountingAllocator;

unsafe impl GlobalAlloc for GatedCountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACK_ALLOC.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            REQUESTED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if TRACK_ALLOC.load(Ordering::Relaxed) {
            ZEROED_COUNT.fetch_add(1, Ordering::Relaxed);
            REQUESTED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACK_ALLOC.load(Ordering::Relaxed) {
            REALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            REQUESTED_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if TRACK_ALLOC.load(Ordering::Relaxed) {
            DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            DEALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: GatedCountingAllocator = GatedCountingAllocator;

fn measure_alloc<T>(f: impl FnOnce() -> T) -> (T, AllocDelta) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ZEROED_COUNT.store(0, Ordering::SeqCst);
    REALLOC_COUNT.store(0, Ordering::SeqCst);
    REQUESTED_BYTES.store(0, Ordering::SeqCst);
    DEALLOC_COUNT.store(0, Ordering::SeqCst);
    DEALLOC_BYTES.store(0, Ordering::SeqCst);
    TRACK_ALLOC.store(true, Ordering::SeqCst);
    let out = f();
    TRACK_ALLOC.store(false, Ordering::SeqCst);
    let delta = AllocDelta {
        alloc: ALLOC_COUNT.load(Ordering::SeqCst),
        zeroed: ZEROED_COUNT.load(Ordering::SeqCst),
        realloc: REALLOC_COUNT.load(Ordering::SeqCst),
        requested_bytes: REQUESTED_BYTES.load(Ordering::SeqCst),
        dealloc: DEALLOC_COUNT.load(Ordering::SeqCst),
        dealloc_bytes: DEALLOC_BYTES.load(Ordering::SeqCst),
    };
    (out, delta)
}

#[derive(Clone, Copy)]
struct CellSpec {
    cell_id: &'static str,
    route: &'static str,
    n: usize,
    m: usize,
    lifted: bool,
    workspace_reused: bool,
}

const PLAN_CELLS: [CellSpec; 12] = [
    CellSpec {
        cell_id: "C3_n32_m1_lift1_reuse",
        route: "C3",
        n: 32,
        m: 1,
        lifted: true,
        workspace_reused: true,
    },
    CellSpec {
        cell_id: "C2_n32_m16_lift0_fresh",
        route: "C2",
        n: 32,
        m: 16,
        lifted: false,
        workspace_reused: false,
    },
    CellSpec {
        cell_id: "C3_n32_m1_lift1_fresh",
        route: "C3",
        n: 32,
        m: 1,
        lifted: true,
        workspace_reused: false,
    },
    CellSpec {
        cell_id: "C3_n32_m1_lift0_reuse",
        route: "C3",
        n: 32,
        m: 1,
        lifted: false,
        workspace_reused: true,
    },
    CellSpec {
        cell_id: "C3_n32_m16_lift1_reuse",
        route: "C3",
        n: 32,
        m: 16,
        lifted: true,
        workspace_reused: true,
    },
    CellSpec {
        cell_id: "C3_n512_m1_lift1_reuse",
        route: "C3",
        n: 512,
        m: 1,
        lifted: true,
        workspace_reused: true,
    },
    CellSpec {
        cell_id: "C3_n512_m16_lift1_reuse",
        route: "C3",
        n: 512,
        m: 16,
        lifted: true,
        workspace_reused: true,
    },
    CellSpec {
        cell_id: "C2_n32_m16_lift0_reuse",
        route: "C2",
        n: 32,
        m: 16,
        lifted: false,
        workspace_reused: true,
    },
    CellSpec {
        cell_id: "C2_n32_m16_lift1_fresh",
        route: "C2",
        n: 32,
        m: 16,
        lifted: true,
        workspace_reused: false,
    },
    CellSpec {
        cell_id: "C2_n32_m0_lift0_fresh",
        route: "C2",
        n: 32,
        m: 0,
        lifted: false,
        workspace_reused: false,
    },
    CellSpec {
        cell_id: "C2_n512_m16_lift0_fresh",
        route: "C2",
        n: 512,
        m: 16,
        lifted: false,
        workspace_reused: false,
    },
    CellSpec {
        cell_id: "C2_n512_m16_lift0_reuse",
        route: "C2",
        n: 512,
        m: 16,
        lifted: false,
        workspace_reused: true,
    },
];

fn lambda(i: usize) -> f64 {
    4.0 + (i % 13) as f64 * 0.25
}

fn build_model(n: usize) -> CoreResult<(ImexSplitProblem, OdeProblem, SparseLinearPart, Vec<f64>)> {
    let split = ImexSplitProblem::new(
        "frg-cache-diagonal-riccati",
        n,
        true,
        Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
            for (o, &v) in out.iter_mut().zip(y) {
                *o = -0.1 * v * v;
            }
            Ok(())
        }),
    )?
    .with_nonlinear_jvp(Arc::new(
        move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for ((o, &yi), &vi) in out.iter_mut().zip(y).zip(v) {
                *o = -0.2 * yi * vi;
            }
            Ok(())
        },
    ));
    let full = OdeProblem::new(
        "frg-cache-diagonal-riccati",
        n,
        Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
            for (i, (o, &v)) in out.iter_mut().zip(y).enumerate() {
                *o = -lambda(i) * v - 0.1 * v * v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                for (i, ((o, &yi), &vi)) in out.iter_mut().zip(y).zip(v).enumerate() {
                    *o = (-lambda(i) - 0.2 * yi) * vi;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )?;
    let linear = SparseLinearPart::new(
        n,
        n,
        (0..=n).collect(),
        (0..n).collect(),
        (0..n).map(|i| -lambda(i)).collect(),
    )?;
    let initial = (0..n).map(|i| 1.0 + i as f64 / (2 * n) as f64).collect();
    Ok((split, full, linear, initial))
}

fn times(m: usize) -> Vec<f64> {
    (0..=m + 1).map(|i| H * i as f64 / (m + 1) as f64).collect()
}

fn fixed_config() -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0,
        initial_step: H,
        min_step: H,
        max_step: H,
        max_attempts: 4,
        ..AdaptiveStepConfig::default()
    }
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

fn fnv1a_bits_matrix(rows: &[Vec<f64>]) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for row in rows {
        for &v in row {
            let b = v.to_bits().to_le_bytes();
            for byte in b {
                h1 ^= u64::from(byte);
                h1 = h1.wrapping_mul(0x100000001b3);
                h2 = h2.wrapping_mul(0x100000001b3) ^ u64::from(byte);
            }
        }
    }
    format!("{h1:016x}{h2:016x}")
}

fn reference_error(samples: &[Vec<f64>], requested: &[f64], y0: &[f64]) -> f64 {
    let mut error = 0.0_f64;
    for (state, &t) in samples.iter().zip(requested) {
        for (i, (&observed, &initial)) in state.iter().zip(y0).enumerate() {
            let rate = lambda(i);
            let e = (-rate * t).exp();
            let reference = rate * initial * e / (rate + 0.1 * initial * (1.0 - e));
            error = error.max((observed - reference).abs());
        }
    }
    error
}

fn calibrate_instant_clock(iterations: usize) -> Value {
    let mut accum = 0_u128;
    let outer = Instant::now();
    for _ in 0..iterations {
        let t0 = Instant::now();
        accum += black_box(t0.elapsed().as_nanos());
    }
    let total_ns = outer.elapsed().as_nanos();
    black_box(accum);
    let ns_per_pair = total_ns as f64 / iterations as f64;
    json!({
        "iterations": iterations,
        "total_ns": total_ns,
        "ns_per_instant_pair": ns_per_pair,
        "ns_per_instant_call_est": ns_per_pair * 0.5,
    })
}

struct SemanticObservation {
    final_time_bits: u64,
    final_state_bits: Vec<u64>,
    requested_times_bits: Vec<u64>,
    sample_bits_digest: String,
    sample_bits_full: Option<Vec<Vec<u64>>>,
    max_abs_err: f64,
    complete: bool,
    work_counters_debug: String,
    stats: Value,
}

fn run_c2_timing<const USE_ROW_CACHE: bool>(
    spec: CellSpec,
    batch_k: usize,
    include_full_samples: bool,
) -> CoreResult<(u128, u128, DenseCachePhaseNanos, SemanticObservation)> {
    let (split, _, linear, initial) = build_model(spec.n)?;
    let requested = times(spec.m);
    let cfg_step = fixed_config();
    let mut config = ComposedResidualQuinticConfig::candidate_w6_c2();
    config.enable_quintic_lift = spec.lifted;

    // 1. Uninstrumented batched total
    let uninst_total_ns = if spec.workspace_reused {
        let mut ws = ComposedResidualQuinticWorkspace::new_for_phase_probe(
            spec.n,
            config.clone(),
            USE_ROW_CACHE,
        )?;
        let mut backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear)?;
        let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
        let mut fy = vec![f64::NAN; spec.n];
        let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
            &split,
            &mut backend,
            None,
            (0.0, H),
            &initial,
            &requested,
            &cfg_step,
            &mut out,
            &mut fy,
            None,
        )?;
        let t0 = Instant::now();
        for _ in 0..batch_k {
            let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &split,
                &mut backend,
                None,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )?;
            black_box(&out);
            black_box(&fy);
        }
        t0.elapsed().as_nanos()
    } else {
        let t0 = Instant::now();
        for _ in 0..batch_k {
            let mut ws = ComposedResidualQuinticWorkspace::new_for_phase_probe(
                spec.n,
                config.clone(),
                USE_ROW_CACHE,
            )?;
            let mut backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear)?;
            let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
            let mut fy = vec![f64::NAN; spec.n];
            let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &split,
                &mut backend,
                None,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )?;
            black_box(&out);
            black_box(&fy);
        }
        t0.elapsed().as_nanos()
    };

    // 2. Phase-decomposed batched run
    let mut setup_batch_ns = 0_u128;
    let mut phases = DenseCachePhaseNanos::default();
    let mut last_obs = None;

    if spec.workspace_reused {
        let mut ws =
            ComposedResidualQuinticWorkspace::new_for_phase_probe(spec.n, config, USE_ROW_CACHE)?;
        let mut backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear)?;
        let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
        let mut fy = vec![f64::NAN; spec.n];
        for iter in 0..batch_k {
            let (t, counters, stats, partial, _) = ws
                .integrate_sampled_into_phase_probe::<USE_ROW_CACHE, true>(
                    &split,
                    &mut backend,
                    None,
                    (0.0, H),
                    &initial,
                    &requested,
                    &cfg_step,
                    &mut out,
                    &mut fy,
                    Some(&mut phases),
                )?;
            black_box(&out);
            black_box(&fy);
            if iter + 1 == batch_k {
                last_obs = Some(SemanticObservation {
                    final_time_bits: t.to_bits(),
                    final_state_bits: bits(&fy),
                    requested_times_bits: bits(&requested),
                    sample_bits_digest: fnv1a_bits_matrix(&out),
                    sample_bits_full: if include_full_samples {
                        Some(out.iter().map(|r| bits(r)).collect())
                    } else {
                        None
                    },
                    max_abs_err: reference_error(&out, &requested, &initial),
                    complete: partial.is_none() && t.to_bits() == H.to_bits(),
                    work_counters_debug: format!("{counters:?}"),
                    stats: serde_json::to_value(&stats).expect("serializable stats"),
                });
            }
        }
    } else {
        for iter in 0..batch_k {
            let t_setup = Instant::now();
            let mut ws = ComposedResidualQuinticWorkspace::new_for_phase_probe(
                spec.n,
                config.clone(),
                USE_ROW_CACHE,
            )?;
            let mut backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear)?;
            let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
            let mut fy = vec![f64::NAN; spec.n];
            setup_batch_ns += t_setup.elapsed().as_nanos();
            let (t, counters, stats, partial, _) = ws
                .integrate_sampled_into_phase_probe::<USE_ROW_CACHE, true>(
                    &split,
                    &mut backend,
                    None,
                    (0.0, H),
                    &initial,
                    &requested,
                    &cfg_step,
                    &mut out,
                    &mut fy,
                    Some(&mut phases),
                )?;
            black_box(&out);
            black_box(&fy);
            if iter + 1 == batch_k {
                last_obs = Some(SemanticObservation {
                    final_time_bits: t.to_bits(),
                    final_state_bits: bits(&fy),
                    requested_times_bits: bits(&requested),
                    sample_bits_digest: fnv1a_bits_matrix(&out),
                    sample_bits_full: if include_full_samples {
                        Some(out.iter().map(|r| bits(r)).collect())
                    } else {
                        None
                    },
                    max_abs_err: reference_error(&out, &requested, &initial),
                    complete: partial.is_none() && t.to_bits() == H.to_bits(),
                    work_counters_debug: format!("{counters:?}"),
                    stats: serde_json::to_value(&stats).expect("serializable stats"),
                });
            }
        }
    }

    Ok((uninst_total_ns, setup_batch_ns, phases, last_obs.unwrap()))
}

fn run_c3_timing<const USE_ROW_CACHE: bool>(
    spec: CellSpec,
    batch_k: usize,
    include_full_samples: bool,
) -> CoreResult<(u128, u128, DenseCachePhaseNanos, SemanticObservation)> {
    let (_, full, _, initial) = build_model(spec.n)?;
    let requested = times(spec.m);
    let cfg_step = fixed_config();
    let mut config = ComposedJvpDiscreteQuinticConfig::candidate_w6_c3();
    config.enable_quintic_lift = spec.lifted;

    // 1. Uninstrumented batched total
    let uninst_total_ns = if spec.workspace_reused {
        let mut ws = ComposedJvpDiscreteQuinticWorkspace::new_for_phase_probe(
            spec.n,
            config.clone(),
            USE_ROW_CACHE,
        )?;
        let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
        let mut fy = vec![f64::NAN; spec.n];
        let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
            &full,
            (0.0, H),
            &initial,
            &requested,
            &cfg_step,
            &mut out,
            &mut fy,
            None,
        )?;
        let t0 = Instant::now();
        for _ in 0..batch_k {
            let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &full,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )?;
            black_box(&out);
            black_box(&fy);
        }
        t0.elapsed().as_nanos()
    } else {
        let t0 = Instant::now();
        for _ in 0..batch_k {
            let mut ws = ComposedJvpDiscreteQuinticWorkspace::new_for_phase_probe(
                spec.n,
                config.clone(),
                USE_ROW_CACHE,
            )?;
            let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
            let mut fy = vec![f64::NAN; spec.n];
            let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &full,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )?;
            black_box(&out);
            black_box(&fy);
        }
        t0.elapsed().as_nanos()
    };

    // 2. Phase-decomposed batched run
    let mut setup_batch_ns = 0_u128;
    let mut phases = DenseCachePhaseNanos::default();
    let mut last_obs = None;

    if spec.workspace_reused {
        let mut ws = ComposedJvpDiscreteQuinticWorkspace::new_for_phase_probe(
            spec.n,
            config,
            USE_ROW_CACHE,
        )?;
        let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
        let mut fy = vec![f64::NAN; spec.n];
        for iter in 0..batch_k {
            let (t, counters, stats, partial, _) = ws
                .integrate_sampled_into_phase_probe::<USE_ROW_CACHE, true>(
                    &full,
                    (0.0, H),
                    &initial,
                    &requested,
                    &cfg_step,
                    &mut out,
                    &mut fy,
                    Some(&mut phases),
                )?;
            black_box(&out);
            black_box(&fy);
            if iter + 1 == batch_k {
                last_obs = Some(SemanticObservation {
                    final_time_bits: t.to_bits(),
                    final_state_bits: bits(&fy),
                    requested_times_bits: bits(&requested),
                    sample_bits_digest: fnv1a_bits_matrix(&out),
                    sample_bits_full: if include_full_samples {
                        Some(out.iter().map(|r| bits(r)).collect())
                    } else {
                        None
                    },
                    max_abs_err: reference_error(&out, &requested, &initial),
                    complete: partial.is_none() && t.to_bits() == H.to_bits(),
                    work_counters_debug: format!("{counters:?}"),
                    stats: serde_json::to_value(&stats).expect("serializable stats"),
                });
            }
        }
    } else {
        for iter in 0..batch_k {
            let t_setup = Instant::now();
            let mut ws = ComposedJvpDiscreteQuinticWorkspace::new_for_phase_probe(
                spec.n,
                config.clone(),
                USE_ROW_CACHE,
            )?;
            let mut out = vec![vec![f64::NAN; spec.n]; requested.len()];
            let mut fy = vec![f64::NAN; spec.n];
            setup_batch_ns += t_setup.elapsed().as_nanos();
            let (t, counters, stats, partial, _) = ws
                .integrate_sampled_into_phase_probe::<USE_ROW_CACHE, true>(
                    &full,
                    (0.0, H),
                    &initial,
                    &requested,
                    &cfg_step,
                    &mut out,
                    &mut fy,
                    Some(&mut phases),
                )?;
            black_box(&out);
            black_box(&fy);
            if iter + 1 == batch_k {
                last_obs = Some(SemanticObservation {
                    final_time_bits: t.to_bits(),
                    final_state_bits: bits(&fy),
                    requested_times_bits: bits(&requested),
                    sample_bits_digest: fnv1a_bits_matrix(&out),
                    sample_bits_full: if include_full_samples {
                        Some(out.iter().map(|r| bits(r)).collect())
                    } else {
                        None
                    },
                    max_abs_err: reference_error(&out, &requested, &initial),
                    complete: partial.is_none() && t.to_bits() == H.to_bits(),
                    work_counters_debug: format!("{counters:?}"),
                    stats: serde_json::to_value(&stats).expect("serializable stats"),
                });
            }
        }
    }

    Ok((uninst_total_ns, setup_batch_ns, phases, last_obs.unwrap()))
}

fn run_alloc_cell<const USE_ROW_CACHE: bool>(spec: CellSpec) -> CoreResult<Value> {
    let (split, full, linear, initial) = build_model(spec.n)?;
    let requested = times(spec.m);
    let cfg_step = fixed_config();

    if spec.route == "C2" {
        let mut config = ComposedResidualQuinticConfig::candidate_w6_c2();
        config.enable_quintic_lift = spec.lifted;
        let ((mut ws, mut backend, mut out, mut fy), setup_alloc) = measure_alloc(|| {
            let ws = ComposedResidualQuinticWorkspace::new_for_phase_probe(
                spec.n,
                config,
                USE_ROW_CACHE,
            )
            .unwrap();
            let backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
            let out = vec![vec![f64::NAN; spec.n]; requested.len()];
            let fy = vec![f64::NAN; spec.n];
            (ws, backend, out, fy)
        });
        if spec.workspace_reused {
            let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &split,
                &mut backend,
                None,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )?;
        }
        let ((t, counters, stats, partial, _), int_alloc) = measure_alloc(|| {
            ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &split,
                &mut backend,
                None,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )
            .unwrap()
        });
        Ok(json!({
            "cell_id": spec.cell_id,
            "route": spec.route,
            "n": spec.n,
            "m": spec.m,
            "lifted": spec.lifted,
            "workspace_reused": spec.workspace_reused,
            "setup_alloc": if spec.workspace_reused { Value::Null } else { serde_json::to_value(setup_alloc).unwrap() },
            "integration_output_alloc": serde_json::to_value(int_alloc).unwrap(),
            "integration_output_alloc_requests": int_alloc.requests(),
            "final_time_bits": t.to_bits(),
            "final_state_bits": bits(&fy),
            "sample_bits_digest": fnv1a_bits_matrix(&out),
            "complete": partial.is_none() && t.to_bits() == H.to_bits(),
            "work_counters_debug": format!("{counters:?}"),
            "stats": serde_json::to_value(&stats).unwrap(),
        }))
    } else {
        let mut config = ComposedJvpDiscreteQuinticConfig::candidate_w6_c3();
        config.enable_quintic_lift = spec.lifted;
        let ((mut ws, mut out, mut fy), setup_alloc) = measure_alloc(|| {
            let ws = ComposedJvpDiscreteQuinticWorkspace::new_for_phase_probe(
                spec.n,
                config,
                USE_ROW_CACHE,
            )
            .unwrap();
            let out = vec![vec![f64::NAN; spec.n]; requested.len()];
            let fy = vec![f64::NAN; spec.n];
            (ws, out, fy)
        });
        if spec.workspace_reused {
            let _ = ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &full,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )?;
        }
        let ((t, counters, stats, partial, _), int_alloc) = measure_alloc(|| {
            ws.integrate_sampled_into_phase_probe::<USE_ROW_CACHE, false>(
                &full,
                (0.0, H),
                &initial,
                &requested,
                &cfg_step,
                &mut out,
                &mut fy,
                None,
            )
            .unwrap()
        });
        Ok(json!({
            "cell_id": spec.cell_id,
            "route": spec.route,
            "n": spec.n,
            "m": spec.m,
            "lifted": spec.lifted,
            "workspace_reused": spec.workspace_reused,
            "setup_alloc": if spec.workspace_reused { Value::Null } else { serde_json::to_value(setup_alloc).unwrap() },
            "integration_output_alloc": serde_json::to_value(int_alloc).unwrap(),
            "integration_output_alloc_requests": int_alloc.requests(),
            "final_time_bits": t.to_bits(),
            "final_state_bits": bits(&fy),
            "sample_bits_digest": fnv1a_bits_matrix(&out),
            "complete": partial.is_none() && t.to_bits() == H.to_bits(),
            "work_counters_debug": format!("{counters:?}"),
            "stats": serde_json::to_value(&stats).unwrap(),
        }))
    }
}

struct Cli {
    mode: String,
    arm: String,
    block: usize,
    reps: usize,
    batch_k: usize,
    out_path: Option<String>,
}

fn parse_args() -> Result<Cli, String> {
    let mut mode = None;
    let mut arm = "dense_row_cache".to_string();
    let mut block = 0_usize;
    let mut reps = 3_usize;
    let mut batch_k = 64_usize;
    let mut out_path = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let val = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--mode" => mode = Some(val),
            "--arm" => arm = val,
            "--block" => block = val.parse().map_err(|e| format!("bad --block: {e}"))?,
            "--reps" => reps = val.parse().map_err(|e| format!("bad --reps: {e}"))?,
            "--batch-k" => batch_k = val.parse().map_err(|e| format!("bad --batch-k: {e}"))?,
            "--out" => out_path = Some(val),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    Ok(Cli {
        mode: mode.ok_or_else(|| "--mode <timing|alloc|smoke> is required".to_string())?,
        arm,
        block,
        reps,
        batch_k,
        out_path,
    })
}

fn run_smoke() -> CoreResult<Value> {
    let smoke_cells = [PLAN_CELLS[0], PLAN_CELLS[1]];
    let mut checks = Vec::new();
    for spec in smoke_cells {
        let (u_off, s_off, p_off, o_off) = if spec.route == "C2" {
            run_c2_timing::<false>(spec, 4, true)?
        } else {
            run_c3_timing::<false>(spec, 4, true)?
        };
        let (u_on, s_on, p_on, o_on) = if spec.route == "C2" {
            run_c2_timing::<true>(spec, 4, true)?
        } else {
            run_c3_timing::<true>(spec, 4, true)?
        };
        assert_eq!(o_off.final_time_bits, o_on.final_time_bits);
        assert_eq!(o_off.final_state_bits, o_on.final_state_bits);
        assert_eq!(o_off.sample_bits_digest, o_on.sample_bits_digest);
        assert_eq!(o_off.work_counters_debug, o_on.work_counters_debug);
        assert_eq!(o_off.stats, o_on.stats);
        let a_off = run_alloc_cell::<false>(spec)?;
        let a_on = run_alloc_cell::<true>(spec)?;
        assert_eq!(a_off["integration_output_alloc_requests"].as_u64(), Some(0));
        assert_eq!(a_on["integration_output_alloc_requests"].as_u64(), Some(0));
        if !spec.workspace_reused {
            let z_off = a_off["setup_alloc"]["zeroed"].as_u64().unwrap();
            let z_on = a_on["setup_alloc"]["zeroed"].as_u64().unwrap();
            let b_off = a_off["setup_alloc"]["requested_bytes"].as_u64().unwrap();
            let b_on = a_on["setup_alloc"]["requested_bytes"].as_u64().unwrap();
            assert_eq!(z_on - z_off, 1);
            assert_eq!(b_on - b_off, (24 * spec.n) as u64);
        }
        checks.push(json!({
            "cell_id": spec.cell_id,
            "bit_identical": true,
            "uninst_off_ns": u_off,
            "uninst_on_ns": u_on,
            "setup_off_ns": s_off,
            "setup_on_ns": s_on,
            "phases_off": p_off,
            "phases_on": p_on,
            "alloc_off": a_off["setup_alloc"],
            "alloc_on": a_on["setup_alloc"],
            "integration_alloc_requests_both_zero": true,
        }));
    }
    Ok(json!({
        "schema": "vigilode.frg-cache-phase-probe-smoke.v1",
        "manifest_dir": env!("CARGO_MANIFEST_DIR"),
        "checks": checks,
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = parse_args().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let payload = match cli.mode.as_str() {
        "smoke" => {
            let res = run_smoke()?;
            println!("PHASE_PROBE_SMOKE_OK {}", res);
            res
        }
        "alloc" => {
            let use_cache = match cli.arm.as_str() {
                "recompute_baseline" => false,
                "dense_row_cache" => true,
                other => {
                    return Err(format!("unknown --arm {other}").into());
                }
            };
            let mut records = Vec::with_capacity(PLAN_CELLS.len());
            for spec in PLAN_CELLS {
                let row = if use_cache {
                    run_alloc_cell::<true>(spec)?
                } else {
                    run_alloc_cell::<false>(spec)?
                };
                records.push(row);
            }
            json!({
                "schema": "vigilode.frg-cache-phase-probe-alloc.v1",
                "arm": cli.arm,
                "use_row_cache": use_cache,
                "manifest_dir": env!("CARGO_MANIFEST_DIR"),
                "records": records,
            })
        }
        "timing" => {
            let use_cache = match cli.arm.as_str() {
                "recompute_baseline" => false,
                "dense_row_cache" => true,
                other => {
                    return Err(format!("unknown --arm {other}").into());
                }
            };
            let clock_calibration = calibrate_instant_clock(10_000);
            let mut records = Vec::with_capacity(PLAN_CELLS.len() * cli.reps);
            for spec in PLAN_CELLS {
                let mut ref_digest: Option<String> = None;
                for rep in 0..cli.reps {
                    let include_full = rep == 0;
                    let (uninst_total_ns, setup_batch_ns, phases, obs) =
                        match (spec.route, use_cache) {
                            ("C2", false) => {
                                run_c2_timing::<false>(spec, cli.batch_k, include_full)?
                            }
                            ("C2", true) => run_c2_timing::<true>(spec, cli.batch_k, include_full)?,
                            ("C3", false) => {
                                run_c3_timing::<false>(spec, cli.batch_k, include_full)?
                            }
                            ("C3", true) => run_c3_timing::<true>(spec, cli.batch_k, include_full)?,
                            _ => unreachable!(),
                        };
                    if let Some(prev) = &ref_digest {
                        assert_eq!(prev, &obs.sample_bits_digest, "rep digest drift");
                    } else {
                        ref_digest = Some(obs.sample_bits_digest.clone());
                    }
                    let phase_sum_ns = setup_batch_ns
                        + phases.stage_and_replay_ns
                        + phases.row_formation_ns
                        + phases.midpoint_lift_ns
                        + phases.consumer_eval_load_ns
                        + phases.output_commit_ns;
                    records.push(json!({
                        "cell_id": spec.cell_id,
                        "route": spec.route,
                        "dimension": spec.n,
                        "interior_queries": spec.m,
                        "lifted": spec.lifted,
                        "workspace_reused": spec.workspace_reused,
                        "block": cli.block,
                        "rep": rep,
                        "batch_k": cli.batch_k,
                        "arm": cli.arm,
                        "use_row_cache": use_cache,
                        "uninstrumented_total_batch_ns": uninst_total_ns,
                        "phase_setup_batch_ns": setup_batch_ns,
                        "phase_stage_and_replay_batch_ns": phases.stage_and_replay_ns,
                        "phase_row_formation_batch_ns": phases.row_formation_ns,
                        "phase_midpoint_lift_batch_ns": phases.midpoint_lift_ns,
                        "phase_consumer_eval_load_batch_ns": phases.consumer_eval_load_ns,
                        "phase_output_commit_batch_ns": phases.output_commit_ns,
                        "phase_sum_batch_ns": phase_sum_ns,
                        "refresh_calls_batch": phases.refresh_calls,
                        "dense_row_reads_batch": phases.dense_row_reads,
                        "final_time_bits": obs.final_time_bits,
                        "final_state_bits": obs.final_state_bits,
                        "requested_times_bits": obs.requested_times_bits,
                        "sample_bits_digest": obs.sample_bits_digest,
                        "sample_bits": obs.sample_bits_full,
                        "max_absolute_error_named_riccati_reference": obs.max_abs_err,
                        "complete": obs.complete,
                        "work_counters_debug": obs.work_counters_debug,
                        "stats": obs.stats,
                    }));
                }
            }
            json!({
                "schema": "vigilode.frg-cache-phase-probe-timing.v1",
                "arm": cli.arm,
                "use_row_cache": use_cache,
                "block": cli.block,
                "reps": cli.reps,
                "batch_k": cli.batch_k,
                "manifest_dir": env!("CARGO_MANIFEST_DIR"),
                "clock_calibration": clock_calibration,
                "records": records,
            })
        }
        other => return Err(format!("unknown --mode {other}").into()),
    };

    if let Some(path) = cli.out_path {
        if let Some(parent) = std::path::Path::new(&path).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, serde_json::to_string_pretty(&payload)?)?;
    }
    Ok(())
}
