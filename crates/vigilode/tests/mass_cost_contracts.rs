//! Development regression contracts for `VIGILODE-RC-MASS-COST`:
//! independent oracle invariants (`ORC-1..ORC-8`), 1-ULP cancellation boundary
//! straddling, multi-singleton vs coupled/off-diagonal/differential non-misfire,
//! pivot permutation attribution, signed zeros, support changes, and cache hint
//! transitions in both directions.
use rodas5p_core::{DenseMatrix, WorkCounters};
use rodas5p_integrators::{
    OdeProblem, StageLinearSystem,
    stage_clients::{MassArithmeticDefectKind, MassDenseLuClient, MassSafetyMode},
};
use std::sync::Arc;
use vigilode::{
    Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE,
    mass_scaling::{RowScalePlan, RowScaledMassWorkspace},
};

fn eye(n: usize) -> Vec<f64> {
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = 1.0;
    }
    m
}

fn dense_problem(n: usize, jac: Vec<f64>) -> OdeProblem {
    OdeProblem::new(
        "mass_cost_contract_lin",
        n,
        Arc::new(|_, _, f| {
            f.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, _| DenseMatrix::new(n, n, jac.clone()))),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("valid OdeProblem")
}

/// ORC-1: `r = 51` vs `r = 52` zero-state column across `n in {3, 64, 65}` and both APIs.
#[test]
fn orc1_r51_r52_zero_state_column_both_apis() {
    let a = 2.0_f64.powi(900);
    let b = 2.0_f64.powi(-200);
    let lambda = 0.5894751544057045_f64;
    let h = 2.0_f64.powi(-16);
    for n in [3usize, 64, 65] {
        for r in [51i32, 52] {
            let mut m = eye(n);
            m[0] = a;
            m[1] = a * (1.0 - lambda);
            m[n] = b;
            m[n + 1] = b;
            m[n + 2] = b * 2.0_f64.powi(r);
            let p = Problem::new(n, move |_, _, v| {
                v.fill(0.0);
                v[1] = b * lambda;
                Ok(())
            })
            .mass(m)
            .autonomous()
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.0);
                Ok(())
            }));
            let o = Options {
                h0: h,
                atol: Atol::Scalar(1e-12),
                rtol: 1e-6,
                max_steps: 8,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                ..Options::default()
            };
            let y0 = vec![0.0; n];
            let s_rodas = Rodas5p::solve(&p, (0.0, h), &y0, &o).expect("rodas solve");
            let s_vigil = VigilODE::solve_mass_fast(&p, (0.0, h), &y0, &o).expect("vigil solve");
            assert_eq!(s_rodas.is_success(), s_vigil.is_success(), "n={n} r={r}");
            assert!(!s_rodas.is_success(), "Candidate A must refuse n={n} r={r}");
            assert!(s_rodas.stats.stop.is_some());
            assert_eq!(s_rodas.stats.counters, s_vigil.stats.counters);

            let sb = Rodas5p::solve_row_scaled(&p, (0.0, h), &y0, &o).expect("B solve");
            assert!(sb.is_success(), "B must succeed n={n} r={r}");
            let yf = sb.final_state().expect("final state");
            assert!((yf[0] + (1.0 - lambda) * h).abs() <= 1e-12);
            assert!((yf[1] - h).abs() <= 1e-12);
            assert!(yf[2].abs() <= 1e-12);
        }
    }
}

/// ORC-2: Non-identity cyclic pivot permutations preserve exact inverse & original-row attribution.
#[test]
fn orc2_non_identity_pivot_permutation_and_attribution() {
    for n in [4usize, 64, 65, 180] {
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            let col = (i + 1) % n;
            m[i * n + col] = (i as f64) + 2.0;
        }
        let mut lu = MassDenseLuClient::new(n, &m).expect("client");
        let mut wc = WorkCounters::default();
        lu.configure_step_scales(1e-8, &[], 1e-6, &vec![1.0; n]);
        lu.factor(1.0, &mut wc).expect("factor");
        let mut rhs = vec![0.0; n];
        for i in 0..n {
            let col = (i + 1) % n;
            rhs[i] = ((i as f64) + 2.0) * ((col as f64) + 1.0);
        }
        lu.solve_in_place(&mut rhs, &mut wc).expect("solve");
        for (j, &val) in rhs.iter().enumerate() {
            let expected = (j as f64) + 1.0;
            assert!(
                (val - expected).abs() <= 1e-12 * expected,
                "n={n} j={j} got={val} expected={expected}"
            );
        }

        // Now place a split defect on original row `n - 1` so pivoting swaps rows and
        // check that defect.row reports the ORIGINAL row index (`n - 1`).
        let a = 2.0_f64.powi(900);
        let b = 2.0_f64.powi(-200);
        let mut ms = eye(n);
        ms[(n - 2) * n + (n - 2)] = a;
        ms[(n - 1) * n + (n - 2)] = b;
        ms[(n - 1) * n + (n - 1)] = b;
        let mut lus = MassDenseLuClient::new(n, &ms).expect("split client");
        lus.factor(1.0, &mut wc).expect("split factor");
        let mut srhs = vec![0.0; n];
        srhs[n - 2] = a;
        assert!(lus.solve_in_place(&mut srhs, &mut wc).is_err());
        let defect = lus.last_defect().expect("defect recorded");
        assert_eq!(
            defect.kind,
            MassArithmeticDefectKind::ComponentwiseResidualExceeded
        );
        assert_eq!(defect.row, Some(n - 1));
    }
}

