//! Separate instrumented 9-stage full-WF cost probe for VIGILODE-RC-MASS-COST (R2/C2).
//! Never linked into the un-instrumented C8 Williams timing binaries.

use rodas5p_core::{CoreResult, DenseMatrix};
use rodas5p_integrators::stage_clients::rc_cost_prof;
use rodas5p_integrators::stage_clients::{MassDenseLuClient, MassSafetyMode};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
};
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;

fn build_c8_ode(n: usize) -> (Vec<f64>, OdeProblem, Vec<f64>) {
    let dx = 1.0 / ((n - 1) as f64);
    let diff = 0.04 / (dx * dx);
    let mut mass = vec![0.0; n * n];
    for i in 0..n - 1 {
        mass[i * n + i] = 1.0;
    }
    let mut y0 = vec![0.0; n];
    for (i, slot) in y0.iter_mut().enumerate().take(n - 1) {
        let x = (i as f64) * dx;
        *slot = 0.4 + 0.3 * (std::f64::consts::PI * x).sin() + 0.1 * x;
    }
    y0[n - 1] = 0.5 * y0[0] + 0.5 * y0[n - 2];

    let fill_rhs = move |y: &[f64], out: &mut [f64]| {
        for i in 0..n - 1 {
            let yl = if i > 0 { y[i - 1] } else { y[0] };
            let yr = if i + 1 < n - 1 { y[i + 1] } else { y[n - 1] };
            out[i] = diff * (yl - 2.0 * y[i] + yr) - 0.5 * y[i] * (1.0 + 0.2 * y[i]);
        }
        out[n - 1] = y[n - 1] - 0.5 * y[0] - 0.5 * y[n - 2];
    };
    let fill_jac = move |y: &[f64], s: &mut [f64]| {
        s.fill(0.0);
        for i in 0..n - 1 {
            let row = &mut s[i * n..(i + 1) * n];
            let reac_d = -0.5 * (1.0 + 0.4 * y[i]);
            if i == 0 {
                row[0] = -diff + reac_d;
                row[1] = diff;
            } else {
                row[i - 1] = diff;
                row[i] = -2.0 * diff + reac_d;
                row[i + 1] = diff;
            }
        }
        let last = &mut s[(n - 1) * n..n * n];
        last[0] = -0.5;
        last[n - 2] = -0.5;
        last[n - 1] = 1.0;
    };

    let ode = OdeProblem::new(
        format!("c8_prof_{n}"),
        n,
        Arc::new(move |_, y, out| {
            fill_rhs(y, out);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            fill_jac(y, m.as_mut_slice());
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_jacobian_into(Arc::new(move |_, y, out: &mut DenseMatrix| {
        fill_jac(y, out.as_mut_slice());
        Ok(())
    }));

    (mass, ode, y0)
}

fn bucket_json(b: &rc_cost_prof::Bucket) -> serde_json::Value {
    let (calls, bytes, ns) = b.get();
    json!({"calls": calls, "bytes": bytes, "ns": ns})
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let label = args.get(1).map(String::as_str).unwrap_or("rc_extent");
    let reps: usize = args
        .get(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(21);

    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };

    for n in [64usize, 65, 180] {
        let (mass, ode, y0) = build_c8_ode(n);
        let atol_vec = vec![1.0e-8; n];

        for (mode_name, mode) in [
            ("legacy_guard", MassSafetyMode::LegacyGuard),
            ("safe_default", MassSafetyMode::SafeDefault),
        ] {
            // 3 warmup runs
            for _ in 0..3 {
                let c = Box::new(MassDenseLuClient::with_safety_mode(n, &mass, mode).unwrap());
                let res = integrate_rodas5p_fast_client_dense_observed_with_interior(
                    &ode,
                    c,
                    (0.0, 0.25),
                    &y0,
                    &adaptive,
                    &atol_vec,
                    FastInteriorControl::WFilteredEnforce,
                )
                .unwrap();
                assert!(res.partial.is_none());
            }

            for rep in 0..reps {
                rc_cost_prof::reset_all();
                let t0 = Instant::now();
                let c = Box::new(MassDenseLuClient::with_safety_mode(n, &mass, mode).unwrap());
                let res = integrate_rodas5p_fast_client_dense_observed_with_interior(
                    &ode,
                    c,
                    (0.0, 0.25),
                    &y0,
                    &adaptive,
                    &atol_vec,
                    FastInteriorControl::WFilteredEnforce,
                )
                .unwrap();
                let total_ns = t0.elapsed().as_nanos() as u64;
                assert!(res.partial.is_none());
                let cnt = res.fast.observed.counters;
                let (c_eta, b_eta, ns_eta) = rc_cost_prof::RESIDUAL_ETA.get();
                let (c_can, b_can, ns_can) = rc_cost_prof::RESIDUAL_CANCEL.get();
                println!(
                    "{}",
                    json!({
                        "build": label,
                        "mode": mode_name,
                        "n": n,
                        "rep": rep,
                        "total_ns": total_ns,
                        "attempts": res.fast.attempts,
                        "accepted_steps": res.fast.accepted_steps,
                        "rejected_steps": res.fast.rejected_steps,
                        "jacobian_builds": cnt.jacobian_builds,
                        "direct_factorizations": cnt.direct_factorizations,
                        "direct_solve_calls": cnt.direct_solve_calls,
                        "rhs_calls": cnt.rhs_calls,
                        "interior_back_solves": res.interior.back_solves,
                        "stages": {
                            "setup_client": bucket_json(&rc_cost_prof::SETUP_CLIENT),
                            "assembly": bucket_json(&rc_cost_prof::ASSEMBLY),
                            "nonfinite_check": bucket_json(&rc_cost_prof::NONFINITE),
                            "w_copy": bucket_json(&rc_cost_prof::W_COPY),
                            "row_span_and_norm": bucket_json(&rc_cost_prof::ROW_SPAN_NORM),
                            "pivot_lu": bucket_json(&rc_cost_prof::PIVOT_LU),
                            "triangular_solve": bucket_json(&rc_cost_prof::TRI_SOLVE),
                            "residual": {"calls": c_eta, "bytes": b_eta + b_can, "ns": ns_eta + ns_can},
                            "residual_eta": {"calls": c_eta, "bytes": b_eta, "ns": ns_eta},
                            "residual_cancel": {"calls": c_can, "bytes": b_can, "ns": ns_can},
                            "stage_rhs_check": bucket_json(&rc_cost_prof::STAGE_RHS_CHECK),
                            "dense_wf": bucket_json(&rc_cost_prof::DENSE_WF)
                        }
                    })
                );
            }
        }
    }
}
