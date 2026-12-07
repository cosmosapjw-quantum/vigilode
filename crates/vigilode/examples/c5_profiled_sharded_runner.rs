//! Single-(n, arm) profiled sharded runner for
//! `ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`.
//!
//! Preserves 100% identical `fisher(n)` IVP equations, `t_end = 1.0`, `tol = 1e-6`,
//! `atol = tol * 1e-4`, `rtol = tol`, `start_with_policy`, `Session`, `LinearBackend`,
//! `ParallelExecution::rayon(threads)`, `wrms_diff`, and the unmodified
//! `while sess.state().t < T_END` step loop.
//!
//! Separates outer exit code 0 (matching original `c5`, which catches `Err` into
//! `status` without panicking) from true solver terminal states:
//! - `COMPLETE_OK`
//! - `NUMERICAL_STAGNATION`
//! - `GMRES_EXHAUSTED`
//! - `SOLVER_ERROR_OTHER`

use rodas5p_core::{CoreError, DenseMatrix, WorkCounters};
use rodas5p_integrators::ppsw1::linear_backend::{
    LinearBackend, MatrixFreeConfig, StarterPolicy, start_with_policy,
};
use rodas5p_integrators::ppsw1::{self, Config, Decision, Session, Tolerances};
use rodas5p_integrators::{OdeProblem, ParallelExecution};
use rodas5p_krylov::{BlockGmresConfig, GmresConfig};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

const T_END: f64 = 1.0;
const TOL: f64 = 1e-6;

fn indep(rtol: f64, atol: f64) -> LinearBackend {
    indep_r(60, rtol, atol)
}

fn indep_r(restart: usize, rtol: f64, atol: f64) -> LinearBackend {
    LinearBackend::MatrixFree(MatrixFreeConfig::independent(GmresConfig {
        restart,
        max_arnoldi: 600,
        rtol,
        atol,
    }))
}

fn block(rtol: f64, atol: f64) -> LinearBackend {
    LinearBackend::MatrixFree(MatrixFreeConfig::block(BlockGmresConfig {
        max_basis: 600,
        rtol,
        atol,
        rank_tolerance: 1e-12,
    }))
}

fn fisher(n: usize) -> (OdeProblem, Vec<f64>) {
    let dx = 1.0 / (n as f64 + 1.0);
    let inv = 1.0 / (dx * dx);
    let p = OdeProblem::new(
        "u04-fisher",
        n,
        Arc::new(move |_t: f64, u: &[f64], o: &mut [f64]| {
            for (i, out_i) in o.iter_mut().enumerate().take(n) {
                let l = if i > 0 { u[i - 1] } else { 0.0 };
                let r = if i + 1 < n { u[i + 1] } else { 0.0 };
                *out_i = (l - 2.0 * u[i] + r) * inv + u[i] * (1.0 - u[i]);
            }
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t: f64, u: &[f64]| {
            let mut j = vec![vec![0.0; n]; n];
            for (i, row) in j.iter_mut().enumerate().take(n) {
                row[i] = -2.0 * inv + 1.0 - 2.0 * u[i];
                if i > 0 {
                    row[i - 1] = inv;
                }
                if i + 1 < n {
                    row[i + 1] = inv;
                }
            }
            DenseMatrix::from_vec_rows(j)
        })),
        Some(Arc::new(
            move |_t: f64, u: &[f64], v: &[f64], o: &mut [f64]| {
                for (i, out_i) in o.iter_mut().enumerate().take(n) {
                    let l = if i > 0 { v[i - 1] } else { 0.0 };
                    let r = if i + 1 < n { v[i + 1] } else { 0.0 };
                    *out_i = (l - 2.0 * v[i] + r) * inv + (1.0 - 2.0 * u[i]) * v[i];
                }
                Ok(())
            },
        )),
        None,
        false,
        None,
        None,
    )
    .unwrap();
    let y0 = (0..n)
        .map(|i| (std::f64::consts::PI * (i as f64 + 1.0) * dx).sin())
        .collect();
    (p, y0)
}

fn wrms_diff(a: &[f64], b: &[f64], tol: f64) -> f64 {
    let s: f64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| ((x - y) / (tol * 1e-4 + tol * y.abs())).powi(2))
        .sum();
    (s / a.len() as f64).sqrt()
}

