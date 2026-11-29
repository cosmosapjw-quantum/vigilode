use rodas5p_core::{CoreError, CoreResult};
use rodas5p_integrators::DriverStopReason;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use vigilode::release_endpoint::{EndpointOutcome, EndpointPolicy, ReleaseEndpoint};
use vigilode::release_mol::{MolEndpointOutcome, MolEndpointRoute, MolEndpointSource};
use vigilode::spatial::mol::{
    Boundary, CartesianGrid, CartesianLaplacian, GrayScott, MolOperator, OperatorStructure,
    SphereGrid, SphereLaplacian,
};
use vigilode::{Atol, DerivativeFallback, Jacobian, Options, Problem, ProblemRegime};

fn opts() -> Options {
    Options {
        rtol: 1e-7,
        atol: Atol::Scalar(1e-10),
        h0: 0.02,
        max_steps: 10000,
        ..Default::default()
    }
}
fn direct_policy() -> EndpointPolicy {
    EndpointPolicy {
        derivatives: DerivativeFallback::ProvidedOnly,
        regime: ProblemRegime::Stiff,
        ..Default::default()
    }
}
fn count_problem(n: usize, c: Arc<AtomicUsize>) -> Problem {
    Problem::new(n, move |_, y, z| {
        c.fetch_add(1, Ordering::Relaxed);
        for (a, b) in z.iter_mut().zip(y) {
            *a = -10. * b;
        }
        Ok(())
    })
    .jacobian(Jacobian::banded(0, 0, |_, _, z| {
        z.fill(-10.);
        Ok(())
    }))
    .autonomous()
}
#[test]
fn invalid_general_input_never_calls_rhs() {
    let c = Arc::new(AtomicUsize::new(0));
    let p = count_problem(3, c.clone());
    let y = [1.; 3];
    for span in [
        (1., 0.),
        (f64::NAN, 1.),
        (0., f64::INFINITY),
        (-f64::MAX, f64::MAX),
    ] {
        assert!(
            ReleaseEndpoint::solve(&p, span, &y, &opts(), direct_policy()).is_err(),
            "invalid span {span:?}"
        );
    }
    for yy in [&y[..2], &[1., f64::NAN, 2.][..]] {
        assert!(ReleaseEndpoint::solve(&p, (0., 1.), yy, &opts(), direct_policy()).is_err());
    }
    for o in [
        Options {
            rtol: f64::NAN,
            ..opts()
        },
        Options {
            atol: Atol::Scalar(-1.),
            ..opts()
        },
        Options { h0: 0., ..opts() },
        Options {
            max_steps: 0,
            ..opts()
        },
        Options {
            dense_output: true,
            ..opts()
        },
        Options {
            atol: Atol::Vector(vec![1e-10; 2]),
            ..opts()
        },
    ] {
        assert!(
            ReleaseEndpoint::solve(&p, (0., 1.), &y, &o, direct_policy()).is_err(),
            "invalid options {o:?}"
        );
    }
    assert_eq!(c.load(Ordering::Relaxed), 0);
}
#[test]
fn general_zero_span_and_budget_preserve_native_outcome() {
    for (n, policy) in [
        (3, EndpointPolicy::default()),
        (3, direct_policy()),
        (
            12,
            EndpointPolicy {
                derivatives: DerivativeFallback::ProvidedOnly,
                replay_safe_callbacks: true,
                ..Default::default()
            },
        ),
    ] {
        let c = Arc::new(AtomicUsize::new(0));
        let p = count_problem(n, c.clone());
        let y = vec![1.; n];
        let r = ReleaseEndpoint::solve(&p, (2., 2.), &y, &opts(), policy).unwrap();
        match r {
            EndpointOutcome::Explicit(s) => {
                assert!(s.success);
                assert_eq!(s.final_state, y);
                assert_eq!(s.stats.attempts, 0);
            }
            EndpointOutcome::Implicit(s) => {
                assert!(s.is_success());
                assert_eq!(s.final_state(), Some(y.as_slice()));
                assert_eq!(s.stats.attempts, 0);
            }
            EndpointOutcome::Adaptive(s) => {
                assert!(s.success && s.stats.accounting_complete);
                assert_eq!(s.final_state, y);
                assert_eq!(s.stats.attempts, 0);
            }
            _ => panic!(),
        }
        assert_eq!(c.load(Ordering::Relaxed), 0);
        let r = ReleaseEndpoint::solve(
            &p,
            (0., 3.),
            &y,
            &Options {
                max_steps: 1,
                ..opts()
            },
            policy,
        )
        .unwrap();
        match r {
            EndpointOutcome::Explicit(s) => {
                assert!(!s.success);
                assert_eq!(s.stats.attempts, 1);
                assert_eq!(s.stats.counters.rhs_calls, c.load(Ordering::Relaxed) as u64);
            }
            EndpointOutcome::Implicit(s) => {
                assert!(!s.is_success());
                assert_eq!(s.stats.attempts, 1);
                assert_eq!(s.stats.counters.rhs_calls, c.load(Ordering::Relaxed) as u64);
            }
            EndpointOutcome::Adaptive(s) => {
                assert!(!s.success && s.stats.accounting_complete);
                assert_eq!(s.stats.attempts, 1);
                assert_eq!(s.stats.rhs_calls, c.load(Ordering::Relaxed) as u64);
            }
            _ => panic!(),
        }
    }
}
fn source(k: usize) -> (MolEndpointSource, Arc<dyn MolOperator>, MolEndpointRoute) {
    match k {
        0 | 1 | 2 | 3 | 4 => {
            let (cells, b, route) = match k {
                0 => (
                    vec![17],
                    vec![Boundary::DirichletZero],
                    MolEndpointRoute::Band,
                ),
                1 => (
                    vec![17],
                    vec![Boundary::Periodic],
                    MolEndpointRoute::LineDirect,
                ),
                2 => (
                    vec![7, 5],
                    vec![Boundary::Periodic; 2],
                    MolEndpointRoute::Fourier,
                ),
                3 => (
                    vec![7, 5],
                    vec![Boundary::Periodic, Boundary::NeumannZero],
                    MolEndpointRoute::LineMinBound,
                ),
                _ => (
                    vec![5, 4, 3],
                    vec![
                        Boundary::Periodic,
                        Boundary::NeumannZero,
                        Boundary::DirichletZero,
                    ],
                    MolEndpointRoute::Unpreconditioned,
                ),
            };
            let d = cells.len();
            let s = Arc::new(
                CartesianLaplacian::new(
                    CartesianGrid::new(&cells, &vec![1.; d], &b).unwrap(),
                    &vec![0.1; d],
                )
                .unwrap(),
            );
            (MolEndpointSource::Cartesian(s.clone()), s, route)
        }
        5 => {
            let s =
                Arc::new(SphereLaplacian::new(SphereGrid::new(6, 12, 1.2).unwrap(), 0.1).unwrap());
            (
                MolEndpointSource::Sphere(s.clone()),
                s,
                MolEndpointRoute::Fourier,
            )
        }
        _ => {
            let s = Arc::new(
                GrayScott::new(
                    CartesianGrid::new(&[17], &[1.], &[Boundary::Periodic]).unwrap(),
                    0.1,
                    0.03,
                    0.07,
                    0.04,
                )
                .unwrap(),
            );
            (
                MolEndpointSource::Autonomous(s.clone()),
                s,
                MolEndpointRoute::MatrixFree,
            )
        }
    }
}
fn check_mol(r: MolEndpointOutcome, route: MolEndpointRoute, y: &[f64], zero: bool) {
    assert_eq!(r.route(), route);
    match r {
        MolEndpointOutcome::Facade { solution: s, .. } => {
            assert_eq!(s.is_success(), zero);
            assert_eq!(s.stats.attempts, usize::from(!zero));
            if zero {
                assert_eq!(s.final_state(), Some(y));
                assert_eq!(s.stats.counters.rhs_calls, 0);
            }
        }
        MolEndpointOutcome::Client {
            integration: s,
            partial,
            ..
        } => {
            assert_eq!(s.observed.success, zero);
            assert_eq!(s.attempts, usize::from(!zero));
            if zero {
                assert_eq!(s.observed.y.last().map(Vec::as_slice), Some(y));
                assert!(partial.is_none());
                assert_eq!(s.observed.counters.rhs_calls, 0);
            } else {
                assert!(partial.is_some());
                assert!(partial.unwrap().t < 3.);
            }
        }
        MolEndpointOutcome::MatrixFree(s) => {
            assert_eq!(s.observed.success, zero);
            assert_eq!(s.attempts, usize::from(!zero));
            if zero {
                assert_eq!(s.observed.y.last().map(Vec::as_slice), Some(y));
                assert!(s.partial.is_none());
                assert_eq!(s.observed.counters.rhs_calls, 0);
            } else {
                assert!(s.partial.is_some());
                assert!(s.partial.unwrap().t < 3.);
            }
        }
    }
}
#[test]
fn mol_all_routes_zero_span_and_budget() {
    for k in 0..7 {
        let (s, o, route) = source(k);
        let y: Vec<_> = (0..o.dimension())
            .map(|i| 0.4 + 0.1 * (i as f64 * 0.37).sin())
            .collect();
        check_mol(
            ReleaseEndpoint::solve_mol(s, (2., 2.), &y, &opts()).unwrap(),
            route,
            &y,
            true,
        );
        let (s, _, _) = source(k);
        check_mol(
            ReleaseEndpoint::solve_mol(
                s,
                (0., 3.),
                &y,
                &Options {
                    max_steps: 1,
                    ..opts()
                },
            )
            .unwrap(),
            route,
            &y,
            false,
        );
    }
}
struct FatalSource {
    inner: Arc<dyn MolOperator>,
    rhs: Arc<AtomicUsize>,
    jac: Arc<AtomicUsize>,
    stop: f64,
}
impl MolOperator for FatalSource {
    fn name(&self) -> &str {
        "fault-injected-source"
    }
    fn structure(&self) -> &OperatorStructure {
        self.inner.structure()
    }
    fn apply_into(&self, t: f64, y: &[f64], z: &mut [f64]) -> CoreResult<()> {
        self.rhs.fetch_add(1, Ordering::Relaxed);
        if t >= self.stop {
            Err(CoreError::FatalCallback("injected source stop".into()))
        } else {
            self.inner.apply_into(t, y, z)
        }
    }
    fn jvp_into(&self, t: f64, y: &[f64], v: &[f64], z: &mut [f64]) -> CoreResult<()> {
        self.jac.fetch_add(1, Ordering::Relaxed);
        self.inner.jvp_into(t, y, v, z)
    }
    fn jacobian_values_into(&self, t: f64, y: &[f64], z: &mut [f64]) -> CoreResult<()> {
        self.inner.jacobian_values_into(t, y, z)
    }
}
#[test]
fn generic_p1_and_line_fatal_stop_has_work_receipt() {
    for k in [1, 3, 4, 6] {
        for stop in [0., 0.04] {
            let (_, inner, _) = source(k);
            let n = inner.dimension();
            let rhs = Arc::new(AtomicUsize::new(0));
            let jac = Arc::new(AtomicUsize::new(0));
            let s = Arc::new(FatalSource {
                inner,
                rhs: rhs.clone(),
                jac: jac.clone(),
                stop,
            });
            let y: Vec<_> = (0..n)
                .map(|i| 0.4 + 0.1 * (i as f64 * 0.37).sin())
                .collect();
            let r =
                ReleaseEndpoint::solve_mol(MolEndpointSource::Autonomous(s), (0., 1.), &y, &opts())
                    .expect("native fatal must return partial, not bare Err");
            let (ok, w, p, a) = match r {
                MolEndpointOutcome::Client {
                    integration,
                    partial,
                    ..
                } => (
                    integration.observed.success,
                    integration.observed.counters,
                    partial,
                    integration.attempts,
                ),
                MolEndpointOutcome::MatrixFree(s) => (
                    s.observed.success,
                    s.observed.counters,
                    s.partial,
                    s.attempts,
                ),
                _ => panic!("wrong route"),
            };
            assert!(!ok);
            assert_eq!(w.rhs_calls, rhs.load(Ordering::Relaxed) as u64);
            assert_eq!(w.jvp_calls, jac.load(Ordering::Relaxed) as u64);
            assert!(a > 0);
            let p = p.unwrap();
            assert_eq!(p.reason, DriverStopReason::FatalCallback);
            assert!(p.t <= stop);
            if stop == 0. {
                assert_eq!(p.t, 0.);
                assert_eq!(p.y, y);
                assert_eq!(rhs.load(Ordering::Relaxed), 1);
            } else {
                assert!(p.t > 0.);
            }
        }
    }
}
#[test]
fn invalid_mol_source_shape_and_options_never_enter_callbacks() {
    let (_, inner, _) = source(6);
    let n = inner.dimension();
    let c = Arc::new(AtomicUsize::new(0));
    let j = Arc::new(AtomicUsize::new(0));
    let make = || {
        MolEndpointSource::Autonomous(Arc::new(FatalSource {
            inner: inner.clone(),
            rhs: c.clone(),
            jac: j.clone(),
            stop: 0.,
        }))
    };
    assert!(ReleaseEndpoint::solve_mol(make(), (0., 1.), &vec![0.; n - 1], &opts()).is_err());
    assert!(ReleaseEndpoint::solve_mol(make(), (1., 0.), &vec![0.; n], &opts()).is_err());
    assert!(
        ReleaseEndpoint::solve_mol(
            make(),
            (0., 1.),
            &vec![0.; n],
            &Options {
                dense_output: true,
                ..opts()
            }
        )
        .is_err()
    );
    assert!(
        ReleaseEndpoint::solve_mol(
            make(),
            (0., 1.),
            &vec![0.; n],
            &Options {
                atol: Atol::Vector(vec![1e-10; n]),
                ..opts()
            }
        )
        .is_err()
    );
    assert_eq!(c.load(Ordering::Relaxed), 0);
    assert_eq!(j.load(Ordering::Relaxed), 0);
}

