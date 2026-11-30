//! Separable operators as right preconditioners of the matrix-free stage
//! solves, through the facade and the registry (plan VIGILODE-UC-20261201,
//! node UC-P2): the operators are the exact inverses they declare, a facade
//! run is the direct run bit for bit and a registry run the facade run, the
//! steps are those of the policy without a preconditioner, the iterations of
//! the Dirichlet operator do not grow with the grid, and a request outside
//! the route is refused with a typed reason before any callback.

#[path = "../../rodas5p-integrators/tests/uc_grid_problems/mod.rs"]
mod uc_grid_problems;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rodas5p_core::CoreError;
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, OutputSchedule, Rodas5pMfPreconditionedResult,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_preconditioned,
};
use uc_grid_problems::{GridOperator, ode_problem};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::{
    DIRICHLET_PRECONDITIONER_ID, DiffusionGrid, SEPARABLE_PRECONDITIONER_ID,
    SeparablePreconditioner, SeparableStages,
};
use vigilode::{
    Atol, CallbackError, DriverWork, FacadeRoute, GeneralOdePolicy, Jacobian, MethodChoice,
    MethodParams, MethodQualification, MethodRefusalReason, MethodRegistry, MethodResult,
    MethodRouteRefusal, MfStageSolvePolicy, Options, Problem, ProblemRegime, Solution, SolveError,
    SparseLuPath, StagePolicy, Tier, Unsupported, VigilODE, WorkRecord,
};

const P2: MfStageSolvePolicy = MfStageSolvePolicy::ColumnTestedDoubling;
const SPAN: (f64, f64) = (0.0, 0.2);

/// SplitMix64, uniform in `[-1, 1)`.
fn vector(n: usize, seed: u64) -> Vec<f64> {
    let mut state = seed;
    (0..n)
        .map(|_| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) as f64 / (1_u64 << 63) as f64 - 1.0
        })
        .collect()
}

/// `(z I - J_0) x` of the Dirichlet box by its definition.
fn dirichlet_matrix(cells: [usize; 3], rates: [f64; 3], rate: f64, z: f64, x: &[f64]) -> Vec<f64> {
    let [nx, ny, nz] = cells;
    let at = |i: isize, j: isize, k: isize| {
        let inside = i >= 0
            && j >= 0
            && k >= 0
            && (i as usize) < nx
            && (j as usize) < ny
            && (k as usize) < nz;
        if inside {
            x[i as usize + nx * (j as usize + ny * k as usize)]
        } else {
            0.0
        }
    };
    let mut out = Vec::with_capacity(x.len());
    for k in 0..nz as isize {
        for j in 0..ny as isize {
            for i in 0..nx as isize {
                let here = at(i, j, k);
                let mut value = (z - rate) * here;
                value += rates[0] * (2.0 * here - at(i - 1, j, k) - at(i + 1, j, k));
                value += rates[1] * (2.0 * here - at(i, j - 1, k) - at(i, j + 1, k));
                if nz > 1 {
                    value += rates[2] * (2.0 * here - at(i, j, k - 1) - at(i, j, k + 1));
                }
                out.push(value);
            }
        }
    }
    out
}

fn options(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(1.0e-3 * rtol),
        h0: 1.0e-6,
        ..Options::default()
    }
}

