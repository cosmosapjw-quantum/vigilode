//! Contract tests for VIGILODE-EVO-v1.0 wave01 native consumers (VG-1, VG-2, VG-3, negative controls).
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rodas5p_core::{
    CoreError, DenseMatrix, DenseOperator, IdentityPreconditioner, WorkCounters, safe_l2,
    sparse_direct::SparseLuPath,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear, OutputSchedule,
    SparseDirectImexLinear, SparseLinearPart,
    evo_wave01::{
        KrylovTransportConfig, KrylovTransportImexLinear, ResidualLiftConfig,
        ResidualLiftWorkspace, SplitTimeDerivativeFn, ark43_stage_sensitivity_factor,
        imex_config_for_inner_fraction,
    },
};
use rodas5p_krylov::{GcrodrConfig, GcrodrState, solve_gcrodr};

fn mat2_mv(m: [[f64; 2]; 2], x: &[f64]) -> [f64; 2] {
    [
        m[0][0] * x[0] + m[0][1] * x[1],
        m[1][0] * x[0] + m[1][1] * x[1],
    ]
}

fn make_sparse_2x2(m: [[f64; 2]; 2]) -> SparseLinearPart {
    SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![m[0][0], m[1][0], m[0][1], m[1][1]],
    )
    .expect("valid 2x2 CSC")
}

fn build_manufactured_split_2x2(
    stiff: bool,
) -> (
    SparseLinearPart,
    ImexSplitProblem,
    SplitTimeDerivativeFn,
    Box<dyn Fn(f64) -> [f64; 2]>,
) {
    let l = if stiff {
        [[-400.0, 20.0], [0.0, -1600.0]]
    } else {
        [[-4.0, 1.0], [0.4, -6.0]]
    };
    let a = [[-1.0, 0.4], [0.7, -2.0]];
    let q = [0.1, -0.08];
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let gpp_fn = |t: f64| [-1.8 * (3.0 * t).sin(), -0.4 * (2.0 * t).cos()];

    let rhs_n = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let lg = mat2_mv(l, &gt);
        let e = [y[0] - gt[0], y[1] - gt[1]];
        let ae = mat2_mv(a, &e);
        for i in 0..2 {
            out[i] = gd[i] - lg[i] + ae[i] + q[i] * e[i] * e[i];
        }
        Ok(())
    });
    let jn = Arc::new(move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
        let gt = g_fn(t);
        let av = mat2_mv(a, v);
        for i in 0..2 {
            out[i] = av[i] + 2.0 * q[i] * (y[i] - gt[i]) * v[i];
        }
        Ok(())
    });
    let df_dt: SplitTimeDerivativeFn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let gdd = gpp_fn(t);
        let lg = mat2_mv(l, &gd);
        let ag = mat2_mv(a, &gd);
        for i in 0..2 {
            out[i] = gdd[i] - lg[i] - ag[i] - 2.0 * q[i] * (y[i] - gt[i]) * gd[i];
        }
        Ok(())
    });
    let imex = ImexSplitProblem::new(if stiff { "PR2" } else { "NL2" }, 2, false, rhs_n)
        .expect("problem")
        .with_nonlinear_jvp(jn);
    (make_sparse_2x2(l), imex, df_dt, Box::new(g_fn))
}

fn rel_l2(a: &[f64], b: &[f64]) -> f64 {
    let diff: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    safe_l2(&diff) / safe_l2(b).max(1e-30)
}

#[test]
fn gcrodr_zero_recycle_dim_is_strictly_illegal() {
    let bad = GcrodrConfig {
        recycle_dim: 0,
        ..GcrodrConfig::default()
    };
    let op = DenseOperator::new(DenseMatrix::identity(2)).expect("identity op");
    let pc = IdentityPreconditioner::new(2);
    let mut state = GcrodrState::default();
    let mut counters = WorkCounters::default();
    let res = solve_gcrodr(&op, &pc, &[1.0, 2.0], None, &bad, &mut state, &mut counters);
    assert!(
        res.is_err(),
        "solve_gcrodr with recycle_dim=0 must be refused"
    );
}

