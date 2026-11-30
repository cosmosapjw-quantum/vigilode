//! The right-preconditioner slot of the U-form matrix-free driver (plan
//! VIGILODE-UC-20261201, node UC-P2): without a preconditioner the driver is
//! the one it was, the preconditioner changes iterations and not accuracy,
//! its work is counted, its refusal rejects the attempt, a clone has its own
//! state, and every request outside the slot's scope is refused.

mod uc_grid_problems;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::{CoreError, CoreResult, LinearSolverConfig, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    RODAS5P_MF_FAST_PRECONDITIONED_DRIVER_ID, Rodas5pMfFastWorkspace,
    Rodas5pMfPreconditionedResult, RoutingOptions, StagePreconditioner, StageTargetOptions,
    StageTargetPolicy, integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use uc_grid_problems::{GridOperator, ode_problem};

const P2: MfStageSolvePolicy = MfStageSolvePolicy::ColumnTestedDoubling;
const SPAN: (f64, f64) = (0.0, 0.1);

/// `z I - diag(d)`, refusing every shift at or below `floor`.
struct Diagonal {
    d: Vec<f64>,
    floor: f64,
    shift: f64,
    prepared: Arc<AtomicU64>,
}

impl Diagonal {
    fn boxed(d: Vec<f64>) -> (Box<dyn StagePreconditioner>, Arc<AtomicU64>) {
        Self::with_floor(d, 0.0)
    }

    fn with_floor(d: Vec<f64>, floor: f64) -> (Box<dyn StagePreconditioner>, Arc<AtomicU64>) {
        let prepared = Arc::new(AtomicU64::new(0));
        let boxed = Box::new(Self {
            d,
            floor,
            shift: f64::NAN,
            prepared: Arc::clone(&prepared),
        });
        (boxed, prepared)
    }
}

impl StagePreconditioner for Diagonal {
    fn dimension(&self) -> usize {
        self.d.len()
    }
    fn id(&self) -> &'static str {
        "test-diagonal"
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prepared.fetch_add(1, Ordering::Relaxed);
        if shift <= self.floor {
            return Err(CoreError::LinearSolve("test refusal".into()));
        }
        self.shift = shift;
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        for (v, d) in x.iter_mut().zip(&self.d) {
            *v /= self.shift - d;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(Self {
            d: self.d.clone(),
            floor: self.floor,
            shift: f64::NAN,
            prepared: Arc::clone(&self.prepared),
        })
    }
}

fn linear() -> LinearSolverConfig {
    RoutingOptions::default().matrix_free
}

fn adaptive(rtol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        atol: 1.0e-3 * rtol,
        rtol,
        initial_step: 1.0e-6,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    }
}

fn schedule(span: (f64, f64)) -> OutputSchedule {
    OutputSchedule::new(vec![span.0, span.1]).expect("a schedule")
}

fn run(
    problem: &OdeProblem,
    y0: &[f64],
    rtol: f64,
    policy: MfStageSolvePolicy,
    preconditioner: Box<dyn StagePreconditioner>,
) -> CoreResult<Rodas5pMfPreconditionedResult> {
    integrate_rodas5p_mf_fast_observed_preconditioned(
        problem,
        SPAN,
        y0,
        &adaptive(rtol),
        &schedule(SPAN),
        MfPreconditionedOptions {
            linear: linear(),
            policy,
            preconditioner,
        },
    )
}