fn grid_problem(grid: &Arc<GridOperator>) -> Problem {
    let (a, b) = (Arc::clone(grid), Arc::clone(grid));
    Problem::new(grid.n, move |_t, u, du| {
        a.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(move |_t, u, v, out| {
        b.jvp(u, v, out);
        Ok(())
    }))
    .autonomous()
}

fn kappa_and_rate(grid: &GridOperator) -> (f64, f64) {
    let y0 = grid.initial_state();
    let mean = y0.iter().sum::<f64>() / grid.n as f64;
    (
        grid.diffusion * grid.mean_coefficient,
        grid.rho * (1.0 - 2.0 * mean),
    )
}

fn dirichlet(grid: &GridOperator) -> SeparablePreconditioner {
    let h = 1.0 / (grid.points as f64 + 1.0);
    let (kappa, rate) = kappa_and_rate(grid);
    if grid.dim == 2 {
        SeparablePreconditioner::dirichlet_box([grid.points; 2], [h; 2], [kappa; 2], rate)
    } else {
        SeparablePreconditioner::dirichlet_box([grid.points; 3], [h; 3], [kappa; 3], rate)
    }
    .expect("a declaration")
}

fn periodic(grid: &GridOperator) -> SeparableStages {
    let length = grid.points as f64 / (grid.points as f64 + 1.0);
    let (kappa, rate) = kappa_and_rate(grid);
    if grid.dim == 2 {
        DiffusionGrid::periodic_box([grid.points; 2], [length; 2], [kappa; 2])
    } else {
        DiffusionGrid::periodic_box([grid.points; 3], [length; 3], [kappa; 3])
    }
    .and_then(|g| g.separable_stages(rate))
    .expect("a declaration")
}

fn direct_run(
    grid: &Arc<GridOperator>,
    rtol: f64,
    preconditioner: &SeparablePreconditioner,
) -> Rodas5pMfPreconditionedResult {
    integrate_rodas5p_mf_fast_observed_preconditioned(
        &ode_problem(grid).expect("a problem"),
        SPAN,
        &grid.initial_state(),
        &AdaptiveStepConfig {
            atol: 1.0e-3 * rtol,
            rtol,
            initial_step: 1.0e-6,
            max_attempts: Options::default().max_steps,
            ..AdaptiveStepConfig::default()
        },
        &OutputSchedule::new(vec![SPAN.0, SPAN.1]).expect("a schedule"),
        MfPreconditionedOptions {
            linear: RoutingOptions::default().matrix_free,
            policy: P2,
            preconditioner: preconditioner.operator(),
        },
    )
    .expect("a run")
}

fn params(policy: MfStageSolvePolicy, p: &SeparablePreconditioner) -> MethodParams {
    MethodParams {
        stages: StagePolicy::MatrixFree(policy),
        preconditioner: Some(p.clone()),
        ..MethodParams::default()
    }
}

fn facade(grid: &Arc<GridOperator>, rtol: f64, p: &SeparablePreconditioner) -> Solution {
    VigilODE::solve_matrix_free_preconditioned(
        &grid_problem(grid),
        SPAN,
        &grid.initial_state(),
        &options(rtol),
        P2,
        p,
    )
    .expect("a facade run")
}

#[test]
fn the_dirichlet_operator_is_the_exact_inverse_it_declares() {
    for (cells, spacings, diffusivity, z) in [
        ([7, 5, 1], [0.1, 0.2, 1.0], [0.3, 0.7, 0.0], 12.0),
        ([8, 9, 1], [0.05, 0.1, 1.0], [1.0, 0.0, 0.0], 3.0),
        ([2, 2, 1], [0.3, 0.3, 1.0], [0.4, 0.4, 0.0], 500.0),
        ([5, 6, 4], [0.1, 0.15, 0.2], [0.3, 0.5, 0.9], 40.0),
        ([4, 3, 7], [0.1, 0.15, 0.2], [0.0, 0.5, 0.2], 7.0),
        ([9, 8, 2], [0.02, 0.15, 0.2], [0.3, 0.5, 1.9], 1000.0),
    ] {
        let rate = -0.7;
        let n: usize = cells.iter().product();
        let mut rates = [0.0; 3];
        for axis in 0..3 {
            rates[axis] = diffusivity[axis] / spacings[axis] / spacings[axis];
        }
        let p = if cells[2] == 1 {
            SeparablePreconditioner::dirichlet_box(
                [cells[0], cells[1]],
                [spacings[0], spacings[1]],
                [diffusivity[0], diffusivity[1]],
                rate,
            )
        } else {
            SeparablePreconditioner::dirichlet_box(cells, spacings, diffusivity, rate)
        }
        .expect("a declaration");
        assert_eq!((p.dimension(), p.id()), (n, DIRICHLET_PRECONDITIONER_ID));
        let mut operator = p.operator();
        for (shift, seed) in [(z, 1), (10.0 * z, 2), (z, 3)] {
            operator.prepare(shift).expect("a preparation");
            let x = vector(n, seed);
            let mut b = dirichlet_matrix(cells, rates, rate, shift, &x);
            let before = b.clone();
            operator.apply(&mut b).expect("an application");
            for (found, expected) in b.iter().zip(&x) {
                assert!(
                    (found - expected).abs() < 1e-11,
                    "{cells:?} {found} {expected}"
                );
            }
            // the same bits again, and from a fork with its own preparation
            let mut again = before.clone();
            operator.apply(&mut again).expect("an application");
            assert_eq!(again, b);
            let mut fork = operator.fork();
            fork.prepare(7.0 * shift).expect("a preparation");
            let mut again = before.clone();
            operator.apply(&mut again).expect("an application");
            assert_eq!(again, b);
            fork.prepare(shift).expect("a preparation");
            let mut again = before;
            fork.apply(&mut again).expect("an application");
            assert_eq!(again, b);
        }
    }
}

#[test]
fn the_declared_grid_operator_is_the_stage_solver_bit_for_bit() {
    let grid = GridOperator::new(2, 12, 0.3, 4.0);
    let sphere = DiffusionGrid::sphere(6, 10, 1.0, 0.1)
        .and_then(|g| g.separable_stages(-0.2))
        .expect("a sphere");
    for stages in [periodic(&grid), sphere] {
        let p = stages.as_preconditioner();
        assert_eq!(p.dimension(), stages.dimension());
        assert_eq!(p.id(), SEPARABLE_PRECONDITIONER_ID);
        let mut operator = p.operator();
        for z in [3.0, 250.0] {
            operator.prepare(z).expect("a preparation");
            let b = vector(stages.dimension(), 5);
            let (mut found, mut expected) = (b.clone(), b);
            operator.apply(&mut found).expect("an application");
            stages.solve_stage(z, &mut expected).expect("a solve");
            assert_eq!(found, expected);
        }
    }
}

#[test]
fn invalid_declarations_shifts_and_applications_are_refused() {
    let invalid = |r: Result<SeparablePreconditioner, SolveError>| {
        assert!(matches!(r, Err(SolveError::InvalidInput(_))), "{r:?}");
    };
    invalid(SeparablePreconditioner::dirichlet_box(
        [4],
        [0.1],
        [1.0],
        0.0,
    ));
    invalid(SeparablePreconditioner::dirichlet_box(
        [4; 4], [0.1; 4], [1.0; 4], 0.0,
    ));
    invalid(SeparablePreconditioner::dirichlet_box(
        [1, 4],
        [0.1; 2],
        [1.0; 2],
        0.0,
    ));
    invalid(SeparablePreconditioner::dirichlet_box(
        [4; 2],
        [0.0, 0.1],
        [1.0; 2],
        0.0,
    ));
    invalid(SeparablePreconditioner::dirichlet_box(
        [4; 2],
        [0.1; 2],
        [-1.0, 1.0],
        0.0,
    ));
    invalid(SeparablePreconditioner::dirichlet_box(
        [4; 2],
        [0.1; 2],
        [1.0; 2],
        f64::NAN,
    ));
    invalid(SeparablePreconditioner::dirichlet_box(
        [4; 2],
        [1e-200; 2],
        [1.0; 2],
        0.0,
    ));

    // the smallest eigenvalue of -L_0 is 2 r 4 sin^2(pi / 10) with r = 25
    let smallest = 2.0 * 25.0 * 4.0 * (std::f64::consts::PI / 10.0).sin().powi(2);
    let rate = 300.0;
    let p = SeparablePreconditioner::dirichlet_box([4; 2], [0.2; 2], [1.0; 2], rate)
        .expect("a declaration");
    let mut operator = p.operator();
    assert!(
        operator.apply(&mut [0.0; 16]).is_err(),
        "no preparation yet"
    );
    for shift in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            operator.prepare(shift),
            Err(CoreError::LinearSolve(_))
        ));
    }
    let edge = rate - smallest;
    assert!(edge > 0.0);
    operator.prepare(edge * 1.001).expect("above the edge");
    assert!(matches!(
        operator.prepare(edge * 0.999),
        Err(CoreError::LinearSolve(_))
    ));
    // a refused preparation leaves nothing to apply
    assert!(operator.apply(&mut [0.0; 16]).is_err());
    operator.prepare(edge * 1.001).expect("above the edge");
    assert!(matches!(
        operator.apply(&mut [0.0; 15]),
        Err(CoreError::Dimension(_))
    ));
}

