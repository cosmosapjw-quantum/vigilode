//! The fast mass route of the facade (referee loop 2026-12-07, nodes RL-C2/RL-C3).
//!
//! `VigilODE::solve_mass_fast` runs `M y' = f` on the fast client driver; the protected
//! route of `Rodas5p::solve` (the sequential driver) is unchanged and is the reference of
//! these checks together with exact solutions.
use vigilode::mass_fast::{
    ENTRY_MASS_FAST_DENSE, ENTRY_MASS_FAST_DENSE_INTERIOR, ENTRY_MASS_FAST_ENDPOINT,
    MassFastRefusal,
};
use vigilode::{
    Atol, CallbackError, Direction, DriverWork, InteriorError, Jacobian, Options, Problem, Rodas5p,
    SolveError, Status, Tier, VigilODE,
};

/// Robertson kinetics with the conservation law as the third equation, `M = diag(1, 1, 0)`.
fn robertson_dae() -> Problem {
    Problem::new(3, |_, y, f| {
        f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        f[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        f[2] = y[0] + y[1] + y[2] - 1.0;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, y, jac| {
        jac.copy_from_slice(&[
            -0.04,
            1.0e4 * y[2],
            1.0e4 * y[1],
            0.04,
            -1.0e4 * y[2] - 6.0e7 * y[1],
            -1.0e4 * y[1],
            1.0,
            1.0,
            1.0,
        ]);
        Ok(())
    }))
    .mass(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
    .autonomous()
}

/// `(y1 + y2)' = -(y1 + y2) + 2 + sin t`, `0 = y2 - y1^2`: a dense singular mass and a
/// non-autonomous right-hand side. With `s = y1 + y2`, `s' = -s + 2 + sin t`,
/// `s(t) = 2 + (sin t - cos t) / 2 + e^{-t} / 2` for `s(0) = 2`, and
/// `y1 = (-1 + sqrt(1 + 4 s)) / 2`. The forcing keeps `s > 1`, away from the impasse
/// point `s = -1/4` where `1 + 2 y1 = 0` and the pencil `M/(h gamma) - J` is singular.
fn quadratic_dae(jacobian: bool) -> Problem {
    let p = Problem::new(2, |t, y, f| {
        f[0] = -(y[0] + y[1]) + 2.0 + t.sin();
        f[1] = y[1] - y[0] * y[0];
        Ok::<(), CallbackError>(())
    })
    .mass(vec![1.0, 1.0, 0.0, 0.0])
    .time_derivative(|t, _, out| {
        out[0] = t.cos();
        out[1] = 0.0;
        Ok(())
    });
    if jacobian {
        p.jacobian(Jacobian::dense(|_, y, jac| {
            jac.copy_from_slice(&[-1.0, -1.0, -2.0 * y[0], 1.0]);
            Ok(())
        }))
    } else {
        p
    }
}

fn quadratic_exact(t: f64) -> [f64; 2] {
    let s = 2.0 + 0.5 * (t.sin() - t.cos()) + 0.5 * (-t).exp();
    let y1 = 0.5 * (-1.0 + (1.0 + 4.0 * s).sqrt());
    [y1, y1 * y1]
}

fn options(rtol: f64, dense: bool) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(rtol * 1.0e-4),
        max_steps: 200_000,
        dense_output: dense,
        ..Options::default()
    }
}

