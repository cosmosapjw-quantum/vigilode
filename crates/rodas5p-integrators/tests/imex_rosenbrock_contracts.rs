//! Contract tests for Step 4 / WS-3:
//! - Zero-allocation `ROS-IMEX` (`ARK4(3)6L[2]SA`) across all 3 `ImexStiffLinear` backends
//! - Pre-certified zero-allocation `FrgCompositeWorkspace` / `FrgPhiAdmissionGate`
//! - Noncommuting `[J_N, L] != 0` 4th-order convergence (`Endpoints` + `Uniform(11)`)
//! - Stiff Prothero-Robinson convergence (`lambda = -1e4, -1e6`)
//! - Mass conservation, rejected-step atomicity + WorkCounters preservation, and `ROS-IMEX-DC`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreError, WorkCounters, safe_l2};
use rodas5p_integrators::{
    AdaptiveStepConfig, CustomCallbackImexLinear, FrgCompositeConfig, FrgCompositeWorkspace,
    FrgPhiAdmissionDecision, FrgPhiAdmissionGate, FrgProbeScratch, IMEX_ARK43_6L2SA_DRIVER_ID,
    ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem, MatrixFreeKrylovImexLinear,
    OdeProblem, OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
    integrate_frg_composite_fastlane_observed,
};
use rodas5p_krylov::GmresConfig;

