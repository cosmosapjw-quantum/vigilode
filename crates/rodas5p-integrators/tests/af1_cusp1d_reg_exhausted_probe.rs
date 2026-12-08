//! Companion probe for VIGILODE-REFEREE-EXEC-FIX-20261208 (AF-1):
//!
//! `MethodRegistry::solve` returns `vigilode::Solution`, whose `DriverWork::MatrixFree`
//! does not expose `stage_solve_policy_statistics().budget_exhausted_solves`.
//! This test runs `Rodas5pMfFastWorkspace` under `FastKernelScope::enter()` with the exact
//! driver configuration of `RL_N2_REG` (`crates/vigilode/src/mf_coupled.rs:178-198`:
//! `MfCoupledOptions::default()` => `linear.rtol = 1e-10`, `ColumnTested`, `ls_workspace = true`,
//! `FastKernelScope`), verifies exact counter parity with `RL_N2_REG` on `cusp1d(400)`, and
//! records the true underlying `budget_exhausted_solves` against L-0335 (`<= 11`).

use std::f64::consts::PI;
use std::sync::Arc;

use rodas5p_core::CoreError;
use rodas5p_integrators::{
    AdaptiveStepConfig, GcrodrRecyclePolicy, KrylovWorkspaceOptions, MfStageSolvePolicy,
    OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions,
};
use rodas5p_krylov::FastKernelScope;

#[test]
fn af1_cusp1d_rl_n2_reg_budget_exhausted_probe() {
    const CELLS: usize = 400;
    const INV_EPS: f64 = 1.0e4;
    let n = 3 * CELLS;
    let dc = (CELLS * CELLS) as f64 / 144.0;
    let laplace = move |w: &[f64], i: usize, s: usize| {
        let left = if i == 0 { CELLS - 1 } else { i - 1 };
        let right = if i + 1 == CELLS { 0 } else { i + 1 };
        dc * (w[3 * left + s] - 2.0 * w[3 * i + s] + w[3 * right + s])
    };
    let rhs = Arc::new(move |_t: f64, w: &[f64], out: &mut [f64]| {
        for i in 0..CELLS {
            let (y, a, b) = (w[3 * i], w[3 * i + 1], w[3 * i + 2]);
            let u = (y - 0.7) * (y - 1.3);
            let v = u / (u + 0.1);
            out[3 * i] = -(y * y * y + a * y + b) * INV_EPS + laplace(w, i, 0);
            out[3 * i + 1] = b + 0.07 * v + laplace(w, i, 1);
            out[3 * i + 2] = (1.0 - a * a) * b - a - 0.4 * y + 0.035 * v + laplace(w, i, 2);
        }
        if out.iter().any(|v| !v.is_finite()) {
            return Err(CoreError::NonFinite("non-finite cusp1d rhs".into()));
        }
        Ok(())
    });
    let jvp = Arc::new(move |_t: f64, w: &[f64], d: &[f64], out: &mut [f64]| {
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
        if out.iter().any(|v| !v.is_finite()) {
            return Err(CoreError::NonFinite("non-finite cusp1d jvp".into()));
        }
        Ok(())
    });
    let y0: Vec<f64> = (0..CELLS)
        .flat_map(|i| {
            let angle = 2.0 * PI * (i as f64 + 1.0) / (CELLS as f64);
            [0.0, -2.0 * angle.cos(), 2.0 * angle.sin()]
        })
        .collect();

    let ode = OdeProblem::new(
        "cusp1d-400".to_string(),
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
    .expect("cusp1d problem");

    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-6,
        initial_step: 1.0e-3,
        max_attempts: 1_000_000,
        ..AdaptiveStepConfig::default()
    };
    let out = OutputSchedule::new(vec![0.0, 0.7]).expect("schedule");
    let mut linear = RoutingOptions::default().matrix_free;
    linear.rtol = 1.0e-10; // MfCoupledOptions::default().inner_rtol(1e-6)

    let mut w = Rodas5pMfFastWorkspace::new(&ode, &linear).expect("workspace");
    w.set_gmres_into(true);
    w.set_gcrodr_policy(GcrodrRecyclePolicy::Legacy);
    w.set_ls_workspace(true);
    w.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())
        .expect("ls_workspace");
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
        .expect("column_tested");

    let res = {
        let _fast = FastKernelScope::enter();
        w.integrate_observed(&ode, (0.0, 0.7), &y0, &adaptive, &out)
            .expect("cusp1d integrate")
    };
    let stats = w.stage_solve_policy_statistics();
    let c = &res.observed.counters;
    assert!(res.observed.success);
    assert!(
        res.observed
            .y
            .last()
            .is_some_and(|s| s.iter().all(|v| v.is_finite()))
    );
    assert_eq!(res.accepted_steps, 547);
    assert_eq!(res.rejected_steps, 306);
    assert_eq!(c.jvp_vectors, 161_454);
    assert_eq!(c.linear_iterations, 146_654);
    assert!(
        stats.budget_exhausted_solves <= 11,
        "L-0335 budget rule exceeded: {}",
        stats.budget_exhausted_solves
    );

    if let Ok(path) = std::env::var("AF1_PROBE_OUT") {
        let json = format!(
            concat!(
                "{{\n",
                "  \"schema\": \"vigilode.referee-exec-fix-20261208.af1-cusp1d-probe.v1\",\n",
                "  \"problem\": \"cusp1d-400\",\n",
                "  \"accepted_steps\": {},\n",
                "  \"rejected_steps\": {},\n",
                "  \"attempts\": {},\n",
                "  \"jvp_evaluations\": {},\n",
                "  \"linear_iterations\": {},\n",
                "  \"linear_solves\": {},\n",
                "  \"rhs_calls\": {},\n",
                "  \"budget_exhausted_solves\": {},\n",
                "  \"l0335_threshold\": 11,\n",
                "  \"l0335_pass\": {},\n",
                "  \"note\": \"Matches RL_N2_REG (MethodRegistry MatrixFreeRegistered / MfCoupledOptions::default) counters bit-for-bit; vigilode::Solution does not expose stage_solve_policy_statistics so rl_n16_stage_eval_r2 records budget_exhausted=0 as placeholder while this probe captures the true driver statistic.\"\n",
                "}}\n"
            ),
            res.accepted_steps,
            res.rejected_steps,
            res.attempts,
            c.jvp_vectors,
            c.linear_iterations,
            c.linear_solves,
            c.rhs_calls,
            stats.budget_exhausted_solves,
            stats.budget_exhausted_solves <= 11,
        );
        std::fs::write(path, json).expect("write probe json");
    }
}
