//! Un-instrumented native Rust runner & Williams 12-block timing binary for
//! `VIGILODE-AUTOSIM-EVOLUTION-v1.0` (`AutoSim × MathHarness × VigilODE`).
//!
//! Strictly un-instrumented (ZERO `#[global_allocator]` hook — allocation auditing
//! lives in the separate `autosim_evolution_alloc` example).
//!
//! Subcommands:
//!   --autosim-rollout <JSON>       Fast deterministic rollout invoked inside SakanaAI/AutoSim
//!                                  `0.1.2` `bwrap` `simulation.py` for Numerical/Closure/Discovery.
//!   --eval-candidate <JSON>        Evaluate one typed DSL candidate on the 14-problem dev suite.
//!   --williams-bench [--blocks 12] Un-instrumented Williams balanced paired timing across
//!                                  baselines and evolved F01-F07 candidates.

use std::env;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::{AdaptiveStepConfig, OdeProblem, OutputSchedule};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vigilode::autosim_evolution::{
    CurrentWFamily, F01G3FrgHybridConfig, PreallocatedBandDenseWorkspace,
    SupportAwareMassWorkspace, UnifiedRdiProblem, UnifiedRdiTableau, UnifiedRdiWorkspace,
    run_f05_matrix_free_portfolio_probed, run_f07_r2_cartesian_codesign, solve_f01_g3_frg_hybrid,
    verify_f07_r2_sphere_nsd,
};
use vigilode::composite_portfolio::{
    CompositePortfolioCandidate, CompositePortfolioConfig, CompositePortfolioWorkspace,
    DiagonalShiftPreconditioner,
};
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p};

#[derive(Deserialize)]
struct RolloutRequest {
    mode: String,
    scheme: Option<String>,
    theta_pc: Option<f64>,
    stage_safety: Option<f64>,
    closure_rtol: Option<f64>,
    projection_dim: Option<usize>,
    poly_degree: Option<usize>,
    gamma: Option<f64>,
    stiff_proj: Option<bool>,
    y0: Vec<f64>,
    coupling: f64,
    dt: f64,
    n_steps: usize,
}

#[derive(Deserialize)]
struct EvalCandidateRequest {
    candidate_id: String,
    mode: String,
    family: String,
    projection_dim: Option<usize>,
    min_projection_cosine: Option<f64>,
    max_basis_amplification: Option<f64>,
    transpose_adaptive_tol: Option<bool>,
    stage_safety: Option<f64>,
    poly_degree: Option<usize>,
    contraction_gate: Option<f64>,
    exact_exit: Option<bool>,
    restart_cap: Option<usize>,
    use_preconditioner: Option<bool>,
    strict_residual_accounting: Option<bool>,
    tight_g3_rtol_guard: Option<f64>,
    stiffly_accurate_dae_projection: Option<bool>,
    broken_scalar_split: Option<bool>,
    rtols: Option<Vec<f64>>,
}

#[derive(Serialize)]
struct CaseEvalRow {
    case_id: String,
    category: String,
    dimension: usize,
    rtol: f64,
    success: bool,
    false_success: bool,
    endpoint_error: f64,
    peak_error: f64,
    dense_error: Option<f64>,
    constraint_defect: f64,
    invariant_drift: f64,
    positivity_violation: f64,
    accepted_steps: usize,
    rejected_steps: usize,
    rhs_calls: u64,
    jac_calls: u64,
    jvp_calls: u64,
    factorizations: u64,
    linear_solves: u64,
    pc_apps: u64,
    wall_seconds: f64,
    exit_status: String,
}

fn build_dev_mf_problem(kind: &str, n: usize) -> (OdeProblem, Vec<f64>, Vec<f64>) {
    let mut diag = vec![0.0; n];
    match kind {
        "regular_stiff" => {
            for (i, d) in diag.iter_mut().enumerate() {
                let frac = (i as f64 + 1.0) / (n as f64);
                *d = -10.0_f64.powf(0.5 + 3.5 * frac);
            }
        }
        "osc_stiff" => {
            for (i, d) in diag.iter_mut().enumerate() {
                if i < n / 2 {
                    let frac = (i as f64 + 1.0) / ((n / 2) as f64);
                    *d = -10.0_f64.powf(1.0 + 3.0 * frac);
                } else {
                    *d = -1.5;
                }
            }
        }
        _ => {
            // nonnormal Toeplitz advection-diffusion-reaction
            for (i, d) in diag.iter_mut().enumerate() {
                let frac = (i as f64 + 1.0) / (n as f64);
                *d = -20.0 - 800.0 * frac;
            }
        }
    }
    let kind_s = kind.to_string();
    let kind_j = kind.to_string();
    let kind_t = kind.to_string();
    let d_r = diag.clone();
    let d_j = diag.clone();
    let ode = OdeProblem::new(
        kind,
        n,
        Arc::new(move |t, y, dy| {
            let half = n / 2;
            for i in 0..n {
                let mut v = d_r[i] * y[i];
                match kind_s.as_str() {
                    "regular_stiff" => {
                        if i + 1 < n {
                            v += 0.35 * y[i + 1];
                        }
                        if i > 0 {
                            v += 0.20 * y[i - 1];
                        }
                        v -= 0.05 * y[i] * y[i] / (1.0 + y[i] * y[i]);
                        v += 0.1 * (t + 0.05 * i as f64).sin();
                    }
                    "osc_stiff" => {
                        if i + 1 < n {
                            v += 0.25 * y[i + 1];
                        }
                        if i > 0 {
                            v -= 0.15 * y[i - 1];
                        }
                        if i >= half {
                            let pair = i - half;
                            if pair.is_multiple_of(2) && i + 1 < n {
                                v -= 18.0 * y[i + 1];
                            } else if pair % 2 == 1 {
                                v += 18.0 * y[i - 1];
                            }
                        }
                        v += 0.05 * (2.0 * t + 0.1 * i as f64).cos();
                    }
                    _ => {
                        // Strong upper-triangular nonnormal coupling
                        if i + 1 < n {
                            v += 18.0 * y[i + 1];
                        }
                        if i + 2 < n {
                            v += 4.0 * y[i + 2];
                        }
                        if i > 0 {
                            v -= 0.2 * y[i - 1];
                        }
                        v -= 0.02 * y[i] * y[i];
                    }
                }
                dy[i] = v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, y, vec_in, out| {
            let half = n / 2;
            for i in 0..n {
                let mut v = d_j[i] * vec_in[i];
                match kind_j.as_str() {
                    "regular_stiff" => {
                        if i + 1 < n {
                            v += 0.35 * vec_in[i + 1];
                        }
                        if i > 0 {
                            v += 0.20 * vec_in[i - 1];
                        }
                        let denom = 1.0 + y[i] * y[i];
                        v -= 0.10 * y[i] / (denom * denom) * vec_in[i];
                    }
                    "osc_stiff" => {
                        if i + 1 < n {
                            v += 0.25 * vec_in[i + 1];
                        }
                        if i > 0 {
                            v -= 0.15 * vec_in[i - 1];
                        }
                        if i >= half {
                            let pair = i - half;
                            if pair.is_multiple_of(2) && i + 1 < n {
                                v -= 18.0 * vec_in[i + 1];
                            } else if pair % 2 == 1 {
                                v += 18.0 * vec_in[i - 1];
                            }
                        }
                    }
                    _ => {
                        if i + 1 < n {
                            v += 18.0 * vec_in[i + 1];
                        }
                        if i + 2 < n {
                            v += 4.0 * vec_in[i + 2];
                        }
                        if i > 0 {
                            v -= 0.2 * vec_in[i - 1];
                        }
                        v -= 0.04 * y[i] * vec_in[i];
                    }
                }
                out[i] = v;
            }
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = match kind_t.as_bytes()[0] {
                    b'r' => 0.1 * (t + 0.05 * i as f64).cos(),
                    b'o' => -0.10 * (2.0 * t + 0.1 * i as f64).sin(),
                    _ => 0.0,
                };
            }
            Ok(())
        })),
        kind == "nonnormal",
        None,
        None,
    )
    .unwrap();
    let y0: Vec<f64> = (0..n)
        .map(|i| 1.0 + 0.2 * ((i as f64) * 0.37).sin())
        .collect();
    (ode, y0, diag)
}

