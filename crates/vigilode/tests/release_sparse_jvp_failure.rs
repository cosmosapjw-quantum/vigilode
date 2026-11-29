use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use vigilode::coloring::SparsityPattern;
use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
use vigilode::{
    Atol, Callback, CallbackError, DerivativeFallback, FailureReason, Jacobian, Options, Problem,
    ProblemRegime, Status, StopReason,
};

fn run(fail: u64, recover: bool, malformed: bool) {
    let n = 9usize;
    let c = Arc::new(AtomicU64::new(0));
    let r = Arc::new(AtomicU64::new(0));
    let j = c.clone();
    let rr = r.clone();
    let rows: Vec<Vec<usize>> = (0..n)
        .map(|i| (i.saturating_sub(1)..=(i + 1).min(n - 1)).collect())
        .collect();
    let pattern = SparsityPattern::from_rows(n, &rows).unwrap();
    let p = Problem::new(n, move |_, y, z| {
        rr.fetch_add(1, Ordering::Relaxed);
        for i in 0..n {
            z[i] = y.get(i.wrapping_sub(1)).copied().unwrap_or(0.) - 20. * y[i]
                + y.get(i + 1).copied().unwrap_or(0.);
        }
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_, _, v, z| {
        let k = j.fetch_add(1, Ordering::Relaxed) + 1;
        assert!(k <= fail, "callback entered after terminal failure");
        if recover && k == 2 {
            return Err(CallbackError::Recoverable("test retry".into()));
        }
        if k == fail {
            if malformed {
                z[0] = 1.;
                return Ok(());
            }
            return Err(CallbackError::Fatal("stop during color".into()));
        }
        for i in 0..n {
            z[i] = v.get(i.wrapping_sub(1)).copied().unwrap_or(0.) - 20. * v[i]
                + v.get(i + 1).copied().unwrap_or(0.);
        }
        Ok(())
    }))
    .autonomous();
    let o = Options {
        rtol: 1e-7,
        atol: Atol::Scalar(1e-10),
        h0: 1e-3,
        max_steps: 10000,
        ..Default::default()
    };
    let policy = EndpointPolicy {
        derivatives: DerivativeFallback::ProvidedOnly,
        regime: ProblemRegime::Stiff,
        ..Default::default()
    };
    let EndpointOutcome::Implicit(s) =
        ReleaseEndpoint::solve(&p, (0., 1.), &[1.; 9], &o, policy).unwrap()
    else {
        panic!("wrong route")
    };
    assert!(matches!(
        s.status,
        Status::Failed(FailureReason::CallbackFailed {
            callback: Callback::Jvp,
            ..
        })
    ));
    assert_eq!(
        s.stats.stop.as_ref().unwrap().reason,
        StopReason::FatalCallback
    );
    assert_eq!(s.stats.callbacks.fatal_errors, 1);
    assert_eq!(s.stats.callbacks.recoverable_errors, u64::from(recover));
    assert_eq!(s.stats.callbacks.short_circuited_calls, 0);
    assert_eq!(s.stats.counters.rhs_calls, r.load(Ordering::Relaxed));
    assert_eq!(c.load(Ordering::Relaxed), fail);
    assert_eq!(
        s.stats.counters.jvp_vectors, fail,
        "interrupted compressed build must count actual entered JVP vectors"
    );
    assert_eq!(
        s.stats.attempts,
        s.stats.accepted_steps + s.stats.rejected_steps
    );
    if fail >= 10 {
        assert!(s.stats.accepted_steps > 0);
    }
    assert!(s.t.last().unwrap() < &1.);
    assert!(s.final_state().unwrap().iter().all(|x| x.is_finite()));
}
#[test]
fn each_interrupted_color_counts_actual_jvp_entries() {
    for fail in [1, 2, 3, 10, 11, 12] {
        run(fail, false, false);
    }
}
#[test]
fn recoverable_color_then_fatal_is_charged() {
    run(5, true, false);
}
#[test]
fn malformed_color_is_terminal_and_charged() {
    run(2, false, true);
}
