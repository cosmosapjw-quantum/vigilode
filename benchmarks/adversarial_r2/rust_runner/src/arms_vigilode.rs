//! VigilODE 0.3.0-exp.2 (`3c7a34b16`) League 1 (Black-Box) and League 2 (Structured/Opt-In) arms.

use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_integrators::mol::v2_r2::{
    DirichletSmallNPolicy, LineLowOrderSpdPreconditioner, MolLineStagePreconditioner,
};
use rodas5p_integrators::mol::{Boundary, CartesianGrid};
use rodas5p_integrators::stage_clients::assembly::SparsityPattern as ClientPattern;
use rodas5p_integrators::stage_clients::SparseLuStageClient;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule, RoutingOptions,
    SparseLinearPart, integrate_rodas5p_mf_fast_observed_preconditioned,
};
use serde_json::{Value, json};
use vigilode::coloring::SparsityPattern;
use vigilode::evo_wave04::{
    CheckedPeriodicDeclaration, ShiftedStructureCheckedPeriodicLinear, SourceSpatial1dLinear,
};
use vigilode::evo_wave06::{
    ComposedJvpDiscreteQuinticConfig, ComposedJvpDiscreteQuinticWorkspace,
    ComposedPeriodicAffineImexConfig, ComposedPeriodicAffineImexWorkspace,
    ComposedResidualQuinticConfig, ComposedResidualQuinticWorkspace,
};
use vigilode::polynomial_events::{
    AffineFactor, DeclaredPolynomial, EventTerm, PolynomialEventPolicy, PolynomialEventSpec,
};
use vigilode::spatial::SeparablePreconditioner;
use vigilode::{
    Atol, BandedStagePolicy, DerivativeFallback, Direction, Dopri5, InteriorError, MethodChoice,
    MethodParams, MethodRegistry, MethodResult, Options, Problem, Rodas5p, Rodas5pOptInRoute,
    Solution, SolverStrategy, SparseLuPath, StopReason, SwitchingConfig, SwitchingSolver,
    VigilODE, VigilodeOptions,
};

use crate::builders::{
    build_vigilode_banded, build_vigilode_dense, build_vigilode_fd, build_vigilode_jvp,
    build_vigilode_sparse,
};
use crate::models::{CaseSpec, PhysModel};
use crate::{RunRecord, WorkSummary};

pub fn league_for_arm(arm: &str) -> &'static str {
    match arm {
        "vigilode_auto"
        | "vigilode_switching"
        | "vigilode_dopri5_dense"
        | "vigilode_rodas5p_dense"
        | "vigilode_rodas5p_dense_off"
        | "vigilode_rodas5p_dense_fd"
        | "vigilode_rodas5p_banded"
        | "vigilode_rodas5p_banded_fd"
        | "vigilode_rodas5p_sparse"
        | "vigilode_rodas5p_mf"
        | "vigilode_rodas5p_mass"
        | "vigilode_rodas5p_events" => "L1_blackbox",
        _ => "L2_structured",
    }
}

fn build_problem_dense(model: &PhysModel) -> Problem {
    build_vigilode_dense(model)
}

fn build_problem_fd(model: &PhysModel, banded: bool) -> Problem {
    build_vigilode_fd(model, banded)
}

fn build_problem_banded(model: &PhysModel) -> Result<Problem, String> {
    build_vigilode_banded(model)
}

fn build_problem_sparse(model: &PhysModel) -> Result<(Problem, SparsityPattern), String> {
    build_vigilode_sparse(model)
}

fn build_problem_jvp(model: &PhysModel) -> Problem {
    build_vigilode_jvp(model)
}

fn classify_solution(sol: &Solution) -> String {
    if sol.is_success() {
        return "COMPLETE_OK".into();
    }
    if let Some(stop) = sol.stats.stop.as_ref() {
        match stop.reason {
            StopReason::AttemptBudget => return "STEP_LIMIT_EXCEEDED".into(),
            StopReason::MinimumStep => {
                if sol.stats.driver_message.to_lowercase().contains("krylov")
                    || sol.stats.driver_message.to_lowercase().contains("gmres")
                    || sol.stats.driver_message.to_lowercase().contains("linear")
                {
                    return "KRYLOV_EXHAUSTED".into();
                }
                return "STAGNATION".into();
            }
            _ => return "STAGNATION".into(),
        }
    }
    "STAGNATION".into()
}

fn extract_states_from_solution(sol: &Solution, grid: &[f64], dense: bool) -> Vec<Vec<f64>> {
    if dense {
        let mut out = Vec::with_capacity(grid.len());
        for &t in grid {
            if let Some(y) = sol.at(t) {
                out.push(y);
            } else {
                break;
            }
        }
        out
    } else if sol.t.len() == grid.len() {
        sol.y.clone()
    } else if let Some(yf) = sol.final_state() {
        vec![yf.to_vec()]
    } else {
        Vec::new()
    }
}

fn sum_work(a: &WorkSummary, b: &WorkSummary) -> WorkSummary {
    let add_opt = |x: Option<u64>, y: Option<u64>| match (x, y) {
        (Some(u), Some(v)) => Some(u + v),
        (Some(u), None) => Some(u),
        (None, Some(v)) => Some(v),
        (None, None) => None,
    };
    WorkSummary {
        accepted_steps: add_opt(a.accepted_steps, b.accepted_steps),
        rejected_steps: add_opt(a.rejected_steps, b.rejected_steps),
        rhs_evals: add_opt(a.rhs_evals, b.rhs_evals),
        jac_evals: add_opt(a.jac_evals, b.jac_evals),
        jvp_evals: add_opt(a.jvp_evals, b.jvp_evals),
        factorizations: add_opt(a.factorizations, b.factorizations),
        linear_solves: add_opt(a.linear_solves, b.linear_solves),
        linear_iters: add_opt(a.linear_iters, b.linear_iters),
        output_clipped_steps: add_opt(a.output_clipped_steps, b.output_clipped_steps),
    }
}

fn classify_mf_err_msg(msg: &str) -> String {
    let low = msg.to_lowercase();
    if low.contains("krylov") || low.contains("gmres") || low.contains("linear") {
        "KRYLOV_EXHAUSTED".into()
    } else if low.contains("budget") || low.contains("max") || low.contains("attempt") {
        "STEP_LIMIT_EXCEEDED".into()
    } else {
        "STAGNATION".into()
    }
}

fn work_from_stats(st: &vigilode::Stats) -> WorkSummary {
    let c = st.counters;
    WorkSummary {
        accepted_steps: Some(st.accepted_steps as u64),
        rejected_steps: Some(st.rejected_steps as u64),
        rhs_evals: Some(c.rhs_evaluations),
        jac_evals: Some(c.jacobian_builds),
        jvp_evals: Some(c.jvp_calls),
        factorizations: Some(c.direct_factorizations),
        // RL-N12 B5 (AUDIT RL-A1 fix): single driver solve count, never direct_solve_calls + linear_solves.
        linear_solves: Some(c.linear_solves),
        linear_iters: if c.linear_iterations > 0 {
            Some(c.linear_iterations)
        } else {
            None
        },
        output_clipped_steps: Some(st.output_clipped_steps as u64),
    }
}