fn work_json(c: &WorkCounters) -> Value {
    json!({
        "rhs_calls": c.rhs_calls,
        "jacobian_builds": c.jacobian_builds,
        "lu": c.direct_factorizations,
        "direct_solves": c.direct_solve_calls,
        "jvp_calls": c.jvp_calls,
        "linear_iterations": c.linear_iterations,
        "linear_matvecs": c.linear_matvecs,
        "diagnostic_matvecs": c.diagnostic_matvecs,
        "inner_products": c.orthogonalization_inner_products,
        "vector_updates": c.orthogonalization_vector_updates,
        "linear_solves": c.linear_solves,
        "accepted": c.accepted_steps,
        "rejected": c.rejected_steps,
        "newton_iterations": c.nonlinear_iterations,
    })
}

fn is_gmres_exhausted_msg(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("exhausted")
        || lower.contains("gmres")
        || lower.contains("arnoldi")
        || lower.contains("basis")
}

fn classify_solver_error(err: &CoreError) -> &'static str {
    match err {
        CoreError::LinearSolve(msg) if is_gmres_exhausted_msg(msg) => "GMRES_EXHAUSTED",
        _ => "SOLVER_ERROR_OTHER",
    }
}

fn emit_progress(payload: &Value) {
    let line = format!("PROGRESS {payload}\n");
    let _ = std::io::stderr().write_all(line.as_bytes());
}

fn write_json_file(path: &str, value: &Value) -> std::io::Result<()> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    text.push('\n');
    fs::write(path, text)
}