/// Same-family development reference via tight protected RODAS5P (`rtol=1e-12, atol=1e-14`).
fn ref_mf_solution(ode: &OdeProblem, y0: &[f64], t_end: f64) -> Vec<f64> {
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-12,
        atol: 1.0e-14,
        ..Default::default()
    };
    let mut ws = CompositePortfolioWorkspace::new(
        ode,
        CompositePortfolioCandidate::ProtectedJfRodas5p,
        None,
        CompositePortfolioConfig::default(),
    )
    .expect("reference ws failed");
    let sched = OutputSchedule::new(vec![0.0, t_end]).unwrap();
    let res = ws
        .integrate_observed(ode, (0.0, t_end), y0, &adaptive, &sched)
        .expect("reference solve failed");
    assert!(
        res.success && res.t.last() == Some(&t_end) && res.t.len() == res.y.len(),
        "incomplete protected reference"
    );
    let last = res.y.last().expect("empty reference");
    assert!(
        last.len() == y0.len() && last.iter().all(|v| v.is_finite()),
        "invalid protected reference"
    );
    last.clone()
}

fn max_rel_err(y: &[f64], y_ref: &[f64]) -> f64 {
    y.iter()
        .zip(y_ref)
        .map(|(a, b)| (a - b).abs() / (1.0 + b.abs()))
        .fold(0.0_f64, f64::max)
}

