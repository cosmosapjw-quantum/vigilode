use rodas5p_core::{LinearMethod, LinearSolverConfig, PreconditionerKind, directed::Interval};
use rodas5p_integrators::frg_reconstruction_goal::*;
use serde_json::{Value, json};
fn options(depth: u8) -> Options {
    Options {
        coverage: Coverage::WholeSlab,
        path: ErrorPath::ReconstructionOnly,
        domain: [Interval::new(-4., 4.).unwrap(); 2],
        candidate_radius: 0.75,
        depth,
    }
}
fn constant(t0: f64, t1: f64, y: [f64; 2], m: Metric) -> Slab {
    let mut c = [[0.; 5]; 2];
    c[0][0] = y[0];
    c[1][0] = y[1];
    Slab::declared(t0, t1, c, m).unwrap()
}
fn linear_goal() -> Goal {
    Goal {
        linear: [1., 0.],
        quadratic: 0.,
    }
}
fn zero_model() -> Model {
    Model {
        matrix: [[0.; 2]; 2],
        offset: [0.; 2],
        quadratic: 0.,
    }
}
fn iv(x: Interval) -> Value {
    json!([x.lo, x.hi])
}
fn vecv(x: [Interval; 2]) -> Value {
    json!(x.map(iv))
}
fn matv(x: [[Interval; 2]; 2]) -> Value {
    json!(x.map(vecv))
}
fn power<const K: usize>(x: [[Interval; K]; 2]) -> Value {
    json!(
        x.iter()
            .map(|v| v.iter().copied().map(iv).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    )
}
fn export(g: &ResultNumbers) -> Value {
    json!({"center":g.center,"radius":g.radius,"interval":iv(g.interval),"ideal_interval":iv(g.ideal_interval),
 "initial":iv(g.initial_pairing),"residual_pairing":iv(g.residual_pairing),"jump_pairing":iv(g.jump_pairing),
 "terminal_evaluation":iv(g.terminal_evaluation),"pairing_radius":g.pairing_radius,
 "nonlinear_radius":g.nonlinear_radius,"dual_radius":g.dual_radius,"terminal_dual_radius":g.terminal_dual_radius,
 "terminal_remainder":g.terminal_remainder,"terminal_weighted_radius":g.terminal_weighted_radius,
 "terminal_euclidean_radius":g.terminal_euclidean_radius,"forward_goal_bound":g.forward_goal_bound,"computed_goal":g.computed_goal,
 "cells":g.cells.iter().map(|c|json!({"slab":c.slab,"theta":iv(c.theta),"time":iv(c.time),"curve":vecv(c.curve),"residual":vecv(c.residual),
 "jacobian_tube":matv(c.jacobian_tube),"H":matv(c.metric),"Hdot":matv(c.metric_dot),"weight":iv(c.weight),
 "observer_mu":c.observer_mu,"mu":c.mu,"rho":c.rho,"before":c.before,"after":c.after,
 "whole_radius":c.whole_radius,"euclidean_radius":c.euclidean_radius,"dual_residual":vecv(c.dual_residual),
 "nonlinear_radius":c.nonlinear_radius,"dual_radius":c.dual_radius})).collect::<Vec<_>>(),
 "jumps":g.jumps.iter().map(|j|json!({"boundary":j.boundary,"time":j.time,"jump":vecv(j.jump),"weight_plus":iv(j.weight_plus),
 "observer_factor":j.observer_factor,"factor":j.factor,"before":j.before,"after":j.after,"pairing":iv(j.pairing)})).collect::<Vec<_>>(),
 "slabs":g.slabs.iter().map(|s|json!({"t0":s.t0,"t1":s.t1,"h":s.h,"start":s.start,"end":s.end,"power":power(s.power),
 "residual_power":power(s.residual_power),"dual_start":s.dual_start,"dual_end":s.dual_end,
 "signed_integral":iv(s.signed_integral),"scale":s.metric.scale,"rate":s.metric.rate})).collect::<Vec<_>>(),"work":g.work})
}
#[test]
fn nonlinear_attached_fixture_correction_not_optional() {
    let mut m = zero_model();
    m.quadratic = 1.;
    let s = constant(0., 0.25, [1., 0.], Metric::IDENTITY);
    for depth in [0, 3] {
        let g = enclose(
            m,
            std::slice::from_ref(&s),
            &[],
            [1., 0.],
            &[[1., 0.]; 2],
            linear_goal(),
            options(depth),
        )
        .unwrap();
        assert_eq!(g.residual_pairing, Interval::point(0.25).unwrap());
        assert_eq!(g.center, 0.25);
        assert!(g.interval.contains(1. / 3.) && g.radius >= 1. / 12.);
        assert!(g.nonlinear_radius > 0. && g.dual_radius > 0.);
        assert!(g.cells.iter().all(|c| c.whole_radius < 0.75));
        assert_eq!(g.work.observer_slabs, 1u64 << depth);
        println!(
            "N09_CASE {}",
            json!({"id":"nonlinear","depth":depth,"numbers":export(&g)})
        );
    }
}
#[test]
fn pure_state_jump_retains_negative_sign() {
    let s = [
        constant(0., 0.5, [0.; 2], Metric::IDENTITY),
        constant(0.5, 1., [0.125, 0.], Metric::IDENTITY),
    ];
    let g = enclose(
        zero_model(),
        &s,
        &[Boundary {
            state_jump: true,
            metric_jump: false,
        }],
        [0.; 2],
        &[[1., 0.]; 3],
        linear_goal(),
        options(0),
    )
    .unwrap();
    assert_eq!(g.interval, Interval::point(-0.125).unwrap());
    assert_eq!(g.jump_pairing, Interval::point(-0.125).unwrap());
    assert_eq!(g.residual_pairing, Interval::point(0.).unwrap());
    assert_eq!(g.jumps[0].jump[0], Interval::point(-0.125).unwrap());
    println!(
        "N09_CASE {}",
        json!({"id":"jump","depth":0,"numbers":export(&g)})
    );
}
#[test]
fn moving_metric_and_exact_endpoint_factor() {
    let m = Model {
        matrix: [[-0.5, 0.], [0., -0.5]],
        offset: [0.; 2],
        quadratic: 0.,
    };
    let s = [
        constant(
            0.,
            0.125,
            [0.; 2],
            Metric {
                scale: 1.,
                rate: 1.,
            },
        ),
        constant(
            0.125,
            0.25,
            [0.; 2],
            Metric {
                scale: 2.,
                rate: 1.,
            },
        ),
    ];
    let g = enclose(
        m,
        &s,
        &[Boundary {
            state_jump: false,
            metric_jump: true,
        }],
        [0.125, 0.],
        &[[1., 0.]; 3],
        linear_goal(),
        options(2),
    )
    .unwrap();
    assert!(
        g.cells
            .iter()
            .all(|c| c.mu >= 0.5 && c.metric_dot[0][0].lo > 0.)
    );
    assert!(g.cells.iter().all(|c| c.observer_mu >= 0.5));
    assert_eq!(g.jumps[0].factor, 2.);
    assert!(g.jumps[0].observer_factor >= 2.);
    let exact = (-0.125f64).exp() / 8.;
    assert!(g.interval.contains(exact));
    assert!(g.terminal_weighted_radius >= 0.125f64.exp() / 4.);
    assert!(g.terminal_euclidean_radius >= exact);
    assert_eq!(g.jump_pairing, Interval::point(0.).unwrap());
    println!(
        "N09_CASE {}",
        json!({"id":"moving","depth":2,"numbers":export(&g)})
    );
}
#[test]
fn nonnormal_2x2_actual_coupling_and_terminal_nonlinearity() {
    let m = Model {
        matrix: [[-1., 2.], [0., -1.]],
        offset: [0.; 2],
        quadratic: 0.,
    };
    let s = [constant(0., 0.25, [0.; 2], Metric::IDENTITY)];
    let goal = Goal {
        linear: [1., 1.],
        quadratic: 1.,
    };
    let g = enclose(
        m,
        &s,
        &[],
        [0., 0.125],
        &[[1., 1.], [0.875, 0.9375]],
        goal,
        options(2),
    )
    .unwrap();
    let y1 = (-0.25f64).exp() / 16.;
    let y2 = (-0.25f64).exp() / 8.;
    assert!(g.interval.contains(y1 + y2 + y1 * y1));
    assert!(g.terminal_dual_radius > 0. && g.terminal_remainder > 0.);
    assert!(g.cells.iter().all(|c| c.mu >= 0.));
    println!(
        "N09_CASE {}",
        json!({"id":"nonnormal","depth":2,"numbers":export(&g)})
    );
}
#[test]
fn missing_leaves_and_non_strict_tube_refused() {
    let s = [
        constant(0., 0.5, [0.; 2], Metric::IDENTITY),
        constant(
            0.5,
            1.,
            [0.125, 0.],
            Metric {
                scale: 2.,
                rate: 0.,
            },
        ),
    ];
    let no = [Boundary {
        state_jump: false,
        metric_jump: false,
    }];
    let yes = [Boundary {
        state_jump: true,
        metric_jump: true,
    }];
    let d = [[1., 0.]; 3];
    let run =
        |b: &[Boundary], o: Options| enclose(zero_model(), &s, b, [0.; 2], &d, linear_goal(), o);
    assert_eq!(run(&[], options(0)).unwrap_err(), Failure::MissingJump);
    assert_eq!(run(&no, options(0)).unwrap_err(), Failure::MissingJump);
    assert_eq!(
        run(
            &[Boundary {
                state_jump: true,
                metric_jump: false
            }],
            options(0)
        )
        .unwrap_err(),
        Failure::MissingMetricJump
    );
    let mut o = options(0);
    o.coverage = Coverage::SampleOnly;
    assert_eq!(run(&yes, o).unwrap_err(), Failure::SampleOnly);
    o = options(0);
    o.path = ErrorPath::AddStageOrDiscrete;
    assert_eq!(run(&yes, o).unwrap_err(), Failure::DuplicateStagePath);
    o = options(0);
    o.candidate_radius = 0.25;
    assert_eq!(run(&yes, o).unwrap_err(), Failure::TubeNotStrict);
    o = options(0);
    o.domain = [Interval::new(-0.1, 0.1).unwrap(); 2];
    assert_eq!(run(&yes, o).unwrap_err(), Failure::TubeOutsideDomain);
    o = options(8);
    assert_eq!(run(&yes, o).unwrap_err(), Failure::ResourceCap);
    let mut coeff = [[0.; 5]; 2];
    coeff[0][0] = 0.125;
    assert_eq!(
        Slab::declared(
            0.,
            0.25,
            coeff,
            Metric {
                scale: 0.,
                rate: 1.
            }
        )
        .unwrap_err(),
        Failure::MetricPath
    );
}
fn lin() -> LinearSolverConfig {
    LinearSolverConfig {
        method: LinearMethod::Gmres,
        restart: 2,
        maxiter: 8,
        preconditioner: PreconditionerKind::None,
        ..Default::default()
    }
}
#[test]
fn native_dense_whole_slab_and_same_trajectory_depth_comparison() {
    let goal = Goal {
        linear: [2., 0.],
        quadratic: 1.,
    };
    let mut previous = None;
    for depth in [0, 3] {
        let mut o = options(depth);
        o.candidate_radius = 0.01;
        let g = native_decay(-2., 0.125, 4, 1., 1., goal, o, &lin()).unwrap();
        let z = (-1f64).exp();
        let actual = z * z + 2. * z - g.numbers.computed_goal;
        assert!(g.numbers.interval.contains(actual));
        assert_eq!(g.numbers.work.native_steps, 4);
        assert_eq!(g.numbers.work.interval_boxes, 4 * (1u64 << depth));
        assert!(
            g.numbers.work.dense.construction_items > 0
                && g.numbers.work.dense.identity_comparison_items > 0
        );
        assert!(
            g.numbers
                .jumps
                .iter()
                .all(|j| j.jump.iter().all(|v| v.mag() == 0.))
        );
        let records=g.records.iter().map(|r|json!({"t0":r.t0,"t1":r.t1,"y0":r.y0,"y1":r.y1,"stages":r.stages,"embedded_wrms":r.error_norm})).collect::<Vec<_>>();
        let identity = json!({"records":records,"native_work":g.numbers.work.native});
        if let Some(old) = previous {
            assert_eq!(old, identity);
        }
        previous = Some(identity);
        println!(
            "N09_CASE {}",
            json!({"id":"native","depth":depth,"records":records,"numbers":export(&g.numbers)})
        );
    }
}
