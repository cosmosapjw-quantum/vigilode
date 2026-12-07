use vigilode::{
    Atol, CallbackError, CapabilitySet, Dop853, GeneralOdePolicy, METHOD_ID_DOP853,
    MethodAutoPolicy, MethodChoice, MethodFallback, MethodRefusalReason, MethodRegistry,
    MethodRouteRefusal, Options, Problem, ProblemRegime,
};

fn harmonic_problem() -> Problem {
    Problem::new(2, |_t, y, dy| -> Result<(), CallbackError> {
        dy[0] = y[1];
        dy[1] = -y[0];
        Ok(())
    })
    .autonomous()
}

#[test]
fn rl_n7_dop853_fixed_step_order_eight_and_dense_order_seven() {
    let p = harmonic_problem();
    let y0 = [1.0, 0.0];
    let t1 = 2.0_f64;
    let exact = [t1.cos(), -t1.sin()];

    let mut errs = Vec::new();
    let hs = [0.5_f64, 0.25, 0.125];
    for &h in &hs {
        let sol = Dop853::solve_fixed_step(&p, (0.0, t1), &y0, h, true).unwrap();
        assert!(sol.success);
        let e = (sol.final_state[0] - exact[0])
            .abs()
            .max((sol.final_state[1] - exact[1]).abs());
        errs.push(e);
    }
    let order_01 = (errs[0] / errs[1]).log2();
    let order_12 = (errs[1] / errs[2]).log2();
    assert!(
        order_01 >= 7.7 && order_12 >= 7.7,
        "expected classical order ~8, got {order_01:.3}, {order_12:.3} (errs={errs:?})"
    );

    // Check 7th-order dense interpolation at interior point t_mid = 0.73.
    let t_mid = 0.73_f64;
    let exact_mid = [t_mid.cos(), -t_mid.sin()];
    let mut dense_errs = Vec::new();
    for &h in &[0.5_f64, 0.25] {
        let sol = Dop853::solve_fixed_step(&p, (0.0, t1), &y0, h, true).unwrap();
        let y_mid = sol.at(t_mid).expect("dense output segment");
        let e = (y_mid[0] - exact_mid[0])
            .abs()
            .max((y_mid[1] - exact_mid[1]).abs());
        dense_errs.push(e);
    }
    let dense_order = (dense_errs[0] / dense_errs[1]).log2();
    assert!(
        dense_order >= 6.7,
        "expected dense order ~7, got {dense_order:.3} (dense_errs={dense_errs:?})"
    );
}

#[test]
fn rl_n7_dop853_registry_explicit_only_and_general_auto_unchanged() {
    let p = harmonic_problem();
    let opts = Options {
        rtol: 1.0e-10,
        atol: Atol::Scalar(1.0e-12),
        max_steps: 20_000,
        ..Default::default()
    };

    // Explicit routing succeeds and matches direct Dop853::solve bit for bit.
    let plan = MethodRegistry::route(&p, &opts, &MethodChoice::Explicit(METHOD_ID_DOP853)).unwrap();
    assert_eq!(plan.route.method_id, METHOD_ID_DOP853);
    let direct = Dop853::solve(&p, (0.0, 3.0), &[1.0, 0.0], &opts).unwrap();
    let via_reg = MethodRegistry::solve(&p, (0.0, 3.0), &[1.0, 0.0], &opts, &plan).unwrap();
    assert!(direct.success);
    assert!(via_reg.view().is_success());
    let reg_final = via_reg.view().final_state().expect("final state");
    assert_eq!(direct.final_state[0].to_bits(), reg_final[0].to_bits());
    assert_eq!(direct.final_state[1].to_bits(), reg_final[1].to_bits());
    assert!((direct.final_state[0] - 3.0_f64.cos()).abs() < 1.0e-9);

    // General selection never picks dop853 (always dopri5 for Nonstiff/Unknown).
    let gen_plan = MethodRegistry::route(
        &p,
        &opts,
        &MethodChoice::General(GeneralOdePolicy {
            regime: ProblemRegime::Nonstiff,
            ..Default::default()
        }),
    )
    .unwrap();
    assert_ne!(gen_plan.route.method_id, METHOD_ID_DOP853);

    // Auto (even with admit_unqualified: true) refuses dop853 with ExplicitChoiceOnly.
    let auto_plan = MethodRegistry::route(
        &p,
        &opts,
        &MethodChoice::Auto(MethodAutoPolicy {
            regime: ProblemRegime::Nonstiff,
            allowed: CapabilitySet::NONE,
            admit_unqualified: true,
            fallback: MethodFallback::Never,
            use_measured_evidence: false,
            evidence: &[],
        }),
    )
    .unwrap();
    assert_ne!(auto_plan.route.method_id, METHOD_ID_DOP853);
    let cand = auto_plan
        .ranking
        .iter()
        .find(|c| c.method_id == METHOD_ID_DOP853)
        .expect("dop853 present in ranking");
    assert!(cand.rank.is_none());
    assert!(
        cand.refusals
            .contains(&MethodRefusalReason::ExplicitChoiceOnly)
    );

    // Mass matrix refused cleanly before callbacks.
    let p_mass = harmonic_problem().mass(vec![1.0, 0.0, 0.0, 1.0]);
    let refusal = MethodRegistry::route(&p_mass, &opts, &MethodChoice::Explicit(METHOD_ID_DOP853));
    assert!(matches!(refusal, Err(MethodRouteRefusal::Method { .. })));
}
