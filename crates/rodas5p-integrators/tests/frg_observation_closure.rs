use rodas5p_core::{DenseMatrix, direct_solve};
use rodas5p_integrators::{
    frg_observation::*,
    polynomial_resolvent::{
        ExchangeCollisionProvider, PolynomialPhysicalNorm, PolynomialProviderWork,
        PolynomialResolventWorkspace,
    },
};
use serde_json::Value;
fn dm(rows: &[&[f64]]) -> DenseMatrix {
    DenseMatrix::from_vec_rows(rows.iter().map(|r| r.to_vec()).collect()).unwrap()
}
fn num(v: &Value) -> f64 {
    let s = v.as_str().unwrap();
    if let Some((a, b)) = s.split_once('/') {
        a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap()
    } else {
        s.parse().unwrap()
    }
}
fn mat(v: &Value) -> DenseMatrix {
    DenseMatrix::from_vec_rows(
        v.as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_array().unwrap().iter().map(num).collect())
            .collect(),
    )
    .unwrap()
}
fn modes(v: &Value) -> Vec<DenseMatrix> {
    v.as_array().unwrap().iter().map(mat).collect()
}
fn polys(v: &Value) -> Vec<Vec<f64>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_array().unwrap().iter().map(num).collect())
        .collect()
}
fn case(id: &str) -> Value {
    let root: Value = serde_json::from_str(include_str!(
        "../../../research/vigilode_v03/N07/EXACT_RESULTS.json"
    ))
    .unwrap();
    root["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .unwrap()
        .clone()
}
fn family(v: &Value, epoch: u64) -> Family {
    let ports = mat(&v["injection_ports"]);
    let ids = (1..=ports.ncols() as u64).collect();
    Family::new(modes(&v["B"]), mat(&v["C"]), ports, ids, epoch).unwrap()
}
fn bind<'a>(
    f: &'a Family,
    v: &Value,
    lift: Option<DenseMatrix>,
    w: &mut ClosureWork,
) -> Closure<'a> {
    Closure::bind(
        f,
        mat(&v["Q"]),
        lift.unwrap_or_else(|| mat(&v["V_right_inverse"])),
        modes(&v["Bbar"]),
        polys(&v["polynomials_ascending"]),
        polys(&v["reduced_polynomials_ascending"]),
        w,
    )
    .unwrap()
}
fn reference(b: &DenseMatrix, z: f64, rhs: &[f64]) -> Vec<f64> {
    let n = b.nrows();
    let mut a = DenseMatrix::identity(n);
    for i in 0..n {
        for j in 0..n {
            a[(i, j)] -= z * b[(i, j)];
        }
    }
    direct_solve(&a, rhs).unwrap()
}
fn compare(x: &[f64], y: &[f64], tol: f64) {
    assert!(
        x.iter().zip(y).all(|(a, b)| (a - b).abs() <= tol),
        "{x:?} vs {y:?}"
    );
}
#[test]
fn noncommuting_word_and_hidden_full_residual() {
    let v = case("handoff");
    let f = family(&v, 7);
    let mut w = ClosureWork::default();
    let c = bind(&f, &v, None, &mut w);
    assert_eq!(c.rank(), 2);
    assert_eq!(c.dimension(), 3);
    let a = c.prepare(&f, 0, 0.25, 1e-12, 1e6, false, &mut w).unwrap();
    let b = c.prepare(&f, 1, 1., 1e-12, 1e6, false, &mut w).unwrap();
    let rhs = [1., 2., 0.];
    let mut x = [0.; 3];
    let mut y = x;
    let mut ws = ClosureWorkspace::new(3, 2);
    let aa = a
        .apply_reduced(&f, &rhs, &mut x, &mut ws, 1e-12, 1e-11, &mut w)
        .unwrap();
    let bb = b
        .apply_reduced(&f, &x, &mut y, &mut ws, 1e-12, 1e-11, &mut w)
        .unwrap();
    let bs = modes(&v["B"]);
    let refx = reference(&bs[0], 0.25, &rhs);
    let refy = reference(&bs[1], 1., &refx);
    compare(&y, &refy, 1e-12);
    assert_eq!(aa.legacy_status, EstimateStatus::ConditionalF64);
    assert!(aa.legacy_reduced_coordinates);
    assert!(bb.physical_output_intervals[0].contains(refy[0]));
    let mut sentinel = [99.; 3];
    assert_eq!(
        a.apply_reduced(
            &f,
            &[1., 2., 1.],
            &mut sentinel,
            &mut ws,
            1e-12,
            1e-11,
            &mut w
        )
        .unwrap_err(),
        ClosureError::FullResidual
    );
    assert_eq!(sentinel, [99.; 3]);
    let full = a
        .apply_full(
            &f,
            &[1., 2., 1.],
            &mut sentinel,
            &mut ws,
            1e-12,
            1e-11,
            &mut w,
        )
        .unwrap();
    assert_eq!(full.legacy_status, EstimateStatus::ConditionalF64);
    assert!(!full.legacy_reduced_coordinates);
    compare(&sentinel, &reference(&bs[0], 0.25, &[1., 2., 1.]), 1e-12);
    assert!(c.port(&f, 3).unwrap()[..2].iter().all(|x| x.mag() == 0.));
    assert_eq!(c.port(&f, 99).unwrap_err(), ClosureError::MissingPort);
    println!(
        "N07_HANDOFF rank={} word_output={} full_residual={} work={}",
        c.rank(),
        y[0],
        bb.full_residual_upper,
        serde_json::to_string(&w).unwrap()
    );
}
#[test]
fn full_and_near_hidden_pole_refused_even_when_reduced_is_regular() {
    let v = case("handoff");
    let f = family(&v, 7);
    let mut w = ClosureWork::default();
    let c = bind(&f, &v, None, &mut w);
    for z in [-0.25, (-0.25f64).next_up()] {
        assert_eq!(
            c.prepare(&f, 1, z, 1e-12, 1e6, false, &mut w).err(),
            Some(ClosureError::DenominatorMargin)
        );
    }
    assert_eq!(w.full_gain_work.inverse_setups, 0);
}
#[test]
fn retained_rows_family_and_guard_not_forged() {
    let v = case("handoff");
    let f = family(&v, 7);
    let mut w = ClosureWork::default();
    let c = bind(&f, &v, None, &mut w);
    let changed = family(&v, 8);
    assert_eq!(
        c.prepare(&changed, 0, 0.25, 1e-12, 1e6, false, &mut w)
            .err(),
        Some(ClosureError::ChangedFamily)
    );
    assert_eq!(
        c.prepare(&f, 0, 0.25, 1e-12, 1e6, true, &mut w).err(),
        Some(ClosureError::GuardUnproved)
    );
    let s = case("handoff_full_residual");
    let required = family(&s, 7);
    assert_eq!(
        Closure::bind(
            &required,
            mat(&v["Q"]),
            mat(&v["V_right_inverse"]),
            modes(&v["Bbar"]),
            polys(&v["polynomials_ascending"]),
            polys(&v["reduced_polynomials_ascending"]),
            &mut w
        )
        .err(),
        Some(ClosureError::MissingRow)
    );
    let full = bind(&required, &s, None, &mut w);
    assert_eq!(full.rank(), 3);
    assert_eq!(
        full.prepare(&required, 0, 0.25, 1e-12, 1e6, false, &mut w)
            .err(),
        Some(ClosureError::FullDimension)
    );
    let mut bad = modes(&v["Bbar"]);
    bad[0][(0, 1)] = 0.;
    assert_eq!(
        Closure::bind(
            &f,
            mat(&v["Q"]),
            mat(&v["V_right_inverse"]),
            bad,
            polys(&v["polynomials_ascending"]),
            polys(&v["reduced_polynomials_ascending"]),
            &mut w
        )
        .err(),
        Some(ClosureError::Relation)
    );
}
#[test]
fn determinant_not_inverse_gain() {
    let k = 1048576.;
    let f = Family::new(
        vec![dm(&[&[-1., k], &[0., -1.]])],
        dm(&[&[0., 1.]]),
        DenseMatrix::identity(2),
        vec![1, 2],
        7,
    )
    .unwrap();
    let mut w = ClosureWork::default();
    let c = Closure::bind(
        &f,
        dm(&[&[0., 1.]]),
        dm(&[&[0.], &[1.]]),
        vec![dm(&[&[-1.]])],
        vec![vec![1., 2., 1.]],
        vec![vec![1., 1.]],
        &mut w,
    )
    .unwrap();
    assert_eq!(
        c.prepare(&f, 0, 1., 1e-12, 1e3, false, &mut w).err(),
        Some(ClosureError::GainLimit)
    );
    let p = c.prepare(&f, 0, 1., 1e-12, 1e6, false, &mut w).unwrap();
    assert!(p.gains().0 >= 262144.5);
    println!(
        "N07_NONNORMAL det=4 full_gain={} reduced_gain={}",
        p.gains().0,
        p.gains().1
    );
}
#[test]
fn actual_exchange_family_observation_is_not_full_solve() {
    let v = case("exchange_totals");
    let f = family(&v, 7);
    let mut w = ClosureWork::default();
    let c = bind(&f, &v, None, &mut w);
    assert_eq!(c.rank(), 2);
    // Inputs are separate even if their projected columns coincide.
    assert_eq!(c.port(&f, 1).unwrap()[0], c.port(&f, 2).unwrap()[0]);
    let rhs = [0.75, 0.25, 0.25, 0.75];
    let mut ws = ClosureWorkspace::new(4, 2);
    for (i, (a, b)) in [(2., 1.), (1., 2.)].into_iter().enumerate() {
        let p = c.prepare(&f, i, 0.25, 1e-12, 1e6, false, &mut w).unwrap();
        let mut x = [99.; 4];
        let mut direct = [0.; 4];
        let mut native = [0.; 4];
        assert_eq!(
            p.apply_reduced(&f, &rhs, &mut x, &mut ws, 1e-12, 1e-11, &mut w)
                .unwrap_err(),
            ClosureError::FullResidual
        );
        assert_eq!(x, [99.; 4]);
        let full = p
            .apply_full(&f, &rhs, &mut x, &mut ws, 1e-12, 1e-11, &mut w)
            .unwrap();
        let client = ExchangeCollisionProvider::new(a, b, 2, 7, 7).unwrap();
        let mut pw = PolynomialProviderWork::default();
        client
            .direct_implicit_euler(0.25, &rhs, &mut direct, &mut pw)
            .unwrap();
        let plan = client
            .prepare_implicit_euler(0.25, PolynomialPhysicalNorm::Infinity, 7, 1e-12, &mut pw)
            .unwrap();
        let rr = plan
            .apply_provider_checked(
                &client,
                0.25,
                PolynomialPhysicalNorm::Infinity,
                &rhs,
                &mut native,
                &mut PolynomialResolventWorkspace::new(4),
                1e-12,
                1e-15,
                &mut pw,
            )
            .unwrap();
        assert!(rr.residual_accepted);
        compare(&x, &direct, 1e-12);
        compare(&native, &direct, 1e-12);
        for j in 0..2 {
            assert!(full.physical_output_intervals[j].contains(1.));
        }
        println!(
            "N07_EXCHANGE mode={} full_residual={} full_bound={} native_polynomial_actions={} native_direct_blocks={} native_direct_formula_evals={} reduced_refused=true",
            i,
            full.full_residual_upper,
            full.independent_full_error_upper,
            pw.operator_actions_attempted,
            pw.direct_blocks_solved,
            pw.direct_block_formula_evaluations
        );
    }
    let sat = case("exchange_full_residual");
    let ff = family(&sat, 7);
    let cc = bind(&ff, &sat, None, &mut w);
    assert_eq!(cc.rank(), 4);
}
#[test]
fn actual_jordan_same_accuracy_work_and_setup_amortization() {
    let v = case("actual_jordan");
    let f = family(&v, 7);
    let mut setup = ClosureWork::default();
    let lift = dm(&[&[1., 0.], &[0., 1.], &[1., 0.], &[0., 1.]]);
    // Verified lower-degree annihilator for repeated Jordan blocks, not degree four CH.
    let c = Closure::bind(
        &f,
        mat(&v["Q"]),
        lift,
        modes(&v["Bbar"]),
        vec![vec![4., 4., 1.]],
        vec![vec![4., 4., 1.]],
        &mut setup,
    )
    .unwrap();
    let p = c
        .prepare(&f, 0, 0.25, 1e-12, 1e6, false, &mut setup)
        .unwrap();
    let mut ws = ClosureWorkspace::new(4, 2);
    let mut fw = ClosureWork::default();
    let mut rw = ClosureWork::default();
    for rhs in [
        [1., 2., 1., 2.],
        [2., 1., 2., 1.],
        [0.5, 0.25, 0.5, 0.25],
        [1., 0., 1., 0.],
    ] {
        let mut x = [0.; 4];
        let mut y = x;
        let a = p
            .apply_full(&f, &rhs, &mut x, &mut ws, 1e-12, 1e-11, &mut fw)
            .unwrap();
        let b = p
            .apply_reduced(&f, &rhs, &mut y, &mut ws, 1e-12, 1e-11, &mut rw)
            .unwrap();
        compare(&x, &y, 1e-12);
        compare(&y, &reference(&modes(&v["B"])[0], 0.25, &rhs), 1e-12);
        assert!(a.independent_full_error_upper <= 1e-11 && b.independent_full_error_upper <= 1e-11);
    }
    assert_eq!(
        (
            fw.full_operator_actions,
            fw.full_matvec_terms,
            fw.reduced_operator_actions
        ),
        (8, 128, 0)
    );
    assert_eq!(
        (
            rw.reduced_operator_actions,
            rw.reduced_matvec_terms,
            rw.full_operator_actions
        ),
        (8, 32, 0)
    );
    assert_eq!(
        (rw.restriction_terms, rw.lift_terms, rw.full_residual_terms),
        (32, 32, 64)
    );
    assert_eq!(setup.port_terms, 32);
    println!(
        "N07_JORDAN setup={} full={} reduced={}",
        serde_json::to_string(&setup).unwrap(),
        serde_json::to_string(&fw).unwrap(),
        serde_json::to_string(&rw).unwrap()
    );
}