fn build_imex_split_and_csc(
    model: &PhysModel,
) -> Result<(ImexSplitProblem, SparseLinearPart), String> {
    let n = model.n;
    match model.id.as_str() {
        "C1_imex6_noncommuting_band_n256" | "C2_imex6_noncommuting_band_n1024" => {
            let dx = 1.0 / (n as f64 + 1.0);
            let inv_dx2 = 1.0 / (dx * dx);
            let inv_2dx = 0.5 / dx;
            let mut col_ptr = Vec::with_capacity(n + 1);
            let mut row_idx = Vec::with_capacity(3 * n);
            let mut values = Vec::with_capacity(3 * n);
            col_ptr.push(0);
            for j in 0..n {
                // Column j of symmetric tridiagonal L: entries at i = j-1, j, j+1
                if j > 0 {
                    let i = j - 1;
                    let xi = (i as f64 + 1.0) * dx;
                    let dp = 0.02 + 0.08 * (PI * (xi + 0.5 * dx)).sin().powi(2);
                    row_idx.push(i);
                    values.push(dp * inv_dx2);
                }
                {
                    let xi = (j as f64 + 1.0) * dx;
                    let dp = 0.02 + 0.08 * (PI * (xi + 0.5 * dx)).sin().powi(2);
                    let dm = 0.02 + 0.08 * (PI * (xi - 0.5 * dx)).sin().powi(2);
                    row_idx.push(j);
                    values.push(-(dp + dm) * inv_dx2);
                }
                if j + 1 < n {
                    let i = j + 1;
                    let xi = (i as f64 + 1.0) * dx;
                    let dm = 0.02 + 0.08 * (PI * (xi - 0.5 * dx)).sin().powi(2);
                    row_idx.push(i);
                    values.push(dm * inv_dx2);
                }
                col_ptr.push(row_idx.len());
            }
            let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values)
                .map_err(|e| e.to_string())?;
            let ai_hoisted = Arc::new(model.c1c2_ai.clone());
            let ai_hoisted_jvp = Arc::clone(&ai_hoisted);
            let split = ImexSplitProblem::new(
                model.id.clone(),
                n,
                true,
                Arc::new(move |_t, y, out| {
                    for i in 0..n {
                        let ai = ai_hoisted[i];
                        let ul = if i > 0 { y[i - 1] } else { 0.0 };
                        let ur = if i + 1 < n { y[i + 1] } else { 0.0 };
                        let u = y[i];
                        out[i] = -ai * (ur - ul) * inv_2dx + 25.0 * u * (1.0 - u) * (u - 0.25);
                    }
                    Ok(())
                }),
            )
            .map_err(|e| e.to_string())?
            .with_nonlinear_jvp(Arc::new(move |_t, y, v, out| {
                for i in 0..n {
                    let ai = ai_hoisted_jvp[i];
                    let vl = if i > 0 { v[i - 1] } else { 0.0 };
                    let vr = if i + 1 < n { v[i + 1] } else { 0.0 };
                    let u = y[i];
                    let dr = 25.0 * (-3.0 * u * u + 2.5 * u - 0.25);
                    out[i] = -ai * (vr - vl) * inv_2dx + dr * v[i];
                }
                Ok(())
            }));
            Ok((split, lp))
        }
        "C3_periodic_burgers_react_n256" => {
            let dx = 2.0 * PI / (n as f64);
            let c = 0.05 / (dx * dx);
            let inv_2dx = 0.5 / dx;
            let mut col_ptr = Vec::with_capacity(n + 1);
            let mut row_idx = Vec::with_capacity(3 * n);
            let mut values = Vec::with_capacity(3 * n);
            col_ptr.push(0);
            for j in 0..n {
                let mut entries = [
                    ((j + n - 1) % n, c),
                    (j, -2.0 * c),
                    ((j + 1) % n, c),
                ];
                entries.sort_by_key(|e| e.0);
                for (r, v) in entries {
                    row_idx.push(r);
                    values.push(v);
                }
                col_ptr.push(row_idx.len());
            }
            let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values)
                .map_err(|e| e.to_string())?;
            let split = ImexSplitProblem::new(
                model.id.clone(),
                n,
                true,
                Arc::new(move |_t, y, out| {
                    for i in 0..n {
                        let ul = y[(i + n - 1) % n];
                        let ur = y[(i + 1) % n];
                        let u = y[i];
                        out[i] = -u * (ur - ul) * inv_2dx + 4.0 * u * (1.0 - u);
                    }
                    Ok(())
                }),
            )
            .map_err(|e| e.to_string())?
            .with_nonlinear_jvp(Arc::new(move |_t, y, v, out| {
                for i in 0..n {
                    let im = (i + n - 1) % n;
                    let ip = (i + 1) % n;
                    let u = y[i];
                    out[i] = -(y[ip] - y[im]) * inv_2dx * v[i]
                        - u * (v[ip] - v[im]) * inv_2dx
                        + 4.0 * (1.0 - 2.0 * u) * v[i];
                }
                Ok(())
            }));
            Ok((split, lp))
        }
        id if id.starts_with("B3_query_density_") || id.starts_with("B4_query_density_") => {
            let dx = 1.0 / (n as f64 + 1.0);
            let c = 0.05 / (dx * dx);
            let mut col_ptr = Vec::with_capacity(n + 1);
            let mut row_idx = Vec::with_capacity(3 * n);
            let mut values = Vec::with_capacity(3 * n);
            col_ptr.push(0);
            for j in 0..n {
                if j > 0 {
                    row_idx.push(j - 1);
                    values.push(c);
                }
                row_idx.push(j);
                values.push(-2.0 * c);
                if j + 1 < n {
                    row_idx.push(j + 1);
                    values.push(c);
                }
                col_ptr.push(row_idx.len());
            }
            let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values)
                .map_err(|e| e.to_string())?;
            let split = ImexSplitProblem::new(
                model.id.clone(),
                n,
                true,
                Arc::new(move |_t, y, out| {
                    for i in 0..n {
                        out[i] = 2.0 * y[i] * (1.0 - y[i]);
                    }
                    Ok(())
                }),
            )
            .map_err(|e| e.to_string())?
            .with_nonlinear_jvp(Arc::new(move |_t, y, v, out| {
                for i in 0..n {
                    out[i] = 2.0 * (1.0 - 2.0 * y[i]) * v[i];
                }
                Ok(())
            }));
            Ok((split, lp))
        }
        other => Err(format!("IMEX split not defined for {other}")),
    }
}

