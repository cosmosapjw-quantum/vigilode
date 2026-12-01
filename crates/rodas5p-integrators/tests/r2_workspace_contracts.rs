use rodas5p_core::residual_gain::{
    AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
    ShiftedWitnessWorkspace, WitnessRejection,
};
use rodas5p_core::{WorkCounters, error_scale, error_scale_into};
use rodas5p_integrators::frg_inner_budget::*;
fn target(
    j: &[[f64; 8]],
    h: f64,
    gamma: f64,
    m: FrozenMetric,
    epoch: Option<u64>,
    isolated: bool,
) -> LinearTargetId {
    let n = m.len();
    let rows = j.iter().map(|r| r[..n].to_vec()).collect::<Vec<_>>();
    let structure = if isolated {
        DeclaredStructure::IsolatedBlocks((0..n).map(|i| (i, i + 1)).collect())
    } else {
        DeclaredStructure::Dense
    };
    LinearTargetId::shifted(
        &rows,
        h,
        gamma,
        m,
        epoch,
        AssemblyUncertainty::Exact,
        structure,
    )
    .unwrap()
}
#[test]
fn exact_fresh_target_and_witness_match_through_mutating_sequence() {
    for n in [1, 2, 4, 8] {
        for isolated in [false, true] {
            let mut ws = ShiftedWitnessWorkspace::new(n, isolated).unwrap();
            for k in 0..12 {
                let mut j = [[0.; 8]; 8];
                for i in 0..n {
                    j[i][i] = -1. - (i + k) as f64 / 4.;
                    if !isolated && i + 1 < n {
                        j[i][i + 1] = 0.5;
                    }
                }
                let h = 0.125 * (k + 1) as f64;
                let gamma = if k % 2 == 0 { 0.25 } else { 0.5 };
                let scales = std::array::from_fn::<_, 8, _>(|i| 1. + ((i + k) % 4) as f64 / 2.);
                let m = FrozenMetric::new(&scales[..n]).unwrap();
                let epoch = Some(k as u64);
                let fresh = ResidualGainWitness::new(target(&j[..n], h, gamma, m, epoch, isolated))
                    .unwrap();
                let w = ws.refresh(&j[..n], h, gamma, m, epoch).unwrap();
                assert_eq!(
                    serde_json::to_value(w).unwrap(),
                    serde_json::to_value(&fresh).unwrap()
                );
                assert_eq!(
                    w.lognorm_mu_up().map(f64::to_bits),
                    fresh.lognorm_mu_up().map(f64::to_bits)
                );
                assert_eq!(w.lognorm_mu_source(), fresh.lognorm_mu_source());
                assert_eq!(
                    w.lognorm_denom_down().map(f64::to_bits),
                    fresh.lognorm_denom_down().map(f64::to_bits)
                );
                assert_eq!(
                    w.shifted_infinity_gain_upper(),
                    fresh.shifted_infinity_gain_upper()
                );
                let b = [1.; 8];
                let x = [0.125; 8];
                let c = w.certify(w.target(), &b[..n], &x[..n]);
                assert!(c.as_verified().is_some());
                assert_eq!(
                    serde_json::to_value(c).unwrap(),
                    serde_json::to_value(fresh.certify(fresh.target(), &b[..n], &x[..n])).unwrap()
                );
            }
        }
    }
}
#[test]
fn retained_owned_authority_refuses_refresh_and_failures_do_not_poison_next() {
    let m = FrozenMetric::new(&[1., 2.]).unwrap();
    let mut j = [[0.; 8]; 2];
    j[0][0] = -1.;
    j[1][1] = -1.;
    j[0][1] = 4.;
    let mut ws = ShiftedWitnessWorkspace::new(2, false).unwrap();
    let w = ws.refresh(&j, 0.25, 1., m, Some(1)).unwrap();
    let old = w.certify(w.target(), &[3., 4.], &[1., 2.]);
    let frozen = serde_json::to_value(&old).unwrap();
    assert!(matches!(
        ws.refresh(&j, 0.5, 1., m, Some(2)),
        Err(WitnessRejection::TargetMismatch)
    ));
    assert_eq!(serde_json::to_value(&old).unwrap(), frozen);
    drop(old);
    let w = ws.refresh(&j, 0.5, 1., m, Some(2)).unwrap();
    let wrong = target(&j, 0.25, 1., m, Some(2), false);
    assert_eq!(
        w.certify(&wrong, &[3., 4.], &[1., 2.]).as_unavailable(),
        Some(WitnessRejection::OperatorMismatch)
    );
    let stale = target(&j, 0.5, 1., m, Some(1), false);
    assert_eq!(
        w.certify(&stale, &[3., 4.], &[1., 2.]).as_unavailable(),
        Some(WitnessRejection::StaleEpoch)
    );
    let other = FrozenMetric::new(&[2., 1.]).unwrap();
    assert_eq!(
        w.certify(
            &target(&j, 0.5, 1., other, Some(2), false),
            &[3., 4.],
            &[1., 2.]
        )
        .as_unavailable(),
        Some(WitnessRejection::MetricMismatch)
    );
    let mut bad = j;
    bad[0][0] = f64::NAN;
    assert!(matches!(
        ws.refresh(&bad, 0.5, 1., m, Some(2)),
        Err(WitnessRejection::NonfiniteMatrix)
    ));
    bad = [[0.; 8]; 2];
    bad[0][0] = 2.;
    bad[1][1] = 2.;
    assert!(matches!(
        ws.refresh(&bad, 0.5, 1., m, Some(2)),
        Err(WitnessRejection::DeterminantContainsZero)
    ));
    assert!(matches!(
        ws.refresh(&j, -0.5, 1., m, None),
        Err(WitnessRejection::NegativeShift)
    ));
    assert!(matches!(
        ws.refresh(&j[..1], 0.5, 1., m, None),
        Err(WitnessRejection::TargetMismatch)
    ));
    let w = ws.refresh(&j, 0.5, 1., m, Some(3)).unwrap();
    assert!(
        w.certify(w.target(), &[3., 4.], &[1., 2.])
            .as_verified()
            .is_some()
    );
    let mut diag = ShiftedWitnessWorkspace::new(2, true).unwrap();
    assert!(matches!(
        diag.refresh(&j, 0.5, 1., m, None),
        Err(WitnessRejection::OffBlockCoupling)
    ));
    let mut wide = ShiftedWitnessWorkspace::new(4, false).unwrap();
    let mw = FrozenMetric::new(&[1.; 4]).unwrap();
    let mut q = [[0.; 8]; 4];
    for i in 0..4 {
        q[i][i] = 2.;
    }
    assert!(matches!(
        wide.refresh(&q, 1., 1., mw, None),
        Err(WitnessRejection::NonpositiveDenominator)
    ));
    for i in 0..4 {
        q[i][i] = -2.;
    }
    assert!(wide.refresh(&q, 1., 1., mw, None).is_ok());
}
#[test]
fn scale_into_matches_legacy_bits_and_rejects_bad_inputs() {
    let cases = [
        (vec![1., -2.], vec![2., -1.], vec![0.1, 0.2], 1e-4),
        (vec![0., -0.], vec![-0., 0.], vec![0.], 0.),
    ];
    for (a, b, c, r) in cases {
        let mut z = [0.; 2];
        error_scale_into(&a, &b, &c, r, &mut z).unwrap();
        assert_eq!(
            z.map(f64::to_bits).to_vec(),
            error_scale(&a, &b, &c, r)
                .unwrap()
                .into_iter()
                .map(f64::to_bits)
                .collect::<Vec<_>>()
        );
    }
    for (a, b, c, r) in [
        (f64::NAN, 1., 1., 1.),
        (1., f64::INFINITY, 1., 1.),
        (1., 1., -1., 1.),
        (1., 1., 1., -1.),
        (f64::MAX, f64::MAX, 1., 2.),
    ] {
        let mut z = [0.; 1];
        assert_eq!(
            error_scale_into(&[a], &[b], &[c], r, &mut z)
                .unwrap_err()
                .to_string(),
            error_scale(&[a], &[b], &[c], r).unwrap_err().to_string()
        );
    }
    assert!(error_scale_into(&[1.], &[1.], &[1.], 1., &mut [0.; 2]).is_err());
}
#[test]
fn reuse_same_dimension_changes_model_and_shift_without_authority_escape() {
    for (n, ids) in [
        (1, vec![1, 9]),
        (2, vec![2, 5, 6, 10]),
        (4, vec![3, 7, 11]),
        (8, vec![4, 8, 12]),
    ] {
        let mut a = BudgetWorkspace::new(n).unwrap();
        let mut b = BudgetWorkspace::new_reusing(n).unwrap();
        for id in ids.into_iter().cycle().take(8) {
            let p = Pilot::new(id).unwrap();
            for (h, tol) in [(0.01, 1e-4), (0.001, 1e-6), (1., 1e-8)] {
                let y = p.initial();
                let mut wa = WorkCounters::default();
                let mut wb = wa;
                let mut ba = BudgetWork::default();
                let mut bb = BudgetWork::default();
                let m = FrgMode::Certified { signed: true };
                let x = a
                    .attempt(&p, 0., y, h, tol, m, 1, &mut wa, &mut ba)
                    .unwrap();
                let z = b
                    .attempt(&p, 0., y, h, tol, m, 1, &mut wb, &mut bb)
                    .unwrap();
                assert_eq!(
                    serde_json::to_value(x).unwrap(),
                    serde_json::to_value(z).unwrap()
                );
                assert_eq!(wa, wb);
                assert_eq!(
                    serde_json::to_value(ba).unwrap(),
                    serde_json::to_value(bb).unwrap()
                );
            }
        }
    }
}
