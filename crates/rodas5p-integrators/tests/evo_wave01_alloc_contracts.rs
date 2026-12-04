//! VG-1 zero-allocation hot-loop contract test for wave01 `ResidualLiftWorkspace::step_into`.
//! Must be executed single-threaded (`-- --test-threads=1`).
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use rodas5p_core::WorkCounters;
use rodas5p_integrators::{
    CustomCallbackImexLinear, ImexSplitProblem, ImexStiffLinear,
    evo_wave01::{
        KrylovTransportConfig, KrylovTransportImexLinear, ResidualLiftConfig, ResidualLiftWorkspace,
    },
};

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicU64 = AtomicU64::new(0);
static REALLOC_CALLS: AtomicU64 = AtomicU64::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[test]
fn residual_lift_step_into_has_zero_hot_loop_heap_allocations() {
    let n = 8;
    let diag: [f64; 8] = [-10.0, -25.0, -50.0, -100.0, -200.0, -400.0, -800.0, -1600.0];
    let inv_ptr = Arc::new(std::sync::Mutex::new([1.0_f64; 8]));
    let inv_prep = inv_ptr.clone();
    let inv_solve = inv_ptr.clone();
    let mut linear = CustomCallbackImexLinear::new(
        n,
        true,
        Box::new(move |_, y, out, c| {
            c.linear_matvecs += 1;
            for i in 0..8 {
                out[i] = diag[i] * y[i];
            }
            Ok(())
        }),
        Box::new(move |_, shift, _| {
            let mut g = inv_prep.lock().expect("lock");
            for i in 0..8 {
                g[i] = 1.0 / (1.0 - shift * diag[i]);
            }
            Ok(())
        }),
        Box::new(move |rhs, u, _, c| {
            c.linear_solves += 1;
            let g = inv_solve.lock().expect("lock");
            for i in 0..8 {
                u[i] = g[i] * rhs[i];
            }
            Ok(())
        }),
    )
    .expect("linear");

    let prob = ImexSplitProblem::new(
        "vg1-alloc",
        n,
        true,
        Arc::new(|_, y, out| {
            for i in 0..y.len() {
                out[i] = -0.3 * y[i] + 0.05 * y[i] * y[i];
            }
            Ok(())
        }),
    )
    .expect("prob")
    .with_nonlinear_jvp(Arc::new(|_, y, v, out| {
        for i in 0..y.len() {
            out[i] = (-0.3 + 0.1 * y[i]) * v[i];
        }
        Ok(())
    }));

    let mut ws = ResidualLiftWorkspace::new(n).expect("ws");
    let mut y = [0.5_f64; 8];
    let mut y_out = [0.0_f64; 8];
    let mut counters = WorkCounters::default();
    let cfg = ResidualLiftConfig::candidate_02();

    // Warmup one step to initialize RODAS5P static OnceLock tableau
    ws.step_into(
        &prob,
        &mut linear,
        None,
        0.0,
        &y,
        0.01,
        1e-10,
        1e-8,
        &cfg,
        &mut y_out,
        &mut counters,
    )
    .expect("warmup");
    y = y_out;

    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    for step in 0..10 {
        ws.step_into(
            &prob,
            &mut linear,
            None,
            0.01 * (step + 1) as f64,
            &y,
            0.01,
            1e-10,
            1e-8,
            &cfg,
            &mut y_out,
            &mut counters,
        )
        .expect("hot step");
        y = y_out;
    }
    TRACKING.store(false, Ordering::SeqCst);

    let allocs = ALLOC_CALLS.load(Ordering::SeqCst);
    let reallocs = REALLOC_CALLS.load(Ordering::SeqCst);
    assert_eq!(
        allocs, 0,
        "VG-1 violation: ResidualLiftWorkspace::step_into allocated {allocs} times in hot loop"
    );
    assert_eq!(
        reallocs, 0,
        "VG-1 violation: ResidualLiftWorkspace::step_into reallocated {reallocs} times in hot loop"
    );
    assert!(y.iter().all(|v| v.is_finite()));
}

#[test]
fn krylov_transport_candidate_03_solve_is_zero_allocation_after_warmup() {
    let n = 64;
    let rate = 0.03 * (n * n) as f64;
    let apply_l = Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
        for i in 0..n {
            out[i] = rate * (x[(i + n - 1) % n] - 2.0 * x[i] + x[(i + 1) % n]);
        }
        Ok(())
    });

    let mut kt = KrylovTransportImexLinear::new(
        n,
        true,
        apply_l,
        KrylovTransportConfig::candidate_03_transport(),
    )
    .expect("kt-03");

    let rhs_a: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.21).sin() + 0.5).collect();
    let rhs_b: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.37).cos() - 0.2).collect();
    let mut u = vec![0.0_f64; n];
    let mut counters = WorkCounters::default();

    // Warmup one shift and two stages so GmresWorkspace Arnoldi/Common buffers reach steady capacity.
    kt.prepare_shifted(0.0, 0.005, &mut counters)
        .expect("prep0");
    kt.solve_shifted_into(&rhs_a, &mut u, 1e-8, &mut counters)
        .expect("warm0");
    kt.solve_shifted_into(&rhs_b, &mut u, 1e-8, &mut counters)
        .expect("warm1");

    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    for step in 0..6 {
        let shift = 0.005 + 0.0007 * (step as f64);
        kt.prepare_shifted(0.01 * step as f64, shift, &mut counters)
            .expect("hot prep");
        kt.solve_shifted_into(&rhs_a, &mut u, 1e-8, &mut counters)
            .expect("hot solve a");
        kt.solve_shifted_into(&rhs_b, &mut u, 1e-8, &mut counters)
            .expect("hot solve b");
    }
    TRACKING.store(false, Ordering::SeqCst);

    let allocs = ALLOC_CALLS.load(Ordering::SeqCst);
    let reallocs = REALLOC_CALLS.load(Ordering::SeqCst);
    assert_eq!(
        allocs, 0,
        "VG-1 violation: KT-03 prepare_shifted + solve_shifted_into allocated {allocs} times in hot loop"
    );
    assert_eq!(
        reallocs, 0,
        "VG-1 violation: KT-03 prepare_shifted + solve_shifted_into reallocated {reallocs} times in hot loop"
    );
    assert!(u.iter().all(|v| v.is_finite()));
}