#[test]
fn fast_route_agrees_with_the_protected_route_on_the_robertson_dae() {
    let problem = robertson_dae();
    let y0 = [1.0, 0.0, 0.0];
    let span = (0.0, 4.0e4);
    let opts = options(1.0e-7, true);
    let default_run = Rodas5p::solve(&problem, span, &y0, &opts).expect("default");
    let fast = VigilODE::solve_mass_fast(&problem, span, &y0, &opts).expect("fast");
    let enforce_opts = Options {
        interior_error: InteriorError::Enforce,
        ..opts.clone()
    };
    let sequential = Rodas5p::solve(&problem, span, &y0, &enforce_opts).expect("sequential");
    assert!(default_run.is_success() && fast.is_success() && sequential.is_success());
    // Admitted mass requests run on the fast client-dense driver by default, bit-for-bit
    // identical to the explicit entry (Protected vs Performance tier_executed).
    assert_eq!(
        default_run.stats.route.driver_id,
        "rodas5p-fast-client-dense-wfiltered-v1"
    );
    assert_eq!(
        default_run.stats.route.entry_point,
        ENTRY_MASS_FAST_DENSE_INTERIOR
    );
    assert_eq!(default_run.stats.tier_executed, Tier::Protected);
    assert_eq!(fast.stats.route.entry_point, ENTRY_MASS_FAST_DENSE_INTERIOR);
    assert_eq!(fast.stats.tier_executed, Tier::Performance);
    assert!(matches!(
        fast.stats.driver_work,
        DriverWork::FastDense { banded: false, .. }
    ));
    assert_eq!(default_run.t, fast.t);
    assert_eq!(default_run.y, fast.y);
    assert_eq!(default_run.stats.counters, fast.stats.counters);
    assert_eq!(
        sequential.stats.route.driver_id,
        "rodas5p-sequential-dense-v2"
    );
    // Agreement on the continuous extension over six decades of time.
    for k in 0..=46 {
        let t = 10f64.powf(-6.0 + k as f64 * 0.23).min(span.1);
        let (d, a, b) = (
            default_run.at(t).expect("default at"),
            sequential.at(t).expect("sequential at"),
            fast.at(t).expect("fast at"),
        );
        assert_eq!(
            d.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            b.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "default and explicit fast route must match bit-for-bit at t = {t:e}"
        );
        for (x, y) in a.iter().zip(&b) {
            assert!(
                (x - y).abs() <= 2.0e-6 * x.abs().max(1.0e-5),
                "t = {t:e}: {y:e} against {x:e}"
            );
        }
        // The constraint holds on the fast route's landings and in between.
        assert!(
            (b[0] + b[1] + b[2] - 1.0).abs() < 1.0e-6,
            "constraint at t = {t:e}"
        );
    }
    // Work of the same order: the same method on the same local errors.
    let (ps, fs) = (sequential.stats.accepted_steps, fast.stats.accepted_steps);
    assert!(
        fs <= ps + ps / 4 + 4 && ps <= fs + fs / 4 + 4,
        "{fs} against {ps}"
    );
}

#[test]
fn dense_singular_mass_nonautonomous_dae_converges_on_every_output_mode() {
    let y0 = quadratic_exact(0.0);
    let span = (0.0, 6.0);
    for &jacobian in &[true, false] {
        let problem = quadratic_dae(jacobian);
        // Endpoint.
        let end = VigilODE::solve_mass_fast(&problem, span, &y0, &options(1.0e-8, false))
            .expect("endpoint");
        assert!(end.is_success());
        assert_eq!(end.stats.route.entry_point, ENTRY_MASS_FAST_ENDPOINT);
        assert_eq!(end.t, vec![0.0, 6.0]);
        let exact = quadratic_exact(6.0);
        for (a, b) in end.final_state().expect("state").iter().zip(exact) {
            assert!((a - b).abs() < 5.0e-8, "endpoint {a:e} against {b:e}");
        }
        if !jacobian {
            assert!(
                end.stats.finite_difference.rhs_calls > 0,
                "FD Jacobian charged"
            );
        }
        // Dense output with and without the interior control.
        for interior in [InteriorError::WFilteredEnforce, InteriorError::Off] {
            let opts = Options {
                interior_error: interior,
                ..options(1.0e-8, true)
            };
            let dense = VigilODE::solve_mass_fast(&problem, span, &y0, &opts).expect("dense");
            assert!(dense.is_success());
            let expected = if interior == InteriorError::Off {
                ENTRY_MASS_FAST_DENSE
            } else {
                ENTRY_MASS_FAST_DENSE_INTERIOR
            };
            assert_eq!(dense.stats.route.entry_point, expected);
            let mut worst: f64 = 0.0;
            for k in 0..=300 {
                let t = 6.0 * k as f64 / 300.0;
                let y = dense.at(t).expect("at");
                for (a, b) in y.iter().zip(quadratic_exact(t)) {
                    worst = worst.max((a - b).abs());
                }
            }
            assert!(worst < 5.0e-7, "dense error {worst:e} under {interior:?}");
        }
    }
}

