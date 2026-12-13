//! Permanent M20 (`order`) regression & contract test suite for VIGILODE-RC-PRODUCTION-DAG.
//!
//! Locks:
//! 1. All 4 RDI blind-spot counterexamples (`color-balanced`, `embedded`, `dense-interior`,
//!    `compose-blind-spots`) + `ARK4(3)6L[2]SA` baseline + 2-stage direct additive counterexample.
//! 2. `H2` Richardson stiff failure witness (`MixedReadout::Richardson5` nonstiff order ~5 vs
//!    stiff Prothero-Robinson `PR2` order collapse << 5, failing G0 >= 4.8).
//! 3. `PTSW2B` order-2 Peer-W control invariants (explicitly never promoted to G0, order 2 < 4.8,
//!    nilpotent L-stable stiff limit matrix, empirical order ~2).
//! 4. `raw-U <-> K` stage representation invariance (`U = S K`, `S = Gamma = (I/gamma - C)^{-1}`)
//!    against native `Rodas5p` stage outputs on both regular nonautonomous ODE and singular-mass
//!    index-1 DAE (`M = diag(1, 1, 0)`).
//! 5. `G2` stage-8 `A[7][6] in {0, 999/1000, 1001/1000}` falsification (nonlinear order-5 tree
//!    `t5_7`, stiff accuracy `beta[7] != b`, index-1 DAE Roche condition, and native nonlinear
//!    ODE/DAE degradation).
//! 6. Time-reversal (`t_end < t_0`) typed refusals and singular-mass index-1 DAE dense event
//!    location vs `solve_mass_fast` event refusal (`MassFastRefusal::Events`).

use std::sync::Arc;

use rodas5p_core::frg_imex_algebra::{
    ARK4_3_6L2SA_TABLEAU, PartitionedImexTableau, verify_partitioned_imex_order4,
};
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{
    DenseMatrix, LinearMethod, LinearSolverConfig, LuFactorization, WorkCounters,
    rodas5p_coefficients,
};
use rodas5p_integrators::rdi_mixed::{MixedReadout, MixedWorkspace};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastDenseSegments, ImexSplitProblem, OdeProblem, ParallelExecution,
    SparseDirectImexLinear, SparseLinearPart, ptsw2b, raw_stage_allowance, rodas5p_dense_output,
    sequential_gamma, sequential_step,
};
use vigilode::{
    Atol, CallbackError, Direction, InteriorError, Jacobian, Options, Problem, Rodas5p, Status,
    VigilODE,
};

fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
}

fn apply_rdi_edits(edits: &[(&str, usize, Option<usize>, i8)]) -> PartitionedImexTableau<6> {
    let mut tab = ARK4_3_6L2SA_TABLEAU;
    for &(field, row, col, units) in edits {
        let delta = f64::from(units) / 64.0;
        match (field, col) {
            ("a_exp", Some(j)) => tab.a_exp[row][j] += delta,
            ("a_imp", Some(j)) => tab.a_imp[row][j] += delta,
            ("b_hat", None) => tab.b_hat[row] += delta,
            ("dense_d1", None) => tab.dense_d1[row] += delta,
            ("dense_d2", None) => tab.dense_d2[row] += delta,
            _ => panic!("unsupported RDI edit field {field}"),
        }
    }
    tab
}

