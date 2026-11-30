use rodas5p_core::{
    CoreError, DenseMatrix, LinearMethod, LinearSolverConfig, PreconditionerKind, WorkCounters,
    directed::Interval,
    error_scale, load_rodas5p_coefficients,
    residual_gain::{
        AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
    },
    step_error_wrms,
};
use rodas5p_integrators::{
    AdaptiveControllerState, AdaptiveStepConfig, ControllerKind, OdeProblem, OutputSchedule,
    adaptive_next_step_after_attempt,
    frg_attempt::{ArithmeticSemantics, AttemptContext, AttemptIdentity},
    frg_guard::*,
    frg_stage_enclosure::{AnalyticProblem, BetaMode, StageVector},
    integrate_sequential_matrix_free_adaptive_observed, scalar_linear_problem,
};
use std::sync::Arc;

fn box_(lo: f64, hi: f64) -> Interval {
    Interval::new(lo, hi).unwrap()
}
fn p(x: f64) -> Interval {
    box_(x, x)
}
fn scalar(y: f64, e: f64, ybox: Interval, ebox: Interval, a: f64, r: f64) -> GuardResult {
    let sc = error_scale(&[0.], &[y], &[a], r).unwrap();
    let norm = step_error_wrms(&[e], &sc).unwrap();
    evaluate_boxes(
        &[0.],
        &[y],
        &[e],
        norm.is_finite() && norm <= 1.,
        &[a],
        r,
        &[ybox],
        &[ebox],
        &[ybox],
        &[ebox],
    )
    .unwrap()
}
#[test]
fn endpoint_scale_can_reverse_acceptance_without_embedded_change() {
    let out = scalar(2., 0.9, p(1.5), p(0.9), 0., 0.5);
    assert!(out.observed_accept);
    assert_eq!(out.verdict, Verdict::Different);
    assert!(out.ieee_replay.lo > 1.);
    let b = out.positive.unwrap();
    assert_eq!(b.kappa_s, 0.25);
    assert_eq!(b.rho, 0.);
    assert!(b.guard_radius.unwrap() >= 0.3);
    println!("N04_COUNTEREXAMPLE {out:?}");
}
#[test]
fn nextafter_ties_and_strict_sides_match_the_actual_norm() {
    for (e, accept) in [
        (1f64.next_down(), true),
        (1., true),
        (1f64.next_up(), false),
    ] {
        let v = scalar(0., e, p(0.), p(e), 1., 0.);
        assert_eq!(v.ieee_replay, NormRange { lo: e, hi: e });
        assert_eq!(v.observed_accept, accept);
        assert_eq!(
            v.verdict,
            if accept {
                Verdict::PreservedAccept
            } else {
                Verdict::PreservedReject
            }
        );
    }
}
#[test]
fn overlap_and_relative_scale_breakdown_do_not_certify() {
    assert_eq!(
        scalar(1., 0.9, p(1.), box_(0.8, 1.1), 1., 0.).verdict,
        Verdict::Overlap
    );
    let wide = scalar(1., 0.1, box_(0., 3.), p(0.1), 0., 1.);
    assert!(wide.positive.unwrap().guard_radius.is_none());
    assert_eq!(wide.verdict, Verdict::Overlap);
}
#[test]
fn zero_scale_uses_exact_zero_and_nonzero_constraints() {
    assert_eq!(
        scalar(0., 0., p(0.), p(0.), 0., 1.).verdict,
        Verdict::PreservedAccept
    );
    let bad = scalar(0., 1e-300, p(0.), p(1e-300), 0., 1.);
    assert_eq!(bad.ieee_replay.lo, f64::INFINITY);
    assert_eq!(bad.verdict, Verdict::PreservedReject);
    assert_eq!(
        scalar(0., 0., p(0.), box_(-1e-300, 1e-300), 0., 1.).verdict,
        Verdict::Overlap
    );
    assert_eq!(step_error_wrms(&[f64::NAN], &[0.]).unwrap(), f64::INFINITY);
    assert!(!actual_accepts(true, 1., &[f64::NAN]));
    assert!(!actual_accepts(false, 0., &[0.]));
    assert!(!actual_accepts(true, f64::NAN, &[0.]));
}
#[test]
fn box_encloses_independently_recomputed_corner_norms() {
    let (y0, yh, eh) = ([0.5, -2.], [1., -1.], [0.25, -0.3]);
    let y = [box_(0.75, 1.25), box_(-1.5, -0.5)];
    let e = [box_(0.2, 0.3), box_(-0.35, -0.25)];
    let a = [0.125, 0.25];
    let r = 0.25;
    let result = evaluate_boxes(&y0, &yh, &eh, true, &a, r, &y, &e, &y, &e).unwrap();
    for x0 in [y[0].lo, y[0].hi] {
        for x1 in [y[1].lo, y[1].hi] {
            for z0 in [e[0].lo, e[0].hi] {
                for z1 in [e[1].lo, e[1].hi] {
                    let s = error_scale(&y0, &[x0, x1], &a, r).unwrap();
                    let v = step_error_wrms(&[z0, z1], &s).unwrap();
                    assert!(result.ieee_replay.lo <= v && v <= result.ieee_replay.hi);
                }
            }
        }
    }
    assert_eq!(result.verdict, Verdict::PreservedAccept);
    println!("N04_VECTOR {result:?}");
}
#[test]
fn invalid_scale_and_unbound_report_are_not_promoted() {
    assert!(
        evaluate_boxes(
            &[0.],
            &[1.],
            &[0.],
            false,
            &[1.],
            0.,
            &[p(1.)],
            &[p(0.)],
            &[p(1.)],
            &[p(0.)]
        )
        .is_err()
    );
    assert!(
        evaluate_boxes(
            &[0.],
            &[1.],
            &[0.],
            true,
            &[-1.],
            0.,
            &[p(1.)],
            &[p(0.)],
            &[p(1.)],
            &[p(0.)]
        )
        .is_err()
    );
    assert!(
        evaluate_boxes(
            &[0.],
            &[1.],
            &[0.],
            true,
            &[0.],
            2.,
            &[p(f64::MAX)],
            &[p(0.)],
            &[p(f64::MAX)],
            &[p(0.)]
        )
        .is_err()
    );
    let mut invalid = p(0.);
    invalid.hi = f64::NAN;
    assert!(
        evaluate_boxes(
            &[0.],
            &[1.],
            &[0.],
            true,
            &[1.],
            0.,
            &[invalid],
            &[p(0.)],
            &[p(1.)],
            &[p(0.)]
        )
        .is_err()
    );
}
fn linear(method: LinearMethod) -> LinearSolverConfig {
    LinearSolverConfig {
        method,
        restart: 2,
        maxiter: 8,
        inner_m: 2,
        outer_k: 2,
        preconditioner: PreconditionerKind::None,
        ..Default::default()
    }
}
fn adaptive() -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        atol: 1e-10,
        rtol: 1e-7,
        initial_step: 0.5,
        max_step: 0.5,
        max_attempts: 32,
        controller: ControllerKind::Pi,
        ..Default::default()
    }
}
#[test]
fn pi_history_changes_next_h_at_same_error_and_trial() {
    let c = adaptive();
    let mut a = AdaptiveControllerState::default();
    let mut b = a.clone();
    a.record_acceptance(0.01).unwrap();
    b.record_acceptance(0.9).unwrap();
    let ha = adaptive_next_step_after_attempt(&mut a, &c, 0.1, 0.1, 0.5, 5, true, false).unwrap();
    let hb = adaptive_next_step_after_attempt(&mut b, &c, 0.1, 0.1, 0.5, 5, true, false).unwrap();
    assert!(ha < hb);
    assert_eq!(a.previous_accepted_error(), b.previous_accepted_error());
    println!("N04_PI_HISTORY next_h={ha:?} vs {hb:?}");
}
#[test]
fn clipping_and_rejection_priority_use_actual_controller() {
    let c = adaptive();
    let mut a = AdaptiveControllerState::default();
    a.record_acceptance(0.4).unwrap();
    let next = adaptive_next_step_after_attempt(&mut a, &c, 0.4, 0.1, 0.9, 5, true, true).unwrap();
    assert_eq!(next, 0.4);
    assert_eq!(a.previous_accepted_error(), Some(0.4));
    let next = adaptive_next_step_after_attempt(&mut a, &c, 0.4, 0.1, 2., 5, false, true).unwrap();
    assert!(next < 0.1);
    assert_eq!(a.last_rejected_trial(), Some(0.1));
    assert_eq!(a.previous_accepted_error(), Some(0.4));
    let next =
        adaptive_next_step_after_attempt(&mut a, &c, 0.4, 0.1, f64::INFINITY, 5, false, true)
            .unwrap();
    assert_eq!(next, 0.1 * c.min_factor);
}
#[test]
fn real_trace_matches_baseline_and_rejected_work_is_retained() {
    let (problem, y) = scalar_linear_problem(-10., 1.);
    let c = adaptive();
    let lin = linear(LinearMethod::Lgmres);
    let schedule = OutputSchedule::new(vec![0., 0.25, 0.5]).unwrap();
    let baseline = integrate_sequential_matrix_free_adaptive_observed(
        &problem,
        (0., 0.5),
        &y,
        &lin,
        &c,
        &schedule,
    )
    .unwrap();
    let mut trace = AttemptTrace::new(32).unwrap();
    let result =
        integrate_traced(&problem, (0., 0.5), &y, &lin, &c, &schedule, &mut trace).unwrap();
    assert_eq!(baseline.observed.t, result.observed.t);
    assert_eq!(baseline.observed.y, result.observed.y);
    assert_eq!(baseline.observed.counters, result.observed.counters);
    assert_eq!(baseline.diagnostics, result.diagnostics);
    assert_eq!(trace.omitted(), 0);
    assert_eq!(trace.records().len(), result.diagnostics.attempts);
    assert!(trace.records().iter().any(|r| r.accepted == Some(false)));
    assert!(trace.records().iter().any(|r| r.accepted == Some(true)));
    let mut rejected = 0;
    let mut rejected_work = WorkCounters::default();
    for (idx, r) in trace.records().iter().enumerate() {
        let after = r.after.as_ref().unwrap();
        assert!(!r.terminal);
        if idx > 0 {
            assert_eq!(trace.records()[idx - 1].after.as_ref().unwrap(), &r.before);
        }
        let mut replay = r.before.controller.clone();
        let err = r.report.as_ref().map_or(f64::INFINITY, |r| r.error_norm);
        let next = adaptive_next_step_after_attempt(
            &mut replay,
            &c,
            r.requested_h,
            r.trial_h,
            err,
            5,
            r.accepted.unwrap(),
            r.clipped,
        )
        .unwrap();
        assert_eq!(next.to_bits(), after.h.to_bits());
        assert_eq!(replay, after.controller);
        let w = after.work.delta(r.before.work);
        if r.accepted == Some(false) {
            rejected += 1;
            rejected_work.accumulate(w);
            assert_eq!(r.before.y, after.y);
            assert_eq!(r.before.t, after.t);
            assert_eq!(r.before.recycle, after.recycle);
            assert_eq!(r.before.output_cursor, after.output_cursor);
            assert_eq!(r.before.internal_steps, after.internal_steps);
            assert_eq!(after.controller.last_rejected_trial(), Some(r.trial_h));
            assert_eq!(w.rejected_steps, 1);
        }
    }
    assert!(rejected_work.rhs_calls > 0);
    assert!(rejected_work.linear_solves > 0);
    assert_eq!(
        trace.records().last().unwrap().after.as_ref().unwrap().work,
        result.observed.counters
    );
    println!(
        "N04_TRACE attempts={} rejected={} accepted={} rejected_work={:?} final_work={:?}",
        trace.records().len(),
        rejected,
        result.diagnostics.accepted_macro_steps,
        rejected_work,
        result.observed.counters
    );
}
#[test]
fn recoverable_and_terminal_callback_failure_keep_distinct_receipts() {
    for recoverable in [true, false] {
        let problem = OdeProblem::new(
            "failure",
            1,
            Arc::new(move |_, _, _| {
                Err(if recoverable {
                    CoreError::NonFinite("fixture".into())
                } else {
                    CoreError::InvalidInput("fixture".into())
                })
            }),
            None,
            None,
            Some(Arc::new(|_, _, _, out| {
                out[0] = 0.;
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let mut c = adaptive();
        c.max_attempts = 2;
        let lin = linear(LinearMethod::Gmres);
        let out = OutputSchedule::new(vec![0., 0.5]).unwrap();
        let mut tr = AttemptTrace::new(2).unwrap();
        let result = integrate_traced(&problem, (0., 0.5), &[1.], &lin, &c, &out, &mut tr).unwrap();
        assert!(!result.observed.success);
        assert!(!tr.records().is_empty());
        let row = &tr.records()[0];
        let after = row.after.as_ref().unwrap();
        assert_eq!(row.before.t, after.t);
        assert_eq!(row.before.y, after.y);
        assert!(after.work.delta(row.before.work).rhs_calls > 0);
        assert_eq!(row.terminal, !recoverable);
        if recoverable {
            assert_eq!(row.accepted, Some(false));
            assert!(row.failure.is_some());
        } else {
            assert!(row.accepted.is_none());
        }
    }
}
#[test]
fn trace_cap_and_epoch_presence_do_not_add_callback_reads() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (p0, y) = scalar_linear_problem(-10., 1.);
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let p0 = p0.with_model_epoch(Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        1
    }));
    let mut c = adaptive();
    c.max_attempts = 2;
    let lin = linear(LinearMethod::Gmres);
    let out = OutputSchedule::new(vec![0., 0.5]).unwrap();
    let base =
        integrate_sequential_matrix_free_adaptive_observed(&p0, (0., 0.5), &y, &lin, &c, &out)
            .unwrap();
    let n = calls.swap(0, Ordering::SeqCst);
    let mut tr = AttemptTrace::new(1).unwrap();
    let actual = integrate_traced(&p0, (0., 0.5), &y, &lin, &c, &out, &mut tr).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), n);
    assert_eq!(actual.observed.counters, base.observed.counters);
    assert!(tr.run().unwrap().epoch_declared);
    assert_eq!(
        tr.records().len() + tr.omitted(),
        actual.diagnostics.attempts
    );
    assert!(integrate_traced(&p0, (0., 0.5), &y, &lin, &c, &out, &mut tr).is_err());
}
#[test]
fn n03_bound_consumed_with_actual_candidate_and_readout_identity() {
    let (problem, y) = scalar_linear_problem(-2., 1.);
    let lin = linear(LinearMethod::Gmres);
    let mut w = WorkCounters::default();
    let h = 0.125;
    let atol = 1e-6;
    let rtol = 1e-3;
    let step = rodas5p_integrators::sequential_matrix_free_step_with_inner_forcing(
        &problem, 0., &y, h, &lin, None, atol, rtol, false, &mut w,
    )
    .unwrap()
    .step;
    let c = load_rodas5p_coefficients().unwrap();
    let m = FrozenMetric::new(&[1.]).unwrap();
    let target = LinearTargetId::shifted(
        &[vec![-2.]],
        h,
        c.gamma,
        m,
        None,
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)]),
    )
    .unwrap();
    let witness = ResidualGainWitness::new(target.clone()).unwrap();
    let id = AttemptIdentity {
        source: [4; 32],
        run: 1,
        attempt: 1,
        model: 1,
        mass: 1,
        state_space: 1,
        equation_space: 1,
        callback_domain: 1,
        epoch: None,
    };
    let ctx = AttemptContext::bind(
        id,
        &target,
        &c,
        &m,
        0.,
        h,
        &y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap();
    let j = DenseMatrix::from_vec_rows(vec![vec![-2.]]).unwrap();
    let model = AnalyticProblem::affine(&ctx, &j, &j, &[0.]).unwrap();
    let stages: Vec<StageVector> = step
        .stages
        .iter()
        .map(|v| {
            let mut x = [0.; 8];
            x[0] = v[0];
            x
        })
        .collect();
    let enclosure = model
        .enclose(&ctx, &stages, &witness, BetaMode::DirectBlock)
        .unwrap();
    let guard = certify(&enclosure, &ctx, &step, atol, rtol).unwrap();
    assert_eq!(guard.observed_error.to_bits(), step.error_norm.to_bits());
    assert_eq!(guard.verdict, Verdict::PreservedAccept);
    assert!(guard.ieee_replay.lo <= step.error_norm && step.error_norm <= guard.ieee_replay.hi);
    let mut bad = step.clone();
    bad.error_vector[0] = bad.error_vector[0].next_up();
    assert_eq!(
        certify(&enclosure, &ctx, &bad, atol, rtol).unwrap_err(),
        GuardError::ReadoutMismatch
    );
    let mut bad = step.clone();
    bad.stages[0][0] = bad.stages[0][0].next_up();
    assert_eq!(
        certify(&enclosure, &ctx, &bad, atol, rtol).unwrap_err(),
        GuardError::ReadoutMismatch
    );
    println!("N04_BOUND_ACTUAL {:?}", guard.result());
}

