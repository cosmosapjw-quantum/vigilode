#![cfg(feature = "polynomial-events")]

use vigilode::polynomial_events::{
    AffineFactor, DeclaredPolynomial, EventTerm, PolynomialEventPolicy, PolynomialEventSpec,
};
use vigilode::{
    Atol, CallbackError, Direction, InteriorError, Jacobian, Options, Problem, Rodas5p,
};

fn e4_problem() -> Problem {
    let omega = 3.0_f64;
    let zeta = 0.05_f64;
    Problem::new(2, move |_t, y, dy| -> Result<(), CallbackError> {
        dy[0] = y[1];
        dy[1] = -omega * omega * y[0] - 2.0 * zeta * omega * y[1];
        Ok(())
    })
    .jacobian(Jacobian::dense(
        move |_t, _y, out| -> Result<(), CallbackError> {
            out[0] = 0.0;
            out[1] = 1.0;
            out[2] = -omega * omega;
            out[3] = -2.0 * zeta * omega;
            Ok(())
        },
    ))
}

fn e5_problem() -> Problem {
    Problem::new(2, |_t, y, dy| -> Result<(), CallbackError> {
        dy[0] = y[1];
        dy[1] = -y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(
        |_t, _y, out| -> Result<(), CallbackError> {
            out[0] = 0.0;
            out[1] = 1.0;
            out[2] = -1.0;
            out[3] = 0.0;
            Ok(())
        },
    ))
}

fn opts(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar((0.01 * rtol).max(1.0e-12)),
        max_steps: 100_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        ..Default::default()
    }
}

#[test]
fn rl_n6_default_off_bit_identical_and_e4_filter_above_90_percent() {
    let p = e4_problem();
    let o = opts(1.0e-8);
    let spec = PolynomialEventSpec {
        polynomial: DeclaredPolynomial::new(vec![EventTerm {
            coefficient: 1.0,
            factors: vec![AffineFactor::component(0, 0.25)],
        }])
        .unwrap(),
        direction: Direction::Either,
        terminal: false,
    };

    let base_a = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 20.0),
        &[1.0, 0.0],
        &o,
        &spec,
        PolynomialEventPolicy::default(),
    )
    .unwrap();
    let base_b = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 20.0),
        &[1.0, 0.0],
        &o,
        &spec,
        PolynomialEventPolicy {
            interval_filter: false,
            touch_tolerance: None,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(base_a.trace.filtered_steps, 0);
    assert_eq!(base_b.trace.filtered_steps, 0);
    assert_eq!(
        serde_json::to_string(&base_a.solution).unwrap(),
        serde_json::to_string(&base_b.solution).unwrap(),
        "default-off policy must produce bit-identical solution"
    );
    assert_eq!(base_a.trace.inspected_steps, base_b.trace.inspected_steps);
    assert_eq!(base_a.trace.slabs.len(), base_b.trace.slabs.len());
    assert_eq!(base_a.solution.events.len(), 9);

    // Deterministic explicit route also verifies full trace bit-identity (no Portfolio timing).
    let det_a = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 20.0),
        &[1.0, 0.0],
        &o,
        &spec,
        PolynomialEventPolicy {
            route: Some(vigilode::polynomial_events::RootRoute::NativeBernstein),
            ..Default::default()
        },
    )
    .unwrap();
    let det_b = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 20.0),
        &[1.0, 0.0],
        &o,
        &spec,
        PolynomialEventPolicy {
            route: Some(vigilode::polynomial_events::RootRoute::NativeBernstein),
            interval_filter: false,
            touch_tolerance: None,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        serde_json::to_string(&det_a).unwrap(),
        serde_json::to_string(&det_b).unwrap(),
        "deterministic default-off trace must be bit-identical"
    );

    let fast = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 20.0),
        &[1.0, 0.0],
        &o,
        &spec,
        PolynomialEventPolicy {
            interval_filter: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(fast.solution.is_success());
    assert_eq!(fast.solution.events.len(), det_a.solution.events.len());
    for (ed, ef) in det_a
        .solution
        .events
        .iter()
        .zip(fast.solution.events.iter())
    {
        assert_eq!(
            ed.t.to_bits(),
            ef.t.to_bits(),
            "dyadic fast-filter event time must match exact dyadic Sturm bit-for-bit"
        );
        assert_eq!(ed.direction, ef.direction);
    }
    let filter_rate = fast.trace.filtered_steps as f64 / fast.trace.inspected_steps as f64;
    assert!(
        filter_rate >= 0.90,
        "E4 interval filter rate must be >= 90%, got {:.4} ({}/{})",
        filter_rate,
        fast.trace.filtered_steps,
        fast.trace.inspected_steps
    );
}

