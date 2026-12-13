//! M21 Krylov/FRG Grammar Execution Driver (G1=24, G3=96, FrgImexPencilTx=81, FrgCurrentW parity).
//! Zero Cargo locks (compiled via rustc_link.sh). Deterministic work/accuracy/counter/residual checks only.
#![allow(dead_code)]

use rodas5p_core::frg_connection::{
    ChamberDecision, ChamberMarginCertificate, certify_subspace_complement_norms,
    estimate_pencil_contraction_from_vectors,
};
use rodas5p_core::frg_imex_algebra::{ARK4_3_6L2SA_TABLEAU, allocate_transpose_stage_tolerances};
use rodas5p_core::{CoreResult, InitialGuess, LinearMethod, PreconditionerKind, safe_l2};
use rodas5p_integrators::imex_rosenbrock::ImexShiftReuseMode;
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, G3CurrentWConfig, ImexRosenbrockConfig,
    ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear,
    MatrixFreeKrylovImexLinear, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions, StagePreconditioner,
};
use rodas5p_krylov::{GmresConfig, ResidualAccounting};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Counted three-quarters diagonal preconditioner matching `physical.py`:
/// P^{-1}_{2i, 2i} = P^{-1}_{2i+1, 2i+1} = 1 / (z + 0.75*(i+1)).
#[derive(Clone)]
struct ThreeQuartersDiagPc {
    diag: [f64; 12],
    prep_counter: Arc<AtomicU64>,
    apply_counter: Arc<AtomicU64>,
}

impl ThreeQuartersDiagPc {
    fn new(prep_counter: Arc<AtomicU64>, apply_counter: Arc<AtomicU64>) -> Self {
        Self {
            diag: [0.0; 12],
            prep_counter,
            apply_counter,
        }
    }
}

