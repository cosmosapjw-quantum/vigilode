//! Minimal supported endpoint usage. This is not a benchmark or a global certificate.
use std::sync::Arc;
use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
use vigilode::release_mol::{MolEndpointOutcome, MolEndpointRoute, MolEndpointSource};
use vigilode::spatial::mol::{Boundary, CartesianGrid, CartesianLaplacian};
use vigilode::{Atol, DerivativeFallback, Jacobian, Options, Problem, ProblemRegime};

fn main() {
    let o = Options {
        rtol: 1e-7,
        atol: Atol::Scalar(1e-10),
        h0: 0.01,
        ..Default::default()
    };
    let p = Problem::new(1, |_, y, z| {
        z[0] = -y[0];
        Ok(())
    })
    .autonomous();
    let EndpointOutcome::Explicit(r) =
        ReleaseEndpoint::solve(&p, (0., 1.), &[1.], &o, EndpointPolicy::default()).unwrap()
    else {
        panic!("unexpected route")
    };
    assert!(r.success);
    assert!((r.final_state[0] - (-1_f64).exp()).abs() < 1e-6);
    let p = Problem::new(1, |_, y, z| {
        z[0] = -100. * y[0];
        Ok(())
    })
    .jacobian(Jacobian::banded(0, 0, |_, _, z| {
        z[0] = -100.;
        Ok(())
    }))
    .autonomous();
    let policy = EndpointPolicy {
        derivatives: DerivativeFallback::ProvidedOnly,
        regime: ProblemRegime::Stiff,
        ..Default::default()
    };
    let EndpointOutcome::Implicit(r) =
        ReleaseEndpoint::solve(&p, (0., 0.1), &[1.], &o, policy).unwrap()
    else {
        panic!("unexpected route")
    };
    assert!(r.is_success());
    assert!((r.final_state().unwrap()[0] - (-10_f64).exp()).abs() < 1e-7);
    assert_eq!(r.stats.counters.jvp_calls, 0);
    let grid = CartesianGrid::new(&[8, 6], &[1., 1.], &[Boundary::Periodic; 2]).unwrap();
    let s = Arc::new(CartesianLaplacian::new(grid, &[0.1, 0.2]).unwrap());
    let r = ReleaseEndpoint::solve_mol(MolEndpointSource::Cartesian(s), (0., 0.1), &[0.5; 48], &o)
        .unwrap();
    assert_eq!(r.route(), MolEndpointRoute::Fourier);
    let MolEndpointOutcome::Facade { solution, .. } = r else {
        panic!("unexpected result")
    };
    assert!(solution.is_success());
    assert!(
        solution
            .final_state()
            .unwrap()
            .iter()
            .all(|u| (*u - 0.5).abs() < 1e-12)
    );
    println!("SCOPED_ENDPOINT_QUICKSTART_OK");
}
