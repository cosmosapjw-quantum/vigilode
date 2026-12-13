#![allow(dead_code)]
//! Native M20 (`order`: internal algorithm mutations) verification & benchmark driver.
//!
//! Linked with `rustc_link.sh` (zero Cargo locks, zero mutations to repository files,
//! zero holdout/confirmatory accesses).

#[path = "../../../../../crates/vigilode/examples/rdi_h1/algebra.rs"]
mod algebra;

use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::Arc;

use rodas5p_core::frg_imex_algebra::{
    ARK4_3_6L2SA_TABLEAU, PartitionedImexTableau, verify_partitioned_imex_order4,
};
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{
    CoreResult, DenseMatrix, InitialGuess, LinearMethod, LinearSolverConfig, LuFactorization,
    PreconditionerKind, WorkCounters, rodas5p_coefficients,
};
use rodas5p_integrators::rdi_mixed::{MixedReadout, MixedWorkspace};
use rodas5p_integrators::{
    AdaptiveStepConfig, Dopri5Workspace, FastDenseSegments, ImexRosenbrockConfig,
    ImexRosenbrockWorkspace, ImexSplitProblem, LowDepthRowConfig, LowDepthRowFastWorkspace,
    LowDepthRowKind, OdeProblem, OutputSchedule, ParallelExecution, Rodas5pMfFastWorkspace,
    SparseDirectImexLinear, SparseLinearPart, StructuredBlockSystem, build_step_context,
    certify_second_correction, ppsw1, ptsw2b, raw_residual_transport_bound, raw_stage_allowance,
    rodas5p_dense_output, sequential_gamma, sequential_step,
};
use serde_json::{Value, json};
use vigilode::{
    Atol, CallbackError, CapabilitySet, Direction, GeneralOde, GeneralOdePolicy, InteriorError,
    Jacobian, Options, PeerMatrixFreeOptions, PeerOde, PeerSolveOptions, Problem, Rodas5p, Status,
    VigilODE,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
}

fn observed_orders(ns: &[usize], errs: &[f64]) -> Vec<Option<f64>> {
    let mut out = Vec::with_capacity(ns.len());
    for i in 0..ns.len() {
        if i == 0 || errs[i] <= 0.0 || errs[i - 1] <= 0.0 {
            out.push(None);
        } else {
            let ratio_h = (ns[i] as f64) / (ns[i - 1] as f64);
            out.push(Some((errs[i - 1] / errs[i]).ln() / ratio_h.ln()));
        }
    }
    out
}

// ============================================================================
// PART A: All 27 {D, R, A}^3 serial compositions across N in {1,2,4,8,16,32,64}
// ============================================================================