fn solve_once_vigilode(
    arm: &str,
    model: &PhysModel,
    spec: &CaseSpec,
    rtol: f64,
    atol: f64,
) -> (String, bool, f64, Vec<Vec<f64>>, WorkSummary, Option<Value>, Value) {
    let span = (spec.t0, spec.t1);
    let y0 = &spec.y0;
    let grid = &spec.t_eval;
    let need_dense = grid.len() > 2;

    match arm {
        "vigilode_auto" => {
            // Standard zero-tuning black-box VigilODE::solve (no Jacobian declaration => auto stiffness screen + explicit trial / RODAS5P fallback)
            let problem = build_problem_fd(model, false);
            let vopts = VigilodeOptions {
                options: Options {
                    rtol,
                    atol: Atol::Scalar(atol),
                    max_steps: 100_000,
                    dense_output: false,
                    ..Default::default()
                },
                strategy: SolverStrategy::Auto,
                ..Default::default()
            };
            match VigilODE::solve(&problem, span, y0, vopts) {
                Ok(sol) => {
                    let ok = sol.success;
                    let term = if ok {
                        "COMPLETE_OK".to_string()
                    } else if let Some(stop) = sol.stats.stop.as_ref() {
                        match stop.reason {
                            StopReason::AttemptBudget => "STEP_LIMIT_EXCEEDED".to_string(),
                            _ => classify_mf_err_msg(&sol.stats.driver_message),
                        }
                    } else {
                        "STAGNATION".to_string()
                    };
                    let states = vec![y0.clone(), sol.final_state.clone()];
                    let work = work_from_stats(&sol.stats);
                    (
                        term,
                        ok,
                        sol.final_time,
                        states,
                        work,
                        None,
                        json!({"route_history": sol.route_history, "endpoint_only": true, "isa_target": "native_x86_64"}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_switching" => {
            let problem = build_problem_dense(model);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                ..Default::default()
            };
            let cfg = SwitchingConfig::adaptive_evidence(DerivativeFallback::ProvidedOnly);
            match SwitchingSolver::solve(&problem, span, y0, &opts, &cfg) {
                Ok(sol) => {
                    let ok = sol.success;
                    let states = vec![y0.clone(), sol.final_state.clone()];
                    let st = &sol.stats;
                    let work = WorkSummary {
                        accepted_steps: Some(st.accepted_steps as u64),
                        rejected_steps: Some(st.rejected_steps as u64),
                        rhs_evals: Some(st.rhs_calls),
                        jac_evals: Some(st.jacobian_builds),
                        jvp_evals: Some(st.jvp_vectors),
                        factorizations: None,
                        linear_solves: Some(st.linear_solves),
                        linear_iters: None,
                        output_clipped_steps: Some(0),
                    };
                    (
                        if ok { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                        ok,
                        sol.final_time,
                        states,
                        work,
                        None,
                        json!({"switches": st.switches, "endpoint_only": true}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_dopri5_dense" => {
            let problem = build_problem_fd(model, false);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                ..Default::default()
            };
            match Dopri5::solve_dense_observed(&problem, span, y0, &opts, grid) {
                Ok(sol) => {
                    let ok = sol.success && sol.y.len() == grid.len();
                    let work = WorkSummary {
                        accepted_steps: Some(sol.stats.accepted_steps as u64),
                        rejected_steps: Some(sol.stats.rejected_steps as u64),
                        rhs_evals: Some(sol.stats.counters.rhs_evaluations),
                        jac_evals: Some(0),
                        jvp_evals: Some(0),
                        factorizations: Some(0),
                        linear_solves: Some(0),
                        linear_iters: None,
                        output_clipped_steps: Some(sol.stats.output_clipped_steps as u64),
                    };
                    let term = if ok {
                        "COMPLETE_OK"
                    } else if sol.stats.attempts >= opts.max_steps {
                        "STEP_LIMIT_EXCEEDED"
                    } else {
                        "STAGNATION"
                    };
                    (
                        term.into(),
                        ok,
                        sol.final_time,
                        sol.y,
                        work,
                        None,
                        json!({
                            "observation_mode": sol.stats.observation_mode,
                            "output_clipped_steps": sol.stats.output_clipped_steps
                        }),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_rodas5p_dense" | "vigilode_rodas5p_dense_off" | "vigilode_rodas5p_dense_fd" | "vigilode_rodas5p_mass" => {
            let problem = if arm == "vigilode_rodas5p_dense_fd" {
                build_problem_fd(model, false)
            } else {
                build_problem_dense(model)
            };
            let interior = if arm == "vigilode_rodas5p_dense_off" {
                InteriorError::Off
            } else {
                InteriorError::WFilteredEnforce
            };
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: need_dense,
                interior_error: interior,
                ..Default::default()
            };
            match Rodas5p::solve(&problem, span, y0, &opts) {
                Ok(sol) => {
                    let states = extract_states_from_solution(&sol, grid, need_dense);
                    let ok = sol.is_success() && (!need_dense || states.len() == grid.len());
                    let term = if ok {
                        "COMPLETE_OK".into()
                    } else {
                        classify_solution(&sol)
                    };
                    let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                    let work = work_from_stats(&sol.stats);
                    (
                        term,
                        ok,
                        t_end,
                        states,
                        work,
                        None,
                        json!({"driver_id": sol.stats.route.driver_id, "entry_point": sol.stats.route.entry_point}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_rodas5p_banded" | "vigilode_rodas5p_banded_fd" => {
            let problem = if arm == "vigilode_rodas5p_banded_fd" {
                build_problem_fd(model, true)
            } else {
                match build_problem_banded(model) {
                    Ok(p) => p,
                    Err(e) => {
                        return (
                            "UNSUPPORTED".into(),
                            false,
                            spec.t0,
                            Vec::new(),
                            WorkSummary::default(),
                            None,
                            json!({"error": e}),
                        );
                    }
                }
            };
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: need_dense,
                interior_error: InteriorError::WFilteredEnforce,
                ..Default::default()
            };
            let res = if need_dense {
                Rodas5p::solve(&problem, span, y0, &opts)
            } else {
                VigilODE::solve_banded(&problem, span, y0, &opts, BandedStagePolicy::Shipped)
            };
            match res {
                Ok(sol) => {
                    let states = extract_states_from_solution(&sol, grid, need_dense);
                    let ok = sol.is_success() && (!need_dense || states.len() == grid.len());
                    let term = if ok {
                        "COMPLETE_OK".into()
                    } else {
                        classify_solution(&sol)
                    };
                    let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                    let work = work_from_stats(&sol.stats);
                    (
                        term,
                        ok,
                        t_end,
                        states,
                        work,
                        None,
                        json!({"driver_id": sol.stats.route.driver_id, "entry_point": sol.stats.route.entry_point}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_rodas5p_sparse" => {
            let (problem, _pat) = match build_problem_sparse(model) {
                Ok(x) => x,
                Err(e) => {
                    return (
                        "UNSUPPORTED".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": e}),
                    );
                }
            };
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: false,
                ..Default::default()
            };
            match VigilODE::solve_sparse(&problem, span, y0, &opts, SparseLuPath::default()) {
                Ok(sol) => {
                    let ok = sol.is_success();
                    let term = if ok {
                        "COMPLETE_OK".into()
                    } else {
                        classify_solution(&sol)
                    };
                    let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                    let yf = sol.final_state().map(|s| s.to_vec()).unwrap_or_default();
                    let work = work_from_stats(&sol.stats);
                    (
                        term,
                        ok,
                        t_end,
                        vec![y0.clone(), yf],
                        work,
                        None,
                        json!({"driver_id": sol.stats.route.driver_id, "endpoint_only": true}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_rodas5p_mf" => {
            let problem = build_problem_jvp(model);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: false,
                ..Default::default()
            };
            match Rodas5p::solve(&problem, span, y0, &opts) {
                Ok(sol) => {
                    let ok = sol.is_success();
                    let term = if ok {
                        "COMPLETE_OK".into()
                    } else {
                        classify_solution(&sol)
                    };
                    let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                    let yf = sol.final_state().map(|s| s.to_vec()).unwrap_or_default();
                    let work = work_from_stats(&sol.stats);
                    (
                        term,
                        ok,
                        t_end,
                        vec![y0.clone(), yf],
                        work,
                        None,
                        json!({"driver_id": sol.stats.route.driver_id, "endpoint_only": true}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_mf_precond_line_spd" | "vigilode_mf_precond_separable" => {
            let m1 = Arc::new(model.clone());
            let m2 = Arc::clone(&m1);
            let ode = match OdeProblem::new(
                model.id.clone(),
                model.n,
                Arc::new(move |t, y, out| {
                    m1.rhs(t, y, out);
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
                Ok(o) => o,
                Err(e) => {
                    return (
                        "SOLVER_ERROR".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": e.to_string()}),
                    );
                }
            };
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                max_attempts: 100_000,
                ..AdaptiveStepConfig::default()
            };
            let sched = OutputSchedule::new(vec![spec.t0, spec.t1]).unwrap();
            let linear = RoutingOptions::default().matrix_free;
            let res = if arm == "vigilode_mf_precond_separable" && model.id == "D7_adr_2d_mf_n4096" {
                let h = 1.0 / (model.nx as f64 + 1.0);
                let sep = SeparablePreconditioner::dirichlet_box(
                    [model.nx, model.ny],
                    [h, h],
                    [0.02, 0.02],
                    0.0,
                )
                .unwrap();
                integrate_rodas5p_mf_fast_observed_preconditioned(
                    &ode,
                    span,
                    y0,
                    &adaptive,
                    &sched,
                    MfPreconditionedOptions {
                        linear,
                        policy: MfStageSolvePolicy::ColumnTestedDoubling,
                        preconditioner: sep.operator(),
                    },
                )
            } else if model.id.starts_with("D6_c5_fisher_kpp_") {
                let n = model.n;
                let g = CartesianGrid::new(
                    &[n],
                    &[(n as f64) / (n as f64 + 1.0)],
                    &[Boundary::DirichletZero],
                )
                .unwrap();
                let pc = MolLineStagePreconditioner::low_order_spd(
                    LineLowOrderSpdPreconditioner::for_cartesian(
                        &g,
                        &[1.0],
                        0,
                        DirichletSmallNPolicy::FallbackUniformWPoly,
                    )
                    .unwrap(),
                );
                integrate_rodas5p_mf_fast_observed_preconditioned(
                    &ode,
                    span,
                    y0,
                    &adaptive,
                    &sched,
                    MfPreconditionedOptions {
                        linear,
                        policy: MfStageSolvePolicy::ColumnTestedDoubling,
                        preconditioner: Box::new(pc),
                    },
                )
            } else if model.id == "D7_adr_2d_mf_n4096" {
                let (nx, ny) = (model.nx, model.ny);
                let g = CartesianGrid::new(
                    &[nx, ny],
                    &[
                        (nx as f64) / (nx as f64 + 1.0),
                        (ny as f64) / (ny as f64 + 1.0),
                    ],
                    &[Boundary::DirichletZero, Boundary::DirichletZero],
                )
                .unwrap();
                let pc = MolLineStagePreconditioner::low_order_spd(
                    LineLowOrderSpdPreconditioner::for_cartesian(
                        &g,
                        &[0.02, 0.02],
                        0,
                        DirichletSmallNPolicy::FallbackUniformWPoly,
                    )
                    .unwrap(),
                );
                integrate_rodas5p_mf_fast_observed_preconditioned(
                    &ode,
                    span,
                    y0,
                    &adaptive,
                    &sched,
                    MfPreconditionedOptions {
                        linear,
                        policy: MfStageSolvePolicy::ColumnTestedDoubling,
                        preconditioner: Box::new(pc),
                    },
                )
            } else {
                return (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": "preconditioner not applicable to case"}),
                );
            };
            match res {
                Ok(pre_res) => {
                    let run = pre_res.result;
                    let ok = run.observed.success;
                    let yf = run.observed.y.last().cloned().unwrap_or_default();
                    let c = run.observed.counters;
                    let work = WorkSummary {
                        accepted_steps: Some(run.accepted_steps as u64),
                        rejected_steps: Some(run.rejected_steps as u64),
                        rhs_evals: Some(c.rhs_evaluations),
                        jac_evals: Some(c.jacobian_builds),
                        jvp_evals: Some(c.jvp_calls),
                        factorizations: Some(c.direct_factorizations),
                        linear_solves: Some(c.linear_solves),
                        linear_iters: Some(c.linear_iterations),
                        output_clipped_steps: Some(run.observed.output_clipped_steps as u64),
                    };
                    let t_end = run.observed.t.last().copied().unwrap_or(spec.t0);
                    let term = if ok {
                        "COMPLETE_OK".to_string()
                    } else {
                        classify_mf_err_msg(&run.observed.message)
                    };
                    (
                        term,
                        ok,
                        t_end,
                        vec![y0.clone(), yf],
                        work,
                        None,
                        json!({
                            "driver": run.driver,
                            "endpoint_only": true,
                            "isa_target": "native_x86_64",
                            "preconditioner_preps": pre_res.work.preparations,
                            "preconditioner_apps": pre_res.work.applications
                        }),
                    )
                }
                Err(e) => (
                    classify_mf_err_msg(&e.to_string()),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string(), "isa_target": "native_x86_64"}),
                ),
            }
        }
        "vigilode_imex_ark" => {
            let (split, lp) = match build_imex_split_and_csc(model) {
                Ok(x) => x,
                Err(e) => {
                    return (
                        "UNSUPPORTED".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": e}),
                    );
                }
            };
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                ..Default::default()
            };
            let cfg = ImexRosenbrockConfig::default();
            let sched = OutputSchedule::new(grid.clone()).unwrap();
            let mut ws = ImexRosenbrockWorkspace::new(model.n).unwrap();
            let res = if model.id == "C3_periodic_burgers_react_n256" {
                let dx = 2.0 * PI / (model.n as f64);
                let decl = CheckedPeriodicDeclaration {
                    cells: vec![model.n],
                    rates: vec![0.05 / (dx * dx)],
                };
                let mut lin = ShiftedStructureCheckedPeriodicLinear::new(&lp, &decl).unwrap();
                VigilODE::solve_imex_with_schedule(&split, &mut lin, span, y0, &opts, &cfg, &sched, &mut ws)
            } else {
                let mut lin = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
                VigilODE::solve_imex_with_schedule(&split, &mut lin, span, y0, &opts, &cfg, &sched, &mut ws)
            };
            match res {
                Ok(sol) => {
                    let ok = sol.is_success() && sol.y.len() == grid.len();
                    let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                    let c = sol.stats.counters;
                    let work = WorkSummary {
                        accepted_steps: Some(sol.stats.accepted_steps as u64),
                        rejected_steps: Some(sol.stats.rejected_steps as u64),
                        rhs_evals: Some(c.rhs_evaluations),
                        jac_evals: Some(0),
                        jvp_evals: Some(c.jvp_calls),
                        factorizations: Some(c.direct_factorizations),
                        linear_solves: Some(c.direct_solve_calls),
                        linear_iters: None,
                        output_clipped_steps: Some(0),
                    };
                    (
                        if ok { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                        ok,
                        t_end,
                        sol.y,
                        work,
                        None,
                        json!({"driver": "vigilode_imex_ark"}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_w6_c1_fourier" => {
            if model.id != "C3_periodic_burgers_react_n256" {
                return (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": "W6-C1 requires periodic Fourier linear part"}),
                );
            }
            let (split, lp) = build_imex_split_and_csc(model).unwrap();
            let dx = 2.0 * PI / (model.n as f64);
            let decl = CheckedPeriodicDeclaration {
                cells: vec![model.n],
                rates: vec![0.05 / (dx * dx)],
            };
            let mut ws = ComposedPeriodicAffineImexWorkspace::new(
                &lp,
                &decl,
                ComposedPeriodicAffineImexConfig::candidate_w6_c1(),
            )
            .unwrap();
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                max_attempts: 100_000,
                ..AdaptiveStepConfig::default()
            };
            match ws.integrate_sampled_observed(&split, span, y0, grid, &adaptive) {
                Ok((res, states)) => {
                    let ok = res.partial.is_none() && states.len() == grid.len();
                    let c = res.counters;
                    let work = WorkSummary {
                        accepted_steps: Some(res.stats.chart.accepted_steps as u64),
                        rejected_steps: Some(res.stats.chart.rejected_steps as u64),
                        rhs_evals: Some(c.rhs_evaluations),
                        jac_evals: Some(0),
                        jvp_evals: Some(c.jvp_calls),
                        factorizations: Some(c.direct_factorizations),
                        linear_solves: Some(c.direct_solve_calls),
                        linear_iters: None,
                        output_clipped_steps: Some(0),
                    };
                    (
                        if ok { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                        ok,
                        res.final_time,
                        states,
                        work,
                        None,
                        json!({"driver": res.driver}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_w6_c2_quintic_band" | "vigilode_w6_c2_quintic_fourier" => {
            let (split, lp) = match build_imex_split_and_csc(model) {
                Ok(x) => x,
                Err(e) => {
                    return (
                        "UNSUPPORTED".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": e}),
                    );
                }
            };
            let mut ws = ComposedResidualQuinticWorkspace::new(
                model.n,
                ComposedResidualQuinticConfig::candidate_w6_c2(),
            )
            .unwrap();
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                max_attempts: 100_000,
                ..AdaptiveStepConfig::default()
            };
            let res = if arm == "vigilode_w6_c2_quintic_fourier" {
                if model.id != "C3_periodic_burgers_react_n256" {
                    return (
                        "UNSUPPORTED".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": "Fourier W6-C2 requires periodic problem"}),
                    );
                }
                let dx = 2.0 * PI / (model.n as f64);
                let decl = CheckedPeriodicDeclaration {
                    cells: vec![model.n],
                    rates: vec![0.05 / (dx * dx)],
                };
                let mut lin = ShiftedStructureCheckedPeriodicLinear::new(&lp, &decl).unwrap();
                ws.integrate_sampled_observed(&split, &mut lin, None, span, y0, grid, &adaptive)
            } else {
                let mut lin = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
                ws.integrate_sampled_observed(&split, &mut lin, None, span, y0, grid, &adaptive)
            };
            match res {
                Ok((res, states)) => {
                    let ok = res.partial.is_none() && states.len() == grid.len();
                    let c = res.counters;
                    let work = WorkSummary {
                        accepted_steps: Some(res.stats.accepted_steps as u64),
                        rejected_steps: Some(res.stats.rejected_steps as u64),
                        rhs_evals: Some(c.rhs_evaluations),
                        jac_evals: Some(0),
                        jvp_evals: Some(c.jvp_calls),
                        factorizations: Some(c.direct_factorizations),
                        linear_solves: Some(c.direct_solve_calls),
                        linear_iters: None,
                        output_clipped_steps: Some(0),
                    };
                    (
                        if ok { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                        ok,
                        res.final_time,
                        states,
                        work,
                        None,
                        json!({"driver": res.driver}),
                    )
                }
                Err(e) => (
                    "SOLVER_ERROR".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_w6_c3_jvp" => {
            let m1 = Arc::new(model.clone());
            let m2 = Arc::clone(&m1);
            let ode = OdeProblem::new(
                model.id.clone(),
                model.n,
                Arc::new(move |t, y, out| {
                    m1.rhs(t, y, out);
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
            )
            .unwrap();
            let mut ws = ComposedJvpDiscreteQuinticWorkspace::new(
                model.n,
                ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
            )
            .unwrap();
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol,
                max_attempts: 100_000,
                ..AdaptiveStepConfig::default()
            };
            match ws.integrate_sampled_observed(&ode, span, y0, grid, &adaptive) {
                Ok((res, states)) => {
                    let ok = res.partial.is_none() && states.len() == grid.len();
                    let c = res.counters;
                    let work = WorkSummary {
                        accepted_steps: Some(res.stats.accepted_steps as u64),
                        rejected_steps: Some(res.stats.rejected_steps as u64),
                        rhs_evals: Some(c.rhs_evaluations),
                        jac_evals: Some(c.jacobian_builds),
                        jvp_evals: Some(c.jvp_calls),
                        factorizations: Some(0),
                        linear_solves: Some(c.linear_solves),
                        linear_iters: Some(c.linear_iterations),
                        output_clipped_steps: Some(0),
                    };
                    (
                        if ok { "COMPLETE_OK" } else { "KRYLOV_EXHAUSTED" }.into(),
                        ok,
                        res.final_time,
                        states,
                        work,
                        None,
                        json!({"driver": res.driver}),
                    )
                }
                Err(e) => (
                    "KRYLOV_EXHAUSTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_rodas5p_events" => {
            let base = build_problem_dense(model);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                ..Default::default()
            };
            if model.id == "E4_high_freq_oscillator_events" {
                let p = base.event(|_t, y| y[0] - 0.25, Direction::Either);
                match Rodas5p::solve(&p, span, y0, &opts) {
                    Ok(sol) => {
                        let ev_times: Vec<f64> = sol.events.iter().map(|e| e.t).collect();
                        let states = extract_states_from_solution(&sol, grid, true);
                        let work = work_from_stats(&sol.stats);
                        (
                            if sol.is_success() { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                            sol.is_success(),
                            sol.t.last().copied().unwrap_or(spec.t0),
                            states,
                            work,
                            Some(json!({"crossings": ev_times, "count": ev_times.len()})),
                            json!({"method": "illinois_sign_change"}),
                        )
                    }
                    Err(e) => (
                        "SOLVER_ERROR".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": e.to_string()}),
                    ),
                }
            } else if model.id == "E5_grazing_double_root_events" {
                let p_a = build_problem_dense(model)
                    .event(|_t, y| (y[0] - 1.0) * (y[0] - 1.0), Direction::Either);
                let p_b = build_problem_dense(model)
                    .event(|_t, y| y[0] - 0.9999, Direction::Either);
                let sa = Rodas5p::solve(&p_a, span, y0, &opts);
                let sb = Rodas5p::solve(&p_b, span, y0, &opts);
                match (sa, sb) {
                    (Ok(sol_a), Ok(sol_b)) => {
                        let ev_a: Vec<f64> = sol_a.events.iter().map(|e| e.t).collect();
                        let ev_b: Vec<f64> = sol_b.events.iter().map(|e| e.t).collect();
                        let states = extract_states_from_solution(&sol_a, grid, true);
                        let work = sum_work(&work_from_stats(&sol_a.stats), &work_from_stats(&sol_b.stats));
                        let ok = sol_a.is_success() && sol_b.is_success() && states.len() == grid.len();
                        let term = if ok {
                            "COMPLETE_OK".to_string()
                        } else if !sol_a.is_success() {
                            classify_solution(&sol_a)
                        } else {
                            classify_solution(&sol_b)
                        };
                        let ta = sol_a.t.last().copied().unwrap_or(spec.t0);
                        let tb = sol_b.t.last().copied().unwrap_or(spec.t0);
                        (
                            term,
                            ok,
                            ta.min(tb),
                            states,
                            work,
                            Some(json!({
                                "event_a_tangent_roots": ev_a,
                                "event_a_count": ev_a.len(),
                                "event_b_substep_double_roots": ev_b,
                                "event_b_count": ev_b.len()
                            })),
                            json!({
                                "method": "illinois_sign_change",
                                "two_solves_due_to_single_event_api": true,
                                "isa_target": "native_x86_64"
                            }),
                        )
                    }
                    _ => (
                        "SOLVER_ERROR".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": "event solve failed", "isa_target": "native_x86_64"}),
                    ),
                }
            } else {
                (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": "not an event case"}),
                )
            }
        }
        "vigilode_poly_events" => {
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                ..Default::default()
            };
            let policy = PolynomialEventPolicy {
                capture_all: true,
                ..Default::default()
            };
            if model.id == "E4_high_freq_oscillator_events" {
                let p = build_problem_dense(model);
                let poly = DeclaredPolynomial::new(vec![EventTerm {
                    coefficient: 1.0,
                    factors: vec![AffineFactor::component(0, 0.25)],
                }])
                .unwrap();
                let espec = PolynomialEventSpec {
                    polynomial: poly,
                    direction: Direction::Either,
                    terminal: false,
                };
                match Rodas5p::solve_polynomial_event(&p, span, y0, &opts, &espec, policy) {
                    Ok(run) => {
                        let ev_times: Vec<f64> = run.solution.events.iter().map(|e| e.t).collect();
                        let states = extract_states_from_solution(&run.solution, grid, true);
                        let work = work_from_stats(&run.solution.stats);
                        (
                            if run.solution.is_success() { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                            run.solution.is_success(),
                            spec.t1,
                            states,
                            work,
                            Some(json!({"crossings": ev_times, "count": ev_times.len()})),
                            json!({"method": "polynomial_exact_isolation", "inspected_steps": run.trace.inspected_steps}),
                        )
                    }
                    Err(e) => (
                        "SOLVER_ERROR".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": e.to_string()}),
                    ),
                }
            } else if model.id == "E5_grazing_double_root_events" {
                let p_a = build_problem_dense(model);
                let poly_a = DeclaredPolynomial::new(vec![EventTerm {
                    coefficient: 1.0,
                    factors: vec![
                        AffineFactor::component(0, 1.0),
                        AffineFactor::component(0, 1.0),
                    ],
                }])
                .unwrap();
                let spec_a = PolynomialEventSpec {
                    polynomial: poly_a,
                    direction: Direction::Either,
                    terminal: false,
                };
                let p_b = build_problem_dense(model);
                let poly_b = DeclaredPolynomial::new(vec![EventTerm {
                    coefficient: 1.0,
                    factors: vec![AffineFactor::component(0, 0.9999)],
                }])
                .unwrap();
                let spec_b = PolynomialEventSpec {
                    polynomial: poly_b,
                    direction: Direction::Either,
                    terminal: false,
                };
                let ra = Rodas5p::solve_polynomial_event(&p_a, span, y0, &opts, &spec_a, policy);
                let rb = Rodas5p::solve_polynomial_event(&p_b, span, y0, &opts, &spec_b, policy);
                match (ra, rb) {
                    (Ok(run_a), Ok(run_b)) => {
                        let ev_a: Vec<f64> = run_a.solution.events.iter().map(|e| e.t).collect();
                        let ev_b: Vec<f64> = run_b.solution.events.iter().map(|e| e.t).collect();
                        let states = extract_states_from_solution(&run_a.solution, grid, true);
                        let work = sum_work(
                            &work_from_stats(&run_a.solution.stats),
                            &work_from_stats(&run_b.solution.stats),
                        );
                        let ok = run_a.solution.is_success()
                            && run_b.solution.is_success()
                            && states.len() == grid.len();
                        let term = if ok {
                            "COMPLETE_OK".to_string()
                        } else if !run_a.solution.is_success() {
                            classify_solution(&run_a.solution)
                        } else {
                            classify_solution(&run_b.solution)
                        };
                        let ta = run_a.solution.t.last().copied().unwrap_or(spec.t0);
                        let tb = run_b.solution.t.last().copied().unwrap_or(spec.t0);
                        (
                            term,
                            ok,
                            ta.min(tb),
                            states,
                            work,
                            Some(json!({
                                "event_a_tangent_roots": ev_a,
                                "event_a_count": ev_a.len(),
                                "event_b_substep_double_roots": ev_b,
                                "event_b_count": ev_b.len()
                            })),
                            json!({
                                "method": "polynomial_exact_isolation",
                                "two_solves_due_to_single_event_api": true,
                                "isa_target": "native_x86_64"
                            }),
                        )
                    }
                    _ => (
                        "SOLVER_ERROR".into(),
                        false,
                        spec.t0,
                        Vec::new(),
                        WorkSummary::default(),
                        None,
                        json!({"error": "poly event solve failed", "isa_target": "native_x86_64"}),
                    ),
                }
            } else {
                (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": "not an event case"}),
                )
            }
        }
        "vigilode_rodas5p_banded_unhoisted" => {
            let mut m_un = model.clone();
            m_un.hoist_c1c2 = false;
            match build_problem_banded(&m_un) {
                Ok(p) => {
                    let opts = Options {
                        rtol,
                        atol: Atol::Scalar(atol),
                        max_steps: 100_000,
                        dense_output: true,
                        interior_error: InteriorError::WFilteredEnforce,
                        ..Default::default()
                    };
                    match Rodas5p::solve(&p, span, y0, &opts) {
                        Ok(sol) => {
                            let ok = sol.is_success();
                            let term = classify_solution(&sol);
                            let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                            let states = extract_states_from_solution(&sol, grid, true);
                            let work = work_from_stats(&sol.stats);
                            (
                                term,
                                ok && states.len() == grid.len(),
                                t_end,
                                states,
                                work,
                                None,
                                json!({"driver_id": sol.stats.route.driver_id, "hoist_c1c2": false}),
                            )
                        }
                        Err(e) => (
                            "SOLVER_ERROR".into(),
                            false,
                            spec.t0,
                            Vec::new(),
                            WorkSummary::default(),
                            None,
                            json!({"error": e.to_string(), "hoist_c1c2": false}),
                        ),
                    }
                }
                Err(e) => (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e}),
                ),
            }
        }
        "vigilode_reg_mass_fast" => {
            // RL-N12 B6: L2_structured arm routed through MethodRegistry explicit RL-N2 variant.
            let p = build_problem_dense(model);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                ..Default::default()
            };
            let params = MethodParams {
                opt_in_route: Rodas5pOptInRoute::MassFast {
                    fallback_to_shipped: false,
                },
                ..MethodParams::default()
            };
            match MethodRegistry::route_with(&p, &opts, &MethodChoice::Explicit("rodas5p"), &params)
                .map_err(|e| e.to_string())
                .and_then(|plan| {
                    MethodRegistry::solve(&p, span, y0, &opts, &plan).map_err(|e| e.to_string())
                })
            {
                Ok(msol) => {
                    let route_id = msol.view().route().id().to_string();
                    let entry = msol.view().executed_entry_point().map(str::to_string);
                    let client = msol.view().executed_stage_client().map(str::to_string);
                    match msol.into_result() {
                        MethodResult::Rodas5p(sol) => {
                            let ok = sol.is_success();
                            let term = classify_solution(&sol);
                            let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                            let states = extract_states_from_solution(&sol, grid, true);
                            let work = work_from_stats(&sol.stats);
                            (
                                term,
                                ok && states.len() == grid.len(),
                                t_end,
                                states,
                                work,
                                None,
                                json!({
                                    "registered_route": route_id,
                                    "executed_entry_point": entry,
                                    "executed_stage_client": client,
                                    "driver_id": sol.stats.route.driver_id,
                                }),
                            )
                        }
                        _ => (
                            "SOLVER_ERROR".into(),
                            false,
                            spec.t0,
                            Vec::new(),
                            WorkSummary::default(),
                            None,
                            json!({"error": "unexpected MethodResult variant"}),
                        ),
                    }
                }
                Err(e) => (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        "vigilode_reg_sparse_dense" => {
            // RL-N12 B6: L2_structured arm routed through MethodRegistry explicit RL-N2 variant.
            match build_problem_sparse(model) {
                Ok((p, _)) => {
                    let opts = Options {
                        rtol,
                        atol: Atol::Scalar(atol),
                        max_steps: 100_000,
                        dense_output: true,
                        interior_error: InteriorError::WFilteredEnforce,
                        ..Default::default()
                    };
                    let params = MethodParams {
                        opt_in_route: Rodas5pOptInRoute::SparseDirectDense {
                            path: SparseLuPath::default(),
                            fallback_to_shipped: false,
                        },
                        ..MethodParams::default()
                    };
                    match MethodRegistry::route_with(
                        &p,
                        &opts,
                        &MethodChoice::Explicit("rodas5p"),
                        &params,
                    )
                    .map_err(|e| e.to_string())
                    .and_then(|plan| {
                        MethodRegistry::solve(&p, span, y0, &opts, &plan).map_err(|e| e.to_string())
                    })
                    {
                        Ok(msol) => {
                            let route_id = msol.view().route().id().to_string();
                            let entry = msol.view().executed_entry_point().map(str::to_string);
                            let client = msol.view().executed_stage_client().map(str::to_string);
                            match msol.into_result() {
                                MethodResult::Rodas5p(sol) => {
                                    let ok = sol.is_success();
                                    let term = classify_solution(&sol);
                                    let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                                    let states = extract_states_from_solution(&sol, grid, true);
                                    let work = work_from_stats(&sol.stats);
                                    (
                                        term,
                                        ok && states.len() == grid.len(),
                                        t_end,
                                        states,
                                        work,
                                        None,
                                        json!({
                                            "registered_route": route_id,
                                            "executed_entry_point": entry,
                                            "executed_stage_client": client,
                                            "driver_id": sol.stats.route.driver_id,
                                        }),
                                    )
                                }
                                _ => (
                                    "SOLVER_ERROR".into(),
                                    false,
                                    spec.t0,
                                    Vec::new(),
                                    WorkSummary::default(),
                                    None,
                                    json!({"error": "unexpected MethodResult variant"}),
                                ),
                            }
                        }
                        Err(e) => (
                            "UNSUPPORTED".into(),
                            false,
                            spec.t0,
                            Vec::new(),
                            WorkSummary::default(),
                            None,
                            json!({"error": e.to_string()}),
                        ),
                    }
                }
                Err(e) => (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e}),
                ),
            }
        }
        "vigilode_reg_mf_column_tested_fast" => {
            // RL-N12 B6: L2_structured arm routed through MethodRegistry explicit RL-N2 variant.
            let p = build_problem_jvp(model);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                max_steps: 100_000,
                dense_output: false,
                interior_error: InteriorError::Off,
                ..Default::default()
            };
            let params = MethodParams {
                opt_in_route: Rodas5pOptInRoute::MatrixFreeRegistered {
                    fallback_to_shipped: false,
                },
                ..MethodParams::default()
            };
            match MethodRegistry::route_with(&p, &opts, &MethodChoice::Explicit("rodas5p"), &params)
                .map_err(|e| e.to_string())
                .and_then(|plan| {
                    MethodRegistry::solve(&p, span, y0, &opts, &plan).map_err(|e| e.to_string())
                })
            {
                Ok(msol) => {
                    let route_id = msol.view().route().id().to_string();
                    let entry = msol.view().executed_entry_point().map(str::to_string);
                    let client = msol.view().executed_stage_client().map(str::to_string);
                    match msol.into_result() {
                        MethodResult::Rodas5p(sol) => {
                            let ok = sol.is_success();
                            let term = classify_solution(&sol);
                            let t_end = sol.t.last().copied().unwrap_or(spec.t0);
                            let states = if grid.len() <= 2 {
                                vec![y0.to_vec(), sol.final_state().map(|s| s.to_vec()).unwrap_or_default()]
                            } else {
                                extract_states_from_solution(&sol, grid, false)
                            };
                            let work = work_from_stats(&sol.stats);
                            (
                                term,
                                ok,
                                t_end,
                                states,
                                work,
                                None,
                                json!({
                                    "registered_route": route_id,
                                    "executed_entry_point": entry,
                                    "executed_stage_client": client,
                                    "driver_id": sol.stats.route.driver_id,
                                    "inner_rtol": "routed_1e-10",
                                }),
                            )
                        }
                        _ => (
                            "SOLVER_ERROR".into(),
                            false,
                            spec.t0,
                            Vec::new(),
                            WorkSummary::default(),
                            None,
                            json!({"error": "unexpected MethodResult variant"}),
                        ),
                    }
                }
                Err(e) => (
                    "UNSUPPORTED".into(),
                    false,
                    spec.t0,
                    Vec::new(),
                    WorkSummary::default(),
                    None,
                    json!({"error": e.to_string()}),
                ),
            }
        }
        other => (
            "UNSUPPORTED".into(),
            false,
            spec.t0,
            Vec::new(),
            WorkSummary::default(),
            None,
            json!({"error": format!("unknown vigilode arm {other}")}),
        ),
    }
}

pub fn run_vigilode(
    arm: &str,
    spec: &CaseSpec,
    rtol: f64,
    warmups: usize,
    repeats: usize,
    alloc_mode: bool,
    reuse_mode: bool,
) -> RunRecord {
    run_vigilode_with_hoist(arm, spec, rtol, warmups, repeats, alloc_mode, reuse_mode, true)
}

#[allow(clippy::too_many_arguments)]
pub fn run_vigilode_with_hoist(
    arm: &str,
    spec: &CaseSpec,
    rtol: f64,
    warmups: usize,
    repeats: usize,
    alloc_mode: bool,
    reuse_mode: bool,
    hoist_c1c2: bool,
) -> RunRecord {
    let model = PhysModel::from_spec_with_hoist(spec, hoist_c1c2);
    let atol = spec.atol_for(rtol);

    if (reuse_mode || alloc_mode) && arm == "vigilode_rodas5p_prepared_sparse" {
        let mut setup_alloc_calls = None;
        let mut setup_alloc_bytes = None;
        if alloc_mode {
            crate::alloc_hook::reset_and_start();
        }
        let b_seq: Vec<f64> = if reuse_mode {
            spec.params
                .get("b_reuse_seq")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_else(|| vec![2.8, 2.9, 3.0, 3.1, 3.2])
        } else {
            vec![spec.params.get("b").and_then(Value::as_f64).unwrap_or(3.0)]
        };
        let b_nom = spec
            .params
            .get("b")
            .and_then(Value::as_f64)
            .unwrap_or(3.0);
        let nom_idx = b_seq
            .iter()
            .position(|&b| (b - b_nom).abs() <= 1.0e-12)
            .unwrap_or(b_seq.len().saturating_sub(1));
        let rows = model.sparsity_rows();
        let client_pat = match ClientPattern::from_rows(model.n, &rows) {
            Ok(p) => p,
            Err(e) => {
                if alloc_mode {
                    let _ = crate::alloc_hook::stop_and_read();
                }
                return RunRecord {
                    arm: arm.into(),
                    language: "rust_vigilode".into(),
                    league: "L2_structured".into(),
                    case_id: spec.id.clone(),
                    rtol,
                    atol,
                    terminal_state: "SOLVER_ERROR".into(),
                    reached_t_end: false,
                    t_reached: spec.t0,
                    warm_single_solve_seconds: None,
                    timed_samples_seconds: Vec::new(),
                    warmup_wall_seconds: None,
                    cold_process_seconds: None,
                    workspace_reuse_solve_seconds: None,
                    states: Vec::new(),
                    work: WorkSummary::default(),
                    alloc_calls: None,
                    alloc_bytes: None,
                    events: None,
                    diagnostics: json!({"error": e.to_string(), "mode": "reuse"}),
                };
            }
        };
        let mut client = match SparseLuStageClient::with_path(&client_pat, SparseLuPath::default()) {
            Ok(c) => c,
            Err(e) => {
                if alloc_mode {
                    let _ = crate::alloc_hook::stop_and_read();
                }
                return RunRecord {
                    arm: arm.into(),
                    language: "rust_vigilode".into(),
                    league: "L2_structured".into(),
                    case_id: spec.id.clone(),
                    rtol,
                    atol,
                    terminal_state: "SOLVER_ERROR".into(),
                    reached_t_end: false,
                    t_reached: spec.t0,
                    warm_single_solve_seconds: None,
                    timed_samples_seconds: Vec::new(),
                    warmup_wall_seconds: None,
                    cold_process_seconds: None,
                    workspace_reuse_solve_seconds: None,
                    states: Vec::new(),
                    work: WorkSummary::default(),
                    alloc_calls: None,
                    alloc_bytes: None,
                    events: None,
                    diagnostics: json!({"error": e.to_string(), "mode": "reuse"}),
                };
            }
        };
        let opts = Options {
            rtol,
            atol: Atol::Scalar(atol),
            max_steps: 100_000,
            dense_output: false,
            ..Default::default()
        };
        let mut problems = Vec::with_capacity(b_seq.len());
        for &b in &b_seq {
            match build_problem_sparse(&model.with_b(b)) {
                Ok((p, _)) => problems.push(p),
                Err(e) => {
                    return RunRecord {
                        arm: arm.into(),
                        language: "rust_vigilode".into(),
                        league: "L2_structured".into(),
                        case_id: spec.id.clone(),
                        rtol,
                        atol,
                        terminal_state: "SOLVER_ERROR".into(),
                        reached_t_end: false,
                        t_reached: spec.t0,
                        warm_single_solve_seconds: None,
                        timed_samples_seconds: Vec::new(),
                        warmup_wall_seconds: None,
                        cold_process_seconds: None,
                        workspace_reuse_solve_seconds: None,
                        states: Vec::new(),
                        work: WorkSummary::default(),
                        alloc_calls: None,
                        alloc_bytes: None,
                        events: None,
                        diagnostics: json!({"error": e, "mode": "reuse"}),
                    };
                }
            }
        }

        // Mandatory 1 untimed priming solve outside timed sweeps (populates symbolic LU analysis)
        let t_w = Instant::now();
        let mut ok_all = true;
        match Rodas5p::solve_prepared_sparse(&problems[0], (spec.t0, spec.t1), &spec.y0, &opts, client) {
            Ok((sol, c)) => {
                if !sol.is_success() {
                    ok_all = false;
                }
                client = c;
            }
            Err(e) => {
                if alloc_mode {
                    let _ = crate::alloc_hook::stop_and_read();
                }
                return RunRecord {
                    arm: arm.into(),
                    language: "rust_vigilode".into(),
                    league: "L2_structured".into(),
                    case_id: spec.id.clone(),
                    rtol,
                    atol,
                    terminal_state: "SOLVER_ERROR".into(),
                    reached_t_end: false,
                    t_reached: spec.t0,
                    warm_single_solve_seconds: None,
                    timed_samples_seconds: Vec::new(),
                    warmup_wall_seconds: Some(t_w.elapsed().as_secs_f64()),
                    cold_process_seconds: None,
                    workspace_reuse_solve_seconds: None,
                    states: Vec::new(),
                    work: WorkSummary::default(),
                    alloc_calls: None,
                    alloc_bytes: None,
                    events: None,
                    diagnostics: json!({"error": e.to_string(), "phase": "priming"}),
                };
            }
        }

        if alloc_mode {
            let (sc, sb) = crate::alloc_hook::stop_and_read();
            setup_alloc_calls = Some(sc);
            setup_alloc_bytes = Some(sb);
        }

        for _ in 0..warmups {
            for p in &problems {
                match Rodas5p::solve_prepared_sparse(p, (spec.t0, spec.t1), &spec.y0, &opts, client)
                {
                    Ok((sol, c)) => {
                        if !sol.is_success() {
                            ok_all = false;
                        }
                        client = c;
                    }
                    Err(_) => {
                        ok_all = false;
                        client = SparseLuStageClient::with_path(&client_pat, SparseLuPath::default())
                            .unwrap();
                    }
                }
            }
        }
        let warmup_s = t_w.elapsed().as_secs_f64();

        if alloc_mode {
            crate::alloc_hook::reset_and_start();
            let res = Rodas5p::solve_prepared_sparse(
                &problems[nom_idx],
                (spec.t0, spec.t1),
                &spec.y0,
                &opts,
                client,
            );
            let (calls, bytes) = crate::alloc_hook::stop_and_read();
            return match res {
                Ok((sol, _c)) => {
                    let yf = sol.final_state().map(|s| s.to_vec()).unwrap_or_default();
                    RunRecord {
                        arm: arm.into(),
                        language: "rust_vigilode".into(),
                        league: "L2_structured".into(),
                        case_id: spec.id.clone(),
                        rtol,
                        atol,
                        terminal_state: classify_solution(&sol),
                        reached_t_end: sol.is_success(),
                        t_reached: sol.t.last().copied().unwrap_or(spec.t0),
                        warm_single_solve_seconds: None,
                        timed_samples_seconds: Vec::new(),
                        warmup_wall_seconds: Some(warmup_s),
                        cold_process_seconds: None,
                        workspace_reuse_solve_seconds: None,
                        states: vec![spec.y0.clone(), yf],
                        work: work_from_stats(&sol.stats),
                        alloc_calls: Some(calls),
                        alloc_bytes: Some(bytes),
                        events: None,
                        diagnostics: json!({
                            "reuse_mode": reuse_mode,
                            "reuse_semantics": "symbolic_factor_reuse",
                            "b_nominal": b_nom,
                            "endpoint_only": true,
                            "setup_alloc_calls": setup_alloc_calls,
                            "setup_alloc_bytes": setup_alloc_bytes,
                            "isa_target": "native_x86_64"
                        }),
                    }
                }
                Err(e) => RunRecord {
                    arm: arm.into(),
                    language: "rust_vigilode".into(),
                    league: "L2_structured".into(),
                    case_id: spec.id.clone(),
                    rtol,
                    atol,
                    terminal_state: "SOLVER_ERROR".into(),
                    reached_t_end: false,
                    t_reached: spec.t0,
                    warm_single_solve_seconds: None,
                    timed_samples_seconds: Vec::new(),
                    warmup_wall_seconds: Some(warmup_s),
                    cold_process_seconds: None,
                    workspace_reuse_solve_seconds: None,
                    states: Vec::new(),
                    work: WorkSummary::default(),
                    alloc_calls: Some(calls),
                    alloc_bytes: Some(bytes),
                    events: None,
                    diagnostics: json!({"error": e.to_string(), "mode": "alloc_reuse"}),
                },
            };
        }

        let mut samples = Vec::with_capacity(repeats);
        let mut nom_samples = Vec::with_capacity(repeats);
        let mut nom_states = Vec::new();
        let mut nom_work = WorkSummary::default();
        let mut fail_term = String::from("COMPLETE_OK");
        let mut fail_t = spec.t1;
        for _ in 0..repeats.max(1) {
            let t0 = Instant::now();
            for (idx, p) in problems.iter().enumerate() {
                let tb = Instant::now();
                match Rodas5p::solve_prepared_sparse(p, (spec.t0, spec.t1), &spec.y0, &opts, client) {
                    Ok((sol, c)) => {
                        let dt_b = tb.elapsed().as_secs_f64();
                        if !sol.is_success() {
                            ok_all = false;
                            fail_term = classify_solution(&sol);
                            fail_t = sol.t.last().copied().unwrap_or(spec.t0);
                        }
                        if idx == nom_idx {
                            nom_samples.push(dt_b);
                            let yf = sol.final_state().map(|s| s.to_vec()).unwrap_or_default();
                            nom_states = vec![spec.y0.clone(), yf];
                            nom_work = work_from_stats(&sol.stats);
                        }
                        client = c;
                    }
                    Err(_) => {
                        ok_all = false;
                        fail_term = "SOLVER_ERROR".into();
                        fail_t = spec.t0;
                        client = SparseLuStageClient::with_path(&client_pat, SparseLuPath::default())
                            .unwrap();
                        break;
                    }
                }
            }
            samples.push(t0.elapsed().as_secs_f64() / (problems.len() as f64));
            if !ok_all {
                break;
            }
        }
        return RunRecord {
            arm: arm.into(),
            language: "rust_vigilode".into(),
            league: "L2_structured".into(),
            case_id: spec.id.clone(),
            rtol,
            atol,
            terminal_state: if ok_all { "COMPLETE_OK".into() } else { fail_term },
            reached_t_end: ok_all,
            t_reached: if ok_all { spec.t1 } else { fail_t },
            warm_single_solve_seconds: if ok_all && !nom_samples.is_empty() {
                Some(crate::median_f64(&nom_samples))
            } else {
                None
            },
            timed_samples_seconds: if ok_all { samples.clone() } else { Vec::new() },
            warmup_wall_seconds: Some(warmup_s),
            cold_process_seconds: None,
            workspace_reuse_solve_seconds: if ok_all {
                Some(crate::median_f64(&samples))
            } else {
                None
            },
            states: nom_states,
            work: nom_work,
            alloc_calls: None,
            alloc_bytes: None,
            events: None,
            diagnostics: json!({
                "mode": "reuse",
                "reuse_semantics": "symbolic_factor_reuse",
                "isa_target": "native_x86_64",
                "reuse_sequence_len": problems.len(),
                "b_nominal": b_nom,
                "endpoint_only": true,
                "timing_scope": "solve_prepared_sparse_prebuilt_problems_and_client"
            }),
        };
    }

    let t_w = Instant::now();
    for _ in 0..warmups {
        let _ = solve_once_vigilode(arm, &model, spec, rtol, atol);
    }
    let warmup_s = t_w.elapsed().as_secs_f64();

    if alloc_mode {
        crate::alloc_hook::reset_and_start();
        let (term, ok, t_end, states, work, events, diag) =
            solve_once_vigilode(arm, &model, spec, rtol, atol);
        let (calls, bytes) = crate::alloc_hook::stop_and_read();
        return RunRecord {
            arm: arm.into(),
            language: "rust_vigilode".into(),
            league: league_for_arm(arm).into(),
            case_id: spec.id.clone(),
            rtol,
            atol,
            terminal_state: term,
            reached_t_end: ok,
            t_reached: t_end,
            warm_single_solve_seconds: None,
            timed_samples_seconds: Vec::new(),
            warmup_wall_seconds: Some(warmup_s),
            cold_process_seconds: None,
            workspace_reuse_solve_seconds: None,
            states,
            work,
            alloc_calls: Some(calls),
            alloc_bytes: Some(bytes),
            events,
            diagnostics: diag,
        };
    }

    let mut samples = Vec::with_capacity(repeats);
    let mut final_term = String::from("COMPLETE_OK");
    let mut final_ok = true;
    let mut final_t = spec.t1;
    let mut final_states = Vec::new();
    let mut final_work = WorkSummary::default();
    let mut final_events = None;
    let mut final_diag = Value::Null;
    for _ in 0..repeats.max(1) {
        let t0 = Instant::now();
        let (term, ok, t_end, states, work, events, diag) =
            solve_once_vigilode(arm, &model, spec, rtol, atol);
        samples.push(t0.elapsed().as_secs_f64());
        if !ok {
            final_ok = false;
            final_term = term;
            final_t = t_end;
        }
        final_states = states;
        final_work = work;
        final_events = events;
        final_diag = diag;
    }

    RunRecord {
        arm: arm.into(),
        language: "rust_vigilode".into(),
        league: league_for_arm(arm).into(),
        case_id: spec.id.clone(),
        rtol,
        atol,
        terminal_state: final_term,
        reached_t_end: final_ok,
        t_reached: final_t,
        warm_single_solve_seconds: if final_ok {
            Some(crate::median_f64(&samples))
        } else {
            None
        },
        timed_samples_seconds: samples,
        warmup_wall_seconds: Some(warmup_s),
        cold_process_seconds: None,
        workspace_reuse_solve_seconds: None,
        states: final_states,
        work: final_work,
        alloc_calls: None,
        alloc_bytes: None,
        events: final_events,
        diagnostics: final_diag,
    }
}
