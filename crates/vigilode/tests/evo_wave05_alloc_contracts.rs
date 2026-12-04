//! VG-1 zero hot-loop heap allocation contracts for VIGILODE-EVO-v1.0 wave05.
//! MUST be executed with `-- --test-threads=1` so global CountingAlloc counters are thread-isolated.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rodas5p_core::{CoreResult, sparse_direct::SparseLuPath};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexSplitProblem, OdeProblem, SparseDirectImexLinear, SparseLinearPart,
    stage_clients::{SparseLuStageClient, assembly::SparsityPattern as ClientPattern},
};
use vigilode::evo_wave05::{
    CausalAffineChartConfig, CausalAffineChartWorkspace, DenseDefectQuinticConfig,
    DenseDefectQuinticRunner, GoalConstraintDiscreteStageConfig,
    GoalConstraintDiscreteStageWorkspace,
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

fn tridiag_csc(n: usize, rate: f64) -> (SparseLinearPart, ClientPattern) {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut vals = Vec::with_capacity(3 * n);
    let mut rows = vec![Vec::new(); n];
    col_ptr.push(0);
    for col in 0..n {
        if col > 0 {
            row_idx.push(col - 1);
            vals.push(rate);
            rows[col - 1].push(col);
        }
        row_idx.push(col);
        vals.push(-2.0 * rate);
        rows[col].push(col);
        if col + 1 < n {
            row_idx.push(col + 1);
            vals.push(rate);
            rows[col + 1].push(col);
        }
        col_ptr.push(row_idx.len());
    }
    let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, vals).expect("tridiag csc");
    let pat = ClientPattern::from_rows(n, &rows).expect("tridiag pat");
    (lp, pat)
}

#[test]
fn vg1_causal_affine_chart_cc02_and_seed_zero_alloc() {
    let n = 32_usize;
    let rate = 20.0;
    let (lp, _) = tridiag_csc(n, rate);
    let imex = ImexSplitProblem::new(
        "ALLOC-CC02",
        n,
        false,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for (i, (o, &yi)) in out.iter_mut().zip(y.iter()).enumerate() {
                *o = -0.3 * yi * yi + 0.1 * (t + (i as f64) * 0.1).sin();
            }
            Ok(())
        }),
    )
    .expect("imex");
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.02 * (i as f64)).collect();
    let times = vec![0.0, 0.0371, 0.1, 0.173, 0.2];
    let cfg = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-8,
        initial_step: 0.02,
        ..AdaptiveStepConfig::default()
    };

    for (label, mode_cfg) in [
        ("cc-02", CausalAffineChartConfig::candidate_02_affine()),
        ("cc-seed", CausalAffineChartConfig::seed_identity()),
    ] {
        let mut lin =
            SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).expect("sparse lin");
        let mut ws = CausalAffineChartWorkspace::new(n, mode_cfg).expect("ws");
        let mut out_states = vec![vec![0.0; n]; times.len()];
        let mut final_out = vec![0.0; n];
        // Warmup call initializes sparse LU numeric workspace
        let _ = ws
            .integrate_sampled_into(
                &imex,
                &mut lin,
                (0.0, 0.2),
                &y0,
                &times,
                &cfg,
                &mut out_states,
                &mut final_out,
            )
            .expect("warmup");
        ws.reset_for_reuse();
        let allocs = measure_allocs(|| {
            let (_tf, _c, _st, partial, _drv) = ws
                .integrate_sampled_into(
                    &imex,
                    &mut lin,
                    (0.0, 0.2),
                    &y0,
                    &times,
                    &cfg,
                    &mut out_states,
                    &mut final_out,
                )
                .expect("measured reuse");
            assert!(partial.is_none());
        });
        assert_eq!(
            allocs,
            (0, 0),
            "{label} performed heap allocations in hot loop: {allocs:?}"
        );
    }
}