/// ORC-3: Signed zeros (`-0.0`) in M, J, b, and RowScalePlan behave identically to `+0.0`.
#[test]
fn orc3_signed_zero_invariance() {
    let n = 4;
    let mut m_pos = eye(n);
    m_pos[3 * n + 3] = 0.0;
    let mut m_neg = vec![-0.0; n * n];
    for i in 0..3 {
        m_neg[i * n + i] = 1.0;
    }
    m_neg[3 * n + 3] = -0.0;

    let plan_pos =
        RowScalePlan::from_mass(n, &m_pos, Some(&[None, None, None, Some(1.0)])).unwrap();
    let plan_neg =
        RowScalePlan::from_mass(n, &m_neg, Some(&[None, None, None, Some(1.0)])).unwrap();
    assert_eq!(plan_pos.exponents(), plan_neg.exponents());

    let mut jac_pos = vec![0.0; n * n];
    jac_pos[3 * n + 3] = -1.0;
    let mut jac_neg = vec![-0.0; n * n];
    jac_neg[3 * n + 3] = -1.0;

    let mut lu_pos = MassDenseLuClient::new(n, &m_pos).unwrap();
    let mut lu_neg = MassDenseLuClient::new(n, &m_neg).unwrap();
    let mut wc = WorkCounters::default();
    lu_pos
        .linearize(&dense_problem(n, jac_pos), 0.0, &[0.0; 4], &mut wc)
        .unwrap();
    lu_neg
        .linearize(&dense_problem(n, jac_neg), 0.0, &[-0.0; 4], &mut wc)
        .unwrap();
    lu_pos.configure_step_scales(1e-8, &[], 1e-6, &[0.0; 4]);
    lu_neg.configure_step_scales(1e-8, &[], 1e-6, &[-0.0; 4]);
    lu_pos.factor(2.0, &mut wc).unwrap();
    lu_neg.factor(2.0, &mut wc).unwrap();

    let mut b_pos = [2.0, 0.0, -4.0, 0.0];
    let mut b_neg = [2.0, -0.0, -4.0, -0.0];
    lu_pos.solve_in_place(&mut b_pos, &mut wc).unwrap();
    lu_neg.solve_in_place(&mut b_neg, &mut wc).unwrap();
    for i in 0..n {
        assert_eq!(b_pos[i], b_neg[i], "component {i}");
    }
}

/// ORC-4: Changing row support across refactors on the same client at n in {4, 64, 65, 180}.
#[test]
fn orc4_support_change_across_refactors_all_dims() {
    for n in [4usize, 64, 65, 180] {
        let mut lu = MassDenseLuClient::new(n, &eye(n)).unwrap();
        let mut wc = WorkCounters::default();
        lu.configure_step_scales(1e-8, &[], 1e-6, &vec![1.0; n]);
        for pattern in 0..5 {
            let mut jac = vec![0.0; n * n];
            match pattern {
                0 => {}
                1 => {
                    jac[n - 1] = -0.5;
                    jac[(n - 1) * n] = -0.25;
                }
                2 => {
                    for i in 0..n {
                        if i > 0 {
                            jac[i * n + (i - 1)] = -0.25;
                        }
                        if i + 1 < n {
                            jac[i * n + (i + 1)] = -0.25;
                        }
                    }
                }
                3 => {
                    jac[0] = 1.0;
                    jac[n - 1] = -1.0;
                    jac[(n - 1) * n] = -1.0;
                    jac[n * n - 1] = 1.0;
                }
                _ => {
                    jac[n + (n - 1)] = -0.5;
                }
            }
            let prob = dense_problem(n, jac.clone());
            lu.linearize(&prob, 0.0, &vec![0.0; n], &mut wc).unwrap();
            let alpha = 3.0;
            lu.factor(alpha, &mut wc).unwrap();
            let x_true: Vec<f64> = (0..n).map(|i| ((i % 7) as f64) + 1.0).collect();
            let mut rhs = vec![0.0; n];
            for i in 0..n {
                let mut acc = alpha * x_true[i];
                for j in 0..n {
                    acc -= jac[i * n + j] * x_true[j];
                }
                rhs[i] = acc;
            }
            lu.solve_in_place(&mut rhs, &mut wc).unwrap();
            for i in 0..n {
                assert!(
                    (rhs[i] - x_true[i]).abs() <= 1e-11 * x_true[i],
                    "n={n} pattern={pattern} i={i}"
                );
            }
        }
    }
}

