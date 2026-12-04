//! Contract verification suite (`VG-2`, `VG-3`, module-port witnesses, negative controls)
//! for VIGILODE-EVO-v1.0 wave05 (`CAUSAL_CHART` CC-02, `DENSE_DEFECT` DD-04, `GOAL_CONSTRAINT` GC-06).

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use rodas5p_core::{CoreError, CoreResult, sparse_direct::SparseLuPath};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexSplitProblem, OdeProblem, SparseDirectImexLinear, SparseLinearPart,
    stage_clients::{SparseLuStageClient, assembly::SparsityPattern as ClientPattern},
};
use vigilode::{
    ExponentialCofactor,
    evo_wave05::{
        CausalAffineChartConfig, CausalAffineChartWorkspace, DenseDefectQuinticConfig,
        DenseDefectQuinticRunner, EVO_W5_CC_02_DRIVER_ID, EVO_W5_CC_SEED_DRIVER_ID,
        EVO_W5_DD_04_DRIVER_ID, EVO_W5_DD_SEED_DRIVER_ID, EVO_W5_GC_06_DRIVER_ID,
        EVO_W5_GC_SEED_DRIVER_ID, GoalConstraintDiscreteStageConfig,
        GoalConstraintDiscreteStageWorkspace, QuinticLiftBasis, verify_declared_invariant_witness,
        verify_observable_nullspace_and_laguerre_witness, verify_spatial_adjoint_witness,
    },
};

fn rel_l2(a: &[f64], b: &[f64]) -> f64 {
    let mut num = 0.0;
    let mut den = 0.0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let d = x - y;
        num += d * d;
        den += y * y;
    }
    num.sqrt() / den.sqrt().max(1.0)
}

fn non_nodal_times(t0: f64, tf: f64) -> Vec<f64> {
    let mut ts = Vec::with_capacity(12);
    ts.push(t0);
    for k in 0..10 {
        ts.push(t0 + (tf - t0) * ((k as f64) + 0.371) / 10.0);
    }
    ts.push(tf);
    ts
}

fn build_2x2_split(
    name: &str,
    l: [[f64; 2]; 2],
    a: [[f64; 2]; 2],
    q: [f64; 2],
) -> (SparseLinearPart, ImexSplitProblem, OdeProblem, Vec<f64>) {
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let gpp_fn = |t: f64| [-1.8 * (3.0 * t).sin(), -0.4 * (2.0 * t).cos()];
    let mv = |m: [[f64; 2]; 2], x: &[f64]| {
        [
            m[0][0] * x[0] + m[0][1] * x[1],
            m[1][0] * x[0] + m[1][1] * x[1],
        ]
    };
    let lp = SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![l[0][0], l[1][0], l[0][1], l[1][1]],
    )
    .expect("2x2 sparse linear part");
    let rhs_n = Arc::new(
        move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            let gt = g_fn(t);
            let gd = gp_fn(t);
            let lg = mv(l, &gt);
            let e = [y[0] - gt[0], y[1] - gt[1]];
            let ae = mv(a, &e);
            for i in 0..2 {
                out[i] = gd[i] - lg[i] + ae[i] + q[i] * e[i] * e[i];
            }
            Ok(())
        },
    );
    let rhs_n_clone = rhs_n.clone();
    let rhs_full = Arc::new(
        move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            rhs_n_clone(t, y, out)?;
            let ly = mv(l, y);
            out[0] += ly[0];
            out[1] += ly[1];
            Ok(())
        },
    );
    let jvp_full = Arc::new(
        move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            let lv = mv(l, v);
            let av = mv(a, v);
            let gt = g_fn(t);
            for i in 0..2 {
                out[i] = lv[i] + av[i] + 2.0 * q[i] * (y[i] - gt[i]) * v[i];
            }
            Ok(())
        },
    );
    let ft_fn = Arc::new(
        move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            let gt = g_fn(t);
            let gd = gp_fn(t);
            let gdd = gpp_fn(t);
            let lg = mv(l, &gd);
            let ag = mv(a, &gd);
            for i in 0..2 {
                out[i] = gdd[i] - lg[i] - ag[i] - 2.0 * q[i] * (y[i] - gt[i]) * gd[i];
            }
            Ok(())
        },
    );
    let imex = ImexSplitProblem::new(name, 2, false, rhs_n).expect("imex split");
    let full = OdeProblem::new(
        name,
        2,
        rhs_full,
        None,
        None,
        Some(jvp_full),
        Some(ft_fn),
        false,
        None,
        None,
    )
    .expect("full ode");
    (lp, imex, full, g_fn(0.0).to_vec())
}

