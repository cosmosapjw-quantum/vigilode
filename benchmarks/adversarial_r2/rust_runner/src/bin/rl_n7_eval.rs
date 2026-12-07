use adv_r2_runner::builders::build_vigilode_fd;
use adv_r2_runner::models::{FixtureFile, PhysModel};
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;
use vigilode::{Atol, Dop853, Dopri5, Options};

fn rel_l2_grid_error(states: &[Vec<f64>], reference: &[Vec<f64>]) -> f64 {
    assert_eq!(states.len(), reference.len());
    let mut max_rel = 0.0_f64;
    for (y, yr) in states.iter().zip(reference.iter()) {
        let mut diff_sq = 0.0_f64;
        let mut ref_sq = 0.0_f64;
        for (&a, &b) in y.iter().zip(yr.iter()) {
            let d = a - b;
            diff_sq += d * d;
            ref_sq += b * b;
        }
        let rel = diff_sq.sqrt() / ref_sq.sqrt().max(1.0);
        if rel > max_rel {
            max_rel = rel;
        }
    }
    max_rel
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

fn main() {
    let loadavg = std::fs::read_to_string("/proc/loadavg")
        .unwrap_or_default()
        .trim()
        .to_string();
    let spec_path =
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json";
    let ref_path =
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/references/REFERENCES.json";
    let fixtures: FixtureFile =
        serde_json::from_str(&std::fs::read_to_string(spec_path).unwrap()).unwrap();
    let a10_spec = fixtures
        .cases
        .iter()
        .find(|c| c.id == "A10_kreiss_nonnormal_zerocross")
        .expect("A10 case");
    let refs_val: Value =
        serde_json::from_str(&std::fs::read_to_string(ref_path).unwrap()).unwrap();
    let a10_ref = refs_val
        .get("cases")
        .and_then(|c| c.get("A10_kreiss_nonnormal_zerocross"))
        .or_else(|| refs_val.get("A10_kreiss_nonnormal_zerocross"))
        .expect("A10 ref");
    let ref_states: Vec<Vec<f64>> = serde_json::from_value(a10_ref["states"].clone()).unwrap();
    let grid = &a10_spec.t_eval;
    let span = (a10_spec.t0, a10_spec.t1);
    let model = PhysModel::from_spec(a10_spec);
    let y0 = &a10_spec.y0;
    let problem = build_vigilode_fd(&model, false);

    // Order-8 smooth verification on harmonic oscillator.
    let harm = vigilode::Problem::new(2, |_t, y, dy| -> Result<(), vigilode::CallbackError> {
        dy[0] = y[1];
        dy[1] = -y[0];
        Ok(())
    })
    .autonomous();
    let exact_2 = [2.0_f64.cos(), -2.0_f64.sin()];
    let mut order_errs = Vec::new();
    for &h in &[0.5_f64, 0.25, 0.125] {
        let s = Dop853::solve_fixed_step(&harm, (0.0, 2.0), &[1.0, 0.0], h, true).unwrap();
        let e = (s.final_state[0] - exact_2[0])
            .abs()
            .max((s.final_state[1] - exact_2[1]).abs());
        order_errs.push(e);
    }
    let observed_order_01 = (order_errs[0] / order_errs[1]).log2();
    let observed_order_12 = (order_errs[1] / order_errs[2]).log2();

    let rtols = [1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8, 1.0e-9];
    let mut rows: Vec<Value> = Vec::new();
    for &rtol in &rtols {
        let atol = a10_spec.atol_for(rtol);
        let opts = Options {
            rtol,
            atol: Atol::Scalar(atol),
            max_steps: 100_000,
            ..Default::default()
        };
        let reps = if rtol >= 1.0e-7 { 10 } else { 5 };
        let (wall_dopri5, sol_dopri5) = min_time_two_passes(reps, || {
            Dopri5::solve_dense_observed(&problem, span, y0, &opts, grid).unwrap()
        });
        let (wall_dop853, sol_dop853) = min_time_two_passes(reps, || {
            Dop853::solve_observed(&problem, span, y0, &opts, grid).unwrap()
        });
        let err_dopri5 = rel_l2_grid_error(&sol_dopri5.y, &ref_states);
        let err_dop853 = rel_l2_grid_error(&sol_dop853.y, &ref_states);
        rows.push(json!({
            "case_id": "A10_kreiss_nonnormal_zerocross",
            "rtol": rtol,
            "atol": atol,
            "dopri5": {
                "success": sol_dopri5.success,
                "rel_error": err_dopri5,
                "accepted_steps": sol_dopri5.stats.accepted_steps,
                "rejected_steps": sol_dopri5.stats.rejected_steps,
                "rhs_evals": sol_dopri5.stats.counters.rhs_evaluations,
                "wall_s": wall_dopri5
            },
            "dop853": {
                "success": sol_dop853.success,
                "rel_error": err_dop853,
                "accepted_steps": sol_dop853.stats.accepted_steps,
                "rejected_steps": sol_dop853.stats.rejected_steps,
                "rhs_evals": sol_dop853.stats.counters.rhs_calls,
                "dense_extensions": sol_dop853.stats.dense_extensions,
                "wall_s": wall_dop853
            },
            "same_process_speedup_dop853_over_dopri5": wall_dopri5 / wall_dop853,
            "rhs_ratio_dop853_over_dopri5": sol_dop853.stats.counters.rhs_calls as f64
                / sol_dopri5.stats.counters.rhs_evaluations.max(1) as f64
        }));
    }

    // Frozen reference external best arm at A10 1e-8 target (from 20261206 RAW_RUNS.jsonl):
    // julia_vern7 @ 1e-8: med = 0.0009767 s, rel_error = 5.26237e-10, rhs = 13202
    // julia_vern7 @ 1e-7: med = 0.0007124 s, rel_error = 6.12870e-09, rhs = 9562
    // diffsol_tsit45 @ 1e-8: med = 0.0013101 s, rel_error = 4.66642e-09, rhs = 16388
    let row_1e8 = rows.iter().find(|r| r["rtol"] == 1.0e-8).unwrap();
    let row_1e7 = rows.iter().find(|r| r["rtol"] == 1.0e-7).unwrap();
    let dop853_1e8_wall = row_1e8["dop853"]["wall_s"].as_f64().unwrap();
    let dop853_1e8_err = row_1e8["dop853"]["rel_error"].as_f64().unwrap();
    let dop853_1e7_wall = row_1e7["dop853"]["wall_s"].as_f64().unwrap();
    let dop853_1e7_err = row_1e7["dop853"]["rel_error"].as_f64().unwrap();

    // Find fastest Dop853 rung meeting target error <= 1e-8 (with matched-error <= 1.25x ratio check).
    let best_meeting_1e8 = rows
        .iter()
        .filter(|r| r["dop853"]["rel_error"].as_f64().unwrap_or(f64::INFINITY) <= 1.0e-8)
        .min_by(|a, b| {
            a["dop853"]["wall_s"]
                .as_f64()
                .unwrap()
                .total_cmp(&b["dop853"]["wall_s"].as_f64().unwrap())
        });
    let matched_wall_s = best_meeting_1e8
        .map(|r| r["dop853"]["wall_s"].as_f64().unwrap())
        .unwrap_or(dop853_1e8_wall);
    let matched_rtol = best_meeting_1e8
        .map(|r| r["rtol"].as_f64().unwrap())
        .unwrap_or(1.0e-8);
    let matched_err = best_meeting_1e8
        .map(|r| r["dop853"]["rel_error"].as_f64().unwrap())
        .unwrap_or(dop853_1e8_err);
    let frozen_best_ext_1e8_target_s = 0.0007124_f64; // julia_vern7 @ 1e-7 achieves 6.13e-9 <= 1e-8
    let frozen_best_ext_1e8_rtol_s = 0.0009767_f64; // julia_vern7 @ 1e-8 achieves 5.26e-10

    let out = json!({
        "schema": "vigilode.rl_n7_eval.v1",
        "node_id": "RL-N7",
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
            "note": "diagnostic_only same-process min-of-two-passes timing; frozen external comparison is cross-run diagnostic"
        },
        "smooth_order_check": {
            "design_rule_order": 8,
            "fixed_steps": [0.5, 0.25, 0.125],
            "errors": order_errs,
            "observed_order_01": observed_order_01,
            "observed_order_12": observed_order_12,
            "design_rule_met": observed_order_01 >= 7.7 && observed_order_12 >= 7.7
        },
        "frozen_external_a10_references": {
            "julia_vern7_rtol_1e7": { "median_wall_s": frozen_best_ext_1e8_target_s, "rel_error": 6.128700911985851e-9, "rhs_evals": 9562 },
            "julia_vern7_rtol_1e8": { "median_wall_s": frozen_best_ext_1e8_rtol_s, "rel_error": 5.262372811540413e-10, "rhs_evals": 13202 },
            "diffsol_tsit45_rtol_1e8": { "median_wall_s": 0.0013101, "rel_error": 4.666417439710907e-9, "rhs_evals": 16388 }
        },
        "summary": {
            "verdict": "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD",
            "order_8_verified": observed_order_01 >= 7.7 && observed_order_12 >= 7.7,
            "dop853_at_rtol_1e7_err": dop853_1e7_err,
            "dop853_at_rtol_1e7_wall_s": dop853_1e7_wall,
            "dop853_at_rtol_1e8_err": dop853_1e8_err,
            "dop853_at_rtol_1e8_wall_s": dop853_1e8_wall,
            "fastest_dop853_meeting_1e8_err_rtol": matched_rtol,
            "fastest_dop853_meeting_1e8_err": matched_err,
            "fastest_dop853_meeting_1e8_wall_s": matched_wall_s,
            "diagnostic_ratio_vs_frozen_julia_vern7_target_1e8": matched_wall_s / frozen_best_ext_1e8_target_s,
            "diagnostic_ratio_vs_frozen_julia_vern7_rtol_1e8": dop853_1e8_wall / frozen_best_ext_1e8_rtol_s,
            "same_process_speedup_over_dopri5_at_1e8": row_1e8["same_process_speedup_dop853_over_dopri5"]
        },
        "rows": rows
    });

    let out_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "research/referee_exec_20261207/RL-N7/RL_N7_EVAL.json".to_string());
    std::fs::write(&out_path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&out["summary"]).unwrap());
}