#[test]
fn selected_clipping_predicates_have_explicit_overlap_and_equality() {
    use SelectedAction::*;
    let pt = |x| NormRange { lo: x, hi: x };
    assert_eq!(
        conditional_action_range(true, true, 0.4, 0.1, pt(0.9)),
        Some(AcceptSliver)
    );
    assert_eq!(
        conditional_action_range(true, true, 1., 0.5, pt(0.03125)),
        Some(AcceptInformativeRestore)
    );
    assert_eq!(
        conditional_action_range(true, true, 1., 0.5, pt(0.03125_f64.next_up())),
        Some(AcceptInformativeLower)
    );
    assert_eq!(
        conditional_action_range(
            true,
            true,
            1.,
            0.5,
            NormRange {
                lo: 0.03125,
                hi: 0.032
            }
        ),
        None
    );
    assert_eq!(
        conditional_action_range(
            false,
            true,
            1.,
            0.5,
            NormRange {
                lo: 1.1,
                hi: f64::INFINITY
            }
        ),
        None
    );
    assert_eq!(
        conditional_action_range(false, true, 1., 0.5, pt(f64::INFINITY)),
        Some(RejectNonfinite)
    );
}
#[test]
fn bound_evidence_is_linked_to_a_live_trace_but_not_to_future_grid() {
    let (problem, y) = scalar_linear_problem(-2., 1.);
    let lin = linear(LinearMethod::Gmres);
    let c = AdaptiveStepConfig {
        initial_step: 0.125,
        max_step: 0.125,
        max_attempts: 1,
        atol: 1e-6,
        rtol: 1e-3,
        ..Default::default()
    };
    let schedule = OutputSchedule::new(vec![0., 0.125]).unwrap();
    let mut trace = AttemptTrace::new(1).unwrap();
    let out = integrate_traced(&problem, (0., 0.125), &y, &lin, &c, &schedule, &mut trace).unwrap();
    assert!(out.observed.success);
    let row = &trace.records()[0];
    let step = row.report.as_ref().unwrap();
    let tableau = load_rodas5p_coefficients().unwrap();
    let metric = FrozenMetric::new(&[1.]).unwrap();
    let target = LinearTargetId::shifted(
        &[vec![-2.]],
        step.h,
        tableau.gamma,
        metric,
        None,
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)]),
    )
    .unwrap();
    let witness = ResidualGainWitness::new(target.clone()).unwrap();
    let id = AttemptIdentity {
        source: [5; 32],
        run: 1,
        attempt: 1,
        model: 1,
        mass: 1,
        state_space: 1,
        equation_space: 1,
        callback_domain: 1,
        epoch: None,
    };
    let ctx = AttemptContext::bind(
        id,
        &target,
        &tableau,
        &metric,
        step.t_old,
        step.h,
        &step.y_old,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap();
    let j = DenseMatrix::from_vec_rows(vec![vec![-2.]]).unwrap();
    let model = AnalyticProblem::affine(&ctx, &j, &j, &[0.]).unwrap();
    let stages: Vec<StageVector> = step
        .stages
        .iter()
        .map(|v| {
            let mut x = [0.; 8];
            x[0] = v[0];
            x
        })
        .collect();
    let enclosure = model
        .enclose(&ctx, &stages, &witness, BetaMode::DirectBlock)
        .unwrap();
    let guard = certify(&enclosure, &ctx, step, c.atol, c.rtol).unwrap();
    let selected = selected_action(&guard, &trace, 0).unwrap();
    assert!(selected.preserved);
    assert!(selected.next_h_if_same_inputs.is_none());
    let copied = step.clone();
    let unbound = certify(&enclosure, &ctx, &copied, c.atol, c.rtol).unwrap();
    assert_eq!(
        selected_action(&unbound, &trace, 0),
        Err(GuardError::ReportMismatch)
    );
    println!("N04_SELECTED {:?}", selected);
}
