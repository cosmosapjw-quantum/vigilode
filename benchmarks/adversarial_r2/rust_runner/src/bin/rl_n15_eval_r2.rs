//! AF-3 single-arm measurement runner for RL-N15 (VIGILODE-REFEREE-EXEC-FIX-20261208).
//!
//! Leaves committed `rl_n15_eval.rs` untouched. Supports running a single arm
//! (`peer_1t`, `peer_6t`, or `rodas5p_1t`) at any `rtol` with `--warmups W --repeats R`
//! so the AF-3 quiet-host orchestrator can pin 1T (`taskset -c 2`) and 6T (`taskset -c 0-5`)
//! separately with cyclic arm rotation across 2 passes, verify bit-identical Peer 1T/6T states,
//! and construct matched-error work-precision curves over `rtol in 1e-4..1e-8`.

use std::hint::black_box;
use std::time::Instant;

use adv_r2_runner::builders::build_vigilode_jvp;
use adv_r2_runner::models::{FixtureFile, PhysModel};
use serde_json::{Value, json};
use vigilode::{
    Atol, CapabilitySet, Options, PeerMatrixFreeOptions, PeerOde, PeerSolveOptions, Rodas5p,
};

fn rel_l2(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut d2 = 0.0_f64;
    let mut b2 = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let d = x - y;
        d2 += d * d;
        b2 += y * y;
    }
    d2.sqrt() / b2.sqrt().max(1.0)
}