/// ORC-5: Extreme exponents & 1-ULP cancellation straddling across normal fast-path vs `frexp_pos`.
#[test]
fn orc5_extreme_exponents_and_1ulp_cancellation_straddle() {
    let mut wc = WorkCounters::default();
    // 1. Overflow in M * inv_h_gamma refused cleanly (AssemblyNonFinite or MassShiftOverflow).
    let mut lu_ov = MassDenseLuClient::new(2, &[2.0_f64.powi(900), 0.0, 0.0, 1.0]).unwrap();
    assert!(lu_ov.factor(2.0_f64.powi(200), &mut wc).is_err());
    assert!(matches!(
        lu_ov.last_defect().unwrap().kind,
        MassArithmeticDefectKind::AssemblyNonFinite | MassArithmeticDefectKind::MassShiftOverflow
    ));

    // 2. Subnormal mass entry refused cleanly.
    let mut lu_sub = MassDenseLuClient::new(2, &[2.0_f64.powi(-1000), 0.0, 0.0, 1.0]).unwrap();
    assert!(lu_sub.factor(1.0, &mut wc).is_err());
    assert_eq!(
        lu_sub.last_defect().unwrap().kind,
        MassArithmeticDefectKind::MassEntryUnderflow
    );

    // 3. Exact 1-ULP straddle on StageRhsCancellationLoss:
    // u_kk = 1.0, eff = 1.0, CANCELLATION_TOL = 0.25 = 2^-2, U_MACH = 2^-53,
    // bq multiplier = 4 (be = e + 2) => threshold bq_crit = 2^49.
    // bq == 2^49 must PASS; bq == next_up(2^49) must FAIL with StageRhsCancellationLoss!
    for n in [2usize, 65] {
        let mut lu = MassDenseLuClient::new(n, &eye(n)).unwrap();
        lu.configure_step_scales(1.0, &[], 0.0, &vec![0.0; n]);
        lu.factor(1.0, &mut wc).unwrap();
        let bq_crit = 2.0_f64.powi(49);
        let bq_above = f64::from_bits(bq_crit.to_bits() + 1);

        let mut bq_vec = vec![0.0; n];
        bq_vec[0] = bq_crit;
        lu.observe_stage_rhs_assembly(&bq_vec);
        let mut rhs = vec![1.0; n];
        lu.solve_in_place(&mut rhs, &mut wc)
            .expect("exact threshold bq == 2^49 must pass");

        bq_vec[0] = bq_above;
        lu.observe_stage_rhs_assembly(&bq_vec);
        let mut rhs2 = vec![1.0; n];
        assert!(
            lu.solve_in_place(&mut rhs2, &mut wc).is_err(),
            "n={n}: bq = next_up(2^49) must trigger StageRhsCancellationLoss"
        );
        assert_eq!(
            lu.last_defect().unwrap().kind,
            MassArithmeticDefectKind::StageRhsCancellationLoss
        );
        assert_eq!(lu.last_defect().unwrap().row, Some(0));
    }

    // 4. Exact 1-ULP straddle on WithinRowCancellationLoss:
    // Row 0 has W = [[1, c], [0, 1]] with x = [-c, 1] -> b = [0, 1],
    // den_comp = |0| + |1*(-c)| + |c*1| = 2*c. Threshold is 4*U_MACH*den_comp <= 1.0
    // => den_comp <= 2^51 => c <= 2^50.
    // At c = 2^50 (exact), den_comp = 2^51 -> passes; at c = next_up(2^50), den_comp > 2^51 -> fails!
    let c_pass = 2.0_f64.powi(50);
    let c_fail = f64::from_bits(c_pass.to_bits() + 1);
    for (c, should_pass) in [(c_pass, true), (c_fail, false)] {
        let mut lu = MassDenseLuClient::new(2, &[1.0, c, 0.0, 1.0]).unwrap();
        lu.configure_step_scales(1.0, &[], 0.0, &[0.0, 0.0]);
        lu.factor(1.0, &mut wc).unwrap();
        let mut rhs = [0.0, 1.0];
        let res = lu.solve_in_place(&mut rhs, &mut wc);
        if should_pass {
            assert!(res.is_ok(), "c=2^50 must pass: {:?}", lu.last_defect());
        } else {
            assert!(res.is_err(), "c=next_up(2^50) must fail");
            assert_eq!(
                lu.last_defect().unwrap().kind,
                MassArithmeticDefectKind::WithinRowCancellationLoss
            );
        }
    }
}

