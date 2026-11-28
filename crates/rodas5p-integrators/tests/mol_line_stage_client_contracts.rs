use rodas5p_core::{WorkCounters, rodas5p_coefficients, safe_l2};
use rodas5p_integrators::{
    StageLinearSystem,
    mol::{self, Boundary, CartesianGrid, CartesianLaplacian, MolOperator},
    stage_clients::krylov::{
        KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, StageStoppingRule,
    },
};
use std::sync::Arc;
fn op() -> Arc<dyn MolOperator> {
    Arc::new(
        CartesianLaplacian::new(
            CartesianGrid::new(&[64], &[1.], &[Boundary::Periodic]).unwrap(),
            &[1.],
        )
        .unwrap(),
    )
}
#[test]
fn one_dimensional_line_is_exact_preconditioner() {
    let o = op();
    let p = mol::ode_problem(o.clone()).unwrap();
    let n = o.dimension();
    let y = vec![0.; n];
    let rhs: Vec<_> = (0..n)
        .map(|i| (i as f64 * 1.73).cos() + 0.2 * (i as f64 * 0.137).sin())
        .collect();
    let rule = StageStoppingRule::protected_production().unwrap();
    let mut opts = PerStageGmresOptions::baseline();
    opts.recompute_final = true;
    let s = 1. / (0.02 * rodas5p_coefficients().unwrap().gamma);
    let mut b = rhs.clone();
    let mut c = WorkCounters::default();
    let mut base = KrylovStageClient::per_stage(n, rule, opts, KrylovPreconditioner::None).unwrap();
    base.linearize(&p, 0., &y, &mut c).unwrap();
    base.factor(s, &mut c).unwrap();
    base.solve_in_place(&mut b, &mut c).unwrap();
    let mut x = rhs.clone();
    let mut w = WorkCounters::default();
    let mut pc = KrylovStageClient::per_stage_line(o.clone(), 0, rule, opts).unwrap();
    pc.linearize(&p, 0., &y, &mut w).unwrap();
    pc.factor(s, &mut w).unwrap();
    pc.solve_in_place(&mut x, &mut w).unwrap();
    let mut r = vec![0.; n];
    o.jvp_into(0., &y, &x, &mut r).unwrap();
    for i in 0..n {
        r[i] = rhs[i] - (s * x[i] - r[i]);
    }
    assert!(safe_l2(&r) <= rule.threshold(s, safe_l2(&rhs)).unwrap());
    assert!(
        w.preconditioner_apps > 0,
        "line factor must be used in the actual stage client"
    );
    assert_eq!(w.direct_factorizations, 1);
    assert_eq!(w.linear_iterations, 1);
    assert!(c.linear_iterations > w.linear_iterations);
}
#[test]
fn absent_axis_is_refused() {
    let o = op();
    assert!(
        KrylovStageClient::per_stage_line(
            o,
            1,
            StageStoppingRule::protected_production().unwrap(),
            PerStageGmresOptions::baseline()
        )
        .is_err()
    );
}
