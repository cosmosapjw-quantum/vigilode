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