struct CountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
    static THREAD_ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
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

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, usize) {
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    THREAD_ALLOC_COUNT.with(|cnt| cnt.set(0));
    COUNT_THIS_THREAD.with(|flag| flag.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    let count = THREAD_ALLOC_COUNT.with(|cnt| cnt.get());
    (out, count)
}

fn uniform11(tf: f64) -> Vec<f64> {
    (0..=10)
        .map(|k| if k == 10 { tf } else { tf * (k as f64) / 10.0 })
        .collect()
}

/// Build periodic 1D discrete diffusion CSC matrix `nu * (y_{i-1} - 2 y_i + y_{i+1}) / dx^2`
/// (exact column sum = 0, negative semidefinite, symmetric).
fn periodic_diffusion_sparse(n: usize, nu: f64) -> SparseLinearPart {
    let dx = 1.0 / (n as f64);
    let coeff = nu / (dx * dx);
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for col in 0..n {
        let prev = (col + n - 1) % n;
        let next = (col + 1) % n;
        let mut entries = [(prev, coeff), (col, -2.0 * coeff), (next, coeff)];
        entries.sort_by_key(|(r, _)| *r);
        for (r, v) in entries {
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).expect("periodic diffusion CSC")
}

/// Noncommuting spatially-varying tridiagonal linear operator `L`:
/// `L_{i,i} = -(1 + 0.5 * (i / n)) * d`, off-diagonals `0.4 * d`.
fn noncommuting_tridiag_sparse(n: usize, d: f64) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for col in 0..n {
        if col > 0 {
            row_idx.push(col - 1);
            values.push(0.4 * d);
        }
        let diag_scale = 1.0 + 0.5 * (col as f64 / n as f64);
        row_idx.push(col);
        values.push(-diag_scale * d);
        if col + 1 < n {
            row_idx.push(col + 1);
            values.push(0.4 * d);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).expect("tridiag CSC")
}

#[test]
fn vg1_zero_alloc_hot_loop_all_imex_backends_and_frg_composite() {
    let n = 128_usize;
    let nu = 0.05_f64;
    let lp = periodic_diffusion_sparse(n, nu);
    let dx = 1.0 / (n as f64);

    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = (i as f64) * dx;
            1.0 + 0.4 * (2.0 * std::f64::consts::PI * x).sin()
        })
        .collect();

    // Conservative flux + smooth nonlinear source N(t, y) for IMEX split.
    let imex_prob = ImexSplitProblem::new(
        "periodic-adr-128",
        n,
        true,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -0.25 * (y[next] - y[prev]) / (2.0 * dx);
                let react = 0.3 * y[i] * (1.0 - y[i]);
                out[i] = adv + react;
            }
            Ok(())
        }),
    )
    .unwrap();

    let adaptive = AdaptiveStepConfig {
        atol: 1.0e-8,
        rtol: 1.0e-6,
        initial_step: 1.0e-3,
        max_attempts: 2_000,
        ..AdaptiveStepConfig::default()
    };
    let imex_cfg = ImexRosenbrockConfig::default();

    // 1. SparseDirectImexLinear zero-allocation hot loop (prewarmed Endpoints solve).
    let mut sparse_lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut ws_sparse = ImexRosenbrockWorkspace::new(n).unwrap();
    let mut y_out_sparse = vec![0.0; n];
    let mut ctr_sparse = WorkCounters::default();
    // Warmup
    let (_, _, _, ok_warm) = ws_sparse
        .integrate_endpoints_into(
            &imex_prob,
            &mut sparse_lin,
            (0.0, 0.02),
            &y0,
            &adaptive,
            &imex_cfg,
            &mut y_out_sparse,
            &mut ctr_sparse,
        )
        .unwrap();
    assert!(ok_warm);

    let (res_sparse, allocs_sparse) = count_allocs_on_thread(|| {
        ws_sparse.integrate_endpoints_into(
            &imex_prob,
            &mut sparse_lin,
            (0.0, 0.05),
            &y0,
            &adaptive,
            &imex_cfg,
            &mut y_out_sparse,
            &mut ctr_sparse,
        )
    });
    let (_, acc_s, _, ok_s) = res_sparse.unwrap();
    assert!(ok_s && acc_s > 0);
    assert_eq!(
        allocs_sparse, 0,
        "SparseDirectImexLinear allocated {allocs_sparse} times in prewarmed Endpoints hot loop"
    );

    // 2. CustomCallbackImexLinear zero-allocation hot loop (diagonal-scaled separable operator).
    let inv_diag_buf = Arc::new(std::sync::Mutex::new(1.0_f64));
    let idb_prep = Arc::clone(&inv_diag_buf);
    let idb_solve = Arc::clone(&inv_diag_buf);
    let coeff_diag = -2.0 * nu / (dx * dx);
    let mut custom_lin = CustomCallbackImexLinear::new(
        n,
        true,
        Box::new(move |_t, y, out, ctr| {
            ctr.linear_matvecs += 1;
            ctr.linear_matvec_vectors += 1;
            for (o, &yv) in out.iter_mut().zip(y) {
                *o = coeff_diag * yv;
            }
            Ok(())
        }),
        Box::new(move |_t, shift, ctr| {
            ctr.direct_factorizations += 1;
            *idb_prep.lock().unwrap() = 1.0 / (1.0 - shift * coeff_diag);
            Ok(())
        }),
        Box::new(move |rhs, u, _tol, ctr| {
            ctr.linear_solves += 1;
            let inv = *idb_solve.lock().unwrap();
            for (ui, &ri) in u.iter_mut().zip(rhs) {
                *ui = inv * ri;
            }
            Ok(())
        }),
    )
    .unwrap();
    let mut ws_custom = ImexRosenbrockWorkspace::new(n).unwrap();
    let mut y_out_custom = vec![0.0; n];
    let mut ctr_custom = WorkCounters::default();
    ws_custom
        .integrate_endpoints_into(
            &imex_prob,
            &mut custom_lin,
            (0.0, 0.02),
            &y0,
            &adaptive,
            &imex_cfg,
            &mut y_out_custom,
            &mut ctr_custom,
        )
        .unwrap();
    let (res_custom, allocs_custom) = count_allocs_on_thread(|| {
        ws_custom.integrate_endpoints_into(
            &imex_prob,
            &mut custom_lin,
            (0.0, 0.05),
            &y0,
            &adaptive,
            &imex_cfg,
            &mut y_out_custom,
            &mut ctr_custom,
        )
    });
    let (_, acc_c, _, ok_c) = res_custom.unwrap();
    assert!(ok_c && acc_c > 0);
    assert_eq!(
        allocs_custom, 0,
        "CustomCallbackImexLinear allocated {allocs_custom} times in prewarmed Endpoints hot loop"
    );

    // 3. MatrixFreeKrylovImexLinear zero-allocation hot loop (prewarmed Endpoints solve).
    let lp_arc = Arc::new(lp.clone());
    let mut krylov_lin = MatrixFreeKrylovImexLinear::new(
        n,
        true,
        Arc::new(move |_t, v, out| {
            out.fill(0.0);
            for (col, &vj) in v.iter().enumerate() {
                for k in lp_arc.col_ptr[col]..lp_arc.col_ptr[col + 1] {
                    out[lp_arc.row_idx[k]] += lp_arc.values[k] * vj;
                }
            }
            Ok(())
        }),
        GmresConfig {
            restart: 24,
            max_arnoldi: 96,
            rtol: 1.0e-8,
            atol: 1.0e-12,
        },
    )
    .unwrap();
    let mut ws_krylov = ImexRosenbrockWorkspace::new(n).unwrap();
    let mut y_out_krylov = vec![0.0; n];
    let mut ctr_krylov = WorkCounters::default();
    // Warmup Endpoints solve populates StagedGmresWorkspace pool.
    let (_, _, _, ok_kw) = ws_krylov
        .integrate_endpoints_into(
            &imex_prob,
            &mut krylov_lin,
            (0.0, 0.02),
            &y0,
            &adaptive,
            &imex_cfg,
            &mut y_out_krylov,
            &mut ctr_krylov,
        )
        .unwrap();
    assert!(ok_kw);

    let (res_krylov, allocs_krylov) = count_allocs_on_thread(|| {
        ws_krylov.integrate_endpoints_into(
            &imex_prob,
            &mut krylov_lin,
            (0.0, 0.05),
            &y0,
            &adaptive,
            &imex_cfg,
            &mut y_out_krylov,
            &mut ctr_krylov,
        )
    });
    let (_, acc_k, _, ok_k) = res_krylov.unwrap();
    assert!(ok_k && acc_k > 0);
    assert_eq!(
        allocs_krylov, 0,
        "MatrixFreeKrylovImexLinear allocated {allocs_krylov} times in prewarmed Endpoints hot loop"
    );

    // SparseDirect and MatrixFreeKrylov must agree closely on the same PDE.
    let diff_sk: Vec<f64> = y_out_sparse
        .iter()
        .zip(&y_out_krylov)
        .map(|(a, b)| a - b)
        .collect();
    assert!(
        safe_l2(&diff_sk) <= 1.0e-5,
        "SparseDirect vs MatrixFreeKrylov IMEX mismatch: {:e}",
        safe_l2(&diff_sk)
    );

    // Also verify eval_dense_into is 0-allocation.
    let mut dense_out = vec![0.0; n];
    let (dense_res, allocs_dense) =
        count_allocs_on_thread(|| ws_sparse.eval_dense_into(&y0, 0.5, 1.0e-3, &mut dense_out));
    dense_res.unwrap();
    assert_eq!(allocs_dense, 0);

    // 4. FrgCompositeWorkspace on a stiff n = 128 autonomous PDE (||h J|| >> 12).
    let stiff_nu = 0.5_f64; // 4 * nu / dx^2 = 32768
    let stiff_lp = Arc::new(periodic_diffusion_sparse(n, stiff_nu));
    let lp_rhs = Arc::clone(&stiff_lp);
    let lp_jvp = Arc::clone(&stiff_lp);
    let stiff_ode = OdeProblem::new(
        "stiff-periodic-adr-128",
        n,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &yj) in y.iter().enumerate() {
                for k in lp_rhs.col_ptr[col]..lp_rhs.col_ptr[col + 1] {
                    out[lp_rhs.row_idx[k]] += lp_rhs.values[k] * yj;
                }
            }
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                out[i] += -0.25 * (y[next] - y[prev]) / (2.0 * dx) + 0.3 * y[i] * (1.0 - y[i]);
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                out.fill(0.0);
                for (col, &vj) in v.iter().enumerate() {
                    for k in lp_jvp.col_ptr[col]..lp_jvp.col_ptr[col + 1] {
                        out[lp_jvp.row_idx[k]] += lp_jvp.values[k] * vj;
                    }
                }
                for i in 0..n {
                    let prev = (i + n - 1) % n;
                    let next = (i + 1) % n;
                    out[i] +=
                        -0.25 * (v[next] - v[prev]) / (2.0 * dx) + 0.3 * (1.0 - 2.0 * y[i]) * v[i];
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();

    let frg_cfg = FrgCompositeConfig::for_rtol(1.0e-6);
    let frg_adaptive = AdaptiveStepConfig {
        atol: 1.0e-8,
        rtol: 1.0e-6,
        initial_step: 5.0e-3,
        max_attempts: 2_000,
        ..AdaptiveStepConfig::default()
    };
    let mut frg_ws = FrgCompositeWorkspace::new(&stiff_ode, &frg_cfg, None).unwrap();
    let mut y_out_frg = vec![0.0; n];
    let mut ctr_frg = WorkCounters::default();
    // Warmup
    let (diag_warm, _, ok_frg_w) = frg_ws
        .integrate_endpoints_into(
            &stiff_ode,
            (0.0, 0.01),
            &y0,
            &frg_adaptive,
            &mut y_out_frg,
            &mut ctr_frg,
        )
        .unwrap();
    assert!(ok_frg_w);
    assert!(matches!(
        diag_warm.admission,
        FrgPhiAdmissionDecision::RouteDirectCurrentWv2 { .. }
    ));
    assert_eq!(diag_warm.phase_switches, 0);
    assert_eq!(diag_warm.fallback_fraction, 0.0);
    assert_eq!(diag_warm.fastlane_steps_accepted, 0);
    assert_eq!(diag_warm.fastlane_method, "none");

    let (res_frg, allocs_frg) = count_allocs_on_thread(|| {
        frg_ws.integrate_endpoints_into(
            &stiff_ode,
            (0.0, 0.02),
            &y0,
            &frg_adaptive,
            &mut y_out_frg,
            &mut ctr_frg,
        )
    });
    let (diag_frg, _, ok_frg) = res_frg.unwrap();
    assert!(ok_frg);
    assert_eq!(
        allocs_frg, 0,
        "FrgCompositeWorkspace allocated {allocs_frg} times in prewarmed stiff PDE hot loop"
    );
    assert!(matches!(
        diag_frg.admission,
        FrgPhiAdmissionDecision::RouteDirectCurrentWv2 { .. }
    ));
    assert_eq!(diag_frg.initial_phase, "current_w_v2_rodas5p");
    assert_eq!(diag_frg.fastlane_method, "none");
    assert_eq!(diag_frg.phase_switches, 0);
    assert_eq!(diag_frg.fallback_fraction, 0.0);

    // Check integrate_frg_composite_fastlane_observed matches Endpoints output and has 0 fastlane steps.
    let res_obs = integrate_frg_composite_fastlane_observed(
        &stiff_ode,
        (0.0, 0.02),
        &y0,
        &frg_adaptive,
        &OutputSchedule::new(vec![0.0, 0.02]).unwrap(),
        &frg_cfg,
        None,
    )
    .unwrap();
    assert!(res_obs.observed.success);
    assert_eq!(res_obs.diagnostics.phase_switches, 0);
    assert_eq!(res_obs.diagnostics.fallback_fraction, 0.0);
    assert_eq!(res_obs.diagnostics.fastlane_steps_accepted, 0);
    assert_eq!(res_obs.diagnostics.fastlane_method, "none");
    assert_eq!(res_obs.observed.counters.jacobian_builds, 0);
    assert_eq!(res_obs.observed.counters.nonlinear_iterations, 0);
    let diff_frg: Vec<f64> = y_out_frg
        .iter()
        .zip(res_obs.observed.y.last().unwrap())
        .map(|(a, b)| a - b)
        .collect();
    assert!(safe_l2(&diff_frg) <= 1.0e-12);

    // Check FrgPhiAdmissionGate admits mild dissipative autonomous ODE (h_rep * ||J|| <= 12, relative omega <= 1e-4).
    let mild_ode = OdeProblem::new(
        "mild-decay-128",
        n,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = -2.0 * y[i];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for i in 0..n {
                    out[i] = -2.0 * v[i];
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut probe_scratch = FrgProbeScratch::new(n).unwrap();
    let mut gate_ctr = WorkCounters::default();
    let admit = FrgPhiAdmissionGate::evaluate(
        &mild_ode,
        0.0,
        &y0,
        0.2,
        false,
        &frg_cfg,
        &mut probe_scratch,
        &mut gate_ctr,
    )
    .unwrap();
    assert_eq!(gate_ctr.diagnostic_matvecs, 2);
    assert_eq!(gate_ctr.linear_matvec_vectors, 0);
    assert_eq!(gate_ctr.jvp_calls, 2);
    assert_eq!(gate_ctr.jvp_vectors, 2);
    match admit {
        FrgPhiAdmissionDecision::AdmitZeroAllocDopri5 {
            omega_est,
            norm_est,
            h_rep_norm_est,
        } => {
            assert!(omega_est <= 1.0e-4 * norm_est.max(1.0));
            assert!(h_rep_norm_est <= frg_cfg.max_h_norm_for_fastlane);
        }
        other => panic!("expected AdmitZeroAllocDopri5 for mild decay, got {other:?}"),
    }

    // Verify FrgCompositeDiagnostics::fastlane_method matches AdmitZeroAllocDopri5 when admitted.
    let mut mild_ws = FrgCompositeWorkspace::new(&mild_ode, &frg_cfg, None).unwrap();
    let mut mild_y_out = vec![0.0; n];
    let mut mild_ctr = WorkCounters::default();
    let (mild_diag, _, mild_ok) = mild_ws
        .integrate_endpoints_into(
            &mild_ode,
            (0.0, 0.2),
            &y0,
            &frg_adaptive,
            &mut mild_y_out,
            &mut mild_ctr,
        )
        .unwrap();
    assert!(mild_ok);
    assert!(matches!(
        mild_diag.admission,
        FrgPhiAdmissionDecision::AdmitZeroAllocDopri5 { .. }
    ));
    assert_eq!(mild_diag.initial_phase, "frg_fsal_dopri5");
    assert_eq!(mild_diag.fastlane_method, "zero_alloc_fsal_dopri5");
    assert!(mild_diag.fastlane_steps_accepted > 0);

    // Negative control: stiff ODE (lambda = -1e4) with tiny h0 = 1e-5 over [0, 1.0]
    // MUST be refused via h_rep = 0.05 (RouteDirectCurrentWv2), NOT falsely admitted!
    let stiff_lam_ode = OdeProblem::new(
        "stiff-lambda-1e4-128",
        n,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = -1.0e4 * y[i];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for i in 0..n {
                    out[i] = -1.0e4 * v[i];
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut stiff_lam_ws = FrgCompositeWorkspace::new(&stiff_lam_ode, &frg_cfg, None).unwrap();
    let tiny_h0_adaptive = AdaptiveStepConfig {
        atol: 1.0e-8,
        rtol: 1.0e-6,
        initial_step: 1.0e-5,
        max_attempts: 4_000,
        ..AdaptiveStepConfig::default()
    };
    let mut stiff_lam_y_out = vec![0.0; n];
    let mut stiff_lam_ctr = WorkCounters::default();
    let (stiff_lam_diag, _, stiff_lam_ok) = stiff_lam_ws
        .integrate_endpoints_into(
            &stiff_lam_ode,
            (0.0, 1.0),
            &y0,
            &tiny_h0_adaptive,
            &mut stiff_lam_y_out,
            &mut stiff_lam_ctr,
        )
        .unwrap();
    assert!(stiff_lam_ok);
    assert!(matches!(
        stiff_lam_diag.admission,
        FrgPhiAdmissionDecision::RouteDirectCurrentWv2 {
            reason: "h_rep_norm_exceeds_fastlane_bound",
            ..
        }
    ));
    assert_eq!(stiff_lam_diag.initial_phase, "current_w_v2_rodas5p");
    assert_eq!(stiff_lam_diag.fastlane_method, "none");
    assert_eq!(stiff_lam_diag.fastlane_steps_accepted, 0);

    // Check scope_or_preconditioned routes with 0 probe JVPs.
    let mut zero_probe_ctr = WorkCounters::default();
    let precond_dec = FrgPhiAdmissionGate::evaluate(
        &mild_ode,
        0.0,
        &y0,
        0.2,
        true,
        &frg_cfg,
        &mut probe_scratch,
        &mut zero_probe_ctr,
    )
    .unwrap();
    assert_eq!(zero_probe_ctr.diagnostic_matvecs, 0);
    assert!(matches!(
        precond_dec,
        FrgPhiAdmissionDecision::RouteDirectCurrentWv2 {
            reason: "scope_or_preconditioned",
            ..
        }
    ));
}

#[test]
fn vg2_noncommuting_imex_order4_endpoints_and_uniform11() {
    let tf = 0.5_f64;
    let u11 = OutputSchedule::new(uniform11(tf)).unwrap();
    let endpoints = OutputSchedule::new(vec![0.0, tf]).unwrap();
    let cfg = ImexRosenbrockConfig::default();

    for n in [8_usize, 128_usize] {
        let lp = noncommuting_tridiag_sparse(n, 4.0);
        let prob = ImexSplitProblem::new(
            format!("noncommuting-imex-{n}"),
            n,
            true,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                for i in 0..n {
                    let next = (i + 1) % n;
                    let alpha = 0.4 + 0.5 * ((i + 1) as f64 / n as f64);
                    let drive = 0.2 * ((1.0 + 0.3 * (i % 5) as f64) * t).sin();
                    out[i] = -alpha * y[i] * y[i] + 0.35 * y[i] * y[next] + drive;
                }
                Ok(())
            }),
        )
        .unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| 0.5 + 0.3 * (0.4 * (i as f64 + 1.0)).cos())
            .collect();

        // High-accuracy reference via fine fixed steps (n_steps = 1280, divisible by 10).
        let mut ref_lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut ref_ws = ImexRosenbrockWorkspace::new(n).unwrap();
        let ref_res = ref_ws
            .integrate_fixed_steps_observed(&prob, &mut ref_lin, (0.0, tf), &y0, 1280, &u11, &cfg)
            .unwrap();
        assert_eq!(ref_res.observed.t.len(), 11);

        let step_counts = [10_usize, 20, 40, 80];
        let mut endpoint_errs = Vec::with_capacity(step_counts.len());
        let mut u11_errs = Vec::with_capacity(step_counts.len());

        let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();

        for &steps in &step_counts {
            let res_ep = ws
                .integrate_fixed_steps_observed(
                    &prob,
                    &mut lin,
                    (0.0, tf),
                    &y0,
                    steps,
                    &endpoints,
                    &cfg,
                )
                .unwrap();
            assert_eq!(res_ep.critical_depth, 5);
            assert_eq!(res_ep.driver, IMEX_ARK43_6L2SA_DRIVER_ID);
            let diff_ep: Vec<f64> = res_ep
                .observed
                .y
                .last()
                .unwrap()
                .iter()
                .zip(ref_res.observed.y.last().unwrap())
                .map(|(a, b)| a - b)
                .collect();
            endpoint_errs.push(safe_l2(&diff_ep));

            let res_u11 = ws
                .integrate_fixed_steps_observed(&prob, &mut lin, (0.0, tf), &y0, steps, &u11, &cfg)
                .unwrap();
            assert_eq!(res_u11.observed.t.len(), 11);
            let mut max_u11 = 0.0_f64;
            for (yc, yr) in res_u11.observed.y.iter().zip(&ref_res.observed.y) {
                let d: Vec<f64> = yc.iter().zip(yr).map(|(a, b)| a - b).collect();
                max_u11 = max_u11.max(safe_l2(&d));
            }
            u11_errs.push(max_u11);
        }

        let ep_slopes: Vec<f64> = endpoint_errs
            .windows(2)
            .filter(|w| w[1] > 1.0e-12)
            .map(|w| (w[0] / w[1]).log2())
            .collect();
        let u11_slopes: Vec<f64> = u11_errs
            .windows(2)
            .filter(|w| w[1] > 1.0e-12)
            .map(|w| (w[0] / w[1]).log2())
            .collect();

        eprintln!(
            "[imex n={n}] endpoint_errs={endpoint_errs:?} slopes={ep_slopes:?}; u11_errs={u11_errs:?} slopes={u11_slopes:?}"
        );
        assert!(
            ep_slopes.len() >= 2 && ep_slopes.iter().all(|&s| s >= 3.85),
            "n={n} Endpoints order-4 slopes {ep_slopes:?} < 3.85 (errs={endpoint_errs:?})"
        );
        assert!(
            u11_slopes.len() >= 2 && u11_slopes.iter().all(|&s| s >= 3.85),
            "n={n} Uniform(11) order-4 slopes {u11_slopes:?} < 3.85 (errs={u11_errs:?})"
        );
    }
}

#[test]
fn vg2_stiff_prothero_robinson_uniform_convergence() {
    let tf = 1.0_f64;
    let u11_times = uniform11(tf);
    let u11 = OutputSchedule::new(u11_times.clone()).unwrap();
    let cfg = ImexRosenbrockConfig::default();

    for lambda in [-1.0e4_f64, -1.0e6_f64] {
        let lp = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![lambda]).unwrap();
        let prob = ImexSplitProblem::new(
            format!("stiff-pr-{lambda:e}"),
            1,
            false,
            Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| {
                out[0] = -lambda * t.sin() + t.cos();
                Ok(())
            }),
        )
        .unwrap();
        let y0 = [0.0_f64];

        let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut ws = ImexRosenbrockWorkspace::new(1).unwrap();

        let step_counts = [20_usize, 40, 80, 160, 320];
        let mut errs = Vec::with_capacity(step_counts.len());
        for &steps in &step_counts {
            let res = ws
                .integrate_fixed_steps_observed(&prob, &mut lin, (0.0, tf), &y0, steps, &u11, &cfg)
                .unwrap();
            let max_err = res
                .observed
                .t
                .iter()
                .zip(&res.observed.y)
                .map(|(&t, y)| (y[0] - t.sin()).abs())
                .fold(0.0_f64, f64::max);
            errs.push(max_err);
        }
        eprintln!("[stiff PR lambda={lambda:e}] fixed errors={errs:?}");
        for w in errs.windows(2) {
            assert!(
                w[1] < w[0] || w[1] <= 1.0e-12,
                "stiff PR error did not decrease monotonically for lambda={lambda:e}: {errs:?}"
            );
        }
        assert!(
            *errs.last().unwrap() <= 2.0e-3,
            "stiff PR final fixed-step error too large for lambda={lambda:e}: {:?}",
            errs.last()
        );

        // Adaptive run without step chattering.
        let adaptive = AdaptiveStepConfig {
            atol: 1.0e-7,
            rtol: 1.0e-4,
            initial_step: 1.0e-3,
            max_attempts: 50_000,
            ..AdaptiveStepConfig::default()
        };
        let res_ad = ws
            .integrate_observed(&prob, &mut lin, (0.0, tf), &y0, &adaptive, &u11, &cfg)
            .unwrap();
        assert!(res_ad.observed.success);
        let max_ad_err = res_ad
            .observed
            .t
            .iter()
            .zip(&res_ad.observed.y)
            .map(|(&t, y)| (y[0] - t.sin()).abs())
            .fold(0.0_f64, f64::max);
        eprintln!(
            "[stiff PR lambda={lambda:e}] adaptive max_err={max_ad_err:e}, accepted={}, rejected={}",
            res_ad.accepted_steps, res_ad.rejected_steps
        );
        assert!(
            max_ad_err <= 1.0e-4,
            "adaptive stiff PR error too large for lambda={lambda:e}: {max_ad_err:e}"
        );
        assert!(
            res_ad.rejected_steps <= res_ad.accepted_steps,
            "step chattering detected: accepted={}, rejected={}",
            res_ad.accepted_steps,
            res_ad.rejected_steps
        );
    }
}