/// `y' = diag(lambda) y`, with a JVP.
fn decay(lambda: &[f64]) -> OdeProblem {
    let (a, b) = (lambda.to_vec(), lambda.to_vec());
    OdeProblem::new(
        "uc-p2-decay",
        lambda.len(),
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for ((o, l), v) in out.iter_mut().zip(&a).zip(y) {
                *o = l * v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for ((o, l), x) in out.iter_mut().zip(&b).zip(v) {
                    *o = l * x;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("a problem")
}

#[test]
fn an_empty_slot_is_the_policy_driver_bit_for_bit() {
    let grid = GridOperator::new(2, 8, 0.3, 4.0);
    let problem = ode_problem(&grid).expect("a problem");
    let y0 = grid.initial_state();
    for policy in [
        MfStageSolvePolicy::Shipped,
        MfStageSolvePolicy::ColumnTested,
        P2,
    ] {
        let direct = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
            &problem,
            SPAN,
            &y0,
            &linear(),
            &adaptive(1e-5),
            &schedule(SPAN),
            policy,
            false,
        )
        .expect("a run");
        let mut work = Rodas5pMfFastWorkspace::new(&problem, &linear()).expect("a workspace");
        work.set_gmres_into(true);
        work.set_stage_solve_policy(policy).expect("a policy");
        work.set_stage_preconditioner(None).expect("an empty slot");
        let slot = work
            .integrate_observed(&problem, SPAN, &y0, &adaptive(1e-5), &schedule(SPAN))
            .expect("a run");
        assert_eq!(direct.observed.y, slot.observed.y);
        assert_eq!(direct.observed.counters, slot.observed.counters);
        assert_eq!(direct.driver, slot.driver);
        assert_eq!(work.stage_preconditioner_work(), Default::default());
        // the shipped kernel charges its identity preconditioner; the column-tested has none
        if policy.is_adaptive() {
            assert_eq!(slot.observed.counters.preconditioner_apps, 0);
        }
    }
}

#[test]
fn the_exact_preconditioner_solves_every_stage_in_one_column_and_is_counted() {
    let lambda: Vec<f64> = (0..40).map(|i| -(10.0_f64.powf(i as f64 / 10.0))).collect();
    let problem = decay(&lambda);
    let y0 = vec![1.0; 40];
    let plain = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &problem,
        SPAN,
        &y0,
        &linear(),
        &adaptive(1e-6),
        &schedule(SPAN),
        P2,
        false,
    )
    .expect("a run");
    let (exact, prepared) = Diagonal::boxed(lambda.clone());
    let found = run(&problem, &y0, 1e-6, P2, exact).expect("a run");
    let c = &found.result.observed.counters;
    assert!(found.result.observed.success);
    assert_eq!(
        found.result.driver,
        RODAS5P_MF_FAST_PRECONDITIONED_DRIVER_ID
    );
    assert_eq!(found.preconditioner, "test-diagonal");
    assert_eq!(
        found.stage_solves.columns,
        found.stage_solves.completed_solves
    );
    assert_eq!(found.stage_solves.longest_cycle, 1);
    assert_eq!(
        found.stage_solves.completed_solves,
        8 * found.result.attempts as u64
    );
    assert_eq!(found.work.preparations, found.result.attempts as u64);
    assert_eq!(prepared.load(Ordering::Relaxed), found.work.preparations);
    // per stage: one column, the confirming residual and the kernel's final residual (its
    // default accounting recomputes it), and one to form the stage
    assert_eq!(
        found.work.applications,
        4 * found.stage_solves.completed_solves
    );
    assert_eq!(c.preconditioner_apps, found.work.applications);
    assert_eq!(c.preconditioner_vectors, found.work.applications);
    assert_eq!(c.jvp_calls, 3 * found.stage_solves.completed_solves);
    assert!(c.jvp_calls < plain.observed.counters.jvp_calls / 2);
    // the same steps and the same states to the linear tolerance
    assert_eq!(found.result.accepted_steps, plain.accepted_steps);
    assert_eq!(found.result.rejected_steps, plain.rejected_steps);
    let (a, b) = (found.result.observed.y.last(), plain.observed.y.last());
    for (x, y) in a.expect("an end").iter().zip(b.expect("an end")) {
        assert!((x - y).abs() < 1e-8, "{x} {y}");
    }
}

#[test]
fn a_poor_preconditioner_costs_columns_and_no_accuracy() {
    let grid = GridOperator::new(2, 10, 0.3, 4.0);
    let problem = ode_problem(&grid).expect("a problem");
    let y0 = grid.initial_state();
    let plain = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &problem,
        SPAN,
        &y0,
        &linear(),
        &adaptive(1e-5),
        &schedule(SPAN),
        P2,
        false,
    )
    .expect("a run");
    // unrelated to the Jacobian: entries between -2000 and 0
    let wrong: Vec<f64> = (0..grid.n)
        .map(|i| -2000.0 * ((i * 37 % 101) as f64 / 101.0))
        .collect();
    let found = run(&problem, &y0, 1e-5, P2, Diagonal::boxed(wrong).0).expect("a run");
    assert!(found.result.observed.success);
    assert_eq!(found.result.accepted_steps, plain.accepted_steps);
    assert_eq!(found.result.rejected_steps, plain.rejected_steps);
    let columns = plain.observed.counters.linear_iterations;
    assert!(found.result.observed.counters.linear_iterations > columns);
    let (a, b) = (found.result.observed.y.last(), plain.observed.y.last());
    for (x, y) in a.expect("an end").iter().zip(b.expect("an end")) {
        assert!((x - y).abs() < 1e-8, "{x} {y}");
    }
}

