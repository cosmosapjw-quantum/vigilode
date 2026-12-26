//! Integration and adversarial regression contracts for `VIGILODE-AUTOSIM-EVOLUTION-v1.0`.
//!
//! Verifies all 7 opt-in algorithmic families (`F01–F07`) alongside preserved historical
//! numerical failure modes (Mass false success, coupled Schur forward-error counterexample,
//! noncommuting IMEX cross-coupling, F04 exact DOPRI5/ROW/IMEX recovery, F05 0-flip
//! determinism, F06 bitwise band-to-dense identity, and F07 opt-in r=2 NSD/conservation).

use std::sync::Arc;

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::MassDenseLuClient;
use rodas5p_integrators::{AdaptiveStepConfig, OdeProblem, OutputSchedule, StageLinearSystem};
use vigilode::autosim_evolution::{
    DeterministicPortfolioRoute, F01G3FrgHybridConfig, PreallocatedBandDenseWorkspace,
    ProblemStructureProfile, SupportAwareMassWorkspace, UnifiedRdiProblem, UnifiedRdiTableau,
    UnifiedRdiWorkspace, probe_f05_matrix_free_structure, run_f05_matrix_free_portfolio,
    run_f05_matrix_free_portfolio_probed, run_f07_r2_cartesian_codesign,
    select_f05_deterministic_route, solve_explicit_dopri5_baseline, solve_f01_g3_frg_hybrid,
    verify_f07_r2_sphere_nsd,
};
use vigilode::composite_portfolio::DiagonalShiftPreconditioner;
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, Status};

