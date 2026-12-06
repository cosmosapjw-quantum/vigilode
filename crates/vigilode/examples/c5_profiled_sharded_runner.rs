//! Profiled, budget-bounded sharded runner for
//! `ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`.
//!
//! Preserves 100% unmodified `fisher(n)` ODE workload, `start_with_policy`, `Session`,
//! `LinearBackend`, `Tolerances`, arm ordering, and paired interleaved rotation semantics
//! while enforcing outer per-integration and per-dimension wall-clock budgets, classifying
//! six distinct terminal states, separating harness exit `0` from solver `COMPLETE_OK`,
//! and refusing winner timing comparisons whenever either `dense` or a compared arm lacks
//! complete retained trajectories.

#![forbid(unsafe_code)]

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
const NUM_ARMS: usize = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RunMode {
    Preflight,
    Rotated,
}

impl RunMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Preflight => "preflight",
            Self::Rotated => "rotated",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TerminalState {
    CompleteOk,
    GmresExhausted,
    SolverErrorOther,
    NumericalStagnation,
    TimeoutIncomplete,
    ProtocolIncomplete,
}

impl TerminalState {
    fn as_str(self) -> &'static str {
        match self {
            Self::CompleteOk => "COMPLETE_OK",
            Self::GmresExhausted => "GMRES_EXHAUSTED",
            Self::SolverErrorOther => "SOLVER_ERROR_OTHER",
            Self::NumericalStagnation => "NUMERICAL_STAGNATION",
            Self::TimeoutIncomplete => "TIMEOUT_INCOMPLETE",
            Self::ProtocolIncomplete => "PROTOCOL_INCOMPLETE",
        }
    }

    fn all() -> [Self; 6] {
        [
            Self::CompleteOk,
            Self::GmresExhausted,
            Self::SolverErrorOther,
            Self::NumericalStagnation,
            Self::TimeoutIncomplete,
            Self::ProtocolIncomplete,
        ]
    }

    fn is_started(self) -> bool {
        self != Self::ProtocolIncomplete
    }
}

struct CliArgs {
    n: usize,
    mode: RunMode,
    integration_cap_sec: f64,
    dimension_cap_sec: f64,
    warmups: usize,
    retained: usize,
    out_path: Option<String>,
}

struct ArmSpec {
    name: &'static str,
    backend: LinearBackend,
    threads: usize,
}

struct RunLimits {
    t_end: f64,
    tol: f64,
    integration_cap_sec: f64,
    dimension_cap_sec: f64,
}

struct IntegrationRecord {
    rep: usize,
    rotation_slot: usize,
    is_warmup: bool,
    arm: &'static str,
    threads: usize,
    terminal_state: TerminalState,
    reached_t_end: bool,
    t_reached: Option<f64>,
    wall_seconds: f64,
    attempts: usize,
    accepted: usize,
    rejected: usize,
    stagnation_events: usize,
    error_message: Option<String>,
    startup_work: WorkCounters,
    step_work: WorkCounters,
}

struct IntegrationOutcome {
    record: IntegrationRecord,
    endpoint_y: Option<Vec<f64>>,
    dim_budget_hit: bool,
}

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

fn build_arms() -> [ArmSpec; NUM_ARMS] {
    [
        ArmSpec {
            name: "dense",
            backend: LinearBackend::Dense,
            threads: 1,
        },
        ArmSpec {
            name: "mf_independent_seq",
            backend: indep(1e-9, 1e-300),
            threads: 1,
        },
        ArmSpec {
            name: "mf_independent_par6",
            backend: indep(1e-9, 1e-300),
            threads: 6,
        },
        ArmSpec {
            name: "mf_independent_r10_seq",
            backend: indep_r(10, 1e-9, 1e-300),
            threads: 1,
        },
        ArmSpec {
            name: "mf_independent_r10_par6",
            backend: indep_r(10, 1e-9, 1e-300),
            threads: 6,
        },
        ArmSpec {
            name: "mf_block",
            backend: block(1e-9, 1e-300),
            threads: 1,
        },
    ]
}

