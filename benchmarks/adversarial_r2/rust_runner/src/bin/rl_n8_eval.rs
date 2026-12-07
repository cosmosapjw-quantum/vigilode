use rodas5p_integrators::mol::v2_r2::{MolLineStagePreconditioner, SphereLaplacian4Fv};
use rodas5p_integrators::mol::{MolOperator, SphereGrid, SphereLaplacian};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_preconditioned,
};
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;
use vigilode::sphere_across_pole::{SphereAcrossPole4, solve_sphere_across_pole_diffusion};
use vigilode::{Atol, Options};

fn eval_y10(theta: f64, _phi: f64) -> f64 {
    theta.cos()
}
fn eval_y22(theta: f64, phi: f64) -> f64 {
    theta.sin().powi(2) * (2.0 * phi).cos()
}
fn eval_y32(theta: f64, phi: f64) -> f64 {
    theta.sin().powi(2) * theta.cos() * (2.0 * phi).cos()
}

fn truncation_inf_error(nlat: usize, nlon: usize, f: fn(f64, f64) -> f64, eig: f64) -> f64 {
    let op = SphereAcrossPole4::new(nlat, nlon, 1.0, 1.0).unwrap();
    let n = op.len();
    let mut u = vec![0.0; n];
    let mut lu = vec![0.0; n];
    for (c, slot) in u.iter_mut().enumerate().take(n) {
        let (th, ph) = op.centre(c);
        *slot = f(th, ph);
    }
    op.apply_into(&u, &mut lu).unwrap();
    (0..n)
        .map(|c| (lu[c] - (-eig * u[c])).abs())
        .fold(0.0_f64, f64::max)
}

fn errors_inf_and_l2w(y: &[f64], exact: &[f64], weights: &[f64]) -> (f64, f64) {
    let mut err_inf = 0.0_f64;
    let mut diff_w = 0.0_f64;
    let mut tot_w = 0.0_f64;
    for ((&a, &b), &w) in y.iter().zip(exact.iter()).zip(weights.iter()) {
        let d = (a - b).abs();
        if d > err_inf {
            err_inf = d;
        }
        diff_w += w * d * d;
        tot_w += w;
    }
    (err_inf, (diff_w / tot_w).sqrt())
}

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