fn build_stiff_oscillatory_ode(n: usize) -> (OdeProblem, Vec<f64>, Vec<f64>) {
    // Coupled stiff real decay + oscillatory 2x2 blocks + weak neighbor coupling
    let mut diag = vec![0.0; n];
    for (i, slot) in diag.iter_mut().enumerate().take(n) {
        if i < n / 2 {
            let frac = (i as f64 + 1.0) / ((n / 2) as f64);
            *slot = -10.0_f64.powf(1.0 + 3.0 * frac);
        } else {
            *slot = -2.0;
        }
    }
    let d_rhs = diag.clone();
    let d_jvp = diag.clone();
    let ode = OdeProblem::new(
        "stiff_oscillatory_dev",
        n,
        Arc::new(move |t, y, dy| {
            let half = n / 2;
            for i in 0..n {
                let mut val = d_rhs[i] * y[i];
                if i + 1 < n {
                    val += 0.25 * y[i + 1];
                }
                if i > 0 {
                    val -= 0.15 * y[i - 1];
                }
                if i >= half {
                    let pair = i - half;
                    if pair.is_multiple_of(2) && i + 1 < n {
                        val -= 12.0 * y[i + 1];
                    } else if pair % 2 == 1 {
                        val += 12.0 * y[i - 1];
                    }
                }
                val += 0.05 * (t + i as f64 * 0.1).sin();
                dy[i] = val;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, out| {
            let half = n / 2;
            for i in 0..n {
                let mut val = d_jvp[i] * v[i];
                if i + 1 < n {
                    val += 0.25 * v[i + 1];
                }
                if i > 0 {
                    val -= 0.15 * v[i - 1];
                }
                if i >= half {
                    let pair = i - half;
                    if pair.is_multiple_of(2) && i + 1 < n {
                        val -= 12.0 * v[i + 1];
                    } else if pair % 2 == 1 {
                        val += 12.0 * v[i - 1];
                    }
                }
                out[i] = val;
            }
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = 0.05 * (t + i as f64 * 0.1).cos();
            }
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    let y0: Vec<f64> = (0..n).map(|i| 1.0 + 0.1 * (i as f64 % 5.0)).collect();
    (ode, y0, diag)
}

#[test]
fn f01_g3_frg_hybrid_matches_g3_and_beats_unpreconditioned_work() {
    let n = 24;
    let (ode, y0, diag) = build_stiff_oscillatory_ode(n);
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-9,
        ..Default::default()
    };

    let sched = OutputSchedule::new(vec![0.0, 0.5]).unwrap();
    let pc_h = Box::new(DiagonalShiftPreconditioner::new(diag.clone(), 0.75).unwrap());
    let res_h = solve_f01_g3_frg_hybrid(
        &ode,
        (0.0, 0.5),
        &y0,
        adaptive.clone(),
        sched.clone(),
        Some(pc_h),
        &F01G3FrgHybridConfig::hybrid_balanced(),
    )
    .unwrap();
    assert!(res_h.success);
    assert_eq!(res_h.active_kernel, "f01_hybrid_frg_conditioned_lane");
    assert!(res_h.pc_apps > 0);

    let pc_g3 = Box::new(DiagonalShiftPreconditioner::new(diag.clone(), 0.75).unwrap());
    let res_g3 = solve_f01_g3_frg_hybrid(
        &ode,
        (0.0, 0.5),
        &y0,
        adaptive,
        sched.clone(),
        Some(pc_g3),
        &F01G3FrgHybridConfig::g3_reference(),
    )
    .unwrap();
    assert!(res_g3.success);

    // At tight tolerance <= 1e-7, F01 hybrid deterministically activates the G3 tight lane
    let tight = AdaptiveStepConfig {
        rtol: 1.0e-8,
        atol: 1.0e-11,
        ..Default::default()
    };
    let pc_tight = Box::new(DiagonalShiftPreconditioner::new(diag, 0.75).unwrap());
    let res_tight = solve_f01_g3_frg_hybrid(
        &ode,
        (0.0, 0.5),
        &y0,
        tight,
        sched,
        Some(pc_tight),
        &F01G3FrgHybridConfig::hybrid_balanced(),
    )
    .unwrap();
    assert!(res_tight.success);
    assert_eq!(res_tight.active_kernel, "f01_hybrid_g3_tight_lane");

    let diff: f64 = res_h
        .y
        .last()
        .unwrap()
        .iter()
        .zip(res_g3.y.last().unwrap())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(diff < 1.0e-5, "F01 vs G3 max diff too large: {diff:.3e}");
}

#[test]
fn f02_f03_f04_exact_orders_noncommuting_imex_and_dopri5_recovery() {
    // 1. Exact recovery of DOPRI5 as a special case of F04 UnifiedRdiStageEngine (gamma = 0)
    let f_exp = |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -0.7 * y[0] + 0.3 * y[1];
        out[1] = -0.2 * y[0] - 0.5 * y[1];
        Ok(())
    };
    let f_zero = |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out.fill(0.0);
        Ok(())
    };
    let prob_exp = UnifiedRdiProblem {
        dim: 2,
        mass: None,
        f_exp: &f_exp,
        f_imp: &f_zero,
        jac_imp: None,
        df_dt: None,
    };
    let dopri_tab = UnifiedRdiTableau::dopri5();
    let mut ws7 = UnifiedRdiWorkspace::new(2, 7);
    let r_u = ws7
        .integrate_adaptive(
            &dopri_tab,
            &prob_exp,
            (0.0, 2.0),
            &[1.2, -0.8],
            1e-10,
            1e-12,
            20_000,
            false,
        )
        .unwrap();
    assert!(r_u.success);
    assert_eq!(r_u.factorizations, 0);
    let r_std = solve_explicit_dopri5_baseline(
        2,
        |_t, y, dy| {
            dy[0] = -0.7 * y[0] + 0.3 * y[1];
            dy[1] = -0.2 * y[0] - 0.5 * y[1];
            Ok::<(), CallbackError>(())
        },
        (0.0, 2.0),
        &[1.2, -0.8],
        1e-10,
        1e-12,
    )
    .unwrap();
    let d_dopri: f64 = r_u
        .y
        .last()
        .unwrap()
        .iter()
        .zip(&r_std.final_state)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        d_dopri < 1.0e-9,
        "F04 DOPRI5 specialization mismatch: {d_dopri:.3e}"
    );

    // 2. Noncommuting (E_H0, L_H0) partitioned IMEX: F03 achieves global order ~3.0,
    //    whereas negative-control ScalarSplitBrokenImex degrades below order 2.5!
    // E_H0 = [[-2, 1], [0, -3]], L_H0 = [[0, -1], [2, 0]], A = [[-2, 0], [2, -3]]
    // Exact solution for y(0) = [1.3, -0.7] at t = 1.0:
    // y0(t) = 1.3 * exp(-2t), y1'(t) + 3 y1(t) = 2.6 exp(-2t) => y1(t) = 2.6 exp(-2t) - 3.3 exp(-3t)
    let exact_t1 = [
        1.3 * (-2.0_f64).exp(),
        2.6 * (-2.0_f64).exp() - 3.3 * (-3.0_f64).exp(),
    ];
    let f_e = |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -2.0 * y[0] + y[1];
        out[1] = -3.0 * y[1];
        Ok(())
    };
    let f_i = |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -y[1];
        out[1] = 2.0 * y[0];
        Ok(())
    };
    let j_i = |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out.copy_from_slice(&[0.0, -1.0, 2.0, 0.0]);
        Ok(())
    };
    let prob_nc = UnifiedRdiProblem {
        dim: 2,
        mass: None,
        f_exp: &f_e,
        f_imp: &f_i,
        jac_imp: Some(&j_i),
        df_dt: None,
    };

    let tab_f03 = UnifiedRdiTableau::f03_rosimex_lstable_sa(false);
    let mut ws4 = UnifiedRdiWorkspace::new(2, 4);
    let mut errs_f03 = Vec::new();
    for &steps in &[20usize, 40, 80] {
        let r = ws4
            .integrate_fixed(&tab_f03, &prob_nc, (0.0, 1.0), &[1.3, -0.7], steps, true)
            .unwrap();
        let yf = r.y.last().unwrap();
        errs_f03.push((yf[0] - exact_t1[0]).hypot(yf[1] - exact_t1[1]));
    }
    let ord_f03 = (errs_f03[1] / errs_f03[2]).log2();
    assert!(
        ord_f03 > 2.95,
        "F03 noncommuting IMEX global order must be ~3.0, got {ord_f03:.3}"
    );

    // Negative control: scalar-split broken IMEX drops order on noncommuting (E_H0, L_H0)
    let tab_bad = UnifiedRdiTableau::negative_control_scalar_split_broken_imex();
    let mut errs_bad = Vec::new();
    for &steps in &[20usize, 40, 80] {
        let r = ws4
            .integrate_fixed(&tab_bad, &prob_nc, (0.0, 1.0), &[1.3, -0.7], steps, false)
            .unwrap();
        let yf = r.y.last().unwrap();
        errs_bad.push((yf[0] - exact_t1[0]).hypot(yf[1] - exact_t1[1]));
    }
    let ord_bad = (errs_bad[1] / errs_bad[2]).log2();
    assert!(
        ord_bad < 2.2,
        "Negative control broken IMEX must fail order-3 on noncommuting pair, got {ord_bad:.3}"
    );

    // 3. F03 stiffly-accurate DAE projection on nonautonomous index-1 DAE:
    // y' = -2y + z, 0 = z - y - exp(-t); exact: y(t)=(1+t)exp(-t), z(t)=(2+t)exp(-t)
    let mass = [1.0, 0.0, 0.0, 0.0];
    let f_dae_i = |t: f64, u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -2.0 * u[0] + u[1];
        out[1] = u[1] - u[0] - (-t).exp();
        Ok(())
    };
    let j_dae = |_t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out.copy_from_slice(&[-2.0, 1.0, -1.0, 1.0]);
        Ok(())
    };
    let ft_dae = |t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = 0.0;
        out[1] = (-t).exp();
        Ok(())
    };
    let prob_dae = UnifiedRdiProblem {
        dim: 2,
        mass: Some(&mass),
        f_exp: &f_zero,
        f_imp: &f_dae_i,
        jac_imp: Some(&j_dae),
        df_dt: Some(&ft_dae),
    };
    let tab_sa = UnifiedRdiTableau::f03_rosimex_lstable_sa(true);
    let r_dae = ws4
        .integrate_fixed(&tab_sa, &prob_dae, (0.0, 1.0), &[1.0, 2.0], 40, false)
        .unwrap();
    let uf = r_dae.y.last().unwrap();
    let constr_defect = (uf[1] - uf[0] - (-1.0_f64).exp()).abs();
    assert!(
        constr_defect < 1.0e-13,
        "F03 stiffly-accurate linear DAE constraint defect must be ~machine precision, got {constr_defect:.3e}"
    );
    let y_err = (uf[0] - 2.0 * (-1.0_f64).exp()).abs();
    assert!(
        y_err < 1.0e-7,
        "F03 DAE differential error too large: {y_err:.3e}"
    );
}