fn fisher(n: usize) -> (OdeProblem, Vec<f64>) {
    let dx = 1.0 / (n as f64 + 1.0);
    let inv = 1.0 / (dx * dx);
    let problem = OdeProblem::new(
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
    .expect("fisher OdeProblem construction failed");
    let y0 = (0..n)
        .map(|i| (std::f64::consts::PI * (i as f64 + 1.0) * dx).sin())
        .collect();
    (problem, y0)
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

fn finite_opt_json(value: Option<f64>) -> Value {
    match value {
        Some(v) if v.is_finite() => json!(v),
        _ => Value::Null,
    }
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        Some(0.5 * (sorted[mid - 1] + sorted[mid]))
    } else {
        Some(sorted[mid])
    }
}

fn classify_solver_error(msg: &str) -> TerminalState {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("gmres") && lower.contains("exhausted") {
        TerminalState::GmresExhausted
    } else {
        TerminalState::SolverErrorOther
    }
}

fn state_counts_json(counts: &[usize; 6]) -> Value {
    let mut map = serde_json::Map::with_capacity(6);
    for (idx, state) in TerminalState::all().iter().enumerate() {
        map.insert(state.as_str().to_string(), json!(counts[idx]));
    }
    Value::Object(map)
}

fn state_index(state: TerminalState) -> usize {
    match state {
        TerminalState::CompleteOk => 0,
        TerminalState::GmresExhausted => 1,
        TerminalState::SolverErrorOther => 2,
        TerminalState::NumericalStagnation => 3,
        TerminalState::TimeoutIncomplete => 4,
        TerminalState::ProtocolIncomplete => 5,
    }
}

fn record_to_json(rec: &IntegrationRecord) -> Value {
    json!({
        "rep": rec.rep,
        "rotation_slot": rec.rotation_slot,
        "is_warmup": rec.is_warmup,
        "arm": rec.arm,
        "threads": rec.threads,
        "terminal_state": rec.terminal_state.as_str(),
        "reached_t_end": rec.reached_t_end,
        "t_reached": finite_opt_json(rec.t_reached),
        "wall_seconds": rec.wall_seconds,
        "attempts": rec.attempts,
        "accepted": rec.accepted,
        "rejected": rec.rejected,
        "stagnation_events": rec.stagnation_events,
        "error_message": rec.error_message,
        "startup_work": work_json(&rec.startup_work),
        "step_work": work_json(&rec.step_work),
    })
}

fn protocol_incomplete_record(
    rep: usize,
    rotation_slot: usize,
    is_warmup: bool,
    arm: &ArmSpec,
) -> IntegrationRecord {
    IntegrationRecord {
        rep,
        rotation_slot,
        is_warmup,
        arm: arm.name,
        threads: arm.threads,
        terminal_state: TerminalState::ProtocolIncomplete,
        reached_t_end: false,
        t_reached: None,
        wall_seconds: 0.0,
        attempts: 0,
        accepted: 0,
        rejected: 0,
        stagnation_events: 0,
        error_message: Some("dimension budget exhausted before slot start".to_string()),
        startup_work: WorkCounters::default(),
        step_work: WorkCounters::default(),
    }
}

fn init_session<'a>(
    problem: &'a OdeProblem,
    y0: &[f64],
    arm: &ArmSpec,
    t_end: f64,
    sw: &mut WorkCounters,
) -> Result<(f64, Session<'a>), CoreError> {
    let bound = ppsw1::jacobian_norm_bound(problem, 0.0, y0, sw)?;
    let h0 = ppsw1::select_h0(bound, t_end / 100.0)?;
    let s0 = start_with_policy(problem, 0.0, y0, h0, StarterPolicy::default(), sw)?;
    let exec = ParallelExecution::rayon(arm.threads)?;
    let sess = Session::new(problem, s0, Config::default(), exec)?
        .with_linear_backend(arm.backend.clone())?;
    Ok((h0, sess))
}

