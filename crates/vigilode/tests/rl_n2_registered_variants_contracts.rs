//! Contracts for RL-N2 (OD-R1): fixing defect D-R2-1 and registering the three
//! opt-in RODAS5P routes (`mass-fast`, `sparse-direct-dense`,
//! `matrix-free-column-tested-fast-kernels`) as explicit-only route variants.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use rodas5p_integrators::RoutingOptions;
use vigilode::coloring::SparsityPattern;
use vigilode::mass_fast::{
    ENTRY_MASS_FAST_DENSE, ENTRY_MASS_FAST_DENSE_INTERIOR, ENTRY_MASS_FAST_ENDPOINT,
    MassFastRefusal,
};
use vigilode::mf_coupled::{ENTRY_MF_COUPLED, MfCoupledOptions};
use vigilode::{
    Atol, CallbackError, CapabilitySet, DerivativeFallback, Direction, FacadeRoute,
    GeneralOdePolicy, InteriorError, Jacobian, MethodAutoPolicy, MethodChoice, MethodFacts,
    MethodParams, MethodQualification, MethodRefusalReason, MethodRegistry, MethodRouteRefusal,
    OptInFallbackReason, Options, Problem, ProblemRegime, Rodas5p, Rodas5pOptInRoute, SparseLuPath,
    Unsupported, VigilODE,
};

fn robertson_mass_problem(with_events: bool) -> Problem {
    let mut p = Problem::new(3, |_, y, f| {
        f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        f[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        f[2] = y[0] + y[1] + y[2] - 1.0;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, y, jac| {
        jac.copy_from_slice(&[
            -0.04,
            1.0e4 * y[2],
            1.0e4 * y[1],
            0.04,
            -1.0e4 * y[2] - 6.0e7 * y[1],
            -1.0e4 * y[1],
            1.0,
            1.0,
            1.0,
        ]);
        Ok(())
    }))
    .mass(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
    .autonomous();
    if with_events {
        p = p.event(|_, y| y[0] - 0.5, Direction::Down);
    }
    p
}

fn sparse_periodic_problem(n: usize) -> Problem {
    let inv = (n as f64 / (2.0 * std::f64::consts::PI)).powi(2);
    let rows: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let mut r = vec![(i + n - 1) % n, i, (i + 1) % n];
            r.sort_unstable();
            r
        })
        .collect();
    let pattern = SparsityPattern::from_rows(n, &rows).expect("pattern");
    Problem::new(n, move |_, y, f| {
        for i in 0..n {
            f[i] = 0.05 * inv * (y[(i + n - 1) % n] - 2.0 * y[i] + y[(i + 1) % n])
                + 2.0 * y[i] * (1.0 - y[i] * y[i]);
        }
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_, y, v, out| {
        for i in 0..n {
            out[i] = 0.05 * inv * (v[(i + n - 1) % n] - 2.0 * v[i] + v[(i + 1) % n])
                + 2.0 * (1.0 - 3.0 * y[i] * y[i]) * v[i];
        }
        Ok(())
    }))
    .autonomous()
}