#[test]
fn c5_causal_affine_chart_cc02_order_stiff_gain_subnormal_and_cofactor_ablation() {
    let g_exact = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let times = non_nodal_times(0.0, 1.0);

    // 1. Nonstiff noncommuting nonlinear nonautonomous order (NL2) using fixed-step adaptive cap
    let (lp_nl2, imex_nl2, _, y0_nl2) = build_2x2_split(
        "NL2",
        [[-4.0, 1.0], [0.4, -6.0]],
        [[-1.0, 0.4], [0.7, -2.0]],
        [0.1, -0.08],
    );
    let mut nl2_end_errs = Vec::new();
    for &h in &[1.0 / 16.0, 1.0 / 32.0, 1.0 / 64.0] {
        let mut lin =
            SparseDirectImexLinear::new(&lp_nl2, SparseLuPath::FlopThreshold).expect("sparse imex");
        let mut ws =
            CausalAffineChartWorkspace::new(2, CausalAffineChartConfig::candidate_02_affine())
                .expect("cc-02 ws");
        let cfg = AdaptiveStepConfig {
            rtol: 1.0,
            atol: 1.0,
            initial_step: h,
            min_step: h * 0.5,
            max_step: h,
            max_attempts: 4096,
            ..AdaptiveStepConfig::default()
        };
        let (res, samples) = ws
            .integrate_sampled_observed(&imex_nl2, &mut lin, (0.0, 1.0), &y0_nl2, &times, &cfg)
            .expect("cc-02 NL2 run");
        assert_eq!(res.driver, EVO_W5_CC_02_DRIVER_ID);
        assert!(res.partial.is_none());
        assert_eq!(samples.len(), times.len());
        assert!(res.stats.max_chart_lift_roundoff_bound.is_finite());
        assert!(res.stats.max_chart_lift_roundoff_bound > 0.0);
        nl2_end_errs.push(rel_l2(&res.final_state, &g_exact(1.0)));
    }
    let ord1 = (nl2_end_errs[0] / nl2_end_errs[1]).log2();
    let ord2 = (nl2_end_errs[1] / nl2_end_errs[2]).log2();
    assert!(
        ord1 >= 3.85 && ord2 >= 3.85,
        "CC-02 NL2 nonstiff order below 3.85: ord1={ord1:.3}, ord2={ord2:.3}"
    );

    // 2. Stiff PR2 gain & matvec savings vs CC-seed (2 apply_l/step vs 6 apply_l/step)
    let (lp_pr, imex_pr, _, y0_pr) = build_2x2_split(
        "PR2-STIFF",
        [[-4000.0, 20.0], [0.0, -16000.0]],
        [[-1.0, 0.4], [0.7, -2.0]],
        [0.1, -0.08],
    );
    let h_pr = 1.0 / 64.0;
    let pr_cfg = AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0,
        initial_step: h_pr,
        min_step: h_pr * 0.5,
        max_step: h_pr,
        max_attempts: 4096,
        ..AdaptiveStepConfig::default()
    };
    let mut lin_seed =
        SparseDirectImexLinear::new(&lp_pr, SparseLuPath::FlopThreshold).expect("sparse seed");
    let mut ws_seed = CausalAffineChartWorkspace::new(2, CausalAffineChartConfig::seed_identity())
        .expect("cc-seed ws");
    let (res_seed, samp_seed) = ws_seed
        .integrate_sampled_observed(&imex_pr, &mut lin_seed, (0.0, 1.0), &y0_pr, &times, &pr_cfg)
        .expect("cc-seed PR2");
    assert_eq!(res_seed.driver, EVO_W5_CC_SEED_DRIVER_ID);

    let mut lin_cc02 =
        SparseDirectImexLinear::new(&lp_pr, SparseLuPath::FlopThreshold).expect("sparse cc02");
    let mut ws_cc02 =
        CausalAffineChartWorkspace::new(2, CausalAffineChartConfig::candidate_02_affine())
            .expect("cc-02 ws");
    let (res_cc02, samp_cc02) = ws_cc02
        .integrate_sampled_observed(&imex_pr, &mut lin_cc02, (0.0, 1.0), &y0_pr, &times, &pr_cfg)
        .expect("cc-02 PR2");

    let seed_end_err = rel_l2(&res_seed.final_state, &g_exact(1.0));
    let cc02_end_err = rel_l2(&res_cc02.final_state, &g_exact(1.0));
    let seed_dense_err = times
        .iter()
        .zip(samp_seed.iter())
        .map(|(&t, s)| rel_l2(s, &g_exact(t)))
        .fold(0.0_f64, f64::max);
    let cc02_dense_err = times
        .iter()
        .zip(samp_cc02.iter())
        .map(|(&t, s)| rel_l2(s, &g_exact(t)))
        .fold(0.0_f64, f64::max);
    assert!(
        seed_end_err / cc02_end_err >= 25.0,
        "CC-02 stiff PR2 endpoint gain < 25x: seed={seed_end_err:.3e}, cc02={cc02_end_err:.3e}"
    );
    assert!(
        seed_dense_err / cc02_dense_err >= 20.0,
        "CC-02 stiff PR2 dense gain < 20x: seed={seed_dense_err:.3e}, cc02={cc02_dense_err:.3e}"
    );
    assert!(
        res_cc02.counters.linear_matvecs < res_seed.counters.linear_matvecs / 2,
        "CC-02 must use <= 2 apply_l/step vs 6 for CC-seed: cc02={}, seed={}",
        res_cc02.counters.linear_matvecs,
        res_seed.counters.linear_matvecs
    );
    assert!(res_cc02.stats.reuse_slope_steps >= 60);

    // 3. Subnormal step h = 1e-310 finiteness & L-stability R(-1e12)
    let lp_1d = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-1.0e12]).expect("1d");
    let imex_1d = ImexSplitProblem::new(
        "L-STAB",
        1,
        true,
        Arc::new(|_t, _y, out| {
            out[0] = 0.0;
            Ok(())
        }),
    )
    .expect("1d imex");
    let mut lin_1d =
        SparseDirectImexLinear::new(&lp_1d, SparseLuPath::FlopThreshold).expect("lin 1d");
    let mut ws_1d =
        CausalAffineChartWorkspace::new(1, CausalAffineChartConfig::candidate_02_affine())
            .expect("ws 1d");
    let cfg_1d = AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0,
        initial_step: 1.0,
        min_step: 1.0e-315,
        max_step: 1.0,
        max_attempts: 16,
        ..AdaptiveStepConfig::default()
    };
    let (res_lstab, _) = ws_1d
        .integrate_sampled_observed(
            &imex_1d,
            &mut lin_1d,
            (0.0, 1.0),
            &[1.0],
            &[0.0, 1.0],
            &cfg_1d,
        )
        .expect("L-stab");
    assert!(
        res_lstab.final_state[0].abs() < 1.0e-10,
        "CC-02 L-stability failed: R(-1e12) = {:.3e}",
        res_lstab.final_state[0]
    );
    let lp_sub = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-10.0]).expect("sub");
    let mut lin_sub =
        SparseDirectImexLinear::new(&lp_sub, SparseLuPath::FlopThreshold).expect("lin sub");
    let (res_sub, _) = ws_1d
        .integrate_sampled_observed(
            &imex_1d,
            &mut lin_sub,
            (0.0, 1.0e-310),
            &[1.0],
            &[0.0, 1.0e-310],
            &AdaptiveStepConfig {
                rtol: 1.0e-4,
                atol: 1.0e-10,
                initial_step: 1.0e-310,
                min_step: 1.0e-315,
                max_step: 1.0e-305,
                max_attempts: 8,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("subnormal step");
    assert!(res_sub.final_state[0].is_finite());

    // 4. Declared ExponentialCofactor module-on/off equivalence on slow+carrier problem
    // y' = -2 y + 3 * exp(-5 t) -> slow variable reduced by ExponentialCofactor(0, 1, 5, 3)
    let cof = ExponentialCofactor::new(0.0, 1.0, 5.0, 3.0).expect("valid cofactor");
    let lp_c = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-2.0]).expect("cof lp");
    let imex_c = ImexSplitProblem::new(
        "COF",
        1,
        false,
        Arc::new(|t, _y, out| {
            out[0] = 3.0 * (-5.0 * t).exp();
            Ok(())
        }),
    )
    .expect("cof imex");
    let mut lin_c1 =
        SparseDirectImexLinear::new(&lp_c, SparseLuPath::FlopThreshold).expect("lin c1");
    let mut ws_c1 = CausalAffineChartWorkspace::new(
        1,
        CausalAffineChartConfig::candidate_02_with_cofactor(cof, 0),
    )
    .expect("ws cof");
    let cfg_c = AdaptiveStepConfig {
        rtol: 1.0e-7,
        atol: 1.0e-10,
        initial_step: 0.05,
        ..AdaptiveStepConfig::default()
    };
    let (res_cof, _) = ws_c1
        .integrate_sampled_observed(&imex_c, &mut lin_c1, (0.0, 1.0), &[1.0], &times, &cfg_c)
        .expect("cofactor run");
    assert!(res_cof.stats.cofactor_active);
    // Exact solution: y(t) = 2 exp(-2 t) - exp(-5 t)
    let y_exact_cof = 2.0 * (-2.0_f64).exp() - (-5.0_f64).exp();
    assert!(
        (res_cof.final_state[0] - y_exact_cof).abs() < 1.0e-6,
        "cofactor run error too large: got {}, expected {}",
        res_cof.final_state[0],
        y_exact_cof
    );

    // 5. General 2D 4x4 sparse operator support (succeeds where W4 SP-03 refused 2D)
    let nx = 4_usize;
    let n2d = nx * nx;
    let mut col_ptr = Vec::with_capacity(n2d + 1);
    let mut row_idx = Vec::new();
    let mut vals = Vec::new();
    col_ptr.push(0);
    for col in 0..n2d {
        let cx = col % nx;
        let cy = col / nx;
        let mut entries = vec![
            (col, -200.0),
            (cy * nx + (cx + 1) % nx, 50.0),
            (cy * nx + (cx + nx - 1) % nx, 50.0),
            (((cy + 1) % nx) * nx + cx, 50.0),
            (((cy + nx - 1) % nx) * nx + cx, 50.0),
        ];
        entries.sort_by_key(|&(r, _)| r);
        for (r, v) in entries {
            if let Some(last) = row_idx.last().copied()
                && row_idx.len() > *col_ptr.last().unwrap()
                && last == r
            {
                *vals.last_mut().unwrap() += v;
            } else {
                row_idx.push(r);
                vals.push(v);
            }
        }
        col_ptr.push(row_idx.len());
    }
    let lp_2d = SparseLinearPart::new(n2d, n2d, col_ptr, row_idx, vals).expect("2d lp");
    let imex_2d = ImexSplitProblem::new(
        "2D-PDE",
        n2d,
        false,
        Arc::new(|t, y, out| {
            for (o, &yi) in out.iter_mut().zip(y.iter()) {
                *o = 0.2 * (t + yi).sin();
            }
            Ok(())
        }),
    )
    .expect("2d imex");
    let y0_2d: Vec<f64> = (0..n2d).map(|k| 0.5 + 0.05 * (k as f64)).collect();
    let mut lin_2d =
        SparseDirectImexLinear::new(&lp_2d, SparseLuPath::FlopThreshold).expect("2d lin");
    let mut ws_2d =
        CausalAffineChartWorkspace::new(n2d, CausalAffineChartConfig::candidate_02_affine())
            .expect("2d ws");
    let (res_2d, samp_2d) = ws_2d
        .integrate_sampled_observed(
            &imex_2d,
            &mut lin_2d,
            (0.0, 0.2),
            &y0_2d,
            &[0.0, 0.1, 0.2],
            &cfg_c,
        )
        .expect("2d cc-02 run");
    assert!(res_2d.partial.is_none());
    assert_eq!(samp_2d.len(), 3);
}