fn run_one_integration(
    problem: &OdeProblem,
    y0: &[f64],
    arm: &ArmSpec,
    limits: &RunLimits,
    dim_clock: &Instant,
    slot_meta: (usize, usize, bool),
) -> IntegrationOutcome {
    let (rep, rotation_slot, is_warmup) = slot_meta;
    let integration_clock = Instant::now();
    let mut sw = WorkCounters::default();

    let (h0, mut sess) = match init_session(problem, y0, arm, limits.t_end, &mut sw) {
        Ok(pair) => pair,
        Err(e) => {
            let msg = format!("{e:?}");
            let terminal_state = classify_solver_error(&msg);
            let wall_seconds = integration_clock.elapsed().as_secs_f64();
            return IntegrationOutcome {
                record: IntegrationRecord {
                    rep,
                    rotation_slot,
                    is_warmup,
                    arm: arm.name,
                    threads: arm.threads,
                    terminal_state,
                    reached_t_end: false,
                    t_reached: None,
                    wall_seconds,
                    attempts: 0,
                    accepted: 0,
                    rejected: 0,
                    stagnation_events: 0,
                    error_message: Some(format!("startup failed: {msg}")),
                    startup_work: sw,
                    step_work: WorkCounters::default(),
                },
                endpoint_y: None,
                dim_budget_hit: false,
            };
        }
    };

    let tols = Tolerances {
        atol: limits.tol * 1e-4,
        rtol: limits.tol,
    };

    let mut h = h0;
    let mut terminal_state = TerminalState::CompleteOk;
    let mut error_message: Option<String> = None;
    let mut attempts: usize = 0;
    let mut accepted: usize = 0;
    let mut rejected: usize = 0;
    let mut stagnation_events: usize = 0;
    let mut dim_budget_hit = false;

    while sess.state().t < limits.t_end {
        let t = sess.state().t;
        let hh = h.min(limits.t_end - t);
        if !hh.is_finite() {
            terminal_state = TerminalState::SolverErrorOther;
            error_message = Some(format!("non-finite step size hh={hh:?} at t={t:.4e}"));
            break;
        }
        if hh <= 0.0 || t + hh == t {
            stagnation_events += 1;
            terminal_state = TerminalState::NumericalStagnation;
            error_message = Some(format!(
                "step size stagnation hh={hh:.4e} at t={t:.16e} (t + hh == t)"
            ));
            break;
        }
        let integ_elapsed = integration_clock.elapsed().as_secs_f64();
        let dim_elapsed = dim_clock.elapsed().as_secs_f64();
        if integ_elapsed >= limits.integration_cap_sec || dim_elapsed >= limits.dimension_cap_sec {
            terminal_state = TerminalState::TimeoutIncomplete;
            if dim_elapsed >= limits.dimension_cap_sec {
                dim_budget_hit = true;
                error_message = Some(format!(
                    "dimension cap reached ({dim_elapsed:.3}s >= {:.3}s) at t={t:.4e}",
                    limits.dimension_cap_sec
                ));
            } else {
                error_message = Some(format!(
                    "integration cap reached ({integ_elapsed:.3}s >= {:.3}s) at t={t:.4e}",
                    limits.integration_cap_sec
                ));
            }
            break;
        }

        attempts += 1;
        match sess.try_step(hh, &tols) {
            Ok(Decision::Accepted { next_ratio, .. }) => {
                accepted += 1;
                h = hh * next_ratio;
            }
            Ok(Decision::Rejected { next_ratio, .. }) => {
                rejected += 1;
                h = hh * next_ratio;
            }
            Err(e) => {
                let msg = format!("{e:?}");
                terminal_state = classify_solver_error(&msg);
                error_message = Some(format!("t={:.4e}: {msg}", sess.state().t));
                break;
            }
        }
    }

    let wall_seconds = integration_clock.elapsed().as_secs_f64();
    let t_reached = sess.state().t;
    if terminal_state == TerminalState::CompleteOk
        && (!t_reached.is_finite() || t_reached < limits.t_end)
    {
        terminal_state = TerminalState::SolverErrorOther;
        error_message = Some(format!(
            "integration loop exited before t_end (t_reached={t_reached:?}, t_end={})",
            limits.t_end
        ));
    }

    let reached_t_end = terminal_state == TerminalState::CompleteOk;
    let endpoint_y = if reached_t_end {
        Some(sess.state().y[5].clone())
    } else {
        None
    };

    IntegrationOutcome {
        record: IntegrationRecord {
            rep,
            rotation_slot,
            is_warmup,
            arm: arm.name,
            threads: arm.threads,
            terminal_state,
            reached_t_end,
            t_reached: t_reached.is_finite().then_some(t_reached),
            wall_seconds,
            attempts,
            accepted,
            rejected,
            stagnation_events,
            error_message,
            startup_work: sw,
            step_work: sess.counters(),
        },
        endpoint_y,
        dim_budget_hit,
    }
}