#[test]
fn vg1_dense_defect_quintic_dd04_and_seed_zero_alloc() {
    let n = 32_usize;
    let rate = 20.0;
    let (_, pat) = tridiag_csc(n, rate);
    let ode = OdeProblem::new(
        "ALLOC-DD04",
        n,
        Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let l = if i == 0 { 0.0 } else { y[i - 1] };
                    let r = if i + 1 == n { 0.0 } else { y[i + 1] };
                    out[i] = rate * (l - 2.0 * y[i] + r) - 0.3 * y[i] * y[i]
                        + 0.1 * (t + (i as f64) * 0.1).sin();
                }
                Ok(())
            },
        ),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let l = if i == 0 { 0.0 } else { v[i - 1] };
                    let r = if i + 1 == n { 0.0 } else { v[i + 1] };
                    out[i] = rate * (l - 2.0 * v[i] + r) - 0.6 * y[i] * v[i];
                }
                Ok(())
            },
        )),
        Some(Arc::new(
            move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for (i, o) in out.iter_mut().enumerate() {
                    *o = 0.1 * (t + (i as f64) * 0.1).cos();
                }
                Ok(())
            },
        )),
        false,
        None,
        None,
    )
    .expect("ode");
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.02 * (i as f64)).collect();
    let times = vec![0.0, 0.0371, 0.1, 0.173, 0.2];
    let cfg = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-8,
        initial_step: 0.02,
        ..AdaptiveStepConfig::default()
    };

    for (label, dd_cfg) in [
        (
            "dd-04",
            DenseDefectQuinticConfig::candidate_04_quintic_midpoint(),
        ),
        ("dd-seed", DenseDefectQuinticConfig::seed_quartic_midpoint()),
    ] {
        let client =
            SparseLuStageClient::with_path(&pat, SparseLuPath::FlopThreshold).expect("sparse cli");
        let mut runner = DenseDefectQuinticRunner::new(n, Box::new(client)).expect("runner");
        let mut out_states = vec![vec![0.0; n]; times.len()];
        let mut final_out = vec![0.0; n];
        let _ = runner
            .integrate_sampled_into(
                &ode,
                (0.0, 0.2),
                &y0,
                &times,
                &cfg,
                dd_cfg,
                &mut out_states,
                &mut final_out,
            )
            .expect("warmup");
        runner.reset_for_reuse();
        let allocs = measure_allocs(|| {
            let (_tf, _c, _acc, _rej, _att, _st, partial, _drv) = runner
                .integrate_sampled_into(
                    &ode,
                    (0.0, 0.2),
                    &y0,
                    &times,
                    &cfg,
                    dd_cfg,
                    &mut out_states,
                    &mut final_out,
                )
                .expect("measured reuse");
            assert!(partial.is_none());
        });
        assert_eq!(
            allocs,
            (0, 0),
            "{label} performed heap allocations in hot loop: {allocs:?}"
        );
    }
}

