//! Contracts for RL-N4: opt-in residual-derived projection start (`W u = b - r`)
//! on `KrylovStageClient` with zero added operator applications and default-off bit-identity.

use std::sync::Arc;

use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::stage_clients::krylov::{
    KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, ResidualProjectionConfig,
    StageStoppingRule,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, StageLinearSystem,
    integrate_rodas5p_fast_client_observed_with_atol,
};

fn coupled_stiff_problem(n: usize) -> (OdeProblem, Vec<f64>) {
    let rhs = Arc::new(
        move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let yl = if i > 0 { y[i - 1] } else { 0.0 };
                let yr = if i + 1 < n { y[i + 1] } else { 0.0 };
                let rate = 50.0 + 10.0 * (i as f64);
                out[i] = rate * (yl - 2.0 * y[i] + yr) - 0.5 * y[i] * y[i];
            }
            Ok(())
        },
    );
    let jvp = Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let vl = if i > 0 { v[i - 1] } else { 0.0 };
                let vr = if i + 1 < n { v[i + 1] } else { 0.0 };
                let rate = 50.0 + 10.0 * (i as f64);
                out[i] = rate * (vl - 2.0 * v[i] + vr) - y[i] * v[i];
            }
            Ok(())
        },
    );
    let prob = OdeProblem::new(
        "rl_n4_coupled_stiff",
        n,
        rhs,
        None,
        None,
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.5 + 0.2 * ((i as f64) * 0.3).sin())
        .collect();
    (prob, y0)
}

#[test]
fn residual_derived_projection_adds_zero_operator_apps_and_reduces_stage_jvps() {
    let n = 16;
    let (prob, y0) = coupled_stiff_problem(n);
    let rule = StageStoppingRule::protected_production().unwrap();
    let opts = PerStageGmresOptions::baseline();

    // Direct 2-stage linear solve with the SAME W: stage 2 RHS = 1.5 * b1 (exact span of W u1)
    let mut base = KrylovStageClient::per_stage(n, rule, opts, KrylovPreconditioner::None).unwrap();
    let mut proj = KrylovStageClient::per_stage(n, rule, opts, KrylovPreconditioner::None)
        .unwrap()
        .with_residual_projection(ResidualProjectionConfig::default())
        .unwrap();

    let mut c_base = WorkCounters::default();
    let mut c_proj = WorkCounters::default();
    base.linearize(&prob, 0.0, &y0, &mut c_base).unwrap();
    base.factor(200.0, &mut c_base).unwrap();
    proj.linearize(&prob, 0.0, &y0, &mut c_proj).unwrap();
    proj.factor(200.0, &mut c_proj).unwrap();

    let b1: Vec<f64> = (0..n).map(|i| 1.0 / ((i + 1) as f64)).collect();
    let mut x1_b = b1.clone();
    let mut x1_p = b1.clone();
    base.solve_in_place(&mut x1_b, &mut c_base).unwrap();
    proj.solve_in_place(&mut x1_p, &mut c_proj).unwrap();

    // Stage 1: zero extra operator applications spent to insert (u1, b1 - r1)
    assert_eq!(c_proj.jvp_calls, c_base.jvp_calls);
    assert_eq!(proj.residual_projection_stats().basis_inserts, 1);

    // Stage 2 with b2 = 1.5 * b1: projection hits immediately in 0 Arnoldi cols + 1 confirming JVP
    let mut x2_b: Vec<f64> = b1.iter().map(|v| 1.5 * v).collect();
    let mut x2_p = x2_b.clone();
    let jvp_before = c_proj.jvp_calls;
    base.solve_in_place(&mut x2_b, &mut c_base).unwrap();
    proj.solve_in_place(&mut x2_p, &mut c_proj).unwrap();
    let stage2_jvps = c_proj.jvp_calls - jvp_before;
    assert_eq!(
        stage2_jvps, 1,
        "exact span hit must take 1 confirming JVP, got {stage2_jvps}"
    );
    assert!(proj.residual_projection_stats().exact_exits >= 1);
    for (a, b) in x2_b.iter().zip(&x2_p) {
        assert!((a - b).abs() <= 1.0e-9 * a.abs().max(1.0));
    }
}

#[test]
fn default_off_bit_identical_and_integration_converges() {
    let n = 16;
    let (prob, y0) = coupled_stiff_problem(n);
    let rule = StageStoppingRule::protected_production().unwrap();
    let opts = PerStageGmresOptions::baseline();
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-9,
        initial_step: 1.0e-3,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };
    let atol = vec![adaptive.atol; n];
    let schedule = OutputSchedule::new(vec![0.0, 0.2]).unwrap();

    let c1 = KrylovStageClient::per_stage(n, rule, opts, KrylovPreconditioner::None).unwrap();
    let c2 = KrylovStageClient::per_stage(n, rule, opts, KrylovPreconditioner::None).unwrap();
    let (r1, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(c1),
        (0.0, 0.2),
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .unwrap();
    let (r2, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(c2),
        (0.0, 0.2),
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .unwrap();
    assert!(r1.observed.success && r2.observed.success);
    for (a, b) in r1
        .observed
        .y
        .last()
        .unwrap()
        .iter()
        .zip(r2.observed.y.last().unwrap())
    {
        assert_eq!(a.to_bits(), b.to_bits());
    }

    let c_proj = KrylovStageClient::per_stage(n, rule, opts, KrylovPreconditioner::None)
        .unwrap()
        .with_residual_projection(ResidualProjectionConfig::default())
        .unwrap();
    let (rp, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(c_proj),
        (0.0, 0.2),
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .unwrap();
    assert!(rp.observed.success);
    let err = r1
        .observed
        .y
        .last()
        .unwrap()
        .iter()
        .zip(rp.observed.y.last().unwrap())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        err <= 1.0e-7,
        "projection run diverged from baseline: {err:e}"
    );
}
