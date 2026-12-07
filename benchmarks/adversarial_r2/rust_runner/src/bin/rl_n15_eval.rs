use adv_r2_runner::builders::build_vigilode_jvp;
use adv_r2_runner::models::{FixtureFile, PhysModel};
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;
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
    let refs_val: Value =
        serde_json::from_str(&std::fs::read_to_string(ref_path).unwrap()).unwrap();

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
    let rtol = 1.0e-6;
    let atol = d7_spec.atol_for(rtol);

    let allowed = CapabilitySet {
        provided_jvp: true,
        ..CapabilitySet::NONE
    };
    let make_opts = |threads: usize| PeerMatrixFreeOptions {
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

    let opts_1t = make_opts(1);
    let opts_6t = make_opts(6);

    let (peer_1t_s, sol_1t) = min_time_two_passes(1, || {
        PeerOde::solve_matrix_free(&problem, span, y0, &opts_1t, allowed).unwrap()
    });
    assert!(sol_1t.success, "Peer MF 1T failed: {:?}", sol_1t.failure);

    let (peer_6t_s, sol_6t) = min_time_two_passes(1, || {
        PeerOde::solve_matrix_free(&problem, span, y0, &opts_6t, allowed).unwrap()
    });
    assert!(sol_6t.success, "Peer MF 6T failed: {:?}", sol_6t.failure);

    // Diagnostic whole-solver context: same-process Rodas5p::solve (1T matrix-free).
    let rod_opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        max_steps: 50_000,
        ..Default::default()
    };
    let (rodas_1t_s, rod_sol) =
        min_time_two_passes(1, || Rodas5p::solve(&problem, span, y0, &rod_opts).unwrap());
    assert!(rod_sol.is_success(), "RODAS5P failed on D7");

    let y_1t = sol_1t.y.last().unwrap();
    let y_6t = sol_6t.y.last().unwrap();
    let y_rod = rod_sol.final_state().unwrap();
    let parity_1t_6t = rel_l2(y_1t, y_6t);
    let err_1t = rel_l2(y_1t, y_ref);
    let err_6t = rel_l2(y_6t, y_ref);
    let err_rod = rel_l2(y_rod, y_ref);

    let speedup_6t_over_1t = peer_1t_s / peer_6t_s;
    let speedup_peer_6t_over_rodas_1t = rodas_1t_s / peer_6t_s;
    let parity_ok = parity_1t_6t <= 1.0e-11
        && sol_1t.step_work.accepted_steps == sol_6t.step_work.accepted_steps;
    let kill_triggered = speedup_6t_over_1t < 1.5 || !parity_ok;
    let verdict = if kill_triggered {
        "KILLED_NEGATIVE"
    } else {
        "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD"
    };

    let payload = json!({
        "schema": "vigilode.referee-exec-20261207.rl-n15-eval.v1",
        "node": "RL-N15",
        "order_index": 18,
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "host_loadavg": loadavg,
        "case_id": "D7_adr_2d_mf_n4096",
        "n": model.n,
        "rtol": rtol,
        "atol": atol,
        "peer_mf_1t": {
            "wall_ms": peer_1t_s * 1.0e3,
            "rel_l2_err": err_1t,
            "accepted_steps": sol_1t.step_work.accepted_steps,
            "rejected_steps": sol_1t.step_work.rejected_steps,
            "step_jvp_calls": sol_1t.step_work.jvp_calls,
            "step_linear_iters": sol_1t.step_work.linear_iterations,
            "startup_jvp_calls": sol_1t.startup_work.jvp_calls,
            "h0": sol_1t.h0
        },
        "peer_mf_6t": {
            "wall_ms": peer_6t_s * 1.0e3,
            "rel_l2_err": err_6t,
            "accepted_steps": sol_6t.step_work.accepted_steps,
            "rejected_steps": sol_6t.step_work.rejected_steps,
            "step_jvp_calls": sol_6t.step_work.jvp_calls,
            "step_linear_iters": sol_6t.step_work.linear_iterations,
            "startup_jvp_calls": sol_6t.startup_work.jvp_calls,
            "h0": sol_6t.h0
        },
        "same_process_rodas5p_mf_1t_context": {
            "wall_ms": rodas_1t_s * 1.0e3,
            "rel_l2_err": err_rod,
            "accepted_steps": rod_sol.stats.accepted_steps,
            "jvp_calls": rod_sol.stats.counters.jvp_calls,
            "linear_iters": rod_sol.stats.counters.linear_iterations
        },
        "ratios": {
            "peer_6t_over_peer_1t_speedup": speedup_6t_over_1t,
            "peer_6t_over_rodas5p_1t_speedup": speedup_peer_6t_over_rodas_1t,
            "state_parity_1t_vs_6t": parity_1t_6t,
            "err_ratio_peer_over_rodas5p": err_6t / err_rod.max(1.0e-16)
        },
        "summary": {
            "parity_ok_le_1e11": parity_ok,
            "meets_1_5x_peer_6t_over_1t": speedup_6t_over_1t >= 1.5,
            "threshold_class": "ANALOGY (L-0331 moved to stage parallelism, Q9); timing is diagnostic_only."
        },
        "verdict": verdict
    });
    println!("{}", serde_json::to_string_pretty(&payload).unwrap());
}
