use rodas5p_core::{LinearMethod, LinearSolverConfig, PreconditionerKind, directed::Interval};
use rodas5p_integrators::frg_discrete_goal::*;
use serde_json::{Value, json};
fn opts(reference: Reference) -> Options {
    Options {
        reference,
        operator: OperatorPolicy::FixedIdentityMass,
        boundary: Boundary::Identity,
        domain: Interval::new(-2., 2.).unwrap(),
        tangent_shift: 0.,
        dual_perturbation: 0.,
        local_mode: LocalMode::Forward,
    }
}
fn goal() -> Quadratic {
    Quadratic {
        a: 1.,
        b: 2.,
        c: 0.,
    }
}
fn lin() -> LinearSolverConfig {
    LinearSolverConfig {
        method: LinearMethod::Gmres,
        restart: 2,
        maxiter: 8,
        preconditioner: PreconditionerKind::None,
        ..Default::default()
    }
}
fn fixture() -> (Vec<Quadratic>, Vec<f64>, [f64; 2]) {
    let a: Value = serde_json::from_str(include_str!(
        "../../../research/vigilode_v03/N08/EXACT_RESULTS.json"
    ))
    .unwrap();
    let c = &a["represented_binary64"];
    let maps = c["maps_f64"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| Quadratic {
            a: v[0].as_f64().unwrap(),
            b: v[1].as_f64().unwrap(),
            c: v[2].as_f64().unwrap(),
        })
        .collect();
    let ys = c["computed_f64"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let b = [
        c["goal_interval"][0].as_f64().unwrap(),
        c["goal_interval"][1].as_f64().unwrap(),
    ];
    (maps, ys, b)
}
fn iv(a: Interval) -> Value {
    json!([a.lo, a.hi])
}
fn numbers(g: &GoalNumbers) -> Value {
    json!({"reference":format!("{:?}",g.reference),"terminal":g.computed_terminal,"computed_goal":g.computed_goal,
 "center":g.center,"radius":g.radius,"interval":iv(g.interval),"ideal":iv(g.ideal_goal_difference),"pairing":iv(g.signed_pairing),
 "pairing_radius":g.pairing_radius,"map_remainder":g.map_remainder_radius,"global_dual_radius":g.global_dual_radius,
 "terminal_dual_radius":g.terminal_dual_radius,"terminal_remainder":g.terminal_remainder_radius,
 "forward_bound":g.forward_bound,"state_radii":g.state_radii,"dual":g.dual,
 "initial":iv(g.initial.interval),"terminal_evaluation":iv(g.terminal_evaluation.interval),
 "steps":g.steps.iter().map(|r|json!({"at":r.at,"next":r.next,"tangent":iv(r.tangent),"proposal":r.proposal,
 "epsilon":r.derivative_defect,"half_hessian":r.half_hessian,"before_radius":r.before_radius,"after_radius":r.after_radius,
 "remainder_radius":r.remainder_radius,"dual_residual":iv(r.global_dual_residual),
 "ports":r.ports.iter().map(|d|json!({"id":d.id,"interval":iv(d.interval)})).collect::<Vec<_>>()})).collect::<Vec<_>>(),
 "work":g.work})
}
#[test]
fn original_nonlinear_map_and_perturbed_tangent_dual() {
    let (m, y, actual) = fixture();
    for (shift, dual) in [(0., 0.), (0.125, 1.)] {
        let mut o = opts(Reference::DeclaredDiscreteMap);
        o.tangent_shift = shift;
        o.dual_perturbation = dual;
        let g = quadratic_maps(o, &m, &y, 0.2, goal(), None).unwrap();
        assert!(g.ideal_goal_difference.lo <= actual[0] && g.ideal_goal_difference.hi >= actual[1]);
        assert!(g.map_remainder_radius > 0. && g.terminal_remainder_radius > 0.);
        if dual > 0. {
            assert!(g.global_dual_radius > 0. && g.terminal_dual_radius > 0.);
        }
        if shift > 0. {
            assert!(
                g.steps
                    .iter()
                    .all(|s| s.derivative_defect >= 0.1249999999999998)
            );
        }
        // The nominal center alone cannot certify the nonlinear target.
        assert!(actual[1] < g.center || actual[0] > g.center);
        println!(
            "N08_MAP {}",
            json!({"tangent_shift":shift,"dual_perturbation":dual,"numbers":numbers(&g)})
        );
    }
}
#[test]
fn incompatible_reference_context_and_tube_fail_closed() {
    let (m, y, _) = fixture();
    assert_eq!(
        quadratic_maps(opts(Reference::ExactOde), &m, &y, 0.2, goal(), None).unwrap_err(),
        GoalError::MissingTau
    );
    assert_eq!(
        quadratic_maps(opts(Reference::ExactStageMethod), &m, &y, 0.2, goal(), None).unwrap_err(),
        GoalError::WrongReference
    );
    assert_eq!(
        quadratic_maps(
            opts(Reference::AdmittedFullState),
            &m,
            &y,
            0.2,
            goal(),
            None
        )
        .unwrap_err(),
        GoalError::UnresolvedTrace
    );
    let mut o = opts(Reference::DeclaredDiscreteMap);
    o.operator = OperatorPolicy::StateDependentUnbound;
    assert_eq!(
        quadratic_maps(o, &m, &y, 0.2, goal(), None).unwrap_err(),
        GoalError::MissingOperatorDerivative
    );
    o = opts(Reference::DeclaredDiscreteMap);
    o.boundary = Boundary::UnboundConnection;
    assert_eq!(
        quadratic_maps(o, &m, &y, 0.2, goal(), None).unwrap_err(),
        GoalError::MissingConnection
    );
    o = opts(Reference::DeclaredDiscreteMap);
    o.domain = Interval::new(0.24, 0.26).unwrap();
    assert_eq!(
        quadratic_maps(o, &m, &y, 0.2, goal(), None).unwrap_err(),
        GoalError::TubeOutsideDomain
    );
}
#[test]
fn tangent_and_defect_owner_discriminators() {
    let (m, y, _) = fixture();
    let mut p: Vec<_> = m
        .iter()
        .enumerate()
        .map(|(i, &q)| TangentProposal {
            step: i,
            at: y[i],
            map: q,
            value: 1.,
        })
        .collect();
    let good = quadratic_maps(
        opts(Reference::DeclaredDiscreteMap),
        &m,
        &y,
        0.2,
        goal(),
        Some(&p),
    )
    .unwrap();
    assert!(good.steps.iter().any(|s| s.derivative_defect > 0.));
    p[1].at = y[0];
    assert_eq!(
        quadratic_maps(
            opts(Reference::DeclaredDiscreteMap),
            &m,
            &y,
            0.2,
            goal(),
            Some(&p)
        )
        .unwrap_err(),
        GoalError::StaleTangent
    );
    let id = PortId {
        step: 1,
        kind: PortKind::Stage,
    };
    assert_eq!(
        validate_unique_ports(&[id, id]).unwrap_err(),
        GoalError::DuplicatePort
    );
    assert!(
        validate_unique_ports(&[
            id,
            PortId {
                step: 1,
                kind: PortKind::Assembly
            }
        ])
        .is_ok()
    );
}
fn export_native(
    a: f64,
    h: f64,
    n: usize,
    mode: LocalMode,
    r: Reference,
    init_ref: f64,
    init_comp: f64,
) {
    let mut o = opts(r);
    o.local_mode = mode;
    let g = native_decay(o, a, h, n, init_ref, init_comp, goal(), &lin()).unwrap();
    assert_eq!(g.records.len(), n);
    assert_eq!(g.goal.reference, r);
    assert_eq!(g.goal.work.native_steps, n as u64);
    assert_eq!(g.goal.work.stage_target_witnesses, (8 * n) as u64);
    assert!(g.records.iter().all(|v| v.accepted));
    if r == Reference::ExactStageMethod {
        assert!(g.records.iter().all(|v| v.tau.lo == 0. && v.tau.hi == 0.));
        assert_eq!(g.goal.work.exp_series_terms, 0);
    } else {
        // A nonzero truncation defect is a sign/domain statement,
        // not an arbitrary lower bound on its magnitude. Each registered
        // decay fixture has an independently checked negative tau.
        assert!(g.records.iter().all(|v| v.tau.hi < 0.0));
        assert_eq!(g.goal.work.exp_series_terms, 19);
        let exact = init_ref * (a * h * n as f64).exp();
        // This check is just a rounded sanity check; Python independently checks
        // exact rational series brackets after runtime export.
        let diff = exact * exact + 2. * exact - g.goal.computed_goal;
        assert!(
            g.goal.interval.contains(diff),
            "{diff} {:?}",
            g.goal.interval
        );
    }
    if mode == LocalMode::Signed {
        assert_eq!(g.goal.work.local_dual_solves, (8 * n) as u64);
    } else {
        assert_eq!(g.goal.work.local_dual_solves, 0);
    }
    let records=g.records.iter().map(|v|json!({"index":v.index,"t":v.t,"h":v.h,"y":v.y,"next":v.next,"stages":v.stages,
  "stage":iv(v.stage_defect),"assembly":iv(v.assembly_defect),"tau":iv(v.tau),"method_multiplier":iv(v.method_multiplier),
  "embedded_wrms":v.native_error_norm})).collect::<Vec<_>>();
    println!(
        "N08_NATIVE {}",
        json!({"a":a,"h":h,"n":n,"mode":format!("{:?}",mode),"initial_reference":init_ref,
  "initial_computed":init_comp,"numbers":numbers(&g.goal),"records":records})
    );
}
#[test]
fn native_fixed_grid_method_forward_and_signed() {
    for mode in [LocalMode::Forward, LocalMode::Signed] {
        export_native(-2., 0.125, 4, mode, Reference::ExactStageMethod, 1., 1.);
    }
}
#[test]
fn native_fixed_grid_ode_has_independent_nonzero_tau() {
    for h in [0.125, 0.0625] {
        let n = (0.5 / h) as usize;
        export_native(-2., h, n, LocalMode::Signed, Reference::ExactOde, 1., 1.);
    }
}
#[test]
fn exact_stage_reference_distinct_from_ode_and_perturbed_initial() {
    export_native(
        -2.,
        0.0625,
        8,
        LocalMode::Signed,
        Reference::ExactStageMethod,
        1.0001,
        1.,
    );
    let o = opts(Reference::ExactOde);
    assert_eq!(
        native_decay(o, -20., 0.125, 4, 1., 1., goal(), &lin()).unwrap_err(),
        GoalError::MissingTau
    );
}
