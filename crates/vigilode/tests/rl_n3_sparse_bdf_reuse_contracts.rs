use vigilode::sparse_bdf_reuse::{
    PreparedSparseBdf, SparseBdfConfig, SparseBdfPattern, solve_sparse_bdf_reuse,
};
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p};

fn prothero_robinson_problem(lambda: f64) -> (Problem, SparseBdfPattern) {
    let p = Problem::new(1, move |t, y, dy| -> Result<(), CallbackError> {
        dy[0] = lambda * (y[0] - t.sin()) + t.cos();
        Ok(())
    })
    .jacobian(Jacobian::jvp(
        move |_t, _y, v, jv| -> Result<(), CallbackError> {
            jv[0] = lambda * v[0];
            Ok(())
        },
    ));
    let pat = SparseBdfPattern::from_rows(1, &[vec![0]]).unwrap();
    (p, pat)
}

fn nonlinear_stiff_2d_problem() -> (Problem, SparseBdfPattern) {
    // Stiff nonlinear damped system with known smooth solution:
    // y0' = -200 * (y0 - cos(t)) - sin(t) + 0.5 * (y1 - sin(t))^2
    // y1' = -50 * (y1 - sin(t)) + cos(t) - 0.25 * (y0 - cos(t))^2
    // Exact solution for y(0) = [1, 0]: y0(t) = cos(t), y1(t) = sin(t).
    let p = Problem::new(2, |t, y, dy| -> Result<(), CallbackError> {
        let e0 = y[0] - t.cos();
        let e1 = y[1] - t.sin();
        dy[0] = -200.0 * e0 - t.sin() + 0.5 * e1 * e1;
        dy[1] = -50.0 * e1 + t.cos() - 0.25 * e0 * e0;
        Ok(())
    })
    .jacobian(Jacobian::jvp(|t, y, v, jv| -> Result<(), CallbackError> {
        let e0 = y[0] - t.cos();
        let e1 = y[1] - t.sin();
        jv[0] = -200.0 * v[0] + e1 * v[1];
        jv[1] = -0.5 * e0 * v[0] - 50.0 * v[1];
        Ok(())
    }));
    let pat = SparseBdfPattern::from_rows(2, &[vec![0, 1], vec![0, 1]]).unwrap();
    (p, pat)
}

#[test]
fn rl_n3_prothero_robinson_and_lagged_jacobian_order_ge_3() {
    // 1. Stiff Prothero-Robinson (lambda = -1e4) fixed-order BDF3/BDF4 convergence check.
    let (pr, pr_pat) = prothero_robinson_problem(-1.0e4);
    let mut pr_errs = Vec::new();
    for &h in &[0.05_f64, 0.025, 0.0125] {
        let cfg = SparseBdfConfig {
            fixed_step: Some(h),
            max_order: 4,
            ..Default::default()
        };
        let opts = Options {
            rtol: 1.0e-10,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 20_000,
            ..Default::default()
        };
        let sol = solve_sparse_bdf_reuse(&pr, &pr_pat, (0.0, 1.0), &[0.0], &opts, &cfg).unwrap();
        assert!(sol.success);
        pr_errs.push((sol.final_state[0] - 1.0_f64.sin()).abs());
    }
    let pr_order = (pr_errs[1] / pr_errs[2]).log2();
    assert!(
        pr_order >= 3.0,
        "Prothero-Robinson order < 3: {pr_order:.3} (errs={pr_errs:?})"
    );

    // 2. Lagged-Jacobian convergence check: Jacobian frozen across 10 steps on nonlinear stiff 2D ODE.
    let (nl, nl_pat) = nonlinear_stiff_2d_problem();
    let mut lag_errs = Vec::new();
    for &h in &[0.05_f64, 0.025, 0.0125] {
        let cfg = SparseBdfConfig {
            fixed_step: Some(h),
            max_order: 4,
            max_steps_per_jacobian: 10,
            ..Default::default()
        };
        let opts = Options {
            rtol: 1.0e-10,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 20_000,
            ..Default::default()
        };
        let sol =
            solve_sparse_bdf_reuse(&nl, &nl_pat, (0.0, 1.0), &[1.0, 0.0], &opts, &cfg).unwrap();
        assert!(sol.success);
        assert!(
            sol.stats.factorizations < (sol.stats.accepted_steps / 2) as u64,
            "expected LU reuse: fac={} steps={}",
            sol.stats.factorizations,
            sol.stats.accepted_steps
        );
        let e = (sol.final_state[0] - 1.0_f64.cos())
            .abs()
            .max((sol.final_state[1] - 1.0_f64.sin()).abs());
        lag_errs.push(e);
    }
    let lag_order = (lag_errs[1] / lag_errs[2]).log2();
    assert!(
        lag_order >= 3.0,
        "Lagged-Jacobian order < 3 (kill criterion): {lag_order:.3} (errs={lag_errs:?})"
    );
}

#[test]
fn rl_n3_adaptive_reuse_and_default_path_untouched() {
    let (nl, nl_pat) = nonlinear_stiff_2d_problem();
    let opts = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-9),
        max_steps: 20_000,
        ..Default::default()
    };
    let mut ws = PreparedSparseBdf::new(&nl_pat, SparseBdfConfig::default()).unwrap();
    let s1 = ws.solve(&nl, (0.0, 2.0), &[1.0, 0.0], &opts).unwrap();
    let s2 = ws.solve(&nl, (0.0, 2.0), &[1.0, 0.0], &opts).unwrap();
    assert!(s1.success && s2.success);
    assert_eq!(s1.final_state[0].to_bits(), s2.final_state[0].to_bits());
    assert!(
        s1.stats.factorizations < s1.stats.accepted_steps as u64,
        "adaptive BDF should reuse LU across steps: fac={} steps={}",
        s1.stats.factorizations,
        s1.stats.accepted_steps
    );
    assert!(s1.stats.jacobian_builds <= s1.stats.factorizations);
    let err = (s1.final_state[0] - 2.0_f64.cos())
        .abs()
        .max((s1.final_state[1] - 2.0_f64.sin()).abs());
    assert!(err < 1.0e-5, "adaptive sparse BDF error too high: {err:e}");

    // Default Rodas5p::solve remains untouched.
    let rod = Rodas5p::solve(
        &Problem::new(2, |t, y, dy| -> Result<(), CallbackError> {
            let e0 = y[0] - t.cos();
            let e1 = y[1] - t.sin();
            dy[0] = -200.0 * e0 - t.sin() + 0.5 * e1 * e1;
            dy[1] = -50.0 * e1 + t.cos() - 0.25 * e0 * e0;
            Ok(())
        }),
        (0.0, 2.0),
        &[1.0, 0.0],
        &opts,
    )
    .unwrap();
    assert!(rod.is_success());
}