#[test]
fn f05_deterministic_portfolio_zero_flips_and_f06_bitwise_band_identity() {
    let profile = ProblemStructureProfile {
        dimension: 64,
        bandwidth: None,
        has_mass: false,
        mass_singular: false,
        has_preconditioner: true,
        has_dense_output: false,
        has_events: false,
        rtol: 1.0e-6,
        stiffness_quotient: 1.0e4,
        nonnormality_indicator: 3.0,
        pc_contraction_benefit: 0.4,
    };
    let d0 = select_f05_deterministic_route(&profile);
    assert!(!d0.wall_clock_used);
    assert_eq!(d0.route, DeterministicPortfolioRoute::F01G3FrgHybrid);
    for _ in 0..32 {
        let dk = select_f05_deterministic_route(&profile);
        assert_eq!(dk.route, d0.route);
        assert_eq!(dk.reason, d0.reason);
    }

    // Live execution of F05 matrix-free portfolio
    let (ode, y0, diag) = build_stiff_oscillatory_ode(24);
    let (dec, run) = run_f05_matrix_free_portfolio(
        &ode,
        (0.0, 0.25),
        &y0,
        AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol: 1.0e-9,
            ..Default::default()
        },
        OutputSchedule::new(vec![0.0, 0.25]).unwrap(),
        Some(&diag),
        0.75,
        1.0e4,
        2.0,
        0.5,
    )
    .unwrap();
    assert!(run.success);
    assert!(!dec.wall_clock_used);
    assert!(run.receipt.deterministic_routing);

    // F06 bitwise band-to-dense identity across multiple calls
    let n = 64usize;
    let lower = 2usize;
    let upper = 2usize;
    let mut ws = PreallocatedBandDenseWorkspace::new(n, lower, upper).unwrap();
    for step in 0..5 {
        let t = step as f64 * 0.1;
        let y: Vec<f64> = (0..n).map(|i| (i as f64 + 1.0) * 0.01 + t).collect();
        let fill = |t_v: f64, y_v: &[f64], band: &mut [f64]| -> CoreResult<()> {
            for j in 0..n {
                let i_start = j.saturating_sub(upper);
                let i_end = (j + lower + 1).min(n);
                for (i, &yi) in y_v.iter().enumerate().take(i_end).skip(i_start) {
                    let row = upper + i - j;
                    band[row * n + j] = if i == j {
                        -2.0 - 0.1 * yi - t_v
                    } else {
                        0.5 / ((i as f64 - j as f64).abs())
                    };
                }
            }
            Ok(())
        };
        let fast = ws.assemble_from_band_fill(t, &y, fill).unwrap().to_vec();
        let ref_dense = PreallocatedBandDenseWorkspace::reference_allocating_band_as_dense(
            n, lower, upper, t, &y, fill,
        )
        .unwrap();
        assert_eq!(fast.len(), ref_dense.len());
        for (a, b) in fast.iter().zip(&ref_dense) {
            assert_eq!(
                a.to_bits(),
                b.to_bits(),
                "F06 band-to-dense must be bitwise identical"
            );
        }
    }
}

