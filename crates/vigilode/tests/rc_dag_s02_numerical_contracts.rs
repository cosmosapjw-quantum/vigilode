//! S02 permanent numerical counterexample regression contracts for `VIGILODE-RC-PRODUCTION-DAG`.
//!
//! Covers every Section 4 counterexample required by the authoritative handoff:
//! 1. `2^-1022` ties-to-even rounding & necessity of `2^-1021` `NORMAL_FAST_FLOOR`.
//! 2. `(1 + 2^-52)(1 - 2^-52)` exact real value (`1 - 2^-104`) vs IEEE-754 binary64 (`1.0`).
//! 3. `±2^600 * 2^500` overflow-product cancellation exercising the scaled residual path.
//! 4. `ORC-7` off-diagonal singleton: both `EliminationMultiplierLoss` and post-solve check.
//! 5. Later-row `AssemblyNonFinite` takes priority over earlier-row `ZeroPencilRow`.
//! 6. Identical error-priority ordering across `n in {2, 64, 65, 180}`.
//! 7. Factor invalidation on failure and clean recovery after subsequent valid refactor.
use rodas5p_core::{DenseMatrix, WorkCounters};
use rodas5p_integrators::{
    OdeProblem, StageLinearSystem,
    stage_clients::{MassArithmeticDefectKind, MassDenseLuClient},
};
use std::sync::Arc;

fn eye(n: usize) -> Vec<f64> {
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = 1.0;
    }
    m
}

