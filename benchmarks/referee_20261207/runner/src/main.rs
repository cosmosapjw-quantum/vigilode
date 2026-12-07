//! Follow-up arms on the frozen VIGILODE-ADV-BENCH-20261206 cases.
//!
//! The frozen runner (`benchmarks/adversarial_v03_exp2/rust_runner`) is read as a library
//! for its models and fixtures and is not modified. This binary adds candidate arms of the
//! referee loop of 2026-12-07 and reruns frozen arms in the same process for a like-for-like
//! baseline. Timing protocol of the frozen runner: `warmups` untimed solves, `repeats` timed
//! solves, the median; the problem is built inside the timed region, as there.
//!
//! Usage:
//!   referee_bench --fixtures F [--references R] [--warmups 2] [--repeats 7] [--states]
//!                 CASE:ARM:RTOL ...
//!
//! Arms:
//!   frozen:<arm>        the frozen runner's own arm (its record, its counter mapping)
//!   mass_protected      Rodas5p::solve on the mass problem (sequential driver)
//!   mass_fast           VigilODE::solve_mass_fast (fast client driver, MassDenseLuClient)
//!   mass_fast_off       as mass_fast with InteriorError::Off
//!   sparse_dense        Rodas5p::solve_prepared_sparse with dense output on the case grid
//!   sparse_endpoint     VigilODE::solve_sparse (endpoint; the frozen sparse arm's call)
//!   mf_shipped | mf_tested | mf_doubling
//!                       VigilODE::solve_matrix_free with the named stage-solve policy
//!   dense | dense_off   Rodas5p::solve with a dense Jacobian (regression probes)
//!   sparse_dense_api    VigilODE::solve_sparse_dense (the frontend entry of RL-C5)
//!   banded_hoisted      cases C1/C2 only: the frozen banded arm's route on a model that
//!                       computes the grid coefficients once, as the Julia and Fortran
//!                       runners do, instead of in every right-hand side (audit RL-A3)
//!   mfc=<factor>        VigilODE::solve_matrix_free_coupled: column-tested policy, inner
//!                       tolerance factor * rtol, reassociated Krylov kernels (RL-C6/C7)
//!   mfc_strict=<factor> the same with the strict-order kernels
//!   mf_lin=<rtol>       the matrix-free driver with the column-tested policy and the inner
//!                       relative tolerance <rtol> instead of the routed 1e-10 (experiment
//!                       RL-T5: how tight must the stage solves be?)
//!
//! One JSON object per job on stdout. `rel_error` is the frozen campaign's metric
//! (`max |u - u_ref| / max(1, max |u|, max |u_ref|)` over the case grid) when the arm
//! returns the full grid, `endpoint_rel_error` the same on the last state.

use std::sync::Arc;
use std::time::Instant;

use adv_runner::models::{CaseSpec, FixtureFile, PhysModel};
use rodas5p_integrators::stage_clients::SparseLuStageClient;
use rodas5p_integrators::stage_clients::assembly::SparsityPattern as ClientPattern;
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, RoutingOptions,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use serde_json::{Value, json};
use vigilode::coloring::SparsityPattern;
use vigilode::{
    Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p, Solution, SolveError,
    SparseLuPath, VigilODE,
};

fn with_time(model: &Arc<PhysModel>, mut p: Problem) -> Problem {
    if model.autonomous {
        p = p.autonomous();
    } else {
        let m = Arc::clone(model);
        p = p.time_derivative(move |t, y, out| {
            m.df_dt(t, y, out);
            Ok(())
        });
    }
    p
}

fn base(model: &Arc<PhysModel>) -> Problem {
    let m = Arc::clone(model);
    Problem::new(model.n, move |t, y, dy| {
        m.rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    })
}

fn problem_dense(model: &Arc<PhysModel>, mass: bool) -> Problem {
    let m = Arc::clone(model);
    let mut p = base(model).jacobian(Jacobian::dense(move |t, y, jac| {
        m.jac_dense_row_major(t, y, jac);
        Ok(())
    }));
    if mass && let Some(matrix) = model.mass_matrix() {
        p = p.mass(matrix);
    }
    with_time(model, p)
}

fn problem_jvp(model: &Arc<PhysModel>) -> Problem {
    let m = Arc::clone(model);
    let p = base(model).jacobian(Jacobian::jvp(move |t, y, v, out| {
        m.jvp(t, y, v, out);
        Ok(())
    }));
    with_time(model, p)
}

