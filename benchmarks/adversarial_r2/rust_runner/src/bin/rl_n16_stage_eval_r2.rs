//! RL-N16 evaluation of all existing in-driver matrix-free stage targets,
//! projections, and external step-tied KrylovStageClient (ZERO solver edits).
//!
//! Corpora:
//!   1. VR1-B 32 cells (`docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json`)
//!   2. `cusp1d(400)` replay (`n=1200`, `span=(0, 0.7)`, `rtol=atol=1e-6`, `h0=0.001`)
//!   3. Frozen benchmark MF cases (`D7_adr_2d_mf_n4096`, `D6_c5_fisher_kpp_n200` at `1e-4, 1e-6`)
//!
//! Records JVP totals, Arnoldi column totals, attempts, budget-exhausted solves,
//! error vs dense_twin and vs P1, exact refusal messages, and WorkModel V2 Ir
//! (`vigilode::work_model::integer_work_v2_from_counters`, R2-REV-05).

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use adv_r2_runner::builders::{PhysModel, load_fixtures};
use rodas5p_core::WorkCounters;
use rodas5p_integrators::stage_clients::krylov::{
    KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, StageStoppingRule,
    StepTiedTolerance,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, G3CurrentWConfig, GcrodrRecyclePolicy,
    KrylovWorkspaceOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    Rodas5pMfFastWorkspace, RoutingOptions, StageTargetOptions, StageTargetPolicy,
    integrate_rodas5p_fast_client_observed_with_atol,
};
use serde_json::{Value, json};
use vigilode::spatial::mol::{
    AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid,
    SphereLaplacian,
};
use vigilode::work_model::{RhsCost, integer_work_v2_from_counters};
use vigilode::{
    Atol, CallbackError, Jacobian, MethodChoice, MethodParams, MethodRegistry, MethodResult,
    Options, Problem, Rodas5p, Rodas5pOptInRoute,
};