#[test]
fn a_facade_run_is_the_direct_run_and_a_registry_run_the_facade_run() {
    for (dim, points) in [(2, 12), (3, 6)] {
        let grid = GridOperator::new(dim, points, 0.3, 4.0);
        for (label, p) in [
            ("dirichlet", dirichlet(&grid)),
            ("periodic", periodic(&grid).as_preconditioner()),
        ] {
            let label = format!("{label} {dim}D");
            let direct = direct_run(&grid, 1e-5, &p);
            let solution = facade(&grid, 1e-5, &p);
            assert!(solution.is_success(), "{label}");
            assert_eq!(solution.y, direct.result.observed.y, "{label}");
            assert_eq!(
                solution.stats.driver_counters,
                WorkRecord::from(&direct.result.observed.counters),
                "{label}"
            );
            assert_eq!(solution.stats.attempts, direct.result.attempts);
            assert_eq!(solution.stats.tier_executed, Tier::Performance);
            assert_eq!(solution.stats.route.driver_id, direct.result.driver);
            match solution.stats.driver_work {
                DriverWork::PreconditionedMatrixFree {
                    preconditioner,
                    policy,
                    preparations,
                    applications,
                    stage_solves,
                    columns,
                    ..
                } => {
                    assert_eq!((preconditioner, policy), (p.id(), P2), "{label}");
                    assert_eq!(preparations, direct.work.preparations, "{label}");
                    assert_eq!(applications, direct.work.applications, "{label}");
                    assert_eq!(
                        stage_solves, direct.stage_solves.completed_solves,
                        "{label}"
                    );
                    assert_eq!(columns, direct.stage_solves.columns, "{label}");
                    assert_eq!(applications, solution.stats.counters.preconditioner_apps);
                }
                ref other => panic!("{label}: {other:?}"),
            }

            let (problem, opts) = (grid_problem(&grid), options(1e-5));
            let params = params(P2, &p);
            let choice = MethodChoice::Explicit("rodas5p");
            let plan = MethodRegistry::route_with(&problem, &opts, &choice, &params)
                .unwrap_or_else(|e| panic!("{label}: {e}"));
            assert_eq!(
                plan.route.qualification,
                MethodQualification::ImplementedUnqualified
            );
            assert_eq!(plan.route.facade_route, Some(FacadeRoute::MatrixFree));
            assert!(!plan.route.needs.dense_matrix && plan.route.needs.provided_jvp);
            let y0 = grid.initial_state();
            let run = VigilODE::solve_method(&problem, SPAN, &y0, &opts, choice, &params)
                .unwrap_or_else(|e| panic!("{label}: {e}"));
            assert_eq!(run.view().route(), plan.route, "{label}");
            let MethodResult::Rodas5p(registry) = run.into_result() else {
                panic!("{label}: a RODAS5P record")
            };
            assert_eq!(registry.y, solution.y, "{label}");
            assert_eq!(registry.stats.counters, solution.stats.counters, "{label}");
            assert_eq!(
                registry.stats.driver_work, solution.stats.driver_work,
                "{label}"
            );
        }
    }
}

