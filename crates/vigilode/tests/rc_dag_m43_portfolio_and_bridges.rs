//! Contract tests for opt-in `composite_portfolio` (`MINOR-J10-01/02`, `M44` deterministic
//! contraction-benefit routing & `exact_exit=false` refinement) and `module_bridges`
//! (`SEARCH_KO.md` §2 priority groups 1–7 with runtime activation counters & ablations).

use std::sync::Arc;

use rodas5p_core::{CoreResult, DenseMatrix};
use rodas5p_integrators::{
    AdaptiveStepConfig, DampedRotationBlock, OdeProblem, OutputSchedule, StagePreconditioner,
};
use vigilode::composite_portfolio::{
    CompositePortfolioCandidate, CompositePortfolioConfig, CompositePortfolioWorkspace,
    DiagonalShiftPreconditioner,
};
use vigilode::module_bridges::{
    run_priority1_low_depth_row_bridge, run_priority2_singular_pencil_bridge,
    run_priority3_event_reset_hybrid_bridge, run_priority4_stage_dual_enclosure_adjoint_bridge,
    run_priority5_shared_shift_quotient_phi_bridge, run_priority6_chart_collective_mol_bridge,
    run_priority7_continuation_fourier_bridge,
};

fn make_stiff_osc_problem(n: usize) -> (OdeProblem, Vec<f64>, Vec<f64>) {
    assert!(n >= 4 && n.is_multiple_of(2));
    let mut diag = vec![0.0_f64; n];
    for i in 0..(n / 2) {
        let lam = -10.0 - 40.0 * (i as f64);
        diag[2 * i] = lam;
        diag[2 * i + 1] = lam;
    }
    let diag_rhs = diag.clone();
    let diag_jvp = diag.clone();
    let diag_jac = diag.clone();
    let ode = OdeProblem::new(
        "m43_stiff_osc",
        n,
        Arc::new(move |_t, y, out| {
            for i in 0..(n / 2) {
                let d = diag_rhs[2 * i];
                let w = 20.0 + 10.0 * (i as f64);
                out[2 * i] = d * y[2 * i] - w * y[2 * i + 1];
                out[2 * i + 1] = w * y[2 * i] + d * y[2 * i + 1];
            }
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t, _y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            let s = m.as_mut_slice();
            for i in 0..(n / 2) {
                let d = diag_jac[2 * i];
                let w = 20.0 + 10.0 * (i as f64);
                s[(2 * i) * n + (2 * i)] = d;
                s[(2 * i) * n + (2 * i + 1)] = -w;
                s[(2 * i + 1) * n + (2 * i)] = w;
                s[(2 * i + 1) * n + (2 * i + 1)] = d;
            }
            Ok(m)
        })),
        Some(Arc::new(move |_t, _y, v, out| {
            for i in 0..(n / 2) {
                let d = diag_jvp[2 * i];
                let w = 20.0 + 10.0 * (i as f64);
                out[2 * i] = d * v[2 * i] - w * v[2 * i + 1];
                out[2 * i + 1] = w * v[2 * i] + d * v[2 * i + 1];
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .expect("valid ode");
    let y0: Vec<f64> = (0..n).map(|i| if i % 2 == 0 { 1.0 } else { 0.5 }).collect();
    (ode, y0, diag)
}

#[test]
fn minor_j10_01_and_02_guards_reject_subnormal_shift_invalid_alpha_and_bad_span() {
    let mut pc = DiagonalShiftPreconditioner::new(vec![-10.0, -20.0], 0.75).unwrap();
    // Subnormal shift whose reciprocal 1.0 / shift overflows to +Inf must be rejected
    assert!(pc.prepare(f64::MIN_POSITIVE * 1e-10).is_err());
    assert!(pc.prepare(0.0).is_err());
    assert!(pc.prepare(f64::NAN).is_err());
    assert!(pc.prepare(10.0).is_ok());

    let (ode, y0, diag) = make_stiff_osc_problem(8);
    let cfg = CompositePortfolioConfig {
        deterministic_probe_alpha_hat: Some(f64::NAN),
        ..Default::default()
    };
    let mut ws = CompositePortfolioWorkspace::new(
        &ode,
        CompositePortfolioCandidate::CompositePortfolioV2Deterministic,
        Some(Box::new(
            DiagonalShiftPreconditioner::new(diag.clone(), 0.75).unwrap(),
        )),
        cfg,
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig::legacy_rodas(1e-9, 1e-7, 1e-3, 2000, 0.25).unwrap();
    let sched_02 = OutputSchedule::new(vec![0.0, 0.2]).unwrap();
    let run = ws
        .integrate_observed(&ode, (0.0, 0.2), &y0, &adaptive, &sched_02)
        .unwrap();
    assert!(run.success);
    assert!(
        run.receipt.pc_abstained,
        "NaN alpha_hat must safely abstain"
    );
    assert_eq!(
        run.receipt.selected_route,
        "abstain_pc_invalid_alpha_hat_to_frg_poly1_no_pc"
    );

    // MINOR-J10-02: backward t_span fails cleanly BEFORE running probe (last_receipt stays None)
    assert!(
        ws.integrate_observed(&ode, (0.2, 0.0), &y0, &adaptive, &sched_02)
            .is_err()
    );
    assert!(ws.last_receipt().is_none());
}

#[test]
fn composite_portfolio_v2_deterministic_zero_route_flips_and_exact_exit_false_accurate() {
    let (ode, y0, diag) = make_stiff_osc_problem(12);
    let cfg = CompositePortfolioConfig::default();
    let adaptive = AdaptiveStepConfig::legacy_rodas(1e-10, 1e-8, 1e-3, 4000, 0.1).unwrap();
    let sched = OutputSchedule::new(vec![0.0, 0.25]).unwrap();

    let mut ws_v2 = CompositePortfolioWorkspace::new(
        &ode,
        CompositePortfolioCandidate::CompositePortfolioV2Deterministic,
        Some(Box::new(
            DiagonalShiftPreconditioner::new(diag.clone(), 0.75).unwrap(),
        )),
        cfg,
    )
    .unwrap();
    let first = ws_v2
        .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
        .unwrap();
    assert!(first.success);
    assert!(first.receipt.deterministic_routing);

    for _ in 0..5 {
        let rep = ws_v2
            .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
            .unwrap();
        assert_eq!(rep.receipt.selected_route, first.receipt.selected_route);
        assert_eq!(rep.y, first.y, "deterministic v2 must be bit-reproducible");
    }

    let mut ws_ex = CompositePortfolioWorkspace::new(
        &ode,
        CompositePortfolioCandidate::FrgExactExitFalseProj16Poly1,
        Some(Box::new(
            DiagonalShiftPreconditioner::new(diag, 0.75).unwrap(),
        )),
        cfg,
    )
    .unwrap();
    let ex_run = ws_ex
        .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
        .unwrap();
    assert!(ex_run.success);

    // Compare against exact analytical solution of 2x2 damped-oscillator blocks
    let y_end = ex_run.y.last().unwrap();
    let t = 0.25;
    let mut max_err = 0.0_f64;
    for i in 0..6 {
        let d = -10.0 - 40.0 * (i as f64);
        let w = 20.0 + 10.0 * (i as f64);
        let ed = (d * t).exp();
        let c = (w * t).cos();
        let s = (w * t).sin();
        let ex0 = ed * (c * y0[2 * i] - s * y0[2 * i + 1]);
        let ex1 = ed * (s * y0[2 * i] + c * y0[2 * i + 1]);
        max_err = max_err
            .max((y_end[2 * i] - ex0).abs())
            .max((y_end[2 * i + 1] - ex1).abs());
    }
    assert!(max_err < 1e-8, "exact_exit=false max_err={max_err}");
}

#[test]
fn module_bridges_all_7_priority_groups_activate_and_ablate_cleanly() {
    // Priority 1: M03 Low-Depth ROW vs depth-8 baseline
    let (ode, y0, _) = make_stiff_osc_problem(4);
    let (y_row, r1_on) = run_priority1_low_depth_row_bridge(&ode, 0.0, &y0, 0.01, 5, true).unwrap();
    let (y_base, r1_off) =
        run_priority1_low_depth_row_bridge(&ode, 0.0, &y0, 0.01, 5, false).unwrap();
    assert_eq!(r1_on.active_calls, 5);
    assert_eq!(r1_on.auxiliary_metric, 5.0);
    assert_eq!(r1_off.auxiliary_metric, 8.0);
    let diff1 = y_row
        .iter()
        .zip(&y_base)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(diff1 < 1e-5, "P1 ROW vs RODAS5P diff={diff1}");

    // Priority 2: M18+M05 singular pencil without inverting M
    let mass = [1.0, 0.0, 0.0, 0.0]; // singular index-1 mass
    let jac = [-2.0, 1.0, 1.0, -1.0];
    let rhs = [3.0, 0.5];
    let (x_s, r2_on) = run_priority2_singular_pencil_bridge(&mass, &jac, &rhs, 10.0, true).unwrap();
    let (x_u, r2_off) =
        run_priority2_singular_pencil_bridge(&mass, &jac, &rhs, 10.0, false).unwrap();
    assert!(r2_on.active_calls >= 2 && r2_on.max_error_or_residual < 1e-14);
    assert!(r2_off.max_error_or_residual < 1e-14);
    assert!((x_s[0] - x_u[0]).abs() < 1e-14 && (x_s[1] - x_u[1]).abs() < 1e-14);

    // Priority 3: M17+M24+M22+M23 event reset transaction
    let (y_res, te, r3_on) =
        run_priority3_event_reset_hybrid_bridge(2.0, 1.5, 0.5, 1.0, 2.0, true).unwrap();
    let (_, _, r3_off) =
        run_priority3_event_reset_hybrid_bridge(2.0, 1.5, 0.5, 1.0, 2.0, false).unwrap();
    assert!(te.is_some());
    assert!(r3_on.active_calls == 2 && r3_on.auxiliary_metric >= 1.0);
    assert!(
        r3_on.max_error_or_residual < 1e-8,
        "P3 err={}",
        r3_on.max_error_or_residual
    );
    assert!(r3_off.active_calls == 1 && y_res > 0.0);

    // Priority 4: M10+M11+M21 stage dual + enclosure + adjoint check
    let l_mat = [4.0, -1.0, 0.5, 3.0];
    let r_vec = [1e-4, -2e-4];
    let g_vec = [1.0, 2.0];
    let (dual_val, bound, r4_on) =
        run_priority4_stage_dual_enclosure_adjoint_bridge(&l_mat, &r_vec, &g_vec, true).unwrap();
    let (fwd_val, _, r4_off) =
        run_priority4_stage_dual_enclosure_adjoint_bridge(&l_mat, &r_vec, &g_vec, false).unwrap();
    assert!(r4_on.active_calls == 3 && r4_on.max_error_or_residual < 1e-14);
    assert!((dual_val - fwd_val).abs() < 1e-14);
    assert!(dual_val.abs() <= bound + 1e-15);
    assert_eq!(r4_off.active_calls, 1);

    // Priority 5: M06+M07+M08 shared-shift resolvent + quotient phi
    let blocks = [
        DampedRotationBlock {
            damping: 2.0,
            frequency: 15.0,
        },
        DampedRotationBlock {
            damping: 5.0,
            frequency: 30.0,
        },
    ];
    let (_, r5_on) = run_priority5_shared_shift_quotient_phi_bridge(
        &blocks,
        0.05,
        0.1,
        &[1.0, 0.0, 0.5, -0.5],
        &[0.2, 0.1, -0.3, 0.4],
        true,
    )
    .unwrap();
    let (_, r5_off) = run_priority5_shared_shift_quotient_phi_bridge(
        &blocks,
        0.05,
        0.1,
        &[1.0, 0.0, 0.5, -0.5],
        &[0.2, 0.1, -0.3, 0.4],
        false,
    )
    .unwrap();
    assert!(r5_on.active_calls == 2 && r5_on.max_error_or_residual < 1e-14);
    assert!(
        r5_off.max_error_or_residual > 1e-2,
        "Euler ablation should expose phase error"
    );

    // Priority 6: M12+M13+M19+M20 moving chart + collective packet + MOL
    let r6_on = run_priority6_chart_collective_mol_bridge(16, 4, 0.7, 0.3, true).unwrap();
    let r6_off = run_priority6_chart_collective_mol_bridge(16, 4, 0.7, 0.3, false).unwrap();
    assert_eq!(r6_on.active_calls, 4);
    assert_eq!(r6_off.active_calls, 1);
    assert!(r6_on.max_error_or_residual < 1e-14);

    // Priority 7: M14+M15+M16 continuation patch + damped homotopy (explicitly non-G0 Newton flag)
    let (_, r7_on) = run_priority7_continuation_fourier_bridge(0.4, true).unwrap();
    let (_, r7_off) = run_priority7_continuation_fourier_bridge(0.4, false).unwrap();
    assert!(r7_on.uses_newton_or_homotopy && !r7_off.uses_newton_or_homotopy);
    assert!(r7_on.max_error_or_residual < 1e-14 && r7_off.max_error_or_residual > 1e-2);
}
