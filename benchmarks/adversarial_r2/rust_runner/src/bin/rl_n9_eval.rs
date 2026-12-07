use rodas5p_integrators::mol::v2_r2::{
    AllenCahn4Sbp, CartesianLaplacian4Sbp, GrayScott4Sbp, MolLineStagePreconditioner,
};
use rodas5p_integrators::mol::{Boundary, CartesianGrid, MolOperator};
use rodas5p_integrators::stage_clients::{TensorSbp4Species, TensorSbp4StageClient};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    RoutingOptions, StagePreconditioner, integrate_rodas5p_fast_client_observed_with_atol,
    integrate_rodas5p_mf_fast_observed_preconditioned,
};
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

fn min_time_two_passes<T>(reps: usize, mut f: impl FnMut() -> T) -> (f64, T) {
    let mut last = f();
    let mut best = f64::INFINITY;
    for _pass in 0..2 {
        let t0 = Instant::now();
        for _ in 0..reps {
            last = black_box(f());
        }
        let dt = t0.elapsed().as_secs_f64() / reps as f64;
        if dt < best {
            best = dt;
        }
    }
    (best, last)
}

fn main() {
    let loadavg = std::fs::read_to_string("/proc/loadavg")
        .unwrap_or_default()
        .trim()
        .to_string();

    // D1: 3D PND Helmholtz at 12^3 (n = 1728)
    let lengths3 = [1.0, 1.2, 0.9];
    let diff3 = [0.15, 0.12, 0.18];
    let bcs3 = [
        Boundary::Periodic,
        Boundary::NeumannZero,
        Boundary::DirichletZero,
    ];
    let decay3 = 1.5;
    let g1 = CartesianGrid::new(&[12, 12, 12], &lengths3, &bcs3).unwrap();
    let op1 = CartesianLaplacian4Sbp::new(g1.clone(), &diff3).unwrap();
    let n1 = op1.dimension();
    assert_eq!(n1, 1728);

    // Measure one-time eigendecomposition setup wall time at n = 1728 (12^3).
    let (setup_s_1728, mut pc1_check) = min_time_two_passes(20, || {
        TensorSbp4StageClient::new(
            &g1,
            vec![TensorSbp4Species {
                diffusivities: diff3.to_vec(),
                linear_shift: -decay3,
            }],
        )
        .unwrap()
    });

    // Linear stage residual on D1 (12^3)
    let b1: Vec<f64> = (0..n1).map(|i| ((i as f64 + 1.0) * 0.37).sin()).collect();
    let alpha = 25.0_f64;
    pc1_check.prepare(alpha).unwrap();
    let mut x1 = b1.clone();
    pc1_check.apply(&mut x1).unwrap();
    let mut lx1 = vec![0.0; n1];
    op1.apply_into(0.0, &x1, &mut lx1).unwrap();
    let b1_norm = b1.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let res_d1 = (0..n1)
        .map(|i| ((alpha + decay3) * x1[i] - lx1[i] - b1[i]).abs())
        .fold(0.0_f64, f64::max)
        / b1_norm;

    // D1 full IVP: compare line_penta vs tensor_sbp4 preconditioner vs tensor_sbp4 direct StageLinearSystem
    let y0_d1: Vec<f64> = (0..n1)
        .map(|c| {
            let x = g1.centre(c);
            0.4 * (2.0 * PI * x[0] / lengths3[0]).cos()
                * (PI * x[1] / lengths3[1]).cos()
                * (PI * x[2] / lengths3[2]).sin()
                + 0.2 * (PI * x[2] / lengths3[2]).sin()
        })
        .collect();
    let op1_arc: Arc<dyn MolOperator> = Arc::new(op1);
    let op1_r = Arc::clone(&op1_arc);
    let op1_j = Arc::clone(&op1_arc);
    let ode_d1 = OdeProblem::new(
        "d1-12x12x12",
        n1,
        Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| {
            op1_r.apply_into(t, y, dy)?;
            for (d, &yv) in dy.iter_mut().zip(y.iter()) {
                *d -= decay3 * yv;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |t: f64, y: &[f64], v: &[f64], jv: &mut [f64]| {
                op1_j.jvp_into(t, y, v, jv)?;
                for (d, &vv) in jv.iter_mut().zip(v.iter()) {
                    *d -= decay3 * vv;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let adaptive_d1 = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };
    let sched_d1 = OutputSchedule::new(vec![0.0, 0.25]).unwrap();
    let atol_d1 = vec![1.0e-8; n1];

    let (wall_d1_line, res_d1_line) = min_time_two_passes(2, || {
        let pc = MolLineStagePreconditioner::pentadiagonal_linear(op1_arc.as_ref(), 0).unwrap();
        integrate_rodas5p_mf_fast_observed_preconditioned(
            &ode_d1,
            (0.0, 0.25),
            &y0_d1,
            &adaptive_d1,
            &sched_d1,
            MfPreconditionedOptions {
                linear: RoutingOptions::default().matrix_free,
                policy: MfStageSolvePolicy::ColumnTestedDoubling,
                preconditioner: Box::new(pc),
            },
        )
        .unwrap()
    });
    let (wall_d1_tensor_pc, res_d1_tensor_pc) = min_time_two_passes(3, || {
        let pc = TensorSbp4StageClient::new(
            &g1,
            vec![TensorSbp4Species {
                diffusivities: diff3.to_vec(),
                linear_shift: -decay3,
            }],
        )
        .unwrap();
        integrate_rodas5p_mf_fast_observed_preconditioned(
            &ode_d1,
            (0.0, 0.25),
            &y0_d1,
            &adaptive_d1,
            &sched_d1,
            MfPreconditionedOptions {
                linear: RoutingOptions::default().matrix_free,
                policy: MfStageSolvePolicy::ColumnTestedDoubling,
                preconditioner: Box::new(pc),
            },
        )
        .unwrap()
    });
    let (wall_d1_tensor_direct, (res_d1_direct, _, _)) = min_time_two_passes(3, || {
        let client = TensorSbp4StageClient::new(
            &g1,
            vec![TensorSbp4Species {
                diffusivities: diff3.to_vec(),
                linear_shift: -decay3,
            }],
        )
        .unwrap();
        integrate_rodas5p_fast_client_observed_with_atol(
            &ode_d1,
            Box::new(client),
            (0.0, 0.25),
            &y0_d1,
            &adaptive_d1,
            &sched_d1,
            &atol_d1,
        )
        .unwrap()
    });

    let c_d1_line = res_d1_line.result.observed.counters;
    let c_d1_tpc = res_d1_tensor_pc.result.observed.counters;
    let c_d1_tdir = res_d1_direct.observed.counters;
    let line_time_per_step = wall_d1_line / c_d1_line.accepted_steps.max(1) as f64;
    let setup_in_line_steps = setup_s_1728 / line_time_per_step;
    let d1_cols_per_solve =
        c_d1_tpc.linear_iterations as f64 / c_d1_tpc.linear_solves.max(1) as f64;

    // D2: 2D Allen-Cahn (24x24)
    let g2 = CartesianGrid::new(
        &[24, 24],
        &[1.0, 1.0],
        &[Boundary::Periodic, Boundary::Periodic],
    )
    .unwrap();
    let d_ac = 0.08_f64 * 0.08_f64;
    let op_ac_lin = CartesianLaplacian4Sbp::new(g2.clone(), &[d_ac, d_ac]).unwrap();
    let n2 = g2.count();
    let mut pc2 = TensorSbp4StageClient::new(
        &g2,
        vec![TensorSbp4Species {
            diffusivities: vec![d_ac, d_ac],
            linear_shift: 0.0,
        }],
    )
    .unwrap();
    let b2: Vec<f64> = (0..n2).map(|i| ((i as f64 + 1.0) * 0.23).cos()).collect();
    pc2.prepare(alpha).unwrap();
    let mut x2 = b2.clone();
    pc2.apply(&mut x2).unwrap();
    let mut lx2 = vec![0.0; n2];
    op_ac_lin.apply_into(0.0, &x2, &mut lx2).unwrap();
    let b2_norm = b2.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let res_d2 = (0..n2)
        .map(|i| (alpha * x2[i] - lx2[i] - b2[i]).abs())
        .fold(0.0_f64, f64::max)
        / b2_norm;

    let ac_op: Arc<dyn MolOperator> = Arc::new(AllenCahn4Sbp::new(g2.clone(), d_ac).unwrap());
    let ac_r = Arc::clone(&ac_op);
    let ac_j = Arc::clone(&ac_op);
    let ode_d2 = OdeProblem::new(
        "d2-24x24",
        n2,
        Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| ac_r.apply_into(t, y, dy)),
        None,
        None,
        Some(Arc::new(
            move |t: f64, y: &[f64], v: &[f64], jv: &mut [f64]| ac_j.jvp_into(t, y, v, jv),
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let y0_d2: Vec<f64> = (0..n2)
        .map(|c| {
            let x = g2.centre(c);
            0.5 * (2.0 * PI * x[0]).sin() * (2.0 * PI * x[1]).cos() + 0.25 * (4.0 * PI * x[0]).cos()
        })
        .collect();
    let sched_d2 = OutputSchedule::new(vec![0.0, 0.5]).unwrap();
    let (wall_d2_line, res_d2_line) = min_time_two_passes(2, || {
        let pc = MolLineStagePreconditioner::pentadiagonal_linear(ac_op.as_ref(), 0).unwrap();
        integrate_rodas5p_mf_fast_observed_preconditioned(
            &ode_d2,
            (0.0, 0.5),
            &y0_d2,
            &adaptive_d1,
            &sched_d2,
            MfPreconditionedOptions {
                linear: RoutingOptions::default().matrix_free,
                policy: MfStageSolvePolicy::ColumnTestedDoubling,
                preconditioner: Box::new(pc),
            },
        )
        .unwrap()
    });
    let (wall_d2_tensor_pc, res_d2_tensor_pc) = min_time_two_passes(3, || {
        let pc = TensorSbp4StageClient::new(
            &g2,
            vec![TensorSbp4Species {
                diffusivities: vec![d_ac, d_ac],
                linear_shift: 0.0,
            }],
        )
        .unwrap();
        integrate_rodas5p_mf_fast_observed_preconditioned(
            &ode_d2,
            (0.0, 0.5),
            &y0_d2,
            &adaptive_d1,
            &sched_d2,
            MfPreconditionedOptions {
                linear: RoutingOptions::default().matrix_free,
                policy: MfStageSolvePolicy::ColumnTestedDoubling,
                preconditioner: Box::new(pc),
            },
        )
        .unwrap()
    });
    let c_d2_line = res_d2_line.result.observed.counters;
    let c_d2_tpc = res_d2_tensor_pc.result.observed.counters;
    let d2_cols_per_solve =
        c_d2_tpc.linear_iterations as f64 / c_d2_tpc.linear_solves.max(1) as f64;

    // D3: 2D Gray-Scott (24x24 x 2 interleaved)
    let (du, dv, feed, kill) = (2.0e-4, 1.0e-4, 0.04, 0.06);
    let op_u = CartesianLaplacian4Sbp::new(g2.clone(), &[du, du]).unwrap();
    let op_v = CartesianLaplacian4Sbp::new(g2.clone(), &[dv, dv]).unwrap();
    let mut pc3 = TensorSbp4StageClient::new(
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
    let res_d3 = (0..n2)
        .map(|c| {
            let ru = ((alpha + feed) * xu[c] - lxu[c] - b3[2 * c]).abs();
            let rv = ((alpha + feed + kill) * xv[c] - lxv[c] - b3[2 * c + 1]).abs();
            ru.max(rv)
        })
        .fold(0.0_f64, f64::max)
        / b3_norm;

    let gs_op: Arc<dyn MolOperator> =
        Arc::new(GrayScott4Sbp::new(g2.clone(), du, dv, feed, kill).unwrap());
    let gs_r = Arc::clone(&gs_op);
    let gs_j = Arc::clone(&gs_op);
    let ode_d3 = OdeProblem::new(
        "d3-24x24",
        n3,
        Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| gs_r.apply_into(t, y, dy)),
        None,
        None,
        Some(Arc::new(
            move |t: f64, y: &[f64], v: &[f64], jv: &mut [f64]| gs_j.jvp_into(t, y, v, jv),
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut y0_d3 = vec![0.0; n3];
    for c in 0..n2 {
        let x = g2.centre(c);
        let s = ((x[0] - 0.5).powi(2) + (x[1] - 0.5).powi(2)) / 0.04;
        let bump = (-s).exp();
        y0_d3[2 * c] = 1.0 - 0.5 * bump;
        y0_d3[2 * c + 1] = 0.25 * bump;
    }
    let sched_d3 = OutputSchedule::new(vec![0.0, 2.0]).unwrap();
    let (wall_d3_line, res_d3_line) = min_time_two_passes(2, || {
        let pc = MolLineStagePreconditioner::pentadiagonal_linear(gs_op.as_ref(), 0).unwrap();
        integrate_rodas5p_mf_fast_observed_preconditioned(
            &ode_d3,
            (0.0, 2.0),
            &y0_d3,
            &adaptive_d1,
            &sched_d3,
            MfPreconditionedOptions {
                linear: RoutingOptions::default().matrix_free,
                policy: MfStageSolvePolicy::ColumnTestedDoubling,
                preconditioner: Box::new(pc),
            },
        )
        .unwrap()
    });
    let (wall_d3_tensor_pc, res_d3_tensor_pc) = min_time_two_passes(3, || {
        let pc = TensorSbp4StageClient::new(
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
        integrate_rodas5p_mf_fast_observed_preconditioned(
            &ode_d3,
            (0.0, 2.0),
            &y0_d3,
            &adaptive_d1,
            &sched_d3,
            MfPreconditionedOptions {
                linear: RoutingOptions::default().matrix_free,
                policy: MfStageSolvePolicy::ColumnTestedDoubling,
                preconditioner: Box::new(pc),
            },
        )
        .unwrap()
    });
    let c_d3_line = res_d3_line.result.observed.counters;
    let c_d3_tpc = res_d3_tensor_pc.result.observed.counters;
    let d3_cols_per_solve =
        c_d3_tpc.linear_iterations as f64 / c_d3_tpc.linear_solves.max(1) as f64;

    let max_cols_per_solve = d1_cols_per_solve
        .max(d2_cols_per_solve)
        .max(d3_cols_per_solve);
    let max_linear_res = res_d1.max(res_d2).max(res_d3);
    let kill_triggered = setup_in_line_steps > 10.0;
    let verdict = if kill_triggered {
        "KILLED_NEGATIVE"
    } else {
        "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD"
    };

    let rows: Vec<Value> = vec![
        json!({
            "case_id": "D1_helmholtz_3d_pnd",
            "grid": [12, 12, 12],
            "n": n1,
            "linear_stage_rel_residual": res_d1,
            "line_penta": {
                "accepted_steps": c_d1_line.accepted_steps,
                "linear_solves": c_d1_line.linear_solves,
                "linear_iters": c_d1_line.linear_iterations,
                "cols_per_solve": c_d1_line.linear_iterations as f64 / c_d1_line.linear_solves.max(1) as f64,
                "wall_s": wall_d1_line,
                "wall_s_per_step": line_time_per_step
            },
            "tensor_sbp4_precond": {
                "accepted_steps": c_d1_tpc.accepted_steps,
                "linear_solves": c_d1_tpc.linear_solves,
                "linear_iters": c_d1_tpc.linear_iterations,
                "cols_per_solve": d1_cols_per_solve,
                "wall_s": wall_d1_tensor_pc,
                "speedup_vs_line_penta": wall_d1_line / wall_d1_tensor_pc
            },
            "tensor_sbp4_direct_client": {
                "accepted_steps": c_d1_tdir.accepted_steps,
                "linear_solves": c_d1_tdir.linear_solves,
                "linear_iters": c_d1_tdir.linear_iterations,
                "wall_s": wall_d1_tensor_direct,
                "speedup_vs_line_penta": wall_d1_line / wall_d1_tensor_direct
            }
        }),
        json!({
            "case_id": "D2_allen_cahn_2d",
            "grid": [24, 24],
            "n": n2,
            "linear_stage_rel_residual": res_d2,
            "line_penta": {
                "accepted_steps": c_d2_line.accepted_steps,
                "linear_solves": c_d2_line.linear_solves,
                "linear_iters": c_d2_line.linear_iterations,
                "cols_per_solve": c_d2_line.linear_iterations as f64 / c_d2_line.linear_solves.max(1) as f64,
                "wall_s": wall_d2_line
            },
            "tensor_sbp4_precond": {
                "accepted_steps": c_d2_tpc.accepted_steps,
                "linear_solves": c_d2_tpc.linear_solves,
                "linear_iters": c_d2_tpc.linear_iterations,
                "cols_per_solve": d2_cols_per_solve,
                "wall_s": wall_d2_tensor_pc,
                "speedup_vs_line_penta": wall_d2_line / wall_d2_tensor_pc
            }
        }),
        json!({
            "case_id": "D3_gray_scott_2d",
            "grid": [24, 24],
            "n": n3,
            "linear_stage_rel_residual": res_d3,
            "line_penta": {
                "accepted_steps": c_d3_line.accepted_steps,
                "linear_solves": c_d3_line.linear_solves,
                "linear_iters": c_d3_line.linear_iterations,
                "cols_per_solve": c_d3_line.linear_iterations as f64 / c_d3_line.linear_solves.max(1) as f64,
                "wall_s": wall_d3_line
            },
            "tensor_sbp4_precond": {
                "accepted_steps": c_d3_tpc.accepted_steps,
                "linear_solves": c_d3_tpc.linear_solves,
                "linear_iters": c_d3_tpc.linear_iterations,
                "cols_per_solve": d3_cols_per_solve,
                "wall_s": wall_d3_tensor_pc,
                "speedup_vs_line_penta": wall_d3_line / wall_d3_tensor_pc
            }
        }),
    ];

    let out = json!({
        "schema": "vigilode.rl_n9_eval.v1",
        "node_id": "RL-N9",
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "host_state": {
            "loadavg": loadavg,
            "note": "diagnostic_only same-process min-of-two-passes timing"
        },
        "setup_cost_n1728": {
            "setup_wall_s": setup_s_1728,
            "line_penta_step_wall_s": line_time_per_step,
            "setup_equivalent_line_steps": setup_in_line_steps,
            "kill_threshold_line_steps": 10.0,
            "kill_triggered": kill_triggered
        },
        "summary": {
            "verdict": verdict,
            "kill_triggered_setup_gt_10_line_steps": kill_triggered,
            "setup_equivalent_line_steps": setup_in_line_steps,
            "max_linear_stage_rel_residual": max_linear_res,
            "d1_cols_per_solve": d1_cols_per_solve,
            "d2_cols_per_solve": d2_cols_per_solve,
            "d3_cols_per_solve": d3_cols_per_solve,
            "max_cols_per_solve": max_cols_per_solve,
            "all_cols_per_solve_le_3": max_cols_per_solve <= 3.0
        },
        "rows": rows
    });

    let out_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "research/referee_exec_20261207/RL-N9/RL_N9_EVAL.json".to_string());
    std::fs::write(&out_path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&out["summary"]).unwrap());
}