#[test]
fn every_stage_meets_the_true_residual_threshold() {
    let grid = GridOperator::new(3, 5, 0.3, 4.0);
    let problem = ode_problem(&grid).expect("a problem");
    let y0 = grid.initial_state();
    let mut work = Rodas5pMfFastWorkspace::new(&problem, &linear()).expect("a workspace");
    work.set_gmres_into(true);
    work.set_stage_solve_policy(P2).expect("a policy");
    let wrong: Vec<f64> = (0..grid.n).map(|i| -(i as f64)).collect();
    work.set_stage_preconditioner(Some(Diagonal::boxed(wrong).0))
        .expect("a preconditioner");
    let (h, gamma) = (1e-3, 0.211_937_563_194_290_14);
    let mut counters = WorkCounters::default();
    work.set_stage_solve_records(true);
    work.attempt(&problem, 0.0, &y0, h, true, None, 1e-8, 1e-5, &mut counters)
        .expect("an attempt");
    let records = work.stage_solve_records().expect("records");
    assert_eq!(records.len(), 8);
    // the first stage: U_1 = h gamma f(y0) + h gamma J U_1, checked from outside the solver
    let mut f0 = vec![0.0; grid.n];
    grid.rhs(&y0, &mut f0);
    let mut product = vec![0.0; grid.n];
    grid.jvp(&y0, work.stage(0), &mut product);
    let (mut residual, mut norm) = (0.0_f64, 0.0_f64);
    for ((u, f), j) in work.stage(0).iter().zip(&f0).zip(&product) {
        residual += (h * gamma * f - (u - h * gamma * j)).powi(2);
        norm += (h * gamma * f).powi(2);
    }
    assert!(
        residual.sqrt() <= 2e-10 * norm.sqrt() + 1e-14,
        "{residual:e} {norm:e}"
    );
    for r in records {
        assert!(r.residual_norm <= r.threshold);
    }
}

#[test]
fn a_refused_preparation_rejects_the_attempt_and_shrinks_the_step() {
    let lambda = vec![-1.0; 4];
    let problem = decay(&lambda);
    // refuse every shift at or below 1000, that is h gamma >= 1e-3
    let (refusing, _) = Diagonal::with_floor(lambda, 1000.0);
    let found = run(&problem, &[1.0; 4], 1e-4, P2, refusing).expect("a run");
    assert!(found.result.observed.success);
    let c = &found.result.observed.counters;
    assert!(c.linear_solve_failures > 0);
    assert_eq!(c.rejected_steps, c.linear_solve_failures);
    let exact = (-0.1_f64).exp();
    for y in found.result.observed.y.last().expect("an end") {
        assert!((y - exact).abs() < 1e-6);
    }
    assert_eq!(found.work.preparations, found.result.attempts as u64);
}

