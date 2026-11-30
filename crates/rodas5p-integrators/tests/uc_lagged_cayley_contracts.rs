//! Contracts of the Cayley relaxation of the lagged-factorization RODAS5P
//! driver (research run `research/unified_combination_referee_20261201`,
//! node UC-C2; theory T1 and T2 there).
//!
//! * `LaggedRelaxation::Unit` is the registered lagged driver bit for bit.
//! * `LaggedRelaxation::Cayley` is refused outside the Richardson solver
//!   without a staleness rule, before any callback.
//! * A `Cayley` run keeps the accounting identities of the lagged driver,
//!   reports its own driver identifier and keeps the RODAS5P stage equations:
//!   the end point agrees with the fast driver's within the lagged driver's
//!   own stage budget.
//!
//! The counts of the preregistered measurement are produced by the example
//! `uc_lagged_relaxation`, not asserted here.

mod b1_problems;

use b1_problems::{
    Case, brusselator_case, config, endpoint_errors, hires_case, robertson_case, schedule,
};
use rodas5p_core::CoreError;
use rodas5p_integrators::{
    LaggedRelaxation, RODAS5P_LAGGED_DRIVER_ID, RODAS5P_LAGGED_RICHARDSON_CAYLEY_DRIVER_ID,
    RODAS5P_LAGGED_RICHARDSON_TRANSPORT_DRIVER_ID, RODAS5P_LAGGED_TRANSPORT_MAX_TERMS,
    Rodas5pLaggedOptions, Rodas5pLaggedResult, StageSolver, StalenessRule,
    integrate_rodas5p_fast_observed, integrate_rodas5p_lagged_observed,
    integrate_rodas5p_lagged_relaxed_observed,
};

#[test]
fn unit_relaxation_is_the_registered_lagged_driver_bit_for_bit() {
    for case in [robertson_case(), hires_case(), brusselator_case()] {
        for rtol in [1.0e-4, 1.0e-6] {
            let adaptive = config(&case, rtol);
            let output = schedule(case.span, 4);
            let registered = integrate_rodas5p_lagged_observed(
                &case.problem,
                case.span,
                &case.y0,
                &adaptive,
                &output,
                Rodas5pLaggedOptions::default(),
            )
            .expect("registered lagged run");
            let unit = integrate_rodas5p_lagged_relaxed_observed(
                &case.problem,
                case.span,
                &case.y0,
                &adaptive,
                &output,
                Rodas5pLaggedOptions::default(),
                LaggedRelaxation::Unit,
            )
            .expect("unit-relaxation run");
            assert_eq!(unit.fast.driver, RODAS5P_LAGGED_DRIVER_ID);
            assert_eq!(unit.fast.observed.t, registered.fast.observed.t);
            for (a, b) in unit.fast.observed.y.iter().zip(&registered.fast.observed.y) {
                for (x, y) in a.iter().zip(b) {
                    assert_eq!(x.to_bits(), y.to_bits(), "{} rtol {rtol}", case.id);
                }
            }
            assert_eq!(
                unit.fast.observed.counters,
                registered.fast.observed.counters
            );
            assert_eq!(unit.fast.attempts, registered.fast.attempts);
            assert_eq!(unit.fast.accepted_steps, registered.fast.accepted_steps);
            assert_eq!(unit.work, registered.work);
        }
    }
}

#[test]
fn cayley_relaxation_is_refused_outside_plain_richardson() {
    let case = hires_case();
    let adaptive = config(&case, 1.0e-6);
    let output = schedule(case.span, 1);
    for options in [
        Rodas5pLaggedOptions {
            stage_solver: StageSolver::Gmres,
            ..Rodas5pLaggedOptions::default()
        },
        Rodas5pLaggedOptions {
            staleness: StalenessRule::Bounded,
            ..Rodas5pLaggedOptions::default()
        },
        Rodas5pLaggedOptions {
            staleness: StalenessRule::Resolvent,
            ..Rodas5pLaggedOptions::default()
        },
    ] {
        let refused = integrate_rodas5p_lagged_relaxed_observed(
            &case.problem,
            case.span,
            &case.y0,
            &adaptive,
            &output,
            options,
            LaggedRelaxation::Cayley,
        );
        assert!(matches!(refused, Err(CoreError::InvalidInput(_))));
        // The same options are accepted without the relaxation.
        integrate_rodas5p_lagged_relaxed_observed(
            &case.problem,
            case.span,
            &case.y0,
            &adaptive,
            &output,
            options,
            LaggedRelaxation::Unit,
        )
        .expect("unit relaxation accepts every stage solver and staleness rule");
    }
}

fn run_relaxed(case: &Case, rtol: f64, relaxation: LaggedRelaxation) -> Rodas5pLaggedResult {
    integrate_rodas5p_lagged_relaxed_observed(
        &case.problem,
        case.span,
        &case.y0,
        &config(case, rtol),
        &schedule(case.span, 1),
        Rodas5pLaggedOptions::default(),
        relaxation,
    )
    .expect("relaxed lagged run")
}