#[test]
fn the_steps_are_the_policy_s_and_the_dirichlet_iterations_do_not_grow() {
    let mut per_solve = Vec::new();
    for points in [8, 16, 32] {
        let grid = GridOperator::new(2, points, 0.3, 4.0);
        let y0 = grid.initial_state();
        let plain =
            VigilODE::solve_matrix_free(&grid_problem(&grid), SPAN, &y0, &options(1e-5), P2)
                .expect("a run");
        let found = facade(&grid, 1e-5, &dirichlet(&grid));
        assert_eq!(found.stats.accepted_steps, plain.stats.accepted_steps);
        assert_eq!(found.stats.rejected_steps, plain.stats.rejected_steps);
        assert_eq!(found.stats.counters.linear_solve_failures, 0);
        let (a, b) = (found.final_state(), plain.final_state());
        for (x, y) in a.expect("an end").iter().zip(b.expect("an end")) {
            assert!((x - y).abs() < 1e-8, "{x} {y}");
        }
        let DriverWork::PreconditionedMatrixFree {
            columns,
            stage_solves,
            ..
        } = found.stats.driver_work
        else {
            panic!("a preconditioned record")
        };
        per_solve.push(columns as f64 / stage_solves as f64);
        if points == 32 {
            assert!(found.stats.counters.jvp_calls < plain.stats.counters.jvp_calls / 2);
        }
    }
    assert!(per_solve[2] < 1.5 * per_solve[1], "{per_solve:?}");
    assert!(per_solve[2] < 12.0, "{per_solve:?}");
}