#[test]
fn c5_dense_defect_quintic_dd04_stiff_order4_lift_obstruction_and_lazy_probe() {
    let basis = QuinticLiftBasis::from_rodas5p().expect("quintic basis");
    assert!(
        (basis.s4_half - (-2.731296444868276e-4)).abs() < 1.0e-12,
        "S4(1/2) mismatch: {}",
        basis.s4_half
    );
    assert!(
        basis.s4_half_interval.lo <= basis.s4_half && basis.s4_half <= basis.s4_half_interval.hi
    );
    assert!((basis.q_stiff(0.0)).abs() < 1.0e-15);
    assert!((basis.q_stiff(1.0)).abs() < 1.0e-15);
    assert!((basis.q_stiff(0.5) - (-1.0)).abs() < 1.0e-14);
    assert!(QuinticLiftBasis::b5(0.0).abs() < 1.0e-15);
    assert!(QuinticLiftBasis::b5(0.5).abs() < 1.0e-15);
    assert!(QuinticLiftBasis::b5(1.0).abs() < 1.0e-15);

    // Stiff Prothero-Robinson: y' = -1e5 (y - g(t)) + g'(t)
    let lam = -1.0e5_f64;
    let g = |t: f64| (2.0 * t).sin() + 0.4 * (3.0 * t).cos() + 0.1 * t.powi(4);
    let gp = |t: f64| 2.0 * (2.0 * t).cos() - 1.2 * (3.0 * t).sin() + 0.4 * t.powi(3);
    let gpp = |t: f64| -4.0 * (2.0 * t).sin() - 3.6 * (3.0 * t).cos() + 1.2 * t * t;
    let problem = OdeProblem::new(
        "STIFF-PR-DD04",
        1,
        Arc::new(move |t, y, out| {
            out[0] = lam * (y[0] - g(t)) + gp(t);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, out| {
            out[0] = lam * v[0];
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            out[0] = -lam * gp(t) + gpp(t);
            Ok(())
        })),
        false,
        None,
        None,
    )
    .expect("pr ode");
    let pat = ClientPattern::from_rows(1, &[vec![0]]).expect("1x1 pat");

    let mut errs_seed = Vec::new();
    let mut errs_dd04 = Vec::new();
    for &h in &[0.1, 0.05, 0.025] {
        let times = vec![0.2, 0.2 + 0.371 * h, 0.2 + 0.5 * h, 0.2 + 0.73 * h, 0.2 + h];
        let cfg = AdaptiveStepConfig {
            rtol: 1.0,
            atol: 1.0,
            initial_step: h,
            min_step: h * 0.5,
            max_step: h,
            max_attempts: 64,
            ..AdaptiveStepConfig::default()
        };
        let mut r_seed = DenseDefectQuinticRunner::new(
            1,
            Box::new(SparseLuStageClient::with_path(&pat, SparseLuPath::FlopThreshold).unwrap()),
        )
        .expect("seed runner");
        let (res_s, samp_s) = r_seed
            .integrate_sampled_observed(
                &problem,
                (0.2, 0.2 + h),
                &[g(0.2)],
                &times,
                &cfg,
                DenseDefectQuinticConfig::seed_quartic_midpoint(),
            )
            .expect("dd-seed");
        assert_eq!(res_s.driver, EVO_W5_DD_SEED_DRIVER_ID);
        assert_eq!(res_s.stats.lazy_quintic_second_solves, 0);

        let mut r_dd04 = DenseDefectQuinticRunner::new(
            1,
            Box::new(SparseLuStageClient::with_path(&pat, SparseLuPath::FlopThreshold).unwrap()),
        )
        .expect("dd04 runner");
        let (res_4, samp_4) = r_dd04
            .integrate_sampled_observed(
                &problem,
                (0.2, 0.2 + h),
                &[g(0.2)],
                &times,
                &cfg,
                DenseDefectQuinticConfig::candidate_04_quintic_midpoint(),
            )
            .expect("dd-04");
        assert_eq!(res_4.driver, EVO_W5_DD_04_DRIVER_ID);
        assert_eq!(res_4.stats.retained_segments, 0);
        assert!(res_4.stats.lazy_quintic_second_solves >= 1);
        assert!(
            res_4.stats.max_quintic_lift_bound.is_finite()
                && res_4.stats.max_quintic_lift_bound > 0.0
        );
        // Exact endpoint invariance p_5(1) == p_4(1)
        assert_eq!(samp_4[4][0].to_bits(), samp_s[4][0].to_bits());

        let es = (1..4)
            .map(|k| (samp_s[k][0] - g(times[k])).abs())
            .fold(0.0_f64, f64::max);
        let e4 = (1..4)
            .map(|k| (samp_4[k][0] - g(times[k])).abs())
            .fold(0.0_f64, f64::max);
        errs_seed.push(es);
        errs_dd04.push(e4);
    }
    let ord_seed = (errs_seed[0] / errs_seed[1]).log2();
    let ord_dd04 = (errs_dd04[0] / errs_dd04[1]).log2();
    assert!(
        ord_seed < 4.15 && ord_dd04 >= 4.75,
        "DD-04 failed stiff dense order lift: seed={ord_seed:.3}, dd04={ord_dd04:.3}"
    );
    assert!(
        errs_seed[1] / errs_dd04[1] >= 15.0,
        "DD-04 stiff interior gain < 15x: seed={:.3e}, dd04={:.3e}",
        errs_seed[1],
        errs_dd04[1]
    );

    // Lazy zero extra backsolve when requested_times has NO interior points (only [t0, tf])
    let mut r_lazy = DenseDefectQuinticRunner::new(
        1,
        Box::new(SparseLuStageClient::with_path(&pat, SparseLuPath::FlopThreshold).unwrap()),
    )
    .expect("lazy runner");
    let (res_lazy, _) = r_lazy
        .integrate_sampled_observed(
            &problem,
            (0.2, 0.3),
            &[g(0.2)],
            &[0.2, 0.3],
            &AdaptiveStepConfig {
                rtol: 1.0e-4,
                atol: 1.0e-7,
                initial_step: 0.025,
                max_step: 0.025,
                ..AdaptiveStepConfig::default()
            },
            DenseDefectQuinticConfig::candidate_04_quintic_midpoint(),
        )
        .expect("lazy endpoint-only");
    assert_eq!(res_lazy.stats.lazy_quintic_second_solves, 0);
    assert!(res_lazy.stats.lazy_quintic_skipped_steps >= 4);

    // Negative control: filter_w == false MUST be refused
    let bad_cfg = DenseDefectQuinticConfig {
        filter_w: false,
        ..DenseDefectQuinticConfig::candidate_04_quintic_midpoint()
    };
    let err = r_lazy.integrate_sampled_observed(
        &problem,
        (0.2, 0.3),
        &[g(0.2)],
        &[0.2, 0.3],
        &AdaptiveStepConfig::default(),
        bad_cfg,
    );
    assert!(matches!(err, Err(CoreError::InvalidInput(_))));
}

