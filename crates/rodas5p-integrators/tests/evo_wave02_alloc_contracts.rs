//! VG-1 Zero-Allocation Contracts for ALL THREE wave02 native consumers:
//! - SS-07 (`ShiftedStructureBandLinear::prepare_shifted` + `solve_shifted_into`)
//! - KT-05 (`KrylovTransportW2Linear` k=4) and unconfounded `KT-pooled-0` (k=0 pooled)
//! - PS-12 (`PhiSourceWorkspace::step_into` and `PS-seed`)
//!
//! Run with `-- --test-threads=1` because the counting global allocator is process-wide.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rodas5p_core::WorkCounters;
use rodas5p_integrators::{
    ImexSplitProblem, ImexStiffLinear, LinearJvpFn, SparseLinearPart,
    evo_wave02::{
        KrylovTransportW2Config, KrylovTransportW2Linear, PhiSourceConfig, PhiSourceWorkspace,
        ShiftedStructureBandLinear,
    },
};

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn measure_allocs<F: FnOnce()>(f: F) -> (usize, usize) {
    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    f();
    TRACKING.store(false, Ordering::SeqCst);
    (
        ALLOC_CALLS.load(Ordering::SeqCst),
        REALLOC_CALLS.load(Ordering::SeqCst),
    )
}

fn tridiag_csc(n: usize) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    col_ptr.push(0);
    for j in 0..n {
        if j > 0 {
            row_idx.push(j - 1);
            values.push(5.0);
        }
        row_idx.push(j);
        values.push(-11.0);
        if j + 1 < n {
            row_idx.push(j + 1);
            values.push(5.0);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

#[test]
fn vg1_ss07_prepare_and_solve_zero_allocations() {
    let n = 64;
    let lp = tridiag_csc(n);
    let mut ss07 = ShiftedStructureBandLinear::from_sparse_tridiagonal(&lp).unwrap();
    let rhs: Vec<f64> = (0..n).map(|i| (i as f64 * 0.1).sin() + 1.0).collect();
    let mut u = vec![0.0; n];
    let mut c = WorkCounters::default();
    // Warm one call then measure strict hot loop across shift changes and repeated solves.
    ss07.prepare_shifted(0.0, 0.01, &mut c).unwrap();
    ss07.solve_shifted_into(&rhs, &mut u, 1e-10, &mut c)
        .unwrap();

    let (allocs, reallocs) = measure_allocs(|| {
        for k in 0..10 {
            let shift = 0.01 + 0.002 * (k % 3) as f64;
            ss07.prepare_shifted(0.01 * k as f64, shift, &mut c)
                .unwrap();
            for _ in 0..5 {
                ss07.solve_shifted_into(&rhs, &mut u, 1e-10, &mut c)
                    .unwrap();
            }
        }
    });
    assert_eq!((allocs, reallocs), (0, 0), "SS-07 hot loop must allocate 0");
}

#[test]
fn vg1_kt05_and_kt_pooled0_hot_loop_zero_allocations() {
    let n = 32;
    let lp = Arc::new(tridiag_csc(n));
    let apply_l: LinearJvpFn = {
        let lp = Arc::clone(&lp);
        Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| lp.matvec(x, out))
    };
    let rhs: Vec<f64> = (0..n).map(|i| (i as f64 * 0.15).cos() + 0.5).collect();
    let mut u = vec![0.0; n];

    for (label, cfg) in [
        ("KT-pooled-0", KrylovTransportW2Config::pooled_no_recycle()),
        ("KT-05", KrylovTransportW2Config::candidate_05_transport()),
    ] {
        let mut lin = KrylovTransportW2Linear::new(n, true, Arc::clone(&apply_l), cfg).unwrap();
        let mut c = WorkCounters::default();
        // Warmup once so GmresWorkspace reaches steady capacity.
        lin.prepare_shifted(0.0, 0.01, &mut c).unwrap();
        lin.solve_shifted_into(&rhs, &mut u, 1e-10, &mut c).unwrap();
        lin.prepare_shifted(0.01, 0.012, &mut c).unwrap();
        lin.solve_shifted_into(&rhs, &mut u, 1e-10, &mut c).unwrap();

        let (allocs, reallocs) = measure_allocs(|| {
            for k in 0..6 {
                let shift = 0.01 + 0.001 * k as f64;
                lin.prepare_shifted(0.02 + 0.01 * k as f64, shift, &mut c)
                    .unwrap();
                for _ in 0..4 {
                    lin.solve_shifted_into(&rhs, &mut u, 1e-10, &mut c).unwrap();
                }
            }
        });
        assert_eq!(
            (allocs, reallocs),
            (0, 0),
            "{label} steady hot loop must allocate 0"
        );
    }
}

#[test]
fn vg1_ps12_and_ps_seed_step_into_zero_allocations() {
    let n = 48;
    let lp = tridiag_csc(n);
    let problem = ImexSplitProblem::new(
        "ps12-alloc",
        n,
        false,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..y.len() {
                out[i] = -0.3 * y[i] * y[i] + 0.1 * (t + i as f64 * 0.1).sin();
            }
            Ok(())
        }),
    )
    .unwrap();
    let y0: Vec<f64> = (0..n).map(|i| 0.4 + 0.1 * (i as f64 * 0.2).cos()).collect();
    let mut y_out = vec![0.0; n];

    for (label, cfg) in [
        ("PS-seed", PhiSourceConfig::seed_order1()),
        ("PS-12", PhiSourceConfig::candidate_12_order3()),
    ] {
        let mut ws = PhiSourceWorkspace::new(&lp, cfg).unwrap();
        let mut c = WorkCounters::default();
        // Warmup 1 step (populates OnceLock tables already primed in ::new, exercises caches).
        let _ = ws
            .step_into(&problem, 0.0, &y0, 0.02, 1e-9, 1e-6, &mut y_out, &mut c)
            .unwrap();

        let mut y_cur = y_out.clone();
        let mut y_next = vec![0.0; n];
        let (allocs, reallocs) = measure_allocs(|| {
            for k in 0..8 {
                let h = 0.015 + 0.002 * (k % 3) as f64;
                let out = ws
                    .step_into(
                        &problem,
                        0.02 + 0.015 * k as f64,
                        &y_cur,
                        h,
                        1e-9,
                        1e-6,
                        &mut y_next,
                        &mut c,
                    )
                    .unwrap();
                assert!(!out.phi_rejected);
                y_cur.copy_from_slice(&y_next);
            }
        });
        assert_eq!(
            (allocs, reallocs),
            (0, 0),
            "{label} step_into hot loop must allocate 0 (even across varying h)"
        );
    }
}