fn run_dra3_all_27(dra3_out: &str) -> Res<Value> {
    let graphs = algebra::graphs()?;
    let g_d = graphs.iter().find(|g| g.method == "DOPRI5").unwrap();
    let g_r = graphs.iter().find(|g| g.method == "RODAS5P").unwrap();
    let g_a = graphs.iter().find(|g| g.method == "ARK43").unwrap();

    let mut cases = vec![algebra::fixtures()[0], algebra::fixtures()[4]];
    cases.push(algebra::Problem {
        fixture: "nonnormal",
        f: [[0.0, 24.0], [0.0, 0.0]],
        g: [[-2.0, 0.0], [0.0, -3.0]],
        ..cases[0]
    });
    cases.push(algebra::Problem {
        fixture: "stiff",
        f: [[0.0, 1.0], [0.0, 0.0]],
        g: [[-80.0, 0.0], [0.0, -1.0]],
        ..cases[0]
    });

    let letters = [('D', g_d), ('R', g_r), ('A', g_a)];
    let mut out = BufWriter::new(File::create(dra3_out)?);
    let mut rows_written = 0usize;

    for &(c0, g0) in &letters {
        for &(c1, g1) in &letters {
            for &(c2, g2) in &letters {
                let path_str = format!("{c0}{c1}{c2}");
                let path = [g0, g1, g2];
                for &p in &cases {
                    for &n in &[1usize, 2, 4, 8, 16, 32, 64] {
                        let mut y = [1.0, 2.0];
                        let mut trace: Vec<[u64; 2]> = Vec::with_capacity(6 * n);
                        let (mut depth, mut solves, mut stages) = (0usize, 0usize, 0usize);
                        let (mut rhs_evals, mut jvp_evals, mut lu_facts) = (0usize, 0usize, 0usize);
                        let mut resid = 0.0_f64;
                        let h = 0.5 / (3 * n) as f64;
                        for _ in 0..n {
                            for g in &path {
                                let t = algebra::evaluate(g, p, y, h, 0.5)?;
                                y = t.main;
                                trace.push(t.dense.map(f64::to_bits));
                                trace.push(y.map(f64::to_bits));
                                let (d, _, k) = g.depths();
                                depth += d;
                                solves += k;
                                stages += g.c.len();
                                resid = resid.max(t.max_residual);
                                match g.kind {
                                    algebra::StageKind::Explicit => {
                                        rhs_evals += 7;
                                    }
                                    algebra::StageKind::Rosenbrock => {
                                        rhs_evals += 8;
                                        jvp_evals += 8;
                                        lu_facts += 1;
                                    }
                                    algebra::StageKind::AdditiveLinear => {
                                        rhs_evals += 6;
                                        lu_facts += 1;
                                    }
                                }
                            }
                        }
                        let row = json!({
                            "path": path_str,
                            "n": n,
                            "case": p.fixture,
                            "trace": trace,
                            "depth": depth,
                            "stages": stages,
                            "solves": solves,
                            "rhs_evals": rhs_evals,
                            "jvp_evals": jvp_evals,
                            "lu_factorizations": lu_facts,
                            "resid": resid,
                        });
                        writeln!(out, "{}", serde_json::to_string(&row)?)?;
                        rows_written += 1;
                    }
                }
            }
        }
    }
    out.flush()?;

    // Cross-check 1-step native crate workspaces vs algebra.rs on noncommuting & nonlinear (h = 0.125)
    let mut xchecks = Vec::new();
    for fix_idx in [0usize, 4usize] {
        let p = algebra::fixtures()[fix_idx];
        let y0 = [1.0, 2.0];
        let h = 0.125;
        let full_rhs = move |x: &[f64]| -> [f64; 2] {
            let mut r0 = (p.f[0][0] + p.g[0][0]) * x[0] + (p.f[0][1] + p.g[0][1]) * x[1];
            let mut r1 = (p.f[1][0] + p.g[1][0]) * x[0] + (p.f[1][1] + p.g[1][1]) * x[1];
            if p.nonlinear {
                r0 += x[0] * x[1] / 8.0;
                r1 -= x[0] * x[0] / 16.0;
            }
            [r0, r1]
        };
        let exp_rhs = move |x: &[f64]| -> [f64; 2] {
            let mut r0 = p.f[0][0] * x[0] + p.f[0][1] * x[1];
            let mut r1 = p.f[1][0] * x[0] + p.f[1][1] * x[1];
            if p.nonlinear {
                r0 += x[0] * x[1] / 8.0;
                r1 -= x[0] * x[0] / 16.0;
            }
            [r0, r1]
        };
        let jvp_fn = move |x: &[f64], v: &[f64]| -> [f64; 2] {
            let mut r0 = (p.f[0][0] + p.g[0][0]) * v[0] + (p.f[0][1] + p.g[0][1]) * v[1];
            let mut r1 = (p.f[1][0] + p.g[1][0]) * v[0] + (p.f[1][1] + p.g[1][1]) * v[1];
            if p.nonlinear {
                r0 += (x[1] * v[0] + x[0] * v[1]) / 8.0;
                r1 -= x[0] * v[0] / 8.0;
            }
            [r0, r1]
        };
        // DOPRI5
        let tr_d = algebra::evaluate(g_d, p, y0, h, 0.5)?;
        let mut dop = Dopri5Workspace::new(2)?;
        let (mut m_d, mut e_d, mut c_d) = ([0.0; 2], [0.0; 2], WorkCounters::default());
        dop.step_into(
            &|_, x, o| {
                o.copy_from_slice(&full_rhs(x));
                Ok(())
            },
            0.0,
            &y0,
            h,
            &mut m_d,
            &mut e_d,
            &mut c_d,
        )?;
        // RODAS5P
        let tr_r = algebra::evaluate(g_r, p, y0, h, 0.5)?;
        let ode_r = OdeProblem::new(
            "xc",
            2,
            Arc::new(move |_, x, o| {
                o.copy_from_slice(&full_rhs(x));
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_, x, v, o| {
                o.copy_from_slice(&jvp_fn(x, v));
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )?;
        let lcfg = LinearSolverConfig {
            method: LinearMethod::Gmres,
            restart: 2,
            maxiter: 8,
            x0_strategy: InitialGuess::Zero,
            rtol: 1e-14,
            atol: 1e-16,
            ..Default::default()
        };
        let mut ws_r = Rodas5pMfFastWorkspace::new(&ode_r, &lcfg)?;
        let mut c_r = WorkCounters::default();
        ws_r.attempt(&ode_r, 0.0, &y0, h, true, None, 1.0, 1.0, &mut c_r)?;
        // ARK43
        let tr_a = algebra::evaluate(g_a, p, y0, h, 0.5)?;
        let imp_p = ImexSplitProblem::new(
            "xc",
            2,
            true,
            Arc::new(move |_, x, o| {
                o.copy_from_slice(&exp_rhs(x));
                Ok(())
            }),
        )?;
        let lp = SparseLinearPart::new(
            2,
            2,
            vec![0, 2, 4],
            vec![0, 1, 0, 1],
            vec![p.g[0][0], p.g[1][0], p.g[0][1], p.g[1][1]],
        )?;
        let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::default())?;
        let mut ws_a = ImexRosenbrockWorkspace::new(2)?;
        let mut c_a = WorkCounters::default();
        ws_a.attempt(
            &imp_p,
            &mut lin,
            0.0,
            &y0,
            h,
            1.0,
            1.0,
            &ImexRosenbrockConfig::default(),
            &mut c_a,
        )?;
        xchecks.push(json!({
            "fixture": p.fixture,
            "dopri5_main_diff": max_abs_diff(&tr_d.main, &m_d),
            "rodas5p_main_diff": max_abs_diff(&tr_r.main, ws_r.y_new()),
            "ark43_main_diff": max_abs_diff(&tr_a.main, ws_a.y_new()),
        }));
    }

    Ok(json!({
        "rows_written": rows_written,
        "dra3_traces_path": dra3_out,
        "native_workspace_crosschecks": xchecks,
    }))
}

// ============================================================================
// PART B: raw-U <-> K stage representation invariance (regular ODE & DAE)
// ============================================================================

struct RawUStepOut {
    u: Vec<Vec<f64>>,
    y_new: Vec<f64>,
    err: Vec<f64>,
    dense_vals: Vec<(f64, Vec<f64>)>,
}

/// Direct raw-U RODAS5P step with optional A[7][6] override (for G2 falsification too).
fn raw_u_direct_step(
    problem: &OdeProblem,
    t: f64,
    y0: &[f64],
    h: f64,
    a76_override: Option<f64>,
    thetas: &[f64],
) -> Res<RawUStepOut> {
    let rc = rodas5p_coefficients()?;
    let n = problem.dimension;
    let s = rc.stages();
    let mut c_cnt = WorkCounters::default();
    let jac = problem.dense_jacobian(t, y0, &mut c_cnt)?;
    let ft0 = problem.eval_partial_t(t, y0, &mut c_cnt)?;
    let mass = problem
        .mass_matrix
        .clone()
        .unwrap_or_else(|| DenseMatrix::identity(n));
    let w = mass.sub(&jac.scale(h * rc.gamma))?;
    let lu = LuFactorization::new(&w)?;

    let mut u: Vec<Vec<f64>> = vec![vec![0.0; n]; s];
    for i in 0..s {
        let mut yi = y0.to_vec();
        let mut cmix = vec![0.0; n];
        for j in 0..i {
            let aij = if i == 7 && j == 6 {
                a76_override.unwrap_or(rc.a[(i, j)])
            } else {
                rc.a[(i, j)]
            };
            let cij = rc.c_matrix[(i, j)];
            for q in 0..n {
                yi[q] += aij * u[j][q];
                cmix[q] += cij * u[j][q];
            }
        }
        let fi = problem.eval_rhs(t + rc.c[i] * h, &yi, &mut c_cnt)?;
        let m_cmix = mass.matvec(&cmix)?;
        let mut rhs = vec![0.0; n];
        for q in 0..n {
            rhs[q] = h * rc.gamma * fi[q]
                + rc.gamma * m_cmix[q]
                + h * h * rc.gamma * rc.gamma_rows[i] * ft0[q];
        }
        u[i] = lu.solve(&rhs)?;
    }

    let mut y_new = y0.to_vec();
    for i in 0..s {
        for q in 0..n {
            y_new[q] += rc.b_code[i] * u[i][q];
        }
    }
    let err = u[s - 1].clone();

    let mut dense_seg = FastDenseSegments::new(t, y0, 1)?;
    let u_flat: Vec<f64> = u.iter().flatten().copied().collect();
    dense_seg.push_step(t + h, &y_new, &u_flat)?;
    let mut dense_vals = Vec::new();
    for &th in thetas {
        let mut out = vec![0.0; n];
        dense_seg.evaluate_into(t + th * h, &mut out)?;
        dense_vals.push((th, out));
    }

    Ok(RawUStepOut {
        u,
        y_new,
        err,
        dense_vals,
    })
}

fn run_raw_u_k_invariance() -> Res<Value> {
    let rc = rodas5p_coefficients()?;
    let allowance = raw_stage_allowance(rc)?;
    let sm = sequential_gamma(rc);
    let thetas = [0.25, 0.5, 0.75];

    // Case 1: Regular nonlinear nonautonomous 2D ODE
    // y0' = -2 y0 + y1 + 0.15 y0 y1 + sin(2 t), y1' = 0.5 y0 - 3 y1 - 0.1 y0^2 + cos(3 t)
    let ode_reg = OdeProblem::new(
        "raw_u_k_regular_nonaut",
        2,
        Arc::new(|t, y, out| {
            out[0] = -2.0 * y[0] + y[1] + 0.15 * y[0] * y[1] + (2.0 * t).sin();
            out[1] = 0.5 * y[0] - 3.0 * y[1] - 0.1 * y[0] * y[0] + (3.0 * t).cos();
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, y| {
            DenseMatrix::from_vec_rows(vec![
                vec![-2.0 + 0.15 * y[1], 1.0 + 0.15 * y[0]],
                vec![0.5 - 0.2 * y[0], -3.0],
            ])
        })),
        Some(Arc::new(|_t, y, v, out| {
            out[0] = (-2.0 + 0.15 * y[1]) * v[0] + (1.0 + 0.15 * y[0]) * v[1];
            out[1] = (0.5 - 0.2 * y[0]) * v[0] - 3.0 * v[1];
            Ok(())
        })),
        Some(Arc::new(|t, _y, out| {
            out[0] = 2.0 * (2.0 * t).cos();
            out[1] = -3.0 * (3.0 * t).sin();
            Ok(())
        })),
        false,
        None,
        None,
    )?;
    let y0_reg = [1.2, -0.7];
    let t0 = 0.3;
    let h = 0.05;
    let mut cnt_k = WorkCounters::default();
    let step_k_reg = sequential_step(
        &ode_reg,
        t0,
        &y0_reg,
        h,
        &LinearSolverConfig {
            method: LinearMethod::Direct,
            ..Default::default()
        },
        None,
        1.0,
        1.0,
        true,
        &mut cnt_k,
    )?;
    let raw_reg = raw_u_direct_step(&ode_reg, t0, &y0_reg, h, None, &thetas)?;

    // Also run native Rodas5pMfFastWorkspace (matrix-free raw-U) on same step
    let mut mf_ws = Rodas5pMfFastWorkspace::new(
        &ode_reg,
        &LinearSolverConfig {
            method: LinearMethod::Gmres,
            restart: 2,
            maxiter: 8,
            x0_strategy: InitialGuess::Zero,
            rtol: 1e-14,
            atol: 1e-16,
            ..Default::default()
        },
    )?;
    let mut cnt_mf = WorkCounters::default();
    mf_ws.attempt(&ode_reg, t0, &y0_reg, h, true, None, 1.0, 1.0, &mut cnt_mf)?;

    let mut max_u_minus_sk_reg = 0.0_f64;
    let mut max_u_mf_minus_direct_reg = 0.0_f64;
    for i in 0..8 {
        let mut sk = vec![0.0; 2];
        for j in 0..=i {
            for q in 0..2 {
                sk[q] += sm[i][j] * step_k_reg.stages[j][q];
            }
        }
        max_u_minus_sk_reg = max_u_minus_sk_reg.max(max_abs_diff(&raw_reg.u[i], &sk));
        max_u_mf_minus_direct_reg =
            max_u_mf_minus_direct_reg.max(max_abs_diff(&raw_reg.u[i], mf_ws.stage(i)));
    }
    let transport_bound =
        raw_residual_transport_bound(&allowance, &step_k_reg.stages, h, rc.gamma, 5.0)?;
    let max_transport_bound = transport_bound
        .iter()
        .flatten()
        .copied()
        .fold(0.0_f64, f64::max);

    let mut dense_diffs_reg = Vec::new();
    for &(th, ref u_val) in &raw_reg.dense_vals {
        let k_val = rodas5p_dense_output(&step_k_reg, th)?;
        dense_diffs_reg.push(json!({"theta": th, "max_abs_diff": max_abs_diff(u_val, &k_val)}));
    }

    // Case 2: Singular-mass Index-1 DAE (Robertson M = diag(1, 1, 0), algebraic constraint y0+y1+y2-1=0)
    let mass_dae = DenseMatrix::from_vec_rows(vec![
        vec![1.0, 0.0, 0.0],
        vec![0.0, 1.0, 0.0],
        vec![0.0, 0.0, 0.0],
    ])?;
    let ode_dae = OdeProblem::new(
        "raw_u_k_robertson_dae",
        3,
        Arc::new(|_t, y, out| {
            out[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
            out[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
            out[2] = y[0] + y[1] + y[2] - 1.0;
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, y| {
            DenseMatrix::from_vec_rows(vec![
                vec![-0.04, 1.0e4 * y[2], 1.0e4 * y[1]],
                vec![0.04, -1.0e4 * y[2] - 6.0e7 * y[1], -1.0e4 * y[1]],
                vec![1.0, 1.0, 1.0],
            ])
        })),
        None,
        None,
        true,
        Some(mass_dae),
        None,
    )?;
    let y0_dae = [0.8, 1.0e-5, 1.0 - 0.8 - 1.0e-5];
    let h_dae = 1.0e-3;
    let mut cnt_kd = WorkCounters::default();
    let step_k_dae = sequential_step(
        &ode_dae,
        0.0,
        &y0_dae,
        h_dae,
        &LinearSolverConfig {
            method: LinearMethod::Direct,
            ..Default::default()
        },
        None,
        1.0,
        1.0,
        true,
        &mut cnt_kd,
    )?;
    let raw_dae = raw_u_direct_step(&ode_dae, 0.0, &y0_dae, h_dae, None, &thetas)?;

    let mut max_u_minus_sk_dae = 0.0_f64;
    for i in 0..8 {
        let mut sk = vec![0.0; 3];
        for j in 0..=i {
            for q in 0..3 {
                sk[q] += sm[i][j] * step_k_dae.stages[j][q];
            }
        }
        max_u_minus_sk_dae = max_u_minus_sk_dae.max(max_abs_diff(&raw_dae.u[i], &sk));
    }
    let mut dense_diffs_dae = Vec::new();
    for &(th, ref u_val) in &raw_dae.dense_vals {
        let k_val = rodas5p_dense_output(&step_k_dae, th)?;
        dense_diffs_dae.push(json!({"theta": th, "max_abs_diff": max_abs_diff(u_val, &k_val)}));
    }
    let dae_alg_res_k =
        (step_k_dae.y_new[0] + step_k_dae.y_new[1] + step_k_dae.y_new[2] - 1.0).abs();
    let dae_alg_res_u = (raw_dae.y_new[0] + raw_dae.y_new[1] + raw_dae.y_new[2] - 1.0).abs();

    // Also compare full Robertson integration: Rodas5p::solve (K-form sequential dense) vs VigilODE::solve_mass_fast (U-form MassDenseLuClient)
    let p_rob = Problem::new(3, |_t, y, dy| {
        dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        dy[2] = y[0] + y[1] + y[2] - 1.0;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_t, y, jac| {
        jac.copy_from_slice(&[
            -0.04,
            1.0e4 * y[2],
            1.0e4 * y[1],
            0.04,
            -1.0e4 * y[2] - 6.0e7 * y[1],
            -1.0e4 * y[1],
            1.0,
            1.0,
            1.0,
        ]);
        Ok(())
    }))
    .mass(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
    .autonomous();
    let opts_rob = Options {
        rtol: 1e-8,
        atol: Atol::Scalar(1e-11),
        dense_output: true,
        interior_error: InteriorError::Off,
        ..Default::default()
    };
    let sol_seq = Rodas5p::solve(&p_rob, (0.0, 1.0), &[1.0, 0.0, 0.0], &opts_rob)?;
    let sol_fast = VigilODE::solve_mass_fast(&p_rob, (0.0, 1.0), &[1.0, 0.0, 0.0], &opts_rob)?;
    let rob_end_diff = max_abs_diff(
        sol_seq.final_state().unwrap(),
        sol_fast.final_state().unwrap(),
    );
    let rob_half_diff = max_abs_diff(
        &sol_seq.at(0.5).ok_or("missing seq dense 0.5")?,
        &sol_fast.at(0.5).ok_or("missing fast dense 0.5")?,
    );

    Ok(json!({
        "algebraic_identity": "U = S K with S = Gamma = (I/gamma - C)^{-1} (exact); K = (I/gamma - C) U; r_U(S K) = gamma r_K(K) + O(D_Gamma, D_alpha)",
        "outward_allowance": {
            "target_id": allowance.target_id,
            "coefficient_sha256": allowance.coefficient_sha256,
            "d_gamma_max": allowance.d_gamma_max(),
            "d_alpha_max": allowance.d_alpha_max(),
            "d_output_max": allowance.d_output_max(),
            "d_embedded_max": allowance.d_embedded_max(),
            "d_dense_max": allowance.d_dense_max(),
        },
        "regular_nonautonomous_ode": {
            "max_abs_u_minus_sk": max_u_minus_sk_reg,
            "max_abs_mf_u_minus_direct_u": max_u_mf_minus_direct_reg,
            "max_abs_y_new_diff": max_abs_diff(&raw_reg.y_new, &step_k_reg.y_new),
            "max_abs_err_diff": max_abs_diff(&raw_reg.err, &step_k_reg.error_vector),
            "max_residual_transport_bound": max_transport_bound,
            "dense_diffs": dense_diffs_reg,
        },
        "singular_mass_index1_dae": {
            "max_abs_u_minus_sk": max_u_minus_sk_dae,
            "max_abs_y_new_diff": max_abs_diff(&raw_dae.y_new, &step_k_dae.y_new),
            "max_abs_err_diff": max_abs_diff(&raw_dae.err, &step_k_dae.error_vector),
            "alg_constraint_res_k": dae_alg_res_k,
            "alg_constraint_res_u": dae_alg_res_u,
            "dense_diffs": dense_diffs_dae,
            "full_robertson_seq_k_vs_mass_fast_u_end_diff": rob_end_diff,
            "full_robertson_seq_k_vs_mass_fast_u_half_diff": rob_half_diff,
        }
    }))
}

// ============================================================================
// PART C: Empirical Order (Main/Emb/Dense), ROS/W, Nonaut, Stage Sens, R(z),
//         G2 A[7][6] native falsification, ROS-IMEX, LowDepthRow, PPSW1, PTSW2B, H2
// ============================================================================

/// Manufactured nonlinear nonautonomous 2D ODE with EXACT closed-form solution:
/// y_exact(t) = [1 + 0.3 sin(2 t), 0.8 + 0.25 cos(3 t)]
/// y' = A (y - g(t)) + Q * [ (y0-g0)(y1-g1), -(y0-g0)^2 ] + g'(t)
/// Wait: we want nonzero f''(f, f' f) EVEN ON THE EXACT SOLUTION!
/// So define:
/// y_exact(t) = [exp(-0.5 t) * (1 + 0.2 sin(2 t)), exp(-0.7 t) * (1.2 + 0.15 cos(3 t))]
/// f(t, y) = [ -1.5 y0 + 0.6 y1 + 0.35 y0^2 y1 + s0(t),
///              0.4 y0 - 2.1 y1 - 0.25 y0 y1^2 + s1(t) ]
/// where s(t) = y_exact'(t) - f_auto(y_exact(t)).
fn mfg_y_exact(t: f64) -> [f64; 2] {
    let e0 = (-0.5 * t).exp();
    let e1 = (-0.7 * t).exp();
    [
        e0 * (1.0 + 0.2 * (2.0 * t).sin()),
        e1 * (1.2 + 0.15 * (3.0 * t).cos()),
    ]
}
fn mfg_yp_exact(t: f64) -> [f64; 2] {
    let e0 = (-0.5 * t).exp();
    let e1 = (-0.7 * t).exp();
    let y0p = e0 * (-0.5 * (1.0 + 0.2 * (2.0 * t).sin()) + 0.4 * (2.0 * t).cos());
    let y1p = e1 * (-0.7 * (1.2 + 0.15 * (3.0 * t).cos()) - 0.45 * (3.0 * t).sin());
    [y0p, y1p]
}
fn mfg_ypp_exact(t: f64) -> [f64; 2] {
    let e0 = (-0.5 * t).exp();
    let e1 = (-0.7 * t).exp();
    let g0 = 1.0 + 0.2 * (2.0 * t).sin();
    let g0p = 0.4 * (2.0 * t).cos();
    let g0pp = -0.8 * (2.0 * t).sin();
    let g1 = 1.2 + 0.15 * (3.0 * t).cos();
    let g1p = -0.45 * (3.0 * t).sin();
    let g1pp = -1.35 * (3.0 * t).cos();
    [
        e0 * (0.25 * g0 - g0p + g0pp),
        e1 * (0.49 * g1 - 1.4 * g1p + g1pp),
    ]
}
fn mfg_auto_f(y: &[f64]) -> [f64; 2] {
    [
        -1.5 * y[0] + 0.6 * y[1] + 0.35 * y[0] * y[0] * y[1],
        0.4 * y[0] - 2.1 * y[1] - 0.25 * y[0] * y[1] * y[1],
    ]
}
fn mfg_auto_j(y: &[f64]) -> [[f64; 2]; 2] {
    [
        [-1.5 + 0.7 * y[0] * y[1], 0.6 + 0.35 * y[0] * y[0]],
        [0.4 - 0.25 * y[1] * y[1], -2.1 - 0.5 * y[0] * y[1]],
    ]
}
fn mfg_s(t: f64) -> [f64; 2] {
    let ye = mfg_y_exact(t);
    let ype = mfg_yp_exact(t);
    let fa = mfg_auto_f(&ye);
    [ype[0] - fa[0], ype[1] - fa[1]]
}
fn mfg_sp(t: f64) -> [f64; 2] {
    let ye = mfg_y_exact(t);
    let ype = mfg_yp_exact(t);
    let yppe = mfg_ypp_exact(t);
    let ja = mfg_auto_j(&ye);
    let j_yp = [
        ja[0][0] * ype[0] + ja[0][1] * ype[1],
        ja[1][0] * ype[0] + ja[1][1] * ype[1],
    ];
    [yppe[0] - j_yp[0], yppe[1] - j_yp[1]]
}

fn make_mfg_ode(perturb_j: f64, zero_ft: bool) -> CoreResult<OdeProblem> {
    OdeProblem::new(
        "mfg_nonlin_nonaut",
        2,
        Arc::new(|t, y, out| {
            let fa = mfg_auto_f(y);
            let s = mfg_s(t);
            out[0] = fa[0] + s[0];
            out[1] = fa[1] + s[1];
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t, y| {
            let mut j = mfg_auto_j(y);
            j[0][0] += perturb_j;
            j[1][0] -= 0.7 * perturb_j;
            DenseMatrix::from_vec_rows(vec![vec![j[0][0], j[0][1]], vec![j[1][0], j[1][1]]])
        })),
        Some(Arc::new(move |_t, y, v, out| {
            let mut j = mfg_auto_j(y);
            j[0][0] += perturb_j;
            j[1][0] -= 0.7 * perturb_j;
            out[0] = j[0][0] * v[0] + j[0][1] * v[1];
            out[1] = j[1][0] * v[0] + j[1][1] * v[1];
            Ok(())
        })),
        Some(Arc::new(move |t, _y, out| {
            if zero_ft {
                out[0] = 0.0;
                out[1] = 0.0;
            } else {
                let sp = mfg_sp(t);
                out[0] = sp[0];
                out[1] = sp[1];
            }
            Ok(())
        })),
        false,
        None,
        None,
    )
}

fn probe_rodas5p_and_g2_a76() -> Res<Value> {
    let tf = 0.5;
    let y0 = mfg_y_exact(0.0);
    let y_ex = mfg_y_exact(tf);
    let ns = [4usize, 8, 16, 32];

    // 1. Exact-J RODAS5P main (order 5), embedded (order 4), dense interior (theta=0.25,0.5,0.75, order 4)
    let ode_ok = make_mfg_ode(0.0, false)?;
    let (mut e_main, mut e_emb, mut e_d25, mut e_d50, mut e_d75) =
        (vec![], vec![], vec![], vec![], vec![]);
    for &n in &ns {
        let h = tf / (n as f64);
        let mut y = y0.to_vec();
        let mut max_emb_local = 0.0_f64;
        let (mut md25, mut md50, mut md75) = (0.0_f64, 0.0_f64, 0.0_f64);
        let mut y_emb_global = y0.to_vec();
        for k in 0..n {
            let tk = (k as f64) * h;
            let mut cnt = WorkCounters::default();
            let dcfg = LinearSolverConfig {
                method: LinearMethod::Direct,
                ..Default::default()
            };
            let st = sequential_step(&ode_ok, tk, &y, h, &dcfg, None, 1.0, 1.0, true, &mut cnt)?;
            let y_true_k = mfg_y_exact(tk);
            let st_e = sequential_step(
                &ode_ok, tk, &y_true_k, h, &dcfg, None, 1.0, 1.0, true, &mut cnt,
            )?;
            let y_hat_step: Vec<f64> = st_e
                .y_new
                .iter()
                .zip(st_e.error_vector.iter())
                .map(|(a, e)| a - e)
                .collect();
            max_emb_local = max_emb_local.max(max_abs_diff(&y_hat_step, &mfg_y_exact(tk + h)));
            let st_g = sequential_step(
                &ode_ok,
                tk,
                &y_emb_global,
                h,
                &dcfg,
                None,
                1.0,
                1.0,
                true,
                &mut cnt,
            )?;
            y_emb_global = st_g
                .y_new
                .iter()
                .zip(st_g.error_vector.iter())
                .map(|(a, e)| a - e)
                .collect();

            for (th, acc) in [(0.25, &mut md25), (0.5, &mut md50), (0.75, &mut md75)] {
                let dval = rodas5p_dense_output(&st, th)?;
                *acc = acc.max(max_abs_diff(&dval, &mfg_y_exact(tk + th * h)));
            }
            y = st.y_new;
        }
        e_main.push(max_abs_diff(&y, &y_ex));
        e_emb.push(max_abs_diff(&y_emb_global, &y_ex));
        e_d25.push(md25);
        e_d50.push(md50);
        e_d75.push(md75);
    }

    // 2. Approximate-Jacobian (W perturbation) & Zero-df_dt fault injection on RODAS5P
    let ode_bad_j = make_mfg_ode(0.25, false)?;
    let ode_zero_ft = make_mfg_ode(0.0, true)?;
    let (mut e_bad_j, mut e_zero_ft) = (vec![], vec![]);
    for &n in &ns {
        let h = tf / (n as f64);
        for (ode_p, bucket) in [(&ode_bad_j, &mut e_bad_j), (&ode_zero_ft, &mut e_zero_ft)] {
            let mut y = y0.to_vec();
            let mut cnt = WorkCounters::default();
            let dcfg = LinearSolverConfig {
                method: LinearMethod::Direct,
                ..Default::default()
            };
            for k in 0..n {
                let st = sequential_step(
                    ode_p,
                    (k as f64) * h,
                    &y,
                    h,
                    &dcfg,
                    None,
                    1.0,
                    1.0,
                    true,
                    &mut cnt,
                )?;
                y = st.y_new;
            }
            bucket.push(max_abs_diff(&y, &y_ex));
        }
    }

    // 3. Stability R(z) across z in {-1, -10, -100, -1e4, -1e6, -1e9}
    let mut stab = Vec::new();
    for &z in &[-1.0_f64, -10.0, -100.0, -1e4, -1e6, -1e9] {
        let ode_z = OdeProblem::new(
            "dahlquist",
            1,
            Arc::new(move |_, y, o| {
                o[0] = z * y[0];
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| {
                DenseMatrix::from_vec_rows(vec![vec![z]])
            })),
            None,
            None,
            true,
            None,
            None,
        )?;
        let out = raw_u_direct_step(&ode_z, 0.0, &[1.0], 1.0, None, &[0.5])?;
        stab.push(json!({
            "z": z,
            "R_main": out.y_new[0],
            "R_embedded": out.y_new[0] - out.err[0],
            "R_dense_half": out.dense_vals[0].1[0],
        }));
    }

    // 4. Internal stage perturbation sensitivity vs discrete dual L^T z = nabla_k g on linear ODE y' = M y
    // Exact linear stage system in K-form:
    // (I - h gamma J) K_i - h J sum_{j<i} (alpha_ij + Gamma_ij) K_j = h f(y0)
    // Perturbing stage p RHS by r_p = delta * e_0 shifts g(y_new) = c_g^T (y0 + sum b_i K_i) by z_p^T r_p!
    let rc = rodas5p_coefficients()?;
    let j_mat = [[-2.0_f64, 1.0], [0.5, -3.0]];
    let y0_s = [1.0_f64, 2.0];
    let h_s = 0.1;
    let c_goal = [1.0_f64, -0.5];
    // Assemble 16x16 block lower-triangular matrix L_blk on K = (K_0..K_7)
    let mut l_blk = DenseMatrix::zeros(16, 16);
    for i in 0..8 {
        for r in 0..2 {
            for c in 0..2 {
                let diag = (if r == c { 1.0 } else { 0.0 }) - h_s * rc.gamma * j_mat[r][c];
                l_blk[(2 * i + r, 2 * i + c)] = diag;
            }
        }
        for j in 0..i {
            let bij = rc.alpha[(i, j)] + rc.gamma_matrix[(i, j)];
            for r in 0..2 {
                for c in 0..2 {
                    l_blk[(2 * i + r, 2 * j + c)] = -h_s * bij * j_mat[r][c];
                }
            }
        }
    }
    let mut rhs_blk = vec![0.0; 16];
    let f0_s = [
        j_mat[0][0] * y0_s[0] + j_mat[0][1] * y0_s[1],
        j_mat[1][0] * y0_s[0] + j_mat[1][1] * y0_s[1],
    ];
    for i in 0..8 {
        rhs_blk[2 * i] = h_s * f0_s[0];
        rhs_blk[2 * i + 1] = h_s * f0_s[1];
    }
    let lu_blk = LuFactorization::new(&l_blk)?;
    let k_base = lu_blk.solve(&rhs_blk)?;
    let goal_of = |k_vec: &[f64]| -> f64 {
        let mut y1 = y0_s;
        for i in 0..8 {
            y1[0] += rc.b[i] * k_vec[2 * i];
            y1[1] += rc.b[i] * k_vec[2 * i + 1];
        }
        c_goal[0] * y1[0] + c_goal[1] * y1[1]
    };
    let g_base = goal_of(&k_base);
    let mut grad_k = vec![0.0; 16];
    for i in 0..8 {
        grad_k[2 * i] = rc.b[i] * c_goal[0];
        grad_k[2 * i + 1] = rc.b[i] * c_goal[1];
    }
    let lu_blk_t = LuFactorization::new(&l_blk.transpose())?;
    let z_dual = lu_blk_t.solve(&grad_k)?;
    let delta = 1.0e-7;
    let mut max_dual_err = 0.0_f64;
    let mut stage_sens_rows = Vec::new();
    for p in 0..8 {
        let mut rhs_p = rhs_blk.clone();
        rhs_p[2 * p] += delta;
        let k_p = lu_blk.solve(&rhs_p)?;
        let actual_dg = goal_of(&k_p) - g_base;
        let pred_dg = z_dual[2 * p] * delta;
        let abs_diff = (actual_dg - pred_dg).abs();
        max_dual_err = max_dual_err.max(abs_diff);
        stage_sens_rows.push(json!({
            "stage": p,
            "dual_predicted_delta_g": pred_dg,
            "actual_delta_g": actual_dg,
            "abs_diff": abs_diff,
        }));
    }

    // 5. Native empirical falsification of G2 A[7][6] in {0, 999/1000, 1001/1000}
    // (a) Nonlinear ODE convergence order (t5_7 defect causes order 5 -> order 4 drop!)
    // (b) Singular-mass Index-1 DAE (M = diag(1, 0), y0' = -y0 + y1^2, 0 = y1 - (y0^2 + 0.5*sin(2*t)))
    //     shows immediate algebraic constraint violation proportional to |1 - A[7][6]|!
    let mass_2d = DenseMatrix::from_vec_rows(vec![vec![1.0, 0.0], vec![0.0, 0.0]])?;
    let ode_dae_a76 = OdeProblem::new(
        "g2_a76_index1_dae",
        2,
        Arc::new(|t, y, out| {
            out[0] = -1.2 * y[0] + 0.4 * y[1] * y[1] + 0.3 * (2.0 * t).cos();
            out[1] = y[1] - (0.5 * y[0] * y[0] + 0.25 * (3.0 * t).sin() + 1.0);
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, y| {
            DenseMatrix::from_vec_rows(vec![vec![-1.2, 0.8 * y[1]], vec![-y[0], 1.0]])
        })),
        None,
        Some(Arc::new(|t, _y, out| {
            out[0] = -0.6 * (2.0 * t).sin();
            out[1] = -0.75 * (3.0 * t).cos();
            Ok(())
        })),
        false,
        Some(mass_2d),
        None,
    )?;
    // Consistent IC at t = 0: y0 = 1.0, y1 = 0.5*1^2 + 0 + 1.0 = 1.5
    let y0_dae_a76 = [1.0, 1.5];
    let mut g2_native_rows = Vec::new();
    for (lbl, ov) in [
        ("baseline_1", None),
        ("A76_0", Some(0.0)),
        ("A76_999_1000", Some(0.999)),
        ("A76_1001_1000", Some(1.001)),
    ] {
        // Nonlinear ODE fixed-step convergence
        let mut errs_nl = Vec::new();
        for &n in &[4usize, 8, 16, 32] {
            let h = tf / (n as f64);
            let mut y = y0.to_vec();
            for k in 0..n {
                let st = raw_u_direct_step(&ode_ok, (k as f64) * h, &y, h, ov, &[])?;
                y = st.y_new;
            }
            errs_nl.push(max_abs_diff(&y, &y_ex));
        }
        // Index-1 DAE single-step algebraic constraint residual at h = 0.1
        let h_d = 0.1;
        let st_dae = raw_u_direct_step(&ode_dae_a76, 0.0, &y0_dae_a76, h_d, ov, &[])?;
        let y1d = &st_dae.y_new;
        let alg_res = (y1d[1] - (0.5 * y1d[0] * y1d[0] + 0.25 * (3.0 * h_d).sin() + 1.0)).abs();
        // Also linear algebraic constraint 0 = y1 - 2 y0 - sin(2t): for baseline, exact Newton hits ~1e-16!
        let mass_lin = DenseMatrix::from_vec_rows(vec![vec![1.0, 0.0], vec![0.0, 0.0]])?;
        let ode_dae_lin = OdeProblem::new(
            "g2_a76_linear_alg_dae",
            2,
            Arc::new(|t, y, out| {
                out[0] = -1.5 * y[0] + 0.3 * y[1] + (2.0 * t).sin();
                out[1] = y[1] - 2.0 * y[0] - (2.0 * t).sin();
                Ok(())
            }),
            None,
            Some(Arc::new(|_, _| {
                DenseMatrix::from_vec_rows(vec![vec![-1.5, 0.3], vec![-2.0, 1.0]])
            })),
            None,
            Some(Arc::new(|t, _, out| {
                out[0] = 2.0 * (2.0 * t).cos();
                out[1] = -2.0 * (2.0 * t).cos();
                Ok(())
            })),
            false,
            Some(mass_lin),
            None,
        )?;
        let st_lin = raw_u_direct_step(&ode_dae_lin, 0.0, &[1.0, 2.0], 0.1, ov, &[])?;
        let lin_alg_res = (st_lin.y_new[1] - 2.0 * st_lin.y_new[0] - (0.2_f64).sin()).abs();

        g2_native_rows.push(json!({
            "variant": lbl,
            "a76": ov.unwrap_or(1.0),
            "nonlinear_ode_n_grid": [4, 8, 16, 32],
            "nonlinear_ode_errors": errs_nl,
            "nonlinear_ode_orders": observed_orders(&[4, 8, 16, 32], &errs_nl),
            "nonlinear_dae_constraint_residual_h01": alg_res,
            "linear_algebraic_dae_constraint_residual_h01": lin_alg_res,
        }));
    }

    Ok(json!({
        "n_grid": ns,
        "main_errors": e_main,
        "main_orders": observed_orders(&ns, &e_main),
        "embedded_global_errors": e_emb,
        "embedded_global_orders": observed_orders(&ns, &e_emb),
        "dense_theta025_errors": e_d25,
        "dense_theta025_orders": observed_orders(&ns, &e_d25),
        "dense_theta050_errors": e_d50,
        "dense_theta050_orders": observed_orders(&ns, &e_d50),
        "dense_theta075_errors": e_d75,
        "dense_theta075_orders": observed_orders(&ns, &e_d75),
        "perturbed_j_errors": e_bad_j,
        "perturbed_j_orders": observed_orders(&ns, &e_bad_j),
        "zero_df_dt_errors": e_zero_ft,
        "zero_df_dt_orders": observed_orders(&ns, &e_zero_ft),
        "stability_Rz": stab,
        "stage_perturbation_dual_sensitivity": {
            "delta": delta,
            "max_abs_dual_vs_actual_diff": max_dual_err,
            "stages": stage_sens_rows,
        },
        "g2_a76_native_falsification": g2_native_rows,
    }))
}

fn probe_ros_imex_and_rdi() -> Res<Value> {
    // 1. Noncommuting nonlinear nonautonomous IMEX system (NL2 from rdi_h2.rs):
    // L = [[-4, 1], [0.4, -6]], A_n = [[-1, 0.4], [0.7, -2]], Q = [0.1, -0.08]
    // exact solution g(t) = [1 + 0.2 sin(3 t), 0.7 + 0.1 cos(2 t)]
    let l_mat = [[-4.0_f64, 1.0], [0.4, -6.0]];
    let a_mat = [[-1.0_f64, 0.4], [0.7, -2.0]];
    let q_vec = [0.1_f64, -0.08];
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let mv2 = |m: [[f64; 2]; 2], x: &[f64]| {
        [
            m[0][0] * x[0] + m[0][1] * x[1],
            m[1][0] * x[0] + m[1][1] * x[1],
        ]
    };

    let imex_p = ImexSplitProblem::new(
        "m20_nl2_imex",
        2,
        false,
        Arc::new(move |t, y, out| {
            let gt = g_fn(t);
            let gd = gp_fn(t);
            let lg = mv2(l_mat, &gt);
            let e = [y[0] - gt[0], y[1] - gt[1]];
            let ae = mv2(a_mat, &e);
            out[0] = gd[0] - lg[0] + ae[0] + q_vec[0] * e[0] * e[0];
            out[1] = gd[1] - lg[1] + ae[1] + q_vec[1] * e[1] * e[1];
            Ok(())
        }),
    )?;
    let lp = SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![l_mat[0][0], l_mat[1][0], l_mat[0][1], l_mat[1][1]],
    )?;
    let tf = 0.5;
    let y0 = g_fn(0.0);
    let y_ex = g_fn(tf);
    let ns = [4usize, 8, 16, 32];
    let (mut e_main, mut e_emb, mut e_d25, mut e_d50, mut e_d75) =
        (vec![], vec![], vec![], vec![], vec![]);
    let cfg = ImexRosenbrockConfig::default();

    for &n in &ns {
        let h = tf / (n as f64);
        let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::default())?;
        let mut ws = ImexRosenbrockWorkspace::new(2)?;
        let mut y = y0.to_vec();
        let (mut md25, mut md50, mut md75) = (0.0_f64, 0.0_f64, 0.0_f64);
        let mut max_emb_step = 0.0_f64;
        let mut cnt = WorkCounters::default();
        for k in 0..n {
            let tk = (k as f64) * h;
            let wrms_err = ws.attempt(&imex_p, &mut lin, tk, &y, h, 1.0, 0.0, &cfg, &mut cnt)?;
            // Since atol=1, rtol=0, wrms_err = ||y_main - y_emb||_2 / sqrt(2) -> check scaling!
            max_emb_step = max_emb_step.max(wrms_err);
            for (th, acc) in [(0.25, &mut md25), (0.5, &mut md50), (0.75, &mut md75)] {
                let mut dval = [0.0; 2];
                ws.eval_dense_into(&y, th, h, &mut dval)?;
                *acc = acc.max(max_abs_diff(&dval, &g_fn(tk + th * h)));
            }
            y.copy_from_slice(ws.y_new());
        }
        e_main.push(max_abs_diff(&y, &y_ex));
        // For embedded global error, wrms_err is O(h^4) locally -> O(h^3) globally; also track local defect ratio (order 4 local = order 3 global!)
        e_emb.push(max_emb_step);
        e_d25.push(md25);
        e_d50.push(md50);
        e_d75.push(md75);
    }

    // 2. Stability R(z) on pure stiff L = [z], N = 0
    let mut stab = Vec::new();
    for &z in &[-1.0_f64, -10.0, -100.0, -1e4, -1e6, -1e9] {
        let p_z = ImexSplitProblem::new(
            "z",
            1,
            true,
            Arc::new(|_, _, o| {
                o[0] = 0.0;
                Ok(())
            }),
        )?;
        let lp_z = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![z])?;
        let mut lin_z = SparseDirectImexLinear::new(&lp_z, SparseLuPath::default())?;
        let mut ws_z = ImexRosenbrockWorkspace::new(1)?;
        let mut cnt = WorkCounters::default();
        let wrms = ws_z.attempt(&p_z, &mut lin_z, 0.0, &[1.0], 1.0, 1.0, 0.0, &cfg, &mut cnt)?;
        let mut dhalf = [0.0];
        ws_z.eval_dense_into(&[1.0], 0.5, 1.0, &mut dhalf)?;
        stab.push(json!({
            "z": z,
            "R_main": ws_z.y_new()[0],
            "abs_R_main_minus_R_emb": wrms,
            "R_dense_half": dhalf[0],
        }));
    }

    // 3. Native directed-interval verify_partitioned_imex_order4 on baseline + 4 RDI blind-spot counterexamples
    let rdi_specs: [(&str, &str, &[(&str, usize, Option<usize>, i8)]); 5] = [
        (
            "baseline",
            "fe27c1597e5157f80b1d270c0aaf4ec43bd29860800159cafbcf16192af02b6f",
            &[],
        ),
        (
            "color-balanced",
            "736640251a33cf3f3728266652d623edfa7d7fb2232ac8c89149212b7884b41c",
            &[
                ("a_exp", 3, Some(0), 1),
                ("a_exp", 3, Some(1), -1),
                ("a_imp", 3, Some(0), -1),
                ("a_imp", 3, Some(1), 1),
            ],
        ),
        (
            "embedded",
            "8a899a4cd4656567c4b6101b7348ddbd49c3035e57afc85acd0db9c23a8e5343",
            &[("b_hat", 0, None, 1), ("b_hat", 1, None, -1)],
        ),
        (
            "dense-interior",
            "df7632fed5036ce6705e790c87f6bd3775fad9f459686a55ba1e660ade6b06c3",
            &[("dense_d1", 0, None, 1), ("dense_d2", 0, None, -1)],
        ),
        (
            "compose-blind-spots",
            "1a90bbf955cf585592a7c9a5906725f1b93a9ad966a61c6f0532981375642774",
            &[
                ("a_exp", 3, Some(0), 1),
                ("a_exp", 3, Some(1), -1),
                ("a_imp", 3, Some(0), -1),
                ("a_imp", 3, Some(1), 1),
                ("b_hat", 0, None, 1),
                ("b_hat", 1, None, -1),
                ("dense_d1", 0, None, 1),
                ("dense_d2", 0, None, -1),
            ],
        ),
    ];
    let mut rdi_interval = Vec::new();
    for (name, rid, edits) in rdi_specs {
        let mut tab: PartitionedImexTableau<6> = ARK4_3_6L2SA_TABLEAU;
        for &(field, r, c, u) in edits {
            let d = f64::from(u) / 64.0;
            match (field, c) {
                ("a_exp", Some(j)) => tab.a_exp[r][j] += d,
                ("a_imp", Some(j)) => tab.a_imp[r][j] += d,
                ("b_hat", None) => tab.b_hat[r] += d,
                ("dense_d1", None) => tab.dense_d1[r] += d,
                ("dense_d2", None) => tab.dense_d2[r] += d,
                _ => unreachable!(),
            }
        }
        match verify_partitioned_imex_order4(&tab) {
            Ok(rep) => rdi_interval.push(json!({
                "name": name,
                "recipe_id": rid,
                "status": "finite_report",
                "passes_1e12": rep.passes_order4_l_stable(1e-12),
                "max_order4_tree_err": rep.max_order4_tree_err,
                "max_embedded_order3_err": rep.max_embedded_order3_err,
                "max_dense_order3_err": rep.max_dense_order3_err,
            })),
            Err(e) => rdi_interval.push(json!({
                "name": name,
                "recipe_id": rid,
                "status": "verifier_error",
                "passes_1e12": false,
                "error": e.to_string(),
            })),
        }
    }

    Ok(json!({
        "nl2_noncommuting_nonlinear_n_grid": ns,
        "main_errors": e_main,
        "main_orders": observed_orders(&ns, &e_main),
        "embedded_local_wrms_defect": e_emb,
        "embedded_local_orders_expected_4": observed_orders(&ns, &e_emb),
        "dense_theta025_errors": e_d25,
        "dense_theta025_orders": observed_orders(&ns, &e_d25),
        "dense_theta050_errors": e_d50,
        "dense_theta050_orders": observed_orders(&ns, &e_d50),
        "dense_theta075_errors": e_d75,
        "dense_theta075_orders": observed_orders(&ns, &e_d75),
        "stability_Rz": stab,
        "rdi_native_directed_interval": rdi_interval,
    }))
}

fn probe_low_depth_row() -> Res<Value> {
    let tf = 0.5;
    let y0 = mfg_y_exact(0.0);
    let y_ex = mfg_y_exact(tf);
    let ns = [4usize, 8, 16, 32];
    let ode_ok = make_mfg_ode(0.0, false)?;
    let ode_bad_j = make_mfg_ode(0.25, false)?;
    let ode_zero_ft = make_mfg_ode(0.0, true)?;

    // Stiff Prothero-Robinson problems: y' = lam * (y - sin(2 t)) + 2 cos(2 t), exact y(t) = sin(2 t)
    // Test both lam = -1e5 (intermediate stiff showing O(h/|lam|) sub-leading term) and lam = -1e9 (true stiff limit PR3!)
    let make_pr_ode = |lam_pr: f64| -> CoreResult<OdeProblem> {
        OdeProblem::new(
            "pr_stiff",
            1,
            Arc::new(move |t, y, out| {
                out[0] = lam_pr * (y[0] - (2.0 * t).sin()) + 2.0 * (2.0 * t).cos();
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, out| {
                out[0] = lam_pr * v[0];
                Ok(())
            })),
            Some(Arc::new(move |t, _, out| {
                out[0] = -2.0 * lam_pr * (2.0 * t).cos() - 4.0 * (2.0 * t).sin();
                Ok(())
            })),
            false,
            None,
            None,
        )
    };
    let ode_pr_1e5 = make_pr_ode(-1.0e5)?;
    let ode_pr_1e9 = make_pr_ode(-1.0e9)?;

    let mut cfg = LowDepthRowConfig::default();
    cfg.linear.method = LinearMethod::Gmres;
    cfg.linear.preconditioner = PreconditionerKind::None;
    cfg.linear.restart = 4;
    cfg.linear.maxiter = 16;
    cfg.linear.rtol = 1e-14;
    cfg.linear.atol = 1e-16;

    let mut out_map = serde_json::Map::new();
    for (name, kind) in [
        ("Row54S6D5", LowDepthRowKind::Row54S6D5),
        ("Row43S5D4Pr3", LowDepthRowKind::Row43S5D4Pr3),
    ] {
        let mut e_main = Vec::new();
        let mut e_emb = Vec::new();
        let mut e_bad_j = Vec::new();
        let mut e_zero_ft = Vec::new();
        let mut depth_info = None;
        for &n in &ns {
            let mut ws = LowDepthRowFastWorkspace::new(&ode_ok, kind, &cfg)?;
            let (y_m, _y_e, _cnt, ds) = ws.integrate_fixed_steps(&ode_ok, (0.0, tf), &y0, n)?;
            e_main.push(max_abs_diff(&y_m, &y_ex));
            depth_info = Some(ds);

            // Global embedded propagation via step_fixed
            let h = tf / (n as f64);
            let mut ye = y0.to_vec();
            let mut cnt_e = WorkCounters::default();
            for k in 0..n {
                let mut y_tmp = ye.clone();
                ws.step_fixed(&ode_ok, (k as f64) * h, &mut y_tmp, h, &mut cnt_e)?;
                ye = ws.y_embedded().to_vec();
            }
            e_emb.push(max_abs_diff(&ye, &y_ex));

            let mut ws_j = LowDepthRowFastWorkspace::new(&ode_bad_j, kind, &cfg)?;
            let (yj, _, _, _) = ws_j.integrate_fixed_steps(&ode_bad_j, (0.0, tf), &y0, n)?;
            e_bad_j.push(max_abs_diff(&yj, &y_ex));

            let mut ws_ft = LowDepthRowFastWorkspace::new(&ode_zero_ft, kind, &cfg)?;
            let (yft, _, _, _) = ws_ft.integrate_fixed_steps(&ode_zero_ft, (0.0, tf), &y0, n)?;
            e_zero_ft.push(max_abs_diff(&yft, &y_ex));
        }
        // Stiff Prothero-Robinson convergence at lam = -1e5 and lam = -1e9
        let pr_ns = [8usize, 16, 32, 64];
        let mut pr_errs_1e5 = Vec::new();
        let mut pr_errs_1e9 = Vec::new();
        for &n in &pr_ns {
            let mut ws_pr5 = LowDepthRowFastWorkspace::new(&ode_pr_1e5, kind, &cfg)?;
            let (ypr5, _, _, _) =
                ws_pr5.integrate_fixed_steps(&ode_pr_1e5, (0.0, 0.5), &[0.0], n)?;
            pr_errs_1e5.push((ypr5[0] - (1.0_f64).sin()).abs());
            let mut ws_pr9 = LowDepthRowFastWorkspace::new(&ode_pr_1e9, kind, &cfg)?;
            let (ypr9, _, _, _) =
                ws_pr9.integrate_fixed_steps(&ode_pr_1e9, (0.0, 0.5), &[0.0], n)?;
            pr_errs_1e9.push((ypr9[0] - (1.0_f64).sin()).abs());
        }
        // Stiff stability z = -1e9
        let ode_z = OdeProblem::new(
            "z_row",
            1,
            Arc::new(|_, y, o| {
                o[0] = -1.0e9 * y[0];
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(|_, _, v, o| {
                o[0] = -1.0e9 * v[0];
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )?;
        let mut ws_z = LowDepthRowFastWorkspace::new(&ode_z, kind, &cfg)?;
        let mut cnt_z = WorkCounters::default();
        let mut y_z = [1.0];
        ws_z.step_fixed(&ode_z, 0.0, &mut y_z, 1.0, &mut cnt_z)?;
        let tab = kind.tableau();
        out_map.insert(
            name.to_string(),
            json!({
                "id": tab.id,
                "stages": tab.stages,
                "critical_depth": tab.critical_depth,
                "order_main_claimed": tab.order_main,
                "order_embedded_claimed": tab.order_embedded,
                "is_scoped_suborder": tab.is_scoped_suborder,
                "n_grid": ns,
                "main_errors": e_main,
                "main_orders": observed_orders(&ns, &e_main),
                "embedded_errors": e_emb,
                "embedded_orders": observed_orders(&ns, &e_emb),
                "perturbed_j_errors": e_bad_j,
                "perturbed_j_orders": observed_orders(&ns, &e_bad_j),
                "zero_df_dt_errors": e_zero_ft,
                "zero_df_dt_orders": observed_orders(&ns, &e_zero_ft),
                "prothero_robinson_lam_neg1e5": {
                    "n_grid": pr_ns,
                    "errors": pr_errs_1e5,
                    "orders": observed_orders(&pr_ns, &pr_errs_1e5),
                },
                "prothero_robinson_lam_neg1e9": {
                    "n_grid": pr_ns,
                    "errors": pr_errs_1e9,
                    "orders": observed_orders(&pr_ns, &pr_errs_1e9),
                },
                "stiff_limit_z_neg1e9": {
                    "R_main": ws_z.y_new()[0],
                    "R_embedded": ws_z.y_embedded()[0],
                },
                "depth_stats_n32": depth_info,
            }),
        );
    }
    Ok(Value::Object(out_map))
}

fn probe_peer_ppsw1_and_ptsw2b() -> Res<Value> {
    let tf = 0.5;
    let y0 = mfg_y_exact(0.0);
    let y_ex = mfg_y_exact(tf);
    let ode_ok = make_mfg_ode(0.0, false)?;
    let ode_w = make_mfg_ode(0.25, false)?; // W-method robustness test!
    let exec = ParallelExecution::sequential();

    // 1. PPSW1-6b fixed-step convergence (exact-J AND perturbed-J W-method!)
    // Recall ppsw1::start starts at t0_grid = t_init + h0, nodes on [t_init, t_init + 2*h0];
    // each constant-step advance(h) advances by h, so final node is t_grid + h.
    // Specifically: start(t_init=0, h0=h) puts grid at t_m = h with last node (c_5 = 1) at t = 2*h.
    // After (N - 2) steps of size h, last node is at N*h = tf!
    let ns_p = [8usize, 16, 32, 64];
    let mut e_ppsw_ex = Vec::new();
    let mut e_ppsw_w = Vec::new();
    for &n in &ns_p {
        let h = tf / (n as f64);
        for (ode_cur, bucket) in [(&ode_ok, &mut e_ppsw_ex), (&ode_w, &mut e_ppsw_w)] {
            let mut cnt = WorkCounters::default();
            let mut st = ppsw1::start(ode_cur, 0.0, &y0, h, &mut cnt)?;
            for _ in 0..(n - 2) {
                let out = ppsw1::advance(ode_cur, &st, h, &exec, &mut cnt)?;
                st = out.next;
            }
            let y_end = &st.y[5];
            bucket.push(max_abs_diff(y_end, &y_ex));
        }
    }
    // Stiff stability of PPSW1 on y' = -1e6 y
    let ode_sz = OdeProblem::new(
        "ppsw1_stiff",
        1,
        Arc::new(|_, y, o| {
            o[0] = -1.0e6 * y[0];
            Ok(())
        }),
        None,
        Some(Arc::new(|_, _| {
            DenseMatrix::from_vec_rows(vec![vec![-1.0e6]])
        })),
        None,
        None,
        true,
        None,
        None,
    )?;
    let mut cnt_sz = WorkCounters::default();
    let mut st_sz = ppsw1::start(&ode_sz, 0.0, &[1.0], 0.01, &mut cnt_sz)?;
    for _ in 0..8 {
        st_sz = ppsw1::advance(&ode_sz, &st_sz, 0.01, &exec, &mut cnt_sz)?.next;
    }

    // 2. PTSW2B (order-2 Peer-W control — NEVER promoted to G0!)
    // startup_plan(0, h) advances to t1 = (2 sqrt(3) - 2) h; then step with constant h!
    let mut e_ptsw = Vec::new();
    let mut e_ptsw_w = Vec::new();
    for &n in &ns_p {
        let h = tf / (n as f64);
        for (ode_cur, bucket) in [(&ode_ok, &mut e_ptsw), (&ode_w, &mut e_ptsw_w)] {
            let mut cnt = WorkCounters::default();
            let mut st = ptsw2b::start(ode_cur, 0.0, &y0, h, &mut cnt)?;
            while st.t + h <= tf + 1e-12 {
                let out = ptsw2b::advance(ode_cur, &st, h, &exec, &mut cnt)?;
                st = out.next;
            }
            let rem = tf - st.t;
            if rem > 1e-12 {
                let out = ptsw2b::advance(ode_cur, &st, rem, &exec, &mut cnt)?;
                st = out.next;
            }
            bucket.push(max_abs_diff(&st.u, &y_ex));
        }
    }
    let id_p = ppsw1::identity();
    let id_2 = ptsw2b::identity();
    let m_inf_2 = ptsw2b::stiff_limit_matrix();
    // Check M_inf^3 == 0 (nilpotent L-stable!)
    let mut m2 = [[0.0_f64; 3]; 3];
    let mut m3 = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                m2[i][j] += m_inf_2[i][k] * m_inf_2[k][j];
            }
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                m3[i][j] += m2[i][k] * m_inf_2[k][j];
            }
        }
    }
    let m3_max = m3.iter().flatten().map(|x| x.abs()).fold(0.0_f64, f64::max);

    Ok(json!({
        "ppsw1": {
            "method_id": id_p.method_id,
            "formal_order": ppsw1::FORMAL_ORDER,
            "stages": ppsw1::STAGES,
            "n_grid": ns_p,
            "exact_j_errors": e_ppsw_ex,
            "exact_j_orders": observed_orders(&ns_p, &e_ppsw_ex),
            "perturbed_j_w_errors": e_ppsw_w,
            "perturbed_j_w_orders": observed_orders(&ns_p, &e_ppsw_w),
            "stiff_lam_neg1e6_y_after_10_steps": st_sz.y[5][0],
        },
        "ptsw2b_control": {
            "method_id": id_2.method_id,
            "formal_order": ptsw2b::FORMAL_ORDER,
            "stages": ptsw2b::STAGES,
            "default_routed": id_2.default_routed,
            "accepted_step_ceiling_vs_rodas5p": id_2.accepted_step_ceiling_vs_rodas5p,
            "never_promoted_to_g0": true,
            "g0_exclusion_reason": "FORMAL_ORDER=2 < 4.8 (order-2 Peer-W control only)",
            "n_grid": ns_p,
            "exact_j_errors": e_ptsw,
            "exact_j_orders": observed_orders(&ns_p, &e_ptsw),
            "perturbed_j_w_errors": e_ptsw_w,
            "perturbed_j_w_orders": observed_orders(&ns_p, &e_ptsw_w),
            "stiff_limit_matrix_cube_max_abs": m3_max,
        }
    }))
}

fn probe_h2_richardson_stiff_witness() -> Res<Value> {
    let a_mat = [[-1.0_f64, 0.4], [0.7, -2.0]];
    let q_vec = [0.1_f64, -0.08];
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let mv2 = |m: [[f64; 2]; 2], x: &[f64]| {
        [
            m[0][0] * x[0] + m[0][1] * x[1],
            m[1][0] * x[0] + m[1][1] * x[1],
        ]
    };

    let run_case = |label: &str, l_mat: [[f64; 2]; 2], ns: &[usize]| -> Res<Value> {
        let imex = ImexSplitProblem::new(
            label,
            2,
            false,
            Arc::new(move |t, y, out| {
                let gt = g_fn(t);
                let gd = gp_fn(t);
                let lg = mv2(l_mat, &gt);
                let e = [y[0] - gt[0], y[1] - gt[1]];
                let ae = mv2(a_mat, &e);
                out[0] = gd[0] - lg[0] + ae[0] + q_vec[0] * e[0] * e[0];
                out[1] = gd[1] - lg[1] + ae[1] + q_vec[1] * e[1] * e[1];
                Ok(())
            }),
        )?;
        let lp = SparseLinearPart::new(
            2,
            2,
            vec![0, 2, 4],
            vec![0, 1, 0, 1],
            vec![l_mat[0][0], l_mat[1][0], l_mat[0][1], l_mat[1][1]],
        )?;
        let tf = 0.5;
        let y0 = g_fn(0.0);
        let y_ex = g_fn(tf);
        let cfg = AdaptiveStepConfig {
            atol: 1e-12,
            rtol: 1e-10,
            initial_step: 0.1,
            max_attempts: 10000,
            ..Default::default()
        };
        let (mut e_rich, mut e_fine, mut d_rich) = (vec![], vec![], vec![]);
        for &n in ns {
            let mut lin1 = SparseDirectImexLinear::new(&lp, SparseLuPath::default())?;
            let mut ws_r = MixedWorkspace::new(2, MixedReadout::Richardson5)?;
            let res_r = ws_r.integrate(
                &imex,
                &mut lin1,
                (0.0, tf),
                &y0,
                &cfg,
                &[0.0, 0.25, tf],
                Some(n),
            )?;
            e_rich.push(max_abs_diff(&res_r.final_state, &y_ex));
            d_rich.push(max_abs_diff(&res_r.states[1], &g_fn(0.25)));

            let mut lin2 = SparseDirectImexLinear::new(&lp, SparseLuPath::default())?;
            let mut ws_f = MixedWorkspace::new(2, MixedReadout::Fine4)?;
            let res_f = ws_f.integrate(
                &imex,
                &mut lin2,
                (0.0, tf),
                &y0,
                &cfg,
                &[0.0, 0.25, tf],
                Some(n),
            )?;
            e_fine.push(max_abs_diff(&res_f.final_state, &y_ex));
        }
        Ok(json!({
            "case": label,
            "L": l_mat,
            "n_grid": ns,
            "richardson5_end_errors": e_rich,
            "richardson5_end_orders": observed_orders(ns, &e_rich),
            "richardson5_dense_half_errors": d_rich,
            "richardson5_dense_half_orders": observed_orders(ns, &d_rich),
            "fine4_end_errors": e_fine,
            "fine4_end_orders": observed_orders(ns, &e_fine),
        }))
    };

    let nl2 = run_case("NL2_nonstiff", [[-4.0, 1.0], [0.4, -6.0]], &[4, 8, 16, 32])?;
    let pr2 = run_case(
        "PR2_stiff_400_1600",
        [[-400.0, 20.0], [0.0, -1600.0]],
        &[4, 8, 16, 32],
    )?;
    let pr2_extreme = run_case(
        "PR2_stiff_1e4_4e4",
        [[-1.0e4, 50.0], [0.0, -4.0e4]],
        &[4, 8, 16, 32],
    )?;
    Ok(json!({
        "witness_summary": "H2 Richardson5 achieves order ~5 on nonstiff NL2, but suffers severe stiff order reduction (<< 5, failing G0 >= 4.8) on stiff Prothero-Robinson PR2 because ARK4(3)6L[2]SA stage order 2 breaks the O(h^5) Richardson 1/15 cancellation assumption.",
        "NL2_nonstiff": nl2,
        "PR2_stiff_400_1600": pr2,
        "PR2_stiff_1e4_4e4": pr2_extreme,
    }))
}

// ============================================================================
// PART D: Time-reversal, Event handling, and all 17 PENDING M20 masks
// ============================================================================

fn probe_time_reversal_and_events() -> Res<Value> {
    // 1. Time reversal (t_end < t_0) typed refusals across drivers + reverse-IVP symmetry check
    let p_simple = Problem::new(1, |_t, y, dy| {
        dy[0] = -y[0];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, _, j| {
        j[0] = -1.0;
        Ok(())
    }))
    .autonomous();
    let opts = Options::default();
    let rev_rodas = Rodas5p::solve(&p_simple, (1.0, 0.0), &[1.0], &opts)
        .err()
        .map(|e| e.to_string());
    let p_m = p_simple.clone().mass(vec![1.0]);
    let rev_mass_fast = VigilODE::solve_mass_fast(&p_m, (1.0, 0.0), &[1.0], &opts)
        .err()
        .map(|e| e.to_string());

    let imex_s = ImexSplitProblem::new(
        "rev",
        1,
        true,
        Arc::new(|_, _, o| {
            o[0] = 0.0;
            Ok(())
        }),
    )?;
    let lp_s = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-1.0])?;
    let mut lin_s = SparseDirectImexLinear::new(&lp_s, SparseLuPath::default())?;
    let mut ws_imex = ImexRosenbrockWorkspace::new(1)?;
    let sched_rev = OutputSchedule::new(vec![0.0, 1.0])?;
    let rev_imex = ws_imex
        .integrate_observed(
            &imex_s,
            &mut lin_s,
            (1.0, 0.0),
            &[1.0],
            &AdaptiveStepConfig::default(),
            &sched_rev,
            &ImexRosenbrockConfig::default(),
        )
        .err()
        .map(|e| e.to_string());
    let mut ws_h2 = MixedWorkspace::new(1, MixedReadout::Richardson5)?;
    let rev_h2 = ws_h2
        .integrate(
            &imex_s,
            &mut lin_s,
            (1.0, 0.0),
            &[1.0],
            &AdaptiveStepConfig::default(),
            &[0.0, 1.0],
            None,
        )
        .err()
        .map(|e| e.to_string());
    let ode_row = make_mfg_ode(0.0, false)?;
    let mut lcfg = LowDepthRowConfig::default();
    lcfg.linear.method = LinearMethod::Gmres;
    lcfg.linear.preconditioner = PreconditionerKind::None;
    let mut ws_row = LowDepthRowFastWorkspace::new(&ode_row, LowDepthRowKind::Row54S6D5, &lcfg)?;
    let rev_row = ws_row
        .integrate_fixed_steps(&ode_row, (1.0, 0.0), &[1.0, 1.2], 4)
        .err()
        .map(|e| e.to_string());

    // Mathematical time-reversal recovery via s = T - t: forward [0, T] then backward dy/ds = -f(T-s, y)
    let t_end = 0.5;
    let p_fwd = Problem::new(2, |t, y, dy| {
        let fa = mfg_auto_f(y);
        let s = mfg_s(t);
        dy[0] = fa[0] + s[0];
        dy[1] = fa[1] + s[1];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, y, j| {
        let jm = mfg_auto_j(y);
        j.copy_from_slice(&[jm[0][0], jm[0][1], jm[1][0], jm[1][1]]);
        Ok(())
    }))
    .time_derivative(|t, _, ft| {
        let sp = mfg_sp(t);
        ft[0] = sp[0];
        ft[1] = sp[1];
        Ok(())
    });
    let opts_tight = Options {
        rtol: 1e-11,
        atol: Atol::Scalar(1e-13),
        ..Default::default()
    };
    let y0_m = mfg_y_exact(0.0);
    let sol_fwd = Rodas5p::solve(&p_fwd, (0.0, t_end), &y0_m, &opts_tight)?;
    let y_tf = sol_fwd.final_state().unwrap().to_vec();
    let p_bwd = Problem::new(2, move |s, y, dy| {
        let t = t_end - s;
        let fa = mfg_auto_f(y);
        let src = mfg_s(t);
        dy[0] = -(fa[0] + src[0]);
        dy[1] = -(fa[1] + src[1]);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, y, j| {
        let jm = mfg_auto_j(y);
        j.copy_from_slice(&[-jm[0][0], -jm[0][1], -jm[1][0], -jm[1][1]]);
        Ok(())
    }))
    .time_derivative(move |s, _, ft| {
        // d/ds (-f(T-s, y)) = +f_t(T-s, y)
        let sp = mfg_sp(t_end - s);
        ft[0] = sp[0];
        ft[1] = sp[1];
        Ok(())
    });
    let sol_bwd = Rodas5p::solve(&p_bwd, (0.0, t_end), &y_tf, &opts_tight)?;
    let rev_recovery_err = max_abs_diff(sol_bwd.final_state().unwrap(), &y0_m);

    // 2. Event handling on Regular ODE (exact root t* = ln(2)) AND Singular-Mass Index-1 DAE
    let p_ev_ode = Problem::new(1, |_t, y, dy| {
        dy[0] = -y[0];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, _, j| {
        j[0] = -1.0;
        Ok(())
    }))
    .autonomous()
    .event(|_t, y| y[0] - 0.5, Direction::Down);
    let sol_ev_ode = Rodas5p::solve(
        &p_ev_ode,
        (0.0, 2.0),
        &[1.0],
        &Options {
            rtol: 1e-10,
            atol: Atol::Scalar(1e-12),
            dense_output: true,
            ..Default::default()
        },
    )?;
    let ev_ode_t = sol_ev_ode.events[0].t;
    let ev_ode_err = (ev_ode_t - 2.0_f64.ln()).abs();

    // Singular-mass Index-1 DAE with event y0(t) - 0.5 = 0:
    // y0' = -y0, 0 = y1 - (y0^2 + 0.5)  => y0(t) = e^{-t}, y1(t) = e^{-2t} + 0.5; event at t* = ln(2), y1* = 0.75!
    let p_ev_dae = Problem::new(2, |_t, y, dy| {
        dy[0] = -y[0];
        dy[1] = y[1] - (y[0] * y[0] + 0.5);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, y, j| {
        j.copy_from_slice(&[-1.0, 0.0, -2.0 * y[0], 1.0]);
        Ok(())
    }))
    .mass(vec![1.0, 0.0, 0.0, 0.0])
    .autonomous()
    .event(|_t, y| y[0] - 0.5, Direction::Down);
    let sol_ev_dae = Rodas5p::solve(
        &p_ev_dae,
        (0.0, 2.0),
        &[1.0, 1.5],
        &Options {
            rtol: 1e-10,
            atol: Atol::Scalar(1e-12),
            dense_output: true,
            ..Default::default()
        },
    )?;
    let ev_dae = &sol_ev_dae.events[0];
    let ev_dae_t_err = (ev_dae.t - 2.0_f64.ln()).abs();
    let ev_dae_alg_res = (ev_dae.y[1] - (ev_dae.y[0] * ev_dae.y[0] + 0.5)).abs();

    // Verify VigilODE::solve_mass_fast explicitly refuses events (MassFastRefusal::Events)
    let mass_fast_ev_refusal = VigilODE::solve_mass_fast(&p_ev_dae, (0.0, 2.0), &[1.0, 1.5], &opts)
        .err()
        .map(|e| e.to_string());

    let all_five_refuse = rev_rodas.is_some()
        && rev_mass_fast.is_some()
        && rev_imex.is_some()
        && rev_h2.is_some()
        && rev_row.is_some();

    Ok(json!({
        "time_reversal_refusals": {
            "rodas5p": rev_rodas,
            "solve_mass_fast": rev_mass_fast,
            "imex_rosenbrock": rev_imex,
            "h2_mixed": rev_h2,
            "low_depth_row": rev_row,
            "all_five_refuse_backward_span_cleanly": all_five_refuse,
        },
        "time_reversal_transformed_ivp_recovery": {
            "t_end": t_end,
            "forward_err": max_abs_diff(&y_tf, &mfg_y_exact(t_end)),
            "roundtrip_recovery_err": rev_recovery_err,
        },
        "events": {
            "regular_ode_event_t": ev_ode_t,
            "regular_ode_event_t_err": ev_ode_err,
            "dae_index1_event_t": ev_dae.t,
            "dae_index1_event_t_err": ev_dae_t_err,
            "dae_index1_event_alg_constraint_res": ev_dae_alg_res,
            "solve_mass_fast_event_refusal": mass_fast_ev_refusal,
        }
    }))
}

