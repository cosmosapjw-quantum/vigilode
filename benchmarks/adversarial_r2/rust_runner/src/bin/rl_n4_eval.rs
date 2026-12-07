//! RL-N4 evaluation of opt-in residual-derived projection start (`W u = b - r`,
//! zero added operator applications) on `KrylovStageClient` across all 32 VR1-B cells
//! and `cusp1d(400)`.

use std::f64::consts::PI;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use rodas5p_core::WorkCounters;
use rodas5p_integrators::stage_clients::krylov::{
    KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, ResidualProjectionConfig,
    StageStoppingRule,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace,
    RoutingOptions, integrate_rodas5p_fast_client_observed_with_atol,
};
use serde_json::{Value, json};
use vigilode::spatial::mol::{
    AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid,
    SphereLaplacian,
};
use vigilode::work_model::{RhsCost, integer_work_v2_from_counters};

type RhsFn = Arc<dyn Fn(&[f64], &mut [f64]) -> Result<(), String> + Send + Sync>;
type JvpFn = Arc<dyn Fn(&[f64], &[f64], &mut [f64]) -> Result<(), String> + Send + Sync>;

const TOLERANCES: [f64; 4] = [1.0e-3, 1.0e-5, 1.0e-7, 1.0e-9];

fn work_ir(c: &WorkCounters, n: usize) -> u128 {
    integer_work_v2_from_counters(c, n, RhsCost::Moderate).unwrap_or(0)
}