#[test]
fn ark43_sensitivity_factor_and_inner_fraction_scaling_are_active() {
    let c_sens = ark43_stage_sensitivity_factor();
    // Exact gamma / ||b||_1 = (1/4) / ||b||_1 = 0.16124027963239335...
    assert!(
        (c_sens - 0.161_240_279_632_393_35).abs() < 1e-12,
        "unexpected ARK43 sensitivity factor: {c_sens}"
    );
    let cfg_seed = imex_config_for_inner_fraction(0.1).expect("1/10 valid");
    let cfg_06 = imex_config_for_inner_fraction(0.2).expect("1/5 valid");
    assert!(
        (cfg_06.linear_rtol_factor / cfg_seed.linear_rtol_factor - 2.0).abs() < 1e-12,
        "inner_fraction=1/5 must double linear_rtol_factor relative to 1/10"
    );
    assert!(imex_config_for_inner_fraction(0.0).is_err());
    assert!(imex_config_for_inner_fraction(1.0).is_err());
}

#[test]
fn residual_lift_02_lifts_order_on_nl2_and_stiff_pr2_over_seed() {
    let (lp_nl, prob_nl, ft_nl, exact_nl) = build_manufactured_split_2x2(false);
    let (lp_pr, prob_pr, ft_pr, _exact_pr) = build_manufactured_split_2x2(true);
    let y0 = exact_nl(0.0);
    let y_ref = exact_nl(0.5);

    let run_slope = |lp: &SparseLinearPart,
                     prob: &ImexSplitProblem,
                     ft: &SplitTimeDerivativeFn,
                     cfg: ResidualLiftConfig|
     -> (f64, f64) {
        let mut ws = ResidualLiftWorkspace::new(2).expect("ws");
        let mut lin = SparseDirectImexLinear::new(lp, SparseLuPath::FlopThreshold).expect("lin");
        let r32 = ws
            .integrate_fixed_steps_observed(
                prob,
                &mut lin,
                Some(ft),
                (0.0, 0.5),
                &y0,
                32,
                1e-12,
                1e-10,
                &cfg,
            )
            .expect("32 steps");
        let r64 = ws
            .integrate_fixed_steps_observed(
                prob,
                &mut lin,
                Some(ft),
                (0.0, 0.5),
                &y0,
                64,
                1e-12,
                1e-10,
                &cfg,
            )
            .expect("64 steps");
        let e32 = rel_l2(r32.observed.y.last().expect("end"), &y_ref);
        let e64 = rel_l2(r64.observed.y.last().expect("end"), &y_ref);
        ((e32 / e64).log2(), e64)
    };

    let (slope_nl_seed, e_nl_seed) =
        run_slope(&lp_nl, &prob_nl, &ft_nl, ResidualLiftConfig::seed());
    let (slope_nl_02, e_nl_02) =
        run_slope(&lp_nl, &prob_nl, &ft_nl, ResidualLiftConfig::candidate_02());
    assert!(
        slope_nl_seed < 2.2 && slope_nl_02 > 2.85 && e_nl_02 < 0.05 * e_nl_seed,
        "NL2 lift failed: seed slope={slope_nl_seed:.3} err={e_nl_seed:.3e}, #02 slope={slope_nl_02:.3} err={e_nl_02:.3e}"
    );

    let (slope_pr_seed, e_pr_seed) =
        run_slope(&lp_pr, &prob_pr, &ft_pr, ResidualLiftConfig::seed());
    let (slope_pr_02, e_pr_02) =
        run_slope(&lp_pr, &prob_pr, &ft_pr, ResidualLiftConfig::candidate_02());
    assert!(
        slope_pr_seed < 1.5 && slope_pr_02 > 3.8 && e_pr_02 < 1e-3 * e_pr_seed,
        "PR2 stiff lift failed: seed slope={slope_pr_seed:.3} err={e_pr_seed:.3e}, #02 slope={slope_pr_02:.3} err={e_pr_02:.3e}"
    );
}

