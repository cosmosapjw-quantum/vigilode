//! Diagnostic for the cost statement of the lagged-factorization arms on a
//! problem with a full Jacobian (research run
//! `research/unified_combination_referee_20261201`, node UC-N3-local; protocol
//! in the addendum of its `PREREGISTRATION.md`).
//!
//! Problem: `y' = -D y + eps tanh(G y) + 1` with `D = logspace(0, 5, n)`, a
//! dense `G` (entries uniform with variance `1/n`, from a fixed SplitMix64
//! stream) and `eps = 5`; `y(0) = linspace(-1, 1, n)`, `t` in `[0, 5]`. The
//! Jacobian `-diag(D) + eps diag(sech^2(G y)) G` is full, so one LU costs
//! about `n/3` pairs of triangular solves.
//!
//! Usage: `uc_dense_cost_model <n> <timed runs> [rtol ...]`. One JSON line per
//! (rtol, arm) on stdout. Counts are deterministic; wall time is the median of
//! the timed runs and is diagnostic only.

#[path = "../tests/b1_problems/mod.rs"]
mod b1_problems;

use std::sync::Arc;
use std::time::Instant;

use b1_problems::{Case, config, endpoint_errors, schedule};
use rodas5p_core::{CoreResult, DenseMatrix};
use rodas5p_integrators::{
    LaggedRelaxation, OdeProblem, Rodas5pLaggedOptions, integrate_rodas5p_fast_observed,
    integrate_rodas5p_lagged_relaxed_observed,
};
use serde_json::json;

const EPS: f64 = 5.0;

/// SplitMix64, mapped to a uniform variate on `[-sqrt(3), sqrt(3))` (unit variance).
fn unit_variance_stream(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let u = (z >> 11) as f64 / (1_u64 << 53) as f64;
        (2.0 * u - 1.0) * 3.0_f64.sqrt()
    }
}