#[test]
fn vector_tolerance_and_failed_runs_keep_their_records() {
    let problem = robertson_dae();
    let y0 = [1.0, 0.0, 0.0];
    let opts = Options {
        atol: Atol::Vector(vec![1.0e-10, 1.0e-14, 1.0e-10]),
        ..options(1.0e-6, false)
    };
    let run = VigilODE::solve_mass_fast(&problem, (0.0, 100.0), &y0, &opts).expect("vector atol");
    assert!(run.is_success());
    // A budget of three attempts cannot reach the end: a typed failure with the prefix.
    let short = Options {
        max_steps: 3,
        ..options(1.0e-6, false)
    };
    let failed = VigilODE::solve_mass_fast(&problem, (0.0, 4.0e4), &y0, &short).expect("partial");
    assert!(matches!(failed.status, Status::Failed(_)));
    assert!(failed.stats.stop.is_some());
    assert!(*failed.t.last().expect("prefix") < 4.0e4);
    // Malformed inputs are refused before any callback.
    assert!(matches!(
        VigilODE::solve_mass_fast(&problem, (0.0, 1.0), &[1.0, 0.0], &options(1.0e-6, false)),
        Err(SolveError::InvalidInput(_))
    ));
    assert!(matches!(
        VigilODE::solve_mass_fast(&problem, (1.0, 0.0), &y0, &options(1.0e-6, false)),
        Err(SolveError::InvalidInput(_))
    ));
}

#[test]
fn refusals_are_typed_and_the_frontend_falls_back_to_the_protected_route() {
    let y0 = [1.0, 0.0, 0.0];
    let span = (0.0, 10.0);
    let refused = |problem: &Problem, opts: &Options, reason: MassFastRefusal| {
        match VigilODE::solve_mass_fast(problem, span, &y0, opts) {
            Err(SolveError::InvalidInput(message)) => {
                assert!(message.contains(reason.as_str()), "{message}")
            }
            other => panic!(
                "expected a refusal for {reason:?}, got {:?}",
                other.map(|s| s.status)
            ),
        }
    };
    // No mass matrix.
    let no_mass = Problem::new(3, |_, y, f| {
        f.copy_from_slice(&[-y[0], -y[1], -y[2]]);
        Ok::<(), CallbackError>(())
    })
    .autonomous();
    refused(
        &no_mass,
        &options(1.0e-6, false),
        MassFastRefusal::NoMassMatrix,
    );
    // Products only.
    let products = robertson_dae().jacobian(Jacobian::jvp(|_, _, v, out| {
        out.copy_from_slice(v);
        Ok(())
    }));
    refused(
        &products,
        &options(1.0e-6, false),
        MassFastRefusal::NeedsExplicitJacobian,
    );
    // Events.
    let events = robertson_dae().event(|_, y| y[0] - 0.9, Direction::Either);
    refused(&events, &options(1.0e-6, true), MassFastRefusal::Events);
    // Dense output under Enforce.
    let enforce = Options {
        interior_error: InteriorError::Enforce,
        ..options(1.0e-6, true)
    };
    refused(&robertson_dae(), &enforce, MassFastRefusal::InteriorEnforce);

    // The frontend: the fast route in scope, the protected route outside it.
    let (fast, why) =
        VigilODE::solve_mass(&robertson_dae(), span, &y0, &options(1.0e-6, true)).expect("in");
    assert_eq!(why, None);
    assert_eq!(fast.stats.route.entry_point, ENTRY_MASS_FAST_DENSE_INTERIOR);
    let (fallback, why) =
        VigilODE::solve_mass(&robertson_dae(), span, &y0, &enforce).expect("enforce");
    assert_eq!(why, Some(MassFastRefusal::InteriorEnforce));
    assert_eq!(
        fallback.stats.route.driver_id,
        "rodas5p-sequential-dense-v2"
    );
    assert!(fallback.is_success());
    let (located, why) =
        VigilODE::solve_mass(&events, span, &y0, &options(1.0e-6, true)).expect("events");
    assert_eq!(why, Some(MassFastRefusal::Events));
    assert_eq!(
        located.events.len(),
        1,
        "the protected route locates the event"
    );
    let (plain, why) =
        VigilODE::solve_mass(&no_mass, span, &y0, &options(1.0e-6, false)).expect("no mass");
    assert_eq!(why, Some(MassFastRefusal::NoMassMatrix));
    assert!(plain.is_success());
}
