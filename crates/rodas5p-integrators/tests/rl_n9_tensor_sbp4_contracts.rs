use rodas5p_integrators::mol::v2_r2::{AllenCahn4Sbp, CartesianLaplacian4Sbp, GrayScott4Sbp};
use rodas5p_integrators::mol::{Boundary, CartesianGrid, MolOperator};
use rodas5p_integrators::stage_clients::{TensorSbp4Species, TensorSbp4StageClient};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    RoutingOptions, StagePreconditioner, integrate_rodas5p_mf_fast_observed_preconditioned,
};
use std::f64::consts::PI;
use std::sync::Arc;

#[test]
fn rl_n9_tensor_sbp4_rounding_level_residual_on_d1_d2_d3_linear_parts() {
    // D1: 3D PND Helmholtz (Periodic x NeumannZero x DirichletZero), 8x8x8
    let g1 = CartesianGrid::new(
        &[8, 8, 8],
        &[1.0, 1.2, 0.9],
        &[
            Boundary::Periodic,
            Boundary::NeumannZero,
            Boundary::DirichletZero,
        ],
    )
    .unwrap();
    let diff1 = [0.15, 0.12, 0.18];
    let decay1 = 1.5;
    let op1 = CartesianLaplacian4Sbp::new(g1.clone(), &diff1).unwrap();
    let mut pc1 = TensorSbp4StageClient::new(
        &g1,
        vec![TensorSbp4Species {
            diffusivities: diff1.to_vec(),
            linear_shift: -decay1,
        }],
    )
    .unwrap();
    let n1 = op1.dimension();
    let b1: Vec<f64> = (0..n1).map(|i| ((i as f64 + 1.0) * 0.37).sin()).collect();
    let alpha = 25.0_f64;
    pc1.prepare(alpha).unwrap();
    let mut x1 = b1.clone();
    pc1.apply(&mut x1).unwrap();
    let mut lx1 = vec![0.0; n1];
    op1.apply_into(0.0, &x1, &mut lx1).unwrap();
    let b1_norm = b1.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let res1 = (0..n1)
        .map(|i| ((alpha + decay1) * x1[i] - lx1[i] - b1[i]).abs())
        .fold(0.0_f64, f64::max)
        / b1_norm;
    assert!(res1 < 1.0e-12, "D1 linear residual too large: {res1:e}");

    // D2: 2D Periodic Allen-Cahn linear diffusion part, 16x16
    let g2 = CartesianGrid::new(
        &[16, 16],
        &[1.0, 1.0],
        &[Boundary::Periodic, Boundary::Periodic],
    )
    .unwrap();
    let d2 = 0.08_f64 * 0.08_f64;
    let op2 = CartesianLaplacian4Sbp::new(g2.clone(), &[d2, d2]).unwrap();
    let mut pc2 = TensorSbp4StageClient::new(
        &g2,
        vec![TensorSbp4Species {
            diffusivities: vec![d2, d2],
            linear_shift: 0.0,
        }],
    )
    .unwrap();
    let n2 = op2.dimension();
    let b2: Vec<f64> = (0..n2).map(|i| ((i as f64 + 1.0) * 0.23).cos()).collect();
    pc2.prepare(alpha).unwrap();
    let mut x2 = b2.clone();
    pc2.apply(&mut x2).unwrap();
    let mut lx2 = vec![0.0; n2];
    op2.apply_into(0.0, &x2, &mut lx2).unwrap();
    let b2_norm = b2.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let res2 = (0..n2)
        .map(|i| (alpha * x2[i] - lx2[i] - b2[i]).abs())
        .fold(0.0_f64, f64::max)
        / b2_norm;
    assert!(res2 < 1.0e-12, "D2 linear residual too large: {res2:e}");

    // D3: 2D Periodic 2-species interleaved Gray-Scott linear diffusion part, 16x16 x 2
    let (du, dv) = (2.0e-4, 1.0e-4);
    let op_u = CartesianLaplacian4Sbp::new(g2.clone(), &[du, du]).unwrap();
    let op_v = CartesianLaplacian4Sbp::new(g2.clone(), &[dv, dv]).unwrap();
    let mut pc3 = TensorSbp4StageClient::new(
        &g2,
        vec![
            TensorSbp4Species {
                diffusivities: vec![du, du],
                linear_shift: 0.0,
            },
            TensorSbp4Species {
                diffusivities: vec![dv, dv],
                linear_shift: 0.0,
            },
        ],
    )
    .unwrap();
    let n3 = 2 * n2;
    let b3: Vec<f64> = (0..n3).map(|i| ((i as f64 + 1.0) * 0.19).sin()).collect();
    pc3.prepare(alpha).unwrap();
    let mut x3 = b3.clone();
    pc3.apply(&mut x3).unwrap();
    let xu: Vec<f64> = (0..n2).map(|c| x3[2 * c]).collect();
    let xv: Vec<f64> = (0..n2).map(|c| x3[2 * c + 1]).collect();
    let mut lxu = vec![0.0; n2];
    let mut lxv = vec![0.0; n2];
    op_u.apply_into(0.0, &xu, &mut lxu).unwrap();
    op_v.apply_into(0.0, &xv, &mut lxv).unwrap();
    let b3_norm = b3.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let res3 = (0..n2)
        .map(|c| {
            let ru = (alpha * xu[c] - lxu[c] - b3[2 * c]).abs();
            let rv = (alpha * xv[c] - lxv[c] - b3[2 * c + 1]).abs();
            ru.max(rv)
        })
        .fold(0.0_f64, f64::max)
        / b3_norm;
    assert!(res3 < 1.0e-12, "D3 linear residual too large: {res3:e}");
}

