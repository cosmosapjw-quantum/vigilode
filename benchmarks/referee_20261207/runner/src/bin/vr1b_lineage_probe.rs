//! VR1-B lineage probe for the tolerance-coupled matrix-free route (referee loop
//! 2026-12-07, handoff revision 2).
//!
//! The eight VR1-B problems and references
//! (`docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json`) at the four VR1-B
//! tolerances, with the VR1-B controller settings (`atol = 1e-3 rtol`, first step 0.02,
//! 10,000 attempts) and the VR1-B error metric (`max |y - ref| / (1 + |ref|)` on the end
//! state). The corpus holds the two cases on which the projection start of VR2-A lost two
//! to three orders of accuracy under an unchanged local residual test: the nonnormal block
//! `J = -3 I + 30 N` and the damped oscillators.
//!
//! Arms:
//!   dense      exact stage solves: `Rodas5p::solve` with the Jacobian assembled from the
//!              JVP column by column (the "dense twin" of the ALG01 rule)
//!   S          `VigilODE::solve_matrix_free`, `MfStageSolvePolicy::Shipped`
//!   P1         `VigilODE::solve_matrix_free`, `MfStageSolvePolicy::ColumnTested`
//!   mfc=<f>    `VigilODE::solve_matrix_free_coupled`: inner tolerance `f * rtol`,
//!              column-tested, reassociated kernels
//!   mfcs=<f>   the same with the strict-order kernels
//!
//! Usage: vr1b_lineage_probe REFERENCES.json [ARM ...]
//! One JSON object per run on stdout. Wall times are diagnostic.

use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use vigilode::mf_coupled::MfCoupledOptions;
use vigilode::spatial::mol::{
    AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid,
    SphereLaplacian,
};
use vigilode::{
    Atol, CallbackError, Jacobian, MethodChoice, MethodParams, MethodRegistry, MethodResult,
    MfStageSolvePolicy, Options, Problem, Rodas5p, Rodas5pOptInRoute, Solution, SolveError,
    VigilODE,
};