#[test]
fn c5_goal_constraint_gc06_discrete_stage_dual_budget_jvp_savings_and_parity() {
    // 1. Noncommuting nonautonomous convergence >= 4.6 on NL2 (JVP-only, jacobian_builds == 0)
    let (_, _, full_nl2, y0_nl2) = build_2x2_split(
        "NL2-GC",
        [[-4.0, 1.0], [0.4, -6.0]],
        [[-1.0, 0.4], [0.7, -2.0]],
        [0.1, -0.08],
    );
    let g_exact = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let times = non_nodal_times(0.0, 1.0);
    let mut errs = Vec::new();
    for &h in &[1.0 / 8.0, 1.0 / 16.0, 1.0 / 32.0] {
        let mut ws = GoalConstraintDiscreteStageWorkspace::new(
            2,
            GoalConstraintDiscreteStageConfig::candidate_06_discrete_stage(),
        )
        .expect("gc-06 ws");
        let cfg = AdaptiveStepConfig {
            rtol: 1.0e-5,
            atol: 1.0e-8,
            initial_step: h,
            min_step: h * 0.5,
            max_step: h,
            max_attempts: 4096,
            ..AdaptiveStepConfig::default()
        };
        let (res, _) = ws
            .integrate_sampled_observed(&full_nl2, (0.0, 1.0), &y0_nl2, &times, &cfg)
            .expect("gc-06 NL2");
        assert!(
            res.partial.is_none(),
            "GC-06 NL2 stopped early at h={h}: {:?}",
            res.partial
        );
        assert_eq!(res.driver, EVO_W5_GC_06_DRIVER_ID);
        assert_eq!(res.counters.jacobian_builds, 0);
        errs.push(rel_l2(&res.final_state, &g_exact(1.0)));
    }
    let ord = (errs[0] / errs[1]).log2();
    assert!(
        ord >= 4.6,
        "GC-06 NL2 order < 4.6: {ord:.3} (errs={errs:?})"
    );

    // 2. Stiff 1D reaction-diffusion (N=48): strict JVP reduction vs GC-seed at matching trajectory accuracy
    let n = 48_usize;
    let dx = 1.0 / ((n + 1) as f64);
    let inv_dx2 = 0.02 / (dx * dx);
    let xs: Vec<f64> = (1..=n).map(|i| (i as f64) * dx).collect();
    let y0: Vec<f64> = xs
        .iter()
        .map(|&x| (std::f64::consts::PI * x).sin() + 0.25 * (3.0 * std::f64::consts::PI * x).sin())
        .collect();
    let xs_rhs = xs.clone();
    let xs_ft = xs.clone();
    let pde = OdeProblem::new(
        "STIFF-RD-48",
        n,
        Arc::new(move |t, y, out| {
            for i in 0..n {
                let left = if i == 0 { 0.0 } else { y[i - 1] };
                let right = if i + 1 == n { 0.0 } else { y[i + 1] };
                let lap = inv_dx2 * (left - 2.0 * y[i] + right);
                out[i] = lap - 0.5 * y[i] * y[i]
                    + 0.2 * (2.0 * t).cos() * (std::f64::consts::PI * xs_rhs[i]).sin();
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, y, v, out| {
            for i in 0..n {
                let left = if i == 0 { 0.0 } else { v[i - 1] };
                let right = if i + 1 == n { 0.0 } else { v[i + 1] };
                out[i] = inv_dx2 * (left - 2.0 * v[i] + right) - y[i] * v[i];
            }
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            for i in 0..n {
                out[i] = -0.4 * (2.0 * t).sin() * (std::f64::consts::PI * xs_ft[i]).sin();
            }
            Ok(())
        })),
        false,
        None,
        None,
    )
    .expect("pde");
    let pde_times = non_nodal_times(0.0, 0.5);
    let pde_cfg = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-8,
        initial_step: 0.02,
        max_attempts: 2048,
        ..AdaptiveStepConfig::default()
    };

    let mut ws_seed = GoalConstraintDiscreteStageWorkspace::new(
        n,
        GoalConstraintDiscreteStageConfig::seed_uniform(),
    )
    .expect("gc-seed");
    let (res_seed, samp_seed) = ws_seed
        .integrate_sampled_observed(&pde, (0.0, 0.5), &y0, &pde_times, &pde_cfg)
        .expect("gc-seed run");
    assert_eq!(res_seed.driver, EVO_W5_GC_SEED_DRIVER_ID);
    assert_eq!(res_seed.counters.jacobian_builds, 0);

    let mut ws_gc06 = GoalConstraintDiscreteStageWorkspace::new(
        n,
        GoalConstraintDiscreteStageConfig::candidate_06_discrete_stage(),
    )
    .expect("gc-06");
    let (res_gc06, samp_gc06) = ws_gc06
        .integrate_sampled_observed(&pde, (0.0, 0.5), &y0, &pde_times, &pde_cfg)
        .expect("gc-06 run");
    assert_eq!(res_gc06.driver, EVO_W5_GC_06_DRIVER_ID);
    assert_eq!(res_gc06.counters.jacobian_builds, 0);
    assert!(res_gc06.stats.max_dual_transport_bound > 0.0);
    assert!(res_gc06.stats.max_dual_transport_bound.is_finite());
    assert!(
        res_gc06.counters.jvp_calls < res_seed.counters.jvp_calls,
        "GC-06 must strictly reduce jvp_calls vs GC-seed: gc06={}, seed={}",
        res_gc06.counters.jvp_calls,
        res_seed.counters.jvp_calls
    );
    let max_diff = samp_gc06
        .iter()
        .zip(samp_seed.iter())
        .map(|(a, b)| rel_l2(a, b))
        .fold(0.0_f64, f64::max);
    assert!(
        max_diff <= 1.0e-4,
        "GC-06 vs GC-seed trajectory divergence too large: {max_diff:.3e}"
    );
}