fn jvp_only_problem(n: usize) -> Problem {
    let inv = (n as f64 / (2.0 * std::f64::consts::PI)).powi(2);
    Problem::new(n, move |_, y, f| {
        for i in 0..n {
            f[i] = 0.08 * inv * (y[(i + n - 1) % n] - 2.0 * y[i] + y[(i + 1) % n])
                + 3.0 * y[i] * (1.0 - y[i]) * (y[i] - 0.3);
        }
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(move |_, y, v, out| {
        for i in 0..n {
            let dr =
                3.0 * ((1.0 - y[i]) * (y[i] - 0.3) - y[i] * (y[i] - 0.3) + y[i] * (1.0 - y[i]));
            out[i] = 0.08 * inv * (v[(i + n - 1) % n] - 2.0 * v[i] + v[(i + 1) % n]) + dr * v[i];
        }
        Ok(())
    }))
    .autonomous()
}

fn dense_ode_problem() -> Problem {
    Problem::new(2, |_, y, f| {
        f[0] = -100.0 * y[0] + y[1];
        f[1] = -y[1];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, _, jac| {
        jac.copy_from_slice(&[-100.0, 1.0, 0.0, -1.0]);
        Ok(())
    }))
    .autonomous()
}

/// A-01 / D-R2-1: `MfCoupledOptions::default()` uses the routed inner tolerance
/// (`1e-10`) at every `rtol`, while `inner_rtol_factor` stays an explicit parameter.
#[test]
fn a01_mf_coupled_default_uses_routed_inner_tolerance_at_every_rtol() {
    let routed = RoutingOptions::default().matrix_free.rtol;
    let defaults = MfCoupledOptions::default();
    for rtol in [1e-12, 1e-9, 1e-7, 1e-5, 1e-3, 1e-1, 1.0, 1e3] {
        assert_eq!(
            defaults.inner_rtol(rtol),
            routed,
            "default inner_rtol({rtol:e}) must equal routed {routed:e}"
        );
    }
    let research = MfCoupledOptions {
        inner_rtol_factor: 0.01,
        ..MfCoupledOptions::default()
    };
    assert!((research.inner_rtol(1e-5) / 1e-7 - 1.0).abs() < 1e-12);
}

/// A-02 / C1 & C7: each of the three variants is explicit-only, refused under
/// General and Auto with `ExplicitChoiceOnly`, reachable by Explicit("rodas5p")
/// with `ImplementedUnqualified`, and carries VR1-B / L-0335 notes in catalog.
#[test]
fn a02_c1_c7_explicit_only_and_catalog_envelope() {
    let entry = MethodRegistry::entry("rodas5p").expect("rodas5p entry");
    let labels: Vec<&str> = entry.route_variants.iter().map(|v| v.label).collect();
    assert!(labels.contains(&"mass-fast"));
    assert!(labels.contains(&"sparse-direct-dense"));
    assert!(labels.contains(&"matrix-free-column-tested-fast-kernels"));

    let mf_var = entry
        .route_variants
        .iter()
        .find(|v| v.label == "matrix-free-column-tested-fast-kernels")
        .expect("mf variant");
    assert!(mf_var.notes.contains("1e-9") && mf_var.notes.contains("L-0335"));

    let auto = MethodAutoPolicy {
        regime: ProblemRegime::Stiff,
        allowed: CapabilitySet {
            provided_jvp: true,
            finite_difference: true,
            automatic_differentiation: true,
            explicit_jacobian: true,
            dense_matrix: true,
            newton: true,
        },
        admit_unqualified: true,
        fallback: vigilode::MethodFallback::Never,
        use_measured_evidence: false,
        evidence: &[],
    };
    let general = GeneralOdePolicy {
        regime: ProblemRegime::Stiff,
        derivatives: DerivativeFallback::AllowFiniteDifference,
        max_dense_dimension: 256,
        allow_matrix_free: true,
    };

    let cases: Vec<(Problem, Options, Rodas5pOptInRoute, FacadeRoute, &str)> = vec![
        (
            robertson_mass_problem(false),
            Options::default(),
            Rodas5pOptInRoute::MassFast {
                fallback_to_shipped: false,
            },
            FacadeRoute::MassFast,
            "rodas5p/mass-fast",
        ),
        (
            sparse_periodic_problem(24),
            Options {
                dense_output: true,
                ..Options::default()
            },
            Rodas5pOptInRoute::SparseDirectDense {
                path: SparseLuPath::default(),
                fallback_to_shipped: false,
            },
            FacadeRoute::SparseDirectDense,
            "rodas5p/sparse-direct-dense",
        ),
        (
            jvp_only_problem(32),
            Options::default(),
            Rodas5pOptInRoute::MatrixFreeRegistered {
                fallback_to_shipped: false,
            },
            FacadeRoute::MatrixFreeColumnTestedFastKernels,
            "rodas5p/matrix-free-column-tested-fast-kernels",
        ),
    ];

    for (prob, opts, opt_in, expected_route, expected_id) in cases {
        let params = MethodParams {
            opt_in_route: opt_in,
            ..MethodParams::default()
        };
        // General refuses with ExplicitChoiceOnly
        match MethodRegistry::route_with(&prob, &opts, &MethodChoice::General(general), &params) {
            Err(MethodRouteRefusal::Method { reasons, .. }) => {
                assert!(reasons.contains(&MethodRefusalReason::ExplicitChoiceOnly));
            }
            other => panic!("expected ExplicitChoiceOnly for General, got {other:?}"),
        }
        // Auto refuses rodas5p with ExplicitChoiceOnly
        match MethodRegistry::route_with(&prob, &opts, &MethodChoice::Auto(auto), &params) {
            Err(MethodRouteRefusal::NoAdmittedMethod { ranking }) => {
                let row = ranking.iter().find(|r| r.method_id == "rodas5p").unwrap();
                assert!(
                    row.refusals
                        .contains(&MethodRefusalReason::ExplicitChoiceOnly)
                );
            }
            Ok(plan) => {
                let row = plan
                    .ranking
                    .iter()
                    .find(|r| r.method_id == "rodas5p")
                    .unwrap();
                assert!(
                    row.refusals
                        .contains(&MethodRefusalReason::ExplicitChoiceOnly)
                );
            }
            other => panic!("unexpected Auto outcome: {other:?}"),
        }
        // Explicit("rodas5p") admits with ImplementedUnqualified
        let plan =
            MethodRegistry::route_with(&prob, &opts, &MethodChoice::Explicit("rodas5p"), &params)
                .expect("explicit admitted");
        assert_eq!(plan.route.facade_route, Some(expected_route));
        assert_eq!(plan.route.id(), expected_id);
        assert_eq!(
            plan.route.qualification,
            MethodQualification::ImplementedUnqualified
        );
    }
}

/// A-04 / C3: truthful catalog — executed route maps to a catalog variant whose
/// support flags cover what `(problem, options)` used, and view names driver,
/// stage client, and entry point.
#[test]
fn a04_c3_truthful_catalog_and_run_record_identities() {
    let entry = MethodRegistry::entry("rodas5p").unwrap();
    let check_truthful = |prob: &Problem,
                          span: (f64, f64),
                          y0: &[f64],
                          opts: &Options,
                          opt_in: Rodas5pOptInRoute,
                          expected_route: FacadeRoute,
                          expected_entry: &str,
                          expected_client: Option<&str>| {
        let params = MethodParams {
            opt_in_route: opt_in,
            ..MethodParams::default()
        };
        let plan =
            MethodRegistry::route_with(prob, opts, &MethodChoice::Explicit("rodas5p"), &params)
                .expect("plan");
        let sol = MethodRegistry::solve(prob, span, y0, opts, &plan).expect("solve");
        let view = sol.view();
        assert!(view.is_success());
        let executed = view.route().facade_route.expect("facade route");
        assert_eq!(executed, expected_route);
        let variant = entry
            .route_variants
            .iter()
            .find(|v| v.facade_route == executed)
            .expect("catalog variant");
        let facts = MethodFacts::of(prob, opts);
        if facts.mass {
            assert!(
                variant.supports_mass,
                "variant {} must support mass",
                variant.label
            );
        }
        if facts.dense_output {
            assert!(
                variant.supports_dense_output,
                "variant {} must support dense output",
                variant.label
            );
        }
        if facts.events {
            assert!(
                variant.supports_events,
                "variant {} must support events",
                variant.label
            );
        }
        assert!(!view.executed_driver().is_empty());
        assert_eq!(view.executed_entry_point(), Some(expected_entry));
        assert_eq!(view.executed_stage_client(), expected_client);
    };

    let mass_p = robertson_mass_problem(false);
    check_truthful(
        &mass_p,
        (0.0, 1.0),
        &[1.0, 0.0, 0.0],
        &Options::default(),
        Rodas5pOptInRoute::MassFast {
            fallback_to_shipped: false,
        },
        FacadeRoute::MassFast,
        ENTRY_MASS_FAST_ENDPOINT,
        Some(rodas5p_integrators::stage_clients::MASS_DENSE_LU_CLIENT_ID),
    );
    check_truthful(
        &mass_p,
        (0.0, 1.0),
        &[1.0, 0.0, 0.0],
        &Options {
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            ..Options::default()
        },
        Rodas5pOptInRoute::MassFast {
            fallback_to_shipped: false,
        },
        FacadeRoute::MassFast,
        ENTRY_MASS_FAST_DENSE_INTERIOR,
        Some(rodas5p_integrators::stage_clients::MASS_DENSE_LU_CLIENT_ID),
    );
    check_truthful(
        &mass_p,
        (0.0, 1.0),
        &[1.0, 0.0, 0.0],
        &Options {
            dense_output: true,
            interior_error: InteriorError::Off,
            ..Options::default()
        },
        Rodas5pOptInRoute::MassFast {
            fallback_to_shipped: false,
        },
        FacadeRoute::MassFast,
        ENTRY_MASS_FAST_DENSE,
        Some(rodas5p_integrators::stage_clients::MASS_DENSE_LU_CLIENT_ID),
    );

    let sp = sparse_periodic_problem(24);
    let y0_24: Vec<f64> = (0..24)
        .map(|i| 0.3 + 0.2 * (2.0 * std::f64::consts::PI * i as f64 / 24.0).sin())
        .collect();
    for interior in [InteriorError::WFilteredEnforce, InteriorError::Off] {
        let opts = Options {
            dense_output: true,
            interior_error: interior,
            ..Options::default()
        };
        let params = MethodParams {
            opt_in_route: Rodas5pOptInRoute::SparseDirectDense {
                path: SparseLuPath::default(),
                fallback_to_shipped: false,
            },
            ..MethodParams::default()
        };
        let plan =
            MethodRegistry::route_with(&sp, &opts, &MethodChoice::Explicit("rodas5p"), &params)
                .expect("plan");
        let sol = MethodRegistry::solve(&sp, (0.0, 0.5), &y0_24, &opts, &plan).expect("solve");
        let view = sol.view();
        assert!(view.is_success());
        assert_eq!(
            view.route().facade_route,
            Some(FacadeRoute::SparseDirectDense)
        );
        assert_eq!(
            view.executed_stage_client(),
            Some(rodas5p_integrators::stage_clients::SPARSE_LU_CLIENT_ID)
        );
        assert!(view.executed_entry_point().is_some());
    }

    let mf_p = jvp_only_problem(32);
    let y0_32: Vec<f64> = (0..32)
        .map(|i| 0.5 + 0.4 * (2.0 * std::f64::consts::PI * i as f64 / 32.0).cos())
        .collect();
    check_truthful(
        &mf_p,
        (0.0, 0.5),
        &y0_32,
        &Options::default(),
        Rodas5pOptInRoute::MatrixFreeRegistered {
            fallback_to_shipped: false,
        },
        FacadeRoute::MatrixFreeColumnTestedFastKernels,
        ENTRY_MF_COUPLED,
        None,
    );
}

/// A-05 / C4: typed refusals before any callback and typed fallback records
/// when `fallback_to_shipped = true`.
#[test]
fn a05_c4_typed_refusals_and_fallback_to_shipped() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c1 = calls.clone();
    let counting_ode = Problem::new(2, move |_, y, f| {
        c1.fetch_add(1, Ordering::SeqCst);
        f[0] = -y[0];
        f[1] = -2.0 * y[1];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, _, j| {
        j.copy_from_slice(&[-1.0, 0.0, 0.0, -2.0]);
        Ok(())
    }))
    .autonomous();

    // 1. MassFastRefusal::NoMassMatrix (strict refusal before callback)
    let mf_strict = MethodParams {
        opt_in_route: Rodas5pOptInRoute::MassFast {
            fallback_to_shipped: false,
        },
        ..MethodParams::default()
    };
    match MethodRegistry::route_with(
        &counting_ode,
        &Options::default(),
        &MethodChoice::Explicit("rodas5p"),
        &mf_strict,
    ) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
            assert!(reasons.contains(&MethodRefusalReason::MassFast(
                MassFastRefusal::NoMassMatrix
            )));
        }
        other => panic!("expected NoMassMatrix, got {other:?}"),
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // 2. MassFastRefusal::Events & InteriorEnforce (strict refusals)
    let mass_ev = robertson_mass_problem(true);
    let opts_dense = Options {
        dense_output: true,
        ..Options::default()
    };
    match MethodRegistry::route_with(
        &mass_ev,
        &opts_dense,
        &MethodChoice::Explicit("rodas5p"),
        &mf_strict,
    ) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
            assert!(reasons.contains(&MethodRefusalReason::MassFast(MassFastRefusal::Events)));
        }
        other => panic!("expected Events refusal, got {other:?}"),
    }

    let mass_plain = robertson_mass_problem(false);
    let opts_enforce = Options {
        dense_output: true,
        interior_error: InteriorError::Enforce,
        ..Options::default()
    };
    match MethodRegistry::route_with(
        &mass_plain,
        &opts_enforce,
        &MethodChoice::Explicit("rodas5p"),
        &mf_strict,
    ) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
            assert!(reasons.contains(&MethodRefusalReason::MassFast(
                MassFastRefusal::InteriorEnforce
            )));
        }
        other => panic!("expected InteriorEnforce refusal, got {other:?}"),
    }

    // 3. MassFastRefusal::NeedsExplicitJacobian
    let jvp_mass = jvp_only_problem(4).mass(vec![
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    match MethodRegistry::route_with(
        &jvp_mass,
        &Options::default(),
        &MethodChoice::Explicit("rodas5p"),
        &mf_strict,
    ) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
            assert!(reasons.contains(&MethodRefusalReason::MassFast(
                MassFastRefusal::NeedsExplicitJacobian
            )));
        }
        other => panic!("expected NeedsExplicitJacobian refusal, got {other:?}"),
    }

    // 4. Fallback to shipped on MassFast (InteriorEnforce -> runs SequentialDense and records reason)
    let mf_fallback = MethodParams {
        opt_in_route: Rodas5pOptInRoute::MassFast {
            fallback_to_shipped: true,
        },
        ..MethodParams::default()
    };
    let plan = MethodRegistry::route_with(
        &mass_plain,
        &opts_enforce,
        &MethodChoice::Explicit("rodas5p"),
        &mf_fallback,
    )
    .expect("fallback plan");
    let sol = MethodRegistry::solve(
        &mass_plain,
        (0.0, 1.0),
        &[1.0, 0.0, 0.0],
        &opts_enforce,
        &plan,
    )
    .expect("fallback solve");
    assert!(sol.is_success());
    assert_eq!(
        sol.view().route().facade_route,
        Some(FacadeRoute::SequentialDense)
    );
    assert_eq!(
        sol.opt_in_fallback_reason(),
        Some(&OptInFallbackReason::MassFast(
            MassFastRefusal::InteriorEnforce
        ))
    );

    // 5. Unsupported refusal & fallback on SparseDirectDense and MatrixFreeRegistered
    let sp_strict = MethodParams {
        opt_in_route: Rodas5pOptInRoute::SparseDirectDense {
            path: SparseLuPath::default(),
            fallback_to_shipped: false,
        },
        ..MethodParams::default()
    };
    match MethodRegistry::route_with(
        &dense_ode_problem(),
        &opts_dense,
        &MethodChoice::Explicit("rodas5p"),
        &sp_strict,
    ) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
            assert!(reasons.contains(&MethodRefusalReason::Implicit(
                Unsupported::SparsePolicyRequiresSparsePattern
            )));
        }
        other => panic!("expected SparsePolicyRequiresSparsePattern, got {other:?}"),
    }

    let sp_fallback = MethodParams {
        opt_in_route: Rodas5pOptInRoute::SparseDirectDense {
            path: SparseLuPath::default(),
            fallback_to_shipped: true,
        },
        ..MethodParams::default()
    };
    let sp_plan = MethodRegistry::route_with(
        &dense_ode_problem(),
        &opts_dense,
        &MethodChoice::Explicit("rodas5p"),
        &sp_fallback,
    )
    .expect("sp fallback");
    let sp_sol = MethodRegistry::solve(
        &dense_ode_problem(),
        (0.0, 0.5),
        &[1.0, 1.0],
        &opts_dense,
        &sp_plan,
    )
    .expect("sp fallback solve");
    assert!(sp_sol.is_success());
    assert_eq!(
        sp_sol.view().route().facade_route,
        Some(FacadeRoute::FastDense)
    );
    assert_eq!(
        sp_sol.opt_in_fallback_reason(),
        Some(&OptInFallbackReason::Unsupported(
            Unsupported::SparsePolicyRequiresSparsePattern
        ))
    );

    let mfc_fallback = MethodParams {
        opt_in_route: Rodas5pOptInRoute::MatrixFreeRegistered {
            fallback_to_shipped: true,
        },
        ..MethodParams::default()
    };
    let mfc_plan = MethodRegistry::route_with(
        &dense_ode_problem(),
        &Options::default(),
        &MethodChoice::Explicit("rodas5p"),
        &mfc_fallback,
    )
    .expect("mfc fallback");
    let mfc_sol = MethodRegistry::solve(
        &dense_ode_problem(),
        (0.0, 0.5),
        &[1.0, 1.0],
        &Options::default(),
        &mfc_plan,
    )
    .expect("mfc fallback solve");
    assert!(mfc_sol.is_success());
    assert_eq!(
        mfc_sol.view().route().facade_route,
        Some(FacadeRoute::DenseFast)
    );
    assert_eq!(
        mfc_sol.opt_in_fallback_reason(),
        Some(&OptInFallbackReason::Unsupported(
            Unsupported::MatrixFreePolicyRequiresJvpRoute
        ))
    );
}