fn fnv1a_f64_hex(vals: &[f64]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &v in vals {
        for byte in v.to_bits().to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    let m = xs.len();
    if m == 0 {
        return f64::NAN;
    }
    if m % 2 == 1 {
        xs[m / 2]
    } else {
        0.5 * (xs[m / 2 - 1] + xs[m / 2])
    }
}

fn arg_val(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arm = arg_val(&args, "--arm").unwrap_or_else(|| "peer_6t".to_string());
    let rtol: f64 = arg_val(&args, "--rtol")
        .as_deref()
        .unwrap_or("1e-6")
        .parse()
        .expect("parse --rtol");
    let warmups: usize = arg_val(&args, "--warmups")
        .as_deref()
        .unwrap_or("2")
        .parse()
        .expect("parse --warmups");
    let repeats: usize = arg_val(&args, "--repeats")
        .as_deref()
        .unwrap_or("7")
        .parse()
        .expect("parse --repeats");
    let spec_path = arg_val(&args, "--fixtures").unwrap_or_else(|| {
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json"
            .to_string()
    });
    let ref_path = arg_val(&args, "--references").unwrap_or_else(|| {
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/references/REFERENCES.json"
            .to_string()
    });
    let out_path = arg_val(&args, "--out");

    let fixtures: FixtureFile =
        serde_json::from_str(&std::fs::read_to_string(&spec_path).unwrap()).unwrap();
    let refs_val: Value =
        serde_json::from_str(&std::fs::read_to_string(&ref_path).unwrap()).unwrap();

    let d7_spec = fixtures
        .cases
        .iter()
        .find(|c| c.id == "D7_adr_2d_mf_n4096")
        .expect("D7 spec");
    let d7_ref_case = refs_val
        .get("cases")
        .and_then(|c| c.get("D7_adr_2d_mf_n4096"))
        .or_else(|| refs_val.get("D7_adr_2d_mf_n4096"))
        .expect("D7 ref");
    let d7_ref_states: Vec<Vec<f64>> =
        serde_json::from_value(d7_ref_case["states"].clone()).unwrap();
    let y_ref = d7_ref_states.last().unwrap();

    let model = PhysModel::from_spec(d7_spec);
    let problem = build_vigilode_jvp(&model);
    let span = (d7_spec.t0, d7_spec.t1);
    let y0 = &d7_spec.y0;
    let atol = d7_spec.atol_for(rtol);

    let allowed = CapabilitySet {
        provided_jvp: true,
        ..CapabilitySet::NONE
    };
    let make_peer_opts = |threads: usize| PeerMatrixFreeOptions {
        peer: PeerSolveOptions {
            rtol,
            atol,
            h0_rule_h_max: 2.0e-2,
            h0: Some(2.0e-3),
            threads,
            max_attempts: 50_000,
        },
        gmres_restart: 40,
        gmres_max_arnoldi: 200,
        linear_budget_ratio: 1.0e-2,
        verify_true_residual: true,
    };

    let mut repeat_secs = Vec::with_capacity(repeats);
    let (final_state, work_json) = match arm.as_str() {
        "peer_1t" | "peer_6t" => {
            let threads = if arm == "peer_1t" { 1 } else { 6 };
            let opts = make_peer_opts(threads);
            let mut last = None;
            for _ in 0..warmups {
                let s = PeerOde::solve_matrix_free(&problem, span, y0, &opts, allowed).unwrap();
                assert!(s.success, "Peer MF {threads}T failed: {:?}", s.failure);
                last = Some(black_box(s));
            }
            for _ in 0..repeats {
                let t0 = Instant::now();
                let s = PeerOde::solve_matrix_free(&problem, span, y0, &opts, allowed).unwrap();
                let dt = t0.elapsed().as_secs_f64();
                assert!(s.success, "Peer MF {threads}T failed: {:?}", s.failure);
                repeat_secs.push(dt);
                last = Some(black_box(s));
            }
            let sol = last.unwrap();
            let y_end = sol.y.last().unwrap().clone();
            let w = json!({
                "accepted_steps": sol.step_work.accepted_steps,
                "rejected_steps": sol.step_work.rejected_steps,
                "step_jvp_calls": sol.step_work.jvp_calls,
                "step_linear_iters": sol.step_work.linear_iterations,
                "startup_jvp_calls": sol.startup_work.jvp_calls,
                "h0": sol.h0,
            });
            (y_end, w)
        }
        "rodas5p_1t" => {
            let rod_opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 50_000,
                ..Default::default()
            };
            let mut last = None;
            for _ in 0..warmups {
                let s = Rodas5p::solve(&problem, span, y0, &rod_opts).unwrap();
                assert!(s.is_success(), "RODAS5P failed on D7 at rtol={rtol:e}");
                last = Some(black_box(s));
            }
            for _ in 0..repeats {
                let t0 = Instant::now();
                let s = Rodas5p::solve(&problem, span, y0, &rod_opts).unwrap();
                let dt = t0.elapsed().as_secs_f64();
                assert!(s.is_success(), "RODAS5P failed on D7 at rtol={rtol:e}");
                repeat_secs.push(dt);
                last = Some(black_box(s));
            }
            let sol = last.unwrap();
            let y_end = sol.final_state().unwrap().to_vec();
            let w = json!({
                "accepted_steps": sol.stats.accepted_steps,
                "rejected_steps": sol.stats.rejected_steps,
                "jvp_calls": sol.stats.counters.jvp_calls,
                "linear_iters": sol.stats.counters.linear_iterations,
            });
            (y_end, w)
        }
        other => panic!("unknown --arm {other} (expected peer_1t | peer_6t | rodas5p_1t)"),
    };

    let err = rel_l2(&final_state, y_ref);
    let med_s = median(repeat_secs.clone());
    let payload = json!({
        "schema": "vigilode.referee-exec-fix-20261208.rl-n15-eval-r2.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "item": "AF-3",
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "case_id": "D7_adr_2d_mf_n4096",
        "arm": arm,
        "rtol": rtol,
        "atol": atol,
        "warmups": warmups,
        "repeats": repeats,
        "repeat_seconds": repeat_secs,
        "median_seconds": med_s,
        "rel_l2_err": err,
        "final_state_fnv1a": fnv1a_f64_hex(&final_state),
        "work": work_json,
    });
    let text = serde_json::to_string_pretty(&payload).unwrap() + "\n";
    if let Some(p) = out_path {
        std::fs::write(&p, &text).unwrap();
    } else {
        print!("{text}");
    }
}
