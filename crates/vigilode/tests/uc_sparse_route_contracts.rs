//! The sparse direct stage route of the facade and the registry (plan
//! VIGILODE-UC-20261201, node UC-P1).
//!
//! - a run through `VigilODE::solve_sparse`, `VigilODE::solve_stages` and
//!   `VigilODE::solve_method` is the direct run of `SparseLuStageClient` on the
//!   protected client driver, bit for bit (states and counters);
//! - the record names the client, the LU path, the colours and the stored entries;
//! - every request outside the route is refused with the direct entry's reason, by the
//!   route and by the facade, before any callback;
//! - the general surface, the ranking and every default route ignore the client;
//! - the counters of `results/UC_C6_SPARSE_PATHS.jsonl` are reproduced.

#[path = "../../rodas5p-integrators/tests/uc_grid_problems/mod.rs"]
mod uc_grid_problems;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rodas5p_core::CoreResult;
use rodas5p_integrators::stage_clients::{
    SPARSE_LU_CLIENT_ID, SparseLuStageClient, assembly::SparsityPattern as ClientPattern,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, Rodas5pFastResult,
    integrate_rodas5p_fast_client_observed_with_atol,
};
use uc_grid_problems::{GridOperator, ode_problem};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::DiffusionGrid;
use vigilode::{
    Atol, CallbackError, CapabilitySet, DerivativeFallback, Direction, DriverWork, FacadeRoute,
    FailureReason, GeneralOdePolicy, InteriorError, Jacobian, METHOD_CATALOG_VERSION,
    MethodAutoPolicy, MethodChoice, MethodFallback, MethodParams, MethodQualification,
    MethodRefusalReason, MethodRegistry, MethodResult, MethodRouteRefusal, Options, Problem,
    ProblemRegime, Rodas5p, Solution, SolveError, SparseLuPath, SparseLuPathRecord, StagePolicy,
    Status, Tier, Unsupported, VigilODE, WorkRecord,
};

type Calls = Arc<AtomicUsize>;

const PATHS: [(SparseLuPath, SparseLuPathRecord); 4] = [
    (
        SparseLuPath::LibraryDefault,
        SparseLuPathRecord::LibraryDefault,
    ),
    (
        SparseLuPath::FlopThreshold,
        SparseLuPathRecord::FlopThreshold,
    ),
    (SparseLuPath::Simplicial, SparseLuPathRecord::Simplicial),
    (SparseLuPath::Supernodal, SparseLuPathRecord::Supernodal),
];

fn calls() -> Calls {
    Arc::new(AtomicUsize::new(0))
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

fn sparse_params(path: SparseLuPath) -> MethodParams {
    MethodParams {
        stages: StagePolicy::SparseDirect(path),
        ..MethodParams::default()
    }
}

fn adaptive(options: &Options) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol: options.rtol,
        atol: match &options.atol {
            Atol::Scalar(value) => *value,
            Atol::Vector(values) => values.iter().copied().fold(0.0, f64::max),
        },
        initial_step: options.h0,
        max_attempts: options.max_steps,
        ..AdaptiveStepConfig::default()
    }
}

/// The direct run: the client on the protected client driver.
fn direct_client(
    ode: &OdeProblem,
    rows: &[Vec<usize>],
    path: SparseLuPath,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
) -> (Rodas5pFastResult, usize, usize) {
    let n = y0.len();
    let pattern = ClientPattern::from_rows(n, rows).expect("a pattern");
    let client = SparseLuStageClient::with_path(&pattern, path).expect("a client");
    let (colours, stored) = (client.colours(), client.stored_entries());
    let atol = match &options.atol {
        Atol::Scalar(value) => vec![*value; n],
        Atol::Vector(values) => values.clone(),
    };
    let (run, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        ode,
        Box::new(client),
        span,
        y0,
        &adaptive(options),
        &OutputSchedule::new(vec![span.0, span.1]).expect("a schedule"),
        &atol,
    )
    .expect("the direct client run");
    (run, colours, stored)
}

