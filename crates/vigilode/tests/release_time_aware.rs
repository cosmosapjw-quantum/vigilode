use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
use vigilode::{Atol, DerivativeFallback, Jacobian, Options, Problem, ProblemRegime};

#[test]
fn declared_time_derivative_and_exact_nonautonomous_solution() {
    for a in [1., 100., 1000.] {
        let counts = Arc::new(AtomicU64::new(0));
        let c = counts.clone();
        let p = Problem::new(1, move |t, y, z| {
            z[0] = -a * y[0] + t.sin();
            Ok(())
        })
        .jacobian(Jacobian::dense(move |_, _, z| {
            z[0] = -a;
            Ok(())
        }))
        .time_derivative(move |t, _, z| {
            c.fetch_add(1, Ordering::Relaxed);
            z[0] = t.cos();
            Ok(())
        });
        let exact = |t: f64| ((-a * t).exp() * (a * a + 2.) + a * t.sin() - t.cos()) / (a * a + 1.);
        let policy = EndpointPolicy {
            derivatives: DerivativeFallback::ProvidedOnly,
            regime: ProblemRegime::Stiff,
            ..Default::default()
        };
        let mut errors = vec![];
        for tol in [1e-4, 1e-6, 1e-8] {
            let o = Options {
                rtol: tol,
                atol: Atol::Scalar(tol * 1e-3),
                h0: 0.001,
                max_steps: 10000,
                ..Default::default()
            };
            let EndpointOutcome::Implicit(r) =
                ReleaseEndpoint::solve(&p, (0., 1.), &[1.], &o, policy).unwrap()
            else {
                panic!("direct expected")
            };
            assert!(r.is_success());
            assert_eq!(r.t.last(), Some(&1.));
            let e = (r.final_state().unwrap()[0] - exact(1.)).abs();
            assert!(e.is_finite());
            errors.push(e);
            assert_eq!(r.stats.counters.jvp_calls, 0);
        }
        assert!(errors[2] < 1e-7, "a={a} errors={errors:?}");
        assert!(counts.load(Ordering::Relaxed) > 0);
        println!("TIME_AWARE a={a} errors={errors:?}");
    }
}