#[test]
fn vg3_mass_conservation_rejection_atomicity_and_ros_dc() {
    let n = 32_usize;
    let nu = 0.05_f64;
    let lp = periodic_diffusion_sparse(n, nu);
    let dx = 1.0 / (n as f64);

    // Conservative periodic flux: sum_i N_i(y) == 0 identically.
    let prob_cons = ImexSplitProblem::new(
        "conservative-adr-32",
        n,
        true,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                // Conservative flux difference: F_{i+1/2} - F_{i-1/2} with F_{i+1/2} = -0.2 * y_i * y_{i+1}
                let f_right = -0.2 * y[i] * y[next] / dx;
                let f_left = -0.2 * y[prev] * y[i] / dx;
                out[i] = f_left - f_right;
            }
            Ok(())
        }),
    )
    .unwrap();

    let y0: Vec<f64> = (0..n)
        .map(|i| 1.0 + 0.5 * (2.0 * std::f64::consts::PI * (i as f64) * dx).sin())
        .collect();
    let initial_mass: f64 = y0.iter().sum();

    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
    let cfg = ImexRosenbrockConfig::default();

    // Force at least one rejection with an aggressive initial step, and check mass conservation.
    let adaptive_rej = AdaptiveStepConfig {
        atol: 1.0e-10,
        rtol: 1.0e-8,
        initial_step: 0.25,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let u11 = OutputSchedule::new(uniform11(0.5)).unwrap();
    let res_cons = ws
        .integrate_observed(
            &prob_cons,
            &mut lin,
            (0.0, 0.5),
            &y0,
            &adaptive_rej,
            &u11,
            &cfg,
        )
        .unwrap();
    assert!(res_cons.observed.success);
    assert!(
        res_cons.rejected_steps > 0,
        "expected at least one rejected trial with initial_step=0.25"
    );
    assert_eq!(
        res_cons.observed.counters.rejected_steps,
        res_cons.rejected_steps as u64
    );
    for row in &res_cons.observed.y {
        let mass: f64 = row.iter().sum();
        assert!(
            (mass - initial_mass).abs() <= 1.0e-12,
            "mass conservation drift {:e} > 1e-12",
            (mass - initial_mass).abs()
        );
    }

    // Rejected-step immutability & 100% WorkCounters preservation on single attempt + callback failure.
    let y_snap = y0.clone();
    let y_bits: Vec<u64> = y_snap.iter().map(|v| v.to_bits()).collect();
    let mut ctr_rej = WorkCounters::default();
    let err_norm = ws
        .attempt(
            &prob_cons,
            &mut lin,
            0.0,
            &y_snap,
            0.5,
            1.0e-14,
            1.0e-14,
            &cfg,
            &mut ctr_rej,
        )
        .unwrap();
    assert!(
        err_norm > 1.0,
        "expected rejected error norm > 1.0, got {err_norm}"
    );
    for (a, &b_bits) in y_snap.iter().zip(&y_bits) {
        assert_eq!(a.to_bits(), b_bits, "rejected attempt mutated caller state");
    }
    assert_eq!(ctr_rej.linear_solves, 5);
    assert_eq!(ctr_rej.rhs_calls, 6);
    assert_eq!(ctr_rej.direct_factorizations, 1);

    // Failing nonlinear stage must still preserve all work counters charged up to the failure.
    let fail_calls = Arc::new(AtomicUsize::new(0));
    let fail_calls_cb = Arc::clone(&fail_calls);
    let prob_fail = ImexSplitProblem::new(
        "failing-stage-3",
        n,
        true,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            let count = fail_calls_cb.fetch_add(1, Ordering::Relaxed);
            if count == 2 {
                return Err(CoreError::NonlinearSolve("synthetic stage error".into()));
            }
            out.copy_from_slice(y);
            Ok(())
        }),
    )
    .unwrap();
    let mut ctr_fail = WorkCounters::default();
    let err_fail = ws.attempt(
        &prob_fail,
        &mut lin,
        0.0,
        &y_snap,
        0.01,
        1.0e-8,
        1.0e-6,
        &cfg,
        &mut ctr_fail,
    );
    assert!(matches!(err_fail, Err(CoreError::NonlinearSolve(_))));
    assert_eq!(ctr_fail.rhs_calls, 3);
    assert_eq!(ctr_fail.linear_solves, 2);

    // ROS-IMEX-DC (`enable_ros_defect_sweep = true`) contract check:
    // L = -5 * I, N(y) has stiff nonlinear rate -60 * (y_i - eq_i) + 10 * (y_{next} - eq_{next}) - 5 * (y_i^3 - eq_i^3) + 5 * eq_i
    // so the trajectory evolves smoothly near eq while ||J_N|| ~ 70 gives theta_hi > 0.25 at h ~ 0.025!
    let n_dc = 4_usize;
    let lp_dc = SparseLinearPart::new(
        n_dc,
        n_dc,
        vec![0, 1, 2, 3, 4],
        vec![0, 1, 2, 3],
        vec![-5.0; n_dc],
    )
    .unwrap();
    let eq_dc = [0.6_f64, -0.4, 0.3, -0.2];
    let prob_dc = ImexSplitProblem::new(
        "ros-imex-dc-stiff-n",
        n_dc,
        true,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..4 {
                let next = (i + 1) % 4;
                out[i] = -60.0 * (y[i] - eq_dc[i]) + 10.0 * (y[next] - eq_dc[next])
                    - 5.0 * (y[i] * y[i] * y[i] - eq_dc[i] * eq_dc[i] * eq_dc[i])
                    + 5.0 * eq_dc[i]
                    + 0.2;
            }
            Ok(())
        }),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(
        |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..4 {
                let next = (i + 1) % 4;
                out[i] = (-60.0 - 15.0 * y[i] * y[i]) * v[i] + 10.0 * v[next];
            }
            Ok(())
        },
    ));

    let mut lin_dc = SparseDirectImexLinear::new(&lp_dc, SparseLuPath::FlopThreshold).unwrap();
    let mut ws_dc = ImexRosenbrockWorkspace::new(n_dc).unwrap();
    let dc_cfg = ImexRosenbrockConfig {
        linear_rtol_factor: 0.005,
        enable_ros_defect_sweep: true,
    };
    let y0_dc = [0.6, -0.4, 0.3, -0.2];
    let adaptive_dc = AdaptiveStepConfig {
        atol: 1.0e-8,
        rtol: 1.0e-6,
        initial_step: 0.025,
        max_attempts: 2_000,
        ..AdaptiveStepConfig::default()
    };
    let sched_dc = OutputSchedule::new(vec![0.0, 0.2]).unwrap();
    let res_dc = ws_dc
        .integrate_observed(
            &prob_dc,
            &mut lin_dc,
            (0.0, 0.2),
            &y0_dc,
            &adaptive_dc,
            &sched_dc,
            &dc_cfg,
        )
        .unwrap();
    assert!(res_dc.observed.success);
    assert!(
        res_dc.defect_sweeps_applied > 0,
        "expected ROS-IMEX-DC sweeps when theta_hi > 0.25, got 0"
    );

    // Exact compensated splitting reference & 4th-order convergence ladder on prob_dc:
    let mut ref_lin_dc = SparseDirectImexLinear::new(&lp_dc, SparseLuPath::FlopThreshold).unwrap();
    let mut ref_ws_dc = ImexRosenbrockWorkspace::new(n_dc).unwrap();
    let ref_cfg_dc = ImexRosenbrockConfig::default();
    let ref_res_dc = ref_ws_dc
        .integrate_fixed_steps_observed(
            &prob_dc,
            &mut ref_lin_dc,
            (0.0, 0.2),
            &y0_dc,
            640,
            &sched_dc,
            &ref_cfg_dc,
        )
        .unwrap();
    let y_ref_dc = ref_res_dc.observed.y.last().unwrap();
    let ep_err_adaptive = safe_l2(
        &res_dc
            .observed
            .y
            .last()
            .unwrap()
            .iter()
            .zip(y_ref_dc)
            .map(|(a, b)| a - b)
            .collect::<Vec<_>>(),
    );
    assert!(
        ep_err_adaptive <= 1.0e-8,
        "adaptive ROS-IMEX-DC endpoint error {ep_err_adaptive:e} exceeds 1e-8"
    );

    // Fixed-step order ladder on prob_dc with enable_ros_defect_sweep: true
    // (at N = 10, theta_hi > 0.25 uses exact compensated splitting; finer N also converge at 4th order).
    let mut dc_errs = Vec::new();
    for steps in [10_usize, 20, 40, 80] {
        let r = ws_dc
            .integrate_fixed_steps_observed(
                &prob_dc,
                &mut lin_dc,
                (0.0, 0.2),
                &y0_dc,
                steps,
                &sched_dc,
                &dc_cfg,
            )
            .unwrap();
        let diff: Vec<f64> = r
            .observed
            .y
            .last()
            .unwrap()
            .iter()
            .zip(y_ref_dc)
            .map(|(a, b)| a - b)
            .collect();
        dc_errs.push(safe_l2(&diff));
    }
    let dc_slopes: Vec<f64> = dc_errs
        .windows(2)
        .filter(|w| w[1] > 1.0e-12)
        .map(|w| (w[0] / w[1]).log2())
        .collect();
    assert!(
        !dc_slopes.is_empty(),
        "expected non-empty convergence slopes for ROS-IMEX-DC, errs={dc_errs:?}"
    );
    for &s in &dc_slopes {
        assert!(
            s >= 3.85,
            "ROS-IMEX compensated defect sweep must preserve 4th order (>= 3.85), got slopes {dc_slopes:?} (errs={dc_errs:?})"
        );
    }
    assert!(
        *dc_errs.last().unwrap() <= 1.0e-8,
        "ROS-IMEX-DC finest endpoint error {:e} exceeds 1e-8",
        dc_errs.last().unwrap()
    );

    // Transaction atomicity: rejected steps (error > 1.0 or sweep failure) must NOT increment defect_sweeps_applied.
    let sweeps_snapshot = ws_dc.defect_sweeps_applied();
    let mut rej_ctr = WorkCounters::default();
    let err_large = ws_dc
        .attempt(
            &prob_dc,
            &mut lin_dc,
            0.0,
            &y0_dc,
            0.015,
            1.0e-18,
            1.0e-18,
            &dc_cfg,
            &mut rej_ctr,
        )
        .unwrap();
    assert!(err_large > 1.0, "expected local error rejection");
    assert_eq!(
        ws_dc.defect_sweeps_applied(),
        sweeps_snapshot,
        "defect_sweeps_applied must not increment on rejected attempt"
    );
    let err_div = ws_dc.attempt(
        &prob_dc,
        &mut lin_dc,
        0.0,
        &y0_dc,
        0.2,
        1.0e-8,
        1.0e-6,
        &dc_cfg,
        &mut rej_ctr,
    );
    assert!(
        matches!(err_div, Err(CoreError::LinearSolve(_))),
        "expected LinearSolve failure when h is too large for sweep contraction, got {err_div:?}"
    );
    assert_eq!(
        ws_dc.defect_sweeps_applied(),
        sweeps_snapshot,
        "defect_sweeps_applied must not increment on failed sweep"
    );

    // Negative control: mild N where theta_hi <= 0.25 must trigger 0 defect sweeps.
    let prob_mild_n = ImexSplitProblem::new(
        "ros-imex-dc-mild-n",
        n_dc,
        true,
        Arc::new(|_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..4 {
                out[i] = -0.1 * y[i];
            }
            Ok(())
        }),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(
        |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..4 {
                out[i] = -0.1 * v[i];
            }
            Ok(())
        },
    ));
    let res_mild_dc = ws_dc
        .integrate_observed(
            &prob_mild_n,
            &mut lin_dc,
            (0.0, 0.2),
            &y0_dc,
            &adaptive_dc,
            &sched_dc,
            &dc_cfg,
        )
        .unwrap();
    assert!(res_mild_dc.observed.success);
    assert_eq!(
        res_mild_dc.defect_sweeps_applied, 0,
        "expected 0 ROS-IMEX-DC sweeps when theta_hi <= 0.25"
    );
}