fn problem_sparse(model: &Arc<PhysModel>) -> Result<Problem, String> {
    let rows = model.sparsity_rows();
    let pattern = SparsityPattern::from_rows(model.n, &rows).map_err(|e| e.to_string())?;
    let m = Arc::clone(model);
    let p = base(model).jacobian(Jacobian::sparse_jvp(pattern, move |t, y, v, out| {
        m.jvp(t, y, v, out);
        Ok(())
    }));
    Ok(with_time(model, p))
}

/// Cases C1/C2 with the grid coefficients computed once. The expressions are the frozen
/// model's (`models.rs`, `rhs` and `jac_entries`), term for term, so the values and the step
/// sequence are the frozen arm's; only where `sin` and `cos` are evaluated differs.
fn problem_c12_hoisted(model: &Arc<PhysModel>) -> Result<Problem, String> {
    use std::f64::consts::PI;
    if !model.id.starts_with("C1_imex6") && !model.id.starts_with("C2_imex6") {
        return Err(format!(
            "banded_hoisted is defined for C1/C2, not {}",
            model.id
        ));
    }
    let n = model.n;
    let dx = 1.0 / (n as f64 + 1.0);
    let inv_dx2 = 1.0 / (dx * dx);
    let inv_2dx = 0.5 / dx;
    let coefficients: Arc<Vec<(f64, f64, f64)>> = Arc::new(
        (0..n)
            .map(|i| {
                let xi = (i as f64 + 1.0) * dx;
                (
                    0.02 + 0.08 * (PI * (xi + 0.5 * dx)).sin().powi(2),
                    0.02 + 0.08 * (PI * (xi - 0.5 * dx)).sin().powi(2),
                    0.5 * (2.0 * PI * xi).cos(),
                )
            })
            .collect(),
    );
    let (c1, c2) = (Arc::clone(&coefficients), coefficients);
    Ok(Problem::new(n, move |_, y, dy| {
        for i in 0..n {
            let (dp, dm, ai) = c1[i];
            let ul = if i > 0 { y[i - 1] } else { 0.0 };
            let ur = if i + 1 < n { y[i + 1] } else { 0.0 };
            let u = y[i];
            let diff = (dp * (ur - u) - dm * (u - ul)) * inv_dx2;
            let adv = -ai * (ur - ul) * inv_2dx;
            let reac = 25.0 * u * (1.0 - u) * (u - 0.25);
            dy[i] = diff + adv + reac;
        }
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::banded(1, 1, move |_, y, out| {
        out.fill(0.0);
        for (i, &u) in y.iter().enumerate().take(n) {
            let (dp, dm, ai) = c2[i];
            if i > 0 {
                out[i * 3] += dm * inv_dx2 + ai * inv_2dx;
            }
            let dr = 25.0 * (-3.0 * u * u + 2.5 * u - 0.25);
            out[i * 3 + 1] += -(dp + dm) * inv_dx2 + dr;
            if i + 1 < n {
                out[i * 3 + 2] += dp * inv_dx2 - ai * inv_2dx;
            }
        }
        Ok(())
    }))
    .autonomous())
}

struct Outcome {
    ok: bool,
    term: String,
    states: Vec<Vec<f64>>,
    work: Value,
}

fn states_of(sol: &Solution, grid: &[f64], dense: bool) -> Vec<Vec<f64>> {
    if dense {
        grid.iter().map_while(|&t| sol.at(t)).collect()
    } else if sol.t.len() == grid.len() {
        sol.y.clone()
    } else {
        sol.final_state()
            .map(|s| vec![s.to_vec()])
            .unwrap_or_default()
    }
}

fn work_of(sol: &Solution) -> Value {
    let c = sol.stats.counters;
    json!({
        "accepted_steps": sol.stats.accepted_steps,
        "rejected_steps": sol.stats.rejected_steps,
        "rhs_evaluations": c.rhs_evaluations,
        "jacobian_builds": c.jacobian_builds,
        "jvp_calls": c.jvp_calls,
        "direct_factorizations": c.direct_factorizations,
        // The driver's solve count (stage solves and interior estimates). The direct
        // drivers also charge `direct_solve_calls` for the same solves; the frozen
        // runner's `linear_solves` is the sum of the two, twice the solves on them.
        "stage_and_interior_solves": c.linear_solves,
        "direct_solve_calls": c.direct_solve_calls,
        "linear_iterations": c.linear_iterations,
        "driver_id": sol.stats.route.driver_id,
        "entry_point": sol.stats.route.entry_point,
    })
}

fn finish(result: Result<Solution, SolveError>, grid: &[f64], dense: bool) -> Outcome {
    match result {
        Ok(sol) => Outcome {
            ok: sol.is_success(),
            term: if sol.is_success() {
                "COMPLETE_OK".into()
            } else {
                format!("FAILED: {:?}", sol.status)
            },
            states: states_of(&sol, grid, dense),
            work: work_of(&sol),
        },
        Err(error) => Outcome {
            ok: false,
            term: format!("SOLVER_ERROR: {error}"),
            states: Vec::new(),
            work: Value::Null,
        },
    }
}

fn solve_once(arm: &str, model: &Arc<PhysModel>, spec: &CaseSpec, rtol: f64) -> Outcome {
    let span = (spec.t0, spec.t1);
    let y0 = &spec.y0;
    let grid = &spec.t_eval;
    let need_dense = grid.len() > 2;
    let opts = |dense: bool, interior: InteriorError| Options {
        rtol,
        atol: Atol::Scalar(spec.atol_for(rtol)),
        max_steps: 100_000,
        dense_output: dense,
        interior_error: interior,
        ..Default::default()
    };
    let filtered = InteriorError::WFilteredEnforce;
    match arm {
        "mass_protected" => finish(
            Rodas5p::solve(
                &problem_dense(model, true),
                span,
                y0,
                &opts(need_dense, filtered),
            ),
            grid,
            need_dense,
        ),
        "mass_fast" | "mass_fast_off" => {
            let interior = if arm == "mass_fast" {
                filtered
            } else {
                InteriorError::Off
            };
            finish(
                VigilODE::solve_mass_fast(
                    &problem_dense(model, true),
                    span,
                    y0,
                    &opts(need_dense, interior),
                ),
                grid,
                need_dense,
            )
        }
        "dense" | "dense_off" => {
            let interior = if arm == "dense" {
                filtered
            } else {
                InteriorError::Off
            };
            finish(
                Rodas5p::solve(
                    &problem_dense(model, false),
                    span,
                    y0,
                    &opts(need_dense, interior),
                ),
                grid,
                need_dense,
            )
        }
        "sparse_endpoint" => match problem_sparse(model) {
            Ok(p) => finish(
                VigilODE::solve_sparse(
                    &p,
                    span,
                    y0,
                    &opts(false, filtered),
                    SparseLuPath::default(),
                ),
                grid,
                false,
            ),
            Err(e) => finish(Err(SolveError::InvalidInput(e)), grid, false),
        },
        "sparse_dense" => {
            let client = ClientPattern::from_rows(model.n, &model.sparsity_rows())
                .map_err(|e| e.to_string())
                .and_then(|pattern| {
                    SparseLuStageClient::with_path(&pattern, SparseLuPath::default())
                        .map_err(|e| e.to_string())
                });
            match (problem_sparse(model), client) {
                (Ok(p), Ok(client)) => finish(
                    Rodas5p::solve_prepared_sparse(
                        &p,
                        span,
                        y0,
                        &opts(need_dense, filtered),
                        client,
                    )
                    .map(|(sol, _client)| sol),
                    grid,
                    need_dense,
                ),
                (Err(e), _) | (_, Err(e)) => finish(Err(SolveError::InvalidInput(e)), grid, false),
            }
        }
        "mf_shipped" | "mf_tested" | "mf_doubling" => {
            let policy = match arm {
                "mf_shipped" => MfStageSolvePolicy::Shipped,
                "mf_tested" => MfStageSolvePolicy::ColumnTested,
                _ => MfStageSolvePolicy::ColumnTestedDoubling,
            };
            finish(
                VigilODE::solve_matrix_free(
                    &problem_jvp(model),
                    span,
                    y0,
                    &opts(false, filtered),
                    policy,
                ),
                grid,
                false,
            )
        }
        "sparse_dense_api" => match problem_sparse(model) {
            Ok(p) => finish(
                VigilODE::solve_sparse_dense(
                    &p,
                    span,
                    y0,
                    &opts(need_dense, filtered),
                    SparseLuPath::default(),
                ),
                grid,
                need_dense,
            ),
            Err(e) => finish(Err(SolveError::InvalidInput(e)), grid, false),
        },
        "banded_hoisted" => match problem_c12_hoisted(model) {
            Ok(p) => finish(
                Rodas5p::solve(&p, span, y0, &opts(need_dense, filtered)),
                grid,
                need_dense,
            ),
            Err(e) => finish(Err(SolveError::InvalidInput(e)), grid, false),
        },
        arm if arm.starts_with("mf_lin=") => mf_inner_tolerance(arm, model, spec, rtol),
        arm if arm.starts_with("mfc=") || arm.starts_with("mfc_strict=") => {
            let (fast_kernels, text) = match arm.strip_prefix("mfc=") {
                Some(text) => (true, text),
                None => (false, &arm["mfc_strict=".len()..]),
            };
            match text.parse::<f64>() {
                Ok(inner_rtol_factor) => finish(
                    VigilODE::solve_matrix_free_coupled(
                        &problem_jvp(model),
                        span,
                        y0,
                        &opts(false, filtered),
                        vigilode::mf_coupled::MfCoupledOptions {
                            inner_rtol_factor,
                            policy: MfStageSolvePolicy::ColumnTested,
                            fast_kernels,
                        },
                    ),
                    grid,
                    false,
                ),
                Err(e) => finish(Err(SolveError::InvalidInput(e.to_string())), grid, false),
            }
        }
        other => finish(
            Err(SolveError::InvalidInput(format!("unknown arm {other}"))),
            grid,
            false,
        ),
    }
}

/// The matrix-free fast driver, driver level, with an explicit inner tolerance.
fn mf_inner_tolerance(arm: &str, model: &Arc<PhysModel>, spec: &CaseSpec, rtol: f64) -> Outcome {
    let fail = |message: String| Outcome {
        ok: false,
        term: format!("SOLVER_ERROR: {message}"),
        states: Vec::new(),
        work: Value::Null,
    };
    let Ok(inner) = arm["mf_lin=".len()..].parse::<f64>() else {
        return fail(format!("bad inner tolerance in {arm}"));
    };
    let (m1, m2) = (Arc::clone(model), Arc::clone(model));
    let ode = match OdeProblem::new(
        spec.id.clone(),
        model.n,
        Arc::new(move |t, y, dy| {
            m1.rhs(t, y, dy);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |t, y, v, out| {
            m2.jvp(t, y, v, out);
            Ok(())
        })),
        None,
        true,
        None,
        None,
    ) {
        Ok(ode) => ode,
        Err(e) => return fail(e.to_string()),
    };
    if !model.autonomous {
        return fail("mf_lin needs an autonomous case".into());
    }
    let mut linear = RoutingOptions::default().matrix_free;
    linear.rtol = inner;
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol: spec.atol_for(rtol),
        initial_step: Options::default().h0,
        max_attempts: 100_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = match OutputSchedule::new(vec![spec.t0, spec.t1]) {
        Ok(schedule) => schedule,
        Err(e) => return fail(e.to_string()),
    };
    match integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &ode,
        (spec.t0, spec.t1),
        &spec.y0,
        &linear,
        &adaptive,
        &schedule,
        MfStageSolvePolicy::ColumnTested,
        true,
    ) {
        Ok(run) => {
            let c = run.observed.counters;
            Outcome {
                ok: run.observed.success,
                term: if run.observed.success {
                    "COMPLETE_OK".into()
                } else {
                    format!("FAILED: {}", run.observed.message)
                },
                states: run.observed.y.last().cloned().into_iter().collect(),
                work: json!({
                    "accepted_steps": run.accepted_steps,
                    "rejected_steps": run.rejected_steps,
                    "rhs_evaluations": c.rhs_evaluations,
                    "jvp_calls": c.jvp_calls,
                    "stage_and_interior_solves": c.linear_solves,
                    "linear_iterations": c.linear_iterations,
                    "driver_id": run.driver,
                    "inner_rtol": inner,
                }),
            }
        }
        Err(e) => fail(e.to_string()),
    }
}