#[test]
fn c5_goal_constraint_module_ports_spatial_adjoint_invariant_and_observable_nullspace() {
    let sp = verify_spatial_adjoint_witness(16, 0.05).expect("spatial adjoint witness");
    assert!(
        sp.pairing_err < 1.0e-12,
        "transpose pairing error: {}",
        sp.pairing_err
    );
    assert!(sp.adjoint_actions > 0);
    assert!(sp.certified_goal_interval.lo <= sp.certified_goal_interval.hi);

    let inv = verify_declared_invariant_witness().expect("invariant contract witness");
    assert!(inv.conservative_admitted);
    assert!(inv.conservative_residual < 1.0e-12);
    assert!(inv.forced_nonconservative_refused);

    let obs = verify_observable_nullspace_and_laguerre_witness().expect("observable witness");
    assert_eq!(obs.unweighted_local_observable_err, 0.0);
    assert!(obs.propagated_observable_err > 0.9);
    assert!((obs.propagated_observable_err - obs.adjoint_detected_err).abs() < 1.0e-12);
    assert!(obs.frg_native_goal_certified);
    assert!(obs.laguerre_envelope_ops > 0);
}

#[test]
fn c6_transactional_rejection_short_span_large_epoch_and_retryable_classification() {
    // 1. Transactional rejection & speculative counter preservation + fatal/InvalidInput non-retry
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_cl = calls.clone();
    let lp = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-2.0]).expect("lp");
    let imex_retry = ImexSplitProblem::new(
        "RETRY-NONFINITE",
        1,
        true,
        Arc::new(move |_t, y, out| {
            let k = calls_cl.fetch_add(1, Ordering::Relaxed);
            if k == 2 {
                return Err(CoreError::NonFinite("injected retryable".into()));
            }
            out[0] = -0.5 * y[0];
            Ok(())
        }),
    )
    .expect("retry imex");
    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).expect("lin");
    let mut ws = CausalAffineChartWorkspace::new(1, CausalAffineChartConfig::candidate_02_affine())
        .expect("ws");
    let (res, _) = ws
        .integrate_sampled_observed(
            &imex_retry,
            &mut lin,
            (0.0, 0.2),
            &[1.0],
            &[0.0, 0.1, 0.2],
            &AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-9,
                initial_step: 0.1,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("should recover after retryable NonFinite");
    assert!(res.partial.is_none());
    assert!(res.stats.rejected_steps >= 1);
    assert!(res.counters.nonfinite_step_failures >= 1);

    // Fatal / InvalidInput must propagate immediately without silent retry
    let imex_invalid = ImexSplitProblem::new(
        "INVALID-NO-RETRY",
        1,
        true,
        Arc::new(|_t, _y, _out| {
            Err(CoreError::InvalidInput(
                "injected contract violation".into(),
            ))
        }),
    )
    .expect("invalid imex");
    let err = ws.integrate_sampled_observed(
        &imex_invalid,
        &mut lin,
        (0.0, 0.1),
        &[1.0],
        &[0.0, 0.1],
        &AdaptiveStepConfig::default(),
    );
    assert!(matches!(err, Err(CoreError::InvalidInput(_))));

    // 2. Short-span 0 < tf - t0 < min_step terminates cleanly without spin loop across CC-02 & GC-06
    let imex_ok = ImexSplitProblem::new(
        "SHORT-SPAN",
        1,
        true,
        Arc::new(|_t, y, out| {
            out[0] = -0.5 * y[0];
            Ok(())
        }),
    )
    .expect("ok imex");
    let short_cfg = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-12,
        initial_step: 1.0e-2,
        min_step: 1.0e-6,
        max_step: 1.0,
        max_attempts: 64,
        ..AdaptiveStepConfig::default()
    };
    let (res_short, _) = ws
        .integrate_sampled_observed(
            &imex_ok,
            &mut lin,
            (0.0, 1.0e-12),
            &[1.0],
            &[0.0, 1.0e-12],
            &short_cfg,
        )
        .expect("short span cc-02");
    assert!(res_short.partial.is_none());
    assert!(res_short.stats.attempts <= 2);

    // 3. Large-epoch t0 = 1e12 clock progress guard (t_next > t)
    let ode_epoch = OdeProblem::new(
        "EPOCH-1E12",
        1,
        Arc::new(|_t, y, out| {
            out[0] = -y[0];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(|_t, _y, v, out| {
            out[0] = -v[0];
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .expect("epoch ode");
    let mut gc_ws = GoalConstraintDiscreteStageWorkspace::new(
        1,
        GoalConstraintDiscreteStageConfig::candidate_06_discrete_stage(),
    )
    .expect("gc ws");
    let t0_big = 1.0e12_f64;
    let tf_big = t0_big + 1.0e-2;
    let (res_big, _) = gc_ws
        .integrate_sampled_observed(
            &ode_epoch,
            (t0_big, tf_big),
            &[1.0],
            &[t0_big, tf_big],
            &AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-10,
                initial_step: 1.0e-3,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("large epoch run");
    assert!(res_big.partial.is_none());
    assert_eq!(res_big.final_time, tf_big);
}

#[test]
fn c7_requested_times_validation_and_prepared_workspace_reset_hygiene() {
    let lp = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-2.0]).expect("lp");
    let imex = ImexSplitProblem::new(
        "REQ-TIMES",
        1,
        true,
        Arc::new(|_t, y, out| {
            out[0] = -0.1 * y[0];
            Ok(())
        }),
    )
    .expect("imex");
    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).expect("lin");
    let mut ws = CausalAffineChartWorkspace::new(1, CausalAffineChartConfig::candidate_02_affine())
        .expect("ws");

    // Must refuse requested_times that do not end at tf or are unsorted
    let bad_end = ws.integrate_sampled_observed(
        &imex,
        &mut lin,
        (0.0, 1.0),
        &[1.0],
        &[0.0, 0.5],
        &AdaptiveStepConfig::default(),
    );
    assert!(matches!(bad_end, Err(CoreError::InvalidInput(_))));
    let bad_unsorted = ws.integrate_sampled_observed(
        &imex,
        &mut lin,
        (0.0, 1.0),
        &[1.0],
        &[0.0, 0.7, 0.3, 1.0],
        &AdaptiveStepConfig::default(),
    );
    assert!(matches!(bad_unsorted, Err(CoreError::InvalidInput(_))));

    // Valid run sets prepared = true; reset_for_reuse clears prepared = false
    let _ = ws
        .integrate_sampled_observed(
            &imex,
            &mut lin,
            (0.0, 0.2),
            &[1.0],
            &[0.0, 0.1, 0.2],
            &AdaptiveStepConfig::default(),
        )
        .expect("valid run");
    assert!(ws.is_prepared());
    ws.reset_for_reuse();
    assert!(!ws.is_prepared());
}

#[test]
fn c9_regression_blockers_majors_and_minors() {
    use rodas5p_integrators::DriverStopReason;

    // 1. C9 B-1: Force GC-06 B_dual causal multi-stage fallback (dual_fallback_tightens >= 1)
    //    on stiff 48-dim reaction-diffusion PDE and verify accuracy + fail-closed rejection.
    let n = 48_usize;
    let dx = 1.0 / ((n + 1) as f64);
    let inv_dx2 = 0.02 / (dx * dx);
    let xs: Vec<f64> = (1..=n).map(|i| (i as f64) * dx).collect();
    let y0: Vec<f64> = xs
        .iter()
        .map(|&x| (std::f64::consts::PI * x).sin() + 0.25 * (3.0 * std::f64::consts::PI * x).sin())
        .collect();
    let xs_rhs = xs.clone();
    let xs_ft = xs.clone();
    let pde = OdeProblem::new(
        "C9-B1-STIFF-RD-48",
        n,
        Arc::new(move |t, y, out| {
            for i in 0..n {
                let left = if i == 0 { 0.0 } else { y[i - 1] };
                let right = if i + 1 == n { 0.0 } else { y[i + 1] };
                let lap = inv_dx2 * (left - 2.0 * y[i] + right);
                out[i] = lap - 0.5 * y[i] * y[i]
                    + 0.2 * (2.0 * t).cos() * (std::f64::consts::PI * xs_rhs[i]).sin();
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, y, v, out| {
            for i in 0..n {
                let left = if i == 0 { 0.0 } else { v[i - 1] };
                let right = if i + 1 == n { 0.0 } else { v[i + 1] };
                out[i] = inv_dx2 * (left - 2.0 * v[i] + right) - y[i] * v[i];
            }
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            for i in 0..n {
                out[i] = -0.4 * (2.0 * t).sin() * (std::f64::consts::PI * xs_ft[i]).sin();
            }
            Ok(())
        })),
        false,
        None,
        None,
    )
    .expect("c9 b1 pde");
    let pde_times = non_nodal_times(0.0, 0.3);
    let pde_cfg = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-8,
        initial_step: 0.02,
        max_attempts: 2048,
        ..AdaptiveStepConfig::default()
    };
    let mut ws_ref = GoalConstraintDiscreteStageWorkspace::new(
        n,
        GoalConstraintDiscreteStageConfig::seed_uniform(),
    )
    .expect("gc-seed ref");
    let (_res_ref, samp_ref) = ws_ref
        .integrate_sampled_observed(&pde, (0.0, 0.3), &y0, &pde_times, &pde_cfg)
        .expect("gc-seed ref run");

    let mut fb_cfg = GoalConstraintDiscreteStageConfig::candidate_06_discrete_stage();
    fb_cfg.dual_safety = 0.40;
    fb_cfg.dual_majorant_cap = 0.12;
    let mut ws_fb = GoalConstraintDiscreteStageWorkspace::new(n, fb_cfg).expect("gc-06 fb ws");
    let (res_fb, samp_fb) = ws_fb
        .integrate_sampled_observed(&pde, (0.0, 0.3), &y0, &pde_times, &pde_cfg)
        .expect("gc-06 causal fallback run");
    assert!(res_fb.partial.is_none());
    assert!(
        res_fb.stats.dual_fallback_tightens >= 1,
        "expected forced B_dual causal fallback to trigger, got {}",
        res_fb.stats.dual_fallback_tightens
    );
    let max_fb_diff = samp_fb
        .iter()
        .zip(samp_ref.iter())
        .map(|(a, b)| rel_l2(a, b))
        .fold(0.0_f64, f64::max);
    assert!(
        max_fb_diff < 1.0e-4,
        "B-1 causal multi-stage fallback diverged from reference: {max_fb_diff:.3e}"
    );

    // 2. C9 M-2 & M-3: ExponentialCofactor at t0 > initial_time, stiff rate=1e6,
    //    cofactor/component mismatch refusal, and DriverPartial.y physical consistency.
    let cof_offset = ExponentialCofactor::new(0.0, 1.0, 5.0, 3.0).expect("cof offset");
    let lp_c = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-2.0]).expect("cof lp");
    let imex_c = ImexSplitProblem::new(
        "C9-M2-OFFSET-COF",
        1,
        false,
        Arc::new(|t, _y, out| {
            out[0] = 3.0 * (-5.0 * t).exp();
            Ok(())
        }),
    )
    .expect("imex cof");
    let mut lin_c = SparseDirectImexLinear::new(&lp_c, SparseLuPath::FlopThreshold).expect("lin c");
    let mut ws_offset = CausalAffineChartWorkspace::new(
        1,
        CausalAffineChartConfig::candidate_02_with_cofactor(cof_offset, 0),
    )
    .expect("ws offset cof");
    // Exact y(t) = 2 exp(-2 t) - exp(-5 t)
    let y_at_05 = 2.0 * (-1.0_f64).exp() - (-2.5_f64).exp();
    let y_at_15 = 2.0 * (-3.0_f64).exp() - (-7.5_f64).exp();
    let (res_off, _) = ws_offset
        .integrate_sampled_observed(
            &imex_c,
            &mut lin_c,
            (0.5, 1.5),
            &[y_at_05],
            &[0.5, 1.0, 1.5],
            &AdaptiveStepConfig {
                rtol: 1.0e-7,
                atol: 1.0e-10,
                initial_step: 0.05,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("offset cofactor run");
    assert!(
        (res_off.final_state[0] - y_at_15).abs() < 1.0e-6,
        "M-2 t0 > initial_time cofactor error: got {}, expected {}",
        res_off.final_state[0],
        y_at_15
    );

    // Stiff carrier rate=1e6, coupling=1e6: y' = -y + 1e6 * exp(-1e6 * t), y(0)=1
    let rate_stiff = 1.0e6_f64;
    let cof_stiff = ExponentialCofactor::new(0.0, 1.0, rate_stiff, rate_stiff).expect("stiff cof");
    let lp_s = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-1.0]).expect("stiff lp");
    let imex_s = ImexSplitProblem::new(
        "C9-M2-STIFF-COF",
        1,
        false,
        Arc::new(move |t, _y, out| {
            out[0] = rate_stiff * (-rate_stiff * t).exp();
            Ok(())
        }),
    )
    .expect("imex stiff cof");
    let mut lin_s = SparseDirectImexLinear::new(&lp_s, SparseLuPath::FlopThreshold).expect("lin s");
    let mut ws_stiff = CausalAffineChartWorkspace::new(
        1,
        CausalAffineChartConfig::candidate_02_with_cofactor(cof_stiff, 0),
    )
    .expect("ws stiff cof");
    let tf_s = 0.2_f64;
    let y_exact_s = (-tf_s).exp()
        + (rate_stiff / (rate_stiff - 1.0)) * ((-tf_s).exp() - (-rate_stiff * tf_s).exp());
    let (res_stiff, _) = ws_stiff
        .integrate_sampled_observed(
            &imex_s,
            &mut lin_s,
            (0.0, tf_s),
            &[1.0],
            &[0.0, 0.1, tf_s],
            &AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-9,
                initial_step: 0.02,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("stiff rate=1e6 cofactor run");
    assert!(
        (res_stiff.final_state[0] - y_exact_s).abs() < 1.0e-4,
        "M-2 stiff rate=1e6 cofactor error: got {}, expected {}",
        res_stiff.final_state[0],
        y_exact_s
    );
    assert!(res_stiff.stats.max_chart_lift_roundoff_bound.is_finite());

    // M-3: mismatch refusal in CausalAffineChartWorkspace::new
    let mut bad_cof_cfg = CausalAffineChartConfig::candidate_02_affine();
    bad_cof_cfg.cofactor = Some(cof_offset);
    bad_cof_cfg.cofactor_component = None;
    assert!(matches!(
        CausalAffineChartWorkspace::new(1, bad_cof_cfg),
        Err(CoreError::InvalidInput(_))
    ));
    let mut bad_comp_cfg = CausalAffineChartConfig::candidate_02_affine();
    bad_comp_cfg.cofactor = None;
    bad_comp_cfg.cofactor_component = Some(0);
    assert!(matches!(
        CausalAffineChartWorkspace::new(1, bad_comp_cfg),
        Err(CoreError::InvalidInput(_))
    ));

    // M-3: early termination DriverPartial.y MUST hold physical state (not reduced w)
    let (res_partial, _) = ws_offset
        .integrate_sampled_observed(
            &imex_c,
            &mut lin_c,
            (0.0, 1.0),
            &[1.0],
            &[0.0, 1.0],
            &AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-9,
                initial_step: 0.05,
                max_step: 0.05,
                max_attempts: 1,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("partial cofactor run");
    let partial = res_partial
        .partial
        .expect("expected AttemptBudget early termination");
    assert_eq!(partial.reason, DriverStopReason::AttemptBudget);
    assert_eq!(
        partial.y[0].to_bits(),
        res_partial.final_state[0].to_bits(),
        "M-3 partial.y must match physical final_state bit-for-bit"
    );

    // 3. C9 M-5: DD-04 must refuse probe_weight != 0.5 when quintic lift is enabled
    let pat1 = ClientPattern::from_rows(1, &[vec![0]]).expect("1x1 pat");
    let mut r_dd = DenseDefectQuinticRunner::new(
        1,
        Box::new(SparseLuStageClient::with_path(&pat1, SparseLuPath::FlopThreshold).unwrap()),
    )
    .expect("dd runner");
    let ode1 = OdeProblem::new(
        "C9-M5-DD04",
        1,
        Arc::new(|_t, y, out| {
            out[0] = -10.0 * y[0];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(|_t, _y, v, out| {
            out[0] = -10.0 * v[0];
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .expect("ode1");
    let bad_weight_cfg = DenseDefectQuinticConfig {
        probe_weight: 1.0,
        ..DenseDefectQuinticConfig::candidate_04_quintic_midpoint()
    };
    assert!(matches!(
        r_dd.integrate_sampled_observed(
            &ode1,
            (0.0, 0.1),
            &[1.0],
            &[0.0, 0.1],
            &AdaptiveStepConfig::default(),
            bad_weight_cfg,
        ),
        Err(CoreError::InvalidInput(_))
    ));

    // 4. C9 MINOR-2: Ultra-short span (0.0, 1e-15) emits distinct y0 and y(tf)
    let lp_fast = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-1.0e12]).expect("lp fast");
    let imex_zero = ImexSplitProblem::new(
        "C9-MINOR2-SHORT",
        1,
        true,
        Arc::new(|_t, _y, out| {
            out[0] = 0.0;
            Ok(())
        }),
    )
    .expect("imex zero");
    let mut lin_fast =
        SparseDirectImexLinear::new(&lp_fast, SparseLuPath::FlopThreshold).expect("lin fast");
    let mut ws_short =
        CausalAffineChartWorkspace::new(1, CausalAffineChartConfig::candidate_02_affine())
            .expect("ws short");
    let (res_us, samp_us) = ws_short
        .integrate_sampled_observed(
            &imex_zero,
            &mut lin_fast,
            (0.0, 1.0e-15),
            &[1.0],
            &[0.0, 1.0e-15],
            &AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-12,
                initial_step: 1.0e-15,
                min_step: 1.0e-18,
                max_step: 1.0e-14,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("ultra-short span");
    assert!(res_us.partial.is_none());
    assert_eq!(samp_us[0][0], 1.0);
    assert_eq!(samp_us[1][0].to_bits(), res_us.final_state[0].to_bits());
    assert!(
        samp_us[1][0] < 1.0,
        "MINOR-2 ultra-short span tf was swallowed by tol0: {}",
        samp_us[1][0]
    );

    // 5. C9 MINOR-3: CoreError::FatalCallback terminates cleanly with DriverPartial
    let fatal_calls = Arc::new(AtomicUsize::new(0));
    let fc_cl = fatal_calls.clone();
    let imex_fatal = ImexSplitProblem::new(
        "C9-MINOR3-FATAL",
        1,
        true,
        Arc::new(move |_t, y, out| {
            let k = fc_cl.fetch_add(1, Ordering::Relaxed);
            if k >= 10 {
                return Err(CoreError::FatalCallback("injected wall cap".into()));
            }
            out[0] = -0.5 * y[0];
            Ok(())
        }),
    )
    .expect("imex fatal");
    let mut lin_f = SparseDirectImexLinear::new(&lp_c, SparseLuPath::FlopThreshold).expect("lin f");
    let (res_f, _) = ws_short
        .integrate_sampled_observed(
            &imex_fatal,
            &mut lin_f,
            (0.0, 1.0),
            &[1.0],
            &[0.0, 1.0],
            &AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-9,
                initial_step: 0.05,
                max_step: 0.05,
                ..AdaptiveStepConfig::default()
            },
        )
        .expect("FatalCallback must return Ok with DriverPartial");
    let pf = res_f
        .partial
        .expect("expected DriverPartial on FatalCallback");
    assert_eq!(pf.reason, DriverStopReason::FatalCallback);
    assert!(res_f.stats.accepted_steps >= 1);
    assert!(res_f.counters.rhs_calls >= 10);
}
