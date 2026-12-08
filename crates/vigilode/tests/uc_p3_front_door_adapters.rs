//! Registry adapters of the remaining front doors whose input is a problem (plan
//! VIGILODE-UC-20261201, node UC-P3): `ReleaseEndpoint::solve` and `SwitchingSolver::solve`.
//!
//! - each adapter is its direct call bit for bit: times, states, counters, steps;
//! - the endpoint adapter plans the branch that its policy takes and the view reports the
//!   branch that ran;
//! - every refusal that the declared facts, the policy or the configuration decide is
//!   found by `MethodRegistry::route_with`, the direct call refuses the same request, and
//!   neither enters user code;
//! - the view covers the switching record: committed windows, the work of every batch and
//!   a typed stop;
//! - both entries are reached by an explicit choice only.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
use vigilode::{
    Atol, CallbackError, CapabilitySet, DerivativeFallback, ExplicitUnsupported, FacadeRoute,
    Jacobian, METHOD_CATALOG_VERSION, METHOD_ID_RELEASE_ENDPOINT, METHOD_ID_SWITCHING,
    MethodAutoPolicy, MethodChoice, MethodFailure, MethodFallback, MethodOutputGrid, MethodParams,
    MethodQualification, MethodRefusalReason, MethodRegistry, MethodResult, MethodRouteRefusal,
    MethodSolution, MethodSolveError, Options, PortfolioError, Problem, ProblemRegime, Rodas5p,
    SwitchingConfig, SwitchingSolution, SwitchingSolver, VigilODE,
};

type Calls = Arc<AtomicUsize>;

const N: usize = 10;

fn calls() -> Calls {
    Arc::new(AtomicUsize::new(0))
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

fn bits_all(rows: &[Vec<f64>]) -> Vec<Vec<u64>> {
    rows.iter().map(|row| bits(row)).collect()
}

fn options(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(1.0e-3 * rtol),
        ..Options::default()
    }
}

/// Rates of a chain whose stiffness grows along the state.
fn rate(i: usize, stiffness: f64) -> f64 {
    1.0 + stiffness * (i as f64 / (N - 1) as f64).powi(2)
}

/// Entry `(i, j)` of the Jacobian of [`chain`].
fn jacobian_entry(y: &[f64], i: usize, j: usize, stiffness: f64) -> f64 {
    let mut value = 0.0;
    if i == j {
        value -= rate(i, stiffness) + if i > 0 { 0.5 } else { 0.0 };
    }
    if i > 0 && j + 1 == i {
        value += 0.5;
    }
    if i + 1 < N && j == i + 1 {
        value += 0.2 * y[i + 1].cos();
    }
    value
}

/// `y_i' = -k_i y_i + 0.5 (y_{i-1} - y_i) + 0.2 sin(y_{i+1})`, autonomous, with a dense
/// Jacobian or a JVP; every callback entry is counted.
fn chain(stiffness: f64, jvp: bool, entries: &Calls) -> Problem {
    let rhs_entries = entries.clone();
    let problem = Problem::new(N, move |_t, y, dy| {
        rhs_entries.fetch_add(1, Ordering::SeqCst);
        for i in 0..N {
            let left = if i > 0 { y[i - 1] - y[i] } else { 0.0 };
            let right = if i + 1 < N { y[i + 1].sin() } else { 0.0 };
            dy[i] = -rate(i, stiffness) * y[i] + 0.5 * left + 0.2 * right;
        }
        Ok::<(), CallbackError>(())
    })
    .autonomous();
    let provider_entries = entries.clone();
    if jvp {
        problem.jacobian(Jacobian::jvp(move |_t, y, v, out| {
            provider_entries.fetch_add(1, Ordering::SeqCst);
            for (i, o) in out.iter_mut().enumerate() {
                *o = (0..N)
                    .map(|j| jacobian_entry(y, i, j, stiffness) * v[j])
                    .sum();
            }
            Ok(())
        }))
    } else {
        problem.jacobian(Jacobian::dense(move |_t, y, jac| {
            provider_entries.fetch_add(1, Ordering::SeqCst);
            for i in 0..N {
                for j in 0..N {
                    jac[i * N + j] = jacobian_entry(y, i, j, stiffness);
                }
            }
            Ok(())
        }))
    }
}