#[test]
fn vg1_goal_constraint_gc06_and_seed_zero_alloc() {
    let n = 32_usize;
    let rate = 20.0;
    let ode = OdeProblem::new(
        "ALLOC-GC06",
        n,
        Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let l = if i == 0 { 0.0 } else { y[i - 1] };
                    let r = if i + 1 == n { 0.0 } else { y[i + 1] };
                    out[i] = rate * (l - 2.0 * y[i] + r) - 0.3 * y[i] * y[i]
                        + 0.1 * (t + (i as f64) * 0.1).sin();
                }
                Ok(())
            },
        ),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let l = if i == 0 { 0.0 } else { v[i - 1] };
                    let r = if i + 1 == n { 0.0 } else { v[i + 1] };
                    out[i] = rate * (l - 2.0 * v[i] + r) - 0.6 * y[i] * v[i];
                }
                Ok(())
            },
        )),
        Some(Arc::new(
            move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for (i, o) in out.iter_mut().enumerate() {
                    *o = 0.1 * (t + (i as f64) * 0.1).cos();
                }
                Ok(())
            },
        )),
        false,
        None,
        None,
    )
    .expect("ode");
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.02 * (i as f64)).collect();
    let times = vec![0.0, 0.0371, 0.1, 0.173, 0.2];
    let cfg = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-8,
        initial_step: 0.02,
        ..AdaptiveStepConfig::default()
    };

    for (label, gc_cfg) in [
        (
            "gc-06",
            GoalConstraintDiscreteStageConfig::candidate_06_discrete_stage(),
        ),
        ("gc-seed", GoalConstraintDiscreteStageConfig::seed_uniform()),
    ] {
        let mut ws = GoalConstraintDiscreteStageWorkspace::new(n, gc_cfg).expect("gc ws");
        let mut out_states = vec![vec![0.0; n]; times.len()];
        let mut final_out = vec![0.0; n];
        // Even the VERY FIRST call must allocate (0, 0)!
        let allocs_first = measure_allocs(|| {
            let (_tf, _c, _st, partial, _drv) = ws
                .integrate_sampled_into(
                    &ode,
                    (0.0, 0.2),
                    &y0,
                    &times,
                    &cfg,
                    &mut out_states,
                    &mut final_out,
                )
                .expect("first call");
            assert!(partial.is_none());
        });
        assert_eq!(
            allocs_first,
            (0, 0),
            "{label} allocated on first call: {allocs_first:?}"
        );
        ws.reset_for_reuse();
        let allocs_reuse = measure_allocs(|| {
            let (_tf, _c, _st, partial, _drv) = ws
                .integrate_sampled_into(
                    &ode,
                    (0.0, 0.2),
                    &y0,
                    &times,
                    &cfg,
                    &mut out_states,
                    &mut final_out,
                )
                .expect("reuse call");
            assert!(partial.is_none());
        });
        assert_eq!(
            allocs_reuse,
            (0, 0),
            "{label} allocated on reuse call: {allocs_reuse:?}"
        );
    }
}

