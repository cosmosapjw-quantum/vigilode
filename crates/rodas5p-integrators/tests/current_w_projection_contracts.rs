use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::{MfStageSolvePolicy, OdeProblem, Rodas5pMfFastWorkspace, RoutingOptions};
use std::sync::Arc;
fn problem(n: usize, rate: f64) -> OdeProblem {
    let f = move |_: f64, y: &[f64], o: &mut [f64]| -> CoreResult<()> {
        for (a, b) in o.iter_mut().zip(y) {
            *a = rate * b;
        }
        Ok(())
    };
    let j = move |_: f64, _: &[f64], v: &[f64], o: &mut [f64]| -> CoreResult<()> {
        for (a, b) in o.iter_mut().zip(v) {
            *a = rate * b;
        }
        Ok(())
    };
    OdeProblem::new(
        "current-w-test",
        n,
        Arc::new(f),
        None,
        None,
        Some(Arc::new(j)),
        None,
        true,
        None,
        None,
    )
    .unwrap()
}
fn one(proj: Option<(usize, f64)>, p: &OdeProblem, h: f64) -> (Vec<f64>, WorkCounters) {
    let mut w = Rodas5pMfFastWorkspace::new(p, &RoutingOptions::default().matrix_free).unwrap();
    w.set_gmres_into(true);
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
        .unwrap();
    w.set_current_w_projection(proj).unwrap();
    let mut c = WorkCounters::default();
    w.attempt(
        p,
        0.,
        &vec![1.; p.dimension],
        h,
        true,
        None,
        1e-9,
        1e-6,
        &mut c,
    )
    .unwrap();
    (w.y_new().to_vec(), c)
}
#[test]
fn rank_one_reuses_actual_image_in_p1() {
    let p = problem(64, -5.);
    let (a, ca) = one(None, &p, 0.02);
    let (b, cb) = one(Some((1, 0.9)), &p, 0.02);
    assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-11));
    assert_eq!(cb.linear_solves, ca.linear_solves);
    assert!(
        cb.recycle_projection_calls > 0,
        "projection must reach real stage driver"
    );
    assert!(
        cb.linear_iterations < ca.linear_iterations,
        "projection must reduce actual Arnoldi columns"
    );
}
#[test]
fn zero_rhs_and_disabled_are_safe() {
    let p = problem(64, 0.);
    let (a, ca) = one(None, &p, 0.02);
    let (b, cb) = one(Some((3, 0.9)), &p, 0.02);
    assert_eq!(a, b);
    assert_eq!(cb.linear_solves, ca.linear_solves);
    assert_eq!(cb.linear_iterations, 0);
}
#[test]
fn incompatible_policy_refused_before_callbacks() {
    let p = problem(64, -5.);
    let mut w = Rodas5pMfFastWorkspace::new(&p, &RoutingOptions::default().matrix_free).unwrap();
    w.set_gmres_into(true);
    assert!(w.set_current_w_projection(Some((8, 0.9))).is_err());
    assert!(w.set_current_w_projection(Some((1, f64::NAN))).is_err());
    w.set_current_w_projection(Some((1, 0.9))).unwrap();
    let mut c = WorkCounters::default();
    let e = w
        .attempt(&p, 0., &vec![1.; 64], 0.02, true, None, 1e-9, 1e-6, &mut c)
        .unwrap_err();
    assert!(e.to_string().contains("current-W projection requires"));
    assert_eq!(c.rhs_calls, 0);
    assert_eq!(c.jvp_calls, 0);
}
#[test]
fn changed_shift_retry_resets_projection_pairs() {
    let p = problem(64, -5.);
    let mut w = Rodas5pMfFastWorkspace::new(&p, &RoutingOptions::default().matrix_free).unwrap();
    w.set_gmres_into(true);
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
        .unwrap();
    w.set_current_w_projection(Some((3, 0.9))).unwrap();
    let y = vec![1.; 64];
    let mut first = WorkCounters::default();
    w.attempt(&p, 0., &y, 0.1, true, None, 1e-9, 1e-6, &mut first)
        .unwrap();
    let mut retry = WorkCounters::default();
    w.attempt(&p, 0., &y, 0.02, true, None, 1e-9, 1e-6, &mut retry)
        .unwrap();
    let (expected, work) = one(Some((3, 0.9)), &p, 0.02);
    assert_eq!(w.y_new(), expected);
    assert_eq!(retry, work);
}
