//! VG-1 zero hot-loop heap allocation contracts for VIGILODE-EVO-v1.0 wave04.
//! MUST be executed with `-- --test-threads=1` so global CountingAlloc counters are thread-isolated.
use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::TAU;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rodas5p_core::{SparseLuPath, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, SparseDirectImexLinear, SparseLinearPart,
};
use vigilode::evo_wave04::{
    CausalChartConfig, CausalChartWorkspace, CheckedPeriodicDeclaration,
    ShiftedStructureCheckedPeriodicLinear, SourceSpatial1dLinear, SourceSpatial1dWorkspace,
    SourceSpatialConfig,
};

struct CountingAlloc;
static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn measure_allocs<F: FnOnce()>(f: F) -> (usize, usize) {
    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);
    f();
    COUNTING.store(false, Ordering::SeqCst);
    (
        ALLOC_CALLS.load(Ordering::SeqCst),
        REALLOC_CALLS.load(Ordering::SeqCst),
    )
}

fn periodic_1d_csc(n: usize, rate: f64) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for col in 0..n {
        let prev = (col + n - 1) % n;
        let next = (col + 1) % n;
        let mut entries = vec![(prev, rate), (col, -2.0 * rate), (next, rate)];
        entries.sort_by_key(|e| e.0);
        for (r, v) in entries {
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

fn open_1d_csc(n: usize, rate: f64) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for col in 0..n {
        if col > 0 {
            row_idx.push(col - 1);
            values.push(rate);
        }
        row_idx.push(col);
        values.push(-2.0 * rate - 1.0);
        if col + 1 < n {
            row_idx.push(col + 1);
            values.push(rate);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

#[test]
fn vg1_sp_seed_and_sp03_hot_loop_zero_allocations() {
    let n = 32usize;
    let rate = 0.05 * (n * n) as f64;
    for (label, lp) in [
        ("periodic", periodic_1d_csc(n, rate)),
        ("open", open_1d_csc(n, rate)),
    ] {
        let prob = ImexSplitProblem::new(
            label,
            n,
            false,
            Arc::new(|t, y, out| {
                for (i, (d, &v)) in out.iter_mut().zip(y).enumerate() {
                    *d = 0.2 * (3.0 * t + 0.1 * i as f64).sin() + v * (1.0 - v);
                }
                Ok(())
            }),
        )
        .unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| 0.5 + 0.2 * (TAU * i as f64 / n as f64).sin())
            .collect();
        let times = vec![0.0, 0.02, 0.05, 0.08, 0.1];
        let mut out_states: Vec<Vec<f64>> = (0..times.len()).map(|_| vec![0.0; n]).collect();
        let adaptive = AdaptiveStepConfig {
            rtol: 1e-5,
            atol: 1e-7,
            initial_step: 5e-3,
            max_attempts: 2000,
            ..Default::default()
        };
        let mut lin = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
        let mut ws = SourceSpatial1dWorkspace::new(n).unwrap();
        for cfg in [
            SourceSpatialConfig::seed_1d_native(),
            SourceSpatialConfig::candidate_03_1d_affine_phi(),
        ] {
            for run in 0..2 {
                ws.reset_stats();
                lin.reset_numeric_state();
                let mut counters = WorkCounters::default();
                let (allocs, reallocs) = measure_allocs(|| {
                    let (acc, _, _, _, _) = ws
                        .integrate_into_preallocated(
                            &prob,
                            &mut lin,
                            (0.0, 0.1),
                            &y0,
                            &adaptive,
                            &cfg,
                            &times,
                            &mut out_states,
                            &mut counters,
                        )
                        .unwrap();
                    assert!(acc > 0);
                });
                assert_eq!(
                    (allocs, reallocs),
                    (0, 0),
                    "{label} {cfg:?} run {run}: nonzero hot-loop allocs"
                );
            }
        }
    }
}

fn periodic_2d_csc(nx: usize, ny: usize, rx: f64, ry: f64) -> SparseLinearPart {
    let n = nx * ny;
    let mut col_ptr = vec![0usize; n + 1];
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    for iy in 0..ny {
        for ix in 0..nx {
            let j = iy * nx + ix;
            let xm = iy * nx + (ix + nx - 1) % nx;
            let xp = iy * nx + (ix + 1) % nx;
            let ym = ((iy + ny - 1) % ny) * nx + ix;
            let yp = ((iy + 1) % ny) * nx + ix;
            let mut entries = vec![
                (j, -2.0 * (rx + ry)),
                (xm, rx),
                (xp, rx),
                (ym, ry),
                (yp, ry),
            ];
            entries.sort_by_key(|e| e.0);
            for (row, val) in entries {
                row_idx.push(row);
                values.push(val);
            }
            col_ptr[j + 1] = row_idx.len();
        }
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

#[test]
fn vg1_ss04_checked_periodic_hot_loop_zero_allocations() {
    // 1D periodic (n=64) AND 2D periodic (8x8, n=64): fresh + reset_numeric_state reuse inside ImexRosenbrockWorkspace
    let n = 64usize;
    let rate1d = 0.05 * (n * n) as f64;
    let lp1d = periodic_1d_csc(n, rate1d);
    let decl1d = CheckedPeriodicDeclaration {
        cells: vec![n],
        rates: vec![rate1d],
    };
    let lp2d = periodic_2d_csc(8, 8, 2.0, 1.0);
    let decl2d = CheckedPeriodicDeclaration {
        cells: vec![8, 8],
        rates: vec![2.0, 1.0],
    };
    let prob = ImexSplitProblem::new(
        "ss04-alloc",
        n,
        false,
        Arc::new(|t, y, out| {
            for (i, (d, &v)) in out.iter_mut().zip(y).enumerate() {
                *d = 0.1 * (t + 0.05 * i as f64).sin() - 0.05 * v * v;
            }
            Ok(())
        }),
    )
    .unwrap();
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.5 + 0.2 * (TAU * i as f64 / n as f64).cos())
        .collect();
    let mut y_out = vec![0.0; n];
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-5,
        atol: 1e-7,
        initial_step: 5e-3,
        max_attempts: 2000,
        ..Default::default()
    };
    let imex_cfg = ImexRosenbrockConfig::default();
    let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();

    for (label, lp, decl) in [
        ("1d-periodic", &lp1d, &decl1d),
        ("2d-periodic", &lp2d, &decl2d),
    ] {
        let mut lin = ShiftedStructureCheckedPeriodicLinear::new(lp, decl).unwrap();
        for run in 0..2 {
            if run == 1 {
                lin.reset_numeric_state();
            }
            let mut counters = WorkCounters::default();
            let (allocs, reallocs) = measure_allocs(|| {
                let (acc, _, _, ok) = ws
                    .integrate_endpoints_into(
                        &prob,
                        &mut lin,
                        (0.0, 0.05),
                        &y0,
                        &adaptive,
                        &imex_cfg,
                        &mut y_out,
                        &mut counters,
                    )
                    .unwrap();
                assert!(ok && acc > 0);
            });
            assert_eq!(
                (allocs, reallocs),
                (0, 0),
                "SS-04 {label} run {run} hot-loop integration must allocate 0 times"
            );
        }
    }
}

#[test]
fn vg1_cc_seed_and_cc11_hot_loop_zero_allocations() {
    let n = 16usize;
    let rate = 0.05 * (n * n) as f64;
    let lp = open_1d_csc(n, rate);
    let prob = ImexSplitProblem::new(
        "cc-alloc",
        n,
        false,
        Arc::new(|t, y, out| {
            for (i, (d, &v)) in out.iter_mut().zip(y).enumerate() {
                *d = 0.2 * (2.0 * t + 0.1 * i as f64).cos() - 0.1 * v * v;
            }
            Ok(())
        }),
    )
    .unwrap();
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.1 * (i as f64).sin()).collect();
    let times = vec![0.0, 0.025, 0.05, 0.075, 0.1];
    let mut out_states: Vec<Vec<f64>> = (0..times.len()).map(|_| vec![0.0; n]).collect();
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-5,
        atol: 1e-7,
        initial_step: 5e-3,
        max_attempts: 2000,
        ..Default::default()
    };

    // 1. Fresh AND reuse zero-alloc of CausalChartWorkspace paired with SourceSpatial1dLinear (no priming!)
    let mut ws = CausalChartWorkspace::new(n).unwrap();
    for cfg in [
        CausalChartConfig::seed_identity_deg3(),
        CausalChartConfig::candidate_11_retrospective_deg3(),
    ] {
        let mut lin_1d = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
        for run in 0..2 {
            ws.reset_stats();
            if run == 1 {
                lin_1d.reset_numeric_state();
            }
            let mut counters = WorkCounters::default();
            let (allocs, reallocs) = measure_allocs(|| {
                let (acc, _, _, _, _) = ws
                    .integrate_into_preallocated(
                        &prob,
                        &mut lin_1d,
                        (0.0, 0.1),
                        &y0,
                        &adaptive,
                        &cfg,
                        &times,
                        &mut out_states,
                        &mut counters,
                    )
                    .unwrap();
                assert!(acc > 0);
            });
            assert_eq!(
                (allocs, reallocs),
                (0, 0),
                "CC {cfg:?} with SourceSpatial1dLinear run {run}: nonzero hot-loop allocs"
            );
        }
    }

    // 2. Reuse zero-alloc paired with SparseDirectImexLinear (after numeric LU buffer prime)
    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut prime_c = WorkCounters::default();
    lin.prepare_shifted(0.0, 1e-3, &mut prime_c).unwrap();
    for cfg in [
        CausalChartConfig::seed_identity_deg3(),
        CausalChartConfig::candidate_11_retrospective_deg3(),
    ] {
        for run in 0..2 {
            ws.reset_stats();
            let mut counters = WorkCounters::default();
            let (allocs, reallocs) = measure_allocs(|| {
                let (acc, _, _, _, _) = ws
                    .integrate_into_preallocated(
                        &prob,
                        &mut lin,
                        (0.0, 0.1),
                        &y0,
                        &adaptive,
                        &cfg,
                        &times,
                        &mut out_states,
                        &mut counters,
                    )
                    .unwrap();
                assert!(acc > 0);
            });
            assert_eq!(
                (allocs, reallocs),
                (0, 0),
                "CC {cfg:?} with SparseDirectImexLinear run {run}: nonzero hot-loop allocs"
            );
        }
    }
}