fn refused(
    problem: &Problem,
    y0: &[f64],
    opts: &Options,
    policy: MfStageSolvePolicy,
    p: &SeparablePreconditioner,
    label: &str,
) -> Unsupported {
    let direct = match VigilODE::solve_matrix_free_preconditioned(
        problem,
        (0.0, 0.1),
        y0,
        opts,
        policy,
        p,
    ) {
        Err(SolveError::Unsupported(reason)) => reason,
        other => panic!("{label}: {other:?}"),
    };
    match MethodRegistry::route_with(
        problem,
        opts,
        &MethodChoice::Explicit("rodas5p"),
        &params(policy, p),
    ) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
            assert_eq!(
                reasons,
                vec![MethodRefusalReason::Implicit(direct)],
                "{label}"
            );
        }
        other => panic!("{label}: {other:?}"),
    }
    direct
}

#[test]
fn every_request_outside_the_route_is_refused_before_any_callback() {
    let calls = Arc::new(AtomicUsize::new(0));
    let grid = GridOperator::new(2, 4, 0.3, 4.0);
    let y0 = grid.initial_state();
    let counted = |jacobian: Option<Jacobian>| {
        let (counter, g) = (Arc::clone(&calls), Arc::clone(&grid));
        let problem = Problem::new(grid.n, move |_t, u, du| {
            counter.fetch_add(1, Ordering::Relaxed);
            g.rhs(u, du);
            Ok::<(), CallbackError>(())
        })
        .autonomous();
        match jacobian {
            Some(jacobian) => problem.jacobian(jacobian),
            None => problem,
        }
    };
    let jvp = || {
        let (counter, g) = (Arc::clone(&calls), Arc::clone(&grid));
        Jacobian::jvp(move |_t, u, v, out| {
            counter.fetch_add(1, Ordering::Relaxed);
            g.jvp(u, v, out);
            Ok(())
        })
    };
    let p = dirichlet(&grid);
    let other = dirichlet(&GridOperator::new(2, 5, 0.3, 4.0));
    let opts = options(1e-4);
    let route = Unsupported::StagePreconditionerRequiresMatrixFreeRoute;
    let shipped = MfStageSolvePolicy::Shipped;
    let problem = counted(Some(jvp()));
    assert_eq!(refused(&problem, &y0, &opts, shipped, &p, "shipped"), route);
    assert_eq!(
        refused(&problem, &y0, &opts, P2, &other, "dimension"),
        route
    );
    let fd = counted(Some(Jacobian::FiniteDifference));
    assert_eq!(
        refused(&fd, &y0, &opts, P2, &p, "finite differences"),
        route
    );
    let dense = counted(Some(Jacobian::dense(|_t, _u, j| {
        j.fill(0.0);
        Ok(())
    })));
    assert_eq!(refused(&dense, &y0, &opts, P2, &p, "dense"), route);
    let pattern = SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a pattern");
    assert!(pattern.is_banded());
    let g = Arc::clone(&grid);
    let banded = counted(Some(Jacobian::sparse_jvp(pattern, move |_t, u, v, out| {
        g.jvp(u, v, out);
        Ok(())
    })));
    assert_eq!(
        refused(&banded, &y0, &opts, P2, &p, "banded pattern"),
        route
    );
    // refused by the capability query with its own reason
    for (label, opts) in [
        (
            "vector atol",
            Options {
                atol: Atol::Vector(vec![1e-7; grid.n]),
                ..opts.clone()
            },
        ),
        (
            "dense output",
            Options {
                dense_output: true,
                ..opts.clone()
            },
        ),
    ] {
        assert_ne!(
            refused(&problem, &y0, &opts, P2, &p, label),
            route,
            "{label}"
        );
    }
    // a preconditioner without a matrix-free policy, or with another stage solver
    let choice = MethodChoice::Explicit("rodas5p");
    for (label, stages, separable, expected) in [
        ("shipped stages", StagePolicy::Shipped, None, route),
        (
            "sparse direct",
            StagePolicy::SparseDirect(SparseLuPath::Supernodal),
            None,
            route,
        ),
        (
            "separable",
            StagePolicy::Shipped,
            Some(periodic(&grid)),
            Unsupported::SeparableStagesRequireMatrixFreeRoute,
        ),
    ] {
        let params = MethodParams {
            stages,
            separable,
            preconditioner: Some(p.clone()),
            ..MethodParams::default()
        };
        match MethodRegistry::route_with(&problem, &opts, &choice, &params) {
            Err(MethodRouteRefusal::Method { reasons, .. }) => {
                assert_eq!(
                    reasons,
                    vec![MethodRefusalReason::Implicit(expected)],
                    "{label}"
                );
            }
            other => panic!("{label}: {other:?}"),
        }
    }
    // the general surface never takes it
    let policy = GeneralOdePolicy {
        regime: ProblemRegime::Stiff,
        derivatives: vigilode::DerivativeFallback::ProvidedOnly,
        allow_matrix_free: true,
        ..GeneralOdePolicy::default()
    };
    match MethodRegistry::route_with(
        &problem,
        &opts,
        &MethodChoice::General(policy),
        &params(P2, &p),
    ) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
            assert_eq!(reasons, vec![MethodRefusalReason::ExplicitChoiceOnly]);
        }
        other => panic!("{other:?}"),
    }
    assert!(MethodParams::default().preconditioner.is_none());
    assert_eq!(
        calls.load(Ordering::Relaxed),
        0,
        "a refusal entered a callback"
    );
}

#[test]
fn a_declared_rate_above_the_shift_rejects_attempts_and_the_run_still_succeeds() {
    let grid = GridOperator::new(2, 8, 0.3, 4.0);
    let h = 1.0 / 9.0;
    // z = 1/(h gamma) must exceed about 3000: attempts with h gamma above 3.4e-4 are refused
    let p = SeparablePreconditioner::dirichlet_box([8; 2], [h; 2], [0.3; 2], 3000.0)
        .expect("a declaration");
    let run = VigilODE::solve_matrix_free_preconditioned(
        &grid_problem(&grid),
        (0.0, 0.02),
        &grid.initial_state(),
        &options(1e-3),
        P2,
        &p,
    )
    .expect("a run");
    assert!(run.is_success());
    assert!(run.stats.counters.linear_solve_failures > 0);
    let plain = VigilODE::solve_matrix_free(
        &grid_problem(&grid),
        (0.0, 0.02),
        &grid.initial_state(),
        &options(1e-9),
        P2,
    )
    .expect("a run");
    let (a, b) = (run.final_state(), plain.final_state());
    for (x, y) in a.expect("an end").iter().zip(b.expect("an end")) {
        assert!((x - y).abs() < 1e-3, "{x} {y}");
    }
}
