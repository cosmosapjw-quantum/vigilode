//! Standalone extreme-range witness. Independent residual uses the known matrix scale.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use serde_json::{Value, json};
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE};

fn extreme(n: usize, block: bool) -> (f64, Vec<f64>, Vec<f64>) {
    let a = 2f64.powi(if block { 1005 } else { 1010 });
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = a;
    }
    let mut b = vec![a; n];
    if block {
        m[1] = a;
        m[n] = a;
        m[n + 1] = -a;
        b.fill(0.);
        b[0] = a;
        b[1] = -a;
    }
    (a, m, b)
}

fn solve(client: &mut dyn StageLinearSystem, b: &mut [f64], c: &mut WorkCounters) -> Value {
    json!(
        client
            .solve_in_place(b, c)
            .err()
            .map(|error| format!("{error:?}"))
    )
}

fn direct(a: f64, m: &[f64], b: &[f64], inv: f64) -> Value {
    let n = b.len();
    let mut c = MassDenseLuClient::new(n, m).unwrap();
    let mut counts = WorkCounters::default();
    c.factor(1.0, &mut counts).unwrap();
    let factor = c.factor(inv, &mut counts);
    let mut k = b.to_vec();
    let stage_error = solve(&mut c, &mut k, &mut counts);
    let residual = stage_error.is_null().then(|| {
        m.chunks_exact(n)
            .zip(b)
            .map(|(row, rhs)| {
                (rhs / a
                    - row
                        .iter()
                        .zip(&k)
                        .map(|(v, s)| (v / a) * (s * inv))
                        .sum::<f64>())
                .abs()
            })
            .fold(0.0_f64, f64::max)
    });
    // On a scaled factor, a nonzero subnormal RHS loses range. A subsequent
    // solve must be rejected until a successful refactor.
    let tiny_rhs = solve(&mut c, &mut vec![f64::from_bits(1); n], &mut counts);
    let after_tiny = solve(&mut c, &mut b.to_vec(), &mut counts);
    c.factor(1., &mut counts).unwrap();
    let mut good = b.to_vec();
    let recovered = solve(&mut c, &mut good, &mut counts);
    assert!(recovered.is_null());
    let mut singular = MassDenseLuClient::new(n, &vec![0.; n * n]).unwrap();
    let zero_pivot = singular
        .factor(inv, &mut counts)
        .err()
        .map(|e| format!("{e:?}"));
    let after_zero = solve(&mut singular, &mut b.to_vec(), &mut counts);
    json!({"factor_error": factor.err().map(|e| format!("{e:?}")), "solve_error": stage_error,
        "normalized_true_residual": residual, "first_k": &k[..2], "tiny_rhs_error": tiny_rhs,
        "after_tiny_error": after_tiny, "normal_refactor_k": &good[..2],
        "zero_pivot_error": zero_pivot, "after_zero_error": after_zero, "counters": counts})
}

fn main() {
    let h = 2f64.powi(-16);
    let inv = 1.0 / (h * 0.21193756319429014);
    for n in [64, 65, 180] {
        for block in [false, true] {
            let (a, m, b) = extreme(n, block);
            let w_max = a * inv;
            println!(
                "{}",
                json!({"kind": "direct", "n": n, "block": block, "mass_max": a,
                "all_input_finite": m.iter().chain(&b).all(|x| x.is_finite()),
                "assembled_max": w_max, "assembled_finite": w_max.is_finite(),
                "analytic_lu_pivot_finite": (if block { 2.0*w_max } else { w_max }).is_finite(),
                "result": direct(a, &m, &b, inv)})
            );
            let problem = Problem::new(n, move |_, _, f| {
                f.copy_from_slice(&b);
                Ok(())
            })
            .mass(m)
            .autonomous()
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.);
                Ok(())
            }));
            for (mode, dense_output, interior_error) in [
                ("endpoint", false, InteriorError::Off),
                ("off", true, InteriorError::Off),
                ("wf", true, InteriorError::WFilteredEnforce),
            ] {
                let options = Options {
                    h0: h,
                    rtol: 1e-6,
                    atol: Atol::Scalar(1e-12),
                    max_steps: 8,
                    dense_output,
                    interior_error,
                    ..Options::default()
                };
                let y0 = vec![0.0; n];
                for explicit in [false, true] {
                    let s = if explicit {
                        VigilODE::solve_mass_fast(&problem, (0., h), &y0, &options)
                    } else {
                        Rodas5p::solve(&problem, (0., h), &y0, &options)
                    }
                    .unwrap();
                    let t = *s.t.last().unwrap();
                    let state = s.final_state().unwrap();
                    let err = state
                        .iter()
                        .enumerate()
                        .map(|(i, v)| (v - if !block || i == 1 { t } else { 0.0 }).abs())
                        .fold(0.0_f64, f64::max);
                    assert!(state.iter().all(|x| x.is_finite()));
                    println!(
                        "{}",
                        json!({"kind": "public", "n": n, "block": block, "mode": mode,
                        "explicit": explicit, "status": s.status, "success": s.is_success(),
                        "actual_t": t, "target": h, "last_state_error": err,
                        "route": s.stats.route, "attempts": s.stats.attempts,
                        "stop": s.stats.stop, "counters": s.stats.counters,
                        "driver_work": s.stats.driver_work })
                    );
                }
            }
        }
    }
}
