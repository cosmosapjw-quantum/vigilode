use rodas5p_core::{WorkCounters, safe_l2};
use rodas5p_integrators::{
    StageLinearSystem,
    mol::{self, Boundary, CartesianGrid, CartesianLaplacian, MolOperator},
    stage_clients::krylov::{
        KrylovStageClient, LineAxisPolicy, PerStageGmresOptions, StageStoppingRule,
    },
};
use std::sync::Arc;
fn source(cells: &[usize], d: &[f64]) -> Arc<dyn MolOperator> {
    Arc::new(
        CartesianLaplacian::new(
            CartesianGrid::new(
                cells,
                &vec![1.; cells.len()],
                &vec![Boundary::Periodic; cells.len()],
            )
            .unwrap(),
            d,
        )
        .unwrap(),
    )
}
fn client(o: Arc<dyn MolOperator>, direct: bool, reuse: bool) -> KrylovStageClient {
    let mut opt = PerStageGmresOptions::baseline();
    opt.recompute_final = true;
    KrylovStageClient::per_stage_line_auto(
        o,
        StageStoppingRule::protected_production().unwrap(),
        opt,
        LineAxisPolicy::CostAware,
        direct,
        reuse,
    )
    .unwrap()
}
#[test]
fn chooses_stiff_second_axis() {
    let o = source(&[8, 32], &[0.001, 1.]);
    let p = mol::ode_problem(o.clone()).unwrap();
    let mut c = client(o.clone(), false, false);
    let mut w = WorkCounters::default();
    let y = vec![0.; o.dimension()];
    c.linearize(&p, 0., &y, &mut w).unwrap();
    c.factor(200., &mut w).unwrap();
    assert_eq!(
        c.stats().line_last_axis,
        Some(1),
        "selector must choose the stiff second axis"
    );
}
#[test]
fn direct_exact_line_and_shift_identity() {
    let o = source(&[64], &[1.]);
    let p = mol::ode_problem(o.clone()).unwrap();
    let mut c = client(o.clone(), true, true);
    let n = o.dimension();
    let y = vec![0.; n];
    let rhs: Vec<_> = (0..n).map(|i| (i as f64 * 0.37).sin()).collect();
    let mut w = WorkCounters::default();
    c.linearize(&p, 0., &y, &mut w).unwrap();
    c.factor(200., &mut w).unwrap();
    let mut x = rhs.clone();
    c.solve_in_place(&mut x, &mut w).unwrap();
    assert_eq!(
        w.linear_iterations, 0,
        "exact direct path must skip Arnoldi"
    );
    assert_eq!(c.stats().line_direct_accepts, 1);
    let mut r = vec![0.; n];
    o.jvp_into(0., &y, &x, &mut r).unwrap();
    for i in 0..n {
        r[i] = rhs[i] - (200. * x[i] - r[i]);
    }
    assert!(
        safe_l2(&r)
            <= StageStoppingRule::protected_production()
                .unwrap()
                .threshold(200., safe_l2(&rhs))
                .unwrap()
    );
    c.linearize(&p, 0.1, &vec![1.; n], &mut w).unwrap();
    c.factor(200., &mut w).unwrap();
    assert_eq!(c.stats().line_factor_reuses, 1);
    assert_eq!(w.direct_factorizations, 1);
    c.factor(201., &mut w).unwrap();
    assert_eq!(w.direct_factorizations, 2);
}
#[test]
fn nonlinear_refresh_refactors_even_at_same_shift() {
    use rodas5p_integrators::mol::AllenCahn;
    let o: Arc<dyn MolOperator> = Arc::new(
        AllenCahn::new(
            CartesianGrid::new(&[32], &[1.], &[Boundary::NeumannZero]).unwrap(),
            0.1,
        )
        .unwrap(),
    );
    let p = mol::ode_problem(o.clone()).unwrap();
    let mut c = client(o.clone(), true, true);
    let mut w = WorkCounters::default();
    let n = o.dimension();
    c.linearize(&p, 0., &vec![0.2; n], &mut w).unwrap();
    c.factor(200., &mut w).unwrap();
    c.linearize(&p, 0., &vec![0.7; n], &mut w).unwrap();
    c.factor(200., &mut w).unwrap();
    assert_eq!(w.direct_factorizations, 2);
    assert_eq!(c.stats().line_factor_reuses, 0);
    let rhs: Vec<_> = (0..n).map(|i| (i as f64 * 0.31).cos()).collect();
    let mut x = rhs.clone();
    c.solve_in_place(&mut x, &mut w).unwrap();
    let mut r = vec![0.; n];
    o.jvp_into(0., &vec![0.7; n], &x, &mut r).unwrap();
    for i in 0..n {
        r[i] = rhs[i] - (200. * x[i] - r[i]);
    }
    assert!(
        safe_l2(&r)
            <= StageStoppingRule::protected_production()
                .unwrap()
                .threshold(200., safe_l2(&rhs))
                .unwrap()
    );
}
#[test]
fn wrong_preconditioner_source_cannot_authorize_direct_return() {
    let declared = source(&[32], &[0.1]);
    let actual = source(&[32], &[0.12]);
    let p = mol::ode_problem(actual.clone()).unwrap();
    let mut c = client(declared, true, true);
    let n = actual.dimension();
    let y = vec![0.; n];
    let mut w = WorkCounters::default();
    let rhs: Vec<_> = (0..n).map(|i| (i as f64 * 0.31).cos()).collect();
    let mut x = rhs.clone();
    c.linearize(&p, 0., &y, &mut w).unwrap();
    c.factor(200., &mut w).unwrap();
    c.solve_in_place(&mut x, &mut w).unwrap();
    assert_eq!(c.stats().line_direct_refusals, 1);
    assert_eq!(c.stats().line_direct_accepts, 0);
    assert!(w.linear_iterations > 0);
    let mut r = vec![0.; n];
    actual.jvp_into(0., &y, &x, &mut r).unwrap();
    for i in 0..n {
        r[i] = rhs[i] - (200. * x[i] - r[i]);
    }
    assert!(
        safe_l2(&r)
            <= StageStoppingRule::protected_production()
                .unwrap()
                .threshold(200., safe_l2(&rhs))
                .unwrap()
    );
}
