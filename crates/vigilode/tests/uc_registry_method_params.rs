//! Stage declarations of `MethodParams` through the registry front door (research run
//! `research/unified_combination_referee_20261201`, node UC-C4).
//!
//! - default parameters leave the RODAS5P and the lagged adapters the direct calls;
//! - a stage policy, the separable stage solver and a lagged relaxation run through
//!   `VigilODE::solve_method` exactly as through their own entry points, bit for bit;
//! - what the declared facts decide is refused by `MethodRegistry::route_with` with the
//!   facade's own reason, before any callback;
//! - the general surface and the ranking never run a stage declaration.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rodas5p_core::{CoreResult, DenseMatrix};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, Rodas5pLaggedOptions,
    integrate_rodas5p_lagged_relaxed_observed,
};
use vigilode::spatial::{DiffusionGrid, SpatialRows};
use vigilode::{
    Atol, BandedStagePolicy, CallbackError, CapabilitySet, DerivativeFallback, DriverWork,
    GeneralOdePolicy, Jacobian, LaggedRelaxation, METHOD_ID_RODAS5P_LAGGED, MethodAutoPolicy,
    MethodChoice, MethodFallback, MethodParams, MethodQualification, MethodRefusalReason,
    MethodRegistry, MethodResult, MethodRouteRefusal, MethodSolveError, MfStageSolvePolicy,
    Options, PortfolioError, Problem, ProblemRegime, Rodas5p, Solution, SolveError, StagePolicy,
    Unsupported, VigilODE, WorkRecord,
};

type Calls = Arc<AtomicUsize>;

fn calls() -> Calls {
    Arc::new(AtomicUsize::new(0))
}

fn tolerances(rtol: f64, atol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(atol),
        ..Options::default()
    }
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

fn assert_same_run(a: &Solution, b: &Solution, label: &str) {
    assert_eq!(a.status, b.status, "{label}");
    assert_eq!(a.stats.accepted_steps, b.stats.accepted_steps, "{label}");
    assert_eq!(a.stats.rejected_steps, b.stats.rejected_steps, "{label}");
    assert_eq!(a.stats.attempts, b.stats.attempts, "{label}");
    assert_eq!(a.stats.counters, b.stats.counters, "{label}");
    assert_eq!(a.stats.route.driver_id, b.stats.route.driver_id, "{label}");
    assert_eq!(
        bits(a.final_state().expect("final state")),
        bits(b.final_state().expect("final state")),
        "{label}"
    );
}

/// The RODAS5P record of a registry solve.
fn rodas5p_record(solution: vigilode::MethodSolution) -> Solution {
    match solution.into_result() {
        MethodResult::Rodas5p(record) => record,
        other => panic!("not a RODAS5P record: {other:?}"),
    }
}

fn explicit(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    method_id: &str,
    params: &MethodParams,
) -> vigilode::MethodSolution {
    VigilODE::solve_method(
        problem,
        span,
        y0,
        options,
        MethodChoice::Explicit(method_id),
        params,
    )
    .unwrap_or_else(|error| panic!("{method_id}: {error}"))
}

/// The reasons of an explicit refusal.
fn refusal(
    problem: &Problem,
    options: &Options,
    method_id: &str,
    params: &MethodParams,
) -> Vec<MethodRefusalReason> {
    match MethodRegistry::route_with(problem, options, &MethodChoice::Explicit(method_id), params) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => reasons,
        other => panic!("expected a method refusal, got {other:?}"),
    }
}

// ----------------------------------------------------------------------------- problems

