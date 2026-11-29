use rodas5p_integrators::AdaptiveStepConfig;
use std::sync::Arc;
use vigilode::low_rank_endpoint::LowRankLinearSource;
#[test]
fn original_native_stage_uses_low_rank_factors() {
    let n = 12;
    let mut a = vec![0.; 3 * n];
    for i in 0..n {
        a[3 * i + 1] = -4.;
        if i > 0 {
            a[3 * i] = 1.;
        }
        if i + 1 < n {
            a[3 * i + 2] = 1.;
        }
    }
    let source = Arc::new(
        LowRankLinearSource::new(
            n,
            1,
            1,
            a,
            vec![0.1; n],
            vec![0.05; n],
            vec![-2.],
            vec![-0.1; n],
            vec![1. / n as f64; n],
        )
        .unwrap(),
    );
    let y = vec![1.; n + 1];
    let cfg = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-10,
        initial_step: 0.01,
        ..Default::default()
    };
    let x = source
        .solve((0., 1.), &y, &cfg, &vec![cfg.atol; n + 1])
        .unwrap();
    assert!(x.integration.observed.success);
    assert!(
        x.stages.direct_passes > 0,
        "source-owned direct factors never used"
    );
    assert_eq!(x.stages.direct_passes, x.stages.residual_checks);
    assert_eq!(x.stages.fallback_solves, 0);
    assert_eq!(x.integration.observed.counters.jvp_calls, 0);
}

#[test]
fn source_identity_and_same_w_numeric_fallback() {
    use rodas5p_core::WorkCounters;
    use rodas5p_integrators::StageLinearSystem;
    let n = 4;
    let a = vec![0., -1., 20., -20., -1., 20., -20., -1., 20., -20., -1., 0.];
    let source = Arc::new(
        LowRankLinearSource::new(n, 0, 0, a, vec![], vec![], vec![], vec![], vec![]).unwrap(),
    );
    let (p, mut cl, h) = source.bind().unwrap();
    let (other, _, _) = source.bind().unwrap();
    let mut w = WorkCounters::default();
    let y = [0.; 4];
    assert!(cl.linearize(&other, 0., &y, &mut w).is_err());
    cl.linearize(&p, 0., &y, &mut w).unwrap();
    cl.factor(1., &mut w).unwrap();
    let mut rhs = [1., 2., -3., 4.];
    let original = rhs;
    cl.solve_in_place(&mut rhs, &mut w).unwrap();
    let mut j = [0.; 4];
    source.apply_into(&rhs, &mut j).unwrap();
    for i in 0..4 {
        assert!((rhs[i] - j[i] - original[i]).abs() < 1e-9);
    }
    assert_eq!(h.snapshot().screen_refusals, 1);
    assert_eq!(h.snapshot().factor_attempts, 0);
    assert_eq!(h.snapshot().factor_refusals, 0);
    assert_eq!(h.snapshot().fallback_solves, 1);
    assert!(w.jvp_calls > 0);
    // New shift restores the admitted direct path; a refused factor is not retained.
    cl.factor(100., &mut w).unwrap();
    let mut b = original;
    cl.solve_in_place(&mut b, &mut w).unwrap();
    assert_eq!(h.snapshot().direct_passes, 1);
}
