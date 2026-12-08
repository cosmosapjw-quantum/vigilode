//! Audit probe (2026-12-08, unit research/referee_exec_audit_20261208, finding AF-1): why
//! does the RL-N2 registered matrix-free variant fail on the cusp1d(400) replay of RL-N16
//! while the driver-level P1 arm succeeds? The problem and settings are copied from
//! benchmarks/adversarial_r2/rust_runner/src/bin/rl_n16_stage_eval.rs (cusp1d_400, rtol =
//! atol = 1e-6, h0 = 1e-3, span (0, 0.7), 1,000,000 attempts). Every arm goes through the
//! facade, so the guard is the same; the arms differ in policy, kernels and entry point.
//!
//! Without arguments the RHS returns `Ok` even when its output is non-finite, as RL-N16's
//! facade closure does; the facade treats that as a terminal contract violation and every
//! arm stops at t = 2e-4. With the argument `recoverable` a non-finite output is returned as
//! `CallbackError::Recoverable`; every arm then succeeds (547 accepted, 306 rejected) and the
//! registered route takes 161,454 JVPs against P1's 161,462. Records:
//! research/referee_exec_audit_20261208/data/cusp1d_*.jsonl.
//!
//!   cargo run --locked --profile measurement --bin cusp1d_audit
//!   cargo run --locked --profile measurement --bin cusp1d_audit -- recoverable

use std::f64::consts::PI;
use std::sync::Arc;

use serde_json::json;
use vigilode::mf_coupled::MfCoupledOptions;
use vigilode::{
    Atol, CallbackError, Jacobian, MethodChoice, MethodParams, MethodRegistry, MethodResult,
    MfStageSolvePolicy, Options, Problem, Rodas5pOptInRoute, Solution, VigilODE,
};

