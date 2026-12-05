use rodas5p_core::residual_gain::{
    AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
    WitnessRejection,
};
#[test]
fn exact_shifted_norm_transport_does_not_relabel_old_correction_receipt() {
    let cases = [
        (
            vec![vec![-1., 0.], vec![0., -4.]],
            vec![1., 2.],
            DeclaredStructure::IsolatedBlocks(vec![(0, 1), (1, 2)]),
            0.25,
            0.8,
        ),
        (
            vec![vec![-1., 4.], vec![0., -1.]],
            vec![1., 2.],
            DeclaredStructure::Dense,
            0.25,
            2.08,
        ),
        (
            vec![
                vec![-1., 0., 0., 0.],
                vec![0., -1., 0., 0.],
                vec![0., 0., -1., 0.],
                vec![0., 0., 0., -1.],
            ],
            vec![1.; 4],
            DeclaredStructure::Dense,
            0.25,
            0.8,
        ),
    ];
    for (a, s, structure, h, exact) in cases {
        let metric = FrozenMetric::new(&s).unwrap();
        let target = LinearTargetId::shifted(
            &a,
            h,
            1.,
            metric,
            Some(1),
            AssemblyUncertainty::Exact,
            structure.clone(),
        )
        .unwrap();
        let w = ResidualGainWitness::new(target.clone()).unwrap();
        let v = w.certify(&target, &vec![0.; s.len()], &vec![0.; s.len()]);
        assert!(v.as_verified().is_some());
        assert_eq!(
            v.as_verified().unwrap().scaled_residual_gain_inf_upper(),
            None
        );
        let (g, ops) = w.shifted_infinity_gain_upper().unwrap();
        assert!(g >= exact && ops > 0, "{g} {exact}");
        if s.len() == 4 {
            assert!((1.6..1.600000000001).contains(&g));
        } else {
            assert!(g < exact + 1e-12);
        }
        let uncertain = LinearTargetId::shifted(
            &a,
            h,
            1.,
            metric,
            Some(1),
            AssemblyUncertainty::EntrywiseAbs(1e-6),
            structure,
        )
        .unwrap();
        let w = ResidualGainWitness::new(uncertain).unwrap();
        assert_eq!(
            w.shifted_infinity_gain_upper(),
            Err(WitnessRejection::TargetMismatch)
        );
    }
}