#[test]
fn low_rank_zero_span_and_reject_overflow() {
    use rodas5p_integrators::AdaptiveStepConfig;
    use vigilode::low_rank_endpoint::LowRankLinearSource;
    let n = 4;
    let s = Arc::new(
        LowRankLinearSource::new(
            n,
            0,
            0,
            vec![0., -3., 1., 1., -3., 1., 1., -3., 1., 1., -3., 0.],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        )
        .unwrap(),
    );
    let y = [1., 2., 3., 4.];
    let a = [1e-10; 4];
    let c = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-10,
        ..Default::default()
    };
    let r = s
        .solve((2., 2.), &y, &c, &a)
        .expect("zero span must return unchanged endpoint");
    assert!(r.integration.observed.success);
    assert_eq!(r.integration.attempts, 0);
    assert_eq!(
        r.integration.observed.y.last().map(Vec::as_slice),
        Some(&y[..])
    );
    assert_eq!(r.integration.observed.counters.rhs_calls, 0);
    assert!(r.partial.is_none());
    assert!(s.solve((-f64::MAX, f64::MAX), &y, &c, &a).is_err());
    assert!(s.solve((0., 1.), &[f64::NAN; 4], &c, &a).is_err());
    let r = s
        .solve(
            (0., 3.),
            &y,
            &AdaptiveStepConfig {
                max_attempts: 1,
                ..c
            },
            &a,
        )
        .unwrap();
    assert!(!r.integration.observed.success);
    assert_eq!(r.integration.attempts, 1);
    assert!(r.partial.is_some());
}
#[test]
fn mol_and_lawson_refuse_overflow_before_callbacks() {
    use vigilode::{DampedRotationBlock, DampedRotationFlow};
    let (_, s, _) = source(0);
    let n = s.dimension();
    let c = Arc::new(AtomicUsize::new(0));
    let j = Arc::new(AtomicUsize::new(0));
    let make = || {
        Arc::new(FatalSource {
            inner: s.clone(),
            rhs: c.clone(),
            jac: j.clone(),
            stop: 0.,
        })
    };
    let span = (-f64::MAX, f64::MAX);
    assert!(
        ReleaseEndpoint::solve_mol(
            MolEndpointSource::Autonomous(make()),
            span,
            &vec![1.; n],
            &opts()
        )
        .is_err()
    );
    assert!(
        ReleaseEndpoint::solve_autonomous_narrow_mol(make(), span, &vec![1.; n], &opts()).is_err()
    );
    let c1 = c.clone();
    let p = Problem::new(2, move |_, _, z| {
        c1.fetch_add(1, Ordering::Relaxed);
        z.fill(0.);
        Ok(())
    });
    let flow = DampedRotationFlow::repeated(
        DampedRotationBlock {
            damping: 0.2,
            frequency: 10.,
        },
        1,
    )
    .unwrap();
    assert!(ReleaseEndpoint::solve_lawson(&flow, &p, span, &[1., 0.], &opts()).is_err());
    assert_eq!(c.load(Ordering::Relaxed), 0);
    assert_eq!(j.load(Ordering::Relaxed), 0);
    let EndpointOutcome::Lawson(r) =
        ReleaseEndpoint::solve_lawson(&flow, &p, (2., 2.), &[1., 0.], &opts()).unwrap()
    else {
        panic!()
    };
    assert!(r.integration.success);
    assert_eq!(r.integration.final_state, [1., 0.]);
    assert_eq!(r.integration.stats.attempts, 0);
    assert_eq!(c.load(Ordering::Relaxed), 0);
}