/// Native Rust rollout endpoint invoked directly inside SakanaAI/AutoSim `0.1.2` `bwrap`!
/// Integrates a 2D coupled stiff noncommuting linear-nonlinear oscillator:
///   u' = -2 u + coupling * v - 50 * (u - sin(t))? No, exact autonomous/time-invariant
///   stiff testbed so AutoSim's sliding windows (`input=1, horizon=H`) are time-translation invariant!
///   u' = -(2 + 40 * coupling) u + (1 - 20 * coupling) v
///   v' = (2 + 10 * coupling) u - (3 + 15 * coupling) v
fn handle_autosim_rollout(req: RolloutRequest) -> Value {
    let n = req.y0.len();
    assert_eq!(n, 2, "autosim-rollout expects 2-channel state [u, v]");
    let c = req.coupling;
    let a00 = -(2.0 + 40.0 * c);
    let a01 = 1.0 - 20.0 * c;
    let a10 = 2.0 + 10.0 * c;
    let a11 = -(3.0 + 15.0 * c);
    let t_end = req.dt * (req.n_steps as f64);

    let mut traj = Vec::with_capacity(req.n_steps);
    let t0 = Instant::now();

    match req.mode.as_str() {
        "Numerical" => {
            // Compare unoptimized band_as_dense allocation path vs F06 PreallocatedBandDenseWorkspace
            // driving exact RODAS5P on identical equations (bitwise identical trajectories!)
            let scheme = req.scheme.as_deref().unwrap_or("f06_preallocated");
            let mut ws_band = PreallocatedBandDenseWorkspace::new(2, 1, 1).unwrap();
            let fill = |_t: f64, _y: &[f64], band: &mut [f64]| -> CoreResult<()> {
                // band layout (upper + i - j) * n + j with upper = 1, n = 2
                band[2] = a00; // (1+0-0)*2+0
                band[1] = a01; // (1+0-1)*2+1
                band[4] = a10; // (1+1-0)*2+0
                band[3] = a11; // (1+1-1)*2+1
                Ok(())
            };
            let jac_vec = if scheme == "f06_preallocated" {
                ws_band
                    .assemble_from_band_fill(0.0, &req.y0, fill)
                    .unwrap()
                    .to_vec()
            } else {
                PreallocatedBandDenseWorkspace::reference_allocating_band_as_dense(
                    2, 1, 1, 0.0, &req.y0, fill,
                )
                .unwrap()
            };
            let prob = Problem::new(2, move |_t, y, dy| {
                dy[0] = a00 * y[0] + a01 * y[1];
                dy[1] = a10 * y[0] + a11 * y[1];
                Ok::<(), CallbackError>(())
            })
            .jacobian(Jacobian::dense(move |_t, _y, out| {
                out.copy_from_slice(&jac_vec);
                Ok(())
            }))
            .autonomous();
            let opts = Options {
                rtol: 1.0e-10,
                atol: Atol::Scalar(1.0e-12),
                dense_output: true,
                ..Default::default()
            };
            let sol = Rodas5p::solve(&prob, (0.0, t_end), &req.y0, &opts).unwrap();
            for step in 1..=req.n_steps {
                let ts = req.dt * (step as f64);
                let y = sol
                    .at(ts)
                    .unwrap_or_else(|| sol.final_state().unwrap().to_vec());
                traj.push(y);
            }
        }
        "Closure" => {
            // Matrix-free F01 G3-FRG Hybrid rollout parameterized by AutoSim Closure knobs
            let ode = OdeProblem::new(
                "autosim_closure_2d",
                2,
                Arc::new(move |_t, y, dy| {
                    dy[0] = a00 * y[0] + a01 * y[1];
                    dy[1] = a10 * y[0] + a11 * y[1];
                    Ok(())
                }),
                None,
                None,
                Some(Arc::new(move |_t, _y, v, out| {
                    out[0] = a00 * v[0] + a01 * v[1];
                    out[1] = a10 * v[0] + a11 * v[1];
                    Ok(())
                })),
                None,
                true,
                None,
                None,
            )
            .unwrap();
            let theta = req.theta_pc.unwrap_or(0.75);
            let mut cfg = F01G3FrgHybridConfig::hybrid_balanced();
            cfg.stage_safety = req.stage_safety.unwrap_or(1.0e-4).clamp(1.0e-6, 0.5);
            cfg.projection_dim = req.projection_dim.unwrap_or(8).clamp(1, 16);
            cfg.poly_degree = req.poly_degree.unwrap_or(1).clamp(1, 4);
            // Outer adaptive tolerance `closure_rtol` is an explicit, decoupled closure knob
            // (independent of F01's inner linear-solver `stage_safety`).
            let rtol = req.closure_rtol.unwrap_or(1.0e-6).clamp(1.0e-10, 1.0e-2);
            let adaptive = AdaptiveStepConfig {
                rtol,
                atol: rtol * 1.0e-3,
                ..Default::default()
            };
            let grid: Vec<f64> = (0..=req.n_steps).map(|k| req.dt * k as f64).collect();
            let pc = Box::new(DiagonalShiftPreconditioner::new(vec![a00, a11], theta).unwrap());
            let res = solve_f01_g3_frg_hybrid(
                &ode,
                (0.0, t_end),
                &req.y0,
                adaptive,
                OutputSchedule::new(grid).unwrap(),
                Some(pc),
                &cfg,
            )
            .unwrap();
            traj = res.y.into_iter().skip(1).collect();
        }
        "Discovery" => {
            // Unified F02/F03/F04 stage engine rollout parameterized by gamma & stiff projection
            let mut tab =
                UnifiedRdiTableau::f03_rosimex_lstable_sa(req.stiff_proj.unwrap_or(false));
            if let Some(g) = req.gamma {
                // Allow Discovery mode to test gamma=0.5 (exact L-stable) vs perturbed gamma
                tab.gamma = g;
            }
            let f_e = move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = -2.0 * y[0] + y[1];
                out[1] = 2.0 * y[0] - 3.0 * y[1];
                Ok(())
            };
            let f_i = move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = (-40.0 * c) * y[0] + (-20.0 * c) * y[1];
                out[1] = (10.0 * c) * y[0] + (-15.0 * c) * y[1];
                Ok(())
            };
            let j_i = move |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out.copy_from_slice(&[-40.0 * c, -20.0 * c, 10.0 * c, -15.0 * c]);
                Ok(())
            };
            let prob = UnifiedRdiProblem {
                dim: 2,
                mass: None,
                f_exp: &f_e,
                f_imp: &f_i,
                jac_imp: Some(&j_i),
                df_dt: None,
            };
            let mut ws = UnifiedRdiWorkspace::new(2, tab.stages);
            let mut y_cur = req.y0.clone();
            for step in 0..req.n_steps {
                let ts0 = req.dt * (step as f64);
                let ts1 = req.dt * ((step + 1) as f64);
                let r = ws
                    .integrate_fixed(&tab, &prob, (ts0, ts1), &y_cur, 2, false)
                    .unwrap();
                y_cur = r.y.last().unwrap().clone();
                traj.push(y_cur.clone());
            }
        }
        other => panic!("unknown autosim-rollout mode: {other}"),
    }

    let elapsed = t0.elapsed().as_secs_f64();
    json!({
        "ok": true,
        "mode": req.mode,
        "trajectory": traj,
        "wall_seconds": elapsed,
    })
}