/// Lock all 4 RDI blind-spot counterexamples plus baseline and the 2-stage direct additive
/// noncommuting cross-term counterexample.
#[test]
fn m20_lock_all_4_rdi_blind_spot_counterexamples_and_additive_cross_term() {
    // Baseline ARK4(3)6L[2]SA passes full directed-interval order-4 + L-stable + dense-3 screen.
    let base_rep =
        verify_partitioned_imex_order4(&ARK4_3_6L2SA_TABLEAU).expect("baseline finite report");
    assert!(
        base_rep.passes_order4_l_stable(1e-12),
        "baseline ARK4(3)6L[2]SA must pass directed-interval order-4 screen"
    );

    // 1. color-balanced: escapes equal scalar-main, breaks stiff embedded limit (b_hat_blowup = -8091305/3092754432).
    let cb_tab = apply_rdi_edits(&[
        ("a_exp", 3, Some(0), 1),
        ("a_exp", 3, Some(1), -1),
        ("a_imp", 3, Some(0), -1),
        ("a_imp", 3, Some(1), 1),
    ]);
    assert!(
        verify_partitioned_imex_order4(&cb_tab).is_err(),
        "RDI color-balanced counterexample must be rejected by directed-interval verifier"
    );

    // 2. embedded: escapes equal scalar-main, breaks embedded order & stiff limit (b_hat_blowup = 1/32).
    let emb_tab = apply_rdi_edits(&[("b_hat", 0, None, 1), ("b_hat", 1, None, -1)]);
    assert!(
        verify_partitioned_imex_order4(&emb_tab).is_err(),
        "RDI embedded counterexample must be rejected by directed-interval verifier"
    );

    // 3. dense-interior: escapes main & embedded & endpoint probes, breaks interior dense order-3 & stiff blowup.
    let dense_tab = apply_rdi_edits(&[("dense_d1", 0, None, 1), ("dense_d2", 0, None, -1)]);
    let dense_rep = verify_partitioned_imex_order4(&dense_tab)
        .expect("dense-interior produces finite report with broken dense metrics");
    assert!(
        !dense_rep.passes_order4_l_stable(1e-12),
        "RDI dense-interior counterexample must fail passes_order4_l_stable"
    );
    assert!(
        dense_rep.max_order4_tree_err <= 1e-12 && dense_rep.max_embedded_order3_err <= 1e-12,
        "dense-interior must preserve main/embedded trees while breaking dense interior"
    );
    assert!(
        dense_rep.max_dense_order3_err >= 0.0156
            && dense_rep.max_dense_stiff_blowup_coeff >= 0.0156,
        "dense-interior defect must be detected (>= 1/64 = 0.015625)"
    );

    // 4. compose-blind-spots: composition of all three blind-spot edits, rejected with stiff blowup.
    let comp_tab = apply_rdi_edits(&[
        ("a_exp", 3, Some(0), 1),
        ("a_exp", 3, Some(1), -1),
        ("a_imp", 3, Some(0), -1),
        ("a_imp", 3, Some(1), 1),
        ("b_hat", 0, None, 1),
        ("b_hat", 1, None, -1),
        ("dense_d1", 0, None, 1),
        ("dense_d2", 0, None, -1),
    ]);
    assert!(
        verify_partitioned_imex_order4(&comp_tab).is_err(),
        "RDI compose-blind-spots counterexample must be rejected by directed-interval verifier"
    );

    // Direct 2-stage additive cross-term counterexample (REPORT_KO.md#L33):
    // Method 1: a21=1, b1=(1/2, 1/2), c1=(0, 1); Method 2: a21=2, b2=(3/4, 1/4), c2=(0, 2).
    let b1 = [0.5_f64, 0.5];
    let c1 = [0.0_f64, 1.0];
    let b2 = [0.75_f64, 0.25];
    let c2 = [0.0_f64, 2.0];
    assert!((b1[0] * c1[0] + b1[1] * c1[1] - 0.5).abs() < 1e-15);
    assert!((b2[0] * c2[0] + b2[1] * c2[1] - 0.5).abs() < 1e-15);
    let cross12 = b1[0] * c2[0] + b1[1] * c2[1];
    let cross21 = b2[0] * c1[0] + b2[1] * c1[1];
    assert!((cross12 - 1.0).abs() < 1e-15 && (cross21 - 0.25).abs() < 1e-15);
    let h2_coeff = (b1[1] + b2[1]) * (c1[1] + c2[1]);
    assert!(
        (h2_coeff - 2.25).abs() < 1e-15 && (h2_coeff - 2.0).abs() > 0.2,
        "naive additive sum yields h^2 coeff 9/4 != 2"
    );
}