#[test]
fn residual_lift_recovers_exact_order5_in_pure_linear_limit_and_conserves_mass() {
    // 1D periodic diffusion (sum y_i conserved, N = 0); rate chosen so e8..e16 stay well above f64 eps
    let n = 16;
    let rate = 40.0;
    let mut col_ptr = vec![0];
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    for j in 0..n {
        let mut entries = vec![
            ((j + n - 1) % n, rate),
            (j, -2.0 * rate),
            ((j + 1) % n, rate),
        ];
        entries.sort_by_key(|(r, _)| *r);
        for (r, v) in entries {
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).expect("csc");
    let prob = ImexSplitProblem::new(
        "pure-diff",
        n,
        true,
        Arc::new(|_, _, out| {
            out.fill(0.0);
            Ok(())
        }),
    )
    .expect("prob")
    .with_nonlinear_jvp(Arc::new(|_, _, _, out| {
        out.fill(0.0);
        Ok(())
    }));
    let y0: Vec<f64> = (0..n)
        .map(|i| 1.0 + 0.3 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).sin())
        .collect();
    let mass0: f64 = y0.iter().sum();

    // Exact analytic mode-1 decay for periodic 1D Laplacian: lambda_1 = -4 * rate * sin^2(pi / n)
    let lam1 = -4.0 * rate * (std::f64::consts::PI / n as f64).sin().powi(2);
    let tf = 0.4;
    let y_exact: Vec<f64> = (0..n)
        .map(|i| {
            1.0 + 0.3 * (lam1 * tf).exp() * (2.0 * std::f64::consts::PI * i as f64 / n as f64).sin()
        })
        .collect();

    let mut ws = ResidualLiftWorkspace::new(n).expect("ws");
    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).expect("lin");
    let r8 = ws
        .integrate_fixed_steps_observed(
            &prob,
            &mut lin,
            None,
            (0.0, tf),
            &y0,
            8,
            1e-13,
            1e-11,
            &ResidualLiftConfig::candidate_02(),
        )
        .expect("8 steps");
    let r16 = ws
        .integrate_fixed_steps_observed(
            &prob,
            &mut lin,
            None,
            (0.0, tf),
            &y0,
            16,
            1e-13,
            1e-11,
            &ResidualLiftConfig::candidate_02(),
        )
        .expect("16 steps");
    let e8 = rel_l2(r8.observed.y.last().expect("end"), &y_exact);
    let e16 = rel_l2(r16.observed.y.last().expect("end"), &y_exact);
    let slope = (e8 / e16).log2();
    assert!(
        slope >= 4.85,
        "pure-L limit must recover RODAS5P order 5, got slope={slope:.3} (e8={e8:.3e}, e16={e16:.3e})"
    );
    let mass16: f64 = r16.observed.y.last().expect("end").iter().sum();
    assert!(
        (mass16 - mass0).abs() <= 1e-13 * mass0,
        "linear mass invariant drifted: {mass0} -> {mass16}"
    );
}