/// The autonomous right-hand side `out = f(y)`.
type Rhs = Arc<dyn Fn(&[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
/// The Jacobian action `out = J(y) v`.
type Jvp = Arc<dyn Fn(&[f64], &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
/// A constant linear map `out = A y`.
type LinearAction = Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync>;

const DEFAULT_ARMS: [&str; 7] = [
    "dense",
    "S",
    "P1",
    "mfc=0.01",
    "mfc=0.1",
    "mfc=1",
    "mfcs=0.01",
];
const TOLERANCES: [f64; 4] = [1.0e-3, 1.0e-5, 1.0e-7, 1.0e-9];

fn floats(c: &Value, key: &str) -> Vec<f64> {
    c[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key}: array expected"))
        .iter()
        .map(|x| {
            x.as_f64()
                .unwrap_or_else(|| panic!("{key}: number expected"))
        })
        .collect()
}

fn ints(c: &Value, key: &str) -> Vec<usize> {
    c[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key}: array expected"))
        .iter()
        .map(|x| {
            x.as_u64()
                .unwrap_or_else(|| panic!("{key}: integer expected")) as usize
        })
        .collect()
}

/// The method-of-lines operator of a VR1-B record (as `vr1b_adaptive_baseline.rs`).
fn mol_operator(c: &Value) -> Arc<dyn MolOperator> {
    let id = c["id"].as_str().expect("id");
    let cells = ints(c, "cells");
    let diffusion = floats(c, "D");
    if id == "sphere" {
        let grid = SphereGrid::new(cells[0], cells[1], c["radius"].as_f64().expect("radius"))
            .expect("sphere grid");
        return Arc::new(SphereLaplacian::new(grid, diffusion[0]).expect("sphere operator"));
    }
    let lengths = floats(c, "lengths");
    let boundaries: Vec<Boundary> = c["bc"]
        .as_array()
        .expect("bc")
        .iter()
        .map(|x| match x.as_str().expect("bc entry") {
            "P" => Boundary::Periodic,
            "N" => Boundary::NeumannZero,
            "D" => Boundary::DirichletZero,
            other => panic!("unknown boundary {other}"),
        })
        .collect();
    let grid = CartesianGrid::new(&cells, &lengths, &boundaries).expect("cartesian grid");
    if id == "allen" {
        Arc::new(AllenCahn::new(grid, diffusion[0]).expect("allen-cahn operator"))
    } else {
        Arc::new(CartesianLaplacian::new(grid, &diffusion).expect("cartesian operator"))
    }
}

/// The three closed-form linear problems of VR1-B.
fn linear_action(c: &Value, n: usize) -> LinearAction {
    match c["id"].as_str().expect("id") {
        "stiff" => {
            let rates = floats(c, "rates");
            Arc::new(move |y, out| {
                for i in 0..n {
                    out[i] = rates[i] * y[i];
                }
            })
        }
        "osc" => {
            let damping = floats(c, "damp");
            let frequency = floats(c, "freq");
            Arc::new(move |y, out| {
                for block in 0..n / 2 {
                    let i = 2 * block;
                    out[i] = -damping[block] * y[i] - frequency[block] * y[i + 1];
                    out[i + 1] = frequency[block] * y[i] - damping[block] * y[i + 1];
                }
            })
        }
        "nonnormal" => {
            let decay = c["decay"].as_f64().expect("decay");
            let coupling = c["coupling"].as_f64().expect("coupling");
            Arc::new(move |y, out| {
                for i in 0..n - 1 {
                    out[i] = -decay * y[i] + coupling * y[i + 1];
                }
                out[n - 1] = -decay * y[n - 1];
            })
        }
        other => panic!("unknown linear case {other}"),
    }
}

fn callbacks(c: &Value, n: usize) -> (Rhs, Jvp) {
    if c.get("matrix").is_none() {
        let operator = mol_operator(c);
        let apply = Arc::clone(&operator);
        let rhs: Rhs = Arc::new(move |y, out| {
            apply
                .apply_into(0.0, y, out)
                .map_err(|e| CallbackError::Fatal(e.to_string()))
        });
        let jvp: Jvp = Arc::new(move |y, v, out| {
            operator
                .jvp_into(0.0, y, v, out)
                .map_err(|e| CallbackError::Fatal(e.to_string()))
        });
        return (rhs, jvp);
    }
    let action = linear_action(c, n);
    let apply = Arc::clone(&action);
    let rhs: Rhs = Arc::new(move |y, out| {
        apply(y, out);
        Ok(())
    });
    let jvp: Jvp = Arc::new(move |_, v, out| {
        action(v, out);
        Ok(())
    });
    (rhs, jvp)
}

fn matrix_free_problem(n: usize, rhs: &Rhs, jvp: &Jvp) -> Problem {
    let (f, j) = (Arc::clone(rhs), Arc::clone(jvp));
    Problem::new(n, move |_, y, out| f(y, out))
        .jacobian(Jacobian::jvp(move |_, y, v, out| j(y, v, out)))
        .autonomous()
}

/// The same right-hand side with the Jacobian assembled from the JVP: `n` products per
/// build, exact up to rounding (no finite differences).
fn dense_twin_problem(n: usize, rhs: &Rhs, jvp: &Jvp) -> Problem {
    let (f, j) = (Arc::clone(rhs), Arc::clone(jvp));
    Problem::new(n, move |_, y, out| f(y, out))
        .jacobian(Jacobian::dense(move |_, y, jac| {
            let mut unit = vec![0.0; n];
            let mut column = vec![0.0; n];
            for col in 0..n {
                unit[col] = 1.0;
                j(y, &unit, &mut column)?;
                unit[col] = 0.0;
                for row in 0..n {
                    jac[row * n + col] = column[row];
                }
            }
            Ok(())
        }))
        .autonomous()
}

/// The VR1-B end-state metric.
fn error(y: &[f64], reference: &[f64]) -> f64 {
    y.iter()
        .zip(reference)
        .map(|(a, b)| (a - b).abs() / (1.0 + b.abs()))
        .fold(0.0, f64::max)
}

/// The VR1-B source check metric.
fn normdiff(y: &[f64], reference: &[f64]) -> f64 {
    y.iter()
        .zip(reference)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max)
        / reference.iter().map(|x| x.abs()).fold(1.0, f64::max)
}

fn options(rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(rtol * 1.0e-3),
        h0: 0.02,
        max_steps: 10_000,
        ..Options::default()
    }
}

fn run(
    arm: &str,
    matrix_free: &Problem,
    dense: &Problem,
    span: (f64, f64),
    y0: &[f64],
    rtol: f64,
) -> Result<Solution, SolveError> {
    let opts = options(rtol);
    match arm {
        "dense" => Rodas5p::solve(dense, span, y0, &opts),
        "S" => {
            VigilODE::solve_matrix_free(matrix_free, span, y0, &opts, MfStageSolvePolicy::Shipped)
        }
        "P1" => VigilODE::solve_matrix_free(
            matrix_free,
            span,
            y0,
            &opts,
            MfStageSolvePolicy::ColumnTested,
        ),
        "reg_mf" => {
            let params = MethodParams {
                opt_in_route: Rodas5pOptInRoute::MatrixFreeRegistered {
                    fallback_to_shipped: false,
                },
                ..MethodParams::default()
            };
            let plan = MethodRegistry::route_with(
                matrix_free,
                &opts,
                &MethodChoice::Explicit("rodas5p"),
                &params,
            )
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
            let sol = MethodRegistry::solve(matrix_free, span, y0, &opts, &plan)
                .map_err(|e| SolveError::Driver(e.to_string()))?;
            match sol.into_result() {
                MethodResult::Rodas5p(s) => Ok(s),
                _ => Err(SolveError::Driver("expected Rodas5p result".into())),
            }
        }
        other => {
            let (fast_kernels, text) = match other.strip_prefix("mfc=") {
                Some(text) => (true, text),
                None => match other.strip_prefix("mfcs=") {
                    Some(text) => (false, text),
                    None => return Err(SolveError::InvalidInput(format!("unknown arm {other}"))),
                },
            };
            let inner_rtol_factor = text
                .parse::<f64>()
                .map_err(|e| SolveError::InvalidInput(format!("{other}: {e}")))?;
            VigilODE::solve_matrix_free_coupled(
                matrix_free,
                span,
                y0,
                &opts,
                MfCoupledOptions {
                    inner_rtol_factor,
                    policy: MfStageSolvePolicy::ColumnTested,
                    fast_kernels,
                },
            )
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args
        .get(1)
        .expect("usage: vr1b_lineage_probe REFERENCES.json [ARM ...]");
    let arms: Vec<String> = if args.len() > 2 {
        args[2..].to_vec()
    } else {
        DEFAULT_ARMS.iter().map(|s| (*s).to_string()).collect()
    };
    let text = std::fs::read_to_string(path).expect("references file");
    let data: Value = serde_json::from_str(&text).expect("references json");
    for c in data["cases"].as_array().expect("cases") {
        let id = c["id"].as_str().expect("id");
        let n = c["n"].as_u64().expect("n") as usize;
        let tf = c["tf"].as_f64().expect("tf");
        let y0 = floats(c, "y0");
        let reference = floats(c, "reference");
        let (rhs, jvp) = callbacks(c, n);

        // The VR1-B source check: the callbacks reproduce the recorded f(y0) and J(y0) d.
        let mut buffer = vec![0.0; n];
        rhs(&y0, &mut buffer).expect("rhs at y0");
        let rhs_relative = normdiff(&buffer, &floats(c, "rhs0"));
        jvp(&y0, &floats(c, "direction"), &mut buffer).expect("jvp at y0");
        let jvp_relative = normdiff(&buffer, &floats(c, "jvp0"));
        assert!(
            rhs_relative <= 1.0e-12 && jvp_relative <= 1.0e-12,
            "source check of {id}: rhs {rhs_relative:e}, jvp {jvp_relative:e}"
        );
        println!(
            "{}",
            json!({"record": "source", "case": id, "n": n, "rhs_relative": rhs_relative,
                   "jvp_relative": jvp_relative})
        );

        let matrix_free = matrix_free_problem(n, &rhs, &jvp);
        let dense = dense_twin_problem(n, &rhs, &jvp);
        for rtol in TOLERANCES {
            for arm in &arms {
                let start = Instant::now();
                let result = run(arm, &matrix_free, &dense, (0.0, tf), &y0, rtol);
                let wall_ms = start.elapsed().as_secs_f64() * 1.0e3;
                let row = match result {
                    Ok(sol) => {
                        let counters = sol.stats.counters;
                        json!({
                            "record": "run", "case": id, "n": n, "rtol": rtol, "arm": arm,
                            "ok": sol.is_success(),
                            "status": format!("{:?}", sol.status),
                            "error": sol.final_state().map(|y| error(y, &reference)),
                            "accepted": sol.stats.accepted_steps,
                            "rejected": sol.stats.rejected_steps,
                            "rhs": counters.rhs_evaluations,
                            "jvp": counters.jvp_calls,
                            "jacobian_builds": counters.jacobian_builds,
                            "linear_solves": counters.linear_solves,
                            "linear_iterations": counters.linear_iterations,
                            "driver_id": sol.stats.route.driver_id,
                            "entry_point": sol.stats.route.entry_point,
                            "wall_ms": wall_ms,
                        })
                    }
                    Err(e) => json!({
                        "record": "run", "case": id, "n": n, "rtol": rtol, "arm": arm,
                        "ok": false, "status": format!("ERROR: {e:?}"), "wall_ms": wall_ms,
                    }),
                };
                println!("{row}");
            }
        }
    }
}
