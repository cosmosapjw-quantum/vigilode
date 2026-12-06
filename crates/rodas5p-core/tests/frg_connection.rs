use rodas5p_core::{
    DenseMatrix,
    frg_connection::*,
    invariant_module::{
        InvariantModuleConfig, InvariantModulePlan, InvariantModuleSolveBudget, InvariantModuleWork,
    },
    residual_gain::{
        AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
    },
};
use serde_json::Value;
fn dm(r: &[&[f64]]) -> DenseMatrix {
    DenseMatrix::from_vec_rows(r.iter().map(|x| x.to_vec()).collect()).unwrap()
}
fn space(id: u64, units: u64, scales: &[f64]) -> Space {
    Space {
        id,
        units,
        metric: FrozenMetric::new(scales).unwrap(),
    }
}
fn stamp() -> Stamp {
    Stamp {
        run: 1,
        attempt: 2,
        stage: 3,
        iterate: 4,
        epoch: 7,
    }
}
fn target(m: &DenseMatrix, l: &DenseMatrix, h: f64, gamma: f64, chart: Chart) -> LinearTargetId {
    let n = m.nrows();
    let mut d = vec![vec![0.; n]; n];
    for i in 0..n {
        for j in 0..n {
            d[i][j] = m[(i, j)] - h * gamma * l[(i, j)];
        }
    }
    LinearTargetId::represented(
        &d,
        chart.state.metric,
        Some(chart.epoch),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap()
}
fn typed_charts() -> (Chart, Chart, Space) {
    (
        Chart {
            state: space(1, 1, &[1., 2., 1.]),
            equation: space(2, 2, &[2., 1., 3.]),
            model: 10,
            domain: 3,
            epoch: 7,
        },
        Chart {
            state: space(3, 3, &[1., 2.]),
            equation: space(4, 4, &[3., 1.]),
            model: 11,
            domain: 3,
            epoch: 7,
        },
        space(5, 5, &[1.]),
    )
}
fn read_values(v: &Value) -> Vec<f64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}
fn fixture(
    shift: f64,
    body: impl FnOnce(
        &Value,
        &Pencil<'_>,
        &Pencil<'_>,
        &Snapshot<'_, '_, '_>,
        &Snapshot<'_, '_, '_>,
        &Maps<'_>,
        &mut ConnectionWork,
    ),
) {
    let root: Value = serde_json::from_str(include_str!(
        "../../../research/vigilode_v03/N06/EXACT_RESULTS.json"
    ))
    .unwrap();
    let tag = if shift == 0.5 {
        "1/2"
    } else if shift == 0.25 {
        "1/4"
    } else {
        "1/8"
    };
    let case = root["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["z"] == tag && x["mode"] == "represented_binary64")
        .unwrap();
    let (a, b, out) = typed_charts();
    let m = dm(&[&[1., 0., 0.], &[0., 2., 0.], &[0., 0., 0.]]);
    let l = dm(&[&[-1., 1., 0.], &[0., -2., 1.], &[1., 0., -3.]]);
    let mb = dm(&[&[2., 0.], &[0., 1.]]);
    let lb = dm(&[&[-1., 2.], &[0., -3.]]);
    let ta = target(&m, &l, shift, 1., a);
    let tb = target(&mb, &lb, shift, 1., b);
    let mut work = ConnectionWork::default();
    let pa = Pencil::bind(a, &ta, &m, &l, shift, 1., &mut work).unwrap();
    let pb = Pencil::bind(b, &tb, &mb, &lb, shift, 1., &mut work).unwrap();
    let rhs = [1., 2., -1.];
    let rhsb = [3., -2.];
    let x = read_values(&case["x_f64"]);
    let y = read_values(&case["y_f64"]);
    let sa = Snapshot::bind(&pa, stamp(), Some(&rhs), &x).unwrap();
    let sb = Snapshot::bind(&pb, stamp(), Some(&rhsb), &y).unwrap();
    let p = StateMap::new(a.state, b.state, &dm(&[&[1., 0., 1.], &[0., 1., 0.]])).unwrap();
    let u = EquationMap::new(a.equation, b.equation, &dm(&[&[1., 1., 0.], &[0., 0., 1.]])).unwrap();
    let c = Readout::new(a.state, out, &dm(&[&[1., 2., 3.]])).unwrap();
    let cb = Readout::new(b.state, out, &dm(&[&[2., 1.]])).unwrap();
    body(
        case,
        &pa,
        &pb,
        &sa,
        &sb,
        &Maps {
            p: &p,
            u: &u,
            c: &c,
            c_bar: &cb,
        },
        &mut work,
    )
}
fn mapcopy<'a>(m: &Maps<'a>) -> Maps<'a> {
    Maps {
        p: m.p,
        u: m.u,
        c: m.c,
        c_bar: m.c_bar,
    }
}
#[test]
fn attached_typed_mass_fixture_three_shifts_and_weighted_spaces() {
    for shift in [0.5, 0.25, 0.125] {
        fixture(shift, |case, a, b, sa, sb, maps, w| {
            assert!(a.contraction() < 1. && b.contraction() < 1.);
            let x = connect(sa, sb, stamp(), mapcopy(maps), w).unwrap();
            let o = x.numbers();
            let rg = read_values(&case["readout_f64_interval"]);
            assert!(o.physical_direct[0].lo <= rg[0] && o.physical_direct[0].hi >= rg[1]);
            assert!(o.physical_bound >= rg[0].abs().max(rg[1].abs()));
            assert!(o.physical_enclosure[0].lo <= rg[0] && o.physical_enclosure[0].hi >= rg[1]);
            assert!(o.signed_physical_bound <= o.physical_bound);
            for i in 0..2 {
                let p = read_values(&case["delta_f64_interval"][i]);
                assert!(o.transported_direct[i].lo <= p[0] && o.transported_direct[i].hi >= p[1]);
                assert!(
                    o.transported_enclosure[i].lo <= p[0] && o.transported_enclosure[i].hi >= p[1]
                );
            }
            assert!(
                o.transport_bound
                    >= o.transported_direct[0]
                        .mag()
                        .max(o.transported_direct[1].mag() / 2.)
            );
            assert!(o.readout_mismatch[0].mag() > 0.);
            assert!(w.full_residual_products == 2);
            if shift == 0.5 {
                for (i, r) in [[-1., 3.5, -3.], [-0.5, -2.5, 1.5]].iter().enumerate() {
                    for (j, &expected) in r.iter().enumerate() {
                        assert_eq!(o.shifted_defect.row(i)[j].lo, expected);
                        assert_eq!(o.shifted_defect.row(i)[j].hi, expected);
                    }
                }
            }
            // Existing 2x2 witness is independently evaluated on the exact
            // represented target. Its metric is state->state, not E->X.
            let independent = ResidualGainWitness::new(b.target().clone()).unwrap();
            assert!(independent.scaled_residual_gain_inf_upper().unwrap() > 0.);
            println!(
                "N06_TYPED shift={} source_gain={} target_gain={} source_q={} target_q={} direct_gap={:?} decomposed_bound={} signed_gap={:?} signed_bound={} inverse_remainder={} delta_bound={} independent_same_metric_gain={} work={}",
                shift,
                a.inverse_gain(),
                b.inverse_gain(),
                a.contraction(),
                b.contraction(),
                o.physical_direct[0],
                o.physical_bound,
                o.physical_enclosure[0],
                o.signed_physical_bound,
                o.inverse_remainder_norm,
                o.transport_bound,
                independent.scaled_residual_gain_inf_upper().unwrap(),
                serde_json::to_string(w).unwrap()
            );
        });
    }
}
#[test]
fn stale_and_wrong_space_are_rejected_before_transport() {
    fixture(0.5, |_, a, b, sa, sb, maps, w| {
        let mut now = stamp();
        now.iterate += 1;
        assert_eq!(
            connect(sa, sb, now, mapcopy(maps), w).err(),
            Some(ConnectionError::StaleIterate)
        );
        now = stamp();
        now.epoch += 1;
        assert_eq!(
            connect(sa, sb, now, mapcopy(maps), w).err(),
            Some(ConnectionError::EpochMismatch)
        );
        let wrong = Readout::new(b.chart().state, space(5, 999, &[1.]), &dm(&[&[2., 1.]])).unwrap();
        assert_eq!(
            connect(
                sa,
                sb,
                stamp(),
                Maps {
                    c_bar: &wrong,
                    ..mapcopy(maps)
                },
                w
            )
            .err(),
            Some(ConnectionError::OutputMismatch)
        );
        let wrong_u = EquationMap::new(
            a.chart().state,
            b.chart().state,
            &dm(&[&[1., 0., 1.], &[0., 1., 0.]]),
        )
        .unwrap();
        assert_eq!(
            connect(
                sa,
                sb,
                stamp(),
                Maps {
                    u: &wrong_u,
                    ..mapcopy(maps)
                },
                w
            )
            .err(),
            Some(ConnectionError::SpaceMismatch)
        );
        assert_eq!(
            Snapshot::bind(a, stamp(), None, &[0.; 3]).err(),
            Some(ConnectionError::MissingFullInput)
        );
    });
}
#[test]
fn regular_pencil_at_pole_is_not_certified() {
    let (a, _, _) = typed_charts();
    let m = dm(&[&[1., 0., 0.], &[0., 2., 0.], &[0., 0., 0.]]);
    let l = dm(&[&[-1., 1., 0.], &[0., -2., 1.], &[1., 0., -3.]]);
    let t = target(&m, &l, 0., 1., a);
    let mut w = ConnectionWork::default();
    assert_eq!(
        Pencil::bind(a, &t, &m, &l, 0., 1., &mut w).err(),
        Some(ConnectionError::ShiftNotCertified)
    );
    let t = target(&m, &l, 0.5, 1., a);
    assert_eq!(
        Pencil::bind(a, &t, &m, &l, 0.25, 1., &mut w).err(),
        Some(ConnectionError::TargetMismatch)
    );
    let mut wrong = a;
    wrong.epoch = 8;
    assert_eq!(
        Pencil::bind(wrong, &t, &m, &l, 0.5, 1., &mut w).err(),
        Some(ConnectionError::EpochMismatch)
    );
}
#[test]
fn existing_invariant_module_candidate_off_image_and_original_residual() {
    let l = dm(&[&[-2., 1.], &[0., -3.]]);
    let v = dm(&[&[1.], &[0.]]);
    let w = dm(&[&[1., 0.]]);
    let h = dm(&[&[-2.]]);
    let plan = InvariantModulePlan::new(
        7,
        l.clone(),
        v.clone(),
        w.clone(),
        h.clone(),
        InvariantModuleConfig::default(),
    )
    .unwrap();
    assert_eq!(plan.evidence().invariance_defect_inf_upper, 0.);
    let mut native = InvariantModuleWork::default();
    let result = plan
        .evaluate(
            7,
            &[0.5],
            &[vec![1., 1.]],
            1e-10,
            InvariantModuleSolveBudget::default(),
            &mut native,
        )
        .unwrap();
    let r = &result.candidates[0];
    assert!(r.accepted_values().is_none());
    let x = &r.candidate_values()[0];
    assert_eq!(x, &vec![0.5, 0.]);
    let a = Chart {
        state: space(1, 1, &[1., 1.]),
        equation: space(2, 1, &[1., 1.]),
        model: 1,
        domain: 1,
        epoch: 7,
    };
    let b = Chart {
        state: space(3, 1, &[1.]),
        equation: space(4, 1, &[1.]),
        model: 2,
        domain: 1,
        epoch: 7,
    };
    let out = space(5, 1, &[1.]);
    let ta = LinearTargetId::shifted(
        &[vec![-2., 1.], vec![0., -3.]],
        0.5,
        1.,
        a.state.metric,
        Some(7),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap();
    let tb = LinearTargetId::shifted(
        &[vec![-2.]],
        0.5,
        1.,
        b.state.metric,
        Some(7),
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)]),
    )
    .unwrap();
    let mut work = ConnectionWork::default();
    let pa = Pencil::bind(a, &ta, &DenseMatrix::identity(2), &l, 0.5, 1., &mut work).unwrap();
    let pb = Pencil::bind(b, &tb, &DenseMatrix::identity(1), &h, 0.5, 1., &mut work).unwrap();
    let sa = Snapshot::bind(&pa, stamp(), Some(&[1., 1.]), x).unwrap();
    let sb = Snapshot::bind(&pb, stamp(), Some(&[1.]), &[0.5]).unwrap();
    let p = StateMap::new(a.state, b.state, &w).unwrap();
    let u = EquationMap::new(a.equation, b.equation, &w).unwrap();
    let c = Readout::new(a.state, out, &w).unwrap();
    let cb = Readout::new(b.state, out, &DenseMatrix::identity(1)).unwrap();
    let lift = StateMap::new(b.state, a.state, &v).unwrap();
    let maps = Maps {
        p: &p,
        u: &u,
        c: &c,
        c_bar: &cb,
    };
    let conn = connect(&sa, &sb, stamp(), maps, &mut work).unwrap();
    let o = conn.numbers();
    assert_eq!(o.direct_physical_bound, 0.);
    assert!(o.source_goal_correction_bound >= 0.1);
    let proj = audit_projection(&conn, &lift, &mut work).unwrap();
    assert_eq!(proj.image_defect.row(0)[0].mag(), 0.);
    assert_eq!(proj.image_defect.row(1)[0].mag(), 0.);
    assert_eq!(proj.quotient_defect.row(0)[1].lo, 1.);
    assert_eq!(proj.off_image_rhs[1].lo, 1.);
    assert_eq!(proj.full_residual[1].lo, 1.);
    assert_eq!(proj.projected_full_residual[0].mag(), 0.);
    assert_eq!(proj.full_residual_norm, 1.);
    // residual_first reports LHS-RHS; canonical N02/N06 sign is opposite.
    check_residual_claim(
        &sa,
        stamp(),
        &[0., -1.],
        ResidualSign::LhsMinusRhs,
        &mut work,
    )
    .unwrap();
    assert_eq!(
        check_residual_claim(
            &sa,
            stamp(),
            &[0., -1.],
            ResidualSign::RhsMinusLhs,
            &mut work
        )
        .err(),
        Some(ConnectionError::ResidualMismatch)
    );
    assert_eq!(
        check_residual_claim(
            &sa,
            stamp(),
            &[0., 0.],
            ResidualSign::RhsMinusLhs,
            &mut work
        )
        .err(),
        Some(ConnectionError::ResidualMismatch)
    );
    println!(
        "N06_PROJECTION computed_gap={} original_rho={} source_goal_bound={} native_work={} connection_work={}",
        o.direct_physical_bound,
        proj.full_residual_norm,
        o.source_goal_correction_bound,
        serde_json::to_string(&native).unwrap(),
        serde_json::to_string(&work).unwrap()
    );
}
#[test]
fn non_dyadic_shift_requires_correct_target_semantics() {
    let a = Chart {
        state: space(1, 1, &[1.]),
        equation: space(2, 2, &[2.]),
        model: 1,
        domain: 1,
        epoch: 7,
    };
    let m = DenseMatrix::identity(1);
    let l = dm(&[&[-3.]]);
    let h = 0.1;
    let gamma = 0.3;
    let t = target(&m, &l, h, gamma, a);
    let mut w = ConnectionWork::default();
    assert_eq!(
        Pencil::bind(a, &t, &m, &l, h, gamma, &mut w).err(),
        Some(ConnectionError::TargetMismatch)
    );
    let t = LinearTargetId::shifted(
        &[vec![-3.]],
        h,
        gamma,
        a.state.metric,
        Some(7),
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)]),
    )
    .unwrap();
    let p = Pencil::bind(a, &t, &m, &l, h, gamma, &mut w).unwrap();
    assert!(p.inverse_gain() >= 2. / 1.09);
}