#[test]
fn residual_lift_sampled_dense_and_rollback_contracts() {
    let (lp, prob, ft, exact) = build_manufactured_split_2x2(false);
    let y0 = exact(0.0);
    let times: Vec<f64> = (0..=10).map(|k| 0.5 * k as f64 / 10.0).collect();
    let sched = OutputSchedule::new(times.clone()).expect("schedule");
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1e-2,
        max_attempts: 2000,
        ..Default::default()
    };
    let mut ws = ResidualLiftWorkspace::new(2).expect("ws");
    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).expect("lin");
    let res = ws
        .integrate_sampled_observed(
            &prob,
            &mut lin,
            Some(&ft),
            (0.0, 0.5),
            &y0,
            &adaptive,
            &ResidualLiftConfig::candidate_02(),
            &sched,
        )
        .expect("sampled adaptive");
    assert!(res.observed.success);
    assert_eq!(res.observed.t.len(), 11);
    assert_eq!(res.stats.retained_segments, 0);
    assert_eq!(res.stats.emitted_samples, 11);
    let max_err = res
        .observed
        .t
        .iter()
        .zip(&res.observed.y)
        .map(|(&t, y)| rel_l2(y, &exact(t)))
        .fold(0.0_f64, f64::max);
    assert!(
        max_err < 1e-5,
        "sampled dense accuracy too large: {max_err:.3e}"
    );

    // Fatal callback rollback preserves committed prefix and retains counters
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_c = calls.clone();
    let failing = ImexSplitProblem::new(
        "fail-mid",
        2,
        true,
        Arc::new(move |_, y, out| {
            let k = calls_c.fetch_add(1, Ordering::SeqCst);
            if k >= 120 {
                return Err(CoreError::FatalCallback("injected fatal RHS".into()));
            }
            out[0] = -y[0];
            out[1] = -y[1];
            Ok(())
        }),
    )
    .expect("failing")
    .with_nonlinear_jvp(Arc::new(|_, _, v, out| {
        out[0] = -v[0];
        out[1] = -v[1];
        Ok(())
    }));
    let partial = ws
        .integrate_sampled_observed(
            &failing,
            &mut lin,
            None,
            (0.0, 0.5),
            &y0,
            &adaptive,
            &ResidualLiftConfig::candidate_02(),
            &sched,
        )
        .expect("fatal callback returns partial Ok preserving committed prefix and counters");
    assert!(
        !partial.observed.success,
        "fatal callback must mark observed.success == false"
    );
    assert!(
        partial.accepted_steps >= 1 && partial.observed.t.len() >= 2,
        "committed accepted prefix must be preserved: accepted={}, samples={}",
        partial.accepted_steps,
        partial.observed.t.len()
    );
    assert!(
        partial.observed.counters.rhs_calls > 0,
        "accumulated WorkCounters must be retained on FatalCallback"
    );

    // Nonautonomous problem without df_dt must fail closed (InvalidInput)
    let nonaut = ImexSplitProblem::new(
        "nonaut-missing-ft",
        2,
        false,
        Arc::new(|t, y, out| {
            out[0] = -y[0] + t.sin();
            out[1] = -y[1] + t.cos();
            Ok(())
        }),
    )
    .expect("nonaut")
    .with_nonlinear_jvp(Arc::new(|_, _, v, out| {
        out[0] = -v[0];
        out[1] = -v[1];
        Ok(())
    }));
    let mut y_step = [0.0; 2];
    let mut c_nonaut = WorkCounters::default();
    let missing_ft = ws.step_into(
        &nonaut,
        &mut lin,
        None,
        0.0,
        &y0,
        0.01,
        1e-9,
        1e-7,
        &ResidualLiftConfig::candidate_02(),
        &mut y_step,
        &mut c_nonaut,
    );
    assert!(
        matches!(missing_ft, Err(CoreError::InvalidInput(_))),
        "nonautonomous step without df_dt must fail closed"
    );

    // Divergence guard rejection: large nonlinear spectral radius triggers NonlinearSolve,
    // shrinks step via controller, and accounts rejected sweeps in stats & counters.
    let stiff_nl = ImexSplitProblem::new(
        "div-guard",
        2,
        true,
        Arc::new(|_, y, out| {
            out[0] = -200.0 * y[1];
            out[1] = 200.0 * y[0];
            Ok(())
        }),
    )
    .expect("stiff_nl")
    .with_nonlinear_jvp(Arc::new(|_, _, v, out| {
        out[0] = -200.0 * v[1];
        out[1] = 200.0 * v[0];
        Ok(())
    }));
    let mut tight_guard_cfg = ResidualLiftConfig::candidate_02();
    tight_guard_cfg.max_residual_growth_factor = 1.05;
    let adaptive_big_h0 = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 0.2,
        max_attempts: 2000,
        ..Default::default()
    };
    let div_res = ws
        .integrate_sampled_observed(
            &stiff_nl,
            &mut lin,
            None,
            (0.0, 0.05),
            &y0,
            &adaptive_big_h0,
            &tight_guard_cfg,
            &OutputSchedule::new(vec![0.0, 0.05]).expect("s2"),
        )
        .expect("divergence guard shrinks and recovers");
    assert!(
        div_res.stats.divergence_rejections >= 1
            && div_res.observed.counters.nonlinear_solve_failures >= 1,
        "divergence guard must trigger and record nonlinear_solve_failures"
    );
    assert!(
        div_res.stats.sweeps_executed > (div_res.accepted_steps as u64) * 2,
        "sweeps_executed ({}) must include rejected-attempt sweeps beyond accepted ({})",
        div_res.stats.sweeps_executed,
        div_res.accepted_steps
    );
}

