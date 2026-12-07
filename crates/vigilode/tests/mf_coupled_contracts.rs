//! `VigilODE::solve_matrix_free_coupled` (referee loop 2026-12-07, nodes RL-C6/RL-C7): the
//! matrix-free route with a tolerance-coupled inner solve, against the routed route.
use vigilode::mf_coupled::{ENTRY_MF_COUPLED, MfCoupledOptions};
use vigilode::{
    Atol, CallbackError, Jacobian, MfStageSolvePolicy, Options, Problem, SolveError, Unsupported,
    VigilODE,
};

const N: usize = 128;

fn laplacian(v: &[f64], i: usize) -> f64 {
    let inv = (N as f64 / (2.0 * std::f64::consts::PI)).powi(2);
    0.08 * inv * (v[(i + N - 1) % N] - 2.0 * v[i] + v[(i + 1) % N])
}

fn problem() -> Problem {
    Problem::new(N, |_, y, f| {
        for i in 0..N {
            f[i] = laplacian(y, i) + 3.0 * y[i] * (1.0 - y[i]) * (y[i] - 0.3);
        }
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(|_, y, v, out| {
        for i in 0..N {
            let reaction =
                3.0 * ((1.0 - y[i]) * (y[i] - 0.3) - y[i] * (y[i] - 0.3) + y[i] * (1.0 - y[i]));
            out[i] = laplacian(v, i) + reaction * v[i];
        }
        Ok(())
    }))
    .autonomous()
}

fn y0() -> Vec<f64> {
    (0..N)
        .map(|i| 0.5 + 0.4 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos())
        .collect()
}

fn options(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(rtol * 1.0e-3),
        ..Options::default()
    }
}

#[test]
fn coupled_route_matches_the_routed_route_with_fewer_columns() {
    let span = (0.0, 3.0);
    for rtol in [1.0e-5, 1.0e-7] {
        let opts = options(rtol);
        let routed = VigilODE::solve_matrix_free(
            &problem(),
            span,
            &y0(),
            &opts,
            MfStageSolvePolicy::Shipped,
        )
        .expect("routed");
        let coupled = VigilODE::solve_matrix_free_coupled(
            &problem(),
            span,
            &y0(),
            &opts,
            MfCoupledOptions::default(),
        )
        .expect("coupled");
        assert!(routed.is_success() && coupled.is_success());
        assert!(
            !rodas5p_krylov::fast_kernels_enabled(),
            "the kernel scope ended with the call"
        );
        assert_eq!(coupled.stats.route.entry_point, ENTRY_MF_COUPLED);
        let record = coupled
            .stats
            .matrix_free_linear
            .as_ref()
            .expect("linear record");
        assert!(
            (record.rtol / 1.0e-10 - 1.0).abs() < 1.0e-12,
            "default inner tolerance must equal routed 1e-10, got {:e}",
            record.rtol
        );
        let (a, b) = (
            routed.final_state().expect("a"),
            coupled.final_state().expect("b"),
        );
        let worst = a
            .iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max);
        assert!(
            worst <= 5.0 * rtol,
            "rtol {rtol:e}: states differ by {worst:e}"
        );
        // The same step sequence up to a rejection or two, and fewer Arnoldi columns.
        let (rs, cs) = (routed.stats.accepted_steps, coupled.stats.accepted_steps);
        assert!(rs.abs_diff(cs) <= 2, "{cs} against {rs} steps");
        let (ri, ci) = (
            routed.stats.counters.linear_iterations,
            coupled.stats.counters.linear_iterations,
        );
        assert!(2 * ci < ri, "{ci} against {ri} columns");
    }
}

#[test]
fn explicit_choices_are_honoured_and_clamped() {
    let span = (0.0, 1.0);
    let strict = MfCoupledOptions {
        inner_rtol_factor: 1.0,
        policy: MfStageSolvePolicy::ColumnTestedDoubling,
        fast_kernels: false,
    };
    let run =
        VigilODE::solve_matrix_free_coupled(&problem(), span, &y0(), &options(1.0e-6), strict)
            .expect("strict");
    assert!(run.is_success());
    let rtol = run.stats.matrix_free_linear.as_ref().expect("record").rtol;
    assert!((rtol / 1.0e-6 - 1.0).abs() < 1.0e-12);
    assert_eq!(
        MfCoupledOptions {
            inner_rtol_factor: 1.0e-9,
            ..strict
        }
        .inner_rtol(1.0e-6),
        1.0e-10
    );
    assert_eq!(
        MfCoupledOptions {
            inner_rtol_factor: 1.0e9,
            ..strict
        }
        .inner_rtol(1.0e-6),
        1.0e-3
    );
    // The kernels change rounding only: with and without them the states agree far below
    // the tolerance.
    let fast = VigilODE::solve_matrix_free_coupled(
        &problem(),
        span,
        &y0(),
        &options(1.0e-6),
        MfCoupledOptions {
            fast_kernels: true,
            ..strict
        },
    )
    .expect("fast");
    let worst = run
        .final_state()
        .expect("a")
        .iter()
        .zip(fast.final_state().expect("b"))
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f64::max);
    assert!(
        worst <= 1.0e-6,
        "kernel choice moved the state by {worst:e}"
    );
}

#[test]
fn refusals_come_before_any_callback() {
    let span = (0.0, 1.0);
    let unsupported = |problem: &Problem, opts: &Options| {
        matches!(
            VigilODE::solve_matrix_free_coupled(
                problem,
                span,
                &y0(),
                opts,
                MfCoupledOptions::default()
            ),
            Err(SolveError::Unsupported(
                Unsupported::MatrixFreePolicyRequiresJvpRoute
            ))
        )
    };
    let panicking = || {
        Problem::new(N, |_, _, _| -> Result<(), CallbackError> {
            panic!("no callback before a refusal")
        })
    };
    // No JVP.
    assert!(unsupported(&panicking(), &options(1.0e-6)));
    // A mass matrix.
    let mut mass = vec![0.0; N * N];
    (0..N).for_each(|i| mass[i * N + i] = 1.0);
    assert!(unsupported(&problem().mass(mass), &options(1.0e-6)));
    // Dense output and a vector tolerance.
    assert!(unsupported(
        &problem(),
        &Options {
            dense_output: true,
            ..options(1.0e-6)
        }
    ));
    assert!(unsupported(
        &problem(),
        &Options {
            atol: Atol::Vector(vec![1.0e-9; N]),
            ..options(1.0e-6)
        }
    ));
    // A factor that is not a positive number.
    for factor in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let options_bad = MfCoupledOptions {
            inner_rtol_factor: factor,
            ..MfCoupledOptions::default()
        };
        assert!(matches!(
            VigilODE::solve_matrix_free_coupled(
                &problem(),
                span,
                &y0(),
                &options(1.0e-6),
                options_bad
            ),
            Err(SolveError::InvalidInput(_))
        ));
    }
}