fn floats(c: &Value, key: &str) -> Vec<f64> {
    c[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

fn ints(c: &Value, key: &str) -> Vec<usize> {
    c[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}

fn mol_operator(c: &Value) -> Arc<dyn MolOperator> {
    let id = c["id"].as_str().unwrap();
    let cells = ints(c, "cells");
    let diffusion = floats(c, "D");
    if id == "sphere" {
        let grid = SphereGrid::new(cells[0], cells[1], c["radius"].as_f64().unwrap()).unwrap();
        return Arc::new(SphereLaplacian::new(grid, diffusion[0]).unwrap());
    }
    let lengths = floats(c, "lengths");
    let boundaries: Vec<Boundary> = c["bc"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| match x.as_str().unwrap() {
            "P" => Boundary::Periodic,
            "N" => Boundary::NeumannZero,
            "D" => Boundary::DirichletZero,
            other => panic!("unknown bc {other}"),
        })
        .collect();
    let grid = CartesianGrid::new(&cells, &lengths, &boundaries).unwrap();
    if id == "allen" {
        Arc::new(AllenCahn::new(grid, diffusion[0]).unwrap())
    } else {
        Arc::new(CartesianLaplacian::new(grid, &diffusion).unwrap())
    }
}

fn vr1b_callbacks(c: &Value, n: usize) -> (RhsFn, JvpFn) {
    if c.get("matrix").is_none() {
        let op = mol_operator(c);
        let op2 = Arc::clone(&op);
        let rhs: RhsFn =
            Arc::new(move |y, out| op.apply_into(0.0, y, out).map_err(|e| e.to_string()));
        let jvp: JvpFn =
            Arc::new(move |y, v, out| op2.jvp_into(0.0, y, v, out).map_err(|e| e.to_string()));
        return (rhs, jvp);
    }
    match c["id"].as_str().unwrap() {
        "stiff" => {
            let rates = floats(c, "rates");
            let r2 = rates.clone();
            (
                Arc::new(move |y, out| {
                    for i in 0..n {
                        out[i] = rates[i] * y[i];
                    }
                    Ok(())
                }),
                Arc::new(move |_, v, out| {
                    for i in 0..n {
                        out[i] = r2[i] * v[i];
                    }
                    Ok(())
                }),
            )
        }
        "osc" => {
            let damp = floats(c, "damp");
            let freq = floats(c, "freq");
            let (d2, f2) = (damp.clone(), freq.clone());
            (
                Arc::new(move |y, out| {
                    for b in 0..n / 2 {
                        let i = 2 * b;
                        out[i] = -damp[b] * y[i] - freq[b] * y[i + 1];
                        out[i + 1] = freq[b] * y[i] - damp[b] * y[i + 1];
                    }
                    Ok(())
                }),
                Arc::new(move |_, v, out| {
                    for b in 0..n / 2 {
                        let i = 2 * b;
                        out[i] = -d2[b] * v[i] - f2[b] * v[i + 1];
                        out[i + 1] = f2[b] * v[i] - d2[b] * v[i + 1];
                    }
                    Ok(())
                }),
            )
        }
        "nonnormal" => {
            let decay = c["decay"].as_f64().unwrap();
            let coupling = c["coupling"].as_f64().unwrap();
            (
                Arc::new(move |y, out| {
                    for i in 0..n - 1 {
                        out[i] = -decay * y[i] + coupling * y[i + 1];
                    }
                    out[n - 1] = -decay * y[n - 1];
                    Ok(())
                }),
                Arc::new(move |_, v, out| {
                    for i in 0..n - 1 {
                        out[i] = -decay * v[i] + coupling * v[i + 1];
                    }
                    out[n - 1] = -decay * v[n - 1];
                    Ok(())
                }),
            )
        }
        other => panic!("unknown case {other}"),
    }
}

fn to_ode_problem(id: &str, n: usize, rhs: &RhsFn, jvp: &JvpFn) -> OdeProblem {
    let f = Arc::clone(rhs);
    let j = Arc::clone(jvp);
    OdeProblem::new(
        id.to_string(),
        n,
        Arc::new(move |_, y, out| f(y, out).map_err(rodas5p_core::CoreError::InvalidInput)),
        None,
        None,
        Some(Arc::new(move |_, y, v, out| {
            j(y, v, out).map_err(rodas5p_core::CoreError::InvalidInput)
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap()
}

fn vr1b_err(y: &[f64], reference: &[f64]) -> f64 {
    y.iter()
        .zip(reference)
        .map(|(a, b)| (a - b).abs() / (1.0 + b.abs()))
        .fold(0.0, f64::max)
}

fn cusp1d_400() -> (OdeProblem, Vec<f64>, (f64, f64)) {
    const CELLS: usize = 400;
    const INV_EPS: f64 = 1.0e4;
    let n = 3 * CELLS;
    let dc = (CELLS * CELLS) as f64 / 144.0;
    let laplace = move |w: &[f64], i: usize, s: usize| {
        let left = if i == 0 { CELLS - 1 } else { i - 1 };
        let right = if i + 1 == CELLS { 0 } else { i + 1 };
        dc * (w[3 * left + s] - 2.0 * w[3 * i + s] + w[3 * right + s])
    };
    let rhs: RhsFn = Arc::new(move |w, out| {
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
    let jvp: JvpFn = Arc::new(move |w, d, out| {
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
    (to_ode_problem("cusp1d_400", n, &rhs, &jvp), y0, (0.0, 0.7))
}

#[derive(Clone, Debug)]
struct Metrics {
    ok: bool,
    err: f64,
    attempts: usize,
    jvps: u64,
    cols: u64,
    exhausted: u64,
    work_ir: u128,
    proj_inserts: u64,
    proj_hits: u64,
    proj_skips: u64,
}

#[allow(clippy::too_many_arguments)]
fn run_p1(
    prob: &OdeProblem,
    span: (f64, f64),
    y0: &[f64],
    rtol: f64,
    atol: f64,
    h0: f64,
    max_attempts: usize,
    reference: Option<&[f64]>,
) -> Metrics {
    let n = prob.dimension;
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: h0,
        max_attempts,
        ..AdaptiveStepConfig::default()
    };
    let out = OutputSchedule::new(vec![span.0, span.1]).unwrap();
    let mut routing = RoutingOptions::default();
    routing.matrix_free.x0_strategy = rodas5p_core::InitialGuess::Zero;
    let mut w = Rodas5pMfFastWorkspace::new(prob, &routing.matrix_free).unwrap();
    w.set_gmres_into(true);
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
        .unwrap();
    let res = w
        .integrate_observed(prob, span, y0, &adaptive, &out)
        .unwrap();
    let c = &res.observed.counters;
    let err = if res.observed.success {
        reference.map_or(0.0, |r| vr1b_err(res.observed.y.last().unwrap(), r))
    } else {
        f64::NAN
    };
    Metrics {
        ok: res.observed.success,
        err,
        attempts: res.attempts,
        jvps: c.jvp_vectors,
        cols: c.linear_iterations,
        exhausted: w.stage_solve_policy_statistics().budget_exhausted_solves,
        work_ir: work_ir(c, n),
        proj_inserts: 0,
        proj_hits: 0,
        proj_skips: 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_client(
    prob: &OdeProblem,
    span: (f64, f64),
    y0: &[f64],
    rtol: f64,
    atol: f64,
    h0: f64,
    max_attempts: usize,
    use_proj: bool,
    reference: Option<&[f64]>,
) -> Metrics {
    let n = prob.dimension;
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: h0,
        max_attempts,
        ..AdaptiveStepConfig::default()
    };
    let atol_vec = vec![atol; n];
    let out = OutputSchedule::new(vec![span.0, span.1]).unwrap();
    let rule = StageStoppingRule::protected_production().unwrap();
    let opts = PerStageGmresOptions::baseline();
    let mut client =
        KrylovStageClient::per_stage(n, rule, opts, KrylovPreconditioner::None).unwrap();
    if use_proj {
        client = client
            .with_residual_projection(ResidualProjectionConfig::default())
            .unwrap();
    }
    let handle = client.stats_handle();
    let (res, _, boxed) = integrate_rodas5p_fast_client_observed_with_atol(
        prob,
        Box::new(client),
        span,
        y0,
        &adaptive,
        &out,
        &atol_vec,
    )
    .unwrap();
    let st = handle.snapshot();
    let c = &res.observed.counters;
    let err = if res.observed.success {
        reference.map_or(0.0, |r| vr1b_err(res.observed.y.last().unwrap(), r))
    } else {
        f64::NAN
    };
    // We recover projection stats by running one extra stats extraction? No — keep zero overhead:
    drop(boxed);
    Metrics {
        ok: res.observed.success,
        err,
        attempts: res.attempts,
        jvps: c.jvp_vectors,
        cols: c.linear_iterations,
        exhausted: st.failed_solves,
        work_ir: work_ir(c, n),
        proj_inserts: c.recycle_updates,
        proj_hits: c.recycle_same_operator_uses,
        proj_skips: c
            .recycle_projection_calls
            .saturating_sub(c.recycle_same_operator_uses),
    }
}

fn main() {
    let refs: Value = serde_json::from_str(
        &fs::read_to_string("docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json").unwrap(),
    )
    .unwrap();

    let mut cells = Vec::new();
    let mut p1_jvps_tot = 0u64;
    let mut base_jvps_tot = 0u64;
    let mut proj_jvps_tot = 0u64;
    let mut p1_cols_tot = 0u64;
    let mut base_cols_tot = 0u64;
    let mut proj_cols_tot = 0u64;
    let mut p1_ir_tot = 0u128;
    let mut base_ir_tot = 0u128;
    let mut proj_ir_tot = 0u128;
    let mut proj_all_ok = true;
    let mut proj_gt_3x_p1 = 0usize;
    let mut max_err_over_p1 = 0.0_f64;
    let mut max_att_over_p1 = 0.0_f64;
    let mut proj_inserts_tot = 0u64;
    let mut proj_hits_tot = 0u64;

    for c in refs["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let n = c["n"].as_u64().unwrap() as usize;
        let y0 = floats(c, "y0");
        let y_ref = floats(c, "reference");
        let span = (0.0, c["tf"].as_f64().unwrap());
        let (rhs, jvp) = vr1b_callbacks(c, n);
        let prob = to_ode_problem(id, n, &rhs, &jvp);

        for &rtol in &TOLERANCES {
            let atol = rtol * 1.0e-3;
            let p1 = run_p1(&prob, span, &y0, rtol, atol, 1.0e-3, 100_000, Some(&y_ref));
            let base = run_client(
                &prob,
                span,
                &y0,
                rtol,
                atol,
                1.0e-3,
                100_000,
                false,
                Some(&y_ref),
            );
            let proj = run_client(
                &prob,
                span,
                &y0,
                rtol,
                atol,
                1.0e-3,
                100_000,
                true,
                Some(&y_ref),
            );
            p1_jvps_tot += p1.jvps;
            base_jvps_tot += base.jvps;
            proj_jvps_tot += proj.jvps;
            p1_cols_tot += p1.cols;
            base_cols_tot += base.cols;
            proj_cols_tot += proj.cols;
            p1_ir_tot += p1.work_ir;
            base_ir_tot += base.work_ir;
            proj_ir_tot += proj.work_ir;
            proj_inserts_tot += proj.proj_inserts;
            proj_hits_tot += proj.proj_hits;

            let err_ratio = proj.err.max(1.0e-15) / p1.err.max(1.0e-15);
            let att_ratio = (proj.attempts as f64) / (p1.attempts.max(1) as f64);
            if !proj.ok {
                proj_all_ok = false;
            }
            if err_ratio > 3.0 {
                proj_gt_3x_p1 += 1;
            }
            max_err_over_p1 = max_err_over_p1.max(err_ratio);
            max_att_over_p1 = max_att_over_p1.max(att_ratio);

            cells.push(json!({
                "case": id,
                "rtol": rtol,
                "p1_ok": p1.ok, "p1_err": p1.err, "p1_att": p1.attempts, "p1_jvps": p1.jvps, "p1_cols": p1.cols,
                "base_ok": base.ok, "base_err": base.err, "base_att": base.attempts, "base_jvps": base.jvps, "base_cols": base.cols,
                "proj_ok": proj.ok, "proj_err": proj.err, "proj_att": proj.attempts, "proj_jvps": proj.jvps, "proj_cols": proj.cols,
                "proj_err_over_p1": err_ratio,
                "proj_att_over_p1": att_ratio,
                "proj_inserts": proj.proj_inserts,
                "proj_hits": proj.proj_hits,
                "proj_skips": proj.proj_skips
            }));
        }
    }

    // cusp1d(400) replay
    let (cusp_prob, cusp_y0, cusp_span) = cusp1d_400();
    let cusp_p1 = run_p1(
        &cusp_prob, cusp_span, &cusp_y0, 1.0e-6, 1.0e-6, 1.0e-3, 100_000, None,
    );
    let cusp_base = run_client(
        &cusp_prob, cusp_span, &cusp_y0, 1.0e-6, 1.0e-6, 1.0e-3, 100_000, false, None,
    );
    let cusp_proj = run_client(
        &cusp_prob, cusp_span, &cusp_y0, 1.0e-6, 1.0e-6, 1.0e-3, 100_000, true, None,
    );

    let jvp_gain_vs_p1 = (p1_jvps_tot as f64) / (proj_jvps_tot.max(1) as f64);
    let jvp_gain_vs_base = (base_jvps_tot as f64) / (proj_jvps_tot.max(1) as f64);
    let cols_gain_vs_p1 = (p1_cols_tot as f64) / (proj_cols_tot.max(1) as f64);
    let ir_gain_vs_p1 = (p1_ir_tot as f64) / (proj_ir_tot.max(1) as f64);

    let verdict = if !proj_all_ok || proj_gt_3x_p1 > 0 {
        "KILLED_NEGATIVE"
    } else if max_att_over_p1 > 1.2
        || cusp_proj.exhausted > cusp_p1.exhausted
        || jvp_gain_vs_p1 < 1.15
    {
        "NEGATIVE_ADMISSION_RULE_NOT_MET"
    } else {
        "PASS"
    };

    let summary = json!({
        "schema": "vigilode.referee-exec-20261207.rl-n4.eval.v1",
        "node_id": "RL-N4",
        "verdict": verdict,
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "vr1b_totals": {
            "cells": cells.len(),
            "proj_all_ok": proj_all_ok,
            "proj_cells_gt_3x_p1": proj_gt_3x_p1,
            "max_err_over_p1": max_err_over_p1,
            "max_att_over_p1": max_att_over_p1,
            "p1_jvps": p1_jvps_tot,
            "base_jvps": base_jvps_tot,
            "proj_jvps": proj_jvps_tot,
            "p1_cols": p1_cols_tot,
            "base_cols": base_cols_tot,
            "proj_cols": proj_cols_tot,
            "p1_work_ir": p1_ir_tot as u64,
            "base_work_ir": base_ir_tot as u64,
            "proj_work_ir": proj_ir_tot as u64,
            "jvp_gain_vs_p1": jvp_gain_vs_p1,
            "jvp_gain_vs_base": jvp_gain_vs_base,
            "cols_gain_vs_p1": cols_gain_vs_p1,
            "ir_gain_vs_p1": ir_gain_vs_p1,
            "proj_inserts_total": proj_inserts_tot,
            "proj_hits_total": proj_hits_tot
        },
        "cusp1d_400": {
            "p1_ok": cusp_p1.ok, "p1_jvps": cusp_p1.jvps, "p1_cols": cusp_p1.cols, "p1_exhausted": cusp_p1.exhausted,
            "base_ok": cusp_base.ok, "base_jvps": cusp_base.jvps, "base_cols": cusp_base.cols, "base_exhausted": cusp_base.exhausted,
            "proj_ok": cusp_proj.ok, "proj_jvps": cusp_proj.jvps, "proj_cols": cusp_proj.cols, "proj_exhausted": cusp_proj.exhausted
        },
        "cells": cells
    });

    let out_p = Path::new("research/referee_exec_20261207/RL-N4/RL_N4_EVAL.json");
    fs::write(
        out_p,
        serde_json::to_string_pretty(&summary).unwrap() + "\n",
    )
    .unwrap();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "verdict": verdict,
            "vr1b_totals": summary["vr1b_totals"],
            "cusp1d_400": summary["cusp1d_400"]
        }))
        .unwrap()
    );
}
