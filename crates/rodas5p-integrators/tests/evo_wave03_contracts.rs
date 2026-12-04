//! Contract & numerical regularity tests for VIGILODE-EVO-v1.0 wave03 (`DD-08`, `PS-03`, `RL-04`).
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use rodas5p_core::{CoreError, SparseLuPath, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexSplitProblem, OdeProblem, OutputSchedule, SparseDirectImexLinear,
    SparseLinearPart,
    evo_wave01::SplitTimeDerivativeFn,
    evo_wave02::{PhiSourceConfig, PhiSourceWorkspace},
    evo_wave03::{
        DenseDefectConfig, DenseDefectRunner, PhiSourceW3Config, PhiSourceW3Workspace,
        ResidualLiftW3Config, ResidualLiftW3Workspace, quartic_value_and_derivative_at,
    },
    stage_clients::{SparseLuStageClient, assembly::SparsityPattern},
};

fn l2_rel(a: &[f64], b: &[f64]) -> f64 {
    let mut num = 0.0;
    let mut den = 0.0;
    for (&x, &y) in a.iter().zip(b) {
        let d = x - y;
        num += d * d;
        den += y * y;
    }
    num.sqrt() / den.sqrt().max(1.0e-15)
}

fn dense_to_csc(n: usize, dense: &[f64]) -> SparseLinearPart {
    let mut col_ptr = vec![0usize];
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let v = dense[i * n + j];
            if v != 0.0 {
                row_idx.push(i);
                values.push(v);
            }
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

#[test]
fn dd08_quartic_derivative_midpoint_blind_bubble_and_non_certificate_witness() {
    // 1. Midpoint-blind bubble: p(theta) = theta^2 (1 - theta)^2 -> d0=0, d1=1, d2=-1, y0=y1=0
    let (v_half, dp_half) = quartic_value_and_derivative_at(0.0, 0.0, [0.0, 1.0, -1.0], 0.5, 1.0);
    assert!(
        (v_half - 1.0 / 16.0).abs() < 1e-15,
        "bubble v(1/2)={v_half}"
    );
    assert!(
        dp_half.abs() < 1e-15,
        "DD-seed midpoint defect must vanish: {dp_half}"
    );

    let (_v_13, dp_13) =
        quartic_value_and_derivative_at(0.0, 0.0, [0.0, 1.0, -1.0], 1.0 / 3.0, 1.0);
    let (_v_23, dp_23) =
        quartic_value_and_derivative_at(0.0, 0.0, [0.0, 1.0, -1.0], 2.0 / 3.0, 1.0);
    assert!((dp_13 - 4.0 / 27.0).abs() < 1e-15);
    assert!((dp_23 + 4.0 / 27.0).abs() < 1e-15);
    assert!(0.5 * dp_13.abs() > 1.0 / 16.0);

    // 2. Non-certificate quartic witness: q(theta)=(2/9)t-(13/18)t^2+t^3-(1/2)t^4
    // d0=2/9, d1=-1/2, d2=1/2 -> q(0)=q(1)=0, q'(1/3)=q'(1/2)=q'(2/3)=0, q(1/2)=7/288
    let qd = [2.0 / 9.0, -0.5, 0.5];
    let (qv_half, qdp_half) = quartic_value_and_derivative_at(0.0, 0.0, qd, 0.5, 1.0);
    let (_, qdp_13) = quartic_value_and_derivative_at(0.0, 0.0, qd, 1.0 / 3.0, 1.0);
    let (_, qdp_23) = quartic_value_and_derivative_at(0.0, 0.0, qd, 2.0 / 3.0, 1.0);
    assert!((qv_half - 7.0 / 288.0).abs() < 1e-15);
    assert!(qdp_half.abs() < 1e-14 && qdp_13.abs() < 1e-14 && qdp_23.abs() < 1e-14);

    // 3. Invalid config rejection (unfiltered rejected; out-of-range nodes rejected)
    let mut bad = DenseDefectConfig::seed_midpoint_w();
    bad.filter_w = false;
    assert!(bad.validate().is_err());
    assert!(
        DenseDefectConfig::candidate_08_two_node_w()
            .validate()
            .is_ok()
    );
    assert!(DenseDefectConfig::seed_midpoint_w().validate().is_ok());
    assert!(DenseDefectConfig::ablation_off().validate().is_ok());
}

#[test]
fn dd08_controls_stiff_prothero_robinson_dense_error_requested_storage_and_client_recovery() {
    // Stiff Prothero-Robinson: y' = lambda (y - sin(3 t)) + 3 cos(3 t), lambda = -1e5, y(0) = 0
    // Exact solution: y(t) = sin(3 t)
    let lambda = -1.0e5_f64;
    let problem = OdeProblem::new(
        "pr-dense-w3",
        1,
        Arc::new(move |t, y, out| {
            out[0] = lambda * (y[0] - (3.0 * t).sin()) + 3.0 * (3.0 * t).cos();
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, out| {
            out[0] = lambda * v[0];
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            out[0] = -3.0 * lambda * (3.0 * t).cos() - 9.0 * (3.0 * t).sin();
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();

    let pat = SparsityPattern::from_rows(1, &[vec![0]]).unwrap();
    let client = SparseLuStageClient::with_path(&pat, SparseLuPath::FlopThreshold).unwrap();
    let mut runner = DenseDefectRunner::new(1, Box::new(client)).unwrap();

    let times: Vec<f64> = (0..=40).map(|k| 1.0 * (k as f64) / 40.0).collect();
    let sched = OutputSchedule::new(times.clone()).unwrap();
    let adapt = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1e-2,
        max_attempts: 10_000,
        ..Default::default()
    };

    let res_off = runner
        .integrate_sampled_observed(
            &problem,
            (0.0, 1.0),
            &[0.0],
            &adapt,
            &DenseDefectConfig::ablation_off(),
            &sched,
        )
        .unwrap();
    assert!(res_off.observed.success);
    assert_eq!(res_off.stats.retained_segments, 0);
    assert_eq!(res_off.stats.probe_evaluations, 0);
    assert_eq!(res_off.observed.output_clipped_steps, 0);

    // Reuse SAME runner (client recovered intact!) for DD-seed and DD-08
    let res_seed = runner
        .integrate_sampled_observed(
            &problem,
            (0.0, 1.0),
            &[0.0],
            &adapt,
            &DenseDefectConfig::seed_midpoint_w(),
            &sched,
        )
        .unwrap();
    assert!(res_seed.observed.success);
    assert_eq!(res_seed.stats.retained_segments, 0);
    assert!(res_seed.stats.interior_rhs_calls > 0);
    assert_eq!(
        res_seed.stats.interior_rhs_calls,
        res_seed.stats.interior_back_solves
    );

    let res_08 = runner
        .integrate_sampled_observed(
            &problem,
            (0.0, 1.0),
            &[0.0],
            &adapt,
            &DenseDefectConfig::candidate_08_two_node_w(),
            &sched,
        )
        .unwrap();
    assert!(res_08.observed.success);
    assert_eq!(res_08.stats.retained_segments, 0);
    assert_eq!(res_08.observed.output_clipped_steps, 0);
    assert_eq!(res_08.stats.probe_count, 2);
    assert_eq!(
        res_08.stats.interior_rhs_calls,
        res_08.stats.interior_back_solves
    );

    let max_err = |r: &rodas5p_integrators::evo_wave03::DenseDefectResult| -> f64 {
        r.observed
            .t
            .iter()
            .zip(&r.observed.y)
            .map(|(&t, y)| (y[0] - (3.0 * t).sin()).abs())
            .fold(0.0_f64, f64::max)
    };
    let e_off = max_err(&res_off);
    let e_08 = max_err(&res_08);
    assert!(
        e_08 <= 5.0e-6 && e_08 < e_off,
        "DD-08 must control stiff dense error over Off: e_08={e_08:e}, e_off={e_off:e}"
    );

    // Fatal callback partial AND non-recoverable Err must BOTH leave runner usable (client recovered!)
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = calls.clone();
    let fatal_prob = OdeProblem::new(
        "fatal-dd",
        1,
        Arc::new(move |t, y, out| {
            if c2.fetch_add(1, Ordering::Relaxed) >= 3 {
                return Err(CoreError::FatalCallback("synthetic fatal callback".into()));
            }
            out[0] = lambda * (y[0] - (3.0 * t).sin()) + 3.0 * (3.0 * t).cos();
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, out| {
            out[0] = lambda * v[0];
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            out[0] = -3.0 * lambda * (3.0 * t).cos() - 9.0 * (3.0 * t).sin();
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    let res_fatal = runner
        .integrate_sampled_observed(
            &fatal_prob,
            (0.0, 1.0),
            &[0.0],
            &adapt,
            &DenseDefectConfig::candidate_08_two_node_w(),
            &sched,
        )
        .unwrap();
    assert!(!res_fatal.observed.success);
    assert!(res_fatal.partial.is_some());

    let calls_err = Arc::new(AtomicUsize::new(0));
    let c3 = calls_err.clone();
    let invalid_prob = OdeProblem::new(
        "invalid-dd",
        1,
        Arc::new(move |t, y, out| {
            if c3.fetch_add(1, Ordering::Relaxed) >= 3 {
                return Err(CoreError::InvalidInput("synthetic invalid callback".into()));
            }
            out[0] = lambda * (y[0] - (3.0 * t).sin()) + 3.0 * (3.0 * t).cos();
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, out| {
            out[0] = lambda * v[0];
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            out[0] = -3.0 * lambda * (3.0 * t).cos() - 9.0 * (3.0 * t).sin();
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    assert!(
        runner
            .integrate_sampled_observed(
                &invalid_prob,
                (0.0, 1.0),
                &[0.0],
                &adapt,
                &DenseDefectConfig::candidate_08_two_node_w(),
                &sched,
            )
            .is_err()
    );

    // Runner must recover its StageLinearSystem across BOTH paths and succeed cleanly!
    let res_after = runner
        .integrate_sampled_observed(
            &problem,
            (0.0, 1.0),
            &[0.0],
            &adapt,
            &DenseDefectConfig::candidate_08_two_node_w(),
            &sched,
        )
        .unwrap();
    assert!(res_after.observed.success);
    assert!((max_err(&res_after) - e_08).abs() <= 1e-14);
}

#[test]
fn ps03_order2_zero_l_nonstiff_multiscale_stiff_dense_and_symmetry_guard() {
    // 1. Refuse non-symmetric operator (exact L == L^T admission)
    let asym = dense_to_csc(2, &[-5.0, 1.0, 0.0, -3.0]);
    assert!(PhiSourceW3Workspace::new(&asym, PhiSourceW3Config::candidate_03_order2()).is_err());

    // 2. Nonstiff + multiscale stiff [-1, -20] (within Leja deg=8 step regime) order-2 convergence
    // and 2 phi actions/step identical to PS-seed
    let check_order = |l_diag: [f64; 2], y0: [f64; 2]| -> (f64, f64, u64, u64) {
        let lp = dense_to_csc(2, &[l_diag[0], 0.0, 0.0, l_diag[1]]);
        let a = [[-0.7, 0.5], [-0.4, -0.9]];
        let prob = ImexSplitProblem::new(
            "ps03-conv",
            2,
            false,
            Arc::new(move |t, y, out| {
                out[0] =
                    a[0][0] * y[0] + a[0][1] * y[1] + 0.25 * y[0] * y[0] + 0.4 * (3.0 * t).sin();
                out[1] =
                    a[1][0] * y[0] + a[1][1] * y[1] - 0.15 * y[1] * y[1] + 0.3 * (2.5 * t).cos();
                Ok(())
            }),
        )
        .unwrap();

        let mut ws_ref =
            PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::candidate_03_order2()).unwrap();
        let ref_res = ws_ref
            .integrate_fixed_steps_observed(&prob, (0.0, 0.5), &y0, 512, 1e-10, 1e-10)
            .unwrap();
        let y_ref = ref_res.observed.y.last().unwrap().clone();

        let mut ws_seed = PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::seed_order1()).unwrap();
        let mut ws_03 =
            PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::candidate_03_order2()).unwrap();

        let mut e_seed = Vec::new();
        let mut e_03 = Vec::new();
        let mut phi_seed = 0u64;
        let mut phi_03 = 0u64;
        for &ns in &[16usize, 32, 64] {
            let r_s = ws_seed
                .integrate_fixed_steps_observed(&prob, (0.0, 0.5), &y0, ns, 1e-8, 1e-8)
                .unwrap();
            let r_3 = ws_03
                .integrate_fixed_steps_observed(&prob, (0.0, 0.5), &y0, ns, 1e-8, 1e-8)
                .unwrap();
            e_seed.push(l2_rel(r_s.observed.y.last().unwrap(), &y_ref));
            e_03.push(l2_rel(r_3.observed.y.last().unwrap(), &y_ref));
            phi_seed = r_s.stats.phi_actions;
            phi_03 = r_3.stats.phi_actions;
        }
        let s_seed = (e_seed[1] / e_seed[2]).log2();
        let s_03 = (e_03[1] / e_03[2]).log2();
        (s_seed, s_03, phi_seed, phi_03)
    };

    let (s1_z, s2_z, p1_z, p2_z) = check_order([0.0, 0.0], [0.6, 0.4]);
    assert!(
        s1_z < 1.15 && s2_z > 1.90,
        "L=0 slopes: seed={s1_z}, ps03={s2_z}"
    );
    assert_eq!(
        p1_z, p2_z,
        "PS-03 must use exact same 2 phi actions/step as PS-seed"
    );

    let (s1_m, s2_m, p1_m, p2_m) = check_order([-1.0, -40.0], [0.6, 0.06 / 40.0]);
    assert!(
        s1_m < 1.15 && s2_m > 1.90,
        "stiff slopes: seed={s1_m}, ps03={s2_m}"
    );
    assert_eq!(p1_m, p2_m);

    // 3. Adaptive VoC dense readout accuracy & fatal callback atomicity
    let lp = dense_to_csc(2, &[-2.0, 0.5, 0.5, -5.0]);
    let prob = ImexSplitProblem::new(
        "ps03-dense",
        2,
        false,
        Arc::new(|t, y, out| {
            out[0] = -0.3 * y[0] + 0.2 * y[1] + 0.3 * (2.0 * t).sin();
            out[1] = 0.1 * y[0] - 0.4 * y[1] + 0.2 * (3.0 * t).cos();
            Ok(())
        }),
    )
    .unwrap();
    let times: Vec<f64> = (0..=10).map(|k| 0.5 * (k as f64) / 10.0).collect();
    let sched = OutputSchedule::new(times.clone()).unwrap();
    let adapt = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        ..Default::default()
    };
    let mut ws = PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::candidate_03_order2()).unwrap();
    let res = ws
        .integrate_sampled_observed(&prob, (0.0, 0.5), &[1.0, 0.5], &adapt, &sched)
        .unwrap();
    assert!(res.observed.success);
    assert_eq!(res.observed.t.len(), 11);
    assert_eq!(res.stats.retained_segments, 0);

    // Fatal callback preserves state & counters cleanly (step_into does not touch y_out on Err)
    let mut y_out = [999.0, -999.0];
    let bad_prob = ImexSplitProblem::new(
        "ps03-fatal",
        2,
        true,
        Arc::new(|_t, _y, _out| Err(CoreError::InvalidInput("fatal N".into()))),
    )
    .unwrap();
    let mut counters = WorkCounters::default();
    assert!(
        ws.step_into(
            &bad_prob,
            0.0,
            &[1.0, 0.5],
            0.01,
            1e-8,
            1e-6,
            &mut y_out,
            &mut counters
        )
        .is_err()
    );
    assert_eq!(y_out, [999.0, -999.0]);
}

#[test]
fn rl04_one_sweep_lifts_stiff_pr2_preserves_pure_l_order5_mass_and_refuses_underrelaxation() {
    // 1. Refuse under-relaxed configs under strict full-relaxation policy
    let mut bad = ResidualLiftW3Config::candidate_04_one_sweep();
    bad.inner.relaxation = 0.5;
    assert!(bad.validate().is_err());
    assert!(
        ResidualLiftW3Config::candidate_04_one_sweep()
            .validate()
            .is_ok()
    );

    // 2. Pure-L (N=0) mass-conserving 2x2 system: L = [[-3, 1], [3, -1]], p + d = 0.5 conserved
    let lp_mass = dense_to_csc(2, &[-3.0, 1.0, 3.0, -1.0]);
    let prob_mass = ImexSplitProblem::new(
        "rl04-mass",
        2,
        true,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(|_t, _y, _v, out| {
        out.fill(0.0);
        Ok(())
    }));
    let mut lin_mass = SparseDirectImexLinear::new(&lp_mass, SparseLuPath::FlopThreshold).unwrap();
    let mut ws = ResidualLiftW3Workspace::new(2).unwrap();
    let r_mass = ws
        .integrate_fixed_steps_observed(
            &prob_mass,
            &mut lin_mass,
            None,
            (0.0, 1.0),
            &[0.35, 0.15],
            20,
            1e-10,
            1e-10,
            &ResidualLiftW3Config::candidate_04_one_sweep(),
        )
        .unwrap();
    let y_end = r_mass.observed.y.last().unwrap();
    assert!(
        (y_end[0] + y_end[1] - 0.5).abs() < 1e-14,
        "mass drift: {:?}",
        y_end
    );

    // 3. Stiff PR2 convergence lift: RL-seed (~1.1) -> RL-04 (~1.9) -> RL-02 (~4.4)
    let l = [[-400.0, 20.0], [0.0, -1600.0]];
    let a = [[-1.0, 0.4], [0.7, -2.0]];
    let q = [0.1, -0.08];
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let gpp_fn = |t: f64| [-1.8 * (3.0 * t).sin(), -0.4 * (2.0 * t).cos()];
    let lp_pr = dense_to_csc(2, &[l[0][0], l[0][1], l[1][0], l[1][1]]);
    let prob_pr = ImexSplitProblem::new(
        "pr2-rl04",
        2,
        false,
        Arc::new(move |t, y, out| {
            let gt = g_fn(t);
            let gd = gp_fn(t);
            let lg = [
                l[0][0] * gt[0] + l[0][1] * gt[1],
                l[1][0] * gt[0] + l[1][1] * gt[1],
            ];
            let e = [y[0] - gt[0], y[1] - gt[1]];
            let ae = [
                a[0][0] * e[0] + a[0][1] * e[1],
                a[1][0] * e[0] + a[1][1] * e[1],
            ];
            for i in 0..2 {
                out[i] = gd[i] - lg[i] + ae[i] + q[i] * e[i] * e[i];
            }
            Ok(())
        }),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(move |t, y, v, out| {
        let gt = g_fn(t);
        let av = [
            a[0][0] * v[0] + a[0][1] * v[1],
            a[1][0] * v[0] + a[1][1] * v[1],
        ];
        for i in 0..2 {
            out[i] = av[i] + 2.0 * q[i] * (y[i] - gt[i]) * v[i];
        }
        Ok(())
    }));
    let ft_pr: SplitTimeDerivativeFn = Arc::new(move |t, y, out| {
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let gdd = gpp_fn(t);
        let lg = [
            l[0][0] * gd[0] + l[0][1] * gd[1],
            l[1][0] * gd[0] + l[1][1] * gd[1],
        ];
        let ag = [
            a[0][0] * gd[0] + a[0][1] * gd[1],
            a[1][0] * gd[0] + a[1][1] * gd[1],
        ];
        for i in 0..2 {
            out[i] = gdd[i] - lg[i] - ag[i] - 2.0 * q[i] * (y[i] - gt[i]) * gd[i];
        }
        Ok(())
    });
    let y0_pr = [g_fn(0.0)[0] + 0.05, g_fn(0.0)[1] - 0.03];
    let mut lin_pr = SparseDirectImexLinear::new(&lp_pr, SparseLuPath::FlopThreshold).unwrap();
    let ref_y = ws
        .integrate_fixed_steps_observed(
            &prob_pr,
            &mut lin_pr,
            Some(&ft_pr),
            (0.0, 0.5),
            &y0_pr,
            512,
            1e-10,
            1e-10,
            &ResidualLiftW3Config::control_02_two_sweeps(),
        )
        .unwrap()
        .observed
        .y
        .pop()
        .unwrap();

    let mut slope_of = |cfg: ResidualLiftW3Config| -> (f64, u64) {
        let mut lin = SparseDirectImexLinear::new(&lp_pr, SparseLuPath::FlopThreshold).unwrap();
        let r64 = ws
            .integrate_fixed_steps_observed(
                &prob_pr,
                &mut lin,
                Some(&ft_pr),
                (0.0, 0.5),
                &y0_pr,
                64,
                1e-10,
                1e-10,
                &cfg,
            )
            .unwrap();
        let r128 = ws
            .integrate_fixed_steps_observed(
                &prob_pr,
                &mut lin,
                Some(&ft_pr),
                (0.0, 0.5),
                &y0_pr,
                128,
                1e-10,
                1e-10,
                &cfg,
            )
            .unwrap();
        let e64 = l2_rel(r64.observed.y.last().unwrap(), &ref_y);
        let e128 = l2_rel(r128.observed.y.last().unwrap(), &ref_y);
        ((e64 / e128).log2(), r64.observed.counters.linear_solves)
    };
    let (s_seed, solves_seed) = slope_of(ResidualLiftW3Config::seed());
    let (s_04, solves_04) = slope_of(ResidualLiftW3Config::candidate_04_one_sweep());
    let (s_02, solves_02) = slope_of(ResidualLiftW3Config::control_02_two_sweeps());
    assert!(
        s_04 > s_seed + 0.6,
        "RL-04 must lift PR2 stiff order: seed={s_seed}, rl04={s_04}"
    );
    assert!(s_02 > s_04 + 1.5, "RL-02 > RL-04: rl04={s_04}, rl02={s_02}");
    assert_eq!(solves_04, 2 * solves_seed);
    assert_eq!(solves_02, 3 * solves_seed);

    // Pure-L order-5 convergence slope (N == 0) + transactional rollback on fatal callback
    let l_pure = [-3.0, 1.0, 1.0, -4.0];
    let lp_pure = dense_to_csc(2, &l_pure);
    let prob_pure = ImexSplitProblem::new(
        "rl04-pure-l-order5",
        2,
        true,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(|_t, _y, _v, out| {
        out.fill(0.0);
        Ok(())
    }));
    // Eigenvalues of [[-3,1],[1,-4]]: lambda1 = (-7 + sqrt(5))/2, lambda2 = (-7 - sqrt(5))/2
    let sqrt5 = 5.0_f64.sqrt();
    let lam1 = 0.5 * (-7.0 + sqrt5);
    let lam2 = 0.5 * (-7.0 - sqrt5);
    let exact_pure = |t: f64| -> [f64; 2] {
        // y0 = [1.0, 0.0] decomposed onto eigenvectors v1 = [1, (sqrt5-1)/2], v2 = [1, -(sqrt5+1)/2]
        let c1 = (sqrt5 + 1.0) / (2.0 * sqrt5);
        let c2 = (sqrt5 - 1.0) / (2.0 * sqrt5);
        let e1 = (lam1 * t).exp();
        let e2 = (lam2 * t).exp();
        [
            c1 * e1 + c2 * e2,
            c1 * 0.5 * (sqrt5 - 1.0) * e1 - c2 * 0.5 * (sqrt5 + 1.0) * e2,
        ]
    };
    let y_ex = exact_pure(0.5);
    let mut lin_pure = SparseDirectImexLinear::new(&lp_pure, SparseLuPath::FlopThreshold).unwrap();
    let e8 = l2_rel(
        ws.integrate_fixed_steps_observed(
            &prob_pure,
            &mut lin_pure,
            None,
            (0.0, 0.5),
            &[1.0, 0.0],
            8,
            1e-12,
            1e-12,
            &ResidualLiftW3Config::candidate_04_one_sweep(),
        )
        .unwrap()
        .observed
        .y
        .last()
        .unwrap(),
        &y_ex,
    );
    let e16 = l2_rel(
        ws.integrate_fixed_steps_observed(
            &prob_pure,
            &mut lin_pure,
            None,
            (0.0, 0.5),
            &[1.0, 0.0],
            16,
            1e-12,
            1e-12,
            &ResidualLiftW3Config::candidate_04_one_sweep(),
        )
        .unwrap()
        .observed
        .y
        .last()
        .unwrap(),
        &y_ex,
    );
    let pure_slope = (e8 / e16).log2();
    assert!(
        pure_slope >= 4.85,
        "RL-04 pure-L limit must preserve RODAS5P order 5: slope={pure_slope}, e8={e8:e}, e16={e16:e}"
    );

    // Transactional rollback on fatal callback: y_out untouched and work preserved
    let prob_fatal = ImexSplitProblem::new(
        "rl04-fatal",
        2,
        true,
        Arc::new(|_t, _y, _out| Err(CoreError::FatalCallback("synthetic rl04 fatal".into()))),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(|_t, _y, _v, out| {
        out.fill(0.0);
        Ok(())
    }));
    let mut y_out = [123.456, -789.012];
    let mut cnt = WorkCounters::default();
    assert!(
        ws.step_into(
            &prob_fatal,
            &mut lin_pure,
            None,
            0.0,
            &[1.0, 0.0],
            0.05,
            1e-8,
            1e-6,
            &ResidualLiftW3Config::candidate_04_one_sweep(),
            &mut y_out,
            &mut cnt,
        )
        .is_err()
    );
    assert_eq!(y_out, [123.456, -789.012]);
    assert!(cnt.rhs_calls > 0);
}

#[test]
fn c9_regression_ps03_support_hi_sound_enclosure_and_short_span_no_panic() {
    // 1. MAJOR-1 regression: zero-row-sum Laplacian (b == 0, z0 = center + 2*scale > 0)
    // must match or conservatively dominate wave02's certified truncation bound (using support_hi).
    let n = 4usize;
    let mut dense = vec![0.0; n * n];
    for i in 0..n {
        let diag = if i == 0 || i + 1 == n { -100.0 } else { -200.0 };
        dense[i * n + i] = diag;
        if i > 0 {
            dense[i * n + (i - 1)] = 100.0;
        }
        if i + 1 < n {
            dense[i * n + (i + 1)] = 100.0;
        }
    }
    let lp = dense_to_csc(n, &dense);
    let prob = ImexSplitProblem::new(
        "c9-major1-lap",
        n,
        true,
        Arc::new(|_t, y, out| {
            for (o, &yi) in out.iter_mut().zip(y) {
                *o = 0.1 * yi * (1.0 - yi);
            }
            Ok(())
        }),
    )
    .unwrap();
    let mut ws3 = PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::seed_order1()).unwrap();
    let mut ws2 = PhiSourceWorkspace::new(&lp, PhiSourceConfig::seed_order1()).unwrap();
    let y0 = [1.0, 0.4, 0.2, 0.8];
    let mut out3 = [0.0; 4];
    let mut out2 = [0.0; 4];
    let mut c3 = WorkCounters::default();
    let mut c2 = WorkCounters::default();
    let r3 = ws3
        .step_into(&prob, 0.0, &y0, 0.013, 1e-8, 1e-6, &mut out3, &mut c3)
        .unwrap();
    let r2 = ws2
        .step_into(&prob, 0.0, &y0, 0.013, 1e-8, 1e-6, &mut out2, &mut c2)
        .unwrap();
    assert!(
        r3.truncation_bound >= r2.truncation_bound,
        "PS-W3 certified truncation_bound must include support_hi (>= wave02): w3={:e}, w2={:e}",
        r3.truncation_bound,
        r2.truncation_bound
    );

    // 2. MAJOR-2 regression: valid short forward span 0 < tf - t0 < adaptive.min_step must
    // succeed cleanly without panicking in f64::clamp.
    let mut ws_short =
        PhiSourceW3Workspace::new(&lp, PhiSourceW3Config::candidate_03_order2()).unwrap();
    let adapt = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        min_step: 1e-12,
        initial_step: 1e-4,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0.0, 1e-14]).unwrap();
    let res = ws_short
        .integrate_sampled_observed(&prob, (0.0, 1e-14), &y0, &adapt, &sched)
        .unwrap();
    assert!(res.observed.success);
    assert_eq!(res.observed.t, vec![0.0, 1e-14]);
    assert_eq!(res.accepted_steps, 1);
}