fn load_ref_endpoint(path: &str, expected_n: usize) -> Result<Option<Vec<f64>>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("failed to read --ref-endpoint-in {path}: {e}"))?;
    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse --ref-endpoint-in {path}: {e}"))?;
    if let Some(state) = val.get("terminal_state").and_then(Value::as_str)
        && state != "COMPLETE_OK"
    {
        return Ok(None);
    }
    let arr = if let Some(a) = val.as_array() {
        a
    } else if let Some(a) = val.get("y").and_then(Value::as_array) {
        a
    } else {
        return Err(format!(
            "--ref-endpoint-in {path} must be a JSON array or object with array field 'y'"
        ));
    };
    if arr.len() != expected_n {
        return Err(format!(
            "--ref-endpoint-in {path} length {} does not match n={expected_n}",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(expected_n);
    for (idx, item) in arr.iter().enumerate() {
        let x = item
            .as_f64()
            .ok_or_else(|| format!("--ref-endpoint-in {path} element {idx} is not a finite f64"))?;
        out.push(x);
    }
    Ok(Some(out))
}

struct CliArgs {
    n: usize,
    arm: String,
    ref_endpoint_in: Option<String>,
    endpoint_out: Option<String>,
    progress_interval_ms: u64,
    out_path: Option<String>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut n = None;
    let mut arm = None;
    let mut ref_endpoint_in = None;
    let mut endpoint_out = None;
    let mut progress_interval_ms = 1000_u64;
    let mut out_path = None;

    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let val = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--n" => n = Some(val.parse().map_err(|e| format!("bad --n: {e}"))?),
            "--arm" => arm = Some(val),
            "--ref-endpoint-in" => ref_endpoint_in = Some(val),
            "--endpoint-out" => endpoint_out = Some(val),
            "--progress-interval-ms" => {
                progress_interval_ms = val
                    .parse()
                    .map_err(|e| format!("bad --progress-interval-ms: {e}"))?;
            }
            "--out" => out_path = Some(val),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    Ok(CliArgs {
        n: n.ok_or_else(|| "--n is required".to_string())?,
        arm: arm.ok_or_else(|| "--arm is required".to_string())?,
        ref_endpoint_in,
        endpoint_out,
        progress_interval_ms,
        out_path,
    })
}

fn resolve_arm(arm: &str) -> Result<(LinearBackend, usize), String> {
    match arm {
        "dense" => Ok((LinearBackend::Dense, 1)),
        "mf_independent_seq" => Ok((indep(1e-9, 1e-300), 1)),
        "mf_independent_par6" => Ok((indep(1e-9, 1e-300), 6)),
        "mf_independent_r10_seq" => Ok((indep_r(10, 1e-9, 1e-300), 1)),
        "mf_independent_r10_par6" => Ok((indep_r(10, 1e-9, 1e-300), 6)),
        "mf_block" => Ok((block(1e-9, 1e-300), 1)),
        _ => Err(format!("unknown --arm: {arm}")),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = parse_args().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let (backend, threads) = resolve_arm(&cli.arm)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let ref_endpoint = match cli.ref_endpoint_in.as_deref() {
        Some(path) => load_ref_endpoint(path, cli.n)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?,
        None => None,
    };

    let (problem, y0) = fisher(cli.n);
    let tols = Tolerances {
        atol: TOL * 1e-4,
        rtol: TOL,
    };

    let clock = Instant::now();
    let mut sw = WorkCounters::default();
    let bound = ppsw1::jacobian_norm_bound(&problem, 0.0, &y0, &mut sw).unwrap();
    let h0 = ppsw1::select_h0(bound, T_END / 100.0).unwrap();
    let starter_start = Instant::now();
    let s0 = start_with_policy(&problem, 0.0, &y0, h0, StarterPolicy::default(), &mut sw).unwrap();
    let starter_seconds = starter_start.elapsed().as_secs_f64();
    let setup_seconds = clock.elapsed().as_secs_f64();

    let mut sess = Session::new(
        &problem,
        s0,
        Config::default(),
        ParallelExecution::rayon(threads).unwrap(),
    )
    .unwrap()
    .with_linear_backend(backend)
    .unwrap();

    let mut h = h0;
    let mut status = "ok".to_string();
    let mut solver_err_class: Option<&'static str> = None;
    let mut solver_err_detail: Option<String> = None;
    let mut attempts: usize = 0;
    let mut accepted_decisions: usize = 0;
    let mut rejected_decisions: usize = 0;
    let mut min_hh = f64::INFINITY;
    let mut max_hh = 0.0_f64;
    let mut last_hh = h0;
    let mut stagnation_t_plus_hh_eq_t: usize = 0;
    let mut last_report = Instant::now();

    emit_progress(&json!({
        "phase": "after_startup",
        "n": cli.n,
        "arm": cli.arm,
        "threads": threads,
        "bound": bound,
        "h0": h0,
        "t": sess.state().t,
        "elapsed_seconds": clock.elapsed().as_secs_f64(),
        "setup_seconds": setup_seconds,
        "starter_seconds": starter_seconds,
        "attempts": attempts,
        "accepted_decisions": accepted_decisions,
        "rejected_decisions": rejected_decisions,
        "stagnation_t_plus_hh_eq_t": stagnation_t_plus_hh_eq_t,
        "startup": work_json(&sw),
    }));

    while sess.state().t < T_END {
        let t_before = sess.state().t;
        let hh = h.min(T_END - t_before);
        last_hh = hh;
        min_hh = min_hh.min(hh);
        max_hh = max_hh.max(hh);
        if t_before + hh == t_before {
            stagnation_t_plus_hh_eq_t += 1;
        }
        attempts += 1;
        match sess.try_step(hh, &tols) {
            Ok(Decision::Accepted { next_ratio, .. }) => {
                accepted_decisions += 1;
                h = hh * next_ratio;
            }
            Ok(Decision::Rejected { next_ratio, .. }) => {
                rejected_decisions += 1;
                h = hh * next_ratio;
            }
            Err(e) => {
                status = format!("t={:.4e}: {e:?}", sess.state().t);
                solver_err_class = Some(classify_solver_error(&e));
                solver_err_detail = Some(format!("{e:?}"));
                break;
            }
        }
        if last_report.elapsed().as_millis() >= u128::from(cli.progress_interval_ms) {
            let c = sess.counters();
            emit_progress(&json!({
                "phase": "loop",
                "n": cli.n,
                "arm": cli.arm,
                "elapsed_seconds": clock.elapsed().as_secs_f64(),
                "attempts": attempts,
                "t": sess.state().t,
                "last_hh": last_hh,
                "min_hh": min_hh,
                "max_hh": max_hh,
                "accepted_decisions": accepted_decisions,
                "rejected_decisions": rejected_decisions,
                "stagnation_t_plus_hh_eq_t": stagnation_t_plus_hh_eq_t,
                "linear_solves": c.linear_solves,
                "linear_iterations": c.linear_iterations,
                "jvp_calls": c.jvp_calls,
                "lu": c.direct_factorizations,
            }));
            last_report = Instant::now();
        }
    }

    let seconds = clock.elapsed().as_secs_f64();
    let counters = sess.counters();
    let t_reached = sess.state().t;
    let reached_t_end = t_reached >= T_END;
    let terminal_state = if stagnation_t_plus_hh_eq_t > 0 {
        "NUMERICAL_STAGNATION"
    } else if reached_t_end && status == "ok" {
        "COMPLETE_OK"
    } else {
        solver_err_class.unwrap_or("SOLVER_ERROR_OTHER")
    };
    let solver_target_time_success = terminal_state == "COMPLETE_OK";

    let y_end = &sess.state().y[5];
    let y_l2 = y_end.iter().map(|v| v * v).sum::<f64>().sqrt();
    let y_max_abs = y_end.iter().fold(0.0_f64, |acc, v| acc.max(v.abs()));

    let endpoint_written_path = if let Some(path) = cli.endpoint_out.as_deref()
        && solver_target_time_success
    {
        let ep = json!({
            "schema": "vigilode.c5-endpoint-ref.v1",
            "n": cli.n,
            "arm": cli.arm,
            "t_end": T_END,
            "tol": TOL,
            "terminal_state": terminal_state,
            "y": y_end,
        });
        write_json_file(path, &ep)?;
        Some(path.to_string())
    } else {
        None
    };

    let endpoint_wrms_diff_vs_dense_in_tol_units = if !solver_target_time_success {
        None
    } else if let Some(ref_y) = ref_endpoint.as_deref() {
        Some(wrms_diff(y_end, ref_y, TOL))
    } else if cli.arm == "dense" {
        Some(wrms_diff(y_end, y_end, TOL))
    } else {
        None
    };

    emit_progress(&json!({
        "phase": "terminal",
        "n": cli.n,
        "arm": cli.arm,
        "terminal_state": terminal_state,
        "elapsed_seconds": seconds,
        "attempts": attempts,
        "t": t_reached,
        "last_hh": last_hh,
        "min_hh": if min_hh.is_finite() { json!(min_hh) } else { Value::Null },
        "max_hh": max_hh,
        "accepted_decisions": accepted_decisions,
        "rejected_decisions": rejected_decisions,
        "stagnation_t_plus_hh_eq_t": stagnation_t_plus_hh_eq_t,
        "linear_solves": counters.linear_solves,
        "linear_iterations": counters.linear_iterations,
        "jvp_calls": counters.jvp_calls,
        "lu": counters.direct_factorizations,
    }));

    let stored_f64_model = if cli.arm == "dense" {
        3 * cli.n * cli.n
    } else {
        6 * 61 * cli.n
    };

    let receipt = json!({
        "schema": "vigilode.c5-profiled-sharded-runner.v1",
        "source_contract": "crates/rodas5p-integrators/tests/ppsw1_linear_backend_contracts.rs::c5_measured_crossover_paired_interleaved",
        "unmodified_solver_semantics": true,
        "unmodified_step_loop": true,
        "n": cli.n,
        "arm": cli.arm,
        "threads": threads,
        "t_end": T_END,
        "tol": TOL,
        "atol": TOL * 1e-4,
        "rtol": TOL,
        "terminal_state": terminal_state,
        "status": status,
        "error_detail": solver_err_detail,
        "original_c5_outer_exit_would_be_zero": true,
        "reached_t_end": reached_t_end,
        "solver_target_time_success": solver_target_time_success,
        "t_reached": t_reached,
        "h0": h0,
        "jacobian_norm_bound": bound,
        "attempts": attempts,
        "accepted_decisions": accepted_decisions,
        "rejected_decisions": rejected_decisions,
        "min_hh": if min_hh.is_finite() { json!(min_hh) } else { Value::Null },
        "max_hh": max_hh,
        "last_hh": last_hh,
        "stagnation_t_plus_hh_eq_t": stagnation_t_plus_hh_eq_t,
        "seconds": seconds,
        "setup_seconds": setup_seconds,
        "starter_seconds": starter_seconds,
        "endpoint_wrms_diff_vs_dense_in_tol_units": endpoint_wrms_diff_vs_dense_in_tol_units,
        "endpoint_ref_used": cli.ref_endpoint_in,
        "endpoint_written_path": endpoint_written_path,
        "y_end_l2": y_l2,
        "y_end_max_abs": y_max_abs,
        "stored_f64_model": stored_f64_model,
        "startup": work_json(&sw),
        "steps": work_json(&counters),
    });

    println!("RUNNER_RESULT {receipt}");
    if let Some(path) = cli.out_path.as_deref() {
        write_json_file(path, &receipt)?;
    }
    Ok(())
}
