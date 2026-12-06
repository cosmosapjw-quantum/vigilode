//! Bounded single-arm runtime localization probe for
//! `ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`.
//!
//! Preserves exact `fisher(n)` IVP definition, `start_with_policy`, `Session`,
//! `LinearBackend`, `Tolerances`, and step-acceptance semantics while emitting
//! outer progress heartbeats (time reached, attempts, accepted/rejected steps,
//! step-size bounds, `t + hh == t` stagnation count, Krylov/linear work) so an
//! OS subprocess timeout captures the exact empirical runtime locus.

use rodas5p_core::{DenseMatrix, WorkCounters};
use rodas5p_integrators::ppsw1::linear_backend::{
    LinearBackend, MatrixFreeConfig, StarterPolicy, start_with_policy,
};
use rodas5p_integrators::ppsw1::{self, Config, Decision, Session, Tolerances};
use rodas5p_integrators::{OdeProblem, ParallelExecution};
use rodas5p_krylov::{BlockGmresConfig, GmresConfig};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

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

struct CliArgs {
    n: usize,
    arm: String,
    reps: usize,
    t_end: f64,
    tol: f64,
    max_attempts: Option<usize>,
    progress_interval_ms: u64,
    out_path: Option<String>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut n = None;
    let mut arm = None;
    let mut reps = 1_usize;
    let mut t_end = 1.0_f64;
    let mut tol = 1e-6_f64;
    let mut max_attempts = None;
    let mut progress_interval_ms = 500_u64;
    let mut out_path = None;

    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let val = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--n" => n = Some(val.parse().map_err(|e| format!("bad --n: {e}"))?),
            "--arm" => arm = Some(val),
            "--reps" => reps = val.parse().map_err(|e| format!("bad --reps: {e}"))?,
            "--t-end" => t_end = val.parse().map_err(|e| format!("bad --t-end: {e}"))?,
            "--tol" => tol = val.parse().map_err(|e| format!("bad --tol: {e}"))?,
            "--max-attempts" => {
                max_attempts = Some(
                    val.parse()
                        .map_err(|e| format!("bad --max-attempts: {e}"))?,
                )
            }
            "--progress-interval-ms" => {
                progress_interval_ms = val
                    .parse()
                    .map_err(|e| format!("bad --progress-interval-ms: {e}"))?
            }
            "--out" => out_path = Some(val),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    Ok(CliArgs {
        n: n.ok_or_else(|| "--n is required".to_string())?,
        arm: arm.ok_or_else(|| "--arm is required".to_string())?,
        reps,
        t_end,
        tol,
        max_attempts,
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
    let (problem, y0) = fisher(cli.n);
    let tols = Tolerances {
        atol: cli.tol * 1e-4,
        rtol: cli.tol,
    };

    let mut rep_records = Vec::with_capacity(cli.reps);

    for rep in 0..cli.reps {
        let rep_start = Instant::now();
        let mut sw = WorkCounters::default();
        let bound_start = Instant::now();
        let bound = ppsw1::jacobian_norm_bound(&problem, 0.0, &y0, &mut sw).unwrap();
        let h0 = ppsw1::select_h0(bound, cli.t_end / 100.0).unwrap();
        let starter_start = Instant::now();
        let s0 =
            start_with_policy(&problem, 0.0, &y0, h0, StarterPolicy::default(), &mut sw).unwrap();
        let starter_seconds = starter_start.elapsed().as_secs_f64();
        let setup_seconds = bound_start.elapsed().as_secs_f64();

        let mut sess = Session::new(
            &problem,
            s0,
            Config::default(),
            ParallelExecution::rayon(threads).unwrap(),
        )
        .unwrap()
        .with_linear_backend(backend.clone())
        .unwrap();

        let mut h = h0;
        let mut status = "ok".to_string();
        let mut attempts: usize = 0;
        let mut accepted_decisions: usize = 0;
        let mut rejected_decisions: usize = 0;
        let mut min_hh = f64::INFINITY;
        let mut max_hh = 0.0_f64;
        let mut last_hh = h0;
        let mut stagnation_t_plus_hh_eq_t: usize = 0;
        let mut last_report = Instant::now();

        let _ = writeln!(
            std::io::stderr(),
            "PROGRESS {}",
            json!({
                "phase": "after_startup",
                "n": cli.n,
                "arm": cli.arm,
                "threads": threads,
                "rep": rep,
                "bound": bound,
                "h0": h0,
                "t_after_start": sess.state().t,
                "setup_seconds": setup_seconds,
                "starter_seconds": starter_seconds,
                "startup": work_json(&sw),
            })
        );

        while sess.state().t < cli.t_end {
            if let Some(cap) = cli.max_attempts
                && attempts >= cap
            {
                status = format!("diagnostic_max_attempts_reached:{cap}");
                break;
            }
            let t_before = sess.state().t;
            let hh = h.min(cli.t_end - t_before);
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
                    break;
                }
            }
            if last_report.elapsed().as_millis() as u64 >= cli.progress_interval_ms {
                let c = sess.counters();
                let _ = writeln!(
                    std::io::stderr(),
                    "PROGRESS {}",
                    json!({
                        "phase": "loop",
                        "n": cli.n,
                        "arm": cli.arm,
                        "rep": rep,
                        "elapsed_seconds": rep_start.elapsed().as_secs_f64(),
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
                    })
                );
                last_report = Instant::now();
            }
        }

        let total_seconds = rep_start.elapsed().as_secs_f64();
        let counters = sess.counters();
        let y_end = &sess.state().y[5];
        let y_l2 = y_end.iter().map(|v| v * v).sum::<f64>().sqrt();
        let y_max_abs = y_end.iter().fold(0.0_f64, |acc, v| acc.max(v.abs()));
        let rec = json!({
            "rep": rep,
            "status": status,
            "t_reached": sess.state().t,
            "t_end": cli.t_end,
            "reached_t_end": sess.state().t >= cli.t_end,
            "h0": h0,
            "jacobian_norm_bound": bound,
            "attempts": attempts,
            "accepted_decisions": accepted_decisions,
            "rejected_decisions": rejected_decisions,
            "min_hh": if min_hh.is_finite() { json!(min_hh) } else { Value::Null },
            "max_hh": max_hh,
            "last_hh": last_hh,
            "stagnation_t_plus_hh_eq_t": stagnation_t_plus_hh_eq_t,
            "setup_seconds": setup_seconds,
            "starter_seconds": starter_seconds,
            "total_seconds": total_seconds,
            "y_end_l2": y_l2,
            "y_end_max_abs": y_max_abs,
            "startup": work_json(&sw),
            "steps": work_json(&counters),
        });
        rep_records.push(rec);
    }

    let summary = json!({
        "schema": "vigilode.c5-crossover-arm-probe.v1",
        "source_contract": "crates/rodas5p-integrators/tests/ppsw1_linear_backend_contracts.rs::c5_measured_crossover_paired_interleaved",
        "unmodified_solver_semantics": true,
        "unmodified_loop": cli.max_attempts.is_none(),
        "diagnostic_max_attempts": cli.max_attempts,
        "n": cli.n,
        "arm": cli.arm,
        "threads": threads,
        "tol": cli.tol,
        "t_end": cli.t_end,
        "reps": cli.reps,
        "records": rep_records,
    });

    println!("ARM_RESULT {}", summary);
    if let Some(path) = cli.out_path {
        if let Some(parent) = std::path::Path::new(&path).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, serde_json::to_string_pretty(&summary)?)?;
    }
    Ok(())
}
