//! Mass-form fast client contracts (referee loop 2026-12-07, node RL-C2).
//!
//! `MassDenseLuClient` on the protected fast client driver: `M y' = f` with a
//! constant, possibly singular `M`. The checks are (1) the identity diagonal
//! is the identity-mass arithmetic bit for bit, (2) a nonsingular diagonal or
//! dense `M` reproduces the equivalent ODE `y' = M^{-1} f` to rounding, (3)
//! index-1 DAEs with exact solutions converge with the tolerance, with the
//! non-autonomous term and the W-filtered interior estimate, and (4) the
//! refusals: a problem-level mass stays refused by the fast driver, and a
//! malformed mass report ends the run before any step.
use std::sync::Arc;

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::{
    DenseLuMode, DenseLuStageClient, MassDenseLuClient, StageMass,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem, OutputSchedule, StageLinearSystem,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_client_observed_with_atol,
};

fn cfg(rtol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol,
        atol: rtol * 1.0e-2,
        initial_step: 1.0e-4,
        max_attempts: 200_000,
        ..AdaptiveStepConfig::default()
    }
}

fn problem(
    name: &str,
    n: usize,
    rhs: impl Fn(f64, &[f64], &mut [f64]) + Send + Sync + 'static,
    jac: impl Fn(f64, &[f64]) -> Vec<f64> + Send + Sync + 'static,
    partial_t: Option<Arc<dyn Fn(f64, &[f64], &mut [f64]) + Send + Sync>>,
    mass: Option<DenseMatrix>,
) -> OdeProblem {
    let autonomous = partial_t.is_none();
    OdeProblem::new(
        name,
        n,
        Arc::new(move |t, y, out| {
            rhs(t, y, out);
            Ok(())
        }),
        None,
        Some(Arc::new(move |t, y| {
            let mut m = DenseMatrix::zeros(n, n);
            m.as_mut_slice().copy_from_slice(&jac(t, y));
            Ok(m)
        })),
        None,
        partial_t.map(|f| {
            let wrapped: Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync> =
                Arc::new(
                    move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                        f(t, y, out);
                        Ok(())
                    },
                );
            wrapped
        }),
        autonomous,
        mass,
        None,
    )
    .expect("problem")
}

