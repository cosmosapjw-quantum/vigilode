use std::sync::Arc;
use vigilode::release_endpoint::ReleaseEndpoint;
use vigilode::release_mol::{MolEndpointOutcome, MolEndpointRoute, MolEndpointSource};
use vigilode::spatial::mol::{
    Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid, SphereLaplacian,
};
use vigilode::{Atol, Options};
fn opts() -> Options {
    Options {
        rtol: 1e-7,
        atol: Atol::Scalar(1e-10),
        h0: 0.02,
        max_steps: 10000,
        ..Default::default()
    }
}
#[test]
fn source_routes_are_actual_native_solves() {
    for (cells, boundary, route) in [
        (
            vec![17],
            vec![Boundary::DirichletZero],
            MolEndpointRoute::Band,
        ),
        (
            vec![17],
            vec![Boundary::Periodic],
            MolEndpointRoute::LineDirect,
        ),
        (
            vec![7, 5],
            vec![Boundary::Periodic; 2],
            MolEndpointRoute::Fourier,
        ),
        (
            vec![7, 5],
            vec![Boundary::Periodic, Boundary::NeumannZero],
            MolEndpointRoute::LineMinBound,
        ),
        (
            vec![5, 4, 3],
            vec![
                Boundary::Periodic,
                Boundary::NeumannZero,
                Boundary::DirichletZero,
            ],
            MolEndpointRoute::Unpreconditioned,
        ),
    ] {
        let n = cells.iter().product::<usize>();
        let d = cells.len();
        let op = Arc::new(
            CartesianLaplacian::new(
                CartesianGrid::new(&cells, &vec![1.; d], &boundary).unwrap(),
                &vec![0.1; d],
            )
            .unwrap(),
        );
        // Nonconstant data exercises actual line solves rather than zero-RHS early acceptance.
        let y: Vec<_> = (0..n)
            .map(|i| 0.4 + 0.1 * (i as f64 * 0.37).sin())
            .collect();
        let r =
            ReleaseEndpoint::solve_mol(MolEndpointSource::Cartesian(op), (0., 0.1), &y, &opts())
                .unwrap();
        assert_eq!(r.route(), route, "physical topology route");
        match r {
            MolEndpointOutcome::Facade { solution, .. } => {
                assert!(solution.is_success());
                assert_eq!(solution.t.last(), Some(&0.1));
            }
            MolEndpointOutcome::Client {
                integration,
                partial,
                stages,
                ..
            } => {
                assert!(integration.observed.success);
                assert!(partial.is_none());
                assert!(stages.solves > 0);
                if route == MolEndpointRoute::LineDirect {
                    assert!(stages.line_direct_accepts > 0);
                }
                if route == MolEndpointRoute::LineMinBound {
                    assert!(stages.line_selections > 0);
                }
            }
            _ => panic!("expected source-specific route"),
        }
    }
    let s = Arc::new(SphereLaplacian::new(SphereGrid::new(6, 12, 1.2).unwrap(), 0.1).unwrap());
    let n = s.dimension();
    let r = ReleaseEndpoint::solve_mol(
        MolEndpointSource::Sphere(s),
        (0., 0.1),
        &vec![0.4; n],
        &opts(),
    )
    .unwrap();
    assert_eq!(r.route(), MolEndpointRoute::Fourier);
}