#[test]
fn vg1_c9_b2_gmres_and_nonfinite_rejection_zero_alloc() {
    // 1. Force real GMRES linear_solve_failures >= 1 in GC-06 and GC-seed (stiff 48-dim PDE
    //    with deliberately small gmres_max_columns=6 and large initial_step=0.25) and verify
    //    exact (0, 0) heap allocations during retries.
    let n = 48_usize;
    let rate = 400.0;
    let ode = OdeProblem::new(
        "ALLOC-C9-B2-GMRES-REJECT",
        n,
        Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let l = if i == 0 { 0.0 } else { y[i - 1] };
                    let r = if i + 1 == n { 0.0 } else { y[i + 1] };
                    out[i] =
                        rate * (l - 2.0 * y[i] + r) - 0.5 * y[i] * y[i] + 0.2 * (2.0 * t).cos();
                }
                Ok(())
            },
        ),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let l = if i == 0 { 0.0 } else { v[i - 1] };
                    let r = if i + 1 == n { 0.0 } else { v[i + 1] };
                    out[i] = rate * (l - 2.0 * v[i] + r) - y[i] * v[i];
                }
                Ok(())
            },
        )),
        Some(Arc::new(
            move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out.fill(-0.4 * (2.0 * t).sin());
                Ok(())
            },
        )),
        false,
        None,
        None,
    )
    .expect("ode");
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.02 * (i as f64)).collect();
    let times = vec![0.0, 0.05, 0.1];
    let cfg = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-8,
        initial_step: 0.1,
        max_attempts: 512,
        ..AdaptiveStepConfig::default()
    };

    for (label, mut gc_cfg) in [
        (
            "gc-06",
            GoalConstraintDiscreteStageConfig::candidate_06_discrete_stage(),
        ),
        ("gc-seed", GoalConstraintDiscreteStageConfig::seed_uniform()),
    ] {
        gc_cfg.gmres_restart = 6;
        gc_cfg.gmres_max_columns = 6;
        let mut ws = GoalConstraintDiscreteStageWorkspace::new(n, gc_cfg).expect("gc ws");
        let mut out_states = vec![vec![0.0; n]; times.len()];
        let mut final_out = vec![0.0; n];
        let mut lin_fails = 0_u64;
        let allocs = measure_allocs(|| {
            let (_tf, counters, _st, partial, _drv) = ws
                .integrate_sampled_into(
                    &ode,
                    (0.0, 0.1),
                    &y0,
                    &times,
                    &cfg,
                    &mut out_states,
                    &mut final_out,
                )
                .expect("gmres reject run");
            assert!(partial.is_none());
            lin_fails = counters.linear_solve_failures;
        });
        assert!(
            lin_fails >= 1,
            "{label} test must trigger at least 1 GMRES rejection, got {lin_fails}"
        );
        assert_eq!(
            allocs,
            (0, 0),
            "C9 B-2 violation: {label} allocated during GMRES rejection ({lin_fails} fails): {allocs:?}"
        );
    }

    // 2. Force retryable NonFinite rejection inside CC-02 (returning finite 1e308 from RHS once
    //    so frozen `eval_nonlinear_into` passes with 0 allocs and `evo_wave05.rs` detects non-finite
    //    overflow internally via zero-alloc `StepAttemptError::Retryable(NonFinite)`) and assert (0, 0).
    let (lp, _) = tridiag_csc(8, 20.0);
    let call_count = Arc::new(AtomicUsize::new(0));
    let cc_cl = call_count.clone();
    let imex_nan = ImexSplitProblem::new(
        "ALLOC-C9-B2-NONFINITE",
        8,
        true,
        Arc::new(
            move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                let k = cc_cl.fetch_add(1, Ordering::Relaxed);
                if k == 20 {
                    out.fill(1.0e308);
                    return Ok(());
                }
                for (o, &yi) in out.iter_mut().zip(y.iter()) {
                    *o = -0.2 * yi * yi;
                }
                Ok(())
            },
        ),
    )
    .expect("imex nan");
    let y0_8 = vec![0.5; 8];
    let t_8 = vec![0.0, 2.0, 4.0];
    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).expect("lin");
    let mut ws = CausalAffineChartWorkspace::new(8, CausalAffineChartConfig::candidate_02_affine())
        .expect("cc ws");
    let mut out_8 = vec![vec![0.0; 8]; t_8.len()];
    let mut fin_8 = vec![0.0; 8];
    // Warmup primes sparse LU workspace (calls 0..19; k==20 fires only in measured run below)
    let _ = ws
        .integrate_sampled_into(
            &imex_nan,
            &mut lin,
            (0.0, 4.0),
            &y0_8,
            &t_8,
            &AdaptiveStepConfig {
                rtol: 1.0e-5,
                atol: 1.0e-8,
                initial_step: 2.0,
                ..AdaptiveStepConfig::default()
            },
            &mut out_8,
            &mut fin_8,
        )
        .expect("warmup");
    ws.reset_for_reuse();
    // On the measured run, k == 20 fires on stage 1 with h = 2.0 so h * 1e308 overflows to +Inf
    // directly inside evo_wave05.rs (`!hfz.is_finite()`), exercising our zero-alloc StepAttemptError path.
    call_count.store(19, Ordering::SeqCst);
    let mut nf_fails = 0_u64;
    let allocs_nf = measure_allocs(|| {
        let (_tf, counters, _st, partial, _drv) = ws
            .integrate_sampled_into(
                &imex_nan,
                &mut lin,
                (0.0, 4.0),
                &y0_8,
                &t_8,
                &AdaptiveStepConfig {
                    rtol: 1.0e-5,
                    atol: 1.0e-8,
                    initial_step: 2.0,
                    ..AdaptiveStepConfig::default()
                },
                &mut out_8,
                &mut fin_8,
            )
            .expect("nonfinite reject run");
        assert!(partial.is_none());
        nf_fails = counters.nonfinite_step_failures;
    });
    assert!(
        nf_fails >= 1,
        "CC-02 test must trigger at least 1 NonFinite rejection, got {nf_fails}"
    );
    assert_eq!(
        allocs_nf,
        (0, 0),
        "C9 B-2 violation: CC-02 allocated during NonFinite rejection: {allocs_nf:?}"
    );
}