type Rhs = Arc<dyn Fn(&[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
type Jvp = Arc<dyn Fn(&[f64], &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
type Arm<'a> = (&'a str, Box<dyn Fn() -> Result<Solution, String> + 'a>);

const CELLS: usize = 400;
const INV_EPS: f64 = 1.0e4;

fn cusp1d_400() -> (Problem, Vec<f64>) {
    let n = 3 * CELLS;
    let dc = (CELLS * CELLS) as f64 / 144.0;
    let laplace = move |w: &[f64], i: usize, s: usize| {
        let left = if i == 0 { CELLS - 1 } else { i - 1 };
        let right = if i + 1 == CELLS { 0 } else { i + 1 };
        dc * (w[3 * left + s] - 2.0 * w[3 * i + s] + w[3 * right + s])
    };
    let rhs: Rhs = Arc::new(move |w: &[f64], out: &mut [f64]| {
        for i in 0..CELLS {
            let (y, a, b) = (w[3 * i], w[3 * i + 1], w[3 * i + 2]);
            let u = (y - 0.7) * (y - 1.3);
            let v = u / (u + 0.1);
            out[3 * i] = -(y * y * y + a * y + b) * INV_EPS + laplace(w, i, 0);
            out[3 * i + 1] = b + 0.07 * v + laplace(w, i, 1);
            out[3 * i + 2] = (1.0 - a * a) * b - a - 0.4 * y + 0.035 * v + laplace(w, i, 2);
        }
        Ok(())
    });
    let jvp: Jvp = Arc::new(move |w: &[f64], d: &[f64], out: &mut [f64]| {
        for i in 0..CELLS {
            let (y, a, b) = (w[3 * i], w[3 * i + 1], w[3 * i + 2]);
            let (dy, da, db) = (d[3 * i], d[3 * i + 1], d[3 * i + 2]);
            let u = (y - 0.7) * (y - 1.3);
            let dv = (2.0 * y - 2.0) * 0.1 / ((u + 0.1) * (u + 0.1)) * dy;
            out[3 * i] = -((3.0 * y * y + a) * dy + y * da + db) * INV_EPS + laplace(d, i, 0);
            out[3 * i + 1] = db + 0.07 * dv + laplace(d, i, 1);
            out[3 * i + 2] = -2.0 * a * b * da + (1.0 - a * a) * db - da - 0.4 * dy
                + 0.035 * dv
                + laplace(d, i, 2);
        }
        Ok(())
    });
    let y0: Vec<f64> = (0..CELLS)
        .flat_map(|i| {
            let angle = 2.0 * PI * (i as f64 + 1.0) / (CELLS as f64);
            [0.0, -2.0 * angle.cos(), 2.0 * angle.sin()]
        })
        .collect();
    let (f, j) = (Arc::clone(&rhs), Arc::clone(&jvp));
    // With a command-line argument "recoverable", a non-finite output is reported as
    // CallbackError::Recoverable, which the facade's callback contract asks for.
    let recoverable = std::env::args().any(|a| a == "recoverable");
    let problem = Problem::new(n, move |_, y, out| {
        f(y, out)?;
        if recoverable && out.iter().any(|v| !v.is_finite()) {
            return Err(CallbackError::Recoverable(
                "non-finite right-hand side".into(),
            ));
        }
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_, y, v, out| j(y, v, out)))
    .autonomous();
    (problem, y0)
}

fn row(arm: &str, result: Result<Solution, String>) -> serde_json::Value {
    match result {
        Ok(sol) => {
            let finite = sol
                .final_state()
                .is_some_and(|s| s.iter().all(|v| v.is_finite()));
            json!({
                "arm": arm,
                "success": sol.is_success(),
                "finite_end_state": finite,
                "status": format!("{:?}", sol.status),
                "driver_message": sol.stats.driver_message,
                "accepted": sol.stats.accepted_steps,
                "rejected": sol.stats.rejected_steps,
                "jvp": sol.stats.counters.jvp_calls,
                "linear_iterations": sol.stats.counters.linear_iterations,
                "entry_point": sol.stats.route.entry_point,
            })
        }
        Err(e) => json!({"arm": arm, "success": false, "error": e}),
    }
}

fn main() {
    let (problem, y0) = cusp1d_400();
    let span = (0.0, 0.7);
    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-6),
        h0: 1.0e-3,
        max_steps: 1_000_000,
        ..Options::default()
    };
    let coupled = |fast_kernels: bool| MfCoupledOptions {
        inner_rtol_factor: f64::MIN_POSITIVE,
        policy: MfStageSolvePolicy::ColumnTested,
        fast_kernels,
    };
    let arms: Vec<Arm<'_>> = vec![
        (
            "facade_S",
            Box::new(|| {
                VigilODE::solve_matrix_free(&problem, span, &y0, &opts, MfStageSolvePolicy::Shipped)
                    .map_err(|e| format!("{e:?}"))
            }),
        ),
        (
            "facade_P1",
            Box::new(|| {
                VigilODE::solve_matrix_free(
                    &problem,
                    span,
                    &y0,
                    &opts,
                    MfStageSolvePolicy::ColumnTested,
                )
                .map_err(|e| format!("{e:?}"))
            }),
        ),
        (
            "coupled_strict_routed",
            Box::new(|| {
                VigilODE::solve_matrix_free_coupled(&problem, span, &y0, &opts, coupled(false))
                    .map_err(|e| format!("{e:?}"))
            }),
        ),
        (
            "coupled_fast_routed_default",
            Box::new(|| {
                VigilODE::solve_matrix_free_coupled(
                    &problem,
                    span,
                    &y0,
                    &opts,
                    MfCoupledOptions::default(),
                )
                .map_err(|e| format!("{e:?}"))
            }),
        ),
        (
            "registry_MatrixFreeRegistered",
            Box::new(|| {
                let params = MethodParams {
                    opt_in_route: Rodas5pOptInRoute::MatrixFreeRegistered {
                        fallback_to_shipped: false,
                    },
                    ..MethodParams::default()
                };
                MethodRegistry::route_with(
                    &problem,
                    &opts,
                    &MethodChoice::Explicit("rodas5p"),
                    &params,
                )
                .map_err(|e| e.to_string())
                .and_then(|plan| {
                    MethodRegistry::solve(&problem, span, &y0, &opts, &plan)
                        .map_err(|e| e.to_string())
                })
                .and_then(|m| match m.into_result() {
                    MethodResult::Rodas5p(sol) => Ok(sol),
                    _ => Err("unexpected MethodResult".to_string()),
                })
            }),
        ),
    ];
    for (name, run) in &arms {
        println!("{}", row(name, run()));
    }
}