/// `y' = -y` without a derivative provider; every right-hand side entry is counted.
fn decay_without_provider(entries: &Calls) -> Problem {
    let entries = entries.clone();
    Problem::new(N, move |_t, y: &[f64], dy: &mut [f64]| {
        entries.fetch_add(1, Ordering::SeqCst);
        dy.iter_mut().zip(y).for_each(|(d, v)| *d = -v);
        Ok::<(), CallbackError>(())
    })
    .autonomous()
}

fn y0() -> Vec<f64> {
    (0..N).map(|i| 1.0 - 0.05 * i as f64).collect()
}

fn endpoint_params(policy: EndpointPolicy) -> MethodParams {
    MethodParams {
        endpoint: Some(policy),
        ..MethodParams::default()
    }
}

fn switching_params(config: SwitchingConfig) -> MethodParams {
    MethodParams {
        switching: Some(config),
        ..MethodParams::default()
    }
}

fn stiff_policy() -> EndpointPolicy {
    EndpointPolicy {
        derivatives: DerivativeFallback::ProvidedOnly,
        regime: ProblemRegime::Stiff,
        ..EndpointPolicy::default()
    }
}

fn registry(
    problem: &Problem,
    span: (f64, f64),
    y: &[f64],
    opts: &Options,
    method_id: &str,
    params: &MethodParams,
) -> MethodSolution {
    let plan =
        MethodRegistry::route_with(problem, opts, &MethodChoice::Explicit(method_id), params)
            .expect("an admitted route");
    MethodRegistry::solve(problem, span, y, opts, &plan).expect("a registry solve")
}

fn assert_same_switching(a: &SwitchingSolution, b: &SwitchingSolution, label: &str) {
    assert_eq!(a.success, b.success, "{label}");
    assert_eq!(a.message, b.message, "{label}");
    assert_eq!(bits(&a.t), bits(&b.t), "{label}");
    assert_eq!(bits_all(&a.y), bits_all(&b.y), "{label}");
    assert_eq!(a.stats.attempts, b.stats.attempts, "{label}");
    assert_eq!(a.stats.accepted_steps, b.stats.accepted_steps, "{label}");
    assert_eq!(a.stats.rejected_steps, b.stats.rejected_steps, "{label}");
    assert_eq!(a.stats.rhs_calls, b.stats.rhs_calls, "{label}");
    assert_eq!(a.stats.jacobian_builds, b.stats.jacobian_builds, "{label}");
    assert_eq!(a.stats.linear_solves, b.stats.linear_solves, "{label}");
    assert_eq!(a.stats.switches, b.stats.switches, "{label}");
    assert_eq!(a.stats.segments.len(), b.stats.segments.len(), "{label}");
}

/// (label, policy, JVP provider, stiffness, the branch the policy takes)
type EndpointCase = (&'static str, EndpointPolicy, bool, f64, &'static str);

fn endpoint_cases() -> Vec<EndpointCase> {
    vec![
        (
            "default policy",
            EndpointPolicy::default(),
            false,
            50.0,
            "explicit-dopri5",
        ),
        (
            "stiff, dense provider",
            stiff_policy(),
            false,
            5.0e3,
            "rodas5p",
        ),
        (
            "stiff, JVP provider",
            stiff_policy(),
            true,
            5.0e3,
            "rodas5p-matrix-free-column-tested",
        ),
        (
            "unknown regime, replay-safe callbacks",
            EndpointPolicy {
                derivatives: DerivativeFallback::ProvidedOnly,
                regime: ProblemRegime::Unknown,
                replay_safe_callbacks: true,
                ..EndpointPolicy::default()
            },
            false,
            5.0e3,
            "switching-window-adapter",
        ),
    ]
}

