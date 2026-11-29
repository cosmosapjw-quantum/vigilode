use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
use vigilode::{Atol, DerivativeFallback, Jacobian, Options, Problem, ProblemRegime};
fn opts() -> Options {
    Options {
        rtol: 1e-7,
        atol: Atol::Scalar(1e-10),
        h0: 0.001,
        max_steps: 20000,
        ..Default::default()
    }
}
#[test]
fn small_stiff_supplied_direct_without_jvp() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let p = Problem::new(1, |_, y, z| {
        z[0] = -1000. * y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(move |_, _, a| {
        c.fetch_add(1, Ordering::Relaxed);
        a[0] = -1000.;
        Ok(())
    }))
    .autonomous();
    let r = ReleaseEndpoint::solve(
        &p,
        (0., 1.),
        &[1.],
        &opts(),
        EndpointPolicy {
            derivatives: DerivativeFallback::ProvidedOnly,
            regime: ProblemRegime::Stiff,
            ..Default::default()
        },
    )
    .unwrap();
    let EndpointOutcome::Implicit(s) = r else {
        panic!("authorized stiff direct route missing")
    };
    assert!(s.is_success());
    assert!(s.final_state().unwrap()[0].abs() < 1e-8);
    assert!(calls.load(Ordering::Relaxed) > 0);
    assert_eq!(s.stats.counters.jvp_calls, 0);
}
#[test]
fn forbidden_derivatives_never_enter_provider() {
    let p = Problem::new(1, |_, y, z| {
        z[0] = -y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(|_, _, _| panic!("forbidden Jacobian")))
    .autonomous();
    let r =
        ReleaseEndpoint::solve(&p, (0., 1.), &[1.], &opts(), EndpointPolicy::default()).unwrap();
    let EndpointOutcome::Explicit(s) = r else {
        panic!("forbidden derivatives route")
    };
    assert!(s.success);
    assert_eq!(s.stats.counters.jvp_calls, 0);
}

#[test]
fn no_replay_permission_uses_direct_and_dense_cap_refuses_before_callback() {
    let n = 12;
    let p = Problem::new(n, |_, y, z| {
        for (i, v) in y.iter().enumerate() {
            z[i] = -10. * v;
        }
        Ok(())
    })
    .jacobian(Jacobian::banded(0, 0, |_, _, z| {
        z.fill(-10.);
        Ok(())
    }))
    .autonomous();
    let policy = EndpointPolicy {
        derivatives: DerivativeFallback::ProvidedOnly,
        ..Default::default()
    };
    let r = ReleaseEndpoint::solve(&p, (0., 1.), &vec![1.; n], &opts(), policy).unwrap();
    let EndpointOutcome::Implicit(s) = r else {
        panic!("replay not authorized")
    };
    assert!(s.is_success());
    let p = Problem::new(n, |_, _, _| panic!("dense cap entered RHS"))
        .jacobian(Jacobian::dense(|_, _, _| {
            panic!("dense cap entered derivative")
        }))
        .autonomous();
    assert!(
        ReleaseEndpoint::solve(
            &p,
            (0., 1.),
            &vec![1.; n],
            &opts(),
            EndpointPolicy {
                max_dense_dimension: 8,
                ..policy
            }
        )
        .is_err()
    );
}
#[test]
fn authorized_adaptive_fatal_does_not_retry_other_method() {
    use vigilode::CallbackError;
    let n = 12;
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let p = Problem::new(n, move |_, _, _| {
        c.fetch_add(1, Ordering::Relaxed);
        Err(CallbackError::Fatal("stop".into()))
    })
    .jacobian(Jacobian::banded(0, 0, |_, _, _| {
        panic!("fatal stop invoked derivative")
    }))
    .autonomous();
    let r = ReleaseEndpoint::solve(
        &p,
        (0., 1.),
        &vec![1.; n],
        &opts(),
        EndpointPolicy {
            derivatives: DerivativeFallback::ProvidedOnly,
            replay_safe_callbacks: true,
            ..Default::default()
        },
    )
    .unwrap();
    let EndpointOutcome::Adaptive(s) = r else {
        panic!("adaptive route")
    };
    assert!(!s.success);
    assert_eq!(s.final_time, 0.);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(s.stats.accounting_complete);
}