fn probe_all_17_pending_m20_masks() -> Res<Value> {
    let mut results = Vec::new();
    let exec = ParallelExecution::sequential();

    // JVP-only problem for 3 generic_jvp masks
    let ode_jvp = OdeProblem::new(
        "m20_jvp_mask",
        2,
        Arc::new(|t, y, out| {
            let fa = mfg_auto_f(y);
            let s = mfg_s(t);
            out[0] = fa[0] + s[0];
            out[1] = fa[1] + s[1];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(|_, y, v, out| {
            let j = mfg_auto_j(y);
            out[0] = j[0][0] * v[0] + j[0][1] * v[1];
            out[1] = j[1][0] * v[0] + j[1][1] * v[1];
            Ok(())
        })),
        Some(Arc::new(|t, _, out| {
            let sp = mfg_sp(t);
            out[0] = sp[0];
            out[1] = sp[1];
            Ok(())
        })),
        false,
        None,
        None,
    )?;
    let prob_jvp = Problem::new(2, |t, y, dy| {
        let fa = mfg_auto_f(y);
        let s = mfg_s(t);
        dy[0] = fa[0] + s[0];
        dy[1] = fa[1] + s[1];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(|_, y, v, out| {
        let j = mfg_auto_j(y);
        out[0] = j[0][0] * v[0] + j[0][1] * v[1];
        out[1] = j[1][0] * v[0] + j[1][1] * v[1];
        Ok(())
    }))
    .time_derivative(|t, _, ft| {
        let sp = mfg_sp(t);
        ft[0] = sp[0];
        ft[1] = sp[1];
        Ok(())
    });
    let y0_m = mfg_y_exact(0.0);
    let y_ex = mfg_y_exact(0.5);

    // 1) 0196ea52db29740bc4c904995793204d62ceaf63b3f8fba85162720ad3736a35: generic_jvp rem=['M03']
    {
        let mut cnt = WorkCounters::default();
        let st = ppsw1::start(&ode_jvp, 0.0, &y0_m, 0.025, &mut cnt)?;
        let mut sess = ppsw1::Session::new(&ode_jvp, st, ppsw1::Config::default(), exec)?;
        let tol = ppsw1::Tolerances {
            atol: 1e-10,
            rtol: 1e-8,
        };
        let mut h: f64 = 0.025;
        while sess.state().t + sess.state().h_prev < 0.5 - 1e-12 {
            let rem = 0.5 - (sess.state().t + sess.state().h_prev);
            let h_use = h.min(rem);
            let dec = sess.try_step(h_use, &tol)?;
            match dec {
                ppsw1::Decision::Accepted { next_ratio, .. }
                | ppsw1::Decision::Rejected { next_ratio, .. } => {
                    h = h_use * next_ratio;
                }
            }
        }
        let err = max_abs_diff(&sess.state().y[5], &y_ex);
        let c = sess.counters();
        results.push(json!({
            "mask_id": "0196ea52db29740bc4c904995793204d62ceaf63b3f8fba85162720ad3736a35",
            "family": "generic_jvp",
            "removable": ["M03"],
            "final_status": "NATIVE_TESTED",
            "consumer": "rodas5p_integrators::ppsw1::Session (direct JVP->dense LU, no M04/M22)",
            "end_err": err,
            "jvp_calls": c.jvp_calls + cnt.jvp_calls,
            "rhs_calls": c.rhs_calls + cnt.rhs_calls,
            "direct_factorizations": c.direct_factorizations + cnt.direct_factorizations,
        }));
    }

    // 2) c6fc47818aa54ef25829c26f497a3912e8a6ef1015f6dbd9c020d963db1dc5b6: generic_jvp rem=['M03', 'M22']
    {
        let allowed = CapabilitySet {
            provided_jvp: true,
            dense_matrix: true,
            newton: true,
            ..CapabilitySet::NONE
        };
        let sol = PeerOde::solve(
            &prob_jvp,
            (0.0, 0.5),
            &y0_m,
            &PeerSolveOptions {
                rtol: 1e-8,
                atol: 1e-10,
                h0: Some(0.025),
                ..Default::default()
            },
            allowed,
        )?;
        assert!(sol.success);
        let err = max_abs_diff(sol.y.last().unwrap(), &y_ex);
        results.push(json!({
            "mask_id": "c6fc47818aa54ef25829c26f497a3912e8a6ef1015f6dbd9c020d963db1dc5b6",
            "family": "generic_jvp",
            "removable": ["M03", "M22"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::PeerOde::solve (M22 selection adapter + M03 PPSW1 JVP->dense LU)",
            "end_err": err,
            "jvp_calls": sol.step_work.jvp_calls + sol.startup_work.jvp_calls,
            "rhs_calls": sol.step_work.rhs_calls + sol.startup_work.rhs_calls,
            "accepted_steps": sol.step_work.accepted_steps,
        }));
    }

    // 3) 0dfeba5329e901f1460421b1dfe7f0e4993081f234c537b66e4c94a813bfd1fd: generic_jvp rem=['M03', 'M04', 'M22']
    {
        let allowed = CapabilitySet {
            provided_jvp: true,
            newton: true,
            ..CapabilitySet::NONE
        };
        let sol = PeerOde::solve_matrix_free(
            &prob_jvp,
            (0.0, 0.5),
            &y0_m,
            &PeerMatrixFreeOptions {
                peer: PeerSolveOptions {
                    rtol: 1e-8,
                    atol: 1e-10,
                    h0: Some(0.025),
                    ..Default::default()
                },
                ..Default::default()
            },
            allowed,
        )?;
        assert!(sol.success);
        let err = max_abs_diff(sol.y.last().unwrap(), &y_ex);
        results.push(json!({
            "mask_id": "0dfeba5329e901f1460421b1dfe7f0e4993081f234c537b66e4c94a813bfd1fd",
            "family": "generic_jvp",
            "removable": ["M03", "M04", "M22"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::PeerOde::solve_matrix_free (M22 selection + M03 PPSW1 + M04 independent GMRES)",
            "end_err": err,
            "jvp_calls": sol.step_work.jvp_calls + sol.startup_work.jvp_calls,
            "linear_solves": sol.step_work.linear_solves + sol.startup_work.linear_solves,
            "accepted_steps": sol.step_work.accepted_steps,
        }));
    }

    // Index-1 DAE problem (with & without event) for the 14 mass_index1 masks:
    // y0' = -y0, 0 = y1 - (y0^2 + 0.5) => y0(t)=e^-t, y1(t)=e^-2t + 0.5, event y0 - 0.5 = 0 at t* = ln(2)
    let make_dae = |with_event: bool| {
        let p = Problem::new(2, |_t, y, dy| {
            dy[0] = -y[0];
            dy[1] = y[1] - (y[0] * y[0] + 0.5);
            Ok::<(), CallbackError>(())
        })
        .jacobian(Jacobian::dense(|_, y, j| {
            j.copy_from_slice(&[-1.0, 0.0, -2.0 * y[0], 1.0]);
            Ok(())
        }))
        .mass(vec![1.0, 0.0, 0.0, 0.0])
        .autonomous();
        if with_event {
            p.event(|_, y| y[0] - 0.5, Direction::Down)
        } else {
            p
        }
    };
    let p_dae = make_dae(false);
    let p_dae_ev = make_dae(true);
    let y0_d = [1.0, 1.5];
    let y_ex_d = [(-1.0_f64).exp(), (-2.0_f64).exp() + 0.5];
    let policy = GeneralOdePolicy::default();
    let opts_m = Options {
        rtol: 1e-8,
        atol: Atol::Scalar(1e-11),
        ..Default::default()
    };
    let general_ode_mass_refusal = GeneralOde::select(&p_dae, &opts_m, &policy)
        .err()
        .map(|e| e.to_string());

    // Also run certification::certify_second_correction once on singular-mass StructuredBlockSystem (M11 active source!)
    let mass_2 = DenseMatrix::from_vec_rows(vec![vec![1.0, 0.0], vec![0.0, 0.0]])?;
    let ode_dae_cert = OdeProblem::new(
        "m11_m18_cert",
        2,
        Arc::new(|_, y, out| {
            out[0] = -y[0];
            out[1] = y[1] - (y[0] * y[0] + 0.5);
            Ok(())
        }),
        None,
        Some(Arc::new(|_, y| {
            DenseMatrix::from_vec_rows(vec![vec![-1.0, 0.0], vec![-2.0 * y[0], 1.0]])
        })),
        None,
        None,
        true,
        Some(mass_2),
        None,
    )?;
    let mut cert_cnt = WorkCounters::default();
    let ctx_cert = build_step_context(&ode_dae_cert, 0.0, &y0_d, 0.05, &mut cert_cnt)?;
    let step_cert = sequential_step(
        &ode_dae_cert,
        0.0,
        &y0_d,
        0.05,
        &LinearSolverConfig {
            method: LinearMethod::Direct,
            ..Default::default()
        },
        None,
        1.0,
        1.0,
        true,
        &mut cert_cnt,
    )?;
    let blk_cert = StructuredBlockSystem::new(&ctx_cert);
    let cert_diag = certify_second_correction(
        &blk_cert,
        &step_cert.stages,
        1e-10,
        1e-8,
        false,
        &mut cert_cnt,
    )?;
    let cert_initial_res = cert_diag.initial_residual_norm;

    // 4) e85d25037b04: mass_index1 rem=[]
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            ..Default::default()
        };
        let sol = Rodas5p::solve(&p_dae, (0.0, 1.0), &y0_d, &opts)?;
        assert_eq!(sol.status, Status::Success);
        let yf = sol.final_state().unwrap();
        results.push(json!({
            "mask_id": "e85d25037b0493e2da2a8096a3e4e07fb61a650a17aa3eff158a95d22ca4f4a8",
            "family": "mass_index1",
            "removable": [],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::Rodas5p::solve (protected sequential dense LU, M18 base)",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "alg_res": (yf[1] - (yf[0]*yf[0] + 0.5)).abs(),
            "accepted_steps": sol.stats.accepted_steps,
        }));
    }

    // 5) d674b8ffa36c: mass_index1 rem=['M22']
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            ..Default::default()
        };
        let usol = VigilODE::solve(&p_dae, (0.0, 1.0), &y0_d, opts)?;
        assert_eq!(usol.status, Status::Success);
        let yf = usol.final_state().unwrap();
        results.push(json!({
            "mask_id": "d674b8ffa36c3df6f0eada58ee93fdf959dbce01c195a98791237a22d2fa2af5",
            "family": "mass_index1",
            "removable": ["M22"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::VigilODE::solve (M22 unified router -> TierProtectedReference sequential dense RODAS5P on M18; GeneralOde explicitly refuses MassMatrix)",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "alg_res": (yf[1] - (yf[0]*yf[0] + 0.5)).abs(),
            "general_ode_mass_refusal": general_ode_mass_refusal,
        }));
    }

    // 6) 13803014c502: mass_index1 rem=['M17']
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            ..Default::default()
        };
        let sol = Rodas5p::solve(&p_dae_ev, (0.0, 1.0), &y0_d, &opts)?;
        assert_eq!(sol.status, Status::Success);
        let ev = &sol.events[0];
        results.push(json!({
            "mask_id": "13803014c5028f7b3d2af5313dfc754a81a67b664ffac8c96349bc7bf7b8bff3",
            "family": "mass_index1",
            "removable": ["M17"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::Rodas5p::solve (M18 singular mass + M17 dense event location)",
            "event_t_err": (ev.t - 2.0_f64.ln()).abs(),
            "alg_res": (ev.y[1] - (ev.y[0]*ev.y[0] + 0.5)).abs(),
            "accepted_steps": sol.stats.accepted_steps,
        }));
    }

    // 7) e0b5a2f6216f: mass_index1 rem=['M17', 'M22']
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            ..Default::default()
        };
        let usol = VigilODE::solve(&p_dae_ev, (0.0, 1.0), &y0_d, opts)?;
        assert_eq!(usol.status, Status::Success);
        let yf = usol.final_state().unwrap();
        let ev = &usol.inner_solution.as_ref().unwrap().events[0];
        results.push(json!({
            "mask_id": "e0b5a2f6216f9375471d2f7883e7f9ac3a6e98dad6a6ba870ac451520041ea2e",
            "family": "mass_index1",
            "removable": ["M17", "M22"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::VigilODE::solve (M22 unified router + M18 singular mass + M17 dense events)",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "event_t_err": (ev.t - 2.0_f64.ln()).abs(),
            "alg_res": (ev.y[1] - (ev.y[0]*ev.y[0] + 0.5)).abs(),
        }));
    }

    // 8) 088940598e11: mass_index1 rem=['M11']
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            interior_error: InteriorError::Enforce,
            ..Default::default()
        };
        let sol = Rodas5p::solve(&p_dae, (0.0, 1.0), &y0_d, &opts)?;
        assert_eq!(sol.status, Status::Success);
        let yf = sol.final_state().unwrap();
        results.push(json!({
            "mask_id": "088940598e1190eb7ce29319607ed3a65547fda2398133d251d92aa0b2925109",
            "family": "mass_index1",
            "removable": ["M11"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::Rodas5p::solve(InteriorError::Enforce on M u'-f) + certification::certify_second_correction on M18",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "alg_res": (yf[1] - (yf[0]*yf[0] + 0.5)).abs(),
            "cert_initial_residual_norm": cert_initial_res,
            "accepted_steps": sol.stats.accepted_steps,
        }));
    }

    // 9) dab91cf90b2b: mass_index1 rem=['M11', 'M22']
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            interior_error: InteriorError::Enforce,
            ..Default::default()
        };
        let usol = VigilODE::solve(&p_dae, (0.0, 1.0), &y0_d, opts)?;
        assert_eq!(usol.status, Status::Success);
        let yf = usol.final_state().unwrap();
        results.push(json!({
            "mask_id": "dab91cf90b2bb65b5125b65ca274478d9690014e59e83c588d95ef02f42b66ea",
            "family": "mass_index1",
            "removable": ["M11", "M22"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::VigilODE::solve(M22 unified router) + InteriorError::Enforce + certification::certify_second_correction on M18",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "alg_res": (yf[1] - (yf[0]*yf[0] + 0.5)).abs(),
            "cert_initial_residual_norm": cert_initial_res,
        }));
    }

    // 10) 5ecb9a3d1d87: mass_index1 rem=['M11', 'M17']
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            interior_error: InteriorError::Enforce,
            ..Default::default()
        };
        let sol = Rodas5p::solve(&p_dae_ev, (0.0, 1.0), &y0_d, &opts)?;
        assert_eq!(sol.status, Status::Success);
        let ev = &sol.events[0];
        results.push(json!({
            "mask_id": "5ecb9a3d1d87aaec5d62e5fc1e554810d3167282fb30f0e42ab3539ac3fb54bc",
            "family": "mass_index1",
            "removable": ["M11", "M17"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::Rodas5p::solve(M18 + M17 events + M11 InteriorError::Enforce & certify_second_correction)",
            "event_t_err": (ev.t - 2.0_f64.ln()).abs(),
            "alg_res": (ev.y[1] - (ev.y[0]*ev.y[0] + 0.5)).abs(),
            "cert_initial_residual_norm": cert_initial_res,
        }));
    }

    // 11) d7a303686b16: mass_index1 rem=['M11', 'M17', 'M22']
    {
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            interior_error: InteriorError::Enforce,
            ..Default::default()
        };
        let usol = VigilODE::solve(&p_dae_ev, (0.0, 1.0), &y0_d, opts)?;
        assert_eq!(usol.status, Status::Success);
        let yf = usol.final_state().unwrap();
        let ev = &usol.inner_solution.as_ref().unwrap().events[0];
        results.push(json!({
            "mask_id": "d7a303686b1627c35060983a9e0f1e74d4b7b3a92d1de2e89e897f69ed60efbd",
            "family": "mass_index1",
            "removable": ["M11", "M17", "M22"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::VigilODE::solve(M22 unified router + M18 + M17 events + M11 InteriorError::Enforce & certify_second_correction)",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "event_t_err": (ev.t - 2.0_f64.ln()).abs(),
            "alg_res": (ev.y[1] - (ev.y[0]*ev.y[0] + 0.5)).abs(),
            "cert_initial_residual_norm": cert_initial_res,
        }));
    }

    // 12) 9aceb50efb63: mass_index1 rem=['M05', 'M11']
    // Scoped native consumer: VigilODE::solve_mass_fast (M05 MassDenseLuClient) + InteriorError::WFilteredEnforce
    // (mass-aware continuous interior residual defect M u'(t_m)-f in rodas5p_fast_dense.rs:963), plus explicit refusal of Enforce.
    {
        let opts_wf = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            ..Default::default()
        };
        let sol = VigilODE::solve_mass_fast(&p_dae, (0.0, 1.0), &y0_d, &opts_wf)?;
        assert_eq!(sol.status, Status::Success);
        let yf = sol.final_state().unwrap();
        let enforce_ref = VigilODE::solve_mass_fast(
            &p_dae,
            (0.0, 1.0),
            &y0_d,
            &Options {
                interior_error: InteriorError::Enforce,
                ..opts_wf.clone()
            },
        )
        .err()
        .map(|e| e.to_string());
        results.push(json!({
            "mask_id": "9aceb50efb63213d5a15f6a689599a1022acc4e4122732eaca8714a25fb40648",
            "family": "mass_index1",
            "removable": ["M05", "M11"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::VigilODE::solve_mass_fast(M05 MassDenseLuClient + WFilteredEnforce mass interior defect; InteriorError::Enforce explicitly refused)",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "alg_res": (yf[1] - (yf[0]*yf[0] + 0.5)).abs(),
            "accepted_steps": sol.stats.accepted_steps,
            "interior_enforce_refusal": enforce_ref,
        }));
    }

    // 13) f218d5343be7: mass_index1 rem=['M05', 'M11', 'M22']
    {
        let opts_wf = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-11),
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            ..Default::default()
        };
        let (sol, fallback) = VigilODE::solve_mass(&p_dae, (0.0, 1.0), &y0_d, &opts_wf)?;
        assert_eq!(sol.status, Status::Success);
        assert!(fallback.is_none());
        let yf = sol.final_state().unwrap();
        results.push(json!({
            "mask_id": "f218d5343be783f2a7cae2d3c315be33571c3e5a5bdfdb0e52e80d848f45c417",
            "family": "mass_index1",
            "removable": ["M05", "M11", "M22"],
            "final_status": "NATIVE_TESTED",
            "consumer": "vigilode::VigilODE::solve_mass_fast_or_fallback(M22 router -> M05 MassDenseLuClient + WFilteredEnforce mass interior defect, 0 fallback)",
            "end_err": max_abs_diff(yf, &y_ex_d),
            "alg_res": (yf[1] - (yf[0]*yf[0] + 0.5)).abs(),
            "accepted_steps": sol.stats.accepted_steps,
        }));
    }

    // 14-17) The 4 M05 + M17 masks (with/without M11/M22): solve_mass_fast EXPLICITLY refuses MassFastRefusal::Events;
    // solve_mass_fast_or_fallback delegates away from M05 with 0 MassDenseLuClient invocations (dae_evolution gated on --features polynomial-events).
    let opts_ev = Options {
        rtol: 1e-8,
        atol: Atol::Scalar(1e-11),
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        ..Default::default()
    };
    let ev_refusal_msg = VigilODE::solve_mass_fast(&p_dae_ev, (0.0, 1.0), &y0_d, &opts_ev)
        .err()
        .map(|e| e.to_string())
        .expect("solve_mass_fast must refuse events");
    assert!(ev_refusal_msg.contains("events"));
    let (_sol_fb, fb_reason) = VigilODE::solve_mass(&p_dae_ev, (0.0, 1.0), &y0_d, &opts_ev)?;
    assert!(fb_reason.is_some());

    for (mid, rem) in [
        (
            "2513382398aa500b736e5e312deaffee886861f2cc935e9413aa3c95fee897d0",
            vec!["M05", "M17"],
        ),
        (
            "10f160b58e87a9818dddd487a0f8d85f09f50503e7b86ac312ca6f0c63906186",
            vec!["M05", "M11", "M17"],
        ),
        (
            "1a061598285c463b100d71f01c509d10a587c51bf4b8ddc551d376209c605128",
            vec!["M05", "M17", "M22"],
        ),
        (
            "2ca8fed9e089ed4bb963aeeba1de8012fbd374e04c8395adf219584b0e05325e",
            vec!["M05", "M11", "M17", "M22"],
        ),
    ] {
        results.push(json!({
            "mask_id": mid,
            "family": "mass_index1",
            "removable": rem,
            "final_status": "UNBOUND",
            "unbound_rule": "U13_MASS_FAST_REFUSES_EVENTS",
            "consumer": "none (verified native refusal: MassFastRefusal::Events; fallback delegates away from M05 with 0 MassDenseLuClient calls; dae_evolution requires --features polynomial-events)",
            "native_refusal": ev_refusal_msg,
        }));
    }

    Ok(json!({
        "total_pending_reconciled": results.len(),
        "newly_native_tested": results.iter().filter(|r| r["final_status"] == "NATIVE_TESTED").count(),
        "newly_unbound": results.iter().filter(|r| r["final_status"] == "UNBOUND").count(),
        "records": results,
    }))
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut dra3_out = String::new();
    let mut report_out = String::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dra3-out" => {
                dra3_out = args[i + 1].clone();
                i += 2;
            }
            "--report-out" => {
                report_out = args[i + 1].clone();
                i += 2;
            }
            other => return Err(format!("unknown arg: {other}").into()),
        }
    }
    if dra3_out.is_empty() || report_out.is_empty() {
        return Err("usage: m20_order_probe --dra3-out <jsonl> --report-out <json>".into());
    }

    let dra3_meta = run_dra3_all_27(&dra3_out)?;
    let raw_u_k = run_raw_u_k_invariance()?;
    let rodas5p_g2 = probe_rodas5p_and_g2_a76()?;
    let ros_imex_rdi = probe_ros_imex_and_rdi()?;
    let low_depth = probe_low_depth_row()?;
    let peer = probe_peer_ppsw1_and_ptsw2b()?;
    let h2 = probe_h2_richardson_stiff_witness()?;
    let rev_ev = probe_time_reversal_and_events()?;
    let masks17 = probe_all_17_pending_m20_masks()?;

    let report = json!({
        "schema": "vigilode.rc.dag_exec.m20_native_probe.v1",
        "dra3_meta": dra3_meta,
        "raw_u_k_invariance": raw_u_k,
        "rodas5p_and_g2_a76": rodas5p_g2,
        "ros_imex_and_rdi": ros_imex_rdi,
        "low_depth_row": low_depth,
        "peer_ppsw1_ptsw2b": peer,
        "h2_richardson_stiff_witness": h2,
        "time_reversal_and_events": rev_ev,
        "pending_17_m20_masks": masks17,
    });
    std::fs::write(&report_out, serde_json::to_string_pretty(&report)? + "\n")?;
    println!(
        "{}",
        json!({
            "status": "OK",
            "dra3_rows": dra3_meta["rows_written"],
            "raw_u_k_reg_diff": raw_u_k["regular_nonautonomous_ode"]["max_abs_u_minus_sk"],
            "raw_u_k_dae_diff": raw_u_k["singular_mass_index1_dae"]["max_abs_u_minus_sk"],
            "masks17_native_tested": masks17["newly_native_tested"],
            "masks17_unbound": masks17["newly_unbound"],
            "report_out": report_out,
        })
    );
    Ok(())
}