#[test]
fn the_endpoint_adapter_is_the_direct_call_bit_for_bit_on_every_branch() {
    let span = (0.0, 2.0);
    let y = y0();
    for (name, policy, jvp, stiffness, variant) in endpoint_cases() {
        for rtol in [1.0e-4, 1.0e-7] {
            let label = format!("{name}, rtol {rtol:e}");
            let opts = options(rtol);
            let entries = calls();
            let problem = chain(stiffness, jvp, &entries);
            let params = endpoint_params(policy);
            let plan = MethodRegistry::route_with(
                &problem,
                &opts,
                &MethodChoice::Explicit(METHOD_ID_RELEASE_ENDPOINT),
                &params,
            )
            .expect("an admitted route");
            assert_eq!(plan.route.variant, variant, "{label}");
            assert_eq!(
                plan.route.qualification,
                MethodQualification::ImplementedUnqualified,
                "{label}"
            );
            assert_eq!(
                entries.load(Ordering::SeqCst),
                0,
                "{label}: routing entered user code"
            );
            let solution =
                MethodRegistry::solve(&problem, span, &y, &opts, &plan).expect("a solve");
            let through_registry = entries.swap(0, Ordering::SeqCst);
            let direct = ReleaseEndpoint::solve(&problem, span, &y, &opts, policy).expect("direct");
            assert_eq!(
                entries.load(Ordering::SeqCst),
                through_registry,
                "{label}: callbacks"
            );
            let view = solution.view();
            assert!(view.is_success(), "{label}");
            assert!(view.failure().is_none(), "{label}");
            assert_eq!(
                view.route().variant,
                variant,
                "{label}: the executed branch"
            );
            match (view.native(), &direct) {
                (
                    MethodResult::Endpoint(EndpointOutcome::Explicit(a)),
                    EndpointOutcome::Explicit(b),
                ) => {
                    assert_eq!(bits(&a.t), bits(&b.t), "{label}");
                    assert_eq!(bits_all(&a.y), bits_all(&b.y), "{label}");
                    assert_eq!(a.stats.counters, b.stats.counters, "{label}");
                    assert_eq!(a.stats.accepted_steps, b.stats.accepted_steps, "{label}");
                    assert_eq!(view.executed_driver(), b.stats.method, "{label}");
                    assert_eq!(view.output_grid(), MethodOutputGrid::Endpoints, "{label}");
                }
                (
                    MethodResult::Endpoint(EndpointOutcome::Implicit(a)),
                    EndpointOutcome::Implicit(b),
                ) => {
                    assert_eq!(a.status, b.status, "{label}");
                    assert_eq!(bits(&a.t), bits(&b.t), "{label}");
                    assert_eq!(bits_all(&a.y), bits_all(&b.y), "{label}");
                    assert_eq!(a.stats.counters, b.stats.counters, "{label}");
                    assert_eq!(a.stats.accepted_steps, b.stats.accepted_steps, "{label}");
                    assert_eq!(a.stats.route.driver_id, b.stats.route.driver_id, "{label}");
                    assert_eq!(view.executed_driver(), b.stats.route.driver_id, "{label}");
                    assert_eq!(
                        view.route().facade_route == Some(FacadeRoute::MatrixFree),
                        variant == "rodas5p-matrix-free-column-tested",
                        "{label}"
                    );
                    assert_eq!(view.work(), b.stats.counters, "{label}");
                }
                (
                    MethodResult::Endpoint(EndpointOutcome::Adaptive(a)),
                    EndpointOutcome::Adaptive(b),
                ) => {
                    assert_same_switching(a, b, &label);
                    assert_eq!(
                        view.output_grid(),
                        MethodOutputGrid::CommittedWindows,
                        "{label}"
                    );
                }
                _ => panic!("{label}: the registry and the direct call took different branches"),
            }
        }
    }
}