fn dense_problem(n: usize, jac: Vec<f64>) -> OdeProblem {
    OdeProblem::new(
        "s02_numerical_contract",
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

/// Counterexamples 1 & 2: IEEE-754 binary64 boundary arithmetic identities.
#[test]
fn s02_ieee754_ties_to_even_and_real_vs_rounded_gap() {
    // 1. 2^-1022 ties-to-even subnormal-to-normal round-up proves NORMAL_FAST_FLOOR = 2^-1021 is required.
    let u = f64::from_bits(0.5_f64.to_bits() - 1); // 0.5 - 2^-54
    let scale = 2.0_f64.powi(-1021);
    let min_pos = f64::MIN_POSITIVE; // 2^-1022
    assert_eq!(min_pos, 2.0_f64.powi(-1022));
    assert_eq!(u * scale, min_pos);
    // Exact product is (0.5 - 2^-54) * 2^-1021 = 2^-1022 - 2^-1075 < 2^-1022,
    // which rounds UP to 2^-1022 in binary64, whereas at 2^-1021 it stays strictly distinct:
    assert!(u * (2.0 * scale) < 2.0 * min_pos);

    // 2. (1 + 2^-52)(1 - 2^-52) = 1 - 2^-104 in R, but rounds to 1.0 in binary64.
    let a = 1.0 + f64::EPSILON;
    let b = 1.0 - f64::EPSILON;
    assert_eq!(a * b, 1.0);
    // Exact FMA residual reveals the exact -2^-104 deficit:
    assert_eq!(a.mul_add(b, -1.0), -2.0_f64.powi(-104));
}

/// Counterexample 3: `±2^600 * 2^500` overflows raw binary64 product (refused via `SolveNonFinite`
/// with factor invalidation when encountered in back-substitution, while isolated `private_checks.rs`
/// verifies direct `row_componentwise_residual_fast` scaled handling), AND `±2^512 * 2^511` stays
/// finite in back-substitution while `|a*x| + |-a*x| = 2^1024 = +inf` exercises the public
/// `RowDenom::Scaled` residual path cleanly.
#[test]
fn s02_overflowing_opposite_products_scaled_residual_path() {
    let mut wc = WorkCounters::default();

    // 3a. Direct product overflow ±2^600 * 2^500 in back-substitution refuses cleanly with SolveNonFinite
    // while keeping the valid LU factor intact for a well-scaled RHS (caller-RHS overflow vs factor defect).
    let a_ov = 2.0_f64.powi(600);
    let x_ov = 2.0_f64.powi(500);
    assert!((a_ov * x_ov).is_infinite());
    let mut lu_ov = MassDenseLuClient::new(2, &[a_ov, -a_ov, 0.0, 1.0]).expect("client");
    lu_ov.configure_step_scales(x_ov, &[], 1.0, &[x_ov * 1e6, x_ov * 1e6]);
    lu_ov.factor(1.0, &mut wc).expect("factor");
    let mut rhs_ov = [0.0, x_ov];
    assert!(lu_ov.solve_in_place(&mut rhs_ov, &mut wc).is_err());
    assert_eq!(
        lu_ov.last_defect().expect("defect").kind,
        MassArithmeticDefectKind::SolveNonFinite
    );
    let mut rhs_normal = [0.0, 1.0];
    lu_ov
        .solve_in_place(&mut rhs_normal, &mut wc)
        .expect("valid LU factor remains usable after caller-RHS SolveNonFinite");
    assert!((rhs_normal[0] - 1.0).abs() <= 1e-14 && (rhs_normal[1] - 1.0).abs() <= 1e-14);

    // 3a-ii. By contrast, a structural ComponentwiseResidualExceeded defect DOES invalidate the factor
    // so subsequent solves cannot reuse a lossy LU factorization.
    let a_sp = 2.0_f64.powi(900);
    let b_sp = 2.0_f64.powi(-200);
    let mut lu_sp = MassDenseLuClient::new(2, &[a_sp, 0.0, b_sp, b_sp]).expect("split client");
    lu_sp.factor(1.0, &mut wc).expect("split factor");
    assert!(lu_sp.solve_in_place(&mut [a_sp, 0.0], &mut wc).is_err());
    assert_eq!(
        lu_sp.last_defect().expect("defect").kind,
        MassArithmeticDefectKind::ComponentwiseResidualExceeded
    );
    assert!(
        lu_sp.solve_in_place(&mut [0.0, 1.0], &mut wc).is_err(),
        "ComponentwiseResidualExceeded must invalidate stored LU factors"
    );

    // 3b. Finite individual product 2^512 * 2^511 = 2^1023 < f64::MAX whose denominator sum
    // |a*x0| + |-a*x1| = 2^1024 overflows f64, exercising the public RowDenom::Scaled residual path!
    let a = 2.0_f64.powi(512);
    let x_val = 2.0_f64.powi(511);
    assert!((a * x_val).is_finite());
    assert!(((a * x_val) + (a * x_val)).is_infinite());
    let mut lu = MassDenseLuClient::new(2, &[a, -a, 0.0, 1.0]).expect("client");
    lu.configure_step_scales(x_val, &[], 1.0, &[x_val * 1e6, x_val * 1e6]);
    lu.factor(1.0, &mut wc).expect("factor");
    let mut rhs = [0.0, x_val];
    lu.solve_in_place(&mut rhs, &mut wc)
        .expect("scaled residual path must accept exact finite-product overflowing-denominator cancellation");
    assert!((rhs[0] - x_val).abs() <= 1e-12 * x_val);
    assert!((rhs[1] - x_val).abs() <= 1e-12 * x_val);
}

/// Counterexample 4: ORC-7 off-diagonal singleton triggers `EliminationMultiplierLoss`
/// when extreme scale destroys the elimination multiplier (matching exact `oracle_probe.rs` ORC-7),
/// AND non-extreme off-diagonal singletons solve cleanly while remaining subject to post-solve
/// componentwise residual checks (independently verified in isolated `private_checks.rs`).
#[test]
fn s02_orc7_offdiagonal_singleton_multiplier_loss_and_postsolve() {
    let mut wc = WorkCounters::default();
    let a = 2.0_f64.powi(900);
    let b = 2.0_f64.powi(-200);

    // 4a. Exact ORC-7 off-diagonal singleton W = [[a, 0, a], [b, 0, 0], [0, 1, 0]]:
    // row 1 has m_11 = 0 and a single nonzero at col 0 (start=0 != orig_row=1);
    // elimination multiplier l_10 = b / a = 2^-1100 underflows -> EliminationMultiplierLoss.
    let m_ext = vec![a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let j_ext = vec![0.0, 0.0, -a, -b, 0.0, 0.0, 0.0, -1.0, 0.0];
    let mut lu_ext = MassDenseLuClient::new(3, &m_ext).expect("client");
    lu_ext
        .linearize(&dense_problem(3, j_ext), 0.0, &[0.0; 3], &mut wc)
        .expect("linearize");
    lu_ext.configure_step_scales(1.0, &[], 1e-6, &[0.0; 3]);
    let fac_res = lu_ext.factor(1.0, &mut wc);
    assert!(
        fac_res.is_err(),
        "extreme off-diagonal multiplier mismatch must fail at factor"
    );
    let defect = lu_ext.last_defect().expect("defect recorded");
    assert_eq!(
        defect.kind,
        MassArithmeticDefectKind::EliminationMultiplierLoss
    );
    // Stale factor must be invalidated immediately.
    assert!(
        lu_ext
            .solve_in_place(&mut [0.0, 0.0, 1.0], &mut wc)
            .is_err()
    );

    // 4b. Well-scaled off-diagonal singleton solves accurately when RHS is consistent.
    let m_ok = vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let j_ok = vec![0.0, -1.0, 0.0, -1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    let mut lu_ok = MassDenseLuClient::new(3, &m_ok).expect("client");
    lu_ok
        .linearize(&dense_problem(3, j_ok), 0.0, &[0.0; 3], &mut wc)
        .expect("linearize");
    lu_ok.configure_step_scales(1.0, &[], 0.0, &[0.0; 3]);
    lu_ok.factor(1.0, &mut wc).expect("clean factor");
    let mut rhs = [0.0, 0.0, 1.0];
    lu_ok
        .solve_in_place(&mut rhs, &mut wc)
        .expect("clean solve");
    assert_eq!(rhs, [0.0, 0.0, 1.0]);
}

/// Counterexamples 5, 6 & 7: Later-row `AssemblyNonFinite` takes priority over earlier-row
/// `ZeroPencilRow` uniformly for `n in {2, 64, 65, 180}`, invalidates any prior valid factor
/// so stale reuse is impossible, and recovers cleanly after a subsequent valid refactor.
#[test]
fn s02_error_priority_invalidation_and_recovery_all_dims() {
    for n in [2usize, 64, 65, 180] {
        let mut wc = WorkCounters::default();
        // Start with a valid factorization on the same client to verify stale-factor invalidation!
        let mut m = eye(n);
        let mut lu = MassDenseLuClient::new(n, &m).expect("client");
        lu.configure_step_scales(1e-8, &[], 1e-6, &vec![1.0; n]);
        lu.factor(1.0, &mut wc).expect("initial valid factor");
        let mut x0 = vec![2.0; n];
        lu.solve_in_place(&mut x0, &mut wc)
            .expect("initial valid solve");
        assert!((x0[0] - 2.0).abs() < 1e-14);

        // Now inject BOTH row 0 ZeroPencilRow (M[0,0]*2 - J[0,0] = 2 - 2 = 0)
        // AND row 1 AssemblyNonFinite (M[1,1]*2 = MAX * 2 = +inf).
        m[n + 1] = f64::MAX;
        let mut lu_prio = MassDenseLuClient::new(n, &m).expect("prio client");
        lu_prio.configure_step_scales(1e-8, &[], 1e-6, &vec![1.0; n]);
        // First do a valid factor at alpha = 0.5 (0.5 * MAX is finite) so prior factor is live!
        let mut j_ok = vec![0.0; n * n];
        j_ok[0] = 0.0;
        lu_prio
            .linearize(&dense_problem(n, j_ok), 0.0, &vec![0.0; n], &mut wc)
            .expect("lin ok");
        lu_prio
            .factor(0.5, &mut wc)
            .expect("valid pre-failure factor at alpha=0.5");

        // Now linearize J[0,0] = 2.0 and factor at alpha = 2.0 -> row 0 = 0, row 1 = +inf.
        let mut j_bad = vec![0.0; n * n];
        j_bad[0] = 2.0;
        lu_prio
            .linearize(&dense_problem(n, j_bad), 0.0, &vec![0.0; n], &mut wc)
            .expect("lin bad");
        assert!(
            lu_prio.factor(2.0, &mut wc).is_err(),
            "n={n}: factor must fail"
        );
        let d = lu_prio.last_defect().expect("defect recorded");
        assert_eq!(
            d.kind,
            MassArithmeticDefectKind::AssemblyNonFinite,
            "n={n}: later-row AssemblyNonFinite must take priority over earlier-row ZeroPencilRow"
        );
        assert_eq!((d.row, d.col), (Some(1), Some(1)), "n={n}: exact location");

        // Stale factor from alpha=0.5 MUST NOT be reusable!
        assert!(
            lu_prio.solve_in_place(&mut vec![1.0; n], &mut wc).is_err(),
            "n={n}: stale factor reuse must be refused"
        );

        // Recovery: linearize clean Jacobian and valid shift alpha=0.5 -> solve recovers!
        lu_prio
            .linearize(
                &dense_problem(n, vec![0.0; n * n]),
                0.0,
                &vec![0.0; n],
                &mut wc,
            )
            .expect("lin recover");
        lu_prio
            .factor(0.5, &mut wc)
            .expect("recovery factor succeeds");
        let mut rhs_rec = vec![0.0; n];
        rhs_rec[0] = 1.0;
        lu_prio
            .solve_in_place(&mut rhs_rec, &mut wc)
            .expect("recovery solve succeeds");
        assert!((rhs_rec[0] - 2.0).abs() < 1e-13, "n={n}: recovered value");
    }
}
