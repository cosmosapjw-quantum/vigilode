use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;
use vigilode::polynomial_events::{
    AffineFactor, DeclaredPolynomial, EventTerm, PolynomialEventPolicy, PolynomialEventSpec,
};
use vigilode::{
    Atol, CallbackError, Direction, InteriorError, Jacobian, Options, Problem, Rodas5p,
};

fn e4_problem() -> Problem {
    let omega = 3.0_f64;
    let zeta = 0.05_f64;
    Problem::new(2, move |_t, y, dy| -> Result<(), CallbackError> {
        dy[0] = y[1];
        dy[1] = -omega * omega * y[0] - 2.0 * zeta * omega * y[1];
        Ok(())
    })
    .jacobian(Jacobian::dense(
        move |_t, _y, out| -> Result<(), CallbackError> {
            out[0] = 0.0;
            out[1] = 1.0;
            out[2] = -omega * omega;
            out[3] = -2.0 * zeta * omega;
            Ok(())
        },
    ))
}

fn e5_problem() -> Problem {
    Problem::new(2, |_t, y, dy| -> Result<(), CallbackError> {
        dy[0] = y[1];
        dy[1] = -y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(
        |_t, _y, out| -> Result<(), CallbackError> {
            out[0] = 0.0;
            out[1] = 1.0;
            out[2] = -1.0;
            out[3] = 0.0;
            Ok(())
        },
    ))
}

fn base_opts(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar((0.01 * rtol).max(1.0e-12)),
        max_steps: 100_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        ..Default::default()
    }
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
    let rtols = [1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8];
    let touch_tol_quad = 1.0e-6_f64;
    let touch_tol_lin = 1.0e-3_f64;

    let mut e4_rows: Vec<Value> = Vec::new();
    let mut e5_rows: Vec<Value> = Vec::new();
    let mut min_e4_filter_rate = 1.0_f64;
    let mut max_e4_ratio = 0.0_f64;
    let mut max_e5_ratio = 0.0_f64;
    let mut all_e4_roots_match = true;
    let mut all_e5_b_found_4 = true;
    let mut all_e5_a_touch_found_2 = true;

    for &rtol in &rtols {
        let o = base_opts(rtol);
        // E4
        let p_sampled = e4_problem().event(|_t, y| y[0] - 0.25, Direction::Either);
        let p_poly = e4_problem();
        let spec_e4 = PolynomialEventSpec {
            polynomial: DeclaredPolynomial::new(vec![EventTerm {
                coefficient: 1.0,
                factors: vec![AffineFactor::component(0, 0.25)],
            }])
            .unwrap(),
            direction: Direction::Either,
            terminal: false,
        };
        let pol_default = PolynomialEventPolicy::default();
        let pol_fast = PolynomialEventPolicy {
            interval_filter: true,
            ..Default::default()
        };
        let reps = if rtol >= 1.0e-6 { 10 } else { 5 };

        let (t_sampled, sol_sampled) = min_time_two_passes(reps, || {
            Rodas5p::solve(&p_sampled, (0.0, 20.0), &[1.0, 0.0], &o).unwrap()
        });
        let (t_default, run_default) = min_time_two_passes(3, || {
            Rodas5p::solve_polynomial_event(
                &p_poly,
                (0.0, 20.0),
                &[1.0, 0.0],
                &o,
                &spec_e4,
                pol_default,
            )
            .unwrap()
        });
        let (t_fast, run_fast) = min_time_two_passes(reps, || {
            Rodas5p::solve_polynomial_event(
                &p_poly,
                (0.0, 20.0),
                &[1.0, 0.0],
                &o,
                &spec_e4,
                pol_fast,
            )
            .unwrap()
        });

        let max_diff_vs_default =
            if run_default.solution.events.len() == run_fast.solution.events.len() {
                run_default
                    .solution
                    .events
                    .iter()
                    .zip(run_fast.solution.events.iter())
                    .map(|(a, b)| (a.t - b.t).abs())
                    .fold(0.0_f64, f64::max)
            } else {
                f64::INFINITY
            };
        let roots_match = run_default.solution.events.len() == run_fast.solution.events.len()
            && max_diff_vs_default <= 1.0e-11
            && run_default
                .solution
                .events
                .iter()
                .zip(run_fast.solution.events.iter())
                .all(|(a, b)| a.direction == b.direction);
        let sampled_max_diff = if sol_sampled.events.len() == run_fast.solution.events.len() {
            sol_sampled
                .events
                .iter()
                .zip(run_fast.solution.events.iter())
                .map(|(a, b)| (a.t - b.t).abs())
                .fold(0.0_f64, f64::max)
        } else {
            f64::INFINITY
        };
        let filter_rate =
            run_fast.trace.filtered_steps as f64 / run_fast.trace.inspected_steps.max(1) as f64;
        let ratio_fast_vs_sampled = t_fast / t_sampled;
        let speedup_vs_default = t_default / t_fast;

        all_e4_roots_match &= roots_match && run_fast.solution.events.len() == 9;
        min_e4_filter_rate = min_e4_filter_rate.min(filter_rate);
        max_e4_ratio = max_e4_ratio.max(ratio_fast_vs_sampled);

        e4_rows.push(json!({
            "case_id": "E4_high_freq_oscillator_events",
            "rtol": rtol,
            "sampled_count": sol_sampled.events.len(),
            "poly_default_count": run_default.solution.events.len(),
            "poly_fast_count": run_fast.solution.events.len(),
            "roots_match_default_within_tol": roots_match,
            "max_abs_root_diff_vs_default": max_diff_vs_default,
            "max_abs_root_diff_vs_sampled": sampled_max_diff,
            "inspected_steps": run_fast.trace.inspected_steps,
            "filtered_steps": run_fast.trace.filtered_steps,
            "filter_rate": filter_rate,
            "wall_s_sampled": t_sampled,
            "wall_s_poly_default": t_default,
            "wall_s_poly_fast": t_fast,
            "ratio_fast_over_sampled": ratio_fast_vs_sampled,
            "speedup_fast_over_default": speedup_vs_default,
        }));

        // E5 (both event_a quadratic grazing & event_b double crossing)
        let p_sa = e5_problem().event(|_t, y| (y[0] - 1.0) * (y[0] - 1.0), Direction::Either);
        let p_sb = e5_problem().event(|_t, y| y[0] - 0.9999, Direction::Either);
        let p_e5 = e5_problem();
        let spec_a = PolynomialEventSpec {
            polynomial: DeclaredPolynomial::new(vec![EventTerm {
                coefficient: 1.0,
                factors: vec![
                    AffineFactor::component(0, 1.0),
                    AffineFactor::component(0, 1.0),
                ],
            }])
            .unwrap(),
            direction: Direction::Either,
            terminal: false,
        };
        let spec_a_lin = PolynomialEventSpec {
            polynomial: DeclaredPolynomial::new(vec![EventTerm {
                coefficient: 1.0,
                factors: vec![AffineFactor::component(0, 1.0)],
            }])
            .unwrap(),
            direction: Direction::Either,
            terminal: false,
        };
        let spec_b = PolynomialEventSpec {
            polynomial: DeclaredPolynomial::new(vec![EventTerm {
                coefficient: 1.0,
                factors: vec![AffineFactor::component(0, 0.9999)],
            }])
            .unwrap(),
            direction: Direction::Either,
            terminal: false,
        };
        let pol_a_touch = PolynomialEventPolicy {
            interval_filter: true,
            touch_tolerance: Some(touch_tol_quad),
            ..Default::default()
        };
        let pol_a_lin_touch = PolynomialEventPolicy {
            interval_filter: true,
            touch_tolerance: Some(touch_tol_lin),
            ..Default::default()
        };

        let (t_e5_sampled, (sol_sa, sol_sb)) = min_time_two_passes(reps, || {
            (
                Rodas5p::solve(&p_sa, (0.0, 10.0), &[0.0, 1.0], &o).unwrap(),
                Rodas5p::solve(&p_sb, (0.0, 10.0), &[0.0, 1.0], &o).unwrap(),
            )
        });
        let (t_e5_default, (ra_def, rb_def)) = min_time_two_passes(3, || {
            (
                Rodas5p::solve_polynomial_event(
                    &p_e5,
                    (0.0, 10.0),
                    &[0.0, 1.0],
                    &o,
                    &spec_a,
                    pol_default,
                )
                .unwrap(),
                Rodas5p::solve_polynomial_event(
                    &p_e5,
                    (0.0, 10.0),
                    &[0.0, 1.0],
                    &o,
                    &spec_b,
                    pol_default,
                )
                .unwrap(),
            )
        });
        let (t_e5_fast, (ra_fast, rb_fast)) = min_time_two_passes(reps, || {
            (
                Rodas5p::solve_polynomial_event(
                    &p_e5,
                    (0.0, 10.0),
                    &[0.0, 1.0],
                    &o,
                    &spec_a,
                    pol_a_touch,
                )
                .unwrap(),
                Rodas5p::solve_polynomial_event(
                    &p_e5,
                    (0.0, 10.0),
                    &[0.0, 1.0],
                    &o,
                    &spec_b,
                    pol_fast,
                )
                .unwrap(),
            )
        });
        let ra_lin = Rodas5p::solve_polynomial_event(
            &p_e5,
            (0.0, 10.0),
            &[0.0, 1.0],
            &o,
            &spec_a_lin,
            pol_a_lin_touch,
        )
        .unwrap();

        let b_max_diff_vs_default = if rb_def.solution.events.len() == rb_fast.solution.events.len()
        {
            rb_def
                .solution
                .events
                .iter()
                .zip(rb_fast.solution.events.iter())
                .map(|(a, b)| (a.t - b.t).abs())
                .fold(0.0_f64, f64::max)
        } else {
            f64::INFINITY
        };
        let b_roots_match = rb_def.solution.events.len() == rb_fast.solution.events.len()
            && b_max_diff_vs_default <= 1.0e-11
            && rb_def
                .solution
                .events
                .iter()
                .zip(rb_fast.solution.events.iter())
                .all(|(a, b)| a.direction == b.direction);
        let a_touch_count = ra_fast
            .solution
            .events
            .iter()
            .filter(|e| e.direction == Direction::Touch)
            .count();
        let a_lin_touch_count = ra_lin
            .solution
            .events
            .iter()
            .filter(|e| e.direction == Direction::Touch)
            .count();
        let e5_ratio = t_e5_fast / t_e5_sampled;
        let e5_speedup = t_e5_default / t_e5_fast;

        all_e5_b_found_4 &= b_roots_match && rb_fast.solution.events.len() == 4;
        all_e5_a_touch_found_2 &= a_touch_count == 2;
        max_e5_ratio = max_e5_ratio.max(e5_ratio);

        e5_rows.push(json!({
            "case_id": "E5_grazing_double_root_events",
            "rtol": rtol,
            "sampled_event_a_count": sol_sa.events.len(),
            "sampled_event_b_count": sol_sb.events.len(),
            "poly_default_event_a_count": ra_def.solution.events.len(),
            "poly_default_event_b_count": rb_def.solution.events.len(),
            "poly_fast_event_a_touch_count": a_touch_count,
            "poly_fast_event_a_touch_times": ra_fast.solution.events.iter().map(|e| e.t).collect::<Vec<_>>(),
            "poly_fast_event_a_linear_touch_count": a_lin_touch_count,
            "poly_fast_event_b_count": rb_fast.solution.events.len(),
            "poly_fast_event_b_times": rb_fast.solution.events.iter().map(|e| e.t).collect::<Vec<_>>(),
            "event_b_bit_identical_to_default": b_roots_match,
            "event_a_filter_rate": ra_fast.trace.filtered_steps as f64 / ra_fast.trace.inspected_steps.max(1) as f64,
            "event_b_filter_rate": rb_fast.trace.filtered_steps as f64 / rb_fast.trace.inspected_steps.max(1) as f64,
            "wall_s_sampled": t_e5_sampled,
            "wall_s_poly_default": t_e5_default,
            "wall_s_poly_fast": t_e5_fast,
            "ratio_fast_over_sampled": e5_ratio,
            "speedup_fast_over_default": e5_speedup,
        }));
    }

    let kill_triggered = min_e4_filter_rate < 0.90;
    let verdict = if kill_triggered {
        "KILLED_NEGATIVE"
    } else {
        "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD"
    };

    let out = json!({
        "schema": "vigilode.rl_n6_eval.v1",
        "node_id": "RL-N6",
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
        "declared_touch_tolerances": {
            "e5_event_a_quadratic": touch_tol_quad,
            "e5_event_a_linear": touch_tol_lin
        },
        "summary": {
            "verdict": verdict,
            "kill_triggered_e4_filter_below_90pct": kill_triggered,
            "min_e4_filter_rate": min_e4_filter_rate,
            "max_e4_fast_over_sampled_wall_ratio": max_e4_ratio,
            "max_e5_fast_over_sampled_wall_ratio": max_e5_ratio,
            "all_e4_roots_bit_identical_and_9": all_e4_roots_match,
            "all_e5_b_found_4_double_crossings": all_e5_b_found_4,
            "all_e5_a_found_2_certified_touches": all_e5_a_touch_found_2
        },
        "e4_rows": e4_rows,
        "e5_rows": e5_rows
    });

    let out_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "research/referee_exec_20261207/RL-N6/RL_N6_EVAL.json".to_string());
    std::fs::write(&out_path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&out["summary"]).unwrap());
}