#[test]
fn the_switching_adapter_is_the_direct_call_bit_for_bit() {
    let span = (0.0, 2.0);
    let y = y0();
    let configs = [
        ("forbidden fallback", SwitchingConfig::default()),
        (
            "provided derivatives",
            SwitchingConfig::route_registry(DerivativeFallback::ProvidedOnly),
        ),
    ];
    for (name, config) in configs {
        for stiffness in [5.0, 5.0e3] {
            for rtol in [1.0e-4, 1.0e-7] {
                let label = format!("{name}, stiffness {stiffness}, rtol {rtol:e}");
                let opts = options(rtol);
                let entries = calls();
                let problem = chain(stiffness, false, &entries);
                let params = switching_params(config.clone());
                let solution = registry(&problem, span, &y, &opts, METHOD_ID_SWITCHING, &params);
                let through_registry = entries.swap(0, Ordering::SeqCst);
                let direct =
                    SwitchingSolver::solve(&problem, span, &y, &opts, &config).expect("direct");
                assert_eq!(
                    entries.load(Ordering::SeqCst),
                    through_registry,
                    "{label}: callbacks"
                );
                let MethodResult::Switching(native) = solution.view().native() else {
                    panic!("{label}: not a switching record");
                };
                assert_same_switching(native, &direct, &label);
                let view = solution.view();
                assert_eq!(view.is_success(), direct.success, "{label}");
                assert_eq!(
                    view.output_grid(),
                    MethodOutputGrid::CommittedWindows,
                    "{label}"
                );
                assert_eq!(bits(view.times()), bits(&direct.t), "{label}");
                assert_eq!(
                    view.final_state().map(bits),
                    Some(bits(&direct.final_state)),
                    "{label}"
                );
                assert_eq!(view.executed_driver(), direct.schema, "{label}");
                assert_eq!(
                    view.route_id(),
                    format!("{METHOD_ID_SWITCHING}/rhs-first-windows"),
                    "{label}"
                );
                assert_eq!(
                    view.steps(),
                    (
                        direct.stats.accepted_steps as u64,
                        direct.stats.rejected_steps as u64
                    ),
                    "{label}"
                );
                // the work of every batch, discarded trials included, and at least the
                // adapter's own totals
                let work = view.work_summary();
                assert!(work.rhs_calls >= direct.stats.rhs_calls, "{label}");
                assert!(
                    work.jacobian_builds >= direct.stats.jacobian_builds,
                    "{label}"
                );
                assert!(work.linear_solves >= direct.stats.linear_solves, "{label}");
                assert!(work.rhs_calls > 0, "{label}");
            }
        }
    }
}

/// A refused request: the registry's reason, and the direct call's refusal.
struct Refused {
    label: &'static str,
    problem: Problem,
    opts: Options,
    method_id: &'static str,
    params: MethodParams,
    reason: MethodRefusalReason,
}