#[test]
fn krylov_transport_zero_dim_bypass_and_positive_transport_contracts() {
    let n = 32;
    let rate = 0.04 * (n * n) as f64;
    let apply_l = Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
        for i in 0..n {
            out[i] = rate * (x[(i + n - 1) % n] - 2.0 * x[i] + x[(i + 1) % n]);
        }
        Ok(())
    });

    // Negative controls: time-dependent L and dimension > 8192 refused
    assert!(
        KrylovTransportImexLinear::new(
            n,
            false,
            apply_l.clone(),
            KrylovTransportConfig::candidate_03_transport()
        )
        .is_err()
    );
    assert!(
        KrylovTransportImexLinear::new(
            8193,
            true,
            apply_l.clone(),
            KrylovTransportConfig::candidate_03_transport()
        )
        .is_err()
    );

    // Zero-dimension bypass: carried_bytes == 0, refreshes == 0, gmres_bypass_calls > 0
    let mut bypass = KrylovTransportImexLinear::new(
        n,
        true,
        apply_l.clone(),
        KrylovTransportConfig::candidate_06_bypass(),
    )
    .expect("bypass");
    let mut transport = KrylovTransportImexLinear::new(
        n,
        true,
        apply_l.clone(),
        KrylovTransportConfig::candidate_03_transport(),
    )
    .expect("transport");

    // Singular / negative shift refusal
    let mut c_err = WorkCounters::default();
    assert!(bypass.prepare_shifted(0.0, -1.0, &mut c_err).is_err());
    assert!(
        transport
            .prepare_shifted(0.0, f64::NAN, &mut c_err)
            .is_err()
    );

    let prob = ImexSplitProblem::new(
        "rd32",
        n,
        true,
        Arc::new(|_, y, out| {
            for (o, &yi) in out.iter_mut().zip(y) {
                *o = 1.5 * yi * (1.0 - yi);
            }
            Ok(())
        }),
    )
    .expect("prob");
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.6 + 0.15 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).sin())
        .collect();
    let sched = OutputSchedule::new((0..=10).map(|k| 0.2 * k as f64 / 10.0).collect()).expect("s");
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1e-3,
        max_attempts: 2000,
        ..Default::default()
    };

    let mut ws_b = ImexRosenbrockWorkspace::new(n).expect("ws_b");
    let cfg_06 = imex_config_for_inner_fraction(0.2).expect("cfg_06");
    let (res_b, _) = ws_b
        .integrate_sampled_dense_observed(
            &prob,
            &mut bypass,
            (0.0, 0.2),
            &y0,
            &adaptive,
            &sched,
            &cfg_06,
        )
        .expect("bypass run");
    assert!(res_b.observed.success);
    let sb = bypass.stats();
    assert_eq!(sb.recycle_dimension, 0);
    assert_eq!(sb.carried_bytes, 0);
    assert_eq!(sb.carried_rank, 0);
    assert_eq!(sb.refreshes, 0);
    assert!(sb.gmres_bypass_calls > 0);

    let mut ws_t = ImexRosenbrockWorkspace::new(n).expect("ws_t");
    let cfg_03 = imex_config_for_inner_fraction(0.1).expect("cfg_03");
    let (res_t, _) = ws_t
        .integrate_sampled_dense_observed(
            &prob,
            &mut transport,
            (0.0, 0.2),
            &y0,
            &adaptive,
            &sched,
            &cfg_03,
        )
        .expect("transport run");
    assert!(res_t.observed.success);
    let st = transport.stats();
    assert_eq!(st.recycle_dimension, 2);
    assert!(st.carried_rank > 0 && st.carried_rank <= 2);
    assert!(st.carried_bytes > 0);
    assert!(st.refreshes > 0);
    assert!(st.live_residual_checks > 0);
    assert!(
        rel_l2(
            res_b.observed.y.last().expect("b"),
            res_t.observed.y.last().expect("t")
        ) < 5e-5,
        "bypass and transport solutions diverged"
    );

    // Stale-operator negative control: secretly mutating L without invalidation must be caught by live residual check
    let mutated = Arc::new(AtomicBool::new(false));
    let mut_flag = mutated.clone();
    let sneaky_l = Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
        let scale = if mut_flag.load(Ordering::SeqCst) {
            5.0 * rate
        } else {
            rate
        };
        for i in 0..n {
            out[i] = scale * (x[(i + n - 1) % n] - 2.0 * x[i] + x[(i + 1) % n]);
        }
        Ok(())
    });
    let mut guarded = KrylovTransportImexLinear::new(
        n,
        true,
        sneaky_l,
        KrylovTransportConfig::candidate_03_transport(),
    )
    .expect("guarded");
    let mut wc = WorkCounters::default();
    let rhs: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.31).sin()).collect();
    let mut u = vec![0.0; n];
    guarded.prepare_shifted(0.0, 0.005, &mut wc).expect("prep1");
    guarded
        .solve_shifted_into(&rhs, &mut u, 1e-10, &mut wc)
        .expect("solve1");
    // Now mutate underlying L without calling invalidate_operator_epoch!
    mutated.store(true, Ordering::SeqCst);
    guarded.prepare_shifted(0.0, 0.006, &mut wc).expect("prep2");
    guarded
        .solve_shifted_into(&rhs, &mut u, 1e-10, &mut wc)
        .expect("solve2 recovers via live residual mismatch detection");
    assert!(
        guarded.stats().live_residual_mismatches > 0,
        "live residual check must detect un-invalidated mutated operator L"
    );

    // Tight true-residual soundness check (tol = 1e-11 << 1e-9) across multiple stages & shifts,
    // plus reset_stats() preserving carried basis and WorkCounters.recycle_* accounting.
    let mut strict_t = KrylovTransportImexLinear::new(
        n,
        true,
        apply_l.clone(),
        KrylovTransportConfig::candidate_03_transport(),
    )
    .expect("strict_t");
    let mut wc_strict = WorkCounters::default();
    let mut u_strict = vec![0.0; n];
    let mut lu_buf = vec![0.0; n];
    for (s_idx, shift) in [0.004_f64, 0.0055, 0.007].iter().enumerate() {
        strict_t
            .prepare_shifted(0.0, *shift, &mut wc_strict)
            .expect("prep strict");
        for stage in 0..5 {
            let b: Vec<f64> = (0..n)
                .map(|i| {
                    ((i as f64) * 0.27 + (stage as f64) * 0.4 + (s_idx as f64) * 0.1).sin()
                        + 0.3 * ((i as f64) * 0.13).cos()
                })
                .collect();
            let tol = 1e-11;
            strict_t
                .solve_shifted_into(&b, &mut u_strict, tol, &mut wc_strict)
                .expect("strict solve");
            (apply_l)(0.0, &u_strict, &mut lu_buf).expect("apply_l");
            let mut r_sq = 0.0;
            for i in 0..n {
                let r = b[i] - (u_strict[i] - shift * lu_buf[i]);
                r_sq += r * r;
            }
            let true_res = r_sq.sqrt();
            assert!(
                true_res <= tol * 1.01,
                "KT-03 violated live true residual at shift={shift} stage={stage}: {true_res:.3e} > {tol:.3e}"
            );
        }
    }
    assert!(wc_strict.recycle_updates > 0);
    assert!(wc_strict.recycle_refresh_matvecs > 0);
    assert!(wc_strict.recycle_projection_calls > 0);
    let rank_before_reset = strict_t.stats().carried_rank;
    strict_t.reset_stats();
    let after_reset = strict_t.stats();
    assert_eq!(after_reset.prepares, 0);
    assert_eq!(after_reset.transport_solves, 0);
    assert_eq!(after_reset.carried_rank, rank_before_reset);
}