fn registry_run(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
    path: SparseLuPath,
    label: &str,
) -> Solution {
    let params = sparse_params(path);
    let plan = MethodRegistry::route_with(
        problem,
        options,
        &MethodChoice::Explicit("rodas5p"),
        &params,
    )
    .unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(
        plan.route.qualification,
        MethodQualification::ImplementedUnqualified,
        "{label}"
    );
    assert_eq!(plan.route.facade_route, Some(FacadeRoute::SparseDirect));
    assert_eq!(plan.route.id(), "rodas5p/sparse-direct", "{label}");
    assert!(plan.route.needs.provided_jvp, "{label}");
    assert!(!plan.route.needs.dense_matrix, "{label}");
    assert!(!plan.route.needs.explicit_jacobian, "{label}");
    let solution = VigilODE::solve_method(
        problem,
        span,
        y0,
        options,
        MethodChoice::Explicit("rodas5p"),
        &params,
    )
    .unwrap_or_else(|error| panic!("{label}: {error}"));
    let view = solution.view();
    // the planned and the executed route are the same
    assert_eq!(view.route_id(), plan.route.id(), "{label}");
    assert_eq!(view.route(), plan.route, "{label}");
    match solution.into_result() {
        MethodResult::Rodas5p(record) => record,
        other => panic!("{label}: not a RODAS5P record: {other:?}"),
    }
}

/// The facade run is the direct run bit for bit, and the record says what ran.
fn assert_is_the_direct_run(
    facade: &Solution,
    direct: &(Rodas5pFastResult, usize, usize),
    path: SparseLuPathRecord,
    label: &str,
) {
    let (run, colours, stored) = direct;
    assert!(run.observed.success, "{label}");
    assert_eq!(facade.status, Status::Success, "{label}");
    assert_eq!(bits(&facade.t), bits(&run.observed.t), "{label}: times");
    assert_eq!(facade.y.len(), run.observed.y.len(), "{label}");
    for (a, b) in facade.y.iter().zip(&run.observed.y) {
        assert_eq!(bits(a), bits(b), "{label}: states");
    }
    assert_eq!(facade.stats.attempts, run.attempts, "{label}");
    assert_eq!(facade.stats.accepted_steps, run.accepted_steps, "{label}");
    assert_eq!(facade.stats.rejected_steps, run.rejected_steps, "{label}");
    let counters = WorkRecord::from(&run.observed.counters);
    assert_eq!(facade.stats.counters, counters, "{label}");
    assert_eq!(facade.stats.driver_counters, counters, "{label}");
    assert_eq!(facade.stats.route.driver_id, run.driver, "{label}");
    assert_eq!(
        facade.stats.route.entry_point,
        "integrate_rodas5p_fast_client_observed_with_atol"
    );
    assert_eq!(facade.stats.tier_executed, Tier::Performance, "{label}");
    match &facade.stats.driver_work {
        DriverWork::SparseClient {
            jacobian_reuses,
            client,
            lu_path,
            colours: recorded_colours,
            stored_entries,
        } => {
            assert_eq!(*jacobian_reuses, run.jacobian_reuses, "{label}");
            assert_eq!(*client, SPARSE_LU_CLIENT_ID, "{label}");
            assert_eq!(*lu_path, path, "{label}");
            assert_eq!(recorded_colours, colours, "{label}");
            assert_eq!(stored_entries, stored, "{label}");
        }
        other => panic!("{label}: {other:?}"),
    }
}

// ----------------------------------------------------------------------------- problems

fn grid_problem(grid: &Arc<GridOperator>) -> Problem {
    let pattern = SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a pattern");
    let (rhs, jvp) = (Arc::clone(grid), Arc::clone(grid));
    Problem::new(grid.n, move |_t, u, du| {
        rhs.rhs(u, du);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_t, u, v, out| {
        jvp.jvp(u, v, out);
        Ok(())
    }))
    .autonomous()
}

/// Options of `examples/uc_grid_routes`.
fn grid_options(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(1.0e-3 * rtol),
        h0: 1.0e-6,
        ..Options::default()
    }
}

const RING: usize = 24;

/// Rows of a forced ring with one hub column: neither banded nor a grid.
fn ring_rows() -> Vec<Vec<usize>> {
    (0..RING)
        .map(|i| {
            let mut row = vec![0, i, (i + 1) % RING, (i + RING - 1) % RING];
            row.sort_unstable();
            row.dedup();
            row
        })
        .collect()
}

