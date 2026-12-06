//! Diffsol 0.16.1 (`faer` backend) Rust-vs-Rust comparator arms.
//!
//! Includes genuine graph-coloring + symbolic `FaerSparseLU` reuse in `--mode reuse`,
//! closure-level RHS/JVP counters, wall-cap guard, and preconstructed `Arc<PhysModel>`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use diffsol::{
    DenseMatrix as _, FaerLU, FaerMat, FaerSparseLU, FaerSparseMat, MatrixCommon, OdeBuilder,
    OdeSolverMethod, OdeSolverState as _, VectorHost,
};
use serde_json::{Value, json};

use crate::models::{CaseSpec, PhysModel};
use crate::{RunRecord, WorkSummary};

fn diffsol_work(
    s: &diffsol::ode_solver::OdeSolverStatistics,
    rhs_evals: u64,
    jvp_evals: u64,
) -> WorkSummary {
    WorkSummary {
        accepted_steps: Some(s.number_of_steps as u64),
        rejected_steps: Some(
            (s.number_of_error_test_failures + s.number_of_nonlinear_solver_fails) as u64,
        ),
        rhs_evals: Some(rhs_evals),
        jac_evals: Some(s.number_of_linear_solver_setups as u64),
        jvp_evals: Some(jvp_evals),
        factorizations: Some(s.number_of_linear_solver_setups as u64),
        linear_solves: Some(s.number_of_nonlinear_solver_iterations as u64),
        linear_iters: None,
        output_clipped_steps: Some(0),
    }
}

fn diffsol_work_delta(
    before: &diffsol::ode_solver::OdeSolverStatistics,
    after: &diffsol::ode_solver::OdeSolverStatistics,
    rhs_evals: u64,
    jvp_evals: u64,
) -> WorkSummary {
    let d_steps = after.number_of_steps.saturating_sub(before.number_of_steps) as u64;
    let d_err = after
        .number_of_error_test_failures
        .saturating_sub(before.number_of_error_test_failures) as u64;
    let d_nlf = after
        .number_of_nonlinear_solver_fails
        .saturating_sub(before.number_of_nonlinear_solver_fails) as u64;
    let d_lu = after
        .number_of_linear_solver_setups
        .saturating_sub(before.number_of_linear_solver_setups) as u64;
    let d_nli = after
        .number_of_nonlinear_solver_iterations
        .saturating_sub(before.number_of_nonlinear_solver_iterations) as u64;
    WorkSummary {
        accepted_steps: Some(d_steps),
        rejected_steps: Some(d_err + d_nlf),
        rhs_evals: Some(rhs_evals),
        jac_evals: Some(d_lu),
        jvp_evals: Some(jvp_evals),
        factorizations: Some(d_lu),
        linear_solves: Some(d_nli),
        linear_iters: None,
        output_clipped_steps: Some(0),
    }
}