fn run_cayley(case: &Case, rtol: f64) -> Rodas5pLaggedResult {
    run_relaxed(case, rtol, LaggedRelaxation::Cayley)
}

#[test]
fn cayley_run_keeps_the_accounting_identities_and_its_driver_id() {
    for case in [robertson_case(), hires_case(), brusselator_case()] {
        let run = run_cayley(&case, 1.0e-6);
        assert!(run.fast.observed.success, "{}", case.id);
        assert_eq!(run.fast.driver, RODAS5P_LAGGED_RICHARDSON_CAYLEY_DRIVER_ID);
        let c = &run.fast.observed.counters;
        let w = &run.work;
        // Every factorization is a charged refresh with a recorded reason.
        assert_eq!(c.direct_factorizations as u64, w.preconditioner_refreshes);
        assert_eq!(
            w.preconditioner_refreshes,
            w.initial_refreshes + w.forced_refreshes + w.contraction_refreshes + w.budget_refreshes
        );
        // Every stage of every attempt was solved one of the three ways.
        assert_eq!(
            w.exact_stage_solves + w.lagged_stage_solves + w.refreshed_stage_solves,
            8 * run.fast.attempts as u64
        );
        // One product `W x` per Richardson iteration; no GMRES work.
        assert_eq!(w.operator_applications, w.richardson_iterations);
        assert_eq!(w.gmres_iterations, 0);
        assert_eq!(c.direct_solve_calls as u64, w.preconditioner_applications);
        assert!(
            w.lagged_stage_solves > 0,
            "{}: no lagged stage ran",
            case.id
        );
    }
}

#[test]
fn cayley_run_solves_the_rodas5p_stage_equations() {
    // The relaxation changes how W u = c is solved, not the equations: the end
    // point agrees with the fast driver's within a few tolerance units (the
    // lagged driver's stage budget is theta = 0.1 tolerance units per step),
    // with the same accepted steps up to the 5% of the node's gate.
    for case in [hires_case(), brusselator_case()] {
        let adaptive = config(&case, 1.0e-6);
        let output = schedule(case.span, 1);
        let reference = integrate_rodas5p_fast_observed(
            &case.problem,
            case.span,
            &case.y0,
            &config(&case, 1.0e-11),
            &output,
        )
        .expect("reference run");
        let reference_end = reference.observed.y.last().expect("end point");
        let fast =
            integrate_rodas5p_fast_observed(&case.problem, case.span, &case.y0, &adaptive, &output)
                .expect("fast run");
        let cayley = run_cayley(&case, 1.0e-6);
        let (_, fast_error) = endpoint_errors(
            fast.observed.y.last().expect("end point"),
            reference_end,
            &adaptive,
        );
        let (_, cayley_error) = endpoint_errors(
            cayley.fast.observed.y.last().expect("end point"),
            reference_end,
            &adaptive,
        );
        assert!(
            cayley_error <= 1.5 * fast_error.max(1.0),
            "{}: Cayley end-point error {cayley_error} against fast {fast_error} (tolerance units)",
            case.id
        );
        let ratio = cayley.fast.accepted_steps as f64 / fast.accepted_steps as f64;
        assert!(ratio <= 1.05, "{}: accepted-step ratio {ratio}", case.id);
    }
}

#[test]
fn transport_with_no_extra_term_is_the_cayley_relaxation_bit_for_bit() {
    let case = hires_case();
    let cayley = run_cayley(&case, 1.0e-6);
    let zero = run_relaxed(
        &case,
        1.0e-6,
        LaggedRelaxation::CayleyTransport { terms: 0 },
    );
    assert_eq!(zero.fast.driver, RODAS5P_LAGGED_RICHARDSON_CAYLEY_DRIVER_ID);
    assert_eq!(zero.fast.observed.counters, cayley.fast.observed.counters);
    assert_eq!(zero.work, cayley.work);
    for (a, b) in zero.fast.observed.y.iter().zip(&cayley.fast.observed.y) {
        for (x, y) in a.iter().zip(b) {
            assert_eq!(x.to_bits(), y.to_bits());
        }
    }
}

#[test]
fn transport_term_count_is_bounded_and_keeps_the_refusals() {
    let case = hires_case();
    let adaptive = config(&case, 1.0e-6);
    let output = schedule(case.span, 1);
    let too_many = integrate_rodas5p_lagged_relaxed_observed(
        &case.problem,
        case.span,
        &case.y0,
        &adaptive,
        &output,
        Rodas5pLaggedOptions::default(),
        LaggedRelaxation::CayleyTransport {
            terms: RODAS5P_LAGGED_TRANSPORT_MAX_TERMS + 1,
        },
    );
    assert!(matches!(too_many, Err(CoreError::InvalidInput(_))));
    let gmres = integrate_rodas5p_lagged_relaxed_observed(
        &case.problem,
        case.span,
        &case.y0,
        &adaptive,
        &output,
        Rodas5pLaggedOptions {
            stage_solver: StageSolver::Gmres,
            ..Rodas5pLaggedOptions::default()
        },
        LaggedRelaxation::CayleyTransport { terms: 2 },
    );
    assert!(matches!(gmres, Err(CoreError::InvalidInput(_))));
}