fn ring_rhs(t: f64, y: &[f64], dy: &mut [f64]) {
    for i in 0..RING {
        let (l, r) = (y[(i + RING - 1) % RING], y[(i + 1) % RING]);
        dy[i] = 40.0 * (l - 2.0 * y[i] + r) - y[i] * y[i] * y[i] + 0.3 * y[0] + (3.0 * t).sin();
    }
}

fn ring_jvp(y: &[f64], v: &[f64], out: &mut [f64]) {
    for i in 0..RING {
        let (l, r) = (v[(i + RING - 1) % RING], v[(i + 1) % RING]);
        out[i] = 40.0 * (l - 2.0 * v[i] + r) - 3.0 * y[i] * y[i] * v[i] + 0.3 * v[0];
    }
}

/// The time-dependent ring problem; its pattern is not banded.
fn ring(counter: &Calls) -> Problem {
    let (rhs, jvp) = (Arc::clone(counter), Arc::clone(counter));
    let pattern = SparsityPattern::from_rows(RING, &ring_rows()).expect("a pattern");
    assert!(!pattern.is_banded());
    Problem::new(RING, move |t, y, dy| {
        rhs.fetch_add(1, Ordering::Relaxed);
        ring_rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_t, y, v, out| {
        jvp.fetch_add(1, Ordering::Relaxed);
        ring_jvp(y, v, out);
        Ok(())
    }))
}

fn ring_direct() -> OdeProblem {
    type Rhs = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
    type Jvp = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
    let rhs: Rhs = Arc::new(|t, y, out| {
        ring_rhs(t, y, out);
        Ok(())
    });
    let jvp: Jvp = Arc::new(|_t, y, v, out| {
        ring_jvp(y, v, out);
        Ok(())
    });
    OdeProblem::new(
        "ring",
        RING,
        rhs,
        None,
        None,
        Some(jvp),
        None,
        false,
        None,
        None,
    )
    .expect("a valid driver problem")
}

fn ring_y0() -> Vec<f64> {
    (0..RING).map(|i| 1.0 + 0.1 * (i as f64).sin()).collect()
}

/// The decay problem `y' = -y` with a callback counter.
fn decay(counter: &Calls, n: usize) -> Problem {
    let rhs = Arc::clone(counter);
    Problem::new(n, move |_t, y, dy| {
        rhs.fetch_add(1, Ordering::Relaxed);
        for (d, v) in dy.iter_mut().zip(y) {
            *d = -v;
        }
        Ok::<(), CallbackError>(())
    })
    .autonomous()
}