/// Lock the H2 Richardson stiff failure witness: order ~5 on nonstiff NL2, severe stiff order
/// collapse (<< 5, far below G0 >= 4.8) on stiff Prothero-Robinson PR2.
#[test]
fn m20_lock_h2_richardson_stiff_failure_witness() {
    let a_mat = [[-1.0_f64, 0.4], [0.7, -2.0]];
    let q_vec = [0.1_f64, -0.08];
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let mv2 = |m: [[f64; 2]; 2], x: &[f64]| {
        [
            m[0][0] * x[0] + m[0][1] * x[1],
            m[1][0] * x[0] + m[1][1] * x[1],
        ]
    };

    let run_rich = |l_mat: [[f64; 2]; 2], n_steps: usize| -> f64 {
        let imex = ImexSplitProblem::new(
            "h2_witness",
            2,
            false,
            Arc::new(move |t, y, out| {
                let gt = g_fn(t);
                let gd = gp_fn(t);
                let lg = mv2(l_mat, &gt);
                let e = [y[0] - gt[0], y[1] - gt[1]];
                let ae = mv2(a_mat, &e);
                out[0] = gd[0] - lg[0] + ae[0] + q_vec[0] * e[0] * e[0];
                out[1] = gd[1] - lg[1] + ae[1] + q_vec[1] * e[1] * e[1];
                Ok(())
            }),
        )
        .unwrap();
        let lp = SparseLinearPart::new(
            2,
            2,
            vec![0, 2, 4],
            vec![0, 1, 0, 1],
            vec![l_mat[0][0], l_mat[1][0], l_mat[0][1], l_mat[1][1]],
        )
        .unwrap();
        let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::default()).unwrap();
        let mut ws = MixedWorkspace::new(2, MixedReadout::Richardson5).unwrap();
        let cfg = AdaptiveStepConfig {
            atol: 1e-12,
            rtol: 1e-10,
            initial_step: 0.1,
            max_attempts: 4096,
            ..Default::default()
        };
        let y0 = g_fn(0.0);
        let res = ws
            .integrate(
                &imex,
                &mut lin,
                (0.0, 0.5),
                &y0,
                &cfg,
                &[0.0, 0.5],
                Some(n_steps),
            )
            .unwrap();
        assert!(res.success);
        max_abs_diff(&res.final_state, &g_fn(0.5))
    };

    // Nonstiff NL2 achieves order ~5 (> 4.8).
    let nl2 = [[-4.0, 1.0], [0.4, -6.0]];
    let e_nl_16 = run_rich(nl2, 16);
    let e_nl_32 = run_rich(nl2, 32);
    let order_nl = (e_nl_16 / e_nl_32).log2();
    assert!(
        order_nl > 4.8,
        "nonstiff NL2 Richardson5 order expected > 4.8, got {order_nl:.3}"
    );

    // Stiff PR2 suffers severe order reduction (< 2.5, failing nominal order 5 and G0 >= 4.8).
    let pr2 = [[-400.0, 20.0], [0.0, -1600.0]];
    let e_pr_16 = run_rich(pr2, 16);
    let e_pr_32 = run_rich(pr2, 32);
    let order_pr = (e_pr_16 / e_pr_32).log2();
    assert!(
        order_pr < 2.5 && e_pr_32 > 1e-5,
        "stiff PR2 must exhibit H2 Richardson order collapse (< 2.5), got order={order_pr:.3}, err={e_pr_32:e}"
    );
}

