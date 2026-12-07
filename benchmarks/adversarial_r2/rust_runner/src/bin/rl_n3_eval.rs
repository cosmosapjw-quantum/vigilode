use adv_r2_runner::builders::build_vigilode_sparse;
use adv_r2_runner::models::{FixtureFile, PhysModel};
use rodas5p_integrators::stage_clients::assembly::SparsityPattern as ClientPattern;
use rodas5p_integrators::stage_clients::{SparseLuPath, SparseLuStageClient};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hint::black_box;
use std::time::Instant;
use vigilode::sparse_bdf_reuse::{
    PreparedSparseBdf, SparseBdfConfig, SparseBdfPattern, solve_sparse_bdf_reuse,
};
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p};

fn rel_l2(y: &[f64], yref: &[f64]) -> f64 {
    assert_eq!(y.len(), yref.len());
    let mut diff_sq = 0.0_f64;
    let mut ref_sq = 0.0_f64;
    for (&a, &b) in y.iter().zip(yref.iter()) {
        let d = a - b;
        diff_sq += d * d;
        ref_sq += b * b;
    }
    diff_sq.sqrt() / ref_sq.sqrt().max(1.0)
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

#[derive(Clone, Debug)]
struct FrozenArmRow {
    arm: String,
    reuse_s: Option<f64>,
    warm_s: Option<f64>,
    factorizations: Option<u64>,
    rel_l2_err: Option<f64>,
}

fn load_frozen_c4_c6_baselines(
    raw_runs_path: &str,
    refs_val: &Value,
) -> HashMap<(String, String), Vec<FrozenArmRow>> {
    let mut out: HashMap<(String, String), Vec<FrozenArmRow>> = HashMap::new();
    let Ok(text) = std::fs::read_to_string(raw_runs_path) else {
        return out;
    };
    let targets = [
        "C4_brusselator_2d_sparse_n512",
        "C5_brusselator_2d_sparse_n2048",
        "C6_brusselator_2d_sparse_n4096",
    ];
    for line in text.lines() {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(cid) = row.get("case_id").and_then(Value::as_str) else {
            continue;
        };
        if !targets.contains(&cid) {
            continue;
        }
        let Some(arm) = row.get("arm").and_then(Value::as_str) else {
            continue;
        };
        let Some(rtol) = row.get("rtol").and_then(Value::as_f64) else {
            continue;
        };
        let rtol_key = format!("{rtol:.0e}");
        let reuse_s = row
            .get("workspace_reuse_solve_seconds")
            .and_then(Value::as_f64);
        let warm_s = row.get("warm_single_solve_seconds").and_then(Value::as_f64);
        let fac = row
            .get("work")
            .and_then(|w| w.get("factorizations"))
            .and_then(Value::as_u64);
        let err = row
            .get("states")
            .and_then(Value::as_array)
            .and_then(|arr| arr.last())
            .and_then(|st| serde_json::from_value::<Vec<f64>>(st.clone()).ok())
            .and_then(|y_end| {
                let ref_case = refs_val
                    .get("cases")
                    .and_then(|c| c.get(cid))
                    .or_else(|| refs_val.get(cid))?;
                let ref_states: Vec<Vec<f64>> =
                    serde_json::from_value(ref_case.get("states")?.clone()).ok()?;
                let y_ref = ref_states.last()?;
                if y_end.len() == y_ref.len() {
                    Some(rel_l2(&y_end, y_ref))
                } else {
                    None
                }
            });
        out.entry((cid.to_string(), rtol_key))
            .or_default()
            .push(FrozenArmRow {
                arm: arm.to_string(),
                reuse_s,
                warm_s,
                factorizations: fac,
                rel_l2_err: err,
            });
    }
    out
}

fn verify_orders() -> (f64, f64, Vec<f64>, Vec<f64>) {
    // 1. Stiff Prothero-Robinson (lambda = -1e4)
    let pr = Problem::new(1, |t, y, dy| -> Result<(), CallbackError> {
        dy[0] = -1.0e4 * (y[0] - t.sin()) + t.cos();
        Ok(())
    })
    .jacobian(Jacobian::jvp(
        |_t, _y, v, jv| -> Result<(), CallbackError> {
            jv[0] = -1.0e4 * v[0];
            Ok(())
        },
    ));
    let pr_pat = SparseBdfPattern::from_rows(1, &[vec![0]]).unwrap();
    let mut pr_errs = Vec::new();
    for &h in &[0.05_f64, 0.025, 0.0125] {
        let cfg = SparseBdfConfig {
            fixed_step: Some(h),
            max_order: 4,
            ..Default::default()
        };
        let opts = Options {
            rtol: 1.0e-10,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 20_000,
            ..Default::default()
        };
        let sol = solve_sparse_bdf_reuse(&pr, &pr_pat, (0.0, 1.0), &[0.0], &opts, &cfg).unwrap();
        assert!(sol.success);
        pr_errs.push((sol.final_state[0] - 1.0_f64.sin()).abs());
    }
    let pr_order = (pr_errs[1] / pr_errs[2]).log2();

    // 2. Lagged-Jacobian nonlinear stiff 2D ODE (Jacobian frozen across 10 steps)
    let nl = Problem::new(2, |t, y, dy| -> Result<(), CallbackError> {
        let e0 = y[0] - t.cos();
        let e1 = y[1] - t.sin();
        dy[0] = -200.0 * e0 - t.sin() + 0.5 * e1 * e1;
        dy[1] = -50.0 * e1 + t.cos() - 0.25 * e0 * e0;
        Ok(())
    })
    .jacobian(Jacobian::jvp(|t, y, v, jv| -> Result<(), CallbackError> {
        let e0 = y[0] - t.cos();
        let e1 = y[1] - t.sin();
        jv[0] = -200.0 * v[0] + e1 * v[1];
        jv[1] = -0.5 * e0 * v[0] - 50.0 * v[1];
        Ok(())
    }));
    let nl_pat = SparseBdfPattern::from_rows(2, &[vec![0, 1], vec![0, 1]]).unwrap();
    let mut lag_errs = Vec::new();
    for &h in &[0.05_f64, 0.025, 0.0125] {
        let cfg = SparseBdfConfig {
            fixed_step: Some(h),
            max_order: 4,
            max_steps_per_jacobian: 10,
            ..Default::default()
        };
        let opts = Options {
            rtol: 1.0e-10,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 20_000,
            ..Default::default()
        };
        let sol =
            solve_sparse_bdf_reuse(&nl, &nl_pat, (0.0, 1.0), &[1.0, 0.0], &opts, &cfg).unwrap();
        assert!(sol.success);
        let e = (sol.final_state[0] - 1.0_f64.cos())
            .abs()
            .max((sol.final_state[1] - 1.0_f64.sin()).abs());
        lag_errs.push(e);
    }
    let lag_order = (lag_errs[1] / lag_errs[2]).log2();
    (pr_order, lag_order, pr_errs, lag_errs)
}

fn main() {
    let loadavg = std::fs::read_to_string("/proc/loadavg")
        .unwrap_or_default()
        .trim()
        .to_string();

    let (pr_order, lag_order, pr_errs, lag_errs) = verify_orders();

    let spec_path =
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json";
    let ref_path =
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/references/REFERENCES.json";
    let raw_runs_path =
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/raw_runs/RAW_RUNS.jsonl";

    let fixtures: FixtureFile =
        serde_json::from_str(&std::fs::read_to_string(spec_path).unwrap()).unwrap();
    let refs_val: Value =
        serde_json::from_str(&std::fs::read_to_string(ref_path).unwrap()).unwrap();
    let frozen = load_frozen_c4_c6_baselines(raw_runs_path, &refs_val);

    let cases = [
        ("C4_brusselator_2d_sparse_n512", 2_usize),
        ("C5_brusselator_2d_sparse_n2048", 1_usize),
        ("C6_brusselator_2d_sparse_n4096", 1_usize),
    ];
    let rtols = [1.0e-6_f64, 1.0e-8_f64];

    let mut cell_rows = Vec::new();
    let mut any_kill_fac = false;
    let mut cells_within_125_frozen_best = 0_usize;

    for &(cid, reps) in &cases {
        let spec = fixtures
            .cases
            .iter()
            .find(|c| c.id == cid)
            .unwrap_or_else(|| panic!("missing spec {cid}"));
        let ref_case = refs_val
            .get("cases")
            .and_then(|c| c.get(cid))
            .or_else(|| refs_val.get(cid))
            .unwrap_or_else(|| panic!("missing ref {cid}"));
        let ref_states: Vec<Vec<f64>> = serde_json::from_value(ref_case["states"].clone()).unwrap();
        let y_ref = ref_states.last().expect("ref final state");

        let model = PhysModel::from_spec(spec);
        let rows = model.sparsity_rows();
        let bdf_pat = SparseBdfPattern::from_rows(model.n, &rows).unwrap();
        let client_pat = ClientPattern::from_rows(model.n, &rows).unwrap();

        let b_seq: Vec<f64> = spec
            .params
            .get("b_reuse_seq")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_else(|| vec![2.8, 2.9, 3.0, 3.1, 3.2]);
        let b_nom = spec.params.get("b").and_then(Value::as_f64).unwrap_or(3.0);
        let nom_idx = b_seq
            .iter()
            .position(|&b| (b - b_nom).abs() <= 1.0e-12)
            .unwrap_or(b_seq.len() / 2);

        let problems: Vec<Problem> = b_seq
            .iter()
            .map(|&b| build_vigilode_sparse(&model.with_b(b)).unwrap().0)
            .collect();

        for &rtol in &rtols {
            let atol = spec.atol_for(rtol);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: false,
                ..Default::default()
            };
            let span = (spec.t0, spec.t1);

            // 1. Variable-order sparse BDF reuse sweep
            let mut bdf_ws = PreparedSparseBdf::new(&bdf_pat, SparseBdfConfig::default()).unwrap();
            let _ = bdf_ws.solve(&problems[0], span, &spec.y0, &opts).unwrap();
            let (bdf_sweep_s, bdf_nom) = min_time_two_passes(reps, || {
                let mut nom_sol = None;
                for (idx, p) in problems.iter().enumerate() {
                    let s = bdf_ws.solve(p, span, &spec.y0, &opts).unwrap();
                    assert!(
                        s.success,
                        "sparse BDF failed on {cid} b={}: {}",
                        b_seq[idx], s.message
                    );
                    if idx == nom_idx {
                        nom_sol = Some(s);
                    }
                }
                nom_sol.unwrap()
            });
            let bdf_per_solve_s = bdf_sweep_s / (b_seq.len() as f64);
            let bdf_err = rel_l2(&bdf_nom.final_state, y_ref);

            // 2. Same-process RODAS5P prepared sparse reuse sweep
            let mut rod_client =
                SparseLuStageClient::with_path(&client_pat, SparseLuPath::default()).unwrap();
            let (_, c_init) =
                Rodas5p::solve_prepared_sparse(&problems[0], span, &spec.y0, &opts, rod_client)
                    .unwrap();
            rod_client = c_init;
            let mut rod_client_opt = Some(rod_client);
            let (rod_sweep_s, (rod_err, rod_fac, rod_steps, rod_rhs)) =
                min_time_two_passes(reps, || {
                    let mut c = rod_client_opt.take().unwrap();
                    let mut nom_info = (f64::NAN, 0_u64, 0_usize, 0_u64);
                    for (idx, p) in problems.iter().enumerate() {
                        let (s, c_next) =
                            Rodas5p::solve_prepared_sparse(p, span, &spec.y0, &opts, c).unwrap();
                        assert!(s.is_success(), "RODAS5P failed on {cid}");
                        if idx == nom_idx {
                            let yf = s.final_state().unwrap();
                            nom_info = (
                                rel_l2(yf, y_ref),
                                s.stats.counters.direct_factorizations,
                                s.stats.accepted_steps,
                                s.stats.counters.rhs_evaluations,
                            );
                        }
                        c = c_next;
                    }
                    rod_client_opt = Some(c);
                    nom_info
                });
            let rod_per_solve_s = rod_sweep_s / (b_seq.len() as f64);

            // Extract frozen baselines for this cell
            let rtol_key = format!("{rtol:.0e}");
            let rows_frozen = frozen
                .get(&(cid.to_string(), rtol_key.clone()))
                .cloned()
                .unwrap_or_default();
            let fbdf_row = rows_frozen
                .iter()
                .find(|r| r.arm == "julia_fbdf_klu_reuse")
                .or_else(|| rows_frozen.iter().find(|r| r.arm == "julia_fbdf_klu"));
            let fbdf_fac = fbdf_row.and_then(|r| r.factorizations);
            let fbdf_time_s = fbdf_row.and_then(|r| r.reuse_s.or(r.warm_s));
            let best_ext = rows_frozen
                .iter()
                .filter(|r| !r.arm.starts_with("vigilode_"))
                .filter_map(|r| r.reuse_s.or(r.warm_s).map(|t| (t, r)))
                .min_by(|a, b| a.0.total_cmp(&b.0));

            let fac_ratio_vs_fbdf =
                fbdf_fac.map(|f| bdf_nom.stats.factorizations as f64 / f as f64);
            let kill_fac_triggered = fbdf_fac
                .map(|f| bdf_nom.stats.factorizations > 2 * f)
                .unwrap_or(false);
            if kill_fac_triggered {
                any_kill_fac = true;
            }
            let wall_ratio_vs_frozen_best = best_ext.map(|(t, _)| bdf_per_solve_s / t);
            let err_ratio_vs_frozen_best = best_ext
                .and_then(|(_, r)| r.rel_l2_err)
                .map(|e| bdf_err / e.max(1.0e-16));
            if wall_ratio_vs_frozen_best.is_some_and(|r| r <= 1.25) {
                cells_within_125_frozen_best += 1;
            }

            cell_rows.push(json!({
                "case_id": cid,
                "n": model.n,
                "rtol": rtol,
                "atol": atol,
                "b_reuse_seq": b_seq,
                "sparse_bdf_reuse": {
                    "per_solve_seconds": bdf_per_solve_s,
                    "per_solve_ms": bdf_per_solve_s * 1.0e3,
                    "nominal_rel_l2_err": bdf_err,
                    "stats": bdf_nom.stats,
                },
                "same_process_rodas5p_prepared_sparse": {
                    "per_solve_seconds": rod_per_solve_s,
                    "per_solve_ms": rod_per_solve_s * 1.0e3,
                    "nominal_rel_l2_err": rod_err,
                    "factorizations": rod_fac,
                    "accepted_steps": rod_steps,
                    "rhs_evaluations": rod_rhs,
                },
                "same_process_speedup_bdf_over_rodas5p": rod_per_solve_s / bdf_per_solve_s,
                "same_process_fac_reduction_rodas5p_over_bdf": rod_fac as f64 / bdf_nom.stats.factorizations.max(1) as f64,
                "frozen_julia_fbdf_klu_reuse": {
                    "factorizations": fbdf_fac,
                    "per_solve_ms": fbdf_time_s.map(|t| t * 1.0e3),
                    "bdf_fac_ratio_vs_fbdf": fac_ratio_vs_fbdf,
                    "kill_gt_2x_fbdf_triggered": kill_fac_triggered,
                },
                "frozen_best_external": best_ext.map(|(t, r)| json!({
                    "arm": r.arm,
                    "per_solve_ms": t * 1.0e3,
                    "rel_l2_err": r.rel_l2_err,
                    "bdf_wall_ratio_vs_frozen_best": wall_ratio_vs_frozen_best,
                    "bdf_err_ratio_vs_frozen_best": err_ratio_vs_frozen_best,
                })),
            }));
        }
    }

    let kill_order_triggered = lag_order < 3.0;
    let verdict = if kill_order_triggered || any_kill_fac {
        "KILLED_NEGATIVE"
    } else {
        "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD"
    };

    let payload = json!({
        "schema": "vigilode.referee-exec-20261207.rl-n3-eval.v1",
        "node": "RL-N3",
        "order_index": 16,
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "host_loadavg": loadavg,
        "order_verification": {
            "prothero_robinson_lambda_neg1e4_order": pr_order,
            "prothero_robinson_errors": pr_errs,
            "lagged_jacobian_10step_order": lag_order,
            "lagged_jacobian_errors": lag_errs,
            "kill_lagged_order_lt_3_triggered": kill_order_triggered
        },
        "c4_c6_reuse_cells": cell_rows,
        "summary": {
            "total_cells": 6,
            "any_kill_gt_2x_fbdf_fac_triggered": any_kill_fac,
            "cells_within_125x_frozen_best_wall_diagnostic": cells_within_125_frozen_best,
            "threshold_class_note": "4-of-6 cells and 2x FBDF factorizations are UNGROUNDED (Q9); timing is diagnostic_only across hosts/loads."
        },
        "verdict": verdict
    });
    println!("{}", serde_json::to_string_pretty(&payload).unwrap());
}