#[test]
fn rl_n6_e5_double_crossings_and_certified_near_tangency_touch() {
    let p = e5_problem();
    let o = opts(1.0e-7);

    // Event B: y[0] - 0.9999 -> 4 substep double crossings around pi/2 and 5*pi/2.
    let spec_b = PolynomialEventSpec {
        polynomial: DeclaredPolynomial::new(vec![EventTerm {
            coefficient: 1.0,
            factors: vec![AffineFactor::component(0, 0.9999)],
        }])
        .unwrap(),
        direction: Direction::Either,
        terminal: false,
    };
    let rb_default = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 10.0),
        &[0.0, 1.0],
        &o,
        &spec_b,
        PolynomialEventPolicy {
            route: Some(vigilode::polynomial_events::RootRoute::NativeBernstein),
            ..Default::default()
        },
    )
    .unwrap();
    let rb_fast = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 10.0),
        &[0.0, 1.0],
        &o,
        &spec_b,
        PolynomialEventPolicy {
            interval_filter: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rb_default.solution.events.len(), 4);
    assert_eq!(rb_fast.solution.events.len(), 4);
    for (a, b) in rb_default
        .solution
        .events
        .iter()
        .zip(rb_fast.solution.events.iter())
    {
        assert_eq!(a.t.to_bits(), b.t.to_bits());
        assert_eq!(a.direction, b.direction);
    }

    // Event A (quadratic grazing): (y[0] - 1.0)^2 with declared touch_tolerance.
    let spec_a = PolynomialEventSpec {
        polynomial: DeclaredPolynomial::new(vec![EventTerm {
            coefficient: 1.0,
            factors: vec![
                AffineFactor::component(0, 1.0),
                AffineFactor::component(0, 1.0),
            ],
        }])
        .unwrap(),
        direction: Direction::Either,
        terminal: false,
    };
    let ra_touch = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 10.0),
        &[0.0, 1.0],
        &o,
        &spec_a,
        PolynomialEventPolicy {
            interval_filter: true,
            touch_tolerance: Some(1.0e-6),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(ra_touch.solution.is_success());
    assert_eq!(
        ra_touch.solution.events.len(),
        2,
        "expected 2 grazing touches near pi/2 and 5*pi/2, got {:?}",
        ra_touch.solution.events
    );
    let expected_peaks = [
        std::f64::consts::FRAC_PI_2,
        5.0 * std::f64::consts::FRAC_PI_2,
    ];
    for (ev, &t_ref) in ra_touch.solution.events.iter().zip(expected_peaks.iter()) {
        assert_eq!(ev.direction, Direction::Touch);
        assert!(
            (ev.t - t_ref).abs() < 1.0e-3,
            "touch event t={} too far from {}",
            ev.t,
            t_ref
        );
    }

    // Event A (linear grazing): y[0] - 1.0 with declared touch_tolerance.
    let spec_a_lin = PolynomialEventSpec {
        polynomial: DeclaredPolynomial::new(vec![EventTerm {
            coefficient: 1.0,
            factors: vec![AffineFactor::component(0, 1.0)],
        }])
        .unwrap(),
        direction: Direction::Either,
        terminal: false,
    };
    let ra_lin = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 10.0),
        &[0.0, 1.0],
        &o,
        &spec_a_lin,
        PolynomialEventPolicy {
            interval_filter: true,
            touch_tolerance: Some(1.0e-3),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(ra_lin.solution.is_success());
    assert_eq!(ra_lin.solution.events.len(), 2);
    for (ev, &t_ref) in ra_lin.solution.events.iter().zip(expected_peaks.iter()) {
        assert_eq!(ev.direction, Direction::Touch);
        assert!((ev.t - t_ref).abs() < 1.0e-3);
    }

    // Non-grazing control: y[0] - 1.5 has neither crossing nor touch even with touch_tolerance.
    let spec_far = PolynomialEventSpec {
        polynomial: DeclaredPolynomial::new(vec![EventTerm {
            coefficient: 1.0,
            factors: vec![AffineFactor::component(0, 1.5)],
        }])
        .unwrap(),
        direction: Direction::Either,
        terminal: false,
    };
    let r_far = Rodas5p::solve_polynomial_event(
        &p,
        (0.0, 10.0),
        &[0.0, 1.0],
        &o,
        &spec_far,
        PolynomialEventPolicy {
            interval_filter: true,
            touch_tolerance: Some(1.0e-3),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(r_far.solution.events.is_empty());
    assert_eq!(r_far.trace.filtered_steps, r_far.trace.inspected_steps);
}