/// Robertson kinetics as an ODE.
fn robertson() -> OdeProblem {
    problem(
        "robertson",
        3,
        |_, y, f| {
            f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
            f[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
            f[2] = 3.0e7 * y[1] * y[1];
        },
        |_, y| {
            vec![
                -0.04,
                1.0e4 * y[2],
                1.0e4 * y[1],
                0.04,
                -1.0e4 * y[2] - 6.0e7 * y[1],
                -1.0e4 * y[1],
                0.0,
                6.0e7 * y[1],
                0.0,
            ]
        },
        None,
        None,
    )
}

fn endpoint(
    problem: &OdeProblem,
    client: Box<dyn StageLinearSystem>,
    span: (f64, f64),
    y0: &[f64],
    rtol: f64,
) -> (Vec<f64>, usize, usize, WorkCounters) {
    let adaptive = cfg(rtol);
    let schedule = OutputSchedule::new(vec![span.0, span.1]).expect("schedule");
    let atol = vec![adaptive.atol; y0.len()];
    let (result, partial, _client) = integrate_rodas5p_fast_client_observed_with_atol(
        problem, client, span, y0, &adaptive, &schedule, &atol,
    )
    .expect("run");
    assert!(result.observed.success, "{}", result.observed.message);
    assert!(partial.is_none());
    (
        result.observed.y.last().expect("endpoint").clone(),
        result.accepted_steps,
        result.rejected_steps,
        result.observed.counters,
    )
}

#[test]
fn identity_diagonal_mass_is_the_identity_arithmetic_bit_for_bit() {
    let p = robertson();
    let y0 = [1.0, 0.0, 0.0];
    let span = (0.0, 1.0e3);
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let reference = endpoint(
        &p,
        Box::new(DenseLuStageClient::new(3, DenseLuMode::InPlace).expect("dense")),
        span,
        &y0,
        1.0e-7,
    );
    let mass = endpoint(
        &p,
        Box::new(MassDenseLuClient::new(3, &identity).expect("mass")),
        span,
        &y0,
        1.0e-7,
    );
    assert_eq!(reference.0, mass.0, "endpoint bits");
    assert_eq!((reference.1, reference.2), (mass.1, mass.2), "step counts");
    assert_eq!(reference.3.rhs_evaluations, mass.3.rhs_evaluations);
    assert_eq!(
        reference.3.direct_factorizations,
        mass.3.direct_factorizations
    );
    assert_eq!(reference.3.direct_solve_calls, mass.3.direct_solve_calls);

    // The W-filtered interior estimate takes the same path with M = I.
    let adaptive = cfg(1.0e-7);
    let atol = vec![adaptive.atol; 3];
    let run = |client: Box<dyn StageLinearSystem>| {
        integrate_rodas5p_fast_client_dense_observed_with_interior(
            &p,
            client,
            span,
            &y0,
            &adaptive,
            &atol,
            FastInteriorControl::WFilteredEnforce,
        )
        .expect("dense run")
    };
    let a = run(Box::new(
        DenseLuStageClient::new(3, DenseLuMode::InPlace).expect("dense"),
    ));
    let b = run(Box::new(
        MassDenseLuClient::new(3, &identity).expect("mass"),
    ));
    assert_eq!(a.segments.times(), b.segments.times());
    assert_eq!(
        a.segments.state(a.segments.len()),
        b.segments.state(b.segments.len())
    );
    assert_eq!(a.interior.back_solves, b.interior.back_solves);
}

/// `M y' = f` against `y' = M^{-1} f`: the Rosenbrock stages are invariant
/// under the left multiplication, so the runs agree to rounding.
fn check_against_equivalent_ode(mass: [f64; 9], minv: [f64; 9], diagonal: bool) {
    let p = robertson();
    let apply = move |m: &[f64; 9], v: &[f64], out: &mut [f64]| {
        for i in 0..3 {
            out[i] = (0..3).map(|j| m[i * 3 + j] * v[j]).sum();
        }
    };
    // f_M = M f and J_M = M J, so that M^{-1} f_M is Robertson again.
    let (pm, pj) = (robertson(), robertson());
    let scaled = problem(
        "robertson-mass-form",
        3,
        move |t, y, out| {
            let mut f = [0.0; 3];
            pm.eval_rhs_into(t, y, &mut f, &mut WorkCounters::default())
                .expect("rhs");
            apply(&mass, &f, out);
        },
        move |t, y| {
            let j = pj
                .dense_jacobian(t, y, &mut WorkCounters::default())
                .expect("jacobian");
            let mut out = vec![0.0; 9];
            for i in 0..3 {
                for k in 0..3 {
                    out[i * 3 + k] = (0..3)
                        .map(|l| mass[i * 3 + l] * j.as_slice()[l * 3 + k])
                        .sum();
                }
            }
            out
        },
        None,
        None,
    );
    let _ = minv;
    let y0 = [1.0, 0.0, 0.0];
    let span = (0.0, 40.0);
    let reference = endpoint(
        &p,
        Box::new(DenseLuStageClient::new(3, DenseLuMode::InPlace).expect("dense")),
        span,
        &y0,
        1.0e-8,
    );
    let client = MassDenseLuClient::new(3, &mass).expect("mass");
    assert_eq!(client.mass_is_diagonal(), diagonal);
    let run = endpoint(&scaled, Box::new(client), span, &y0, 1.0e-8);
    for (a, b) in reference.0.iter().zip(&run.0) {
        assert!(
            (a - b).abs() <= 1.0e-9 * a.abs().max(1.0e-6),
            "mass-form endpoint {b:e} against {a:e}"
        );
    }
    // The same controller on the same local errors up to rounding.
    assert!(
        reference.1.abs_diff(run.1) <= 2,
        "{} vs {}",
        reference.1,
        run.1
    );
}

#[test]
fn nonsingular_diagonal_mass_matches_the_equivalent_ode() {
    check_against_equivalent_ode(
        [2.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 4.0],
        [0.5, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.25],
        true,
    );
}

#[test]
fn nonsingular_dense_mass_matches_the_equivalent_ode() {
    check_against_equivalent_ode(
        [2.0, 1.0, 0.0, 1.0, 3.0, 0.5, 0.0, 0.5, 1.5],
        [0.0; 9],
        false,
    );
}

/// `y1' = -2 y1 + y2`, `0 = y2 - cos t`: `y1 = (2 cos t + sin t) / 5`.
/// Non-autonomous, diagonal singular mass.
fn linear_dae() -> OdeProblem {
    problem(
        "linear-index1",
        2,
        |t, y, f| {
            f[0] = -2.0 * y[0] + y[1];
            f[1] = y[1] - t.cos();
        },
        |_, _| vec![-2.0, 1.0, 0.0, 1.0],
        Some(Arc::new(|t, _, out| {
            out[0] = 0.0;
            out[1] = t.sin();
        })),
        None,
    )
}

/// `(y1 + y2)' = -(y1 + y2)`, `0 = y2 - y1^2`, `y1(0) = 1`:
/// `y1 = (-1 + sqrt(1 + 8 e^{-t})) / 2`. Dense singular mass `[[1, 1], [0, 0]]`.
fn quadratic_dae() -> OdeProblem {
    problem(
        "quadratic-index1",
        2,
        |_, y, f| {
            f[0] = -(y[0] + y[1]);
            f[1] = y[1] - y[0] * y[0];
        },
        |_, y| vec![-1.0, -1.0, -2.0 * y[0], 1.0],
        None,
        None,
    )
}

fn dae_error(
    p: &OdeProblem,
    mass: &[f64],
    y0: &[f64],
    t1: f64,
    rtol: f64,
    exact: impl Fn(f64) -> Vec<f64>,
) -> (f64, f64, usize) {
    let adaptive = cfg(rtol);
    let atol = vec![adaptive.atol; y0.len()];
    let run = integrate_rodas5p_fast_client_dense_observed_with_interior(
        p,
        Box::new(MassDenseLuClient::new(y0.len(), mass).expect("mass")),
        (0.0, t1),
        y0,
        &adaptive,
        &atol,
        FastInteriorControl::WFilteredEnforce,
    )
    .expect("dae run");
    assert!(run.fast.observed.success, "{}", run.fast.observed.message);
    assert!(run.interior.back_solves > 0, "interior estimate ran");
    let segments = &run.segments;
    let end = segments.state(segments.len());
    let truth = exact(t1);
    let endpoint = end
        .iter()
        .zip(&truth)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    // The continuous extension between the landings.
    let mut interior: f64 = 0.0;
    let mut buffer = vec![0.0; y0.len()];
    for k in 1..200 {
        let t = t1 * k as f64 / 200.0;
        segments.evaluate_into(t, &mut buffer).expect("dense");
        for (a, b) in buffer.iter().zip(exact(t)) {
            interior = interior.max((a - b).abs());
        }
    }
    (endpoint, interior, run.fast.accepted_steps)
}

#[test]
fn singular_diagonal_mass_nonautonomous_dae_converges() {
    let exact = |t: f64| vec![(2.0 * t.cos() + t.sin()) / 5.0, t.cos()];
    let mass = [1.0, 0.0, 0.0, 0.0];
    let y0 = exact(0.0);
    let loose = dae_error(&linear_dae(), &mass, &y0, 6.0, 1.0e-4, exact);
    let tight = dae_error(&linear_dae(), &mass, &y0, 6.0, 1.0e-8, exact);
    assert!(loose.0 < 2.0e-4 && loose.1 < 2.0e-3, "loose {loose:?}");
    assert!(tight.0 < 2.0e-8 && tight.1 < 2.0e-7, "tight {tight:?}");
    assert!(tight.2 > loose.2, "the tolerance drives the step count");
}

#[test]
fn singular_dense_mass_nonlinear_dae_converges() {
    let exact = |t: f64| {
        let y1 = 0.5 * (-1.0 + (1.0 + 8.0 * (-t).exp()).sqrt());
        vec![y1, y1 * y1]
    };
    let mass = [1.0, 1.0, 0.0, 0.0];
    let y0 = exact(0.0);
    let loose = dae_error(&quadratic_dae(), &mass, &y0, 5.0, 1.0e-4, exact);
    let tight = dae_error(&quadratic_dae(), &mass, &y0, 5.0, 1.0e-8, exact);
    assert!(loose.0 < 2.0e-4 && loose.1 < 2.0e-3, "loose {loose:?}");
    assert!(tight.0 < 2.0e-8 && tight.1 < 2.0e-7, "tight {tight:?}");
}

#[test]
fn problem_level_mass_stays_refused_and_bad_reports_fail_before_any_step() {
    // The fast driver still refuses a problem-level mass: the client is the
    // single owner of M.
    let mut with_mass = linear_dae();
    with_mass.mass_matrix = Some({
        let mut m = DenseMatrix::zeros(2, 2);
        m.as_mut_slice().copy_from_slice(&[1.0, 0.0, 0.0, 0.0]);
        m
    });
    let adaptive = cfg(1.0e-6);
    let schedule = OutputSchedule::new(vec![0.0, 1.0]).expect("schedule");
    let refused = integrate_rodas5p_fast_client_observed_with_atol(
        &with_mass,
        Box::new(MassDenseLuClient::new(2, &[1.0, 0.0, 0.0, 0.0]).expect("mass")),
        (0.0, 1.0),
        &[0.4, 1.0],
        &adaptive,
        &schedule,
        &[1.0e-8, 1.0e-8],
    );
    assert!(refused.is_err());

    struct BadReport;
    impl StageLinearSystem for BadReport {
        fn dimension(&self) -> usize {
            2
        }
        fn linearize(
            &mut self,
            _: &OdeProblem,
            _: f64,
            _: &[f64],
            _: &mut WorkCounters,
        ) -> CoreResult<()> {
            panic!("no linearization before the mass report is validated")
        }
        fn factor(&mut self, _: f64, _: &mut WorkCounters) -> CoreResult<()> {
            panic!("no factorization")
        }
        fn solve_in_place(&mut self, _: &mut [f64], _: &mut WorkCounters) -> CoreResult<()> {
            panic!("no solve")
        }
        fn stage_mass(&self) -> Option<StageMass<'_>> {
            Some(StageMass::Diagonal(&[1.0]))
        }
    }
    let bad = integrate_rodas5p_fast_client_observed_with_atol(
        &linear_dae(),
        Box::new(BadReport),
        (0.0, 1.0),
        &[0.4, 1.0],
        &adaptive,
        &schedule,
        &[1.0e-8, 1.0e-8],
    );
    assert!(bad.is_err());
}