#[test]
fn negative_control_matrix_free_imex_rejects_unconverged_gmres() {
    let n = 12_usize;
    let lp = noncommuting_tridiag_sparse(n, 25.0);
    let lp_cb = Arc::new(lp);
    let mut lin = MatrixFreeKrylovImexLinear::new(
        n,
        true,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &yj) in y.iter().enumerate() {
                for k in lp_cb.col_ptr[col]..lp_cb.col_ptr[col + 1] {
                    out[lp_cb.row_idx[k]] += lp_cb.values[k] * yj;
                }
            }
            Ok(())
        }),
        GmresConfig {
            restart: 1,
            max_arnoldi: 1,
            rtol: 1.0e-12,
            atol: 1.0e-12,
        },
    )
    .unwrap();
    let prob = ImexSplitProblem::new(
        "gmres-unconverged-neg-ctrl",
        n,
        true,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for (i, &yi) in y.iter().enumerate() {
                out[i] = -0.2 * yi * yi;
            }
            Ok(())
        }),
    )
    .unwrap();
    let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.1 * (i as f64).sin()).collect();
    let mut ctr = WorkCounters::default();
    let res = ws.attempt(
        &prob,
        &mut lin,
        0.0,
        &y0,
        0.2,
        1.0e-12,
        1.0e-12,
        &ImexRosenbrockConfig::default(),
        &mut ctr,
    );
    assert!(
        matches!(res, Err(CoreError::LinearSolve(_))),
        "unconverged 1-step GMRES must reject the stage solve with LinearSolve, got {res:?}"
    );
}