fn robertson(counter: &Calls) -> Problem {
    let (rhs, jac) = (counter.clone(), counter.clone());
    Problem::new(3, move |_t, y, dy| {
        rhs.fetch_add(1, Ordering::Relaxed);
        dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        dy[2] = 3.0e7 * y[1] * y[1];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(move |_t, y, out| {
        jac.fetch_add(1, Ordering::Relaxed);
        out.copy_from_slice(&[
            -0.04,
            1.0e4 * y[2],
            1.0e4 * y[1],
            0.04,
            -1.0e4 * y[2] - 6.0e7 * y[1],
            -1.0e4 * y[1],
            0.0,
            6.0e7 * y[1],
            0.0,
        ]);
        Ok(())
    }))
    .autonomous()
}

const HEAT_N: usize = 16;

/// Heat equation with a logistic reaction and a supplied JVP: the matrix-free route.
fn heat(counter: &Calls) -> Problem {
    let d = 1.0e-2 * ((HEAT_N + 1) as f64).powi(2);
    let (rhs, jvp) = (counter.clone(), counter.clone());
    Problem::new(HEAT_N, move |_t, y, dy| {
        rhs.fetch_add(1, Ordering::Relaxed);
        for i in 0..HEAT_N {
            let left = if i == 0 { 0.0 } else { y[i - 1] };
            let right = if i + 1 == HEAT_N { 0.0 } else { y[i + 1] };
            dy[i] = d * (left - 2.0 * y[i] + right) + y[i] * (1.0 - y[i]);
        }
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(move |_t, y, v, out| {
        jvp.fetch_add(1, Ordering::Relaxed);
        for i in 0..HEAT_N {
            let left = if i == 0 { 0.0 } else { v[i - 1] };
            let right = if i + 1 == HEAT_N { 0.0 } else { v[i + 1] };
            out[i] = d * (left - 2.0 * v[i] + right) + (1.0 - 2.0 * y[i]) * v[i];
        }
        Ok(())
    }))
    .autonomous()
}

fn heat_y0() -> Vec<f64> {
    (0..HEAT_N)
        .map(|i| (std::f64::consts::PI * (i + 1) as f64 / (HEAT_N + 1) as f64).sin())
        .collect()
}

/// The one-dimensional Brusselator of `banded_stage_policy.rs`: band (2, 2), with a band
/// Jacobian or a finite-difference band.
fn brusselator(cells: usize, counter: &Calls, jacobian: bool) -> Problem {
    let c = (cells as f64 + 1.0).powi(2) / 50.0;
    let (rhs_calls, jac_calls) = (counter.clone(), counter.clone());
    let problem = Problem::new(2 * cells, move |_t, y, out| {
        rhs_calls.fetch_add(1, Ordering::Relaxed);
        for i in 0..cells {
            let (u, v) = (y[2 * i], y[2 * i + 1]);
            let (ul, vl) = if i == 0 {
                (1.0, 3.0)
            } else {
                (y[2 * i - 2], y[2 * i - 1])
            };
            let (ur, vr) = if i + 1 == cells {
                (1.0, 3.0)
            } else {
                (y[2 * i + 2], y[2 * i + 3])
            };
            out[2 * i] = 1.0 + u * u * v - 4.0 * u + c * (ul - 2.0 * u + ur);
            out[2 * i + 1] = 3.0 * u - u * u * v + c * (vl - 2.0 * v + vr);
        }
        Ok::<(), CallbackError>(())
    })
    .autonomous();
    if !jacobian {
        return problem.banded(2, 2);
    }
    problem.jacobian(Jacobian::banded(2, 2, move |_t, y, band| {
        jac_calls.fetch_add(1, Ordering::Relaxed);
        for i in 0..cells {
            let (u, v) = (y[2 * i], y[2 * i + 1]);
            let (da, db) = (2 * i * 5 + 2, (2 * i + 1) * 5 + 2);
            band[da] = 2.0 * u * v - 4.0 - 2.0 * c;
            band[da + 1] = u * u;
            band[db - 1] = 3.0 - 2.0 * u * v;
            band[db] = -u * u - 2.0 * c;
            if i > 0 {
                band[da - 2] = c;
                band[db - 2] = c;
            }
            if i + 1 < cells {
                band[da + 2] = c;
                band[db + 2] = c;
            }
        }
        Ok(())
    }))
}

fn brusselator_y0(cells: usize) -> Vec<f64> {
    (0..cells)
        .flat_map(|i| {
            let x = (i as f64 + 1.0) / (cells as f64 + 1.0);
            [1.0 + (2.0 * std::f64::consts::PI * x).sin(), 3.0]
        })
        .collect()
}

/// Diffusion on `grid` plus the linear rate `c`, with its JVP.
fn diffusion(grid: &DiffusionGrid, c: f64, counter: &Calls) -> Problem {
    let (rhs_grid, jvp_grid) = (grid.clone(), grid.clone());
    let (rhs_calls, jvp_calls) = (counter.clone(), counter.clone());
    Problem::new(grid.dimension(), move |_t, u, du| {
        rhs_calls.fetch_add(1, Ordering::Relaxed);
        rhs_grid.apply(u, du, SpatialRows::Serial)?;
        for (d, &v) in du.iter_mut().zip(u) {
            *d += c * v;
        }
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_t, _u, v, out| {
        jvp_calls.fetch_add(1, Ordering::Relaxed);
        jvp_grid.apply(v, out, SpatialRows::Serial)?;
        for (o, &vi) in out.iter_mut().zip(v) {
            *o += c * vi;
        }
        Ok(())
    }))
    .autonomous()
}

fn hires_rhs(_t: f64, y: &[f64], out: &mut [f64]) {
    out[0] = -1.71 * y[0] + 0.43 * y[1] + 8.32 * y[2] + 0.0007;
    out[1] = 1.71 * y[0] - 8.75 * y[1];
    out[2] = -10.03 * y[2] + 0.43 * y[3] + 0.035 * y[4];
    out[3] = 8.32 * y[1] + 1.71 * y[2] - 1.12 * y[3];
    out[4] = -1.745 * y[4] + 0.43 * y[5] + 0.43 * y[6];
    out[5] = -280.0 * y[5] * y[7] + 0.69 * y[3] + 1.71 * y[4] - 0.43 * y[5] + 0.69 * y[6];
    out[6] = 280.0 * y[5] * y[7] - 1.81 * y[6];
    out[7] = -280.0 * y[5] * y[7] + 1.81 * y[6];
}

/// Row-major 8-by-8 Jacobian of HIRES.
fn hires_jacobian(_t: f64, y: &[f64], j: &mut [f64]) {
    j.fill(0.0);
    let mut set = |row: usize, col: usize, value: f64| j[row * 8 + col] = value;
    set(0, 0, -1.71);
    set(0, 1, 0.43);
    set(0, 2, 8.32);
    set(1, 0, 1.71);
    set(1, 1, -8.75);
    set(2, 2, -10.03);
    set(2, 3, 0.43);
    set(2, 4, 0.035);
    set(3, 1, 8.32);
    set(3, 2, 1.71);
    set(3, 3, -1.12);
    set(4, 4, -1.745);
    set(4, 5, 0.43);
    set(4, 6, 0.43);
    set(5, 3, 0.69);
    set(5, 4, 1.71);
    set(5, 5, -280.0 * y[7] - 0.43);
    set(5, 6, 0.69);
    set(5, 7, -280.0 * y[5]);
    set(6, 5, 280.0 * y[7]);
    set(6, 6, -1.81);
    set(6, 7, 280.0 * y[5]);
    set(7, 5, -280.0 * y[7]);
    set(7, 6, 1.81);
    set(7, 7, -280.0 * y[5]);
}

const HIRES_Y0: [f64; 8] = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0057];
const HIRES_SPAN: (f64, f64) = (0.0, 321.8122);

fn hires_facade(counter: &Calls) -> Problem {
    let (rhs, jac) = (counter.clone(), counter.clone());
    Problem::new(8, move |t, y, dy| {
        rhs.fetch_add(1, Ordering::Relaxed);
        hires_rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(move |t, y, out| {
        jac.fetch_add(1, Ordering::Relaxed);
        hires_jacobian(t, y, out);
        Ok(())
    }))
    .autonomous()
}

/// The driver-level problem a direct caller of the integrator crate builds for HIRES.
fn hires_direct() -> OdeProblem {
    type Rhs = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
    type Jac = Arc<dyn Fn(f64, &[f64]) -> CoreResult<DenseMatrix> + Send + Sync>;
    let rhs: Rhs = Arc::new(|t, y, out| {
        hires_rhs(t, y, out);
        Ok(())
    });
    let jacobian: Jac = Arc::new(|t, y| {
        let mut matrix = DenseMatrix::zeros(8, 8);
        hires_jacobian(t, y, matrix.as_mut_slice());
        Ok(matrix)
    });
    OdeProblem::new(
        "direct",
        8,
        rhs,
        None,
        Some(jacobian),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("a valid driver problem")
}

// -------------------------------------------------------------------------------- tests

#[test]
fn default_params_are_the_shipped_adapters() {
    let params = MethodParams::default();
    assert_eq!(params.stages, StagePolicy::Shipped);
    assert!(params.separable.is_none());
    assert_eq!(params.lagged_relaxation, LaggedRelaxation::Unit);

    let problem = robertson(&calls());
    let (span, y0, options) = ((0.0, 40.0), [1.0, 0.0, 0.0], tolerances(1e-6, 1e-10));
    let plan = MethodRegistry::route_with(
        &problem,
        &options,
        &MethodChoice::Explicit("rodas5p"),
        &params,
    )
    .expect("the default plan");
    assert_eq!(plan.route.qualification, MethodQualification::Production);
    let direct = Rodas5p::solve(&problem, span, &y0, &options).expect("direct call");
    let unified = rodas5p_record(explicit(&problem, span, &y0, &options, "rodas5p", &params));
    assert_same_run(&unified, &direct, "robertson default");
}

#[test]
fn matrix_free_policies_through_the_registry_are_the_direct_calls() {
    let (span, y0, options) = ((0.0, 1.0), heat_y0(), tolerances(1e-6, 1e-9));
    let shipped = Rodas5p::solve(&heat(&calls()), span, &y0, &options).expect("shipped");
    for policy in [
        MfStageSolvePolicy::Shipped,
        MfStageSolvePolicy::ColumnTested,
        MfStageSolvePolicy::ColumnTestedDoubling,
    ] {
        let label = format!("{policy:?}");
        let problem = heat(&calls());
        let params = MethodParams {
            stages: StagePolicy::MatrixFree(policy),
            ..MethodParams::default()
        };
        let plan = MethodRegistry::route_with(
            &problem,
            &options,
            &MethodChoice::Explicit("rodas5p"),
            &params,
        )
        .expect(&label);
        assert_eq!(plan.route.id(), "rodas5p/matrix-free", "{label}");
        assert_eq!(plan.params().stages, StagePolicy::MatrixFree(policy));
        let expected = if policy == MfStageSolvePolicy::Shipped {
            MethodQualification::Production
        } else {
            MethodQualification::ImplementedUnqualified
        };
        assert_eq!(plan.route.qualification, expected, "{label}");

        let direct =
            VigilODE::solve_matrix_free(&problem, span, &y0, &options, policy).expect(&label);
        let solution = explicit(&problem, span, &y0, &options, "rodas5p", &params);
        let view = solution.view();
        assert!(view.is_success(), "{label}");
        assert_eq!(view.route_id(), "rodas5p/matrix-free", "{label}");
        assert_eq!(view.route().qualification, expected, "{label}");
        assert_eq!(view.executed_driver(), direct.stats.route.driver_id);
        let unified = rodas5p_record(solution);
        assert_same_run(&unified, &direct, &label);
        // the executed policy is in the record: a candidate policy is another driver
        assert_eq!(
            unified.stats.route.driver_id == shipped.stats.route.driver_id,
            policy == MfStageSolvePolicy::Shipped,
            "{label}"
        );
    }
}

#[test]
fn banded_policies_through_the_registry_are_the_direct_calls() {
    let cells = 40;
    let (span, y0, options) = ((0.0, 2.0), brusselator_y0(cells), tolerances(1e-6, 1e-6));
    for jacobian in [true, false] {
        for policy in [
            BandedStagePolicy::Tight,
            BandedStagePolicy::TwoWay { workers: 1 },
        ] {
            let label = format!("band jacobian {jacobian}, {policy:?}");
            let problem = brusselator(cells, &calls(), jacobian);
            let params = MethodParams {
                stages: StagePolicy::Banded(policy),
                ..MethodParams::default()
            };
            let direct =
                VigilODE::solve_banded(&problem, span, &y0, &options, policy).expect(&label);
            let solution = explicit(&problem, span, &y0, &options, "rodas5p", &params);
            let view = solution.view();
            assert_eq!(view.route_id(), "rodas5p/banded-fast", "{label}");
            assert_eq!(
                view.planned_route().qualification,
                MethodQualification::ImplementedUnqualified,
                "{label}"
            );
            let unified = rodas5p_record(solution);
            assert_same_run(&unified, &direct, &label);
            match &unified.stats.driver_work {
                DriverWork::BandedClient { client, .. } => {
                    assert_eq!(Some(*client), policy.client_id(), "{label}")
                }
                other => panic!("{label}: not a banded client record: {other:?}"),
            }
        }
    }
}

#[test]
fn separable_stages_through_the_registry_are_the_direct_call() {
    let grid = DiffusionGrid::periodic_box([12, 10], [1.0, 1.0], [0.02, 0.05]).expect("a grid");
    let c = -0.5;
    let y0: Vec<f64> = (0..grid.dimension())
        .map(|i| {
            let (r, x) = ((i / 12) as f64, (i % 12) as f64);
            1.0 + 0.4 * (0.9 * x + r).sin() + 0.25 * (0.7 * r).cos() * (1.7 * x).cos()
        })
        .collect();
    let (span, options) = ((0.0, 1.0), tolerances(1e-8, 1e-10));
    let stages = grid.separable_stages(c).expect("separable stages");
    let problem = diffusion(&grid, c, &calls());
    let params = MethodParams {
        separable: Some(stages.clone()),
        ..MethodParams::default()
    };
    let direct = VigilODE::solve_separable(&problem, span, &y0, &options, &stages).expect("direct");
    let solution = explicit(&problem, span, &y0, &options, "rodas5p", &params);
    assert_eq!(
        solution.view().planned_route().qualification,
        MethodQualification::ImplementedUnqualified
    );
    assert_eq!(solution.view().route_id(), "rodas5p/matrix-free");
    let unified = rodas5p_record(solution);
    assert_same_run(&unified, &direct, "separable box");
    assert!(matches!(
        unified.stats.driver_work,
        DriverWork::SeparableClient { .. }
    ));
}

#[test]
fn stage_declarations_are_refused_by_route_before_any_callback() {
    use MethodRefusalReason::Implicit;
    let counter = calls();
    let options = tolerances(1e-6, 1e-9);
    let dense = robertson(&counter);
    let jvp = heat(&counter);
    let band = brusselator(8, &counter, true);
    let grid = DiffusionGrid::periodic_box([12, 10], [1.0, 1.0], [0.02, 0.05]).expect("a grid");
    let stages = grid.separable_stages(0.0).expect("separable stages");
    let with = |stages: StagePolicy| MethodParams {
        stages,
        ..MethodParams::default()
    };
    let column_tested = StagePolicy::MatrixFree(MfStageSolvePolicy::ColumnTested);

    // A GMRES stage policy outside the matrix-free route, and a banded stage client outside
    // the banded fast route or with three workers: the route refuses with the reason of the
    // direct entry, which is the facade's capability refusal when the request has one.
    let dense_output = Options {
        dense_output: true,
        ..options.clone()
    };
    let vector_atol = Options {
        atol: Atol::Vector(vec![1e-9; HEAT_N]),
        ..options.clone()
    };
    let tight = StagePolicy::Banded(BandedStagePolicy::Tight);
    let two_way = |workers| StagePolicy::Banded(BandedStagePolicy::TwoWay { workers });
    let mut stage_reasons = Vec::new();
    for (label, problem, options, policy) in [
        ("gmres, dense jacobian", &dense, &options, column_tested),
        ("gmres, band jacobian", &band, &options, column_tested),
        ("gmres, dense output", &jvp, &dense_output, column_tested),
        ("gmres, vector atol", &jvp, &vector_atol, column_tested),
        ("band client, dense jacobian", &dense, &options, tight),
        ("band client, jvp", &jvp, &options, two_way(2)),
        ("band client, three workers", &band, &options, two_way(3)),
    ] {
        let y0 = vec![1.0; problem.dimension()];
        let direct = match VigilODE::solve_stages(problem, (0.0, 1.0), &y0, options, policy) {
            Err(SolveError::Unsupported(reason)) => reason,
            other => panic!("{label}: the direct entry did not refuse: {other:?}"),
        };
        let reasons = refusal(problem, options, "rodas5p", &with(policy));
        assert_eq!(reasons, vec![Implicit(direct)], "{label}");
        stage_reasons.push(direct);
    }
    assert!(stage_reasons.contains(&Unsupported::MatrixFreePolicyRequiresJvpRoute));
    assert!(stage_reasons.contains(&Unsupported::BandedPolicyRequiresBandedRoute));
    // the separable stage solver for another dimension, or together with a stage policy
    let separable = |stages_policy: StagePolicy| MethodParams {
        stages: stages_policy,
        separable: Some(stages.clone()),
        ..MethodParams::default()
    };
    assert_eq!(
        refusal(&jvp, &options, "rodas5p", &separable(StagePolicy::Shipped)),
        vec![Implicit(Unsupported::SeparableStagesRequireMatrixFreeRoute)]
    );
    let on_grid = diffusion(&grid, 0.0, &counter);
    assert_eq!(
        refusal(&on_grid, &options, "rodas5p", &separable(column_tested)),
        vec![Implicit(Unsupported::SeparableStagesRequireMatrixFreeRoute)]
    );
    assert!(
        MethodRegistry::route_with(
            &on_grid,
            &options,
            &MethodChoice::Explicit("rodas5p"),
            &separable(StagePolicy::Shipped)
        )
        .is_ok()
    );
    assert_eq!(
        counter.load(Ordering::Relaxed),
        0,
        "a refusal entered a callback"
    );
}

#[test]
fn the_general_surface_and_the_ranking_never_run_a_stage_declaration() {
    let counter = calls();
    let problem = heat(&counter);
    let options = tolerances(1e-6, 1e-9);
    let params = MethodParams {
        stages: StagePolicy::MatrixFree(MfStageSolvePolicy::ColumnTested),
        ..MethodParams::default()
    };
    let policy = GeneralOdePolicy {
        regime: ProblemRegime::Stiff,
        derivatives: DerivativeFallback::ProvidedOnly,
        allow_matrix_free: true,
        ..GeneralOdePolicy::default()
    };
    // without a declaration the general surface selects the matrix-free RODAS5P route
    let plain = MethodRegistry::route(&problem, &options, &MethodChoice::General(policy))
        .expect("the general plan");
    assert_eq!(plain.route.id(), "rodas5p/matrix-free");
    match MethodRegistry::route_with(&problem, &options, &MethodChoice::General(policy), &params) {
        Err(MethodRouteRefusal::Method { method_id, reasons }) => {
            assert_eq!(method_id, "rodas5p");
            assert_eq!(reasons, vec![MethodRefusalReason::ExplicitChoiceOnly]);
        }
        other => panic!("the general surface took a stage declaration: {other:?}"),
    }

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
        fallback: MethodFallback::NextAdmitted { max_attempts: 3 },
        use_measured_evidence: false,
        evidence: &[],
    };
    let ranking =
        match MethodRegistry::route_with(&problem, &options, &MethodChoice::Auto(auto), &params) {
            Ok(plan) => {
                assert_ne!(plan.route.method_id, "rodas5p");
                assert!(plan.fallbacks.iter().all(|r| r.method_id != "rodas5p"));
                plan.ranking
            }
            Err(MethodRouteRefusal::NoAdmittedMethod { ranking }) => ranking,
            Err(other) => panic!("{other}"),
        };
    let row = ranking
        .iter()
        .find(|c| c.method_id == "rodas5p")
        .expect("the RODAS5P row");
    assert!(row.route.is_none() && row.rank.is_none());
    assert!(
        row.refusals
            .contains(&MethodRefusalReason::ExplicitChoiceOnly)
    );
    // the same ranking without the declaration admits RODAS5P first
    let plain =
        MethodRegistry::route(&problem, &options, &MethodChoice::Auto(auto)).expect("the ranking");
    assert_eq!(plain.route.method_id, "rodas5p");
    assert_eq!(
        counter.load(Ordering::Relaxed),
        0,
        "routing entered a callback"
    );
}

#[test]
fn lagged_relaxations_through_the_registry_are_the_direct_calls() {
    let options = tolerances(1e-6, 1e-10);
    let Atol::Scalar(atol) = options.atol else {
        panic!("scalar atol");
    };
    let adaptive = AdaptiveStepConfig {
        atol,
        rtol: options.rtol,
        initial_step: options.h0,
        max_attempts: options.max_steps,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![HIRES_SPAN.0, HIRES_SPAN.1]).expect("a schedule");
    let ode = hires_direct();
    let mut factorizations = Vec::new();
    for relaxation in [
        LaggedRelaxation::Unit,
        LaggedRelaxation::Cayley,
        LaggedRelaxation::CayleyTransport { terms: 2 },
    ] {
        let label = format!("{relaxation:?}");
        let problem = hires_facade(&calls());
        let params = MethodParams {
            lagged_relaxation: relaxation,
            ..MethodParams::default()
        };
        let solution = explicit(
            &problem,
            HIRES_SPAN,
            &HIRES_Y0,
            &options,
            METHOD_ID_RODAS5P_LAGGED,
            &params,
        );
        let view = solution.view();
        assert!(view.is_success(), "{label}");
        assert_eq!(
            view.executed_driver().contains("relaxed"),
            relaxation != LaggedRelaxation::Unit,
            "{label}: {}",
            view.executed_driver()
        );
        let MethodResult::Observed(run) = view.native() else {
            panic!("{label}: not an integrator-crate record");
        };
        let direct = integrate_rodas5p_lagged_relaxed_observed(
            &ode,
            HIRES_SPAN,
            &HIRES_Y0,
            &adaptive,
            &schedule,
            Rodas5pLaggedOptions::default(),
            relaxation,
        )
        .expect(&label);
        let observed = &direct.fast.observed;
        assert!(observed.success, "{label}");
        assert_eq!(bits(&run.t), bits(&observed.t), "{label}: times");
        for (a, b) in run.y.iter().zip(&observed.y) {
            assert_eq!(bits(a), bits(b), "{label}: states");
        }
        assert_eq!(
            run.counters,
            WorkRecord::from(&observed.counters),
            "{label}"
        );
        assert_eq!(run.attempts, direct.fast.attempts, "{label}");
        factorizations.push(view.work_summary().factorizations);
    }
    // the relaxations exist to save factorizations; through the front door they do
    assert!(factorizations[1] < factorizations[0], "{factorizations:?}");
    assert!(factorizations[2] < factorizations[1], "{factorizations:?}");
}

#[test]
fn an_out_of_range_transport_is_refused_before_any_callback() {
    let counter = calls();
    let problem = hires_facade(&counter);
    let params = MethodParams {
        lagged_relaxation: LaggedRelaxation::CayleyTransport { terms: 9 },
        ..MethodParams::default()
    };
    let outcome = VigilODE::solve_method(
        &problem,
        HIRES_SPAN,
        &HIRES_Y0,
        &tolerances(1e-6, 1e-10),
        MethodChoice::Explicit(METHOD_ID_RODAS5P_LAGGED),
        &params,
    );
    assert!(matches!(
        outcome,
        Err(PortfolioError::Solve(MethodSolveError::InvalidInput(_)))
    ));
    assert_eq!(counter.load(Ordering::Relaxed), 0);
}