#[test]
fn a_clone_has_its_own_preconditioner_state() {
    let grid = GridOperator::new(2, 6, 0.3, 4.0);
    let problem = ode_problem(&grid).expect("a problem");
    let y0 = grid.initial_state();
    let diagonal: Vec<f64> = (0..grid.n).map(|i| -100.0 - i as f64).collect();
    let mut first = Rodas5pMfFastWorkspace::new(&problem, &linear()).expect("a workspace");
    first.set_gmres_into(true);
    first.set_stage_solve_policy(P2).expect("a policy");
    first
        .set_stage_preconditioner(Some(Diagonal::boxed(diagonal).0))
        .expect("a preconditioner");
    let attempt = |work: &mut Rodas5pMfFastWorkspace, h: f64| {
        let mut c = WorkCounters::default();
        work.attempt(&problem, 0.0, &y0, h, true, None, 1e-8, 1e-5, &mut c)
            .expect("an attempt");
        (work.y_new().to_vec(), c)
    };
    let alone = attempt(&mut first, 1e-3);
    let mut second = first.clone();
    let other = attempt(&mut second, 1e-2);
    let again = attempt(&mut first, 1e-3);
    assert_eq!(alone, again);
    assert_ne!(other.0, again.0);
    assert_eq!(attempt(&mut second, 1e-3), alone);
}

#[test]
fn requests_outside_the_scope_are_refused_before_any_callback() {
    let calls = Arc::new(AtomicU64::new(0));
    let (a, b) = (Arc::clone(&calls), Arc::clone(&calls));
    let problem = OdeProblem::new(
        "uc-p2-counted",
        3,
        Arc::new(move |_t: f64, _y: &[f64], out: &mut [f64]| {
            a.fetch_add(1, Ordering::Relaxed);
            out.fill(0.0);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], _v: &[f64], out: &mut [f64]| {
                b.fetch_add(1, Ordering::Relaxed);
                out.fill(0.0);
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("a problem");
    let diagonal = || Diagonal::boxed(vec![-1.0; 3]).0;
    // the shipped policy, another dimension
    let shipped = MfStageSolvePolicy::Shipped;
    assert!(run(&problem, &[1.0; 3], 1e-4, shipped, diagonal()).is_err());
    let larger = Diagonal::boxed(vec![-1.0; 4]).0;
    assert!(run(&problem, &[1.0; 3], 1e-4, P2, larger).is_err());
    let mut work = Rodas5pMfFastWorkspace::new(&problem, &linear()).expect("a workspace");
    assert!(
        work.set_stage_preconditioner(Some(Diagonal::boxed(vec![-1.0; 2]).0))
            .is_err()
    );
    // an attempt without GMRES-into, under the shipped policy, or with a staged target
    let attempt = |work: &mut Rodas5pMfFastWorkspace| {
        let mut c = WorkCounters::default();
        work.attempt(
            &problem, 0.0, &[1.0; 3], 1e-3, true, None, 1e-8, 1e-5, &mut c,
        )
        .is_err()
    };
    work.set_stage_preconditioner(Some(diagonal()))
        .expect("set");
    work.set_gmres_into(true);
    let before = calls.load(Ordering::Relaxed);
    assert!(attempt(&mut work), "the shipped policy ran");
    work.set_stage_solve_policy(P2).expect("a policy");
    work.set_gmres_into(false);
    assert!(attempt(&mut work), "GMRES-into was off");
    work.set_gmres_into(true);
    work.set_stage_target(StageTargetOptions::new(StageTargetPolicy::DupFix))
        .expect("a target");
    assert!(attempt(&mut work), "a staged target ran");
    assert_eq!(
        calls.load(Ordering::Relaxed),
        before,
        "a refusal entered a callback"
    );
    assert_eq!(before, 0);
    // recycling and warm starts
    let mut warm = linear();
    warm.x0_strategy = rodas5p_core::InitialGuess::Previous;
    let mut work = Rodas5pMfFastWorkspace::new(&problem, &warm).expect("a workspace");
    assert!(work.set_stage_preconditioner(Some(diagonal())).is_err());
    assert!(work.set_stage_preconditioner(None).is_ok());
}