fn decay_jvp(
    counter: &Calls,
) -> impl Fn(f64, &[f64], &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync + use<> {
    let jvp = Arc::clone(counter);
    move |_t, _y, v, out| {
        jvp.fetch_add(1, Ordering::Relaxed);
        for (o, x) in out.iter_mut().zip(v) {
            *o = -x;
        }
        Ok(())
    }
}

/// A pattern of order `n`: the diagonal, plus the two far corners if `general`.
fn decay_pattern(n: usize, general: bool) -> SparsityPattern {
    let mut rows: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
    if general {
        rows[0] = vec![0, n - 1];
        rows[n - 1] = vec![0, n - 1];
    }
    let pattern = SparsityPattern::from_rows(n, &rows).expect("a pattern");
    assert_eq!(pattern.is_banded(), !general);
    pattern
}

// -------------------------------------------------------------------------------- tests

#[test]
fn a_registry_run_is_the_direct_client_run_on_grids() {
    for (dim, points) in [(2, 12), (3, 6)] {
        let grid = GridOperator::new(dim, points, 0.3, 4.0);
        let ode = ode_problem(&grid).expect("a problem");
        let (problem, y0, span) = (grid_problem(&grid), grid.initial_state(), (0.0, 0.5));
        let graded: Vec<f64> = (0..grid.n).map(|i| 1e-9 * (1 + i % 7) as f64).collect();
        for (path, recorded) in PATHS {
            for options in [
                grid_options(1e-4),
                grid_options(1e-6),
                Options {
                    atol: Atol::Vector(graded.clone()),
                    ..grid_options(1e-6)
                },
            ] {
                let label = format!("{dim}D m={points} {path:?} rtol={:e}", options.rtol);
                let direct = direct_client(&ode, &grid.pattern_rows(), path, span, &y0, &options);
                let registry = registry_run(&problem, span, &y0, &options, path, &label);
                assert_is_the_direct_run(&registry, &direct, recorded, &label);
                let entry = VigilODE::solve_sparse(&problem, span, &y0, &options, path)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                assert_is_the_direct_run(&entry, &direct, recorded, &label);
                let policy = StagePolicy::SparseDirect(path);
                let stages = VigilODE::solve_stages(&problem, span, &y0, &options, policy)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
                assert_is_the_direct_run(&stages, &direct, recorded, &label);
                // one JVP per colour group and linearization, nothing from GMRES
                let c = &registry.stats.counters;
                assert_eq!(c.jvp_calls, direct.1 as u64 * c.jacobian_builds, "{label}");
                assert_eq!(c.jvp_vectors, c.jvp_calls, "{label}");
                assert_eq!(c.linear_iterations, 0, "{label}");
                assert!(registry.stats.matrix_free_linear.is_none(), "{label}");
            }
        }
    }
}

#[test]
fn a_registry_run_is_the_direct_client_run_on_a_general_time_dependent_pattern() {
    let (span, y0) = ((0.0, 2.0), ring_y0());
    let options = Options {
        rtol: 1e-7,
        atol: Atol::Scalar(1e-10),
        ..Options::default()
    };
    let counter = calls();
    let problem = ring(&counter);
    let mut ends = Vec::new();
    for (path, recorded) in PATHS {
        let label = format!("ring {path:?}");
        let direct = direct_client(&ring_direct(), &ring_rows(), path, span, &y0, &options);
        counter.store(0, Ordering::Relaxed);
        let registry = registry_run(&problem, span, &y0, &options, path, &label);
        assert_is_the_direct_run(&registry, &direct, recorded, &label);
        // every callback that was entered is charged
        let c = &registry.stats.counters;
        assert_eq!(
            counter.load(Ordering::Relaxed) as u64,
            c.rhs_calls + c.jvp_calls,
            "{label}"
        );
        ends.push(registry.final_state().expect("an end").to_vec());
    }
    // the path changes the elimination, not the solution: the same steps (the counters
    // above), and states within 1e-5 tolerance units (measured: 1.6e-6)
    for end in &ends[1..] {
        for (a, b) in end.iter().zip(&ends[0]) {
            assert!((a - b).abs() <= 1e-5 * (1e-10 + 1e-7 * b.abs()));
        }
    }
}

#[test]
fn the_record_serializes_the_path() {
    let grid = GridOperator::new(2, 6, 0.3, 4.0);
    let (problem, y0) = (grid_problem(&grid), grid.initial_state());
    for (path, name) in PATHS.map(|(path, _)| path).into_iter().zip([
        "library-default",
        "flop-threshold",
        "simplicial",
        "supernodal",
    ]) {
        let run = VigilODE::solve_sparse(&problem, (0.0, 0.1), &y0, &grid_options(1e-4), path)
            .expect("a run");
        let record = serde_json::to_value(&run.stats.driver_work).expect("a record");
        assert_eq!(record["driver"], "sparse-client");
        assert_eq!(record["lu_path"], name);
        assert_eq!(record["client"], SPARSE_LU_CLIENT_ID);
    }
}

#[test]
fn every_request_outside_the_route_is_refused_before_any_callback() {
    use Unsupported as U;
    let outside = U::SparsePolicyRequiresSparsePattern;
    let counter = calls();
    let n = 6;
    let y0 = vec![1.0; n];
    let plain = Options::default();
    let dense_output = Options {
        dense_output: true,
        ..plain.clone()
    };
    let enforce = Options {
        interior_error: InteriorError::Enforce,
        ..dense_output.clone()
    };
    let vector = Options {
        atol: Atol::Vector(vec![1e-9; n]),
        ..plain.clone()
    };
    let sparse = |general: bool| {
        decay(&counter, n).jacobian(Jacobian::sparse_jvp(
            decay_pattern(n, general),
            decay_jvp(&counter),
        ))
    };
    let mut identity = vec![0.0; n * n];
    for i in 0..n {
        identity[i * n + i] = 1.0;
    }
    let jac = Arc::clone(&counter);
    let dense = decay(&counter, n).jacobian(Jacobian::dense(move |_t, _y, out| {
        jac.fetch_add(1, Ordering::Relaxed);
        for i in 0..n {
            out[i * n + i] = -1.0;
        }
        Ok(())
    }));
    let jac = Arc::clone(&counter);
    let banded = decay(&counter, n).jacobian(Jacobian::banded(0, 0, move |_t, _y, out| {
        jac.fetch_add(1, Ordering::Relaxed);
        out.fill(-1.0);
        Ok(())
    }));
    let jvp = decay(&counter, n).jacobian(Jacobian::jvp(decay_jvp(&counter)));
    let differences = decay(&counter, n);
    let difference_band = decay(&counter, n).banded(0, 0);
    let falls = |_t: f64, y: &[f64]| y[0] - 0.5;

    let mut cases: Vec<(String, Problem, &Options, Unsupported)> = Vec::new();
    let mut case = |label: &str, problem: Problem, options, reason| {
        cases.push((label.to_string(), problem, options, reason));
    };
    case("dense", dense, &plain, outside);
    case("banded", banded, &plain, outside);
    case("jvp", jvp.clone(), &plain, outside);
    case("differences", differences, &plain, outside);
    case("difference band", difference_band, &plain, outside);
    // the capability query refuses these itself; the reason is its own
    let reason = U::JvpWithMassOrDenseOutput;
    case("jvp, dense output", jvp.clone(), &dense_output, reason);
    let reason = U::VectorAtolOnMatrixFreeRoute;
    case("jvp, vector atol", jvp, &vector, reason);
    for general in [false, true] {
        let with_mass = sparse(general).mass(identity.clone());
        case("pattern, mass", with_mass, &plain, outside);
        let with_band = sparse(general).banded(1, 1);
        case("pattern, declared band", with_band, &plain, outside);
        let problem = sparse(general);
        case("pattern, dense output", problem, &dense_output, outside);
        case("pattern, enforced", sparse(general), &enforce, outside);
        let with_event = sparse(general).event(falls, Direction::Down);
        let reason = U::EventsWithoutDenseOutput;
        case("pattern, events", with_event, &plain, reason);
    }
    for (label, problem, options, reason) in &cases {
        for (path, _) in PATHS {
            let (span, policy) = ((0.0, 1.0), StagePolicy::SparseDirect(path));
            for outcome in [
                VigilODE::solve_sparse(problem, span, &y0, options, path),
                VigilODE::solve_stages(problem, span, &y0, options, policy),
            ] {
                match outcome {
                    Err(SolveError::Unsupported(found)) => assert_eq!(found, *reason, "{label}"),
                    other => panic!("{label}: not refused: {other:?}"),
                }
            }
            match MethodRegistry::route_with(
                problem,
                options,
                &MethodChoice::Explicit("rodas5p"),
                &sparse_params(path),
            ) {
                Err(MethodRouteRefusal::Method { reasons, .. }) => assert_eq!(
                    reasons,
                    vec![MethodRefusalReason::Implicit(*reason)],
                    "{label}"
                ),
                other => panic!("{label}: not refused: {other:?}"),
            }
        }
    }
    // two stage declarations at once
    let grid = DiffusionGrid::periodic_box([4, 4], [1.0, 1.0], [0.02, 0.05]).expect("a grid");
    let both = MethodParams {
        separable: Some(grid.separable_stages(0.0).expect("separable stages")),
        ..sparse_params(SparseLuPath::Supernodal)
    };
    let on_grid = decay(&counter, 16).jacobian(Jacobian::sparse_jvp(
        decay_pattern(16, true),
        decay_jvp(&counter),
    ));
    match MethodRegistry::route_with(&on_grid, &plain, &MethodChoice::Explicit("rodas5p"), &both) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => assert_eq!(
            reasons,
            vec![MethodRefusalReason::Implicit(
                U::SeparableStagesRequireMatrixFreeRoute
            )]
        ),
        other => panic!("not refused: {other:?}"),
    }
    // malformed input: a pattern of another order, a short initial state
    let mismatched = decay(&counter, n).jacobian(Jacobian::sparse_jvp(
        decay_pattern(n + 1, true),
        decay_jvp(&counter),
    ));
    for (problem, y0) in [(&mismatched, &y0[..]), (&sparse(true), &y0[..n - 1])] {
        assert!(matches!(
            VigilODE::solve_sparse(problem, (0.0, 1.0), y0, &plain, SparseLuPath::default()),
            Err(SolveError::InvalidInput(_))
        ));
    }
    assert_eq!(
        counter.load(Ordering::Relaxed),
        0,
        "a refusal entered a callback"
    );
}