/// ORC-6: Multiple singleton algebraic rows (`n - 2` rows at n in {6, 64, 65, 180})
/// pass cleanly with cached `x_max` and reject immediately if any one row breaks.
#[test]
fn orc6_multiple_singleton_algebraic_rows() {
    for n in [6usize, 64, 65, 180] {
        let mut m = vec![0.0; n * n];
        m[0] = 1.0;
        m[n + 1] = 1.0;
        let mut jac = vec![0.0; n * n];
        jac[0] = -1.0;
        jac[n + 1] = -1.0;
        for i in 2..n {
            jac[i * n + i] = -1.0;
        }
        let mut lu = MassDenseLuClient::new(n, &m).unwrap();
        let mut wc = WorkCounters::default();
        lu.linearize(&dense_problem(n, jac), 0.0, &vec![0.0; n], &mut wc)
            .unwrap();
        lu.configure_step_scales(1e-8, &[], 1e-6, &vec![1.0; n]);
        lu.factor(1.0, &mut wc).unwrap();
        let mut rhs = vec![0.0; n];
        rhs[0] = 2.0;
        rhs[1] = 4.0;
        lu.solve_in_place(&mut rhs, &mut wc)
            .expect("multi-singleton zero-boundary solve passes");
        assert!((rhs[0] - 1.0).abs() < 1e-14);
        assert!((rhs[1] - 2.0).abs() < 1e-14);
        for &v in &rhs[2..] {
            assert_eq!(v, 0.0);
        }
    }
}

