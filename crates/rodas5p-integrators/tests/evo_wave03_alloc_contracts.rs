//! VG-1 zero hot-loop heap allocation contracts for VIGILODE-EVO-v1.0 wave03.
//! MUST be executed with `-- --test-threads=1` so global CountingAlloc counters are thread-isolated.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rodas5p_core::{SparseLuPath, WorkCounters};
use rodas5p_integrators::{
    ImexSplitProblem, OdeProblem, SparseDirectImexLinear, SparseLinearPart,
    evo_wave03::{
        DenseDefectConfig, DenseDefectRunner, PhiSourceW3Config, PhiSourceW3Workspace,
        ResidualLiftW3Config, ResidualLiftW3Workspace,
    },
    stage_clients::{SparseLuStageClient, assembly::SparsityPattern},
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

fn tridiag_csc(n: usize) -> SparseLinearPart {
    let mut col_ptr = vec![0usize];
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    for j in 0..n {
        if j > 0 {
            row_idx.push(j - 1);
            values.push(1.0);
        }
        row_idx.push(j);
        values.push(-2.0);
        if j + 1 < n {
            row_idx.push(j + 1);
            values.push(1.0);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

#[test]
fn vg1_dd08_and_dd_seed_probe_and_requested_emit_zero_allocations() {
    let n = 32usize;
    let mut rows = Vec::with_capacity(n);
    for i in 0..n {
        let mut r = Vec::new();
        if i > 0 {
            r.push(i - 1);
        }
        r.push(i);
        if i + 1 < n {
            r.push(i + 1);
        }
        rows.push(r);
    }
    let pat = SparsityPattern::from_rows(n, &rows).unwrap();
    let client = SparseLuStageClient::with_path(&pat, SparseLuPath::FlopThreshold).unwrap();
    let mut runner = DenseDefectRunner::new(n, Box::new(client)).unwrap();

    let problem = OdeProblem::new(
        "vg1-dd",
        n,
        Arc::new(move |_t, y, out| {
            for i in 0..n {
                let left = if i > 0 { y[i - 1] } else { 0.0 };
                let right = if i + 1 < n { y[i + 1] } else { 0.0 };
                out[i] = (left - 2.0 * y[i] + right) - 0.5 * y[i] * y[i];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, y, v, out| {
            for i in 0..n {
                let left = if i > 0 { v[i - 1] } else { 0.0 };
                let right = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = (left - 2.0 * v[i] + right) - y[i] * v[i];
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();

    let y_old = vec![0.5; n];
    let y_new = vec![0.49; n];
    let u_stages = vec![0.001; 8 * n];
    let mut out_emit = vec![0.0; n];
    let mut counters = WorkCounters::default();
    let cfg_08 = DenseDefectConfig::candidate_08_two_node_w();
    let cfg_seed = DenseDefectConfig::seed_midpoint_w();

    // Warmup 1 call (initializes NumericLu value buffers inside SparseDirectSolver)
    runner
        .probe_and_emit_hot_loop_for_vg1(
            &problem,
            0.0,
            &y_old,
            &y_new,
            &u_stages,
            0.01,
            1e-8,
            1e-6,
            &cfg_08,
            0.37,
            &mut out_emit,
            &mut counters,
        )
        .unwrap();

    let allocs_08 = measure_allocs(|| {
        for _ in 0..10 {
            let est = runner
                .probe_and_emit_hot_loop_for_vg1(
                    &problem,
                    0.01,
                    &y_old,
                    &y_new,
                    &u_stages,
                    0.01,
                    1e-8,
                    1e-6,
                    &cfg_08,
                    0.37,
                    &mut out_emit,
                    &mut counters,
                )
                .unwrap();
            assert!(est.is_finite());
        }
    });
    assert_eq!(allocs_08, (0, 0), "DD-08 hot loop must allocate 0");

    let allocs_seed = measure_allocs(|| {
        for _ in 0..10 {
            let est = runner
                .probe_and_emit_hot_loop_for_vg1(
                    &problem,
                    0.01,
                    &y_old,
                    &y_new,
                    &u_stages,
                    0.01,
                    1e-8,
                    1e-6,
                    &cfg_seed,
                    0.37,
                    &mut out_emit,
                    &mut counters,
                )
                .unwrap();
            assert!(est.is_finite());
        }
    });
    assert_eq!(allocs_seed, (0, 0), "DD-seed hot loop must allocate 0");
}

#[test]
fn vg1_ps03_and_ps_seed_step_into_zero_allocations() {
    let n = 32usize;
    let lp = tridiag_csc(n);
    let prob = ImexSplitProblem::new(
        "vg1-ps03",
        n,
        true,
        Arc::new(|_t, y, out| {
            for (o, &yi) in out.iter_mut().zip(y) {
                *o = yi * (1.0 - yi);
            }
            Ok(())
        }),
    )
    .unwrap();
    let mut ws = PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::candidate_03_order2()).unwrap();
    let y0 = vec![0.5; n];
    let mut y_out = vec![0.0; n];
    let mut counters = WorkCounters::default();

    // Warmup 1 step (initializes Leja static OnceLock)
    ws.step_into(&prob, 0.0, &y0, 0.01, 1e-8, 1e-6, &mut y_out, &mut counters)
        .unwrap();

    let allocs = measure_allocs(|| {
        for _ in 0..20 {
            let out = ws
                .step_into(&prob, 0.0, &y0, 0.01, 1e-8, 1e-6, &mut y_out, &mut counters)
                .unwrap();
            assert!(!out.phi_rejected);
        }
    });
    assert_eq!(allocs, (0, 0), "PS-03 step_into hot loop must allocate 0");

    // Dense VoC readout hot loop (warmup 1 call for theta*h cache slot, then measure)
    let mut y_dense = vec![0.0; n];
    ws.eval_last_step_dense_into(0.01, 0.37, &y_out, &mut y_dense, &mut counters)
        .unwrap();
    let allocs_dense = measure_allocs(|| {
        for _ in 0..20 {
            ws.eval_last_step_dense_into(0.01, 0.37, &y_out, &mut y_dense, &mut counters)
                .unwrap();
        }
    });
    assert_eq!(
        allocs_dense,
        (0, 0),
        "PS-03 eval_voc_dense_into hot loop must allocate 0"
    );

    // PS-seed (order-1) hot loop zero allocations
    let mut ws_seed = PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::seed_order1()).unwrap();
    ws_seed
        .step_into(&prob, 0.0, &y0, 0.01, 1e-8, 1e-6, &mut y_out, &mut counters)
        .unwrap();
    let allocs_seed = measure_allocs(|| {
        for _ in 0..20 {
            let out = ws_seed
                .step_into(&prob, 0.0, &y0, 0.01, 1e-8, 1e-6, &mut y_out, &mut counters)
                .unwrap();
            assert!(!out.phi_rejected);
        }
    });
    assert_eq!(
        allocs_seed,
        (0, 0),
        "PS-seed step_into hot loop must allocate 0"
    );
}

#[test]
fn vg1_rl04_one_sweep_step_into_zero_allocations() {
    let n = 32usize;
    let lp = tridiag_csc(n);
    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let prob = ImexSplitProblem::new(
        "vg1-rl04",
        n,
        true,
        Arc::new(|_t, y, out| {
            for (o, &yi) in out.iter_mut().zip(y) {
                *o = yi * (1.0 - yi);
            }
            Ok(())
        }),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(|_t, y, v, out| {
        for ((o, &yi), &vi) in out.iter_mut().zip(y).zip(v) {
            *o = (1.0 - 2.0 * yi) * vi;
        }
        Ok(())
    }));
    let mut ws = ResidualLiftW3Workspace::new(n).unwrap();
    let cfg = ResidualLiftW3Config::candidate_04_one_sweep();
    let y0 = vec![0.5; n];
    let mut y_out = vec![0.0; n];
    let mut counters = WorkCounters::default();

    // Warmup 1 step (initializes NumericLu inside SparseDirectImexLinear)
    ws.step_into(
        &prob,
        &mut lin,
        None,
        0.0,
        &y0,
        0.01,
        1e-8,
        1e-6,
        &cfg,
        &mut y_out,
        &mut counters,
    )
    .unwrap();

    let allocs = measure_allocs(|| {
        for _ in 0..20 {
            let err = ws
                .step_into(
                    &prob,
                    &mut lin,
                    None,
                    0.0,
                    &y0,
                    0.01,
                    1e-8,
                    1e-6,
                    &cfg,
                    &mut y_out,
                    &mut counters,
                )
                .unwrap();
            assert!(err.is_finite());
        }
    });
    assert_eq!(allocs, (0, 0), "RL-04 step_into hot loop must allocate 0");
}