#[test]
fn defaults_the_general_surface_and_the_ranking_never_run_the_client() {
    let counter = calls();
    let problem = ring(&counter);
    let options = Options::default();
    assert_eq!(StagePolicy::default(), StagePolicy::Shipped);
    assert_eq!(MethodParams::default().stages, StagePolicy::Shipped);

    let params = sparse_params(SparseLuPath::Supernodal);
    let policy = GeneralOdePolicy {
        regime: ProblemRegime::Stiff,
        derivatives: DerivativeFallback::ProvidedOnly,
        allow_matrix_free: true,
        ..GeneralOdePolicy::default()
    };
    match MethodRegistry::route_with(&problem, &options, &MethodChoice::General(policy), &params) {
        Err(MethodRouteRefusal::Method { reasons, .. }) => {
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
            Ok(plan) => plan.ranking,
            Err(MethodRouteRefusal::NoAdmittedMethod { ranking }) => ranking,
            Err(other) => panic!("{other}"),
        };
    let row = ranking
        .iter()
        .find(|c| c.method_id == "rodas5p")
        .expect("the RODAS5P row");
    assert!(row.route.is_none());
    assert!(
        row.refusals
            .contains(&MethodRefusalReason::ExplicitChoiceOnly)
    );
    assert_eq!(
        counter.load(Ordering::Relaxed),
        0,
        "routing entered a callback"
    );
    // the capability query never answers the opt-in route
    for problem in [&problem, &grid_problem(&GridOperator::new(2, 6, 0.3, 4.0))] {
        let queried = Rodas5p::capabilities(problem, &options)
            .expect("a route")
            .route;
        assert_ne!(queried, FacadeRoute::SparseDirect);
    }
    // OD-4 set the version to `uc-2026-12-01`; node UC-P3 moved it to `uc-p3-2026-12-01`;
    // AF-7d moved it to `rl-exec-2026-12-07` for RL-N2 route variants and RL-N7 dop853.
    assert_eq!(METHOD_CATALOG_VERSION, "rl-exec-2026-12-07");
    // the default call on a declared pattern is the driver it was
    let run = Rodas5p::solve(&problem, (0.0, 0.5), &ring_y0(), &options).expect("a run");
    assert!(matches!(
        run.stats.driver_work,
        DriverWork::MatrixFree { .. }
    ));
    let grid = GridOperator::new(2, 6, 0.3, 4.0);
    let run = Rodas5p::solve(
        &grid_problem(&grid),
        (0.0, 0.1),
        &grid.initial_state(),
        &grid_options(1e-4),
    )
    .expect("a run");
    assert!(matches!(run.stats.driver_work, DriverWork::Banded { .. }));
}

type Hook = Arc<dyn Fn() -> Result<(), CallbackError> + Send + Sync>;

#[test]
fn callback_errors_and_a_violated_pattern_keep_the_drivers_rules() {
    let options = Options::default();
    let span = (0.0, 0.5);
    let path = SparseLuPath::Supernodal;
    let hooked = |hook: Hook| {
        Problem::new(RING, |t, y, dy| {
            ring_rhs(t, y, dy);
            Ok::<(), CallbackError>(())
        })
        .jacobian(Jacobian::sparse_jvp(
            SparsityPattern::from_rows(RING, &ring_rows()).expect("a pattern"),
            move |_t, y, v, out| {
                hook()?;
                ring_jvp(y, v, out);
                Ok(())
            },
        ))
    };
    // a recoverable JVP error rejects the attempt and the run recovers
    let pending = AtomicBool::new(true);
    let recoverable = hooked(Arc::new(move || {
        if pending.swap(false, Ordering::Relaxed) {
            Err(CallbackError::Recoverable("once".into()))
        } else {
            Ok(())
        }
    }));
    let run = VigilODE::solve_sparse(&recoverable, span, &ring_y0(), &options, path)
        .expect("a recovered run");
    assert_eq!(run.status, Status::Success);
    assert_eq!(run.stats.counters.nonfinite_step_failures, 1);
    assert_eq!(run.stats.callbacks.recoverable_errors, 1);
    // a fatal one ends the run
    let fatal = hooked(Arc::new(|| Err(CallbackError::Fatal("stop".into()))));
    match VigilODE::solve_sparse(&fatal, span, &ring_y0(), &options, path) {
        Ok(run) => {
            let status = &run.status;
            assert!(
                matches!(status, Status::Failed(FailureReason::CallbackFailed { .. })),
                "{status:?}"
            );
            assert_eq!(run.stats.callbacks.fatal_errors, 1);
        }
        Err(SolveError::Driver(message)) => assert!(message.contains("stop"), "{message}"),
        Err(other) => panic!("{other}"),
    }
    // a pattern that omits an uncovered dependence fails closed
    let mut rows: Vec<Vec<usize>> = (0..RING).map(|i| vec![i]).collect();
    rows[0] = vec![0, 1];
    rows[1] = vec![0, 1];
    let violated = Problem::new(RING, |_t, y, dy| {
        for (d, v) in dy.iter_mut().zip(y) {
            *d = -v;
        }
        dy[0] += y[1];
        dy[1] += y[0];
        // row 1 declares the columns 0 and 1 only
        dy[1] += y[5];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(
        SparsityPattern::from_rows(RING, &rows).expect("a pattern"),
        |_t, _y, v, out| {
            for (o, x) in out.iter_mut().zip(v) {
                *o = -x;
            }
            out[0] += v[1];
            out[1] += v[0];
            // column 1 alone forms the second group: row 2 is uncovered there
            out[2] += v[1];
            Ok(())
        },
    ))
    .autonomous();
    match VigilODE::solve_sparse(&violated, span, &ring_y0(), &options, path) {
        Err(SolveError::Driver(message)) => {
            assert!(
                message.contains("sparsity pattern is violated"),
                "{message}"
            );
        }
        other => panic!("a violated pattern was accepted: {other:?}"),
    }
}

/// The recorded counters of node UC-C6 at the two sizes the node names.
#[test]
fn the_recorded_counters_of_uc_c6_are_reproduced_through_the_registry() {
    let recorded = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/unified_combination_referee_20261201/results/UC_C6_SPARSE_PATHS.jsonl"
    ))
    .expect("the recorded runs of node UC-C6");
    let rows: Vec<serde_json::Value> = recorded
        .lines()
        .map(|line| serde_json::from_str(line).expect("a JSON row"))
        .collect();
    let mut checked = 0;
    for points in [48, 80] {
        let grid = GridOperator::new(2, points, 0.3, 4.0);
        let (problem, y0) = (grid_problem(&grid), grid.initial_state());
        for rtol in [1e-4, 1e-6] {
            let label = format!("m={points} rtol={rtol:e}");
            let matching: Vec<_> = rows
                .iter()
                .filter(|row| {
                    row["arm"] == "sparse-direct-supernodal"
                        && row["dimension"] == 2
                        && row["points_per_axis"] == points
                        && row["rtol"] == rtol
                })
                .collect();
            assert!(!matching.is_empty(), "{label}: no recorded run");
            let run = registry_run(
                &problem,
                (0.0, 0.5),
                &y0,
                &grid_options(rtol),
                SparseLuPath::Supernodal,
                &label,
            );
            let c = &run.stats.counters;
            let DriverWork::SparseClient { colours, .. } = run.stats.driver_work else {
                panic!("{label}: {:?}", run.stats.driver_work);
            };
            for row in matching {
                for (key, value) in [
                    ("accepted", run.stats.accepted_steps as u64),
                    ("rejected", run.stats.rejected_steps as u64),
                    ("rhs_calls", c.rhs_calls),
                    ("jvp_calls", c.jvp_calls),
                    ("jacobian_builds", c.jacobian_builds),
                    ("factorizations", c.direct_factorizations),
                    ("direct_solves", c.direct_solve_calls),
                    ("linear_iterations", c.linear_iterations),
                    ("colours", colours as u64),
                ] {
                    assert_eq!(row[key].as_u64(), Some(value), "{label}: {key}");
                }
                assert_eq!(row["driver"], run.stats.route.driver_id, "{label}");
                checked += 1;
            }
        }
    }
    assert!(checked >= 4);
}
