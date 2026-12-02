//! Contract tests for Dual-Track G3 ("Actual mathematical-module consumers and composite fast path").

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, DenseOperator, InitialGuess, LinearSolverConfig,
    WorkCounters, safe_l2,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, G3CompositeConfig, G3CurrentWConfig, MfStageSolvePolicy, OdeProblem,
    OutputSchedule, PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions,
    StagePreconditioner, integrate_g3_composite_fastlane_observed,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use rodas5p_krylov::{GmresConfig, ResidualAccounting, StagedGmresWorkspace};

struct ThreadCountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
}

static THREAD_ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for ThreadCountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: ThreadCountingAlloc = ThreadCountingAlloc;

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, usize) {
    COUNT_THIS_THREAD.with(|c| c.set(false));
    let before = THREAD_ALLOCS.load(Ordering::SeqCst);
    COUNT_THIS_THREAD.with(|c| c.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|c| c.set(false));
    let after = THREAD_ALLOCS.load(Ordering::SeqCst);
    (out, after.saturating_sub(before))
}

struct DiagonalPc {
    d: Vec<f64>,
    shift: f64,
}

impl DiagonalPc {
    fn boxed(d: Vec<f64>) -> Box<dyn StagePreconditioner> {
        Box::new(Self { d, shift: f64::NAN })
    }
}

impl StagePreconditioner for DiagonalPc {
    fn dimension(&self) -> usize {
        self.d.len()
    }
    fn id(&self) -> &'static str {
        "g3-test-diagonal"
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite()
            || self
                .d
                .iter()
                .any(|d| !(shift - d).is_finite() || shift == *d)
        {
            return Err(CoreError::LinearSolve("invalid shift in DiagonalPc".into()));
        }
        self.shift = shift;
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        for (v, d) in x.iter_mut().zip(&self.d) {
            *v /= self.shift - d;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(Self {
            d: self.d.clone(),
            shift: f64::NAN,
        })
    }
}

fn linear() -> LinearSolverConfig {
    let mut cfg = RoutingOptions::default().matrix_free;
    cfg.x0_strategy = InitialGuess::Zero;
    cfg
}