#[allow(clippy::too_many_arguments)]
fn solve_once_diffsol(
    arm: &str,
    model: &Arc<PhysModel>,
    spec: &CaseSpec,
    rtol: f64,
    atol: f64,
    wall_cap: f64,
) -> (String, bool, f64, Vec<Vec<f64>>, WorkSummary, Value) {
    let n = model.n;
    let grid = &spec.t_eval;
    let t0 = spec.t0;
    let y0 = spec.y0.clone();
    let m1 = Arc::clone(model);
    let m2 = Arc::clone(model);
    let rhs_cnt = Arc::new(AtomicU64::new(0));
    let jvp_cnt = Arc::new(AtomicU64::new(0));
    let wall_hit = Arc::new(AtomicBool::new(false));
    let t_start = Instant::now();

    let rc1 = Arc::clone(&rhs_cnt);
    let wh1 = Arc::clone(&wall_hit);
    let jc1 = Arc::clone(&jvp_cnt);
    let wh2 = Arc::clone(&wall_hit);

    macro_rules! run_implicit {
        ($mat:ty, $coloring:expr, $method:ident, $lu:ty) => {{
            let built = OdeBuilder::<$mat>::new()
                .t0(t0)
                .rtol(rtol)
                .atol(vec![atol; n])
                .use_coloring($coloring)
                .rhs_implicit(
                    move |x, _p, t, out| {
                        let c = rc1.fetch_add(1, Ordering::Relaxed);
                        if wall_cap > 0.0 && (c & 63) == 63 && t_start.elapsed().as_secs_f64() > wall_cap {
                            wh1.store(true, Ordering::Relaxed);
                            out.as_mut_slice().fill(f64::NAN);
                            return;
                        }
                        m1.rhs(t, x.as_slice(), out.as_mut_slice());
                    },
                    move |x, _p, t, v, out| {
                        let c = jc1.fetch_add(1, Ordering::Relaxed);
                        if wall_cap > 0.0 && (c & 63) == 63 && t_start.elapsed().as_secs_f64() > wall_cap {
                            wh2.store(true, Ordering::Relaxed);
                            out.as_mut_slice().fill(f64::NAN);
                            return;
                        }
                        m2.jvp(t, x.as_slice(), v.as_slice(), out.as_mut_slice());
                    },
                )
                .init(move |_p, _t, out| out.as_mut_slice().copy_from_slice(&y0), n)
                .build();
            let problem = match built {
                Ok(p) => p,
                Err(e) => {
                    return (
                        "SOLVER_ERROR".into(),
                        false,
                        t0,
                        Vec::new(),
                        WorkSummary::default(),
                        json!({"error": e.to_string()}),
                    );
                }
            };
            let mut solver = match problem.$method::<$lu>() {
                Ok(s) => s,
                Err(e) => {
                    return (
                        "SOLVER_ERROR".into(),
                        false,
                        t0,
                        Vec::new(),
                        WorkSummary::default(),
                        json!({"error": e.to_string()}),
                    );
                }
            };
            let res = solver.solve_dense(grid);
            let stats = solver.get_statistics().clone();
            let t_actual = solver.state().t;
            let work = diffsol_work(
                &stats,
                rhs_cnt.load(Ordering::Relaxed),
                jvp_cnt.load(Ordering::Relaxed),
            );
            if wall_hit.load(Ordering::Relaxed)
                || (wall_cap > 0.0 && t_start.elapsed().as_secs_f64() > wall_cap)
            {
                return (
                    "TIMEOUT_INCOMPLETE".into(),
                    false,
                    t_actual,
                    Vec::new(),
                    work,
                    json!({"timeout_s": wall_cap, "isa_target": "native_x86_64"}),
                );
            }
            match res {
                Ok((mat, _stop)) => {
                    let states: Vec<Vec<f64>> = (0..mat.ncols())
                        .map(|k| (0..n).map(|i| mat.get_index(i, k)).collect())
                        .collect();
                    let ok = states.len() == grid.len()
                        && states
                            .iter()
                            .all(|row| row.iter().all(|v| v.is_finite()));
                    let term = if ok {
                        "COMPLETE_OK"
                    } else {
                        "STAGNATION"
                    };
                    (
                        term.into(),
                        ok,
                        if ok { spec.t1 } else { t_actual },
                        states,
                        work,
                        json!({
                            "diffsol_stats": stats,
                            "isa_target": "native_x86_64",
                            "timer_scope": "solver_build_integrate_and_output_preconstructed_model"
                        }),
                    )
                }
                Err(e) => (
                    "STAGNATION".into(),
                    false,
                    t_actual,
                    Vec::new(),
                    work,
                    json!({"error": e.to_string(), "isa_target": "native_x86_64"}),
                ),
            }
        }};
    }

    match arm {
        "diffsol_bdf_dense" => run_implicit!(FaerMat<f64>, false, bdf, FaerLU<f64>),
        "diffsol_bdf_sparse" => run_implicit!(FaerSparseMat<f64>, true, bdf, FaerSparseLU<f64>),
        "diffsol_tr_bdf2_dense" => run_implicit!(FaerMat<f64>, false, tr_bdf2, FaerLU<f64>),
        "diffsol_tr_bdf2_sparse" => {
            run_implicit!(FaerSparseMat<f64>, true, tr_bdf2, FaerSparseLU<f64>)
        }
        "diffsol_esdirk34_dense" => run_implicit!(FaerMat<f64>, false, esdirk34, FaerLU<f64>),
        "diffsol_esdirk34_sparse" => {
            run_implicit!(FaerSparseMat<f64>, true, esdirk34, FaerSparseLU<f64>)
        }
        "diffsol_tsit45" => {
            let built = OdeBuilder::<FaerMat<f64>>::new()
                .t0(t0)
                .rtol(rtol)
                .atol(vec![atol; n])
                .rhs(move |x, _p, t, out| {
                    let c = rc1.fetch_add(1, Ordering::Relaxed);
                    if wall_cap > 0.0 && (c & 63) == 63 && t_start.elapsed().as_secs_f64() > wall_cap {
                        wh1.store(true, Ordering::Relaxed);
                        out.as_mut_slice().fill(f64::NAN);
                        return;
                    }
                    m1.rhs(t, x.as_slice(), out.as_mut_slice());
                })
                .init(move |_p, _t, out| out.as_mut_slice().copy_from_slice(&y0), n)
                .build();
            let problem = match built {
                Ok(p) => p,
                Err(e) => {
                    return (
                        "SOLVER_ERROR".into(),
                        false,
                        t0,
                        Vec::new(),
                        WorkSummary::default(),
                        json!({"error": e.to_string()}),
                    );
                }
            };
            let mut solver = match problem.tsit45() {
                Ok(s) => s,
                Err(e) => {
                    return (
                        "SOLVER_ERROR".into(),
                        false,
                        t0,
                        Vec::new(),
                        WorkSummary::default(),
                        json!({"error": e.to_string()}),
                    );
                }
            };
            let res = solver.solve_dense(grid);
            let stats = solver.get_statistics().clone();
            let t_actual = solver.state().t;
            let work = diffsol_work(&stats, rhs_cnt.load(Ordering::Relaxed), 0);
            if wall_hit.load(Ordering::Relaxed)
                || (wall_cap > 0.0 && t_start.elapsed().as_secs_f64() > wall_cap)
            {
                return (
                    "TIMEOUT_INCOMPLETE".into(),
                    false,
                    t_actual,
                    Vec::new(),
                    work,
                    json!({"timeout_s": wall_cap, "isa_target": "native_x86_64"}),
                );
            }
            match res {
                Ok((mat, _stop)) => {
                    let states: Vec<Vec<f64>> = (0..mat.ncols())
                        .map(|k| (0..n).map(|i| mat.get_index(i, k)).collect())
                        .collect();
                    let ok = states.len() == grid.len()
                        && states.iter().all(|row| row.iter().all(|v| v.is_finite()));
                    (
                        if ok { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                        ok,
                        if ok { spec.t1 } else { t_actual },
                        states,
                        work,
                        json!({"diffsol_stats": stats, "isa_target": "native_x86_64"}),
                    )
                }
                Err(e) => (
                    "STAGNATION".into(),
                    false,
                    t_actual,
                    Vec::new(),
                    work,
                    json!({"error": e.to_string(), "isa_target": "native_x86_64"}),
                ),
            }
        }
        "diffsol_bdf_mass" => {
            let Some(mass) = model.mass_matrix() else {
                return (
                    "UNSUPPORTED".into(),
                    false,
                    t0,
                    Vec::new(),
                    WorkSummary::default(),
                    json!({"error": "case has no mass matrix"}),
                );
            };
            let built = OdeBuilder::<FaerMat<f64>>::new()
                .t0(t0)
                .rtol(rtol)
                .atol(vec![atol; n])
                .rhs_implicit(
                    move |x, _p, t, out| {
                        let c = rc1.fetch_add(1, Ordering::Relaxed);
                        if wall_cap > 0.0 && (c & 63) == 63 && t_start.elapsed().as_secs_f64() > wall_cap {
                            wh1.store(true, Ordering::Relaxed);
                            out.as_mut_slice().fill(f64::NAN);
                            return;
                        }
                        m1.rhs(t, x.as_slice(), out.as_mut_slice());
                    },
                    move |x, _p, t, v, out| {
                        jc1.fetch_add(1, Ordering::Relaxed);
                        m2.jvp(t, x.as_slice(), v.as_slice(), out.as_mut_slice());
                    },
                )
                .mass(move |v, _p, _t, beta, y| {
                    let vs = v.as_slice();
                    let ys = y.as_mut_slice();
                    for i in 0..n {
                        let mut acc = 0.0;
                        for j in 0..n {
                            acc += mass[i * n + j] * vs[j];
                        }
                        ys[i] = acc + beta * ys[i];
                    }
                })
                .init(move |_p, _t, out| out.as_mut_slice().copy_from_slice(&y0), n)
                .build();
            let problem = match built {
                Ok(p) => p,
                Err(e) => {
                    return (
                        "SOLVER_ERROR".into(),
                        false,
                        t0,
                        Vec::new(),
                        WorkSummary::default(),
                        json!({"error": e.to_string()}),
                    );
                }
            };
            let mut solver = match problem.bdf::<FaerLU<f64>>() {
                Ok(s) => s,
                Err(e) => {
                    return (
                        "SOLVER_ERROR".into(),
                        false,
                        t0,
                        Vec::new(),
                        WorkSummary::default(),
                        json!({"error": e.to_string()}),
                    );
                }
            };
            let res = solver.solve_dense(grid);
            let stats = solver.get_statistics().clone();
            let t_actual = solver.state().t;
            let work = diffsol_work(
                &stats,
                rhs_cnt.load(Ordering::Relaxed),
                jvp_cnt.load(Ordering::Relaxed),
            );
            if wall_hit.load(Ordering::Relaxed)
                || (wall_cap > 0.0 && t_start.elapsed().as_secs_f64() > wall_cap)
            {
                return (
                    "TIMEOUT_INCOMPLETE".into(),
                    false,
                    t_actual,
                    Vec::new(),
                    work,
                    json!({"timeout_s": wall_cap, "isa_target": "native_x86_64"}),
                );
            }
            match res {
                Ok((mat, _stop)) => {
                    let states: Vec<Vec<f64>> = (0..mat.ncols())
                        .map(|k| (0..n).map(|i| mat.get_index(i, k)).collect())
                        .collect();
                    let ok = states.len() == grid.len()
                        && states.iter().all(|row| row.iter().all(|v| v.is_finite()));
                    (
                        if ok { "COMPLETE_OK" } else { "STAGNATION" }.into(),
                        ok,
                        if ok { spec.t1 } else { t_actual },
                        states,
                        work,
                        json!({"diffsol_stats": stats, "isa_target": "native_x86_64"}),
                    )
                }
                Err(e) => (
                    "STAGNATION".into(),
                    false,
                    t_actual,
                    Vec::new(),
                    work,
                    json!({"error": e.to_string(), "isa_target": "native_x86_64"}),
                ),
            }
        }
        other => (
            "UNSUPPORTED".into(),
            false,
            t0,
            Vec::new(),
            WorkSummary::default(),
            json!({"error": format!("unknown diffsol arm {other}")}),
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_diffsol_sparse_reuse(
    arm: &str,
    model: &Arc<PhysModel>,
    spec: &CaseSpec,
    rtol: f64,
    atol: f64,
    warmups: usize,
    repeats: usize,
) -> RunRecord {
    let n = model.n;
    let grid = &spec.t_eval;
    let t0 = spec.t0;
    let y0 = spec.y0.clone();
    let b_seq: Vec<f64> = spec
        .params
        .get("b_reuse_seq")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_else(|| vec![2.8, 2.9, 3.0, 3.1, 3.2]);
    let b_nom = spec
        .params
        .get("b")
        .and_then(Value::as_f64)
        .unwrap_or(3.0);

    let b_bits = Arc::new(AtomicU64::new(b_seq[0].to_bits()));
    let rhs_cnt = Arc::new(AtomicU64::new(0));
    let jvp_cnt = Arc::new(AtomicU64::new(0));

    let m1 = Arc::clone(model);
    let m2 = Arc::clone(model);
    let b1 = Arc::clone(&b_bits);
    let b2 = Arc::clone(&b_bits);
    let rc1 = Arc::clone(&rhs_cnt);
    let jc1 = Arc::clone(&jvp_cnt);

    // Build OdeSolverProblem (including graph coloring) & persistent BDF<FaerSparseLU> ONCE outside timer!
    let problem = match OdeBuilder::<FaerSparseMat<f64>>::new()
        .t0(t0)
        .rtol(rtol)
        .atol(vec![atol; n])
        .use_coloring(true)
        .rhs_implicit(
            move |x, _p, t, out| {
                rc1.fetch_add(1, Ordering::Relaxed);
                let b = f64::from_bits(b1.load(Ordering::Relaxed));
                m1.rhs_with_b(b, t, x.as_slice(), out.as_mut_slice());
            },
            move |x, _p, t, v, out| {
                jc1.fetch_add(1, Ordering::Relaxed);
                let b = f64::from_bits(b2.load(Ordering::Relaxed));
                m2.jvp_with_b(b, t, x.as_slice(), v.as_slice(), out.as_mut_slice());
            },
        )
        .init(move |_p, _t, out| out.as_mut_slice().copy_from_slice(&y0), n)
        .build()
    {
        Ok(p) => p,
        Err(e) => {
            return RunRecord {
                arm: arm.into(),
                language: "rust_diffsol".into(),
                league: "L2_structured".into(),
                case_id: spec.id.clone(),
                rtol,
                atol,
                terminal_state: "SOLVER_ERROR".into(),
                reached_t_end: false,
                t_reached: t0,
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

    let mut solver = match problem.bdf::<FaerSparseLU<f64>>() {
        Ok(s) => s,
        Err(e) => {
            return RunRecord {
                arm: arm.into(),
                language: "rust_diffsol".into(),
                league: "L2_structured".into(),
                case_id: spec.id.clone(),
                rtol,
                atol,
                terminal_state: "SOLVER_ERROR".into(),
                reached_t_end: false,
                t_reached: t0,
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

    let t_w = Instant::now();
    // Mandatory 1 untimed priming solve outside timed sweeps (populates coloring & symbolic FaerSparseLU)
    if solver.solve_dense(grid).is_err() {
        return RunRecord {
            arm: arm.into(),
            language: "rust_diffsol".into(),
            league: "L2_structured".into(),
            case_id: spec.id.clone(),
            rtol,
            atol,
            terminal_state: "STAGNATION".into(),
            reached_t_end: false,
            t_reached: solver.state().t,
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
            diagnostics: json!({"phase": "priming", "mode": "reuse"}),
        };
    }

    let mut ok_all = true;
    for _ in 0..warmups {
        for &b in &b_seq {
            b_bits.store(b.to_bits(), Ordering::Relaxed);
            match problem.bdf_state::<FaerSparseLU<f64>>() {
                Ok(mut st) => {
                    if st.set_problem(&problem).is_ok() {
                        solver.set_state(st);
                        if solver.solve_dense(grid).is_err() {
                            ok_all = false;
                        }
                    } else {
                        ok_all = false;
                    }
                }
                Err(_) => ok_all = false,
            }
        }
    }
    let warmup_s = t_w.elapsed().as_secs_f64();

    let mut samples = Vec::with_capacity(repeats);
    let mut nom_samples = Vec::with_capacity(repeats);
    let mut nom_states = Vec::new();
    let mut nom_work = WorkSummary::default();
    let has_nom = b_seq.iter().any(|&b| (b - b_nom).abs() <= 1.0e-12);

    for _ in 0..repeats.max(1) {
        let t_sweep = Instant::now();
        for (idx, &b) in b_seq.iter().enumerate() {
            let is_nom = (b - b_nom).abs() <= 1.0e-12 || (!has_nom && idx + 1 == b_seq.len());
            b_bits.store(b.to_bits(), Ordering::Relaxed);
            let st_before = solver.get_statistics().clone();
            rhs_cnt.store(0, Ordering::Relaxed);
            jvp_cnt.store(0, Ordering::Relaxed);
            let tb = Instant::now();
            match problem.bdf_state::<FaerSparseLU<f64>>() {
                Ok(mut st) => {
                    if st.set_problem(&problem).is_err() {
                        ok_all = false;
                        continue;
                    }
                    solver.set_state(st);
                    match solver.solve_dense(grid) {
                        Ok((mat, _stop)) => {
                            let dt_b = tb.elapsed().as_secs_f64();
                            if is_nom {
                                nom_samples.push(dt_b);
                                let states: Vec<Vec<f64>> = (0..mat.ncols())
                                    .map(|k| (0..n).map(|i| mat.get_index(i, k)).collect())
                                    .collect();
                                if states.len() != grid.len()
                                    || !states.iter().all(|row| row.iter().all(|v| v.is_finite()))
                                {
                                    ok_all = false;
                                }
                                nom_states = states;
                                nom_work = diffsol_work_delta(
                                    &st_before,
                                    solver.get_statistics(),
                                    rhs_cnt.load(Ordering::Relaxed),
                                    jvp_cnt.load(Ordering::Relaxed),
                                );
                            }
                        }
                        Err(_) => ok_all = false,
                    }
                }
                Err(_) => ok_all = false,
            }
        }
        samples.push(t_sweep.elapsed().as_secs_f64() / (b_seq.len() as f64));
    }

    let med = crate::median_f64(&samples);
    let nom_med = crate::median_f64(&nom_samples);
    RunRecord {
        arm: arm.into(),
        language: "rust_diffsol".into(),
        league: "L2_structured".into(),
        case_id: spec.id.clone(),
        rtol,
        atol,
        terminal_state: if ok_all { "COMPLETE_OK" } else { "STAGNATION" }.into(),
        reached_t_end: ok_all,
        t_reached: if ok_all { spec.t1 } else { solver.state().t },
        warm_single_solve_seconds: if ok_all { Some(nom_med) } else { None },
        timed_samples_seconds: if ok_all { samples } else { Vec::new() },
        warmup_wall_seconds: Some(warmup_s),
        cold_process_seconds: None,
        workspace_reuse_solve_seconds: if ok_all { Some(med) } else { None },
        states: nom_states,
        work: nom_work,
        alloc_calls: None,
        alloc_bytes: None,
        events: None,
        diagnostics: json!({
            "mode": "reuse",
            "reuse_semantics": "symbolic_factor_reuse",
            "isa_target": "native_x86_64",
            "reuse_sequence_len": b_seq.len(),
            "b_nominal": b_nom,
            "timing_scope": "set_state_and_solve_dense_persistent_faer_sparse_lu"
        }),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_diffsol(
    arm: &str,
    spec: &CaseSpec,
    rtol: f64,
    warmups: usize,
    repeats: usize,
    wall_cap: f64,
    alloc_mode: bool,
    reuse_mode: bool,
) -> RunRecord {
    let model = Arc::new(PhysModel::from_spec(spec));
    let atol = spec.atol_for(rtol);

    if reuse_mode {
        return run_diffsol_sparse_reuse(arm, &model, spec, rtol, atol, warmups, repeats);
    }

    let t_w = Instant::now();
    for _ in 0..warmups {
        let _ = solve_once_diffsol(arm, &model, spec, rtol, atol, wall_cap);
    }
    let warmup_s = t_w.elapsed().as_secs_f64();

    if alloc_mode {
        crate::alloc_hook::reset_and_start();
        let (term, ok, t_end, states, work, diag) =
            solve_once_diffsol(arm, &model, spec, rtol, atol, wall_cap);
        let (calls, bytes) = crate::alloc_hook::stop_and_read();
        return RunRecord {
            arm: arm.into(),
            language: "rust_diffsol".into(),
            league: "L1_blackbox".into(),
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
            events: None,
            diagnostics: diag,
        };
    }

    let mut samples = Vec::with_capacity(repeats);
    let mut final_term = String::from("COMPLETE_OK");
    let mut final_ok = true;
    let mut final_t = spec.t1;
    let mut final_states = Vec::new();
    let mut final_work = WorkSummary::default();
    let mut final_diag = Value::Null;
    for _ in 0..repeats.max(1) {
        let t0 = Instant::now();
        let (term, ok, t_end, states, work, diag) =
            solve_once_diffsol(arm, &model, spec, rtol, atol, wall_cap);
        let dt = t0.elapsed().as_secs_f64();
        samples.push(dt);
        if !ok {
            final_ok = false;
            final_term = term;
            final_t = t_end;
        }
        final_states = states;
        final_work = work;
        final_diag = diag;
    }

    RunRecord {
        arm: arm.into(),
        language: "rust_diffsol".into(),
        league: "L1_blackbox".into(),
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
        timed_samples_seconds: if final_ok { samples } else { Vec::new() },
        warmup_wall_seconds: Some(warmup_s),
        cold_process_seconds: None,
        workspace_reuse_solve_seconds: None,
        states: final_states,
        work: final_work,
        alloc_calls: None,
        alloc_bytes: None,
        events: None,
        diagnostics: final_diag,
    }
}