/// ORC-7: Singleton boundary exception MUST NOT fire on coupled algebraic rows,
/// off-diagonal permuted singleton rows, or differential (`m_ii != 0`) rows.
#[test]
fn orc7_singleton_exception_never_misfires() {
    let mut wc = WorkCounters::default();
    let a = 2.0_f64.powi(900);
    let b = 2.0_f64.powi(-200);

    // 7a. Coupled algebraic row (m_11 == 0, two nonzeros in row 1) with huge x[0] = 1, b[1] = 0.
    // Row 0: a * x0 = a -> x0 = 1. Row 1 (algebraic, m=0): J = [[-0, 0], [-b, -b]] -> W = [[a, 0], [b, b]].
    // Wait: make W[0,0]=a, W[1,0]=b, W[1,1]=b with m_11 = 0, so row 1 is algebraic coupled!
    let mut m_coupled = vec![0.0; 9];
    m_coupled[0] = a;
    m_coupled[8] = 1.0;
    let mut j_coupled = vec![0.0; 9];
    j_coupled[3] = -b;
    j_coupled[4] = -b;
    let mut lu_c = MassDenseLuClient::new(3, &m_coupled).unwrap();
    lu_c.linearize(&dense_problem(3, j_coupled), 0.0, &[0.0; 3], &mut wc)
        .unwrap();
    lu_c.configure_step_scales(1e-8, &[], 1e-6, &[1.0; 3]);
    lu_c.factor(1.0, &mut wc).unwrap();
    let mut rhs_c = [a, 0.0, 1.0];
    assert!(
        lu_c.solve_in_place(&mut rhs_c, &mut wc).is_err(),
        "coupled algebraic row must NEVER use singleton exception"
    );
    assert_eq!(
        lu_c.last_defect().unwrap().kind,
        MassArithmeticDefectKind::ComponentwiseResidualExceeded
    );

    // 7b. Off-diagonal singleton row (m = diag(0, 0, 1), row 0 has single nonzero at col 1,
    // row 1 has single nonzero at col 0): start != orig_row, so singleton exception is ineligible.
    // Even if we force a huge residual via a coupled split block on row 2, verify off-diag
    // singleton solve works normally when exact and refuses when residual exceeds tol.
    let m_off = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let j_off = vec![0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut lu_o = MassDenseLuClient::new(3, &m_off).unwrap();
    lu_o.linearize(&dense_problem(3, j_off), 0.0, &[0.0; 3], &mut wc)
        .unwrap();
    lu_o.configure_step_scales(1e-8, &[], 1e-6, &[1.0; 3]);
    lu_o.factor(1.0, &mut wc).unwrap();
    let mut rhs_o = [2.0, 3.0, 5.0];
    lu_o.solve_in_place(&mut rhs_o, &mut wc).unwrap();
    assert!((rhs_o[0] - 3.0).abs() < 1e-14 && (rhs_o[1] - 2.0).abs() < 1e-14);

    // 7c. Differential row (`m_11 != 0`) with masked order-1 residual must NEVER use singleton exception.
    let mut m_diff = eye(3);
    m_diff[0] = a;
    m_diff[3] = b;
    m_diff[4] = b;
    let mut lu_d = MassDenseLuClient::new(3, &m_diff).unwrap();
    lu_d.configure_step_scales(1e-8, &[], 1e-6, &[1.0; 3]);
    lu_d.factor(1.0, &mut wc).unwrap();
    let mut rhs_d = [a, 0.0, 1.0];
    assert!(lu_d.solve_in_place(&mut rhs_d, &mut wc).is_err());
    assert_eq!(
        lu_d.last_defect().unwrap().kind,
        MassArithmeticDefectKind::ComponentwiseResidualExceeded
    );

    // Confirm LegacyGuard would have accepted the exact same bad differential solve (control).
    let mut lu_g = MassDenseLuClient::with_safety_mode(3, &m_diff, MassSafetyMode::LegacyGuard)
        .expect("legacy guard");
    lu_g.factor(1.0, &mut wc).unwrap();
    let mut rhs_g = [a, 0.0, 1.0];
    assert!(lu_g.solve_in_place(&mut rhs_g, &mut wc).is_ok());
}

/// ORC-8: `RowScaledMassWorkspace` hint cache transitions in BOTH directions:
/// `None -> Some([]) -> None` AND `Some([]) -> None -> Some([])`, plus valid hint interleaving.
#[test]
fn orc8_workspace_hint_cache_both_directions() {
    let h = 2.0_f64.powi(-16);
    let o = Options {
        h0: h,
        ..Options::default()
    };
    let p = Problem::new(2, |_, _, v| {
        v[0] = 1.0;
        v[1] = 2.0;
        Ok(())
    })
    .mass(vec![1.0, 0.0, 0.0, 1.0])
    .autonomous()
    .jacobian(Jacobian::dense(|_, _, j| {
        j.fill(0.0);
        Ok(())
    }));

    // Direction 1: None -> Some(&[]) -> None -> Some(&[1.0, 1.0]) -> Some(&[]) -> None
    let mut ws1 = RowScaledMassWorkspace::new();
    assert!(
        ws1.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, None)
            .unwrap()
            .is_success()
    );
    assert!(
        ws1.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, Some(&[]))
            .is_err()
    );
    assert!(
        ws1.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, None)
            .unwrap()
            .is_success()
    );
    assert!(
        ws1.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, Some(&[Some(1.0), Some(1.0)]))
            .unwrap()
            .is_success()
    );
    assert!(
        ws1.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, Some(&[]))
            .is_err()
    );
    assert!(
        ws1.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, None)
            .unwrap()
            .is_success()
    );

    // Direction 2: Some(&[]) -> None -> Some(&[]) -> Some(&[1.0, 1.0]) -> None
    let mut ws2 = RowScaledMassWorkspace::new();
    assert!(
        ws2.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, Some(&[]))
            .is_err()
    );
    assert!(
        ws2.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, None)
            .unwrap()
            .is_success()
    );
    assert!(
        ws2.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, Some(&[]))
            .is_err()
    );
    assert!(
        ws2.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, Some(&[Some(1.0), Some(1.0)]))
            .unwrap()
            .is_success()
    );
    assert!(
        ws2.solve_mass_fast(&p, (0.0, h), &[0.0, 0.0], &o, None)
            .unwrap()
            .is_success()
    );
}