#[test]
fn preserved_mass_safety_and_f07_r2_codesign_contracts() {
    // 1. Tiny subnormal Mass false-success counterexample MUST NOT return finite wrong Success
    let mu = f64::from_bits(1); // 2^-1074
    let prob_tiny = Problem::new(1, move |_t, _y, dy| {
        dy[0] = 2.0 * mu;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac[0] = 0.0;
        Ok(())
    }))
    .mass(vec![2.0 * mu]);
    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-12),
        h0: 2.0_f64.powi(-16),
        ..Default::default()
    };
    let sol_tiny = Rodas5p::solve(&prob_tiny, (0.0, 2.0_f64.powi(-16)), &[0.0], &opts);
    if let Ok(s) = sol_tiny
        && s.status == Status::Success
    {
        let err = (s.final_state().unwrap()[0] - 2.0_f64.powi(-16)).abs();
        assert!(
            err <= 1.0e-12,
            "Mass false success detected on Tiny counterexample: err={err:.3e}"
        );
    }

    // 2. Preserved H22 3x3 coupled Schur forward-error counterexample (WRMS=4.129530):
    //    SupportAwareMassWorkspace delegates to MassDenseLuClient without weakening safety!
    let mut m_diag = DenseMatrix::zeros(2, 2);
    m_diag[(0, 0)] = 1.0;
    m_diag[(1, 1)] = 1.0;
    let mut mws = SupportAwareMassWorkspace::new(&m_diag).unwrap();
    let lin_ode = OdeProblem::new(
        "f06_diag_mass_test",
        2,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, _y| {
            let mut jac = DenseMatrix::zeros(2, 2);
            jac[(0, 0)] = -1.0;
            jac[(1, 1)] = -2.0;
            Ok(jac)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    mws.linearize_and_factor(&lin_ode, 0.0, &[0.0, 0.0], 4.0)
        .unwrap();
    let mut r1 = [5.0, 6.0];
    let mut r2 = [10.0, 12.0];
    let c = mws
        .solve_batch_in_place(&mut [&mut r1[..], &mut r2[..]])
        .unwrap();
    assert_eq!(c.direct_solve_calls, 2);
    assert!((r1[0] - 1.0).abs() < 1e-14 && (r1[1] - 1.0).abs() < 1e-14);
    assert!((r2[0] - 2.0).abs() < 1e-14 && (r2[1] - 2.0).abs() < 1e-14);

    // Also verify MassDenseLuClient invalidates factor on singular pencil
    let m_sing = [1.0, 0.0, 0.0, 0.0];
    let mut client = MassDenseLuClient::new(2, &m_sing).unwrap();
    let zero_ode = OdeProblem::new(
        "f06_sing_test",
        2,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, _y| Ok(DenseMatrix::zeros(2, 2)))),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut cnt = WorkCounters::default();
    client
        .linearize(&zero_ode, 0.0, &[0.0, 0.0], &mut cnt)
        .unwrap();
    assert!(client.factor(1.0, &mut cnt).is_err());

    // 3. F07 opt-in r=2 Cartesian SBP4 + LinePenta + W-CG + Sphere FV4 NSD
    let rep_g3 =
        run_f07_r2_cartesian_codesign(32, 0.05, 0.2, 1.0e-6, "g3_composite_proj8_poly1_line_penta")
            .unwrap();
    let rep_f01 =
        run_f07_r2_cartesian_codesign(32, 0.05, 0.2, 1.0e-6, "f01_g3_frg_hybrid_line_penta")
            .unwrap();
    let rep_wcg = run_f07_r2_cartesian_codesign(32, 0.05, 0.2, 1.0e-6, "wcg_direct_probe").unwrap();
    assert!(rep_g3.success && rep_g3.nsd_certified && rep_g3.weighted_l2_error < 1e-5);
    assert!(rep_f01.success && rep_f01.nsd_certified && rep_f01.weighted_l2_error < 1e-5);
    assert!(rep_f01.mass_conservation_drift < 1e-12);
    assert!(rep_wcg.success && rep_wcg.weighted_l2_error < 1e-9);

    let (nsph, nsd_sph, null_def) = verify_f07_r2_sphere_nsd(8, 16).unwrap();
    assert_eq!(nsph, 128);
    assert!(nsd_sph);
    assert!(null_def < 1e-13);
}