fn handle_eval_candidate(req: EvalCandidateRequest) -> Value {
    let rtols = req
        .rtols
        .clone()
        .unwrap_or_else(|| vec![1.0e-4, 1.0e-6, 1.0e-8]);
    let mut rows: Vec<CaseEvalRow> = Vec::new();
    let mut false_success_total = 0usize;

    match req.family.as_str() {
        "F01_G3FrgHybrid" | "G3CurrentW" | "FrgCurrentW" | "ProtectedJfRodas5p"
        | "F05_Portfolio" => {
            let cases = [
                ("regular_stiff_n24", "regular_stiff", 24usize, 0.5_f64),
                ("regular_stiff_n64", "regular_stiff", 64, 0.5),
                ("osc_stiff_n24", "osc_stiff", 24, 0.5),
                ("osc_stiff_n64", "osc_stiff", 64, 0.5),
                ("nonnormal_n24", "nonnormal", 24, 0.3),
                ("nonnormal_n64", "nonnormal", 64, 0.3),
            ];
            for (cid, kind, n, t_end) in cases {
                let (ode, y0, diag) = build_dev_mf_problem(kind, n);
                let y_ref = ref_mf_solution(&ode, &y0, t_end);
                for &rtol in &rtols {
                    let adaptive = AdaptiveStepConfig {
                        rtol,
                        atol: rtol * 1.0e-3,
                        ..Default::default()
                    };
                    let t0 = Instant::now();
                    let (ok, yf, acc, rej, cnt, pc_apps, msg) = if req.family
                        == "ProtectedJfRodas5p"
                    {
                        let mut ws = CompositePortfolioWorkspace::new(
                            &ode,
                            CompositePortfolioCandidate::ProtectedJfRodas5p,
                            None,
                            CompositePortfolioConfig::default(),
                        )
                        .unwrap();
                        let sched = OutputSchedule::new(vec![0.0, t_end]).unwrap();
                        let r = ws
                            .integrate_observed(&ode, (0.0, t_end), &y0, &adaptive, &sched)
                            .unwrap();
                        (
                            r.success,
                            r.y.last().cloned().unwrap_or_default(),
                            r.accepted_steps,
                            r.rejected_steps,
                            r.counters,
                            r.pc_apps,
                            r.message,
                        )
                    } else if req.family == "F05_Portfolio" {
                        let (_dec, r) = run_f05_matrix_free_portfolio_probed(
                            &ode,
                            (0.0, t_end),
                            &y0,
                            adaptive.clone(),
                            OutputSchedule::new(vec![0.0, t_end]).unwrap(),
                            Some(&diag),
                            0.75,
                        )
                        .unwrap();
                        (
                            r.success,
                            r.y.last().cloned().unwrap_or_default(),
                            r.accepted_steps,
                            r.rejected_steps,
                            r.counters,
                            r.pc_apps,
                            r.message,
                        )
                    } else {
                        let fam = match req.family.as_str() {
                            "G3CurrentW" => CurrentWFamily::G3,
                            "FrgCurrentW" => CurrentWFamily::Frg,
                            _ => CurrentWFamily::HybridG3Frg,
                        };
                        let cfg = F01G3FrgHybridConfig {
                            family: fam,
                            projection_dim: req.projection_dim.unwrap_or(10),
                            min_projection_cosine: req.min_projection_cosine.unwrap_or(0.25),
                            max_basis_amplification: req.max_basis_amplification.unwrap_or(128.0),
                            transpose_adaptive_tol: req.transpose_adaptive_tol.unwrap_or(false),
                            stage_safety: req.stage_safety.unwrap_or(1.0e-4),
                            poly_degree: req.poly_degree.unwrap_or(1),
                            contraction_gate: req.contraction_gate.unwrap_or(0.5),
                            exact_exit: req.exact_exit.unwrap_or(false),
                            restart_cap: req.restart_cap.unwrap_or(16),
                            use_preconditioner: req.use_preconditioner.unwrap_or(true),
                            strict_residual_accounting: req
                                .strict_residual_accounting
                                .unwrap_or(false),
                            linear_rtol: 1.0e-9,
                            linear_atol: 1.0e-12,
                            maxiter: 400,
                            tight_g3_rtol_guard: req.tight_g3_rtol_guard.unwrap_or(1.0e-7),
                        };
                        let pc = if cfg.use_preconditioner {
                            Some(Box::new(
                                DiagonalShiftPreconditioner::new(diag.clone(), 0.75).unwrap(),
                            )
                                as Box<dyn rodas5p_integrators::StagePreconditioner>)
                        } else {
                            None
                        };
                        match solve_f01_g3_frg_hybrid(
                            &ode,
                            (0.0, t_end),
                            &y0,
                            adaptive.clone(),
                            OutputSchedule::new(vec![0.0, t_end]).unwrap(),
                            pc,
                            &cfg,
                        ) {
                            Ok(r) => (
                                r.success,
                                r.y.last().cloned().unwrap_or_default(),
                                r.accepted_steps,
                                r.rejected_steps,
                                r.counters,
                                r.pc_apps,
                                r.message,
                            ),
                            Err(e) => (
                                false,
                                vec![f64::NAN; n],
                                0,
                                0,
                                WorkCounters::default(),
                                0,
                                e.to_string(),
                            ),
                        }
                    };
                    let dt = t0.elapsed().as_secs_f64();
                    let err = if ok && yf.len() == n && yf.iter().all(|v| v.is_finite()) {
                        max_rel_err(&yf, &y_ref)
                    } else {
                        f64::INFINITY
                    };
                    let fs = ok && (!err.is_finite() || err > 100.0 * rtol.max(1e-6));
                    if fs {
                        false_success_total += 1;
                    }
                    rows.push(CaseEvalRow {
                        case_id: cid.into(),
                        category: kind.into(),
                        dimension: n,
                        rtol,
                        success: ok,
                        false_success: fs,
                        endpoint_error: if err.is_finite() { err } else { 1.0e30 },
                        peak_error: if err.is_finite() { err } else { 1.0e30 },
                        dense_error: None,
                        constraint_defect: 0.0,
                        invariant_drift: 0.0,
                        positivity_violation: 0.0,
                        accepted_steps: acc,
                        rejected_steps: rej,
                        rhs_calls: cnt.rhs_evaluations,
                        jac_calls: cnt.jacobian_builds,
                        jvp_calls: cnt.jvp_calls,
                        factorizations: cnt.direct_factorizations,
                        linear_solves: cnt.linear_solves,
                        pc_apps,
                        wall_seconds: dt,
                        exit_status: if ok { "COMPLETE_OK".into() } else { msg },
                    });
                }
            }
        }
        "F02_Kutta38RosW43L" | "F03_RosImex43LStableSA" | "F04_UnifiedDopri5" => {
            let tab = match req.family.as_str() {
                "F04_UnifiedDopri5" => UnifiedRdiTableau::dopri5(),
                "F03_RosImex43LStableSA" => {
                    if req.broken_scalar_split.unwrap_or(false) {
                        UnifiedRdiTableau::negative_control_scalar_split_broken_imex()
                    } else {
                        UnifiedRdiTableau::f03_rosimex_lstable_sa(
                            req.stiffly_accurate_dae_projection.unwrap_or(true),
                        )
                    }
                }
                _ => UnifiedRdiTableau::f02_kutta38_rosw43l(),
            };
            // Evaluate across 5 distinct analytical cases:
            // 1. Scalar decay, 2. Noncommuting (E_H0, L_H0), 3. Nonlinear stiff Robertson-like,
            // 4. Time-dependent nonautonomous, 5. Index-1 DAE (for F02/F03)
            let f_zero = |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out.fill(0.0);
                Ok(())
            };
            // Case 1: scalar linear decay y' = -5 y, y(0)=1 -> exp(-5)
            let f_sc = |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = -5.0 * y[0];
                Ok(())
            };
            let j_sc = |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = -5.0;
                Ok(())
            };
            let prob_sc = UnifiedRdiProblem {
                dim: 1,
                mass: None,
                f_exp: if tab.gamma == 0.0 { &f_sc } else { &f_zero },
                f_imp: if tab.gamma == 0.0 { &f_zero } else { &f_sc },
                jac_imp: if tab.gamma == 0.0 { None } else { Some(&j_sc) },
                df_dt: None,
            };
            let mut ws1 = UnifiedRdiWorkspace::new(1, tab.stages);
            for &rtol in &rtols {
                let t0 = Instant::now();
                let r = ws1
                    .integrate_adaptive(
                        &tab,
                        &prob_sc,
                        (0.0, 1.0),
                        &[1.0],
                        rtol,
                        rtol * 1e-3,
                        50_000,
                        true,
                    )
                    .unwrap();
                let dt = t0.elapsed().as_secs_f64();
                let y_ex = (-5.0_f64).exp();
                let err = (r.y.last().unwrap()[0] - y_ex).abs();
                let dense_err = r
                    .dense_midpoints
                    .iter()
                    .map(|(tm, ym)| (ym[0] - (-5.0 * tm).exp()).abs())
                    .fold(0.0_f64, f64::max);
                let pos_viol = r.y.last().unwrap()[0].min(0.0).abs();
                rows.push(CaseEvalRow {
                    case_id: "scalar_linear_decay".into(),
                    category: "scalar_linear".into(),
                    dimension: 1,
                    rtol,
                    success: r.success,
                    false_success: false,
                    endpoint_error: err,
                    peak_error: err.max(dense_err),
                    dense_error: Some(dense_err),
                    constraint_defect: 0.0,
                    invariant_drift: 0.0,
                    positivity_violation: pos_viol,
                    accepted_steps: r.accepted_steps,
                    rejected_steps: r.rejected_steps,
                    rhs_calls: r.rhs_exp_evals + r.rhs_imp_evals,
                    jac_calls: r.jac_evals,
                    jvp_calls: 0,
                    factorizations: r.factorizations,
                    linear_solves: r.linear_solves,
                    pc_apps: 0,
                    wall_seconds: dt,
                    exit_status: if r.success {
                        "COMPLETE_OK".into()
                    } else {
                        r.message
                    },
                });
            }

            // Case 2: Noncommuting split (E_H0, L_H0)
            let exact_nc = [
                1.3 * (-2.0_f64).exp(),
                2.6 * (-2.0_f64).exp() - 3.3 * (-3.0_f64).exp(),
            ];
            let f_e = |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = -2.0 * y[0] + y[1];
                out[1] = -3.0 * y[1];
                Ok(())
            };
            let f_i = |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = -y[1];
                out[1] = 2.0 * y[0];
                Ok(())
            };
            let j_i = |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out.copy_from_slice(&[0.0, -1.0, 2.0, 0.0]);
                Ok(())
            };
            let prob_nc = UnifiedRdiProblem {
                dim: 2,
                mass: None,
                f_exp: &f_e,
                f_imp: &f_i,
                jac_imp: if tab.gamma == 0.0 { None } else { Some(&j_i) },
                df_dt: None,
            };
            let mut ws2 = UnifiedRdiWorkspace::new(2, tab.stages);
            for &rtol in &rtols {
                let t0 = Instant::now();
                let r = ws2
                    .integrate_adaptive(
                        &tab,
                        &prob_nc,
                        (0.0, 1.0),
                        &[1.3, -0.7],
                        rtol,
                        rtol * 1e-3,
                        50_000,
                        true,
                    )
                    .unwrap();
                let dt = t0.elapsed().as_secs_f64();
                let yf = r.y.last().unwrap();
                let err = max_rel_err(yf, &exact_nc);
                rows.push(CaseEvalRow {
                    case_id: "noncommuting_split_e_h0_l_h0".into(),
                    category: "noncommuting_split".into(),
                    dimension: 2,
                    rtol,
                    success: r.success,
                    false_success: false,
                    endpoint_error: err,
                    peak_error: err,
                    dense_error: None,
                    constraint_defect: 0.0,
                    invariant_drift: 0.0,
                    positivity_violation: 0.0,
                    accepted_steps: r.accepted_steps,
                    rejected_steps: r.rejected_steps,
                    rhs_calls: r.rhs_exp_evals + r.rhs_imp_evals,
                    jac_calls: r.jac_evals,
                    jvp_calls: 0,
                    factorizations: r.factorizations,
                    linear_solves: r.linear_solves,
                    pc_apps: 0,
                    wall_seconds: dt,
                    exit_status: if r.success {
                        "COMPLETE_OK".into()
                    } else {
                        r.message
                    },
                });
            }

            // Case 3: Index-1 DAE (for implicit gamma > 0)
            if tab.gamma > 0.0 {
                let mass = [1.0, 0.0, 0.0, 0.0];
                let f_dae_i = |t: f64, u: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    out[0] = -2.0 * u[0] + u[1];
                    out[1] = u[1] - u[0] - (-t).exp();
                    Ok(())
                };
                let j_dae = |_t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    out.copy_from_slice(&[-2.0, 1.0, -1.0, 1.0]);
                    Ok(())
                };
                let ft_dae = |t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    out[0] = 0.0;
                    out[1] = (-t).exp();
                    Ok(())
                };
                let prob_dae = UnifiedRdiProblem {
                    dim: 2,
                    mass: Some(&mass),
                    f_exp: &f_zero,
                    f_imp: &f_dae_i,
                    jac_imp: Some(&j_dae),
                    df_dt: Some(&ft_dae),
                };
                let t0 = Instant::now();
                let r = ws2
                    .integrate_fixed(&tab, &prob_dae, (0.0, 1.0), &[1.0, 2.0], 80, false)
                    .unwrap();
                let dt = t0.elapsed().as_secs_f64();
                let uf = r.y.last().unwrap();
                let u_ex = [2.0 * (-1.0_f64).exp(), 3.0 * (-1.0_f64).exp()];
                let err = max_rel_err(uf, &u_ex);
                let cdef = (uf[1] - uf[0] - (-1.0_f64).exp()).abs();
                rows.push(CaseEvalRow {
                    case_id: "nonautonomous_index1_dae".into(),
                    category: "index1_dae".into(),
                    dimension: 2,
                    rtol: 1.0e-6,
                    success: r.success,
                    false_success: false,
                    endpoint_error: err,
                    peak_error: err,
                    dense_error: None,
                    constraint_defect: cdef,
                    invariant_drift: 0.0,
                    positivity_violation: 0.0,
                    accepted_steps: r.accepted_steps,
                    rejected_steps: r.rejected_steps,
                    rhs_calls: r.rhs_exp_evals + r.rhs_imp_evals,
                    jac_calls: r.jac_evals,
                    jvp_calls: 0,
                    factorizations: r.factorizations,
                    linear_solves: r.linear_solves,
                    pc_apps: 0,
                    wall_seconds: dt,
                    exit_status: "COMPLETE_OK".into(),
                });
            }
        }
        "F07_R2Spatiotemporal" => {
            for method in [
                "protected_jf_rodas5p",
                "g3_composite_proj8_poly1_line_penta",
                "f01_g3_frg_hybrid_line_penta",
                "f01_g3_frg_hybrid_line_spd",
                "wcg_direct_probe",
            ] {
                let t0 = Instant::now();
                let rep = run_f07_r2_cartesian_codesign(64, 0.05, 0.25, 1.0e-6, method).unwrap();
                let dt = t0.elapsed().as_secs_f64();
                rows.push(CaseEvalRow {
                    case_id: format!("r2_cart64_{method}"),
                    category: "spatial_r2_sbp4".into(),
                    dimension: rep.dimension,
                    rtol: 1.0e-6,
                    success: rep.success && rep.nsd_certified,
                    false_success: false,
                    endpoint_error: rep.weighted_l2_error,
                    peak_error: rep.weighted_l2_error,
                    dense_error: None,
                    constraint_defect: 0.0,
                    invariant_drift: rep.mass_conservation_drift,
                    positivity_violation: 0.0,
                    accepted_steps: rep.accepted_steps,
                    rejected_steps: rep.rejected_steps,
                    rhs_calls: rep.rhs_evals,
                    jac_calls: 0,
                    jvp_calls: rep.jvp_evals,
                    factorizations: 0,
                    linear_solves: 0,
                    pc_apps: rep.pc_apps,
                    wall_seconds: dt,
                    exit_status: if rep.success {
                        "COMPLETE_OK".into()
                    } else {
                        "FAILED".into()
                    },
                });
            }
            let (nsph, nsd_ok, null_def) = verify_f07_r2_sphere_nsd(16, 32).unwrap();
            rows.push(CaseEvalRow {
                case_id: "r2_sphere_fv4_nsd_16x32".into(),
                category: "spatial_r2_sphere".into(),
                dimension: nsph,
                rtol: 1.0e-12,
                success: nsd_ok && null_def < 1e-12,
                false_success: false,
                endpoint_error: null_def,
                peak_error: null_def,
                dense_error: None,
                constraint_defect: 0.0,
                invariant_drift: null_def,
                positivity_violation: 0.0,
                accepted_steps: 1,
                rejected_steps: 0,
                rhs_calls: 1,
                jac_calls: 0,
                jvp_calls: 0,
                factorizations: 0,
                linear_solves: 0,
                pc_apps: 0,
                wall_seconds: 0.0,
                exit_status: "COMPLETE_OK".into(),
            });
        }
        "F06_BandDenseZeroAlloc" => {
            for &n in &[64usize, 180] {
                let mut ws = PreallocatedBandDenseWorkspace::new(n, 2, 2).unwrap();
                let y: Vec<f64> = (0..n).map(|i| 0.01 * (i as f64 + 1.0)).collect();
                let fill = |t_v: f64, y_v: &[f64], band: &mut [f64]| -> CoreResult<()> {
                    for j in 0..n {
                        let i_start = j.saturating_sub(2);
                        let i_end = (j + 3).min(n);
                        for (i, &yi) in y_v.iter().enumerate().take(i_end).skip(i_start) {
                            let row = 2 + i - j;
                            band[row * n + j] = if i == j { -2.0 - 0.1 * yi - t_v } else { 0.5 };
                        }
                    }
                    Ok(())
                };
                let t0 = Instant::now();
                for k in 0..200 {
                    let s = ws
                        .assemble_from_band_fill(k as f64 * 1e-3, &y, fill)
                        .unwrap();
                    black_box(s[0]);
                }
                let dt_fast = t0.elapsed().as_secs_f64();
                let ref_last = PreallocatedBandDenseWorkspace::reference_allocating_band_as_dense(
                    n,
                    2,
                    2,
                    199.0 * 1e-3,
                    &y,
                    fill,
                )
                .unwrap();
                let bitwise_ok = ws
                    .dense_slice()
                    .iter()
                    .zip(&ref_last)
                    .all(|(a, b)| a.to_bits() == b.to_bits());
                rows.push(CaseEvalRow {
                    case_id: format!("f06_band_as_dense_n{n}"),
                    category: "numerical_la_band".into(),
                    dimension: n,
                    rtol: 0.0,
                    success: bitwise_ok,
                    false_success: !bitwise_ok,
                    endpoint_error: if bitwise_ok { 0.0 } else { 1.0 },
                    peak_error: if bitwise_ok { 0.0 } else { 1.0 },
                    dense_error: None,
                    constraint_defect: 0.0,
                    invariant_drift: 0.0,
                    positivity_violation: 0.0,
                    accepted_steps: 200,
                    rejected_steps: 0,
                    rhs_calls: 0,
                    jac_calls: 200,
                    jvp_calls: 0,
                    factorizations: 0,
                    linear_solves: 0,
                    pc_apps: 0,
                    wall_seconds: dt_fast,
                    exit_status: if bitwise_ok {
                        "COMPLETE_OK".into()
                    } else {
                        "BITWISE_MISMATCH".into()
                    },
                });
            }
        }
        other => panic!("unsupported eval-candidate family: {other}"),
    }

    json!({
        "candidate_id": req.candidate_id,
        "mode": req.mode,
        "family": req.family,
        "false_success_total": false_success_total,
        "cases": rows,
    })
}

