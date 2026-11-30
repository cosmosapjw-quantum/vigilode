use rodas5p_core::{
    directed::Interval,
    frg_connection::{Space, Stamp},
    residual_gain::FrozenMetric,
};
use rodas5p_integrators::frg_adapters::*;
fn space(id: u64) -> Space {
    Space {
        id,
        units: id,
        metric: FrozenMetric::new(&[1.]).unwrap(),
    }
}
fn stamp() -> Stamp {
    Stamp {
        run: 1,
        attempt: 2,
        stage: 0,
        iterate: 0,
        epoch: 7,
    }
}
fn chart() -> SquareChart {
    SquareChart::new(
        space(1),
        space(2),
        Interval::new(0.125, 4.).unwrap(),
        stamp(),
    )
    .unwrap()
}
#[test]
fn nonlinear_flow_descent_does_not_imply_numerical_descent() {
    let c = chart();
    let d = c
        .compare(stamp(), Field::Decay { lambda: -1. }, 1., 1., true)
        .unwrap();
    assert!(d.defect.contains(-1. / 12.));
    let d = c
        .compare(stamp(), Field::Translation, 1., 0.25, true)
        .unwrap();
    assert!(d.defect.contains(-5. / 48.));
}

use serde_json::{Value, json};
fn iv(x: Interval) -> Value {
    json!([x.lo, x.hi])
}
fn coordinate_record(model: &str, h: f64, c: &CoordinateResult) -> Value {
    json!({"model":model,"h":h,"y":1.0,"source":iv(c.source_step),"target":iv(c.target_step),
 "q_source":iv(c.source_readout),"defect":iv(c.defect),"flow_source":iv(c.exact_flow_source),"flow_readout":iv(c.exact_flow_readout),
 "similarity":iv(c.similarity),"curvature":iv(c.curvature),"jacobian":iv(c.transformed_jacobian),
 "source_denominator":iv(c.source_denominator),"target_denominator":iv(c.target_denominator),
 "stored_source":c.stored_source,"stored_target":c.stored_target,"stored_defect":c.stored_defect,
 "stored_vector_readout_defect":iv(c.stored_vector_readout_defect),"evaluation_defect":iv(c.evaluation_defect),
 "reference_step_discrepancy":iv(c.reference_step_discrepancy),"source_flow_defect":iv(c.source_flow_defect),
 "target_flow_defect":iv(c.target_flow_defect),"readout_lipschitz_upper":c.readout_lipschitz_upper,"connection_majorant":c.connection_majorant,
 "source_id":c.source_space().id,"target_id":c.output_space().id,"epoch":c.stamp().epoch,"work":c.work})
}
#[test]
fn fixed_four_step_size_sweep_preserves_signed_defect_and_curvature() {
    let c = chart();
    for (name, field, hs) in [
        (
            "Decay",
            Field::Decay { lambda: -1. },
            [1., 0.5, 0.25, 0.125],
        ),
        (
            "Translation",
            Field::Translation,
            [0.25, 0.125, 0.0625, 0.03125],
        ),
    ] {
        let mut prev = f64::INFINITY;
        for h in hs {
            let d = c.compare(stamp(), field, 1., h, true).unwrap();
            assert!(d.defect.hi < 0. && d.defect.mag() < prev);
            prev = d.defect.mag();
            assert!(d.connection_majorant >= d.defect.mag());
            assert_eq!(d.output_space(), space(2));
            assert_eq!(d.source_space(), space(1));
            assert_eq!(d.stamp(), stamp());
            assert_eq!(d.work.shifted_scalar_solves, 2);
            assert!(!d.curvature.contains(0.));
            if name == "Decay" {
                assert_eq!(d.transformed_jacobian, Interval::point(-2.).unwrap());
            } else {
                assert_eq!(d.transformed_jacobian, Interval::point(1.).unwrap());
            }
            println!("N10_COORD {}", coordinate_record(name, h, &d));
        }
    }
}
#[test]
fn invalid_chart_and_same_start_or_shift_are_rejected() {
    let c = chart();
    let st = stamp();
    assert_eq!(
        c.compare(st, Field::Translation, 1., 0.25, false)
            .unwrap_err(),
        Failure::MissingCurvature
    );
    assert_eq!(
        c.compare(st, Field::Translation, 1., 1., true).unwrap_err(),
        Failure::Shift
    );
    assert_eq!(
        c.compare(st, Field::Decay { lambda: -1. }, 0., 0.25, true)
            .unwrap_err(),
        Failure::Domain
    );
    assert_eq!(
        c.compare(st, Field::Decay { lambda: -1. }, -1., 0.25, true)
            .unwrap_err(),
        Failure::Domain
    );
    assert_eq!(
        c.compare(st, Field::Decay { lambda: -1. }, 1.1, 0.25, true)
            .unwrap_err(),
        Failure::InexactStart
    );
    let narrow =
        SquareChart::new(space(1), space(2), Interval::new(0.9, 1.1).unwrap(), st).unwrap();
    assert_eq!(
        narrow
            .compare(st, Field::Translation, 1., 0.25, true)
            .unwrap_err(),
        Failure::Domain
    );
    assert_eq!(
        SquareChart::new(space(1), space(1), Interval::new(0.125, 4.).unwrap(), st).unwrap_err(),
        Failure::SpaceMismatch
    );
    let stale = Stamp { epoch: 8, ..st };
    assert_eq!(
        c.compare(stale, Field::Translation, 1., 0.25, true)
            .unwrap_err(),
        Failure::StaleContext
    );
    assert_eq!(
        c.compare(st, Field::Translation, f64::NAN, 0.25, true)
            .unwrap_err(),
        Failure::Nonfinite
    );
}
fn event(a: f64, b: f64, margin: f64) -> Crossing {
    Crossing::bind(
        space(1),
        stamp(),
        a,
        b,
        1.,
        Interval::new(-a / 2., -a / 4.).unwrap(),
        margin,
    )
    .unwrap()
}
#[test]
fn same_event_timing_and_dual_transport_with_margin_sweep() {
    for (a, b) in [(1., 2.), (0.5, 2.), (0.25, 2.), (0.125, 2.), (1., 1.)] {
        let c = event(a, b, 0.125);
        let d = event_derivative(stamp(), Transition::PhysicalEvent(&c), 3.).unwrap();
        assert_eq!(d.status(), DerivativeStatus::DerivativeOnly);
        assert_eq!(d.require_finite_error(), Err(Failure::MissingRemainder));
        assert_eq!(d.denominator(), Interval::point(a).unwrap());
        assert_eq!(d.saltation(), Interval::point(b / a).unwrap());
        assert_eq!(d.reset_jacobian(), Interval::point(1.).unwrap());
        assert_eq!(d.dual_minus(), Interval::point(3. * b / a).unwrap());
        assert_eq!(d.event_time(), Interval::new(0.25, 0.5).unwrap());
        let x0 = -3. * a / 8.;
        let delta = a / 16.;
        let f = c.finite_transport(stamp(), x0, delta, 3.).unwrap();
        assert_eq!(f.status(), FiniteStatus::ExactAffineSameEventNeighborhood);
        assert_eq!(f.remainder(), Interval::point(0.).unwrap());
        assert_eq!(f.endpoint_difference(), Interval::point(b / 16.).unwrap());
        assert_eq!(f.time_difference(), Interval::point(-1. / 16.).unwrap());
        assert_eq!(f.goal_difference(), Interval::point(3. * b / 16.).unwrap());
        assert_eq!(f.linear_transport(), f.endpoint_difference());
        let dr = serde_json::to_value(d.receipt()).unwrap();
        let fr = serde_json::to_value(f.receipt()).unwrap();
        assert_eq!(dr["finite_error_certificate"], false);
        assert!(dr.get("remainder").is_none());
        assert_eq!(fr["finite_error_certificate"], true);
        assert_eq!(fr["remainder"], json!([0., 0.]));
        println!(
            "N10_EVENT {}",
            json!({"a":a,"b":b,"derivative":dr,"finite":fr})
        );
    }
}
#[test]
fn grazing_or_missing_isolation_never_mints_a_derivative() {
    let n = Interval::new(-0.5, -0.25).unwrap();
    let s = space(1);
    let st = stamp();
    assert_eq!(
        Crossing::bind(s, st, 0., 2., 1., n, 0.125).unwrap_err(),
        Failure::Transversality
    );
    assert_eq!(
        Crossing::bind(s, st, 0.0625, 2., 1., n, 0.125).unwrap_err(),
        Failure::Transversality
    );
    assert_eq!(
        Crossing::bind(s, st, 1., 2., 0.5, n, 0.125).unwrap_err(),
        Failure::SameEvent
    );
    assert_eq!(
        Crossing::bind(s, st, 1., -2., 1., n, 0.125).unwrap_err(),
        Failure::SameEvent
    );
    assert_eq!(
        Crossing::bind(s, st, 1., 2., 1., Interval::new(-0.5, 0.).unwrap(), 0.125).unwrap_err(),
        Failure::SameEvent
    );
    assert_eq!(
        event_derivative(st, Transition::AlgorithmicTransition, 1.).unwrap_err(),
        Failure::WrongCategory
    );
    let c = event(1., 2., 0.125);
    assert_eq!(
        event_derivative(
            Stamp { iterate: 1, ..st },
            Transition::PhysicalEvent(&c),
            1.
        )
        .unwrap_err(),
        Failure::StaleContext
    );
    assert_eq!(
        c.finite_transport(st, -0.375, 0.5, 3.).unwrap_err(),
        Failure::SameEvent
    );
    assert_eq!(
        c.finite_transport(st, -0.125, 0., 3.).unwrap_err(),
        Failure::SameEvent
    );
    assert_eq!(
        c.finite_transport(Stamp { epoch: 8, ..st }, -0.375, 0.0625, 3.)
            .unwrap_err(),
        Failure::StaleContext
    );
}