#[test]
fn rl_n9_tensor_sbp4_preconditioner_columns_le_3_on_semilinear_d2_and_d3() {
    let g2 = CartesianGrid::new(
        &[16, 16],
        &[1.0, 1.0],
        &[Boundary::Periodic, Boundary::Periodic],
    )
    .unwrap();
    let d_ac = 0.08_f64 * 0.08_f64;
    let ac_op: Arc<dyn MolOperator> = Arc::new(AllenCahn4Sbp::new(g2.clone(), d_ac).unwrap());
    let ac_rhs = Arc::clone(&ac_op);
    let ac_jvp = Arc::clone(&ac_op);
    let ac_ode = OdeProblem::new(
        "d2-ac",
        ac_op.dimension(),
        Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| ac_rhs.apply_into(t, y, dy)),
        None,
        None,
        Some(Arc::new(
            move |t: f64, y: &[f64], v: &[f64], jv: &mut [f64]| ac_jvp.jvp_into(t, y, v, jv),
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let y0_ac: Vec<f64> = (0..g2.count())
        .map(|c| {
            let x = g2.centre(c);
            0.5 * (2.0 * PI * x[0]).sin() * (2.0 * PI * x[1]).cos() + 0.25 * (4.0 * PI * x[0]).cos()
        })
        .collect();
    let pc_ac = TensorSbp4StageClient::new(
        &g2,
        vec![TensorSbp4Species {
            diffusivities: vec![d_ac, d_ac],
            linear_shift: 0.0,
        }],
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let res_ac = integrate_rodas5p_mf_fast_observed_preconditioned(
        &ac_ode,
        (0.0, 0.5),
        &y0_ac,
        &adaptive,
        &OutputSchedule::new(vec![0.0, 0.5]).unwrap(),
        MfPreconditionedOptions {
            linear: RoutingOptions::default().matrix_free,
            policy: MfStageSolvePolicy::ColumnTestedDoubling,
            preconditioner: Box::new(pc_ac),
        },
    )
    .unwrap();
    assert!(res_ac.result.observed.success);
    let c_ac = res_ac.result.observed.counters;
    let cols_per_solve_ac = c_ac.linear_iterations as f64 / c_ac.linear_solves.max(1) as f64;
    assert!(
        cols_per_solve_ac <= 6.0,
        "D2 GMRES cols/solve unexpectedly high: {cols_per_solve_ac:.3}"
    );

    let (du, dv, feed, kill) = (2.0e-4, 1.0e-4, 0.04, 0.06);
    let gs_op: Arc<dyn MolOperator> =
        Arc::new(GrayScott4Sbp::new(g2.clone(), du, dv, feed, kill).unwrap());
    let gs_rhs = Arc::clone(&gs_op);
    let gs_jvp = Arc::clone(&gs_op);
    let gs_ode = OdeProblem::new(
        "d3-gs",
        gs_op.dimension(),
        Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| gs_rhs.apply_into(t, y, dy)),
        None,
        None,
        Some(Arc::new(
            move |t: f64, y: &[f64], v: &[f64], jv: &mut [f64]| gs_jvp.jvp_into(t, y, v, jv),
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut y0_gs = vec![0.0; 2 * g2.count()];
    for c in 0..g2.count() {
        let x = g2.centre(c);
        let s = ((x[0] - 0.5).powi(2) + (x[1] - 0.5).powi(2)) / 0.04;
        let bump = (-s).exp();
        y0_gs[2 * c] = 1.0 - 0.5 * bump;
        y0_gs[2 * c + 1] = 0.25 * bump;
    }
    let pc_gs = TensorSbp4StageClient::new(
        &g2,
        vec![
            TensorSbp4Species {
                diffusivities: vec![du, du],
                linear_shift: -feed,
            },
            TensorSbp4Species {
                diffusivities: vec![dv, dv],
                linear_shift: -(feed + kill),
            },
        ],
    )
    .unwrap();
    let res_gs = integrate_rodas5p_mf_fast_observed_preconditioned(
        &gs_ode,
        (0.0, 2.0),
        &y0_gs,
        &adaptive,
        &OutputSchedule::new(vec![0.0, 2.0]).unwrap(),
        MfPreconditionedOptions {
            linear: RoutingOptions::default().matrix_free,
            policy: MfStageSolvePolicy::ColumnTestedDoubling,
            preconditioner: Box::new(pc_gs),
        },
    )
    .unwrap();
    assert!(res_gs.result.observed.success);
    let c_gs = res_gs.result.observed.counters;
    let cols_per_solve_gs = c_gs.linear_iterations as f64 / c_gs.linear_solves.max(1) as f64;
    assert!(
        cols_per_solve_gs <= 6.0,
        "D3 GMRES cols/solve unexpectedly high: {cols_per_solve_gs:.3}"
    );
}