/// A-06 / C5: bit-for-bit adapter parity with direct `VigilODE::solve_*` entries.
#[test]
fn a06_c5_adapter_parity_bit_for_bit() {
    // 1. mass-fast (endpoint and dense)
    let mass_p = robertson_mass_problem(false);
    for dense_output in [false, true] {
        let opts = Options {
            rtol: 1e-6,
            atol: Atol::Scalar(1e-10),
            dense_output,
            ..Options::default()
        };
        let direct = VigilODE::solve_mass_fast(&mass_p, (0.0, 2.0), &[1.0, 0.0, 0.0], &opts)
            .expect("direct mass_fast");
        let params = MethodParams {
            opt_in_route: Rodas5pOptInRoute::MassFast {
                fallback_to_shipped: false,
            },
            ..MethodParams::default()
        };
        let plan =
            MethodRegistry::route_with(&mass_p, &opts, &MethodChoice::Explicit("rodas5p"), &params)
                .expect("plan");
        let via = MethodRegistry::solve(&mass_p, (0.0, 2.0), &[1.0, 0.0, 0.0], &opts, &plan)
            .expect("via");
        assert_eq!(via.view().times(), direct.t.as_slice());
        assert_eq!(via.view().states(), direct.y.as_slice());
        assert_eq!(via.view().work(), direct.stats.counters);
        assert_eq!(
            via.view().steps(),
            (
                direct.stats.accepted_steps as u64,
                direct.stats.rejected_steps as u64
            )
        );
        if dense_output {
            assert_eq!(via.view().at(1.234), direct.at(1.234));
        }
    }

    // 2. sparse-direct-dense
    let sp = sparse_periodic_problem(24);
    let y0_24: Vec<f64> = (0..24)
        .map(|i| 0.3 + 0.2 * (2.0 * std::f64::consts::PI * i as f64 / 24.0).sin())
        .collect();
    let opts_sp = Options {
        rtol: 1e-6,
        atol: Atol::Scalar(1e-9),
        dense_output: true,
        ..Options::default()
    };
    let direct_sp =
        VigilODE::solve_sparse_dense(&sp, (0.0, 1.0), &y0_24, &opts_sp, SparseLuPath::default())
            .expect("direct sparse_dense");
    let params_sp = MethodParams {
        opt_in_route: Rodas5pOptInRoute::SparseDirectDense {
            path: SparseLuPath::default(),
            fallback_to_shipped: false,
        },
        ..MethodParams::default()
    };
    let plan_sp = MethodRegistry::route_with(
        &sp,
        &opts_sp,
        &MethodChoice::Explicit("rodas5p"),
        &params_sp,
    )
    .expect("plan sp");
    let via_sp =
        MethodRegistry::solve(&sp, (0.0, 1.0), &y0_24, &opts_sp, &plan_sp).expect("via sp");
    assert_eq!(via_sp.view().times(), direct_sp.t.as_slice());
    assert_eq!(via_sp.view().states(), direct_sp.y.as_slice());
    assert_eq!(via_sp.view().work(), direct_sp.stats.counters);
    assert_eq!(via_sp.view().at(0.42), direct_sp.at(0.42));

    // 3. matrix-free registered
    let mf_p = jvp_only_problem(32);
    let y0_32: Vec<f64> = (0..32)
        .map(|i| 0.5 + 0.4 * (2.0 * std::f64::consts::PI * i as f64 / 32.0).cos())
        .collect();
    let opts_mf = Options {
        rtol: 1e-6,
        atol: Atol::Scalar(1e-9),
        ..Options::default()
    };
    let direct_mf = VigilODE::solve_matrix_free_coupled(
        &mf_p,
        (0.0, 1.0),
        &y0_32,
        &opts_mf,
        MfCoupledOptions::default(),
    )
    .expect("direct mf");
    let params_mf = MethodParams {
        opt_in_route: Rodas5pOptInRoute::MatrixFreeRegistered {
            fallback_to_shipped: false,
        },
        ..MethodParams::default()
    };
    let plan_mf = MethodRegistry::route_with(
        &mf_p,
        &opts_mf,
        &MethodChoice::Explicit("rodas5p"),
        &params_mf,
    )
    .expect("plan mf");
    let via_mf =
        MethodRegistry::solve(&mf_p, (0.0, 1.0), &y0_32, &opts_mf, &plan_mf).expect("via mf");
    assert_eq!(via_mf.view().times(), direct_mf.t.as_slice());
    assert_eq!(via_mf.view().states(), direct_mf.y.as_slice());
    assert_eq!(via_mf.view().work(), direct_mf.stats.counters);
    assert_eq!(
        via_mf.view().steps(),
        (
            direct_mf.stats.accepted_steps as u64,
            direct_mf.stats.rejected_steps as u64
        )
    );
    // Capabilities untouched (C2)
    assert_eq!(
        Rodas5p::capabilities(&mass_p, &Options::default())
            .unwrap()
            .route,
        FacadeRoute::SequentialDense
    );
}