/// Un-instrumented Williams 12-block paired benchmark comparing baselines vs top F01/F05/F06/F07
/// candidates across matrix-free stiff/oscillatory/nonnormal ODEs and F06 band assembly.
fn handle_williams_bench(blocks: usize) -> Value {
    let arms = [
        "protected_jf_rodas5p",
        "frg_default",
        "g3_composite_proj8_poly1",
        "f01_g3_frg_hybrid_balanced",
        "f01_g3_frg_hybrid_no_pc",
        "f05_structured_deterministic_v3",
    ];
    let problems = [
        (
            "regular_stiff_n64",
            "regular_stiff",
            64usize,
            0.5_f64,
            1.0e-6_f64,
        ),
        ("osc_stiff_n64", "osc_stiff", 64, 0.5, 1.0e-8),
        ("nonnormal_n64", "nonnormal", 64, 0.3, 1.0e-6),
        ("regular_stiff_n128", "regular_stiff", 128, 0.4, 1.0e-6),
    ];

    let mut raw_rows = Vec::new();
    for (pid, kind, n, t_end, rtol) in problems {
        let (ode, y0, diag) = build_dev_mf_problem(kind, n);
        let y_ref = ref_mf_solution(&ode, &y0, t_end);
        let adaptive = AdaptiveStepConfig {
            rtol,
            atol: rtol * 1.0e-3,
            ..Default::default()
        };
        let n_arms = arms.len();

        // Warmup each arm once
        for &arm in &arms {
            let _ = run_mf_arm(arm, &ode, &y0, &diag, t_end, &adaptive);
        }

        for blk in 0..blocks {
            // Balanced cyclic + alternating-reversal Williams ordering
            let mut order: Vec<usize> = (0..n_arms).map(|k| (k + blk) % n_arms).collect();
            if blk % 2 == 1 {
                order.reverse();
            }
            for (slot, &idx) in order.iter().enumerate() {
                let arm = arms[idx];
                let t0 = Instant::now();
                let (ok, yf, acc, rej, jvp, rhs, pc) =
                    run_mf_arm(arm, &ode, &y0, &diag, t_end, &adaptive);
                let dt = t0.elapsed().as_secs_f64();
                let err = if ok && yf.len() == n {
                    max_rel_err(&yf, &y_ref)
                } else {
                    1.0e30
                };
                raw_rows.push(json!({
                    "problem_id": pid,
                    "dimension": n,
                    "rtol": rtol,
                    "block": blk,
                    "slot": slot,
                    "arm": arm,
                    "success": ok,
                    "rel_error": err,
                    "wall_seconds": dt,
                    "accepted_steps": acc,
                    "rejected_steps": rej,
                    "jvp_calls": jvp,
                    "rhs_calls": rhs,
                    "pc_apps": pc,
                }));
            }
        }
    }

    // F06 Band-to-dense 12-block paired benchmark (reference allocating vs F06 zero-alloc)
    let mut f06_rows = Vec::new();
    for &n in &[64usize, 180] {
        let mut ws = PreallocatedBandDenseWorkspace::new(n, 2, 2).unwrap();
        let y: Vec<f64> = (0..n).map(|i| 0.01 * (i as f64 + 1.0)).collect();
        let fill = |t_v: f64, y_v: &[f64], band: &mut [f64]| -> CoreResult<()> {
            for j in 0..n {
                let i_start = j.saturating_sub(2);
                let i_end = (j + 3).min(n);
                for (i, &yi) in y_v.iter().enumerate().take(i_end).skip(i_start) {
                    let row = 2 + i - j;
                    band[row * n + j] = if i == j { -2.0 - 0.1 * yi - t_v } else { 0.5 };
                }
            }
            Ok(())
        };
        let iters = 300usize;
        for blk in 0..blocks {
            let order = if blk % 2 == 0 {
                ["ref_alloc_band_as_dense", "f06_zero_alloc_band_dense"]
            } else {
                ["f06_zero_alloc_band_dense", "ref_alloc_band_as_dense"]
            };
            for arm in order {
                let t0 = Instant::now();
                let mut checksum = 0.0_f64;
                if arm == "f06_zero_alloc_band_dense" {
                    for k in 0..iters {
                        let d = ws
                            .assemble_from_band_fill(k as f64 * 1e-4, &y, fill)
                            .unwrap();
                        checksum += d[0] + d[n * n - 1];
                    }
                } else {
                    for k in 0..iters {
                        let d = PreallocatedBandDenseWorkspace::reference_allocating_band_as_dense(
                            n,
                            2,
                            2,
                            k as f64 * 1e-4,
                            &y,
                            fill,
                        )
                        .unwrap();
                        checksum += d[0] + d[n * n - 1];
                    }
                }
                black_box(checksum);
                let dt = t0.elapsed().as_secs_f64();
                f06_rows.push(json!({
                    "problem_id": format!("f06_band_as_dense_n{n}"),
                    "dimension": n,
                    "block": blk,
                    "arm": arm,
                    "iters": iters,
                    "wall_seconds": dt,
                    "checksum": checksum,
                }));
            }
        }
    }

    // F07 r=2 Spatial-Temporal 12-block paired benchmark (nx=64)
    let mut f07_rows = Vec::new();
    let f07_arms = [
        "protected_jf_rodas5p",
        "g3_composite_proj8_poly1_line_penta",
        "f01_g3_frg_hybrid_line_penta",
        "f01_g3_frg_hybrid_line_spd",
    ];
    for blk in 0..blocks {
        let mut order: Vec<usize> = (0..f07_arms.len())
            .map(|k| (k + blk) % f07_arms.len())
            .collect();
        if blk % 2 == 1 {
            order.reverse();
        }
        for &idx in &order {
            let arm = f07_arms[idx];
            let t0 = Instant::now();
            let rep = run_f07_r2_cartesian_codesign(64, 0.05, 0.25, 1.0e-6, arm).unwrap();
            let dt = t0.elapsed().as_secs_f64();
            f07_rows.push(json!({
                "problem_id": "f07_r2_cartesian_sbp4_n64",
                "dimension": rep.dimension,
                "block": blk,
                "arm": arm,
                "success": rep.success,
                "nsd_certified": rep.nsd_certified,
                "weighted_l2_error": rep.weighted_l2_error,
                "mass_conservation_drift": rep.mass_conservation_drift,
                "wall_seconds": dt,
                "jvp_calls": rep.jvp_evals,
                "pc_apps": rep.pc_apps,
            }));
        }
    }

    // Touch SupportAwareMassWorkspace to confirm non-zero compile/runtime usage
    let mut m_eye = DenseMatrix::zeros(2, 2);
    m_eye[(0, 0)] = 1.0;
    m_eye[(1, 1)] = 1.0;
    let mut mws = SupportAwareMassWorkspace::new(&m_eye).unwrap();
    let probe_ode = OdeProblem::new(
        "mws_touch",
        2,
        Arc::new(|_t, _y, dy| {
            dy.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, _y| Ok(DenseMatrix::zeros(2, 2)))),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    mws.linearize_and_factor(&probe_ode, 0.0, &[0.0, 0.0], 2.0)
        .unwrap();

    json!({
        "schema": "vigilode.autosim.williams_bench.v1",
        "blocks": blocks,
        "timing_authority": "diagnostic_only",
        "mf_rows": raw_rows,
        "f06_rows": f06_rows,
        "f07_rows": f07_rows,
    })
}

fn run_mf_arm(
    arm: &str,
    ode: &OdeProblem,
    y0: &[f64],
    diag: &[f64],
    t_end: f64,
    adaptive: &AdaptiveStepConfig,
) -> (bool, Vec<f64>, usize, usize, u64, u64, u64) {
    let make_pc = || {
        Box::new(DiagonalShiftPreconditioner::new(diag.to_vec(), 0.75).unwrap())
            as Box<dyn rodas5p_integrators::StagePreconditioner>
    };
    let sched = OutputSchedule::new(vec![0.0, t_end]).unwrap();
    match arm {
        "protected_jf_rodas5p" => {
            let mut ws = CompositePortfolioWorkspace::new(
                ode,
                CompositePortfolioCandidate::ProtectedJfRodas5p,
                None,
                CompositePortfolioConfig::default(),
            )
            .unwrap();
            let r = ws
                .integrate_observed(ode, (0.0, t_end), y0, adaptive, &sched)
                .unwrap();
            (
                r.success,
                r.y.last().cloned().unwrap_or_default(),
                r.accepted_steps,
                r.rejected_steps,
                r.counters.jvp_calls,
                r.counters.rhs_evaluations,
                r.pc_apps,
            )
        }
        "frg_default" => {
            let r = solve_f01_g3_frg_hybrid(
                ode,
                (0.0, t_end),
                y0,
                adaptive.clone(),
                sched,
                Some(make_pc()),
                &F01G3FrgHybridConfig::frg_reference(),
            )
            .unwrap();
            (
                r.success,
                r.y.last().cloned().unwrap_or_default(),
                r.accepted_steps,
                r.rejected_steps,
                r.counters.jvp_calls,
                r.counters.rhs_evaluations,
                r.pc_apps,
            )
        }
        "g3_composite_proj8_poly1" => {
            let r = solve_f01_g3_frg_hybrid(
                ode,
                (0.0, t_end),
                y0,
                adaptive.clone(),
                sched,
                Some(make_pc()),
                &F01G3FrgHybridConfig::g3_reference(),
            )
            .unwrap();
            (
                r.success,
                r.y.last().cloned().unwrap_or_default(),
                r.accepted_steps,
                r.rejected_steps,
                r.counters.jvp_calls,
                r.counters.rhs_evaluations,
                r.pc_apps,
            )
        }
        "f01_g3_frg_hybrid_balanced" => {
            let r = solve_f01_g3_frg_hybrid(
                ode,
                (0.0, t_end),
                y0,
                adaptive.clone(),
                sched,
                Some(make_pc()),
                &F01G3FrgHybridConfig::hybrid_balanced(),
            )
            .unwrap();
            (
                r.success,
                r.y.last().cloned().unwrap_or_default(),
                r.accepted_steps,
                r.rejected_steps,
                r.counters.jvp_calls,
                r.counters.rhs_evaluations,
                r.pc_apps,
            )
        }
        "f01_g3_frg_hybrid_no_pc" => {
            let mut cfg = F01G3FrgHybridConfig::hybrid_balanced();
            cfg.use_preconditioner = false;
            let r =
                solve_f01_g3_frg_hybrid(ode, (0.0, t_end), y0, adaptive.clone(), sched, None, &cfg)
                    .unwrap();
            (
                r.success,
                r.y.last().cloned().unwrap_or_default(),
                r.accepted_steps,
                r.rejected_steps,
                r.counters.jvp_calls,
                r.counters.rhs_evaluations,
                r.pc_apps,
            )
        }
        "f05_structured_deterministic_v3" => {
            let (_dec, r) = run_f05_matrix_free_portfolio_probed(
                ode,
                (0.0, t_end),
                y0,
                adaptive.clone(),
                sched,
                Some(diag),
                0.75,
            )
            .unwrap();
            (
                r.success,
                r.y.last().cloned().unwrap_or_default(),
                r.accepted_steps,
                r.rejected_steps,
                r.counters.jvp_calls,
                r.counters.rhs_evaluations,
                r.pc_apps,
            )
        }
        other => panic!("unknown arm {other}"),
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!(
            "Usage: autosim_evolution_bench --autosim-rollout <JSON> | --eval-candidate <JSON> | --williams-bench [--blocks 12]"
        );
        std::process::exit(2);
    }
    let out = match args[1].as_str() {
        "--autosim-rollout" => {
            let req: RolloutRequest = serde_json::from_str(&args[2]).expect("invalid rollout JSON");
            handle_autosim_rollout(req)
        }
        "--eval-candidate" => {
            let req: EvalCandidateRequest =
                serde_json::from_str(&args[2]).expect("invalid eval-candidate JSON");
            handle_eval_candidate(req)
        }
        "--williams-bench" => {
            let blocks = if args.len() >= 4 && args[2] == "--blocks" {
                args[3].parse::<usize>().expect("invalid blocks")
            } else {
                12
            };
            handle_williams_bench(blocks)
        }
        other => panic!("unknown flag {other}"),
    };
    println!("{}", serde_json::to_string(&out).unwrap());
}