fn solve_mol_sphere(
    op: Arc<dyn MolOperator>,
    y0: &[f64],
    t1: f64,
    rtol: f64,
    atol: f64,
) -> (Vec<f64>, u64, u64) {
    let n = op.dimension();
    let op_rhs = Arc::clone(&op);
    let op_jvp = Arc::clone(&op);
    let ode = OdeProblem::new(
        "sphere-mol-ref",
        n,
        Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| op_rhs.apply_into(t, y, dy)),
        None,
        None,
        Some(Arc::new(
            move |t: f64, y: &[f64], v: &[f64], jv: &mut [f64]| op_jvp.jvp_into(t, y, v, jv),
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: 1.0e-3_f64.min(t1 * 0.1),
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };
    let sched = OutputSchedule::new(vec![0.0, t1]).unwrap();
    let pc = MolLineStagePreconditioner::pentadiagonal_linear(op.as_ref(), 0).unwrap();
    let res = integrate_rodas5p_mf_fast_observed_preconditioned(
        &ode,
        (0.0, t1),
        y0,
        &adaptive,
        &sched,
        MfPreconditionedOptions {
            linear: RoutingOptions::default().matrix_free,
            policy: MfStageSolvePolicy::ColumnTestedDoubling,
            preconditioner: Box::new(pc),
        },
    )
    .unwrap();
    let yf = res.result.observed.y.last().cloned().unwrap_or_default();
    let c = res.result.observed.counters;
    (yf, c.accepted_steps, c.linear_iterations)
}

fn main() {
    let loadavg = std::fs::read_to_string("/proc/loadavg")
        .unwrap_or_default()
        .trim()
        .to_string();

    // 1. Truncation order check in L_inf on Y10, Y22, Y32.
    let mut trunc_rows: Vec<Value> = Vec::new();
    let mut min_order = f64::INFINITY;
    for &(name, f, eig) in &[
        ("Y10", eval_y10 as fn(f64, f64) -> f64, 2.0_f64),
        ("Y22", eval_y22 as fn(f64, f64) -> f64, 6.0_f64),
        ("Y32", eval_y32 as fn(f64, f64) -> f64, 12.0_f64),
    ] {
        let e16 = truncation_inf_error(16, 32, f, eig);
        let e32 = truncation_inf_error(32, 64, f, eig);
        let e64 = truncation_inf_error(64, 128, f, eig);
        let p1 = (e16 / e32).log2();
        let p2 = (e32 / e64).log2();
        min_order = min_order.min(p1).min(p2);
        trunc_rows.push(json!({
            "mode": name,
            "eigenvalue": -eig,
            "err_inf_16x32": e16,
            "err_inf_32x64": e32,
            "err_inf_64x128": e64,
            "order_16_32": p1,
            "order_32_64": p2
        }));
    }

    // 2. D4 (Y22) & D5 (Y10 adversarial zonal) PDE evaluation vs r=1 and pinned r=2 FV4.
    let diff = 0.2_f64;
    let t1 = 0.25_f64;
    let rtol = 1.0e-8;
    let atol = 1.0e-10;
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        max_steps: 20_000,
        ..Default::default()
    };

    let mut pde_rows: Vec<Value> = Vec::new();
    let mut all_r2_le_r1 = true;
    let mut all_zero_krylov = true;

    for &(case_id, mode, f, eig) in &[
        (
            "D4_sphere_diffusion_band_y22",
            "Y22",
            eval_y22 as fn(f64, f64) -> f64,
            6.0_f64,
        ),
        (
            "D5_sphere_diffusion_zonal_y10_adversarial",
            "Y10",
            eval_y10 as fn(f64, f64) -> f64,
            2.0_f64,
        ),
    ] {
        let decay = (-eig * diff * t1).exp();
        for &(nlat, nlon) in &[(16usize, 32usize), (24, 48), (32, 64)] {
            let grid = SphereGrid::new(nlat, nlon, 1.0).unwrap();
            let op_r1: Arc<dyn MolOperator> =
                Arc::new(SphereLaplacian::new(grid.clone(), diff).unwrap());
            let op_fv4: Arc<dyn MolOperator> =
                Arc::new(SphereLaplacian4Fv::new(grid.clone(), diff).unwrap());
            let op_ap4 = SphereAcrossPole4::new(nlat, nlon, 1.0, diff).unwrap();
            let weights = op_ap4.area_weights();
            let n = op_ap4.len();
            let y0: Vec<f64> = (0..n)
                .map(|c| {
                    let (th, ph) = op_ap4.centre(c);
                    1.0 + 0.8 * f(th, ph)
                })
                .collect();
            let exact: Vec<f64> = (0..n)
                .map(|c| {
                    let (th, ph) = op_ap4.centre(c);
                    1.0 + 0.8 * decay * f(th, ph)
                })
                .collect();

            let (wall_r1, (yf_r1, steps_r1, krylov_r1)) = min_time_two_passes(2, || {
                solve_mol_sphere(Arc::clone(&op_r1), &y0, t1, rtol, atol)
            });
            let (wall_fv4, (yf_fv4, steps_fv4, krylov_fv4)) = min_time_two_passes(2, || {
                solve_mol_sphere(Arc::clone(&op_fv4), &y0, t1, rtol, atol)
            });
            let (wall_ap4, run_ap4) = min_time_two_passes(3, || {
                solve_sphere_across_pole_diffusion(&op_ap4, (0.0, t1), &y0, &opts).unwrap()
            });

            let (inf_r1, l2w_r1) = errors_inf_and_l2w(&yf_r1, &exact, &weights);
            let (inf_fv4, l2w_fv4) = errors_inf_and_l2w(&yf_fv4, &exact, &weights);
            let (inf_ap4, l2w_ap4) = errors_inf_and_l2w(&run_ap4.final_state, &exact, &weights);

            all_r2_le_r1 &= inf_ap4 <= inf_r1 && l2w_ap4 <= l2w_r1;
            all_zero_krylov &= run_ap4.krylov_iterations == 0;

            pde_rows.push(json!({
                "case_id": case_id,
                "mode": mode,
                "grid": [nlat, nlon],
                "r1_sphere_laplacian": {
                    "err_inf": inf_r1,
                    "err_l2w": l2w_r1,
                    "accepted_steps": steps_r1,
                    "krylov_iters": krylov_r1,
                    "wall_s": wall_r1
                },
                "pinned_r2_sphere_fv4": {
                    "err_inf": inf_fv4,
                    "err_l2w": l2w_fv4,
                    "accepted_steps": steps_fv4,
                    "krylov_iters": krylov_fv4,
                    "wall_s": wall_fv4
                },
                "rl_n8_across_pole_4_separable": {
                    "err_inf": inf_ap4,
                    "err_l2w": l2w_ap4,
                    "accepted_steps": run_ap4.accepted_steps,
                    "krylov_iters": run_ap4.krylov_iterations,
                    "factorizations": run_ap4.factorizations,
                    "linear_solves": run_ap4.linear_solves,
                    "wall_s": wall_ap4
                },
                "err_inf_reduction_vs_r1": inf_r1 / inf_ap4.max(1.0e-30),
                "err_l2w_reduction_vs_r1": l2w_r1 / l2w_ap4.max(1.0e-30),
                "err_l2w_reduction_vs_pinned_fv4": l2w_fv4 / l2w_ap4.max(1.0e-30),
                "speedup_vs_r1_mf_line": wall_r1 / wall_ap4,
                "speedup_vs_pinned_fv4_mf_line": wall_fv4 / wall_ap4
            }));
        }
    }

    let kill_triggered = min_order < 3.5;
    let verdict = if kill_triggered {
        "KILLED_NEGATIVE"
    } else {
        "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD"
    };

    let out = json!({
        "schema": "vigilode.rl_n8_eval.v1",
        "node_id": "RL-N8",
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
        "truncation_orders": trunc_rows,
        "pde_rows": pde_rows,
        "summary": {
            "verdict": verdict,
            "kill_triggered_order_below_3p5": kill_triggered,
            "min_truncation_order_linf": min_order,
            "all_pairs_ge_3p9": min_order >= 3.9,
            "all_d4_d5_ap4_error_le_r1": all_r2_le_r1,
            "all_diffusion_stages_zero_krylov": all_zero_krylov
        }
    });

    let out_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "research/referee_exec_20261207/RL-N8/RL_N8_EVAL.json".to_string());
    std::fs::write(&out_path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&out["summary"]).unwrap());
}