#[test]
fn transport_run_charges_every_stored_factor_application() {
    for case in [robertson_case(), hires_case(), brusselator_case()] {
        for terms in [1_u8, 2, RODAS5P_LAGGED_TRANSPORT_MAX_TERMS] {
            let run = run_relaxed(&case, 1.0e-6, LaggedRelaxation::CayleyTransport { terms });
            assert!(run.fast.observed.success, "{} terms {terms}", case.id);
            assert_eq!(
                run.fast.driver,
                RODAS5P_LAGGED_RICHARDSON_TRANSPORT_DRIVER_ID
            );
            let c = &run.fast.observed.counters;
            let w = &run.work;
            assert_eq!(c.direct_solve_calls as u64, w.preconditioner_applications);
            assert_eq!(c.direct_factorizations as u64, w.preconditioner_refreshes);
            assert_eq!(w.operator_applications, w.richardson_iterations);
            assert_eq!(
                w.exact_stage_solves + w.lagged_stage_solves + w.refreshed_stage_solves,
                8 * run.fast.attempts as u64
            );
            // A transported application costs more than one stored-factor solve, so
            // there are more of them than preconditioner uses (one per direct stage,
            // one start and one per iteration on a lagged stage).
            let uses = w.exact_stage_solves
                + w.refreshed_stage_solves
                + (w.lagged_stage_solves + w.refreshed_stage_solves)
                + w.richardson_iterations;
            assert!(w.preconditioner_applications > uses);
        }
    }
}

#[test]
fn transport_run_solves_the_rodas5p_stage_equations() {
    for case in [hires_case(), brusselator_case()] {
        let adaptive = config(&case, 1.0e-6);
        let output = schedule(case.span, 1);
        let reference = integrate_rodas5p_fast_observed(
            &case.problem,
            case.span,
            &case.y0,
            &config(&case, 1.0e-11),
            &output,
        )
        .expect("reference run");
        let reference_end = reference.observed.y.last().expect("end point");
        let fast =
            integrate_rodas5p_fast_observed(&case.problem, case.span, &case.y0, &adaptive, &output)
                .expect("fast run");
        let (_, fast_error) = endpoint_errors(
            fast.observed.y.last().expect("end point"),
            reference_end,
            &adaptive,
        );
        for terms in [1_u8, 2] {
            let run = run_relaxed(&case, 1.0e-6, LaggedRelaxation::CayleyTransport { terms });
            let (_, error) = endpoint_errors(
                run.fast.observed.y.last().expect("end point"),
                reference_end,
                &adaptive,
            );
            assert!(
                error <= 1.5 * fast_error.max(1.0),
                "{} terms {terms}: end-point error {error} against fast {fast_error}",
                case.id
            );
            let ratio = run.fast.accepted_steps as f64 / fast.accepted_steps as f64;
            assert!(
                ratio <= 1.05,
                "{} terms {terms}: step ratio {ratio}",
                case.id
            );
        }
    }
}

/// Node UC-C3 as a regression test: with two extra transport terms the lagged driver meets
/// the three criteria of B1's kill gate on its two gate cases, and the registered driver
/// still fails the first one (counts are deterministic).
#[test]
fn transport_meets_the_count_criteria_of_the_b1_gate_on_its_gate_cases() {
    for case in [hires_case(), brusselator_case()] {
        let adaptive = config(&case, 1.0e-6);
        let output = schedule(case.span, 1);
        let reference = integrate_rodas5p_fast_observed(
            &case.problem,
            case.span,
            &case.y0,
            &config(&case, 1.0e-11),
            &output,
        )
        .expect("reference run");
        let reference_end = reference.observed.y.last().expect("end point");
        let fast =
            integrate_rodas5p_fast_observed(&case.problem, case.span, &case.y0, &adaptive, &output)
                .expect("fast run");
        let (_, fast_error) = endpoint_errors(
            fast.observed.y.last().expect("end point"),
            reference_end,
            &adaptive,
        );
        let per_step = |run: &Rodas5pLaggedResult| {
            run.fast.observed.counters.direct_factorizations as f64 / run.fast.accepted_steps as f64
        };
        let transport = run_relaxed(
            &case,
            1.0e-6,
            LaggedRelaxation::CayleyTransport { terms: 2 },
        );
        let (_, error) = endpoint_errors(
            transport.fast.observed.y.last().expect("end point"),
            reference_end,
            &adaptive,
        );
        assert!(
            per_step(&transport) <= 0.4,
            "{}: {} factorizations per accepted step",
            case.id,
            per_step(&transport)
        );
        assert!(transport.fast.accepted_steps as f64 <= 1.05 * fast.accepted_steps as f64);
        assert!(
            error <= 1.5 * fast_error,
            "{}: end-point error {error} against fast {fast_error}",
            case.id
        );
        let unit = run_relaxed(&case, 1.0e-6, LaggedRelaxation::Unit);
        assert!(per_step(&unit) > 0.4, "{}: {}", case.id, per_step(&unit));
    }
}