/// Lock PTSW2B order-2 Peer-W control invariants: NEVER promoted to G0 (order 2 < 4.8).
#[test]
fn m20_lock_ptsw2b_order2_control_never_g0() {
    let id = ptsw2b::identity();
    assert_eq!(ptsw2b::FORMAL_ORDER, 2);
    assert_eq!(ptsw2b::STAGES, 2);
    assert!(
        (ptsw2b::FORMAL_ORDER as f64) < 4.8,
        "PTSW2B order 2 is strictly below G0 >= 4.8 threshold and must never be promoted to G0"
    );
    assert!(
        !id.default_routed,
        "PTSW2B control must never be default routed"
    );
    assert_eq!(ptsw2b::ACCEPTED_STEP_CEILING_VS_RODAS5P, 1.10);

    // Verify stiff limit matrix is nilpotent (M_inf^3 == 0, L-stability).
    let m = ptsw2b::stiff_limit_matrix();
    let mut m2 = [[0.0_f64; 3]; 3];
    let mut m3 = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                m2[i][j] += m[i][k] * m[k][j];
            }
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                m3[i][j] += m2[i][k] * m[k][j];
            }
        }
    }
    let m3_max = m3.iter().flatten().map(|x| x.abs()).fold(0.0_f64, f64::max);
    assert!(
        m3_max < 1e-13,
        "PTSW2B stiff_limit_matrix^3 = {m3_max:e} must vanish"
    );

    // Empirical convergence order is strictly ~2 (never G0 order >= 4.8) under constant-step march.
    let exact = |t: f64| [(-0.5 * t).exp(), (-1.2 * t).exp()];
    let ode = OdeProblem::new(
        "ptsw2b_order_check",
        2,
        Arc::new(|_t, y, out| {
            out[0] = -0.5 * y[0];
            out[1] = -1.2 * y[1];
            Ok(())
        }),
        None,
        Some(Arc::new(|_, _| {
            DenseMatrix::from_vec_rows(vec![vec![-0.5, 0.0], vec![0.0, -1.2]])
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let exec = ParallelExecution::sequential();
    let c = ptsw2b::nodes();
    let run_exact_n = |n: usize| -> f64 {
        let h = 1.0 / (n as f64);
        let mut cnt = WorkCounters::default();
        let mut st = ptsw2b::State {
            t: 0.0,
            u: vec![1.0, 1.0],
            k_prev: [0, 1].map(|i| {
                let ti = (c[i] - 1.0) * h;
                let yi = exact(ti);
                vec![-0.5 * yi[0], -1.2 * yi[1]]
            }),
            h_prev: h,
        };
        for _ in 0..n {
            st = ptsw2b::advance(&ode, &st, h, &exec, &mut cnt).unwrap().next;
        }
        max_abs_diff(&st.u, &exact(st.t))
    };
    let e20 = run_exact_n(20);
    let e40 = run_exact_n(40);
    let e80 = run_exact_n(80);
    let ord1 = (e20 / e40).log2();
    let ord2 = (e40 / e80).log2();
    assert!(
        (1.85..2.25).contains(&ord1) && (1.90..2.15).contains(&ord2),
        "PTSW2B empirical order must stay near 2 (control only), got {ord1:.3}, {ord2:.3}"
    );
    // Also confirm self-contained ptsw2b::start + advance advances accurately without panicking.
    let mut cnt_s = WorkCounters::default();
    let st0 = ptsw2b::start(&ode, 0.0, &[1.0, 1.0], 0.025, &mut cnt_s).unwrap();
    let st1 = ptsw2b::advance(&ode, &st0, 0.025, &exec, &mut cnt_s)
        .unwrap()
        .next;
    assert!(max_abs_diff(&st1.u, &exact(st1.t)) < 1e-4);
}

fn raw_u_direct_step(
    problem: &OdeProblem,
    t: f64,
    y0: &[f64],
    h: f64,
    a76_override: Option<f64>,
) -> (Vec<Vec<f64>>, Vec<f64>, Vec<f64>, FastDenseSegments) {
    let rc = rodas5p_coefficients().unwrap();
    let n = problem.dimension;
    let s = rc.stages();
    let mut cnt = WorkCounters::default();
    let jac = problem.dense_jacobian(t, y0, &mut cnt).unwrap();
    let ft0 = problem.eval_partial_t(t, y0, &mut cnt).unwrap();
    let mass = problem
        .mass_matrix
        .clone()
        .unwrap_or_else(|| DenseMatrix::identity(n));
    let w = mass.sub(&jac.scale(h * rc.gamma)).unwrap();
    let lu = LuFactorization::new(&w).unwrap();
    let mut u = vec![vec![0.0; n]; s];
    for i in 0..s {
        let mut yi = y0.to_vec();
        let mut cmix = vec![0.0; n];
        for j in 0..i {
            let aij = if i == 7 && j == 6 {
                a76_override.unwrap_or(rc.a[(i, j)])
            } else {
                rc.a[(i, j)]
            };
            let cij = rc.c_matrix[(i, j)];
            for q in 0..n {
                yi[q] += aij * u[j][q];
                cmix[q] += cij * u[j][q];
            }
        }
        let fi = problem.eval_rhs(t + rc.c[i] * h, &yi, &mut cnt).unwrap();
        let m_cmix = mass.matvec(&cmix).unwrap();
        let mut rhs = vec![0.0; n];
        for q in 0..n {
            rhs[q] = h * rc.gamma * fi[q]
                + rc.gamma * m_cmix[q]
                + h * h * rc.gamma * rc.gamma_rows[i] * ft0[q];
        }
        u[i] = lu.solve(&rhs).unwrap();
    }
    let mut y_new = y0.to_vec();
    for i in 0..s {
        for q in 0..n {
            y_new[q] += rc.b_code[i] * u[i][q];
        }
    }
    let err = u[s - 1].clone();
    let mut seg = FastDenseSegments::new(t, y0, 1).unwrap();
    let u_flat: Vec<f64> = u.iter().flatten().copied().collect();
    seg.push_step(t + h, &y_new, &u_flat).unwrap();
    (u, y_new, err, seg)
}

/// Lock raw-U <-> K stage representation invariance on both regular nonautonomous ODE
/// and singular-mass index-1 DAE (`M = diag(1, 1, 0)`).
#[test]
fn m20_lock_raw_u_k_stage_representation_invariance_ode_and_dae() {
    let rc = rodas5p_coefficients().unwrap();
    let allowance = raw_stage_allowance(rc).unwrap();
    assert!(allowance.d_gamma_max() < 1e-13);
    assert!(allowance.d_alpha_max() < 1e-14);
    assert!(allowance.d_output_max() < 1e-14);
    assert!(allowance.d_embedded_max() < 1e-15);
    assert!(allowance.d_dense_max() < 1e-12);
    let sm = sequential_gamma(rc);
    let dcfg = LinearSolverConfig {
        method: LinearMethod::Direct,
        ..Default::default()
    };

    // 1. Regular nonlinear nonautonomous 2D ODE
    let ode_reg = OdeProblem::new(
        "m20_inv_reg",
        2,
        Arc::new(|t, y, out| {
            out[0] = -2.0 * y[0] + y[1] + 0.15 * y[0] * y[1] + (2.0 * t).sin();
            out[1] = 0.5 * y[0] - 3.0 * y[1] - 0.1 * y[0] * y[0] + (3.0 * t).cos();
            Ok(())
        }),
        None,
        Some(Arc::new(|_, y| {
            DenseMatrix::from_vec_rows(vec![
                vec![-2.0 + 0.15 * y[1], 1.0 + 0.15 * y[0]],
                vec![0.5 - 0.2 * y[0], -3.0],
            ])
        })),
        None,
        Some(Arc::new(|t, _, out| {
            out[0] = 2.0 * (2.0 * t).cos();
            out[1] = -3.0 * (3.0 * t).sin();
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    let y0_r = [1.2, -0.7];
    let mut cnt = WorkCounters::default();
    let k_step = sequential_step(
        &ode_reg, 0.3, &y0_r, 0.05, &dcfg, None, 1.0, 1.0, true, &mut cnt,
    )
    .unwrap();
    let (u_stages, u_ynew, u_err, u_seg) = raw_u_direct_step(&ode_reg, 0.3, &y0_r, 0.05, None);
    for i in 0..8 {
        let mut sk = [0.0; 2];
        for j in 0..=i {
            for q in 0..2 {
                sk[q] += sm[i][j] * k_step.stages[j][q];
            }
        }
        assert!(max_abs_diff(&u_stages[i], &sk) < 1e-14);
    }
    assert!(max_abs_diff(&u_ynew, &k_step.y_new) < 1e-14);
    assert!(max_abs_diff(&u_err, &k_step.error_vector) < 1e-14);
    for th in [0.25, 0.5, 0.75] {
        let k_dense = rodas5p_dense_output(&k_step, th).unwrap();
        let mut u_dense = [0.0; 2];
        u_seg.evaluate_into(0.3 + th * 0.05, &mut u_dense).unwrap();
        assert!(max_abs_diff(&u_dense, &k_dense) < 1e-14);
    }

    // 2. Singular-mass index-1 DAE (Robertson M = diag(1, 1, 0))
    let mass = DenseMatrix::from_vec_rows(vec![
        vec![1.0, 0.0, 0.0],
        vec![0.0, 1.0, 0.0],
        vec![0.0, 0.0, 0.0],
    ])
    .unwrap();
    let ode_dae = OdeProblem::new(
        "m20_inv_dae",
        3,
        Arc::new(|_, y, out| {
            out[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
            out[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
            out[2] = y[0] + y[1] + y[2] - 1.0;
            Ok(())
        }),
        None,
        Some(Arc::new(|_, y| {
            DenseMatrix::from_vec_rows(vec![
                vec![-0.04, 1.0e4 * y[2], 1.0e4 * y[1]],
                vec![0.04, -1.0e4 * y[2] - 6.0e7 * y[1], -1.0e4 * y[1]],
                vec![1.0, 1.0, 1.0],
            ])
        })),
        None,
        None,
        true,
        Some(mass),
        None,
    )
    .unwrap();
    let y0_d = [0.8, 1.0e-5, 1.0 - 0.8 - 1.0e-5];
    let k_dae = sequential_step(
        &ode_dae, 0.0, &y0_d, 1e-3, &dcfg, None, 1.0, 1.0, true, &mut cnt,
    )
    .unwrap();
    let (u_dae, u_dae_y, u_dae_err, u_dae_seg) =
        raw_u_direct_step(&ode_dae, 0.0, &y0_d, 1e-3, None);
    for i in 0..8 {
        let mut sk = [0.0; 3];
        for j in 0..=i {
            for q in 0..3 {
                sk[q] += sm[i][j] * k_dae.stages[j][q];
            }
        }
        assert!(max_abs_diff(&u_dae[i], &sk) < 1e-14);
    }
    assert!(max_abs_diff(&u_dae_y, &k_dae.y_new) < 1e-14);
    assert!(max_abs_diff(&u_dae_err, &k_dae.error_vector) < 1e-14);
    assert!((u_dae_y[0] + u_dae_y[1] + u_dae_y[2] - 1.0).abs() <= 1e-14);
    let k_d5 = rodas5p_dense_output(&k_dae, 0.5).unwrap();
    let mut u_d5 = [0.0; 3];
    u_dae_seg.evaluate_into(5e-4, &mut u_d5).unwrap();
    assert!(max_abs_diff(&u_d5, &k_d5) < 1e-14);
}

/// Lock falsification of all 3 G2 stage-8 `A[7][6] in {0, 999/1000, 1001/1000}` mutations
/// (which tied scalar-main exact-J order 5 at 6.010e-15).
#[test]
fn m20_lock_g2_a76_three_pending_mutations_falsified() {
    let rc = rodas5p_coefficients().unwrap();
    let sm = sequential_gamma(rc);

    let eval_tree_t57_and_stiff_acc = |a76: f64| -> (f64, f64) {
        let n = 8;
        let mut a = [[0.0_f64; 8]; 8];
        for i in 0..n {
            for j in 0..i {
                a[i][j] = if i == 7 && j == 6 { a76 } else { rc.a[(i, j)] };
            }
        }
        let mut alpha = [[0.0_f64; 8]; 8];
        let mut beta = [[0.0_f64; 8]; 8];
        for i in 0..n {
            for j in 0..n {
                let mut acc = 0.0;
                for k in 0..n {
                    acc += a[i][k] * sm[k][j];
                }
                alpha[i][j] = acc;
                beta[i][j] = acc + sm[i][j];
            }
        }
        let mut b = [0.0_f64; 8];
        for j in 0..n {
            for i in 0..n {
                b[j] += sm[i][j] * rc.b_code[i];
            }
        }
        // Stiff accuracy: max_j |beta[7][j] - b[j]|
        let stiff_acc = (0..n)
            .map(|j| (beta[7][j] - b[j]).abs())
            .fold(0.0_f64, f64::max);
        // Nonlinear exact-J order-5 tree t5_7: b^T * beta * (c * (alpha * (beta * e))) - 1/40
        let mut be = [0.0_f64; 8];
        for i in 0..n {
            be[i] = beta[i].iter().sum();
        }
        let mut abe = [0.0_f64; 8];
        for i in 0..n {
            for j in 0..n {
                abe[i] += alpha[i][j] * be[j];
            }
        }
        let mut c_abe = [0.0_f64; 8];
        for i in 0..n {
            c_abe[i] = rc.c[i] * abe[i];
        }
        let mut b_c_abe = [0.0_f64; 8];
        for i in 0..n {
            for j in 0..n {
                b_c_abe[i] += beta[i][j] * c_abe[j];
            }
        }
        let val: f64 = (0..n).map(|i| b[i] * b_c_abe[i]).sum();
        (val - 0.025, stiff_acc)
    };

    let (base_t57, base_sa) = eval_tree_t57_and_stiff_acc(1.0);
    assert!(
        base_t57.abs() < 1e-13 && base_sa < 1e-13,
        "baseline RODAS5P must satisfy t5_7 and stiff accuracy: t57={base_t57:e}, sa={base_sa:e}"
    );
    for (a76, min_t57, min_sa) in [
        (0.0_f64, 1.0e-2, 1.0),
        (0.999_f64, 1.0e-5, 1.0e-3),
        (1.001_f64, 1.0e-5, 1.0e-3),
    ] {
        let (t57, sa) = eval_tree_t57_and_stiff_acc(a76);
        assert!(
            t57.abs() >= min_t57 && sa >= min_sa,
            "G2 A[7][6]={a76} must break t5_7 (>= {min_t57:e}) and stiff accuracy (>= {min_sa:e}); got t57={t57:e}, sa={sa:e}"
        );
    }

    // Native nonlinear index-1 DAE constraint residual verification for all 3 A[7][6] mutations.
    let mass = DenseMatrix::from_vec_rows(vec![vec![1.0, 0.0], vec![0.0, 0.0]]).unwrap();
    let ode_dae = OdeProblem::new(
        "m20_g2_dae",
        2,
        Arc::new(|t, y, out| {
            out[0] = -1.2 * y[0] + 0.4 * y[1] * y[1] + 0.3 * (2.0 * t).cos();
            out[1] = y[1] - (0.5 * y[0] * y[0] + 0.25 * (3.0 * t).sin() + 1.0);
            Ok(())
        }),
        None,
        Some(Arc::new(|_, y| {
            DenseMatrix::from_vec_rows(vec![vec![-1.2, 0.8 * y[1]], vec![-y[0], 1.0]])
        })),
        None,
        Some(Arc::new(|t, _, out| {
            out[0] = -0.6 * (2.0 * t).sin();
            out[1] = -0.75 * (3.0 * t).cos();
            Ok(())
        })),
        false,
        Some(mass),
        None,
    )
    .unwrap();
    let alg_res = |ov: Option<f64>| -> f64 {
        let (_, y1, _, _) = raw_u_direct_step(&ode_dae, 0.0, &[1.0, 1.5], 0.1, ov);
        (y1[1] - (0.5 * y1[0] * y1[0] + 0.25 * (0.3_f64).sin() + 1.0)).abs()
    };
    let r_base = alg_res(None);
    assert!(alg_res(Some(0.0)) > 1000.0 * r_base);
    assert!(alg_res(Some(0.999)) > 4.0 * r_base);
    assert!(alg_res(Some(1.001)) > 4.0 * r_base);
}

/// Lock time-reversal (`t_end < t_0`) typed refusals and index-1 DAE event handling vs
/// `VigilODE::solve_mass_fast` refusal (`MassFastRefusal::Events`).
#[test]
fn m20_lock_time_reversal_refusal_and_dae_event_contracts() {
    let p_dae_ev = Problem::new(2, |_t, y, dy| {
        dy[0] = -y[0];
        dy[1] = y[1] - (y[0] * y[0] + 0.5);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, y, j| {
        j.copy_from_slice(&[-1.0, 0.0, -2.0 * y[0], 1.0]);
        Ok(())
    }))
    .mass(vec![1.0, 0.0, 0.0, 0.0])
    .autonomous()
    .event(|_, y| y[0] - 0.5, Direction::Down);

    let opts = Options {
        rtol: 1e-10,
        atol: Atol::Scalar(1e-12),
        dense_output: true,
        interior_error: InteriorError::Enforce,
        ..Default::default()
    };

    // Reversed time span (1.0, 0.0) cleanly refused with InvalidInput (zero silent wrong answers).
    assert!(Rodas5p::solve(&p_dae_ev, (1.0, 0.0), &[1.0, 1.5], &opts).is_err());

    // Forward singular-mass DAE with dense event locates t* = ln(2) accurately & preserves constraint.
    let sol = Rodas5p::solve(&p_dae_ev, (0.0, 2.0), &[1.0, 1.5], &opts).unwrap();
    assert_eq!(sol.status, Status::Success);
    assert_eq!(sol.events.len(), 1);
    let ev = &sol.events[0];
    assert!((ev.t - 2.0_f64.ln()).abs() < 1e-10);
    assert!((ev.y[1] - (ev.y[0] * ev.y[0] + 0.5)).abs() < 1e-9);

    // solve_mass_fast explicitly refuses events (MassFastRefusal::Events).
    let mf_err = VigilODE::solve_mass_fast(&p_dae_ev, (0.0, 2.0), &[1.0, 1.5], &Options::default())
        .expect_err("solve_mass_fast must refuse events");
    assert!(mf_err.to_string().contains("events"));
}