#[test]
fn every_declared_refusal_precedes_every_callback_and_matches_the_direct_call() {
    let entries = calls();
    let span = (0.0, 1.0);
    let y = y0();
    let dense_output = Options {
        dense_output: true,
        ..options(1.0e-6)
    };
    let vector_atol = Options {
        atol: Atol::Vector(vec![1.0e-9; N]),
        ..options(1.0e-6)
    };
    let jvp_problem = chain(5.0, true, &entries);
    let vector_atol_refusal =
        Rodas5p::capabilities(&jvp_problem, &vector_atol).expect_err("a facade refusal");
    let cases = vec![
        Refused {
            label: "endpoint: no policy",
            problem: chain(5.0, false, &entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: MethodParams::default(),
            reason: MethodRefusalReason::MissingDeclaration,
        },
        Refused {
            label: "endpoint: dense output",
            problem: chain(5.0, false, &entries),
            opts: dense_output.clone(),
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: endpoint_params(EndpointPolicy::default()),
            reason: MethodRefusalReason::Explicit(ExplicitUnsupported::DenseOutput),
        },
        Refused {
            label: "endpoint: mass matrix",
            problem: chain(5.0, false, &entries).mass(
                (0..N * N)
                    .map(|k| if k % (N + 1) == 0 { 2.0 } else { 0.0 })
                    .collect(),
            ),
            opts: options(1.0e-6),
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: endpoint_params(EndpointPolicy::default()),
            reason: MethodRefusalReason::Explicit(ExplicitUnsupported::MassMatrix),
        },
        Refused {
            label: "endpoint: stiff without derivative permission",
            problem: chain(5.0, false, &entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: endpoint_params(EndpointPolicy {
                regime: ProblemRegime::Stiff,
                ..EndpointPolicy::default()
            }),
            reason: MethodRefusalReason::Policy("stiff route requires derivative authorization"),
        },
        Refused {
            label: "endpoint: zero dense cap",
            problem: chain(5.0, false, &entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: endpoint_params(EndpointPolicy {
                max_dense_dimension: 0,
                ..stiff_policy()
            }),
            reason: MethodRefusalReason::Policy("positive dense cap required"),
        },
        Refused {
            label: "endpoint: dense cap exceeded",
            problem: chain(5.0, false, &entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: endpoint_params(EndpointPolicy {
                max_dense_dimension: N - 1,
                ..stiff_policy()
            }),
            reason: MethodRefusalReason::Policy("dense cap exceeded"),
        },
        Refused {
            label: "endpoint: stiff with finite differences only",
            problem: decay_without_provider(&entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: endpoint_params(stiff_policy()),
            reason: MethodRefusalReason::Policy("no admitted derivative provider"),
        },
        Refused {
            label: "endpoint: the facade refuses a JVP provider with a vector tolerance",
            problem: jvp_problem,
            opts: vector_atol,
            method_id: METHOD_ID_RELEASE_ENDPOINT,
            params: endpoint_params(stiff_policy()),
            reason: MethodRefusalReason::Implicit(vector_atol_refusal),
        },
        Refused {
            label: "switching: no configuration",
            problem: chain(5.0, false, &entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_SWITCHING,
            params: MethodParams::default(),
            reason: MethodRefusalReason::MissingDeclaration,
        },
        Refused {
            label: "switching: dense output",
            problem: chain(5.0, false, &entries),
            opts: dense_output,
            method_id: METHOD_ID_SWITCHING,
            params: switching_params(SwitchingConfig::default()),
            reason: MethodRefusalReason::Policy(
                "identity mass, no events and endpoint output required",
            ),
        },
        Refused {
            label: "switching: zero windows",
            problem: chain(5.0, false, &entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_SWITCHING,
            params: switching_params(SwitchingConfig {
                window_count: 0,
                ..SwitchingConfig::default()
            }),
            reason: MethodRefusalReason::Policy(
                "positive bounded window/work controls and hysteresis fractions required",
            ),
        },
        Refused {
            label: "switching: provided derivatives without a provider",
            problem: decay_without_provider(&entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_SWITCHING,
            params: switching_params(SwitchingConfig::route_registry(
                DerivativeFallback::ProvidedOnly,
            )),
            reason: MethodRefusalReason::Policy(
                "ProvidedOnly fallback requires an explicit Jacobian/JVP provider",
            ),
        },
        Refused {
            label: "switching: dense fallback above the cap",
            problem: chain(5.0, false, &entries),
            opts: options(1.0e-6),
            method_id: METHOD_ID_SWITCHING,
            params: switching_params(SwitchingConfig {
                max_dense_dimension: N - 1,
                ..SwitchingConfig::route_registry(DerivativeFallback::ProvidedOnly)
            }),
            reason: MethodRefusalReason::Policy(
                "possible dense fallback exceeds max_dense_dimension",
            ),
        },
        Refused {
            label: "switching: invalid tolerance",
            problem: chain(5.0, false, &entries),
            opts: Options {
                rtol: -1.0,
                ..options(1.0e-6)
            },
            method_id: METHOD_ID_SWITCHING,
            params: switching_params(SwitchingConfig::default()),
            reason: MethodRefusalReason::Policy(
                "the step controller refuses the tolerances or the attempt budget",
            ),
        },
    ];
    for case in cases {
        let label = case.label;
        let refusal = MethodRegistry::route_with(
            &case.problem,
            &case.opts,
            &MethodChoice::Explicit(case.method_id),
            &case.params,
        )
        .expect_err(label);
        let MethodRouteRefusal::Method { method_id, reasons } = refusal else {
            panic!("{label}: {refusal:?}");
        };
        assert_eq!(method_id, case.method_id, "{label}");
        assert!(reasons.contains(&case.reason), "{label}: {reasons:?}");
        // the direct call refuses the same request, with the same message for a policy
        let direct: Option<String> = if case.method_id == METHOD_ID_SWITCHING {
            case.params.switching.as_ref().map(|config| {
                SwitchingSolver::solve(&case.problem, span, &y, &case.opts, config)
                    .expect_err("the direct call refuses")
                    .to_string()
            })
        } else {
            case.params.endpoint.map(|policy| {
                ReleaseEndpoint::solve(&case.problem, span, &y, &case.opts, policy)
                    .expect_err("the direct call refuses")
                    .to_string()
            })
        };
        if let (MethodRefusalReason::Policy(message), Some(error)) = (case.reason, &direct)
            && !message.starts_with("the step controller")
        {
            assert!(error.contains(message), "{label}: {error}");
        }
        assert_eq!(
            entries.load(Ordering::SeqCst),
            0,
            "{label}: a callback was entered"
        );
    }
}

#[test]
fn a_switching_stop_is_typed_and_keeps_its_prefix() {
    let entries = calls();
    let problem = chain(5.0e3, false, &entries);
    let opts = Options {
        max_steps: 40,
        ..options(1.0e-8)
    };
    let config = SwitchingConfig::route_registry(DerivativeFallback::ProvidedOnly);
    let solution = registry(
        &problem,
        (0.0, 50.0),
        &y0(),
        &opts,
        METHOD_ID_SWITCHING,
        &switching_params(config),
    );
    let view = solution.view();
    assert!(!view.is_success());
    let Some(MethodFailure::Switching {
        message, method, ..
    }) = view.failure()
    else {
        panic!("not a switching stop: {:?}", view.failure());
    };
    assert!(!message.is_empty());
    assert!(method.is_some());
    // a stop of the adapter is not retried by another method
    assert_eq!(solution.attempts().len(), 1);
    assert_eq!(view.times().first(), Some(&0.0));
    assert_eq!(view.times().len(), view.states().len());
    assert!(view.final_time().expect("a prefix") < 50.0);
}

#[test]
fn both_entries_are_explicit_only_and_listed_in_the_catalog() {
    assert_eq!(METHOD_CATALOG_VERSION, "rl-exec-2026-12-07");
    let catalog = MethodRegistry::catalog();
    for id in [METHOD_ID_RELEASE_ENDPOINT, METHOD_ID_SWITCHING] {
        let entry = MethodRegistry::entry(id).expect("a catalog entry");
        assert!(!entry.auto_rankable, "{id}");
        assert_eq!(
            entry.descriptor.qualification,
            MethodQualification::ImplementedUnqualified,
            "{id}"
        );
        assert_eq!(entry.descriptor.version, METHOD_CATALOG_VERSION, "{id}");
        assert!(catalog.iter().any(|e| e.descriptor.method_id == id));
    }
    // a ranking with every permission and both declarations never selects them
    let entries = calls();
    let problem = chain(5.0e3, false, &entries);
    let opts = options(1.0e-6);
    let params = MethodParams {
        endpoint: Some(stiff_policy()),
        switching: Some(SwitchingConfig::route_registry(
            DerivativeFallback::ProvidedOnly,
        )),
        ..MethodParams::default()
    };
    let full = CapabilitySet {
        provided_jvp: true,
        finite_difference: true,
        automatic_differentiation: true,
        explicit_jacobian: true,
        dense_matrix: true,
        newton: true,
    };
    let plan = MethodRegistry::route_with(
        &problem,
        &opts,
        &MethodChoice::Auto(MethodAutoPolicy {
            regime: ProblemRegime::Stiff,
            allowed: full,
            admit_unqualified: true,
            fallback: MethodFallback::NextAdmitted { max_attempts: 20 },
            use_measured_evidence: false,
            evidence: &[],
        }),
        &params,
    )
    .expect("a ranking");
    for row in &plan.ranking {
        if [METHOD_ID_RELEASE_ENDPOINT, METHOD_ID_SWITCHING].contains(&row.method_id) {
            assert_eq!(row.rank, None, "{}", row.method_id);
            assert_eq!(
                row.refusals,
                vec![MethodRefusalReason::ExplicitChoiceOnly],
                "{}",
                row.method_id
            );
        }
    }
    assert!(
        plan.fallbacks.iter().all(
            |r| r.method_id != METHOD_ID_RELEASE_ENDPOINT && r.method_id != METHOD_ID_SWITCHING
        )
    );
    assert_eq!(entries.load(Ordering::SeqCst), 0);
    // `VigilODE::solve_method` reaches both
    for id in [METHOD_ID_RELEASE_ENDPOINT, METHOD_ID_SWITCHING] {
        let solution = VigilODE::solve_method(
            &problem,
            (0.0, 1.0),
            &y0(),
            &opts,
            MethodChoice::Explicit(id),
            &params,
        )
        .expect("a solve");
        assert!(solution.is_success(), "{id}");
    }
    // a refusal of the switching adapter at solve time (a reversed span) is typed
    assert!(matches!(
        VigilODE::solve_method(
            &problem,
            (1.0, 0.0),
            &y0(),
            &opts,
            MethodChoice::Explicit(METHOD_ID_SWITCHING),
            &params,
        ),
        Err(PortfolioError::Solve(MethodSolveError::Switching(_)))
    ));
}