type RhsFn = Arc<dyn Fn(&[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
type JvpFn = Arc<dyn Fn(&[f64], &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
type LinFn = Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync>;

const TOLERANCES: [f64; 4] = [1.0e-3, 1.0e-5, 1.0e-7, 1.0e-9];

const ARMS: [&str; 15] = [
    "S",
    "P1",
    "P2",
    "RL_N2_REG",
    "ProjL2",
    "L2Coupled",
    "Coupled",
    "CoupledGuarded",
    "CoupledGuarded2",
    "CoupledGuarded2_ALG06",
    "DupFix",
    "FRG_CurrentW",
    "G3_CurrentW",
    "StepTied_Client",
    "P1_plus_CoupledGuarded2",
];

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct RunMetrics {
    ok: bool,
    refused: Option<String>,
    err: Option<f64>,
    rel_l2: Option<f64>,
    attempts: usize,
    accepted: usize,
    rejected: usize,
    jvps: u64,
    cols: u64,
    rhs: u64,
    linear_solves: u64,
    budget_exhausted: u64,
    work_v2_ir: u128,
}

impl RunMetrics {
    fn refused(msg: String) -> Self {
        Self {
            ok: false,
            refused: Some(msg),
            err: None,
            rel_l2: None,
            attempts: 0,
            accepted: 0,
            rejected: 0,
            jvps: 0,
            cols: 0,
            rhs: 0,
            linear_solves: 0,
            budget_exhausted: 0,
            work_v2_ir: 0,
        }
    }
}

fn floats(c: &Value, key: &str) -> Vec<f64> {
    c[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

fn ints(c: &Value, key: &str) -> Vec<usize> {
    c[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}

fn mol_operator(c: &Value) -> Arc<dyn MolOperator> {
    let id = c["id"].as_str().unwrap();
    let cells = ints(c, "cells");
    let diffusion = floats(c, "D");
    if id == "sphere" {
        let grid = SphereGrid::new(cells[0], cells[1], c["radius"].as_f64().unwrap()).unwrap();
        return Arc::new(SphereLaplacian::new(grid, diffusion[0]).unwrap());
    }
    let lengths = floats(c, "lengths");
    let boundaries: Vec<Boundary> = c["bc"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| match x.as_str().unwrap() {
            "P" => Boundary::Periodic,
            "N" => Boundary::NeumannZero,
            "D" => Boundary::DirichletZero,
            other => panic!("unknown bc {other}"),
        })
        .collect();
    let grid = CartesianGrid::new(&cells, &lengths, &boundaries).unwrap();
    if id == "allen" {
        Arc::new(AllenCahn::new(grid, diffusion[0]).unwrap())
    } else {
        Arc::new(CartesianLaplacian::new(grid, &diffusion).unwrap())
    }
}

fn linear_action(c: &Value, n: usize) -> LinFn {
    match c["id"].as_str().unwrap() {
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
            let decay = c["decay"].as_f64().unwrap();
            let coupling = c["coupling"].as_f64().unwrap();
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

fn vr1b_callbacks(c: &Value, n: usize) -> (RhsFn, JvpFn) {
    if c.get("matrix").is_none() {
        let op = mol_operator(c);
        let op2 = Arc::clone(&op);
        let rhs: RhsFn = Arc::new(move |y, out| {
            op.apply_into(0.0, y, out)
                .map_err(|e| CallbackError::Fatal(e.to_string()))
        });
        let jvp: JvpFn = Arc::new(move |y, v, out| {
            op2.jvp_into(0.0, y, v, out)
                .map_err(|e| CallbackError::Fatal(e.to_string()))
        });
        return (rhs, jvp);
    }
    let act = linear_action(c, n);
    let act2 = Arc::clone(&act);
    let rhs: RhsFn = Arc::new(move |y, out| {
        act(y, out);
        Ok(())
    });
    let jvp: JvpFn = Arc::new(move |_, v, out| {
        act2(v, out);
        Ok(())
    });
    (rhs, jvp)
}

fn to_ode_problem(id: &str, n: usize, rhs: &RhsFn, jvp: &JvpFn) -> OdeProblem {
    let f = Arc::clone(rhs);
    let j = Arc::clone(jvp);
    OdeProblem::new(
        id.to_string(),
        n,
        Arc::new(move |_, y, out| {
            f(y, out).map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))
        }),
        None,
        None,
        Some(Arc::new(move |_, y, v, out| {
            j(y, v, out).map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap()
}

fn to_facade_mf(n: usize, rhs: &RhsFn, jvp: &JvpFn) -> Problem {
    let f = Arc::clone(rhs);
    let j = Arc::clone(jvp);
    Problem::new(n, move |_, y, out| {
        f(y, out)?;
        if out.iter().any(|v| !v.is_finite()) {
            return Err(CallbackError::Recoverable(
                "non-finite callback output".into(),
            ));
        }
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_, y, v, out| {
        j(y, v, out)?;
        if out.iter().any(|val| !val.is_finite()) {
            return Err(CallbackError::Recoverable(
                "non-finite callback output".into(),
            ));
        }
        Ok(())
    }))
    .autonomous()
}

fn to_facade_dense_twin(n: usize, rhs: &RhsFn, jvp: &JvpFn) -> Problem {
    let f = Arc::clone(rhs);
    let j = Arc::clone(jvp);
    Problem::new(n, move |_, y, out| {
        f(y, out)?;
        if out.iter().any(|v| !v.is_finite()) {
            return Err(CallbackError::Recoverable(
                "non-finite callback output".into(),
            ));
        }
        Ok(())
    })
    .jacobian(Jacobian::dense(move |_, y, jac| {
        let mut unit = vec![0.0; n];
        let mut col = vec![0.0; n];
        for c_idx in 0..n {
            unit[c_idx] = 1.0;
            j(y, &unit, &mut col)?;
            if col.iter().any(|v| !v.is_finite()) {
                return Err(CallbackError::Recoverable(
                    "non-finite callback output".into(),
                ));
            }
            unit[c_idx] = 0.0;
            for r_idx in 0..n {
                jac[r_idx * n + c_idx] = col[r_idx];
            }
        }
        Ok(())
    }))
    .autonomous()
}

fn vr1b_err(y: &[f64], reference: &[f64]) -> f64 {
    y.iter()
        .zip(reference)
        .map(|(a, b)| (a - b).abs() / (1.0 + b.abs()))
        .fold(0.0, f64::max)
}

fn rel_l2_err(y: &[f64], reference: &[f64]) -> f64 {
    let mut num = 0.0_f64;
    let mut den = 0.0_f64;
    for (&a, &b) in y.iter().zip(reference) {
        let d = a - b;
        num += d * d;
        den += b * b;
    }
    num.sqrt() / den.sqrt().max(1.0)
}

fn work_ir(c: &WorkCounters, n: usize) -> u128 {
    integer_work_v2_from_counters(c, n, RhsCost::Moderate).unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
fn run_arm_on_problem(
    arm: &str,
    ode_prob: &OdeProblem,
    facade_mf: &Problem,
    span: (f64, f64),
    y0: &[f64],
    rtol: f64,
    atol: f64,
    h0: f64,
    max_attempts: usize,
    use_ls_ws: bool,
    reference: Option<&[f64]>,
) -> RunMetrics {
    let n = ode_prob.dimension;
    if arm == "RL_N2_REG" {
        let opts = Options {
            rtol,
            atol: Atol::Scalar(atol),
            h0,
            max_steps: max_attempts,
            ..Options::default()
        };
        let params = MethodParams {
            opt_in_route: Rodas5pOptInRoute::MatrixFreeRegistered {
                fallback_to_shipped: false,
            },
            ..MethodParams::default()
        };
        let res = MethodRegistry::route_with(
            facade_mf,
            &opts,
            &MethodChoice::Explicit("rodas5p"),
            &params,
        )
        .map_err(|e| e.to_string())
        .and_then(|plan| {
            MethodRegistry::solve(facade_mf, span, y0, &opts, &plan).map_err(|e| e.to_string())
        });
        return match res {
            Ok(msol) => match msol.into_result() {
                MethodResult::Rodas5p(sol) => {
                    let ok = sol.is_success()
                        && sol
                            .final_state()
                            .is_some_and(|s| s.iter().all(|v| v.is_finite()));
                    let err = if ok {
                        reference.map(|r| vr1b_err(sol.final_state().unwrap(), r))
                    } else {
                        None
                    };
                    let rel_l2 = if ok {
                        reference.map(|r| rel_l2_err(sol.final_state().unwrap(), r))
                    } else {
                        None
                    };
                    let wc = WorkCounters::from(&sol.stats.counters);
                    RunMetrics {
                        ok,
                        refused: if ok {
                            None
                        } else {
                            Some(sol.stats.driver_message.clone())
                        },
                        err,
                        rel_l2,
                        attempts: sol.stats.accepted_steps + sol.stats.rejected_steps,
                        accepted: sol.stats.accepted_steps,
                        rejected: sol.stats.rejected_steps,
                        jvps: sol.stats.counters.jvp_calls,
                        cols: sol.stats.counters.linear_iterations,
                        rhs: sol.stats.counters.rhs_evaluations,
                        linear_solves: sol.stats.counters.linear_solves,
                        budget_exhausted: 0,
                        work_v2_ir: work_ir(&wc, n),
                    }
                }
                _ => RunMetrics::refused("unexpected MethodResult".into()),
            },
            Err(e) => RunMetrics::refused(e),
        };
    }

    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: h0,
        min_step: 1.0e-14,
        max_step: (span.1 - span.0).max(h0),
        max_attempts,
        ..AdaptiveStepConfig::default()
    };
    let out = OutputSchedule::new(vec![span.0, span.1]).unwrap();

    if arm == "StepTied_Client" {
        let linear = RoutingOptions::default().matrix_free;
        let rule = StageStoppingRule::new(linear.rtol, linear.atol).unwrap();
        let gmres_opts = PerStageGmresOptions {
            restart: linear.restart,
            max_arnoldi: linear.maxiter,
            ..PerStageGmresOptions::baseline()
        };
        let step_tied = StepTiedTolerance::declared(rtol, atol).unwrap();
        let client =
            match KrylovStageClient::per_stage(n, rule, gmres_opts, KrylovPreconditioner::None) {
                Ok(c) => c.with_step_tied_tolerance(step_tied),
                Err(e) => return RunMetrics::refused(e.to_string()),
            };
        let handle = client.stats_handle();
        let atol_vec = vec![atol; n];
        return match integrate_rodas5p_fast_client_observed_with_atol(
            ode_prob,
            Box::new(client),
            span,
            y0,
            &adaptive,
            &out,
            &atol_vec,
        ) {
            Ok((res, _, _)) => {
                let ok = res.observed.success
                    && res
                        .observed
                        .y
                        .last()
                        .is_some_and(|s| s.iter().all(|v| v.is_finite()));
                let err = if ok {
                    reference.map(|r| vr1b_err(res.observed.y.last().unwrap(), r))
                } else {
                    None
                };
                let rel_l2 = if ok {
                    reference.map(|r| rel_l2_err(res.observed.y.last().unwrap(), r))
                } else {
                    None
                };
                let c = &res.observed.counters;
                let st = handle.snapshot();
                RunMetrics {
                    ok,
                    refused: None,
                    err,
                    rel_l2,
                    attempts: res.attempts,
                    accepted: res.accepted_steps,
                    rejected: res.rejected_steps,
                    jvps: c.jvp_vectors,
                    cols: c.linear_iterations,
                    rhs: c.rhs_calls,
                    linear_solves: c.linear_solves,
                    budget_exhausted: st.failed_solves,
                    work_v2_ir: work_ir(c, n),
                }
            }
            Err(e) => RunMetrics::refused(e.to_string()),
        };
    }

    let linear = RoutingOptions::default().matrix_free;
    let mut w = match Rodas5pMfFastWorkspace::new(ode_prob, &linear) {
        Ok(ws) => ws,
        Err(e) => return RunMetrics::refused(e.to_string()),
    };
    w.set_gmres_into(true);
    w.set_gcrodr_policy(GcrodrRecyclePolicy::Legacy);
    w.set_ls_workspace(use_ls_ws);
    if use_ls_ws
        && let Err(e) = w.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())
    {
        return RunMetrics::refused(e.to_string());
    }

    let setup_res: Result<(), String> = match arm {
        "S" => w
            .set_stage_solve_policy(MfStageSolvePolicy::Shipped)
            .map_err(|e| e.to_string()),
        "P1" => w
            .set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
            .map_err(|e| e.to_string()),
        "P2" => w
            .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
            .map_err(|e| e.to_string()),
        "ProjL2" => {
            w.set_stage_target_span(span.1 - span.0);
            w.set_stage_target(StageTargetOptions::new(StageTargetPolicy::ProjL2))
                .map_err(|e| e.to_string())
        }
        "L2Coupled" => {
            w.set_stage_target_span(span.1 - span.0);
            w.set_stage_target(StageTargetOptions::new(StageTargetPolicy::L2Coupled))
                .map_err(|e| e.to_string())
        }
        "Coupled" => {
            w.set_stage_target_span(span.1 - span.0);
            w.set_stage_target(StageTargetOptions::new(StageTargetPolicy::Coupled))
                .map_err(|e| e.to_string())
        }
        "CoupledGuarded" => {
            w.set_stage_target_span(span.1 - span.0);
            w.set_stage_target(StageTargetOptions::new(StageTargetPolicy::CoupledGuarded))
                .map_err(|e| e.to_string())
        }
        "CoupledGuarded2" => {
            w.set_stage_target_span(span.1 - span.0);
            w.set_stage_target(StageTargetOptions::new(StageTargetPolicy::CoupledGuarded2))
                .map_err(|e| e.to_string())
        }
        "CoupledGuarded2_ALG06" => {
            w.set_stage_target_span(span.1 - span.0);
            let mut opt = StageTargetOptions::new(StageTargetPolicy::CoupledGuarded2);
            opt.stagnation_guard = true;
            opt.effective_cycle_overrun = true;
            opt.floor_at_confirmations = true;
            opt.charge_fallback_residual = true;
            w.set_stage_target(opt).map_err(|e| e.to_string())
        }
        "DupFix" => {
            w.set_stage_target_span(span.1 - span.0);
            w.set_stage_target(StageTargetOptions::new(StageTargetPolicy::DupFix))
                .map_err(|e| e.to_string())
        }
        "FRG_CurrentW" => w
            .set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
            .and_then(|()| w.set_frg_current_w(Some(FrgCurrentWConfig::default())))
            .map_err(|e| e.to_string()),
        "G3_CurrentW" => w
            .set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
            .and_then(|()| w.set_g3_current_w(Some(G3CurrentWConfig::default())))
            .map_err(|e| e.to_string()),
        "P1_plus_CoupledGuarded2" => {
            w.set_stage_target_span(span.1 - span.0);
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTested)
                .and_then(|()| {
                    w.set_stage_target(StageTargetOptions::new(StageTargetPolicy::CoupledGuarded2))
                })
                .map_err(|e| e.to_string())
        }
        other => Err(format!("unknown arm {other}")),
    };
    if let Err(e) = setup_res {
        return RunMetrics::refused(e);
    }

    match w.integrate_observed_with_observer(
        ode_prob,
        span,
        y0,
        &adaptive,
        &out,
        &mut |_, _, _, _, _| {},
    ) {
        Ok((res, stage_stats, _, _)) => {
            let ok = res.observed.success
                && res
                    .observed
                    .y
                    .last()
                    .is_some_and(|s| s.iter().all(|v| v.is_finite()));
            let err = if ok {
                reference.map(|r| vr1b_err(res.observed.y.last().unwrap(), r))
            } else {
                None
            };
            let rel_l2 = if ok {
                reference.map(|r| rel_l2_err(res.observed.y.last().unwrap(), r))
            } else {
                None
            };
            let c = &res.observed.counters;
            let p_stats = w.stage_solve_policy_statistics();
            let exhausted = if w.stage_target().policy.is_staged() {
                stage_stats.budget_exhausted
            } else {
                p_stats.budget_exhausted_solves
            };
            RunMetrics {
                ok,
                refused: None,
                err,
                rel_l2,
                attempts: res.attempts,
                accepted: res.accepted_steps,
                rejected: res.rejected_steps,
                jvps: c.jvp_vectors,
                cols: c.linear_iterations,
                rhs: c.rhs_calls,
                linear_solves: c.linear_solves,
                budget_exhausted: exhausted,
                work_v2_ir: work_ir(c, n),
            }
        }
        Err(e) => RunMetrics::refused(e.to_string()),
    }
}

fn cusp1d_400() -> (OdeProblem, Problem, Vec<f64>, (f64, f64)) {
    const CELLS: usize = 400;
    const INV_EPS: f64 = 1.0e4;
    let n = 3 * CELLS;
    let dc = (CELLS * CELLS) as f64 / 144.0;
    let laplace = move |w: &[f64], i: usize, s: usize| {
        let left = if i == 0 { CELLS - 1 } else { i - 1 };
        let right = if i + 1 == CELLS { 0 } else { i + 1 };
        dc * (w[3 * left + s] - 2.0 * w[3 * i + s] + w[3 * right + s])
    };
    let rhs: RhsFn = Arc::new(move |w: &[f64], out: &mut [f64]| {
        for i in 0..CELLS {
            let (y, a, b) = (w[3 * i], w[3 * i + 1], w[3 * i + 2]);
            let u = (y - 0.7) * (y - 1.3);
            let v = u / (u + 0.1);
            out[3 * i] = -(y * y * y + a * y + b) * INV_EPS + laplace(w, i, 0);
            out[3 * i + 1] = b + 0.07 * v + laplace(w, i, 1);
            out[3 * i + 2] = (1.0 - a * a) * b - a - 0.4 * y + 0.035 * v + laplace(w, i, 2);
        }
        Ok(())
    });
    let jvp: JvpFn = Arc::new(move |w: &[f64], d: &[f64], out: &mut [f64]| {
        for i in 0..CELLS {
            let (y, a, b) = (w[3 * i], w[3 * i + 1], w[3 * i + 2]);
            let (dy, da, db) = (d[3 * i], d[3 * i + 1], d[3 * i + 2]);
            let u = (y - 0.7) * (y - 1.3);
            let dv = (2.0 * y - 2.0) * 0.1 / ((u + 0.1) * (u + 0.1)) * dy;
            out[3 * i] = -((3.0 * y * y + a) * dy + y * da + db) * INV_EPS + laplace(d, i, 0);
            out[3 * i + 1] = db + 0.07 * dv + laplace(d, i, 1);
            out[3 * i + 2] = -2.0 * a * b * da + (1.0 - a * a) * db - da - 0.4 * dy
                + 0.035 * dv
                + laplace(d, i, 2);
        }
        Ok(())
    });
    let y0: Vec<f64> = (0..CELLS)
        .flat_map(|i| {
            let angle = 2.0 * PI * (i as f64 + 1.0) / (CELLS as f64);
            [0.0, -2.0 * angle.cos(), 2.0 * angle.sin()]
        })
        .collect();
    (
        to_ode_problem("cusp1d-400", n, &rhs, &jvp),
        to_facade_mf(n, &rhs, &jvp),
        y0,
        (0.0, 0.7),
    )
}

fn run_d6_d7_errors_mode(fixtures_path: &str, adv_refs_path: &str, d6_d7_out_path: &str) {
    let ff = load_fixtures(Path::new(fixtures_path)).unwrap();
    let adv_refs: Value = serde_json::from_str(&fs::read_to_string(adv_refs_path).unwrap()).unwrap();
    let mf_bench_ids = ["D6_c5_fisher_kpp_n200", "D7_adr_2d_mf_n4096"];
    let mf_tols = [1.0e-4, 1.0e-6];

    let mut problems_out = serde_json::Map::new();
    for cid in mf_bench_ids {
        let spec = ff.cases.iter().find(|c| c.id == cid).unwrap();
        let ref_entry = adv_refs
            .get(cid)
            .or_else(|| adv_refs.get("cases").and_then(|c| c.get(cid)));
        let y_ref: Option<Vec<f64>> = ref_entry.and_then(|e| {
            e.get("states")
                .and_then(Value::as_array)
                .and_then(|arr| arr.last())
                .and_then(Value::as_array)
                .map(|v| v.iter().map(|x| x.as_f64().unwrap()).collect())
        });
        let ref_meta = ref_entry.map(|e| {
            json!({
                "source": e.get("source"),
                "ref1_family": e.get("ref1_family"),
                "ref2_family": e.get("ref2_family"),
                "rtol_ref": e.get("rtol_ref"),
                "atol_ref": e.get("atol_ref"),
                "ref1_ok": e.get("ref1_ok"),
                "ref2_ok": e.get("ref2_ok"),
                "dispute": e.get("dispute"),
                "quarantined_targets": e.get("quarantined_targets"),
            })
        });

        let model = PhysModel::from_spec(spec);
        let m1 = Arc::new(model.clone());
        let m2 = Arc::clone(&m1);
        let rhs: RhsFn = Arc::new(move |y, dy| {
            m1.rhs(0.0, y, dy);
            Ok(())
        });
        let jvp: JvpFn = Arc::new(move |y, v, out| {
            m2.jvp(0.0, y, v, out);
            Ok(())
        });
        let ode_p = to_ode_problem(cid, model.n, &rhs, &jvp);
        let fac_p = to_facade_mf(model.n, &rhs, &jvp);
        let has_dense_twin = model.n <= 512;
        let dense_p = has_dense_twin.then(|| to_facade_dense_twin(model.n, &rhs, &jvp));

        let mut tol_entries = serde_json::Map::new();
        for rtol in mf_tols {
            let atol = spec.atol_for(rtol);
            let tk = format!("{rtol:.0e}");
            let twin_metrics = dense_p.as_ref().map(|dp| {
                let opts = Options {
                    rtol,
                    atol: Atol::Scalar(atol),
                    h0: 1.0e-3,
                    max_steps: 100_000,
                    ..Options::default()
                };
                match Rodas5p::solve(dp, (spec.t0, spec.t1), &spec.y0, &opts) {
                    Ok(sol) => {
                        let ok = sol.is_success()
                            && sol
                                .final_state()
                                .is_some_and(|s| s.iter().all(|v| v.is_finite()));
                        let ve = if ok {
                            y_ref
                                .as_deref()
                                .map(|r| vr1b_err(sol.final_state().unwrap(), r))
                        } else {
                            None
                        };
                        let rl2 = if ok {
                            y_ref
                                .as_deref()
                                .map(|r| rel_l2_err(sol.final_state().unwrap(), r))
                        } else {
                            None
                        };
                        json!({
                            "ok": ok,
                            "attempts": sol.stats.accepted_steps + sol.stats.rejected_steps,
                            "accepted": sol.stats.accepted_steps,
                            "rejected": sol.stats.rejected_steps,
                            "vr1b_err": ve,
                            "rel_l2_err": rl2,
                        })
                    }
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            });

            let mut arm_metrics: BTreeMap<String, RunMetrics> = BTreeMap::new();
            for &arm in &ARMS {
                let m = run_arm_on_problem(
                    arm,
                    &ode_p,
                    &fac_p,
                    (spec.t0, spec.t1),
                    &spec.y0,
                    rtol,
                    atol,
                    1.0e-3,
                    100_000,
                    false,
                    y_ref.as_deref(),
                );
                arm_metrics.insert(arm.to_string(), m);
            }

            let p1_vr1b = arm_metrics["P1"].err;
            let p1_rel_l2 = arm_metrics["P1"].rel_l2;
            let p1_att = arm_metrics["P1"].attempts.max(1);
            let twin_vr1b = twin_metrics
                .as_ref()
                .and_then(|v| v.get("vr1b_err").and_then(Value::as_f64));
            let twin_rel_l2 = twin_metrics
                .as_ref()
                .and_then(|v| v.get("rel_l2_err").and_then(Value::as_f64));

            let mut arms_json = Vec::new();
            for &arm in &ARMS {
                let m = &arm_metrics[arm];
                let vr1b_over_p1 = match (m.err, p1_vr1b) {
                    (Some(e), Some(pe)) => Some(e / pe.max(1.0e-30)),
                    _ => None,
                };
                let rel_l2_over_p1 = match (m.rel_l2, p1_rel_l2) {
                    (Some(e), Some(pe)) => Some(e / pe.max(1.0e-30)),
                    _ => None,
                };
                let vr1b_over_twin = match (m.err, twin_vr1b) {
                    (Some(e), Some(te)) => Some(e / te.max(1.0e-30)),
                    _ => None,
                };
                let rel_l2_over_twin = match (m.rel_l2, twin_rel_l2) {
                    (Some(e), Some(te)) => Some(e / te.max(1.0e-30)),
                    _ => None,
                };
                let att_over_p1 = (m.attempts as f64) / (p1_att as f64);
                let passes_vr1b_rules = m.ok
                    && y_ref.is_some()
                    && vr1b_over_p1.is_some_and(|r| r <= 3.0)
                    && vr1b_over_twin.is_none_or(|r| r <= 1.5)
                    && att_over_p1 <= 1.2;
                let passes_rel_l2_rules = m.ok
                    && y_ref.is_some()
                    && rel_l2_over_p1.is_some_and(|r| r <= 3.0)
                    && rel_l2_over_twin.is_none_or(|r| r <= 1.5)
                    && att_over_p1 <= 1.2;
                arms_json.push(json!({
                    "arm": arm,
                    "ok": m.ok,
                    "refused": m.refused,
                    "vr1b_err": m.err,
                    "rel_l2_err": m.rel_l2,
                    "vr1b_err_over_dense_twin": vr1b_over_twin,
                    "rel_l2_err_over_dense_twin": rel_l2_over_twin,
                    "vr1b_err_over_p1": vr1b_over_p1,
                    "rel_l2_err_over_p1": rel_l2_over_p1,
                    "attempts": m.attempts,
                    "accepted": m.accepted,
                    "rejected": m.rejected,
                    "attempts_over_p1": att_over_p1,
                    "jvps": m.jvps,
                    "cols": m.cols,
                    "budget_exhausted": m.budget_exhausted,
                    "work_v2_ir": m.work_v2_ir.to_string(),
                    "passes_vr1b_rules": passes_vr1b_rules,
                    "passes_rel_l2_rules": passes_rel_l2_rules,
                }));
            }
            eprintln!("[AF-2] {cid} rtol={tk} done (ref_present={})", y_ref.is_some());
            tol_entries.insert(
                tk,
                json!({
                    "rtol": rtol,
                    "atol": atol,
                    "reference_status": if y_ref.is_some() { "PRESENT" } else { "O" },
                    "dense_twin_available": has_dense_twin,
                    "dense_twin": twin_metrics,
                    "arms": arms_json,
                }),
            );
        }
        problems_out.insert(
            cid.to_string(),
            json!({
                "dimension": model.n,
                "span": [spec.t0, spec.t1],
                "reference_present": y_ref.is_some(),
                "reference_meta": ref_meta,
                "tolerances": tol_entries,
            }),
        );
    }

    let doc = json!({
        "schema": "vigilode.referee-exec-fix-20261208.af2-d6-d7-errors.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "item": "AF-2",
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "rules": {
            "dense_twin_max_ratio_where_twin_exists": 1.5,
            "p1_max_ratio": 3.0,
            "attempts_over_p1_max": 1.2
        },
        "problems": problems_out,
    });
    if let Some(parent) = Path::new(d6_d7_out_path).parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(d6_d7_out_path, serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
    println!("AF-2 D6/D7 error measurement complete: wrote {d6_d7_out_path}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--d6-d7-errors") {
        let fixtures_path = args.get(2).map(String::as_str).unwrap_or(
            "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json",
        );
        let adv_refs_path = args
            .get(3)
            .map(String::as_str)
            .expect("missing decompressed REFERENCES.json path");
        let d6_d7_out_path = args
            .get(4)
            .map(String::as_str)
            .unwrap_or("research/referee_exec_fix_20261208/AF-2/D6_D7_ERRORS_R2.json");
        run_d6_d7_errors_mode(fixtures_path, adv_refs_path, d6_d7_out_path);
        return;
    }
    let refs_path = args.get(1).map(String::as_str).unwrap_or(
        "docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json",
    );
    let fixtures_path = args.get(2).map(String::as_str).unwrap_or(
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json",
    );
    let out_path = args
        .get(3)
        .map(String::as_str)
        .unwrap_or("research/referee_exec_fix_20261208/AF-1/STAGE_EVAL_SUMMARY_R2.json");

    let refs: Value = serde_json::from_str(&fs::read_to_string(refs_path).unwrap()).unwrap();
    let vr1b_cases = refs["cases"].as_array().unwrap();

    // 1. Dense twin errors on VR1-B 32 cells
    let mut dense_err: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut p1_err: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut p1_attempts: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut p1_gt_1_5_cells: Vec<String> = Vec::new();

    for c in vr1b_cases {
        let id = c["id"].as_str().unwrap().to_string();
        let n = c["n"].as_u64().unwrap() as usize;
        let span = (0.0, c["tf"].as_f64().unwrap());
        let y0 = floats(c, "y0");
        let reference = floats(c, "reference");
        let (rhs, jvp) = vr1b_callbacks(c, n);
        let dense_prob = to_facade_dense_twin(n, &rhs, &jvp);
        for rtol in TOLERANCES {
            let opts = Options {
                rtol,
                atol: Atol::Scalar(rtol * 1.0e-3),
                h0: 0.02,
                max_steps: 10_000,
                ..Options::default()
            };
            let sol = Rodas5p::solve(&dense_prob, span, &y0, &opts).unwrap();
            let e = vr1b_err(sol.final_state().unwrap(), &reference);
            dense_err.insert((id.clone(), format!("{rtol:.0e}")), e);
        }
    }

    // 2. Run all ARMS on VR1-B 32 cells
    let mut vr1b_by_arm: BTreeMap<String, Vec<(String, String, RunMetrics)>> = BTreeMap::new();
    for &arm in &ARMS {
        let mut arm_rows = Vec::new();
        for c in vr1b_cases {
            let id = c["id"].as_str().unwrap().to_string();
            let n = c["n"].as_u64().unwrap() as usize;
            let span = (0.0, c["tf"].as_f64().unwrap());
            let y0 = floats(c, "y0");
            let reference = floats(c, "reference");
            let (rhs, jvp) = vr1b_callbacks(c, n);
            let ode_p = to_ode_problem(&id, n, &rhs, &jvp);
            let fac_p = to_facade_mf(n, &rhs, &jvp);
            for rtol in TOLERANCES {
                let m = run_arm_on_problem(
                    arm,
                    &ode_p,
                    &fac_p,
                    span,
                    &y0,
                    rtol,
                    rtol * 1.0e-3,
                    0.02,
                    10_000,
                    false,
                    Some(&reference),
                );
                let tk = format!("{rtol:.0e}");
                if arm == "P1" {
                    if let Some(e) = m.err {
                        p1_err.insert((id.clone(), tk.clone()), e);
                        let de = dense_err[&(id.clone(), tk.clone())];
                        if e > 1.5 * de {
                            p1_gt_1_5_cells.push(format!("{id}@{tk}"));
                        }
                    }
                    p1_attempts.insert((id.clone(), tk.clone()), m.attempts);
                }
                arm_rows.push((id.clone(), tk, m));
            }
        }
        eprintln!("[RL-N16] VR1-B arm {arm} done");
        vr1b_by_arm.insert(arm.to_string(), arm_rows);
    }

    // 3. Run all ARMS on cusp1d(400) replay (exact VR1-B settings: non-LS, rtol=atol=1e-6, h0=1e-3, span=(0,0.7))
    let (cusp_ode, cusp_fac, cusp_y0, cusp_span) = cusp1d_400();
    let mut cusp_by_arm: BTreeMap<String, RunMetrics> = BTreeMap::new();
    for &arm in &ARMS {
        let m = run_arm_on_problem(
            arm,
            &cusp_ode,
            &cusp_fac,
            cusp_span,
            &cusp_y0,
            1.0e-6,
            1.0e-6,
            1.0e-3,
            1_000_000,
            false,
            None,
        );
        eprintln!(
            "[RL-N16] cusp1d arm {arm}: ok={} att={} exh={} jvp={} ref={:?}",
            m.ok, m.attempts, m.budget_exhausted, m.jvps, m.refused
        );
        cusp_by_arm.insert(arm.to_string(), m);
    }

    // 4. Run all ARMS on frozen benchmark MF cases: D7_adr_2d_mf_n4096 & D6_c5_fisher_kpp_n200 at 1e-4, 1e-6
    let ff = load_fixtures(Path::new(fixtures_path)).unwrap();
    let mf_bench_ids = ["D7_adr_2d_mf_n4096", "D6_c5_fisher_kpp_n200"];
    let mf_tols = [1.0e-4, 1.0e-6];
    let mut mf_bench_by_arm: BTreeMap<String, Vec<(String, String, RunMetrics)>> = BTreeMap::new();
    for &arm in &ARMS {
        let mut arm_rows = Vec::new();
        for cid in mf_bench_ids {
            let spec = ff.cases.iter().find(|c| c.id == cid).unwrap();
            let model = PhysModel::from_spec(spec);
            let m1 = Arc::new(model.clone());
            let m2 = Arc::clone(&m1);
            let rhs: RhsFn = Arc::new(move |y, dy| {
                m1.rhs(0.0, y, dy);
                Ok(())
            });
            let jvp: JvpFn = Arc::new(move |y, v, out| {
                m2.jvp(0.0, y, v, out);
                Ok(())
            });
            let ode_p = to_ode_problem(cid, model.n, &rhs, &jvp);
            let fac_p = to_facade_mf(model.n, &rhs, &jvp);
            for rtol in mf_tols {
                let atol = spec.atol_for(rtol);
                let m = run_arm_on_problem(
                    arm,
                    &ode_p,
                    &fac_p,
                    (spec.t0, spec.t1),
                    &spec.y0,
                    rtol,
                    atol,
                    1.0e-3,
                    100_000,
                    false,
                    None,
                );
                arm_rows.push((cid.to_string(), format!("{rtol:.0e}"), m));
            }
        }
        eprintln!("[RL-N16] D7/D6 arm {arm} done");
        mf_bench_by_arm.insert(arm.to_string(), arm_rows);
    }

    // 5. Assemble summary table & B-02 exact reproduction checks
    let reg_vr1b_jvp: u64 = vr1b_by_arm["RL_N2_REG"].iter().map(|(_, _, m)| m.jvps).sum();
    let reg_d7_jvp: u64 = mf_bench_by_arm["RL_N2_REG"]
        .iter()
        .filter(|(c, _, _)| c == "D7_adr_2d_mf_n4096")
        .map(|(_, _, m)| m.jvps)
        .sum();

    let s_vr1b_cols: u64 = vr1b_by_arm["S"].iter().map(|(_, _, m)| m.cols).sum();
    let s_vr1b_jvps: u64 = vr1b_by_arm["S"].iter().map(|(_, _, m)| m.jvps).sum();
    let p1_vr1b_cols: u64 = vr1b_by_arm["P1"].iter().map(|(_, _, m)| m.cols).sum();
    let p1_vr1b_jvps: u64 = vr1b_by_arm["P1"].iter().map(|(_, _, m)| m.jvps).sum();
    let cusp_s_exh = cusp_by_arm["S"].budget_exhausted;
    let cusp_p1_exh = cusp_by_arm["P1"].budget_exhausted;
    let cusp_p2_exh = cusp_by_arm["P2"].budget_exhausted;

    let b02_ok = s_vr1b_cols == 790_640
        && s_vr1b_jvps == 830_174
        && p1_vr1b_cols == 124_506
        && p1_vr1b_jvps == 164_026
        && cusp_s_exh == 11
        && cusp_p1_exh == 11
        && cusp_p2_exh == 13;

    let mut summary_arms = Vec::new();
    for &arm in &ARMS {
        let rows = &vr1b_by_arm[arm];
        let ok_cells = rows.iter().filter(|(_, _, m)| m.ok).count();
        let refused_msgs: Vec<String> = rows
            .iter()
            .filter_map(|(_, _, m)| m.refused.clone())
            .take(2)
            .collect();
        let mut gt_1_5_cells = Vec::new();
        let mut gt_3_p1_cells = Vec::new();
        let mut max_err_over_p1 = 0.0f64;
        let mut max_att_ratio = 0.0f64;
        for (id, tk, m) in rows {
            if let Some(e) = m.err {
                let de = dense_err[&(id.clone(), tk.clone())];
                if e > 1.5 * de {
                    gt_1_5_cells.push(format!("{id}@{tk}({:.2}x)", e / de));
                }
                let pe = p1_err[&(id.clone(), tk.clone())];
                let rp1 = e / pe.max(1e-30);
                max_err_over_p1 = max_err_over_p1.max(rp1);
                if rp1 > 3.0 {
                    gt_3_p1_cells.push(format!("{id}@{tk}({rp1:.2}x)"));
                }
            }
            let pa = p1_attempts[&(id.clone(), tk.clone())].max(1);
            max_att_ratio = max_att_ratio.max(m.attempts as f64 / pa as f64);
        }
        let subset_of_p1 = gt_1_5_cells
            .iter()
            .all(|s| p1_gt_1_5_cells.iter().any(|p| s.starts_with(p)));
        let vr1b_jvps: u64 = rows.iter().map(|(_, _, m)| m.jvps).sum();
        let vr1b_cols: u64 = rows.iter().map(|(_, _, m)| m.cols).sum();
        let vr1b_exh: u64 = rows.iter().map(|(_, _, m)| m.budget_exhausted).sum();
        let vr1b_ir: u128 = rows.iter().map(|(_, _, m)| m.work_v2_ir).sum();

        let cm = &cusp_by_arm[arm];
        let d7_rows: Vec<&RunMetrics> = mf_bench_by_arm[arm]
            .iter()
            .filter(|(c, _, _)| c == "D7_adr_2d_mf_n4096")
            .map(|(_, _, m)| m)
            .collect();
        let d6_rows: Vec<&RunMetrics> = mf_bench_by_arm[arm]
            .iter()
            .filter(|(c, _, _)| c == "D6_c5_fisher_kpp_n200")
            .map(|(_, _, m)| m)
            .collect();
        let d7_ok = d7_rows.iter().filter(|m| m.ok).count();
        let d7_jvps: u64 = d7_rows.iter().map(|m| m.jvps).sum();
        let d7_cols: u64 = d7_rows.iter().map(|m| m.cols).sum();
        let d7_ir: u128 = d7_rows.iter().map(|m| m.work_v2_ir).sum();
        let d6_ok = d6_rows.iter().filter(|m| m.ok).count();
        let d6_jvps: u64 = d6_rows.iter().map(|m| m.jvps).sum();

        let passes_all_registered_accuracy_and_budget = ok_cells == 32
            && subset_of_p1
            && gt_3_p1_cells.is_empty()
            && max_att_ratio <= 1.2
            && cm.ok
            && cm.budget_exhausted <= 11;

        summary_arms.push(json!({
            "arm": arm,
            "vr1b_ok_cells": ok_cells,
            "vr1b_gt_1_5x_twin_count": gt_1_5_cells.len(),
            "vr1b_gt_1_5x_twin_subset_of_p1": subset_of_p1,
            "vr1b_gt_1_5x_twin_cells": gt_1_5_cells,
            "vr1b_gt_3x_p1_count": gt_3_p1_cells.len(),
            "vr1b_gt_3x_p1_cells": gt_3_p1_cells,
            "vr1b_max_err_over_p1": max_err_over_p1,
            "vr1b_max_attempts_over_p1": max_att_ratio,
            "vr1b_budget_exhausted": vr1b_exh,
            "vr1b_jvps": vr1b_jvps,
            "vr1b_cols": vr1b_cols,
            "vr1b_jvp_over_reg": (vr1b_jvps as f64) / (reg_vr1b_jvp.max(1) as f64),
            "vr1b_work_v2_ir": vr1b_ir.to_string(),
            "cusp1d_ok": cm.ok,
            "cusp1d_attempts": cm.attempts,
            "cusp1d_budget_exhausted": cm.budget_exhausted,
            "cusp1d_jvps": cm.jvps,
            "cusp1d_cols": cm.cols,
            "cusp1d_work_v2_ir": cm.work_v2_ir.to_string(),
            "cusp1d_refused": cm.refused,
            "d7_ok_cells": d7_ok,
            "d7_jvps": d7_jvps,
            "d7_cols": d7_cols,
            "d7_jvp_over_reg": (d7_jvps as f64) / (reg_d7_jvp.max(1) as f64),
            "d7_work_v2_ir": d7_ir.to_string(),
            "d6_ok_cells": d6_ok,
            "d6_jvps": d6_jvps,
            "refused_sample": refused_msgs,
            "passes_all_registered_accuracy_and_budget": passes_all_registered_accuracy_and_budget,
        }));
    }

    let doc = json!({
        "schema": "vigilode.referee-exec-fix-20261208.rl-n16-stage-eval-r2.v1",
        "node_id": "AF-1",
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "b02_corpus_reproduction": {
            "ok": b02_ok,
            "vr1b_S_cols": s_vr1b_cols,
            "vr1b_S_jvps": s_vr1b_jvps,
            "vr1b_P1_cols": p1_vr1b_cols,
            "vr1b_P1_jvps": p1_vr1b_jvps,
            "cusp1d_S_budget_exhausted": cusp_s_exh,
            "cusp1d_P1_budget_exhausted": cusp_p1_exh,
            "cusp1d_P2_budget_exhausted": cusp_p2_exh,
            "p1_gt_1_5x_twin_cells": p1_gt_1_5_cells
        },
        "arms": summary_arms
    });

    if let Some(parent) = Path::new(out_path).parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(out_path, serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
    println!("RL-N16 complete: b02_ok={b02_ok}, wrote {out_path}");
}