fn parse_args() -> Result<CliArgs, String> {
    let mut n: Option<usize> = None;
    let mut mode: Option<RunMode> = None;
    let mut integration_cap_sec: Option<f64> = None;
    let mut dimension_cap_sec: Option<f64> = None;
    let mut warmups: Option<usize> = None;
    let mut retained: Option<usize> = None;
    let mut out_path: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let val = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--n" => n = Some(val.parse().map_err(|e| format!("bad --n: {e}"))?),
            "--mode" => {
                mode = Some(match val.as_str() {
                    "preflight" => RunMode::Preflight,
                    "rotated" => RunMode::Rotated,
                    _ => return Err(format!("bad --mode (expected preflight|rotated): {val}")),
                });
            }
            "--integration-cap-sec" => {
                integration_cap_sec = Some(
                    val.parse()
                        .map_err(|e| format!("bad --integration-cap-sec: {e}"))?,
                );
            }
            "--dimension-cap-sec" => {
                dimension_cap_sec = Some(
                    val.parse()
                        .map_err(|e| format!("bad --dimension-cap-sec: {e}"))?,
                );
            }
            "--warmups" => {
                warmups = Some(val.parse().map_err(|e| format!("bad --warmups: {e}"))?);
            }
            "--retained" => {
                retained = Some(val.parse().map_err(|e| format!("bad --retained: {e}"))?);
            }
            "--out" => out_path = Some(val),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }

    let n = n.ok_or_else(|| "--n is required".to_string())?;
    if n == 0 {
        return Err("--n must be >= 1".to_string());
    }
    let mode = mode.ok_or_else(|| "--mode is required".to_string())?;
    let integration_cap_sec =
        integration_cap_sec.ok_or_else(|| "--integration-cap-sec is required".to_string())?;
    if !integration_cap_sec.is_finite() || integration_cap_sec <= 0.0 {
        return Err("--integration-cap-sec must be finite and > 0".to_string());
    }
    let dimension_cap_sec =
        dimension_cap_sec.ok_or_else(|| "--dimension-cap-sec is required".to_string())?;
    if !dimension_cap_sec.is_finite() || dimension_cap_sec < 0.0 {
        return Err("--dimension-cap-sec must be finite and >= 0".to_string());
    }

    let (default_warmups, default_retained) = match mode {
        RunMode::Preflight => (0, 1),
        RunMode::Rotated => (2, 7),
    };
    let warmups = warmups.unwrap_or(default_warmups);
    let retained = retained.unwrap_or(default_retained);
    if retained == 0 {
        return Err("--retained must be >= 1".to_string());
    }

    Ok(CliArgs {
        n,
        mode,
        integration_cap_sec,
        dimension_cap_sec,
        warmups,
        retained,
        out_path,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = parse_args().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let dim_clock = Instant::now();
    let (problem, y0) = fisher(cli.n);
    let arms = build_arms();
    let limits = RunLimits {
        t_end: T_END,
        tol: TOL,
        integration_cap_sec: cli.integration_cap_sec,
        dimension_cap_sec: cli.dimension_cap_sec,
    };

    let total_reps = cli.warmups + cli.retained;
    let mut records: Vec<IntegrationRecord> = Vec::with_capacity(total_reps * NUM_ARMS);
    let mut last_complete_retained_y: [Option<Vec<f64>>; NUM_ARMS] = std::array::from_fn(|_| None);
    let mut protocol_budget_exhausted = false;

    for rep in 0..total_reps {
        let is_warmup = rep < cli.warmups;
        for k in 0..NUM_ARMS {
            let arm_idx = (k + rep) % NUM_ARMS;
            let arm = &arms[arm_idx];
            if protocol_budget_exhausted
                || dim_clock.elapsed().as_secs_f64() >= cli.dimension_cap_sec
            {
                protocol_budget_exhausted = true;
                records.push(protocol_incomplete_record(rep, k, is_warmup, arm));
                continue;
            }
            let outcome =
                run_one_integration(&problem, &y0, arm, &limits, &dim_clock, (rep, k, is_warmup));
            if outcome.dim_budget_hit {
                protocol_budget_exhausted = true;
            }
            if !is_warmup && let Some(y_vec) = outcome.endpoint_y {
                last_complete_retained_y[arm_idx] = Some(y_vec);
            }
            let _ = writeln!(
                std::io::stderr(),
                "SLOT n={} mode={} rep={rep}/{total_reps} slot={k} arm={} state={} t={:?} wall={:.4}s",
                cli.n,
                cli.mode.as_str(),
                arm.name,
                outcome.record.terminal_state.as_str(),
                outcome.record.t_reached,
                outcome.record.wall_seconds,
            );
            records.push(outcome.record);
        }
    }

    let elapsed_seconds = dim_clock.elapsed().as_secs_f64();

    let mut all_counts = [[0usize; 6]; NUM_ARMS];
    let mut retained_counts = [[0usize; 6]; NUM_ARMS];
    let mut complete_retained_times: [Vec<f64>; NUM_ARMS] = std::array::from_fn(|_| Vec::new());
    let mut finished_retained_times: [Vec<f64>; NUM_ARMS] = std::array::from_fn(|_| Vec::new());

    for rec in &records {
        let arm_idx = arms
            .iter()
            .position(|a| a.name == rec.arm)
            .expect("record arm matches arm table");
        let s_idx = state_index(rec.terminal_state);
        all_counts[arm_idx][s_idx] += 1;
        if !rec.is_warmup {
            retained_counts[arm_idx][s_idx] += 1;
            if rec.terminal_state == TerminalState::CompleteOk {
                complete_retained_times[arm_idx].push(rec.wall_seconds);
            }
            if rec.terminal_state.is_started() {
                finished_retained_times[arm_idx].push(rec.wall_seconds);
            }
        }
    }

    let dense_complete_count = complete_retained_times[0].len();
    let dense_all_retained_ok = dense_complete_count == cli.retained;
    let dense_median_complete = if dense_all_retained_ok {
        median(&complete_retained_times[0])
    } else {
        None
    };
    let dense_endpoint_y = last_complete_retained_y[0].as_ref();

    let mut arm_summaries: Vec<Value> = Vec::with_capacity(NUM_ARMS);
    let mut best_winner: Option<(&'static str, f64)> = None;

    for (arm_idx, arm) in arms.iter().enumerate() {
        let retained_complete_ok_count = complete_retained_times[arm_idx].len();
        let reached_t_end_all_retained = retained_complete_ok_count == cli.retained;
        let median_seconds_complete_only = if reached_t_end_all_retained {
            median(&complete_retained_times[arm_idx])
        } else {
            None
        };
        let raw_median_seconds_all_finished_diagnostic = median(&finished_retained_times[arm_idx]);

        let comparable_to_dense_for_winner = dense_all_retained_ok && reached_t_end_all_retained;
        let (valid_speedup_vs_dense, winner_comparison_refusal_reason) =
            if comparable_to_dense_for_winner {
                match (dense_median_complete, median_seconds_complete_only) {
                    (Some(d_med), Some(a_med)) if a_med > 0.0 => {
                        if best_winner.is_none_or(|(_, best_med)| a_med < best_med) {
                            best_winner = Some((arm.name, a_med));
                        }
                        (Some(d_med / a_med), None)
                    }
                    _ => (
                        None,
                        Some("non-positive or unavailable complete-trajectory median".to_string()),
                    ),
                }
            } else if !dense_all_retained_ok && (arm_idx == 0 || reached_t_end_all_retained) {
                (
                    None,
                    Some(format!(
                        "dense reference lacks complete retained trajectories ({dense_complete_count}/{} COMPLETE_OK)",
                        cli.retained
                    )),
                )
            } else if !dense_all_retained_ok {
                (
                    None,
                    Some(format!(
                        "both dense reference ({dense_complete_count}/{} COMPLETE_OK) and arm {} ({retained_complete_ok_count}/{} COMPLETE_OK) lack complete retained trajectories",
                        cli.retained, arm.name, cli.retained
                    )),
                )
            } else {
                (
                    None,
                    Some(format!(
                        "arm {} lacks complete retained trajectories ({retained_complete_ok_count}/{} COMPLETE_OK; incomplete/failed runs cannot be compared on wall-clock speed)",
                        arm.name, cli.retained
                    )),
                )
            };

        let endpoint_wrms_diff_vs_dense =
            match (dense_endpoint_y, last_complete_retained_y[arm_idx].as_ref()) {
                (Some(dy), Some(ay)) => Some(wrms_diff(ay, dy, TOL)),
                _ => None,
            };

        let stored_f64_model = if arm.name == "dense" {
            3 * cli.n * cli.n
        } else {
            6 * 61 * cli.n
        };

        arm_summaries.push(json!({
            "arm_index": arm_idx,
            "arm": arm.name,
            "threads": arm.threads,
            "retained_target": cli.retained,
            "terminal_state_counts": state_counts_json(&all_counts[arm_idx]),
            "retained_terminal_state_counts": state_counts_json(&retained_counts[arm_idx]),
            "retained_complete_ok_count": retained_complete_ok_count,
            "reached_t_end_all_retained": reached_t_end_all_retained,
            "median_seconds_complete_only": finite_opt_json(median_seconds_complete_only),
            "raw_median_seconds_all_finished_diagnostic": finite_opt_json(raw_median_seconds_all_finished_diagnostic),
            "raw_median_diagnostic_warning": "DIAGNOSTIC_ONLY_NEVER_USE_FOR_WINNER_COMPARISON",
            "comparable_to_dense_for_winner": comparable_to_dense_for_winner,
            "valid_speedup_vs_dense": finite_opt_json(valid_speedup_vs_dense),
            "winner_comparison_refusal_reason": winner_comparison_refusal_reason,
            "endpoint_wrms_diff_vs_dense_in_tol_units": finite_opt_json(endpoint_wrms_diff_vs_dense),
            "stored_f64_model": stored_f64_model,
        }));
    }

    let any_incomplete_slot = records.iter().any(|r| {
        matches!(
            r.terminal_state,
            TerminalState::TimeoutIncomplete | TerminalState::ProtocolIncomplete
        )
    });
    let all_arms_all_retained_complete_ok = complete_retained_times
        .iter()
        .all(|times| times.len() == cli.retained);

    let invocation_status = if protocol_budget_exhausted || any_incomplete_slot {
        "INCOMPLETE"
    } else if all_arms_all_retained_complete_ok {
        "PROTOCOL_COMPLETE_ALL_ARMS_OK"
    } else {
        "PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES"
    };

    let output = json!({
        "schema": "vigilode.c5-profiled-sharded-runner.v1",
        "source_contract": "crates/rodas5p-integrators/tests/ppsw1_linear_backend_contracts.rs::c5_measured_crossover_paired_interleaved",
        "unmodified_solver_semantics": true,
        "runner_process_exit_code": 0,
        "runner_exit_zero_does_not_imply_solver_ok": true,
        "n": cli.n,
        "mode": cli.mode.as_str(),
        "t_end": T_END,
        "tol": TOL,
        "atol": TOL * 1e-4,
        "warmups": cli.warmups,
        "retained": cli.retained,
        "total_reps_per_arm": total_reps,
        "total_scheduled_slots": total_reps * NUM_ARMS,
        "integration_cap_sec": cli.integration_cap_sec,
        "dimension_cap_sec": cli.dimension_cap_sec,
        "elapsed_seconds": elapsed_seconds,
        "protocol_budget_exhausted": protocol_budget_exhausted,
        "all_arms_all_retained_complete_ok": all_arms_all_retained_complete_ok,
        "invocation_status": invocation_status,
        "winner_arm_among_comparable_complete_only": best_winner.map(|(name, _)| name),
        "arm_summaries": arm_summaries,
        "records": records.iter().map(record_to_json).collect::<Vec<_>>(),
    });

    if let Some(path) = cli.out_path {
        if let Some(parent) = Path::new(&path).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        fs::write(
            &path,
            format!("{}\n", serde_json::to_string_pretty(&output)?),
        )?;
        println!(
            "C5_RUNNER_SUMMARY {}",
            json!({
                "n": cli.n,
                "mode": cli.mode.as_str(),
                "invocation_status": invocation_status,
                "protocol_budget_exhausted": protocol_budget_exhausted,
                "all_arms_all_retained_complete_ok": all_arms_all_retained_complete_ok,
                "elapsed_seconds": elapsed_seconds,
                "out_path": path,
            })
        );
    } else {
        println!("{}", serde_json::to_string_pretty(&output)?);
    }

    Ok(())
}