fn dense_relaxation(n: usize) -> CoreResult<Case> {
    let mut next = unit_variance_stream(7);
    let scale = 1.0 / (n as f64).sqrt();
    let g: Arc<Vec<f64>> = Arc::new((0..n * n).map(|_| next() * scale).collect());
    let d: Arc<Vec<f64>> = Arc::new(
        (0..n)
            .map(|i| 10.0_f64.powf(5.0 * i as f64 / (n as f64 - 1.0)))
            .collect(),
    );
    let (g_rhs, d_rhs) = (Arc::clone(&g), Arc::clone(&d));
    let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
        for i in 0..n {
            let row = &g_rhs[i * n..(i + 1) * n];
            let s: f64 = row.iter().zip(y).map(|(a, b)| a * b).sum();
            out[i] = -d_rhs[i] * y[i] + EPS * s.tanh() + 1.0;
        }
        Ok(())
    });
    let fill = move |y: &[f64], j: &mut DenseMatrix| {
        let data = j.as_mut_slice();
        for i in 0..n {
            let row = &g[i * n..(i + 1) * n];
            let s: f64 = row.iter().zip(y).map(|(a, b)| a * b).sum();
            let sech2 = 1.0 / s.cosh().powi(2);
            for (out, a) in data[i * n..(i + 1) * n].iter_mut().zip(row) {
                *out = EPS * sech2 * a;
            }
            data[i * n + i] -= d[i];
        }
    };
    let fill_new = fill.clone();
    let jacobian = Arc::new(move |_t: f64, y: &[f64]| {
        let mut j = DenseMatrix::zeros(n, n);
        fill_new(y, &mut j);
        Ok(j)
    });
    let jacobian_into = Arc::new(move |_t: f64, y: &[f64], j: &mut DenseMatrix| {
        fill(y, j);
        Ok(())
    });
    let y0 = (0..n)
        .map(|i| -1.0 + 2.0 * i as f64 / (n as f64 - 1.0))
        .collect();
    Ok(Case {
        id: "dense-relaxation",
        problem: OdeProblem::new(
            format!("dense-relaxation-{n}"),
            n,
            rhs,
            None,
            Some(jacobian),
            None,
            None,
            true,
            None,
            None,
        )?
        .with_jacobian_into(jacobian_into),
        y0,
        span: (0.0, 5.0),
        atol_scale: 1.0e-3,
    })
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n: usize = args
        .first()
        .and_then(|s| s.parse().ok())
        .expect("usage: uc_dense_cost_model <n> <timed runs> [rtol ...]");
    let runs: usize = args
        .get(1)
        .and_then(|s| s.parse().ok())
        .filter(|&r| r >= 1)
        .expect("usage: uc_dense_cost_model <n> <timed runs> [rtol ...]");
    let rtols: Vec<f64> = if args.len() > 2 {
        args[2..].iter().map(|s| s.parse().expect("rtol")).collect()
    } else {
        vec![1.0e-6, 1.0e-8]
    };
    let case = dense_relaxation(n).expect("dense relaxation problem");
    let output = schedule(case.span, 1);
    let reference_rtol = 1.0e-10;
    let reference = integrate_rodas5p_fast_observed(
        &case.problem,
        case.span,
        &case.y0,
        &config(&case, reference_rtol),
        &output,
    )
    .expect("reference run");
    assert!(reference.observed.success, "reference failed");
    let reference_end = reference.observed.y.last().expect("end point").clone();
    for rtol in rtols {
        let adaptive = config(&case, rtol);
        let mut times = vec![0.0; runs];
        let mut fast = None;
        for slot in &mut times {
            let start = Instant::now();
            let run = integrate_rodas5p_fast_observed(
                &case.problem,
                case.span,
                &case.y0,
                &adaptive,
                &output,
            )
            .expect("fast run");
            *slot = start.elapsed().as_secs_f64() * 1e3;
            fast = Some(run);
        }
        let fast = fast.expect("at least one run");
        let (abs, tol) = endpoint_errors(
            fast.observed.y.last().expect("end point"),
            &reference_end,
            &adaptive,
        );
        let c = &fast.observed.counters;
        println!(
            "{}",
            json!({
                "case": case.id, "n": n, "rtol": rtol, "reference_rtol": reference_rtol,
                "arm": "fast", "driver": fast.driver, "success": fast.observed.success,
                "accepted": fast.accepted_steps, "rejected": fast.rejected_steps,
                "attempts": fast.attempts, "jacobian_builds": c.jacobian_builds,
                "factorizations": c.direct_factorizations, "solve_calls": c.direct_solve_calls,
                "rhs_calls": c.rhs_calls, "richardson_iterations": 0,
                "operator_applications": 0, "error_max_abs": abs, "error_tol_units": tol,
                "wall_ms_median": median(&mut times), "wall_runs": runs,
            })
        );
        for (arm, relaxation) in [
            ("lagged-unit", LaggedRelaxation::Unit),
            ("lagged-cayley", LaggedRelaxation::Cayley),
            (
                "lagged-transport1",
                LaggedRelaxation::CayleyTransport { terms: 1 },
            ),
            (
                "lagged-transport2",
                LaggedRelaxation::CayleyTransport { terms: 2 },
            ),
        ] {
            let mut times = vec![0.0; runs];
            let mut last = None;
            for slot in &mut times {
                let start = Instant::now();
                let run = integrate_rodas5p_lagged_relaxed_observed(
                    &case.problem,
                    case.span,
                    &case.y0,
                    &adaptive,
                    &output,
                    Rodas5pLaggedOptions::default(),
                    relaxation,
                )
                .expect("lagged run");
                *slot = start.elapsed().as_secs_f64() * 1e3;
                last = Some(run);
            }
            let run = last.expect("at least one run");
            let (abs, tol) = endpoint_errors(
                run.fast.observed.y.last().expect("end point"),
                &reference_end,
                &adaptive,
            );
            let c = &run.fast.observed.counters;
            let w = &run.work;
            println!(
                "{}",
                json!({
                    "case": case.id, "n": n, "rtol": rtol, "reference_rtol": reference_rtol,
                    "arm": arm, "driver": run.fast.driver, "success": run.fast.observed.success,
                    "accepted": run.fast.accepted_steps, "rejected": run.fast.rejected_steps,
                    "attempts": run.fast.attempts, "jacobian_builds": c.jacobian_builds,
                    "factorizations": c.direct_factorizations,
                    "solve_calls": c.direct_solve_calls, "rhs_calls": c.rhs_calls,
                    "richardson_iterations": w.richardson_iterations,
                    "operator_applications": w.operator_applications,
                    "refresh_initial": w.initial_refreshes,
                    "refresh_contraction": w.contraction_refreshes,
                    "refresh_budget": w.budget_refreshes,
                    "error_max_abs": abs, "error_tol_units": tol,
                    "wall_ms_median": median(&mut times), "wall_runs": runs,
                })
            );
        }
    }
}