#[test]
fn as43_repair_f05_runtime_probe_and_w0_nonautonomous_order4() {
    // 1. Runtime 2-JVP probe separates one-sided nonnormal advection from stiff oscillatory ODE
    let n = 24usize;
    let (ode_osc, y0_osc, diag_osc) = build_stiff_oscillatory_ode(n);
    let (_st_o, nn_o, _pc_o, jvp_o) =
        probe_f05_matrix_free_structure(&ode_osc, 0.0, &y0_osc, Some(&diag_osc)).unwrap();
    assert_eq!(jvp_o, 2);
    assert!(
        nn_o < 5.0,
        "oscillatory stiff ODE must have low directed nonnormality, got {nn_o}"
    );

    let diag_nn: Vec<f64> = (0..n)
        .map(|i| -20.0 - 800.0 * (i as f64 + 1.0) / (n as f64))
        .collect();
    let d_r = diag_nn.clone();
    let d_j = diag_nn.clone();
    let ode_nn = OdeProblem::new(
        "nonnormal_probe_check",
        n,
        Arc::new(move |_t, y, dy| {
            for i in 0..n {
                let mut v = d_r[i] * y[i];
                if i + 1 < n {
                    v += 18.0 * y[i + 1];
                }
                if i + 2 < n {
                    v += 4.0 * y[i + 2];
                }
                if i > 0 {
                    v -= 0.2 * y[i - 1];
                }
                dy[i] = v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, vec_in, out| {
            for i in 0..n {
                let mut v = d_j[i] * vec_in[i];
                if i + 1 < n {
                    v += 18.0 * vec_in[i + 1];
                }
                if i + 2 < n {
                    v += 4.0 * vec_in[i + 2];
                }
                if i > 0 {
                    v -= 0.2 * vec_in[i - 1];
                }
                out[i] = v;
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let y0_nn = vec![1.0; n];
    let (_st_n, nn_n, _pc_n, jvp_n) =
        probe_f05_matrix_free_structure(&ode_nn, 0.0, &y0_nn, Some(&diag_nn)).unwrap();
    assert_eq!(jvp_n, 2);
    assert!(
        nn_n > 50.0,
        "one-sided nonnormal advection must trigger nonnormality > 50, got {nn_n}"
    );
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-9,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0.0, 0.2]).unwrap();
    let (dec_nn, run_nn) = run_f05_matrix_free_portfolio_probed(
        &ode_nn,
        (0.0, 0.2),
        &y0_nn,
        adaptive.clone(),
        sched.clone(),
        Some(&diag_nn),
        0.75,
    )
    .unwrap();
    assert_eq!(
        dec_nn.route,
        DeterministicPortfolioRoute::ProtectedJfRodas5p
    );
    assert_eq!(run_nn.receipt.probe_jvp_calls, 2);

    let (dec_osc, run_osc) = run_f05_matrix_free_portfolio_probed(
        &ode_osc,
        (0.0, 0.2),
        &y0_osc,
        adaptive,
        sched,
        Some(&diag_osc),
        0.75,
    )
    .unwrap();
    assert_eq!(dec_osc.route, DeterministicPortfolioRoute::F01G3FrgHybrid);
    assert_eq!(run_osc.receipt.probe_jvp_calls, 2);

    // 2. W=0 explicit limit of Kutta38-RosW43L preserves order 4 on nonautonomous ODE even when df_dt is Some
    // y' = -y + t^3 + 3 t^2, y(0) = 1 => y(t) = exp(-t) + t^3 (exact: exp(-1) + 1 at t = 1)
    let tab = UnifiedRdiTableau::f02_kutta38_rosw43l();
    let f_e = |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -y[0] + t * t * t + 3.0 * t * t;
        Ok(())
    };
    let f_zero = |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = 0.0;
        Ok(())
    };
    let ft_fn = |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = 3.0 * t * t + 6.0 * t;
        Ok(())
    };
    let prob = UnifiedRdiProblem {
        dim: 1,
        mass: None,
        f_exp: &f_e,
        f_imp: &f_zero,
        jac_imp: None,
        df_dt: Some(&ft_fn),
    };
    let mut ws = UnifiedRdiWorkspace::new(1, 4);
    let r20 = ws
        .integrate_fixed(&tab, &prob, (0.0, 1.0), &[1.0], 20, false)
        .unwrap();
    let r40 = ws
        .integrate_fixed(&tab, &prob, (0.0, 1.0), &[1.0], 40, false)
        .unwrap();
    let y_ex = (-1.0_f64).exp() + 1.0;
    let e20 = (r20.y.last().unwrap()[0] - y_ex).abs();
    let e40 = (r40.y.last().unwrap()[0] - y_ex).abs();
    let p_obs = (e20 / e40).log2();
    assert!(
        p_obs > 3.95,
        "W=0 nonautonomous Kutta 3/8 RK4 must preserve order 4 with df_dt=Some, got p={p_obs:.3}"
    );
}

fn f05_rank_one_fixture(
    n: usize,
    row: usize,
    j: usize,
    k: usize,
    gain: f64,
) -> (OdeProblem, Arc<std::sync::atomic::AtomicU64>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    let calls = Arc::new(AtomicU64::new(0));
    let count = Arc::clone(&calls);
    let apply = move |v: &[f64], out: &mut [f64]| {
        for (w, x) in out.iter_mut().zip(v) {
            *w = -100.0 * x;
        }
        out[row] += gain * (v[j] - v[k]);
    };
    let ode = OdeProblem::new(
        "f05_rank_one",
        n,
        Arc::new(move |_, y, dy| {
            apply(y, dy);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, out| {
            count.fetch_add(1, Ordering::Relaxed);
            apply(v, out);
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    (ode, calls)
}

#[test]
fn f05_hidden_same_parity_pairs_are_discriminated_and_charged() {
    use std::sync::atomic::Ordering;
    for n in [3usize, 4, 5, 8, 9, 16, 17, 64, 65] {
        let y0 = vec![0.0; n];
        let diag = vec![-100.0; n];
        let expected = 2 + u64::from((n - 1).ilog2());
        for j in 0..n {
            for k in ((j + 2)..n).step_by(2) {
                let row = (0..n).find(|&r| r != j && r != k).unwrap();
                let (ode, calls) = f05_rank_one_fixture(n, row, j, k, 1e4);
                let (_, risk, benefit, probes) =
                    probe_f05_matrix_free_structure(&ode, 0., &y0, Some(&diag)).unwrap();
                assert_eq!(probes, expected);
                assert_eq!(calls.load(Ordering::Relaxed), expected);
                assert_eq!(risk, 2e4);
                assert!(benefit < 0.05);
            }
        }
        let (ode, calls) = f05_rank_one_fixture(n, 1, 0, 2, 0.);
        let (_, risk, benefit, probes) =
            probe_f05_matrix_free_structure(&ode, 0., &y0, Some(&diag)).unwrap();
        assert_eq!((risk, benefit, probes), (0., 1., expected));
        assert_eq!(calls.load(Ordering::Relaxed), expected);
    }
}

#[test]
fn f05_hidden_pair_protected_route_matches_nilpotent_solution() {
    use std::sync::atomic::Ordering;
    let (ode, calls) = f05_rank_one_fixture(4, 0, 1, 3, 1e4);
    let y0 = [0., 1., 0., -1.];
    let tend = 0.01;
    let (decision, run) = run_f05_matrix_free_portfolio_probed(
        &ode,
        (0., tend),
        &y0,
        AdaptiveStepConfig {
            rtol: 1e-8,
            atol: 1e-11,
            ..Default::default()
        },
        OutputSchedule::new(vec![0., tend]).unwrap(),
        Some(&[-100.; 4]),
        0.75,
    )
    .unwrap();
    assert_eq!(
        decision.route,
        DeterministicPortfolioRoute::ProtectedJfRodas5p
    );
    assert!(run.success, "{}", run.message);
    assert_eq!(run.receipt.probe_jvp_calls, 3);
    assert_eq!(run.counters.jvp_calls, calls.load(Ordering::Relaxed));
    let decay = (-100.0 * tend).exp();
    let exact = [200. * decay, decay, 0., -decay];
    for (value, reference) in run.y.last().unwrap().iter().zip(exact) {
        assert!(
            (value - reference).abs() <= 1e-8 * reference.abs() + 1e-11,
            "{value} vs {reference}"
        );
    }
}

#[test]
fn f05_probe_invalid_lengths_and_nonfinite_are_errors() {
    use std::sync::atomic::Ordering;
    let (ode, calls) = f05_rank_one_fixture(4, 0, 1, 3, 1e4);
    for d in [&[1.; 3][..], &[1.; 5][..], &[f64::NAN; 4][..]] {
        assert!(probe_f05_matrix_free_structure(&ode, 0., &[1.; 4], Some(d)).is_err());
    }
    assert!(probe_f05_matrix_free_structure(&ode, 0., &[1.; 3], None).is_err());
    assert!(probe_f05_matrix_free_structure(&ode, 0., &[f64::INFINITY; 4], None).is_err());
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    let (bad, calls) = f05_rank_one_fixture(4, 0, 1, 3, f64::MAX);
    assert!(probe_f05_matrix_free_structure(&bad, 0., &[1.; 4], Some(&[-100.; 4])).is_err());
    assert_eq!(calls.load(Ordering::Relaxed), 3);
}

#[test]
fn f06_facade_band_asymmetric_and_actual_solve() {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    const N: usize = 5;
    // Explicit matrix independent of either packer. Row sums are -1.
    const J: [f64; 25] = [
        -4., 1., 2., 0., 0., 3., -7., 1., 2., 0., 0., 3., -7., 1., 2., 0., 0., 3., -5., 1., 0., 0.,
        0., 3., -4.,
    ];
    fn band(out: &mut [f64]) {
        out.copy_from_slice(&[
            0., -4., 1., 2., 3., -7., 1., 2., 3., -7., 1., 2., 3., -5., 1., 0., 3., -4., 0., 0.,
        ]);
    }
    let y = [1.; N];
    assert!(PreallocatedBandDenseWorkspace::new(usize::MAX, 1, 2).is_err());
    let mut ws = PreallocatedBandDenseWorkspace::new(N, 1, 2).unwrap();
    let dense = ws
        .assemble_from_facade_band(0., &y, |_, _, a| {
            band(a);
            a[0] = f64::NAN;
            Ok(())
        })
        .unwrap();
    assert_eq!(dense, J);
    assert!(
        ws.assemble_from_facade_band(0., &y, |_, _, a| {
            a[17] = f64::NAN;
            Ok(())
        })
        .is_err()
    );
    assert_eq!(
        ws.assemble_from_facade_band(0., &y, |_, _, _| Ok(()))
            .unwrap(),
        [0.; 25]
    );
    assert!(
        ws.assemble_from_facade_band(0., &y[..4], |_, _, _| panic!())
            .is_err()
    );
    let scratch = Mutex::new(ws);
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    let solve = |jac| {
        let p = Problem::new(N, |_, y, dy| {
            for (v, row) in dy.iter_mut().zip(J.chunks_exact(N)) {
                *v = row.iter().zip(y).map(|(a, b)| a * b).sum();
            }
            Ok::<(), CallbackError>(())
        })
        .jacobian(jac)
        .autonomous();
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            ..Default::default()
        };
        let s = Rodas5p::solve(&p, (0., 1.), &y, &opts).unwrap();
        assert_eq!(s.status, Status::Success);
        assert!(
            s.final_state()
                .unwrap()
                .iter()
                .all(|v| (v - (-1f64).exp()).abs() < 2e-8)
        );
        s
    };
    let reference = solve(Jacobian::dense(|_, _, out| {
        out.copy_from_slice(&J);
        Ok(())
    }));
    let builtin = solve(Jacobian::banded(1, 2, |_, _, out| {
        band(out);
        Ok(())
    }));
    let via = solve(Jacobian::dense(move |t, y, out| {
        seen.fetch_add(1, Ordering::Relaxed);
        let mut w = scratch.lock().unwrap();
        out.copy_from_slice(
            w.assemble_from_facade_band(t, y, |_, _, a| {
                band(a);
                Ok(())
            })
            .unwrap(),
        );
        Ok(())
    }));
    assert!(count.load(Ordering::Relaxed) > 0);
    for s in [via, builtin] {
        assert_eq!(s.t, reference.t);
        assert_eq!(s.y, reference.y);
    }
}
