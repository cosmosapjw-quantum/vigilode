//! Synthetic developer smoke benchmark. Build this same file in each source checkout.
use serde_json::json;
use std::time::Instant;
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

const N: usize = 65;
const END: f64 = 1.0;

fn setup() -> Problem {
    let mut mass = vec![0.0; N * N];
    for i in 0..N {
        mass[i * N + i] = 2.0;
    }
    Problem::new(N, |_, y, f| {
        for (out, value) in f.iter_mut().zip(y) {
            *out = -2.0 * value;
        }
        Ok(())
    })
    .mass(mass)
    .autonomous()
    .jacobian(Jacobian::dense(|_, _, j| {
        j.fill(0.0);
        for i in 0..N {
            j[i * N + i] = -2.0;
        }
        Ok(())
    }))
}

fn bits(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 3, "campaign and arm label are required");
    let reused = setup();
    let y0 = [1.0; N];
    let mut rows = Vec::new();
    for dense in [false, true] {
        for include_setup in [false, true] {
            for rep in 0..5 {
                let options = Options {
                    h0: 0.01,
                    rtol: 1e-7,
                    atol: Atol::Scalar(1e-11),
                    dense_output: dense,
                    interior_error: InteriorError::Off,
                    max_steps: 1000,
                    ..Options::default()
                };
                let clock = Instant::now();
                let fresh = include_setup.then(setup);
                let problem = fresh.as_ref().unwrap_or(&reused);
                let result = Rodas5p::solve(problem, (0.0, END), &y0, &options).unwrap();
                let seconds = clock.elapsed().as_secs_f64();
                let success = result.is_success() && result.t.last() == Some(&END);
                let grid = if dense {
                    (0..=128).map(|i| f64::from(i) / 128.0).collect()
                } else {
                    vec![0.0, END]
                };
                let samples: Vec<_> = grid.iter().map(|&t| result.at(t).unwrap()).collect();
                assert!(
                    samples
                        .iter()
                        .all(|y| y.len() == N && y.iter().all(|v| v.is_finite()))
                );
                let exact: Vec<_> = grid.iter().map(|t| (-t).exp()).collect();
                let error = samples
                    .iter()
                    .zip(&exact)
                    .flat_map(|(y, e)| y.iter().map(move |v| (v - e).abs()))
                    .fold(0.0_f64, f64::max);
                rows.push(json!({
                    "cell": format!("{dense}/{include_setup}/{rep}"),
                    "status": if success { "success" } else { "failed" },
                    "last_t_bits": result.t.last().map(|&t| bits(t)),
                    "t_bits": grid.iter().map(|&t| bits(t)).collect::<Vec<_>>(),
                    "y_bits": samples.iter().map(|y| y.iter().map(|&x| bits(x)).collect::<Vec<_>>()).collect::<Vec<_>>(),
                    "reference_bits": exact.iter().map(|&x| vec![bits(x);N]).collect::<Vec<_>>(),
                    "counters": result.stats.counters,
                    "driver_id": result.stats.route.driver_id,
                    "entry_point": result.stats.route.entry_point,
                    "seconds": seconds, "error": error,
                    "jacobian_permission": "dense_explicit",
                    "include_problem_setup": include_setup,
                    "problem_reuse": !include_setup,
                    "workspace_reuse": false,
                    "interior_error": "Off",
                    "output": if dense { "retained_dense" } else { "endpoint" },
                    "post_solve_sampling_timed": false
                }));
            }
        }
    }
    println!(
        "{}",
        json!({"campaign": args[1], "label": args[2], "rows": rows})
    );
}