fn median(samples: &[f64]) -> f64 {
    let mut v = samples.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n == 0 {
        f64::NAN
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

/// The frozen campaign's `states_max_rel_diff`.
fn rel_diff(a: &[Vec<f64>], b: &[Vec<f64>]) -> Option<f64> {
    if a.is_empty() || a.len() != b.len() {
        return None;
    }
    let (mut diff, mut scale) = (0.0f64, 1.0f64);
    for (ra, rb) in a.iter().zip(b) {
        if ra.len() != rb.len() {
            return None;
        }
        for (x, y) in ra.iter().zip(rb) {
            if !(x.is_finite() && y.is_finite()) {
                return Some(f64::INFINITY);
            }
            diff = diff.max((x - y).abs());
            scale = scale.max(x.abs()).max(y.abs());
        }
    }
    Some(diff / scale)
}

fn reference_states(references: &Value, case: &str) -> Option<Vec<Vec<f64>>> {
    references.get(case)?.get("states")?.as_array().map(|rows| {
        rows.iter()
            .map(|row| {
                row.as_array()
                    .map(|r| r.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default()
            })
            .collect()
    })
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut fixtures, mut references) = (None, None);
    let (mut warmups, mut repeats, mut keep_states) = (2usize, 7usize, false);
    let mut jobs = Vec::new();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--fixtures" => fixtures = Some(value("--fixtures")?),
            "--references" => references = Some(value("--references")?),
            "--warmups" => warmups = value("--warmups")?.parse().map_err(|e| format!("{e}"))?,
            "--repeats" => repeats = value("--repeats")?.parse().map_err(|e| format!("{e}"))?,
            "--states" => keep_states = true,
            job => jobs.push(job.to_string()),
        }
    }
    let fixtures = fixtures.ok_or("--fixtures is required")?;
    let file: FixtureFile = serde_json::from_str(
        &std::fs::read_to_string(&fixtures).map_err(|e| format!("{fixtures}: {e}"))?,
    )
    .map_err(|e| format!("{fixtures}: {e}"))?;
    let references: Value = match references {
        Some(path) => serde_json::from_str(
            &std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?,
        )
        .map_err(|e| format!("{path}: {e}"))?,
        None => Value::Null,
    };
    for job in jobs {
        let parts: Vec<&str> = job.rsplitn(2, ':').collect();
        let (head, rtol) = match parts.as_slice() {
            [rtol, head] => (
                *head,
                rtol.parse::<f64>().map_err(|e| format!("{job}: {e}"))?,
            ),
            _ => return Err(format!("{job}: expected CASE:ARM:RTOL")),
        };
        let (case, arm) = head
            .split_once(':')
            .ok_or(format!("{job}: expected CASE:ARM:RTOL"))?;
        let spec = file
            .cases
            .iter()
            .find(|c| c.id == case)
            .ok_or(format!("unknown case {case}"))?;
        let reference = reference_states(&references, case);
        let record = if let Some(frozen) = arm.strip_prefix("frozen:") {
            let r = adv_runner::arms_vigilode::run_vigilode(
                frozen, spec, rtol, warmups, repeats, false, false,
            );
            let rel = reference.as_ref().and_then(|u| rel_diff(&r.states, u));
            let end = reference
                .as_ref()
                .and_then(|u| Some(rel_diff(&[r.states.last()?.clone()], &[u.last()?.clone()])?));
            json!({
                "case": case, "arm": arm, "rtol": rtol, "atol": r.atol,
                "terminal_state": r.terminal_state, "ok": r.reached_t_end,
                "seconds": r.warm_single_solve_seconds, "samples": r.timed_samples_seconds,
                "rel_error": rel, "endpoint_rel_error": end, "n_states": r.states.len(),
                "work_frozen_mapping": r.work, "diagnostics": r.diagnostics,
                "states": if keep_states { json!(r.states) } else { Value::Null },
            })
        } else {
            let model = Arc::new(PhysModel::from_spec(spec));
            for _ in 0..warmups {
                let _ = solve_once(arm, &model, spec, rtol);
            }
            let mut samples = Vec::with_capacity(repeats.max(1));
            let mut last = None;
            for _ in 0..repeats.max(1) {
                let start = Instant::now();
                let outcome = solve_once(arm, &model, spec, rtol);
                samples.push(start.elapsed().as_secs_f64());
                last = Some(outcome);
            }
            let outcome = last.expect("one repeat");
            let rel = reference
                .as_ref()
                .and_then(|u| rel_diff(&outcome.states, u));
            let end = reference.as_ref().and_then(|u| {
                Some(rel_diff(
                    &[outcome.states.last()?.clone()],
                    &[u.last()?.clone()],
                )?)
            });
            json!({
                "case": case, "arm": arm, "rtol": rtol, "atol": spec.atol_for(rtol),
                "terminal_state": outcome.term, "ok": outcome.ok,
                "seconds": if outcome.ok { Some(median(&samples)) } else { None },
                "samples": samples,
                "rel_error": rel, "endpoint_rel_error": end, "n_states": outcome.states.len(),
                "work": outcome.work,
                "states": if keep_states { json!(outcome.states) } else { Value::Null },
            })
        };
        println!("{record}");
    }
    Ok(())
}
