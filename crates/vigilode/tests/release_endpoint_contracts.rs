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