fn decay_problem(lambda: &[f64]) -> OdeProblem {
    let a = lambda.to_vec();
    let b = lambda.to_vec();
    OdeProblem::new(
        "g3-decay",
        lambda.len(),
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for ((o, l), v) in out.iter_mut().zip(&a).zip(y) {
                *o = l * v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for ((o, l), x) in out.iter_mut().zip(&b).zip(v) {
                    *o = l * x;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("decay problem")
}

fn nonnormal_chain_problem(n: usize, rate: f64, coupling: f64) -> OdeProblem {
    OdeProblem::new(
        "g3-nonnormal-chain",
        n,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = -rate * y[i];
                if i + 1 < n {
                    out[i] += coupling * y[i + 1];
                }
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for i in 0..n {
                    out[i] = -rate * v[i];
                    if i + 1 < n {
                        out[i] += coupling * v[i + 1];
                    }
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("nonnormal problem")
}

fn coupled_nonlin_2d() -> OdeProblem {
    OdeProblem::new(
        "g3-coupled-2d",
        2,
        Arc::new(|_t: f64, y: &[f64], out: &mut [f64]| {
            out[0] = -40.0 * y[0] + 5.0 * y[1] - 0.5 * y[0] * y[0];
            out[1] = -2.0 * y[0] - 8.0 * y[1] + 0.3 * y[0] * y[1];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                out[0] = (-40.0 - y[0]) * v[0] + 5.0 * v[1];
                out[1] = (-2.0 + 0.3 * y[1]) * v[0] + (-8.0 + 0.3 * y[0]) * v[1];
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("coupled problem")
}

#[test]
fn g3_baseline_bit_identity_when_disabled() {
    let prob = coupled_nonlin_2d();
    let y0 = [1.0, -0.5];
    let adaptive = AdaptiveStepConfig {
        atol: 1e-9,
        rtol: 1e-6,
        initial_step: 1e-3,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, 0.25, 0.5]).unwrap();
    let lin = linear();

    for policy in [
        MfStageSolvePolicy::Shipped,
        MfStageSolvePolicy::ColumnTestedDoubling,
    ] {
        let baseline = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
            &prob,
            (0.0, 0.5),
            &y0,
            &lin,
            &adaptive,
            &schedule,
            policy,
            false,
        )
        .unwrap();

        let mut ws = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(policy).unwrap();
        ws.set_g3_current_w(None).unwrap();
        ws.set_g3_secant_pc(false);
        let check = ws
            .integrate_observed(&prob, (0.0, 0.5), &y0, &adaptive, &schedule)
            .unwrap();

        assert_eq!(baseline.observed.counters, check.observed.counters);
        assert_eq!(baseline.observed.t.len(), check.observed.t.len());
        for (row_a, row_b) in baseline.observed.y.iter().zip(&check.observed.y) {
            for (va, vb) in row_a.iter().zip(row_b) {
                assert_eq!(va.to_bits(), vb.to_bits(), "bit-identity mismatch");
            }
        }
    }
}

#[test]
fn g3_preverified_gmres_matches_column_tested_and_saves_jvp() {
    let n = 8;
    let mut a = DenseMatrix::identity(n);
    for i in 0..n {
        a[(i, i)] = 3.0 + 0.5 * i as f64;
        if i + 1 < n {
            a[(i, i + 1)] = -0.4;
        }
    }
    let op = DenseOperator::new(a.clone()).unwrap();
    let rhs: Vec<f64> = (0..n).map(|i| (i as f64 + 1.0) * 0.25).collect();
    let cfg = GmresConfig {
        restart: 4,
        max_arnoldi: 40,
        rtol: 1e-10,
        atol: 1e-13,
    };

    let mut ws1 = StagedGmresWorkspace::default();
    let mut out1 = vec![0.0; n];
    let mut c1 = WorkCounters::default();
    let rep1 = ws1
        .solve_column_tested_into(
            &op,
            &rhs,
            None,
            &cfg,
            2,
            ResidualAccounting::ReuseConfirmed,
            &mut out1,
            &mut c1,
            None,
        )
        .unwrap();

    let mut ws2 = StagedGmresWorkspace::default();
    let mut out2 = vec![0.0; n];
    let mut c2 = WorkCounters::default();
    let rep2 = ws2
        .solve_column_tested_preverified_into(
            &op,
            &rhs,
            None,
            None,
            &cfg,
            2,
            ResidualAccounting::ReuseConfirmed,
            &mut out2,
            &mut c2,
            None,
        )
        .unwrap();

    assert_eq!(c1, c2);
    assert_eq!(rep1.columns, rep2.columns);
    for (v1, v2) in out1.iter().zip(&out2) {
        assert_eq!(v1.to_bits(), v2.to_bits());
    }
    for (ax1, ax2) in ws1
        .last_operator_output()
        .iter()
        .zip(ws2.last_operator_output())
    {
        assert_eq!(ax1.to_bits(), ax2.to_bits());
    }

    // Preverified initial iterate saves the Cycle 0 true_residual_into matvec.
    let x0: Vec<f64> = out1.iter().map(|v| 0.8 * v).collect();
    let ax0 = a.matvec(&x0).unwrap();
    let r0: Vec<f64> = rhs.iter().zip(&ax0).map(|(b, ax)| b - ax).collect();
    let r0_norm = safe_l2(&r0);
    let mut c_plain = WorkCounters::default();
    let mut out_plain = vec![0.0; n];
    ws1.solve_column_tested_into(
        &op,
        &rhs,
        Some(&x0),
        &cfg,
        2,
        ResidualAccounting::ReuseConfirmed,
        &mut out_plain,
        &mut c_plain,
        None,
    )
    .unwrap();

    let mut c_pre = WorkCounters::default();
    let mut out_pre = vec![0.0; n];
    ws2.solve_column_tested_preverified_into(
        &op,
        &rhs,
        Some(&x0),
        Some((&x0, &ax0, &r0, r0_norm)),
        &cfg,
        2,
        ResidualAccounting::ReuseConfirmed,
        &mut out_pre,
        &mut c_pre,
        None,
    )
    .unwrap();

    assert_eq!(c_pre.linear_matvecs + 1, c_plain.linear_matvecs);
    for (v1, v2) in out_plain.iter().zip(&out_pre) {
        assert_eq!(v1.to_bits(), v2.to_bits());
    }
}

#[test]
fn g3_authoritative_residual_and_poly_defect_invariant() {
    // 1. Unpreconditioned: verify every stage satisfies ||b - W_h u|| <= threshold
    // and CurrentW achieves warm starts / exact exits on a rank-deficient/repetitive system.
    let lambda = [-1.0, -1.0, -50.0, -50.0, -200.0, -200.0];
    let prob = decay_problem(&lambda);
    let y0 = [1.0, 1.0, 0.5, 0.5, 0.2, 0.2];
    let lin = linear();
    let g3_cfg = G3CurrentWConfig {
        projection_dim: 8,
        min_projection_cosine: 0.25,
        poly_degree: 2,
        contraction_gate: 0.5,
    };

    let mut ws = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_g3_current_w(Some(g3_cfg)).unwrap();
    ws.set_stage_solve_records(true);

    let mut ctr = WorkCounters::default();
    ws.attempt(&prob, 0.0, &y0, 0.02, true, None, 1e-9, 1e-6, &mut ctr)
        .unwrap();
    assert_eq!(ctr.jacobian_builds, 0);
    assert_eq!(ctr.nonlinear_iterations, 0);
    let stats = ws.g3_current_w_statistics();
    assert!(stats.projection_checks > 0);
    assert!(stats.basis_inserts > 0);
    for rec in ws.stage_solve_records().unwrap() {
        assert!(
            rec.residual_norm <= rec.threshold,
            "stage {} residual {:e} > threshold {:e}",
            rec.stage,
            rec.residual_norm,
            rec.threshold
        );
    }

    // 2. Preconditioned with an approximate diagonal PC (off by 10% so u_0 misses
    // threshold, contracts by ~0.1 <= 0.5, and poly_degree=2 triggers Neumann step u_1!).
    let approx_diag: Vec<f64> = lambda.iter().map(|&l| 0.9 * l).collect();
    let mut ws_pc = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws_pc.set_gmres_into(true);
    ws_pc
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_pc.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_pc
        .set_stage_preconditioner(Some(DiagonalPc::boxed(approx_diag)))
        .unwrap();
    ws_pc
        .set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit: true,
            restart_cap: Some(40),
        }))
        .unwrap();
    ws_pc.set_g3_current_w(Some(g3_cfg)).unwrap();
    ws_pc.set_stage_solve_records(true);

    let mut ctr_pc = WorkCounters::default();
    ws_pc
        .attempt(&prob, 0.0, &y0, 0.1, true, None, 1e-9, 1e-6, &mut ctr_pc)
        .unwrap();
    assert_eq!(ctr_pc.jacobian_builds, 0);
    assert_eq!(ctr_pc.nonlinear_iterations, 0);
    let stats_pc = ws_pc.g3_current_w_statistics();
    assert!(
        stats_pc.poly_steps > 0,
        "expected poly_degree=2 Neumann steps on contracting approximate PC, got {stats_pc:?}"
    );
    for rec in ws_pc.stage_solve_records().unwrap() {
        assert!(
            rec.residual_norm <= rec.threshold,
            "preconditioned stage {} residual {:e} > threshold {:e}",
            rec.stage,
            rec.residual_norm,
            rec.threshold
        );
    }
}

#[test]
fn g3_zero_stale_span_leakage_across_epoch_state_and_step_changes() {
    // Adversarial sudden Jacobian shift via model_epoch at t >= 0.1.
    let epoch = Arc::new(AtomicU64::new(1));
    let epoch_fn = Arc::clone(&epoch);
    let epoch_rhs = Arc::clone(&epoch);
    let epoch_jvp = Arc::clone(&epoch);
    let prob = OdeProblem::new(
        "g3-epoch-shift",
        4,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            let e = epoch_rhs.load(Ordering::Relaxed);
            let rates = if e == 1 {
                [-2.0, -10.0, -30.0, -80.0]
            } else {
                [-300.0, -5.0, -150.0, -1.0]
            };
            for i in 0..4 {
                out[i] = rates[i] * y[i] + if i + 1 < 4 { 4.0 * y[i + 1] } else { 0.0 };
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                let e = epoch_jvp.load(Ordering::Relaxed);
                let rates = if e == 1 {
                    [-2.0, -10.0, -30.0, -80.0]
                } else {
                    [-300.0, -5.0, -150.0, -1.0]
                };
                for i in 0..4 {
                    out[i] = rates[i] * v[i] + if i + 1 < 4 { 4.0 * v[i + 1] } else { 0.0 };
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_model_epoch(Arc::new(move || epoch_fn.load(Ordering::Relaxed)));

    let lin = linear();
    let mut ws = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_g3_current_w(Some(G3CurrentWConfig::default()))
        .unwrap();
    ws.set_stage_solve_records(true);

    let y = [1.0, -0.5, 0.25, 0.8];
    let mut ctr = WorkCounters::default();
    ws.attempt(&prob, 0.0, &y, 0.02, false, None, 1e-9, 1e-6, &mut ctr)
        .unwrap();
    let y_after_1 = ws.y_new().to_vec();

    // Flip epoch and change step size h without fresh=true (epoch guard must reset operator & CurrentW!).
    epoch.store(2, Ordering::Relaxed);
    ws.attempt(&prob, 0.0, &y, 0.005, false, None, 1e-9, 1e-6, &mut ctr)
        .unwrap();
    let y_after_2 = ws.y_new().to_vec();

    // Reference fresh G3 solve at epoch 2, h=0.005 (must match bit-for-bit!).
    let mut ws_ref = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws_ref.set_gmres_into(true);
    ws_ref
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_ref.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_ref
        .set_g3_current_w(Some(G3CurrentWConfig::default()))
        .unwrap();
    let mut ctr_ref = WorkCounters::default();
    ws_ref
        .attempt(&prob, 0.0, &y, 0.005, true, None, 1e-9, 1e-6, &mut ctr_ref)
        .unwrap();

    assert_ne!(y_after_1, y_after_2);
    for (a, b) in y_after_2.iter().zip(ws_ref.y_new()) {
        assert_eq!(a.to_bits(), b.to_bits(), "stale leakage: {a} vs {b}");
    }
    for rec in ws.stage_solve_records().unwrap() {
        assert!(rec.residual_norm <= rec.threshold);
    }
}

#[test]
fn g3_nonnormal_and_zero_rhs_safety() {
    // 1. Nonnormal upper-triangular chain.
    let prob_nn = nonnormal_chain_problem(16, 80.0, 60.0);
    let y0_nn: Vec<f64> = (0..16).map(|i| ((i + 1) as f64 * 0.3).sin()).collect();
    let adaptive = AdaptiveStepConfig {
        atol: 1e-9,
        rtol: 1e-6,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, 0.2]).unwrap();
    let lin = linear();

    let mut ws = Rodas5pMfFastWorkspace::new(&prob_nn, &lin).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_g3_current_w(Some(G3CurrentWConfig::default()))
        .unwrap();
    let res = ws
        .integrate_observed(&prob_nn, (0.0, 0.2), &y0_nn, &adaptive, &schedule)
        .unwrap();
    assert!(res.observed.success);
    assert_eq!(res.observed.counters.jacobian_builds, 0);
    assert_eq!(res.observed.counters.nonlinear_iterations, 0);
    assert!(
        res.observed
            .y
            .iter()
            .all(|row| row.iter().all(|v| v.is_finite()))
    );

    // 2. Exact-zero RHS (y0 = 0 for linear homogeneous problem): zero NaNs, zero JVPs on stage solves.
    let y0_zero = vec![0.0; 16];
    let mut ctr_zero = WorkCounters::default();
    ws.attempt(
        &prob_nn,
        0.0,
        &y0_zero,
        0.01,
        true,
        None,
        1e-9,
        1e-6,
        &mut ctr_zero,
    )
    .unwrap();
    assert_eq!(ctr_zero.jacobian_builds, 0);
    assert_eq!(ctr_zero.nonlinear_iterations, 0);
    assert_eq!(ctr_zero.linear_matvecs, 0);
    assert_eq!(ctr_zero.linear_iterations, 0);
    assert!(ws.y_new().iter().all(|&v| v == 0.0));
}

#[test]
fn g3_zero_heap_allocations_in_prewarmed_hot_loop() {
    let lambda = [-1.0, -5.0, -25.0, -100.0, -200.0, -400.0, -800.0, -1000.0];
    let prob = decay_problem(&lambda);
    let y0 = [1.0, -0.4, 0.2, 0.9, -0.3, 0.7, 0.1, -0.8];
    let lin = linear();
    let g3_cfg = G3CurrentWConfig::default();

    // Unpreconditioned g3_cand1_current_w_poly:
    let mut ws = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_g3_current_w(Some(g3_cfg)).unwrap();

    let mut ctr = WorkCounters::default();
    ws.attempt(&prob, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut ctr)
        .unwrap();
    let mut y = ws.y_new().to_vec();
    let (_, allocs_unpc) = count_allocs_on_thread(|| {
        for step in 1..=4 {
            ws.attempt(
                &prob,
                step as f64 * 0.01,
                &y,
                0.01,
                false,
                None,
                1e-9,
                1e-6,
                &mut ctr,
            )
            .unwrap();
            y.copy_from_slice(ws.y_new());
        }
    });
    assert_eq!(
        allocs_unpc, 0,
        "unpreconditioned g3_cand1_current_w_poly allocated {allocs_unpc} times in hot loop"
    );

    // Preconditioned g3_cand1_current_w_poly_pc:
    let approx_diag: Vec<f64> = lambda.iter().map(|&l| 0.85 * l).collect();
    let mut ws_pc = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws_pc.set_gmres_into(true);
    ws_pc
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_pc.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_pc
        .set_stage_preconditioner(Some(DiagonalPc::boxed(approx_diag)))
        .unwrap();
    ws_pc
        .set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit: true,
            restart_cap: Some(40),
        }))
        .unwrap();
    ws_pc.set_g3_current_w(Some(g3_cfg)).unwrap();

    let mut ctr_pc = WorkCounters::default();
    ws_pc
        .attempt(&prob, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut ctr_pc)
        .unwrap();
    let mut y_pc = ws_pc.y_new().to_vec();
    let (_, allocs_pc) = count_allocs_on_thread(|| {
        for step in 1..=4 {
            ws_pc
                .attempt(
                    &prob,
                    step as f64 * 0.01,
                    &y_pc,
                    0.01,
                    false,
                    None,
                    1e-9,
                    1e-6,
                    &mut ctr_pc,
                )
                .unwrap();
            y_pc.copy_from_slice(ws_pc.y_new());
        }
    });
    assert_eq!(
        allocs_pc, 0,
        "preconditioned g3_cand1_current_w_poly_pc allocated {allocs_pc} times in hot loop"
    );
}

#[test]
fn g3_composite_fastlane_clocks_nonautonomous_routing_and_forced_switch() {
    // 1. Non-autonomous P3-like problem (even with min_shared_phi_dimension = 1):
    // must route immediately to CurrentW RODAS5P with 0 wasted phi trials.
    let nonaut = OdeProblem::new(
        "g3-nonaut",
        4,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..4 {
                let s = (i as f64 + 1.0) * t;
                out[i] = -20.0 * (y[i] - s.sin()) + s.cos();
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for i in 0..4 {
                    out[i] = -20.0 * v[i];
                }
                Ok(())
            },
        )),
        Some(Arc::new(|t: f64, _y: &[f64], out: &mut [f64]| {
            for (i, o) in out.iter_mut().enumerate().take(4) {
                let k = i as f64 + 1.0;
                let s = k * t;
                *o = 20.0 * k * s.cos() - k * k * s.sin();
            }
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();

    let y0_nonaut = vec![0.0; 4];
    let adaptive_nonaut = AdaptiveStepConfig {
        atol: 1e-9,
        rtol: 1e-6,
        initial_step: 1e-3,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let u11_times: Vec<f64> = (0..=10)
        .map(|k| if k == 10 { 0.4 } else { 0.04 * k as f64 })
        .collect();
    let cfg_small_thresh = G3CompositeConfig {
        min_shared_phi_dimension: 1,
        ..G3CompositeConfig::for_rtol(1e-6)
    };
    let res_nonaut = integrate_g3_composite_fastlane_observed(
        &nonaut,
        (0.0, 0.4),
        &y0_nonaut,
        &adaptive_nonaut,
        &OutputSchedule::new(u11_times.clone()).unwrap(),
        &cfg_small_thresh,
        None,
    )
    .unwrap();
    assert!(res_nonaut.observed.success);
    assert_eq!(res_nonaut.diagnostics.initial_phase, "current_w_rodas5p");
    assert_eq!(res_nonaut.diagnostics.phase_switches, 0);
    assert_eq!(res_nonaut.diagnostics.phi_steps_accepted, 0);
    assert_eq!(res_nonaut.diagnostics.phi_steps_rejected, 0);
    assert_eq!(res_nonaut.diagnostics.depth_median, 8);
    assert_eq!(res_nonaut.diagnostics.depth_p95, 8);
    assert_eq!(res_nonaut.observed.t, u11_times);
    assert_eq!(res_nonaut.observed.counters.jacobian_builds, 0);
    assert_eq!(res_nonaut.observed.counters.nonlinear_iterations, 0);

    // 2. Forced phase-switch test on autonomous system (max_phi_substeps_before_switch = 0):
    // Verify SharedPhi takes >= 1 step, commits (t_acc, y_acc), switches cleanly to
    // CurrentW RODAS5P on both Endpoints and Uniform11 clocks, and preserves work + accuracy!
    let n = 128;
    let lambdas: Vec<f64> = (0..n).map(|i| -1.0 - 0.5 * i as f64).collect();
    let prob_128 = decay_problem(&lambdas);
    let y0_128: Vec<f64> = (0..n).map(|i| 1.0 / (1.0 + i as f64)).collect();
    let adaptive_128 = AdaptiveStepConfig {
        atol: 1e-10,
        rtol: 1e-7,
        initial_step: 0.01,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let forced_switch_cfg = G3CompositeConfig {
        min_shared_phi_dimension: 128,
        max_phi_substeps_before_switch: 0,
        ..G3CompositeConfig::for_rtol(1e-7)
    };

    for times in [
        vec![0.0, 0.2],
        (0..=10)
            .map(|k| if k == 10 { 0.2 } else { 0.02 * k as f64 })
            .collect(),
    ] {
        let sched = OutputSchedule::new(times.clone()).unwrap();
        let res = integrate_g3_composite_fastlane_observed(
            &prob_128,
            (0.0, 0.2),
            &y0_128,
            &adaptive_128,
            &sched,
            &forced_switch_cfg,
            None,
        )
        .unwrap();
        assert!(res.observed.success);
        assert_eq!(res.observed.t, times);
        assert_eq!(res.observed.y.len(), times.len());
        assert_eq!(res.diagnostics.initial_phase, "shared_phi");
        assert_eq!(res.diagnostics.phase_switches, 1);
        assert!(res.diagnostics.phi_steps_accepted >= 1);
        assert!(res.diagnostics.rodas_steps_accepted >= 1);
        assert_eq!(
            res.observed.counters.accepted_steps,
            res.diagnostics.phi_steps_accepted + res.diagnostics.rodas_steps_accepted
        );
        assert_eq!(
            res.observed.counters.rejected_steps,
            res.diagnostics.phi_steps_rejected + res.diagnostics.rodas_steps_rejected
        );
        assert_eq!(res.observed.counters.jacobian_builds, 0);
        assert_eq!(res.observed.counters.nonlinear_iterations, 0);

        // Verify analytical accuracy at tf = 0.2
        let mut max_err = 0.0_f64;
        for (i, (&yi, &li)) in res
            .observed
            .y
            .last()
            .unwrap()
            .iter()
            .zip(&lambdas)
            .enumerate()
        {
            let exact = y0_128[i] * (0.2 * li).exp();
            max_err = max_err.max((yi - exact).abs());
        }
        assert!(
            max_err <= 1e-6,
            "forced phase switch accuracy error {max_err:e} too large"
        );
    }
}

#[test]
fn g3_secant_preconditioner_ablation_contract() {
    let prob = coupled_nonlin_2d();
    let y0 = [1.0, -0.5];
    let adaptive = AdaptiveStepConfig {
        atol: 1e-9,
        rtol: 1e-6,
        initial_step: 1e-3,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, 0.25, 0.5]).unwrap();
    let lin = linear();

    let baseline = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &prob,
        (0.0, 0.5),
        &y0,
        &lin,
        &adaptive,
        &schedule,
        MfStageSolvePolicy::ColumnTestedDoubling,
        false,
    )
    .unwrap();

    let mut ws = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_g3_secant_pc(true);
    let sec_res = ws
        .integrate_observed(&prob, (0.0, 0.5), &y0, &adaptive, &schedule)
        .unwrap();

    assert!(sec_res.observed.success);
    assert_eq!(sec_res.observed.counters.jacobian_builds, 0);
    assert_eq!(sec_res.observed.counters.nonlinear_iterations, 0);
    assert!(sec_res.observed.counters.preconditioner_apps > 0);
    for (a, b) in baseline
        .observed
        .y
        .last()
        .unwrap()
        .iter()
        .zip(sec_res.observed.y.last().unwrap())
    {
        assert!((a - b).abs() <= 1e-5, "secant PC diverged: {a} vs {b}");
    }
}