impl StagePreconditioner for ThreeQuartersDiagPc {
    fn dimension(&self) -> usize {
        24
    }
    fn id(&self) -> &'static str {
        "declared-three-quarters-diagonal"
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prep_counter.fetch_add(1, Ordering::Relaxed);
        for (i, v) in self.diag.iter_mut().enumerate() {
            *v = 1.0 / (shift + 0.75 * (i + 1) as f64);
        }
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        self.apply_counter.fetch_add(1, Ordering::Relaxed);
        for (i, z) in x.iter_mut().enumerate() {
            *z *= self.diag[i / 2];
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

fn apply_paired_24(s: f64, x: &[f64], out: &mut [f64]) {
    for i in 0..12 {
        let d = (i + 1) as f64;
        out[2 * i] = -d * x[2 * i] + s * x[2 * i + 1];
        out[2 * i + 1] = -d * x[2 * i + 1];
    }
}

fn exact_paired_24_err(s: f64, clock: &[f64], y_obs: &[Vec<f64>]) -> f64 {
    let mut err = 0.0_f64;
    for (&t, row) in clock.iter().zip(y_obs.iter()) {
        for i in 0..12 {
            let v = (-(i as f64 + 1.0) * t).exp();
            err = err
                .max((row[2 * i] - v * (1.0 + s * t)).abs())
                .max((row[2 * i + 1] - v).abs());
        }
    }
    err
}

#[derive(Clone, Copy)]
enum ModeKind {
    G1Right { restart: usize },
    G1Physical { restart: usize, exact_exit: bool },
    G3 {
        cfg: G3CurrentWConfig,
        with_pc: bool,
        exact_exit: bool,
        restart: usize,
    },
    Frg {
        cfg: FrgCurrentWConfig,
        with_pc: bool,
        exact_exit: bool,
        restart: usize,
    },
}

fn run_paired_24(mode: ModeKind, s: f64) -> CoreResult<Value> {
    let rhs_live = Arc::new(AtomicU64::new(0));
    let jvp_live = Arc::new(AtomicU64::new(0));
    let pc_prep_live = Arc::new(AtomicU64::new(0));
    let pc_apply_live = Arc::new(AtomicU64::new(0));

    let rhs_c = rhs_live.clone();
    let jvp_c = jvp_live.clone();
    let ode = OdeProblem::new(
        "paired_24",
        24,
        Arc::new(move |_, x, out| {
            rhs_c.fetch_add(1, Ordering::Relaxed);
            apply_paired_24(s, x, out);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, out| {
            jvp_c.fetch_add(1, Ordering::Relaxed);
            apply_paired_24(s, v, out);
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;

    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;
    match mode {
        ModeKind::G1Right { restart }
        | ModeKind::G1Physical { restart, .. }
        | ModeKind::G3 { restart, .. }
        | ModeKind::Frg { restart, .. } => {
            lin.restart = restart;
        }
    }

    let mut w = Rodas5pMfFastWorkspace::new(&ode, &lin)?;
    w.set_gmres_into(true);
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
    w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    w.set_stage_solve_records(true);

    match mode {
        ModeKind::G1Right { .. } => {
            w.set_stage_preconditioner(Some(Box::new(ThreeQuartersDiagPc::new(
                pc_prep_live.clone(),
                pc_apply_live.clone(),
            ))))?;
            w.set_physical_krylov(None)?;
        }
        ModeKind::G1Physical {
            restart,
            exact_exit,
        } => {
            w.set_stage_preconditioner(Some(Box::new(ThreeQuartersDiagPc::new(
                pc_prep_live.clone(),
                pc_apply_live.clone(),
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit,
                restart_cap: Some(restart),
            }))?;
        }
        ModeKind::G3 {
            cfg,
            with_pc,
            exact_exit,
            ..
        } => {
            if with_pc {
                w.set_stage_preconditioner(Some(Box::new(ThreeQuartersDiagPc::new(
                    pc_prep_live.clone(),
                    pc_apply_live.clone(),
                ))))?;
                w.set_physical_krylov(Some(PhysicalKrylovConfig {
                    exact_exit,
                    restart_cap: None,
                }))?;
            }
            w.set_g3_current_w(Some(cfg))?;
        }
        ModeKind::Frg {
            cfg,
            with_pc,
            exact_exit,
            ..
        } => {
            if with_pc {
                w.set_stage_preconditioner(Some(Box::new(ThreeQuartersDiagPc::new(
                    pc_prep_live.clone(),
                    pc_apply_live.clone(),
                ))))?;
                w.set_physical_krylov(Some(PhysicalKrylovConfig {
                    exact_exit,
                    restart_cap: None,
                }))?;
            }
            w.set_frg_current_w(Some(cfg))?;
        }
    }

    let opt = AdaptiveStepConfig {
        atol: 1e-8,
        rtol: 1e-6,
        initial_step: 1e-3,
        max_attempts: 256,
        ..Default::default()
    };
    let clock: Vec<f64> = (0..=4).map(|k| k as f64 / 16.0).collect();
    let sched = OutputSchedule::new(clock.clone())?;

    let mut prev_jvp = 0u64;
    let mut prev_rhs = 0u64;
    let mut prev_pc = 0u64;
    let mut fail_jvp = 0u64;
    let mut fail_rhs = 0u64;
    let mut fail_pc = 0u64;
    let mut rejected_obs = 0u64;

    let mut observer = |_t_old: f64,
                        _y_old: &[f64],
                        _h: f64,
                        err_opt: Option<f64>,
                        _ws: &Rodas5pMfFastWorkspace| {
        let cur_jvp = jvp_live.load(Ordering::Relaxed);
        let cur_rhs = rhs_live.load(Ordering::Relaxed);
        let cur_pc = pc_apply_live.load(Ordering::Relaxed);
        let accepted = err_opt.is_some_and(|e| e <= 1.0);
        if !accepted {
            rejected_obs += 1;
            fail_jvp += cur_jvp.saturating_sub(prev_jvp);
            fail_rhs += cur_rhs.saturating_sub(prev_rhs);
            fail_pc += cur_pc.saturating_sub(prev_pc);
        }
        prev_jvp = cur_jvp;
        prev_rhs = cur_rhs;
        prev_pc = cur_pc;
    };

    let (r, ..) = w.integrate_observed_with_observer(&ode, (0.0, 0.25), &[1.0; 24], &opt, &sched, &mut observer)?;
    let obs = &r.observed;
    let ok = obs.success
        && obs.t == clock
        && obs.y.len() == clock.len()
        && obs
            .y
            .iter()
            .all(|z| z.len() == 24 && z.iter().all(|x| x.is_finite()));
    let peak = if ok {
        Some(exact_paired_24_err(s, &clock, &obs.y))
    } else {
        None
    };

    let c = &obs.counters;
    let g3_stats = w.g3_current_w_statistics();
    let phys_stats = w.physical_krylov_statistics();
    let pc_work = w.stage_preconditioner_work();
    let policy_stats = w.stage_solve_policy_statistics();

    let mut max_true_rel_resid = 0.0_f64;
    let mut max_true_abs_resid = 0.0_f64;
    let mut max_resid_over_thresh = 0.0_f64;
    let mut total_restarts = 0u64;
    let mut total_cycles = 0u64;
    let mut total_stage_records = 0usize;
    if let Some(recs) = w.stage_solve_records() {
        total_stage_records = recs.len();
        for rec in recs {
            let rel = if rec.right_norm > 0.0 {
                rec.residual_norm / rec.right_norm
            } else {
                rec.residual_norm
            };
            max_true_rel_resid = max_true_rel_resid.max(rel);
            max_true_abs_resid = max_true_abs_resid.max(rec.residual_norm);
            if rec.threshold > 0.0 {
                max_resid_over_thresh = max_resid_over_thresh.max(rec.residual_norm / rec.threshold);
            }
            total_cycles += rec.cycles;
            if rec.cycles > 1 {
                total_restarts += rec.cycles - 1;
            }
        }
    }

    let projection_hits = g3_stats.projection_exact_exits + g3_stats.projection_warm_starts;
    let bits: Vec<u64> = obs.y.iter().flatten().map(|v| v.to_bits()).collect();

    Ok(json!({
        "ok": ok,
        "peak": peak,
        "msg": obs.message,
        "attempts": r.attempts,
        "accepted": r.accepted_steps,
        "rejected": r.rejected_steps,
        "jvp_calls": c.jvp_calls,
        "rhs_calls": c.rhs_calls,
        "preconditioner_calls": pc_work.applications,
        "preconditioner_preparations": pc_work.preparations,
        "poly_steps": g3_stats.poly_steps,
        "poly_exits": g3_stats.poly_exits,
        "projection_checks": g3_stats.projection_checks,
        "projection_hits": projection_hits,
        "projection_exact_exits": g3_stats.projection_exact_exits,
        "projection_warm_starts": g3_stats.projection_warm_starts,
        "projection_skips": g3_stats.projection_skips,
        "projection_rejected": g3_stats.projection_rejected,
        "basis_inserts": g3_stats.basis_inserts,
        "physical_stats": phys_stats,
        "policy_stats": policy_stats,
        "stage_records": total_stage_records,
        "cycles": total_cycles,
        "restarts": total_restarts,
        "true_physical_residual_max_rel": max_true_rel_resid,
        "true_physical_residual_max_abs": max_true_abs_resid,
        "true_residual_over_threshold_max": max_resid_over_thresh,
        "rejected_attempts": r.rejected_steps,
        "failure_cost": {
            "rejected_observed": rejected_obs,
            "jvp_calls": fail_jvp,
            "rhs_calls": fail_rhs,
            "pc_calls": fail_pc,
        },
        "bits_sha_head": format!("{:016x}{:016x}", bits.first().copied().unwrap_or(0), bits.last().copied().unwrap_or(0)),
        "bits": bits,
    }))
}

/// Evaluate one FrgImexPencilTx parameter recipe natively across 3 pencil-defect regimes
/// (low theta ~ 0.12, boundary theta ~ 0.39, high theta ~ 0.68) on a 24D stiff IMEX system
/// using the actual `ARK4_3_6L2SA_TABLEAU`, `allocate_transpose_stage_tolerances`,
/// `estimate_pencil_contraction_from_vectors`, `ChamberMarginCertificate::classify`,
/// `certify_subspace_complement_norms`, and `ImexRosenbrockWorkspace` + `MatrixFreeKrylovImexLinear`.
fn run_frg_imex_pencil_tx(params: &Value) -> CoreResult<Value> {
    let chamber_margin = params["chamber_margin"].as_f64().unwrap();
    let theta_safe_max = params["theta_safe_max"].as_f64().unwrap();
    let kappa_bound = params["kappa_bound"].as_f64().unwrap();
    let complement_guard = params["complement_guard"].as_bool().unwrap();
    let abstain_to_safe = params["abstain_to_safe_on_boundary"].as_bool().unwrap();
    let total_stage_budget = params["total_stage_budget"].as_f64().unwrap();

    // 1. Exact backward transpose stage tolerance allocation on ARK4(3)6L[2]SA.
    let tab = &ARK4_3_6L2SA_TABLEAU;
    let mut beta = [[0.0_f64; 6]; 6];
    let mut b_err = [0.0_f64; 6];
    for i in 0..6 {
        b_err[i] = tab.b[i] - tab.b_hat[i];
        for j in 0..i {
            beta[i][j] = tab.a_imp[i][j].abs();
        }
    }
    let cost_slope = [1.0_f64; 6];
    let sens = allocate_transpose_stage_tolerances(
        &beta,
        &tab.b,
        &b_err,
        kappa_bound,
        &cost_slope,
        total_stage_budget,
        1.0e-12,
        1.0e-1,
    )?;

    // 2. Evaluate all 3 pencil-defect regimes on 24D noncommuting stiff IMEX problem:
    //    y' = L y + N(y),  L = diag(-d_i) + c_off * upper_bidiag,  N(y)_i = -0.15 * y_i^2 / (1 + y_i^2) + 0.05 * y_{(i+1)%24}
    //    Pencil D_0 = I - shift * diag(-d_i); defect delta = D_0^{-1} (D - D_0) v.
    let n = 24usize;
    let h_probe = 0.025_f64;
    let shift = h_probe * tab.gamma;
    let mut probe_v = vec![0.0_f64; n];
    for (k, v) in probe_v.iter_mut().enumerate() {
        *v = (0.37 * (k as f64) + 0.11).cos();
    }

    // Three coupling strengths calibrated so outward theta_hi spans:
    //   low (~0.12), boundary (~0.39), high (~0.68).
    let regimes: [(&str, f64); 3] = [
        ("low_defect", 20.0),
        ("boundary_defect", 66.0),
        ("high_defect", 118.0),
    ];

    let mut regime_rows = Vec::new();
    let mut total_jvp = 0u64;
    let mut total_lin_solves = 0u64;
    let mut total_lin_iters = 0u64;
    let mut total_rejected = 0usize;
    let mut max_true_rel_resid = 0.0_f64;
    let mut all_ok = true;

    // Derive linear_rtol_factor directly from the allocated minimum implicit-stage transpose budget eta[1..6].
    let min_imp_eta = sens.eta[1..6]
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    let lin_rtol_factor = (min_imp_eta * 0.25).clamp(1.0e-5, 0.05);

    for (rname, off_diag) in regimes {
        // Compute pencil contraction defect u = D_0^{-1} (D - D_0) v, where D = I - shift * L, D_0 = I - shift * diag(L).
        // (D - D_0) v = -shift * L_off v.
        let mut defect_u = vec![0.0_f64; n];
        for i in 0..n {
            let d_i = 2.0 + 4.0 * (i as f64);
            let d0_i = 1.0 + shift * d_i;
            let off_v = if i + 1 < n { off_diag * probe_v[i + 1] } else { 0.0 };
            defect_u[i] = (-shift * off_v) / d0_i;
        }
        let pencil_rep = estimate_pencil_contraction_from_vectors(&probe_v, &defect_u)
            .map_err(|_| rodas5p_core::CoreError::LinearSolve("pencil contraction failed".into()))?;
        let cert = ChamberMarginCertificate::classify(
            pencil_rep.theta_hi,
            theta_safe_max,
            chamber_margin,
        )
        .map_err(|_| rodas5p_core::CoreError::InvalidInput("chamber classify failed".into()))?;

        // Complement guard verification on a test stage RHS with rank-1 parallel projection.
        let mut parallel_wx = vec![0.0_f64; n];
        let mut complement_r = vec![0.0_f64; n];
        for i in 0..n {
            let d_i = 2.0 + 4.0 * (i as f64);
            let off_v = if i + 1 < n { off_diag * probe_v[i + 1] } else { 0.0 };
            parallel_wx[i] = (1.0 + shift * d_i) * probe_v[i] - shift * off_v;
            complement_r[i] = probe_v[i] - parallel_wx[i];
        }
        let comp_rep = if complement_guard {
            let rep = certify_subspace_complement_norms(&probe_v, &parallel_wx, &complement_r)
                .map_err(|_| {
                    rodas5p_core::CoreError::LinearSolve("complement certification failed".into())
                })?;
            Some(json!({
                "parallel_norm_hi": rep.parallel_norm_hi,
                "complement_norm_hi": rep.complement_norm_hi,
                "rhs_norm_lo": rep.rhs_norm_lo,
            }))
        } else {
            None
        };

        // Route decision obeying abstain_to_safe_on_boundary.
        let selected_route = match cert.decision {
            ChamberDecision::CertifiedFast => "imex_krylov_transport_reuse",
            ChamberDecision::BoundaryAbstainToSafe => {
                if abstain_to_safe {
                    "imex_krylov_safe_refresh"
                } else {
                    "imex_krylov_transport_reuse"
                }
            }
            ChamberDecision::RefuseFast => "imex_krylov_safe_no_shift_reuse",
        };

        // Native IMEX integration using MatrixFreeKrylovImexLinear + ImexRosenbrockWorkspace.
        let apply_l = Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let d_i = 2.0 + 4.0 * (i as f64);
                let off = if i + 1 < n { off_diag * x[i + 1] } else { 0.0 };
                out[i] = -d_i * x[i] + off;
            }
            Ok(())
        });

        let gmres_cfg = GmresConfig {
            restart: 24,
            max_arnoldi: 96,
            rtol: (min_imp_eta * 0.1).clamp(1.0e-11, 1.0e-7),
            atol: 1.0e-12,
        };
        let mut lin_mf = MatrixFreeKrylovImexLinear::new(n, true, apply_l.clone(), gmres_cfg)?;
        lin_mf = match selected_route {
            "imex_krylov_transport_reuse" => {
                lin_mf.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)?
            }
            "imex_krylov_safe_refresh" => {
                lin_mf.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Refresh)?
            }
            _ => lin_mf,
        };

        let prob = ImexSplitProblem::new(
            format!("imex_pencil_{rname}"),
            n,
            true,
            Arc::new(move |_t, y, out| {
                for i in 0..n {
                    let yi = y[i];
                    out[i] = -0.15 * (yi * yi) / (1.0 + yi * yi) + 0.05 * y[(i + 1) % n];
                }
                Ok(())
            }),
        )?;

        let mut ws = ImexRosenbrockWorkspace::new(n)?;
        let opt = AdaptiveStepConfig {
            atol: 1.0e-8,
            rtol: 1.0e-6,
            initial_step: 0.01,
            max_attempts: 256,
            ..Default::default()
        };
        let sched = OutputSchedule::new(vec![0.0, 0.125, 0.25])?;
        let imex_cfg = ImexRosenbrockConfig {
            linear_rtol_factor: lin_rtol_factor,
            enable_ros_defect_sweep: false,
        };
        let y0 = vec![1.0_f64; n];
        let res = ws.integrate_observed(&prob, &mut lin_mf, (0.0, 0.25), &y0, &opt, &sched, &imex_cfg)?;

        // Independently verify true physical linear system residual on final shift:
        // Solve (I - shift * L) u = b and check ||(I - shift * L) u - b||_2 / ||b||_2.
        let mut check_ctrs = rodas5p_core::WorkCounters::default();
        lin_mf.prepare_shifted(0.25, shift, &mut check_ctrs)?;
        let mut u_chk = vec![0.0_f64; n];
        let mut lu_chk = vec![0.0_f64; n];
        lin_mf.solve_shifted_into(&probe_v, &mut u_chk, 1.0e-11, &mut check_ctrs)?;
        apply_l(0.25, &u_chk, &mut lu_chk)?;
        let mut resid_vec = vec![0.0_f64; n];
        for i in 0..n {
            resid_vec[i] = probe_v[i] - (u_chk[i] - shift * lu_chk[i]);
        }
        let true_rel_resid = safe_l2(&resid_vec) / safe_l2(&probe_v).max(f64::MIN_POSITIVE);
        max_true_rel_resid = max_true_rel_resid.max(true_rel_resid);

        let c = &res.observed.counters;
        let ok = res.observed.success
            && res.observed.y.last().is_some_and(|v| v.iter().all(|x| x.is_finite()))
            && true_rel_resid <= 1.0e-9;
        all_ok &= ok;
        total_jvp += c.jvp_calls;
        total_lin_solves += c.linear_solves;
        total_lin_iters += c.linear_iterations;
        total_rejected += res.rejected_steps;

        regime_rows.push(json!({
            "regime": rname,
            "off_diag": off_diag,
            "theta_lo": pencil_rep.theta_lo,
            "theta_hi": pencil_rep.theta_hi,
            "chamber_decision": cert.decision,
            "margin_signed": cert.margin_signed,
            "selected_route": selected_route,
            "complement_cert": comp_rep,
            "ok": ok,
            "accepted_steps": res.accepted_steps,
            "rejected_steps": res.rejected_steps,
            "jvp_calls": c.jvp_calls,
            "rhs_calls": c.rhs_calls,
            "linear_solves": c.linear_solves,
            "linear_iterations": c.linear_iterations,
            "shift_reuse_stats": lin_mf.shift_reuse_stats(),
            "true_physical_residual_rel": true_rel_resid,
            "y_end_norm": safe_l2(res.observed.y.last().unwrap()),
        }));
    }

    Ok(json!({
        "ok": all_ok,
        "eta_stages": sens.eta,
        "omega_stages": sens.omega,
        "linear_rtol_factor": lin_rtol_factor,
        "total_jvp_calls": total_jvp,
        "total_linear_solves": total_lin_solves,
        "total_linear_iterations": total_lin_iters,
        "total_rejected_steps": total_rejected,
        "max_true_physical_residual_rel": max_true_rel_resid,
        "regimes": regime_rows,
    }))
}

fn main() -> CoreResult<()> {
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))?;
        if line.trim().is_empty() {
            continue;
        }
        let job: Value = serde_json::from_str(&line)
            .map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))?;
        let kind = job["kind"].as_str().unwrap_or("");
        let id = job["recipe_id"].as_str().unwrap_or("");
        let out = match kind {
            "g1_right" => {
                let restart = job["restart"].as_u64().unwrap() as usize;
                let s0 = run_paired_24(ModeKind::G1Right { restart }, 0.0)?;
                let s16 = run_paired_24(ModeKind::G1Right { restart }, 16.0)?;
                json!({"recipe_id": id, "kind": kind, "s0": s0, "s16": s16})
            }
            "g1_physical" => {
                let restart = job["restart"].as_u64().unwrap() as usize;
                let exact_exit = job["exact_exit"].as_bool().unwrap();
                let s0 = run_paired_24(ModeKind::G1Physical { restart, exact_exit }, 0.0)?;
                let s16 = run_paired_24(ModeKind::G1Physical { restart, exact_exit }, 16.0)?;
                json!({"recipe_id": id, "kind": kind, "s0": s0, "s16": s16})
            }
            "g3_native" => {
                let p = &job["params"];
                let cfg = G3CurrentWConfig {
                    projection_dim: p["projection_dim"].as_u64().unwrap() as usize,
                    poly_degree: p["poly_degree"].as_u64().unwrap() as usize,
                    ..G3CurrentWConfig::default()
                };
                let restart = job["restart"].as_u64().unwrap_or(40) as usize;
                let unpc_s0 = run_paired_24(
                    ModeKind::G3 {
                        cfg,
                        with_pc: false,
                        exact_exit: false,
                        restart,
                    },
                    0.0,
                )?;
                let unpc_s16 = run_paired_24(
                    ModeKind::G3 {
                        cfg,
                        with_pc: false,
                        exact_exit: false,
                        restart,
                    },
                    16.0,
                )?;
                let pc_s0 = run_paired_24(
                    ModeKind::G3 {
                        cfg,
                        with_pc: true,
                        exact_exit: true,
                        restart: 16,
                    },
                    0.0,
                )?;
                let pc_s16 = run_paired_24(
                    ModeKind::G3 {
                        cfg,
                        with_pc: true,
                        exact_exit: true,
                        restart: 16,
                    },
                    16.0,
                )?;
                json!({
                    "recipe_id": id,
                    "kind": kind,
                    "unpc_s0": unpc_s0,
                    "unpc_s16": unpc_s16,
                    "pc_exact_s0": pc_s0,
                    "pc_exact_s16": pc_s16,
                })
            }
            "frg_imex_pencil_tx" => {
                let res = run_frg_imex_pencil_tx(&job["params"])?;
                json!({"recipe_id": id, "kind": kind, "result": res})
            }
            "frg_parity" => {
                let p = &job["params"];
                let cfg = if job["is_default"].as_bool().unwrap_or(false) {
                    FrgCurrentWConfig::default()
                } else {
                    FrgCurrentWConfig {
                        projection_dim: p["projection_dim"].as_u64().unwrap() as usize,
                        min_projection_cosine: p["min_projection_cosine"].as_f64().unwrap(),
                        max_basis_amplification: p["max_basis_amplification"].as_f64().unwrap(),
                        transpose_adaptive_tol: p["transpose_adaptive_tol"].as_bool().unwrap(),
                        stage_safety: p["stage_safety"].as_f64().unwrap(),
                        poly_degree: p["poly_degree"].as_u64().unwrap() as usize,
                        contraction_gate: p["contraction_gate"].as_f64().unwrap(),
                    }
                };
                let with_pc = job["with_pc"].as_bool().unwrap_or(true);
                let exact_exit = job["exact_exit"].as_bool().unwrap_or(true);
                let restart = job["restart"].as_u64().unwrap_or(16) as usize;
                let s0 = run_paired_24(
                    ModeKind::Frg {
                        cfg,
                        with_pc,
                        exact_exit,
                        restart,
                    },
                    0.0,
                )?;
                let s16 = run_paired_24(
                    ModeKind::Frg {
                        cfg,
                        with_pc,
                        exact_exit,
                        restart,
                    },
                    16.0,
                )?;
                json!({"recipe_id": id, "kind": kind, "with_pc": with_pc, "exact_exit": exact_exit, "restart": restart, "s0": s0, "s16": s16})
            }
            other => {
                return Err(rodas5p_core::CoreError::InvalidInput(format!(
                    "unknown job kind: {other}"
                )));
            }
        };
        println!("{out}");
    }
    Ok(())
}
