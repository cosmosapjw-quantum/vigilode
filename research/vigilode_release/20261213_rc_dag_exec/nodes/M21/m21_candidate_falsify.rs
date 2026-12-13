//! M21 Full 12-Axis Falsification & PC/JVP Crossover Study of Candidate 002a8c19...
//! Compares Candidate 002a8c19 against ALL 6 mandatory controls across ALL 12 Section 8 axes.
//! Zero wall-clock timing (deterministic accuracy/work/counter/residual/crossover only).
#![allow(dead_code)]

use rodas5p_core::{
    CoreResult, DenseMatrix, InitialGuess, LinearMethod, PreconditionerKind, safe_l2,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastDenseSegments, FrgCurrentWConfig, MfStageSolvePolicy, OdeProblem,
    OutputSchedule, PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions,
    StagePreconditioner, integrate_rodas5p_fast_observed,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// General diagonal 0.75 * diag(J0) StagePreconditioner:
/// P(z)^{-1}_i = 1 / (z - 0.75 * j_diag[i]).
/// Matches exact `three_quarters_diagonal` on paired_24 where j_diag[2i]=j_diag[2i+1]=-(i+1).
#[derive(Clone)]
struct GeneralDiagPc {
    j_diag: Vec<f64>,
    inv_buf: Vec<f64>,
    scale_factor: f64,
    id_str: &'static str,
    prep_counter: Arc<AtomicU64>,
    apply_counter: Arc<AtomicU64>,
}

impl GeneralDiagPc {
    fn three_quarters(
        j_diag: Vec<f64>,
        prep_counter: Arc<AtomicU64>,
        apply_counter: Arc<AtomicU64>,
    ) -> Self {
        let n = j_diag.len();
        Self {
            j_diag,
            inv_buf: vec![1.0; n],
            scale_factor: 0.75,
            id_str: "declared-three-quarters-diagonal",
            prep_counter,
            apply_counter,
        }
    }

    fn custom(
        j_diag: Vec<f64>,
        scale_factor: f64,
        id_str: &'static str,
        prep_counter: Arc<AtomicU64>,
        apply_counter: Arc<AtomicU64>,
    ) -> Self {
        let n = j_diag.len();
        Self {
            j_diag,
            inv_buf: vec![1.0; n],
            scale_factor,
            id_str,
            prep_counter,
            apply_counter,
        }
    }
}

impl StagePreconditioner for GeneralDiagPc {
    fn dimension(&self) -> usize {
        self.j_diag.len()
    }
    fn id(&self) -> &'static str {
        self.id_str
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prep_counter.fetch_add(1, Ordering::Relaxed);
        for (dst, &d) in self.inv_buf.iter_mut().zip(&self.j_diag) {
            let denom = shift - self.scale_factor * d;
            // Guard against accidental sign cancellation on nonlinear positive diagonals.
            *dst = if denom.abs() > 1.0e-6 {
                1.0 / denom
            } else {
                1.0 / shift
            };
        }
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        self.apply_counter.fetch_add(1, Ordering::Relaxed);
        for (xi, &inv) in x.iter_mut().zip(&self.inv_buf) {
            *xi *= inv;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

#[derive(Clone, Copy, Debug)]
enum Arm {
    Candidate002a8c19,
    ProjectionOff,
    PcOff,
    ExactExitOff,
    PolyDegree1,
    FrgDefault,
    ProtectedJfRodas5p,
}

const ALL_ARMS: [Arm; 7] = [
    Arm::Candidate002a8c19,
    Arm::ProjectionOff,
    Arm::PcOff,
    Arm::ExactExitOff,
    Arm::PolyDegree1,
    Arm::FrgDefault,
    Arm::ProtectedJfRodas5p,
];

impl Arm {
    fn name(self) -> &'static str {
        match self {
            Arm::Candidate002a8c19 => "candidate_002a8c19",
            Arm::ProjectionOff => "projection_off",
            Arm::PcOff => "pc_off",
            Arm::ExactExitOff => "exact_exit_off",
            Arm::PolyDegree1 => "poly_degree_1",
            Arm::FrgDefault => "frg_default",
            Arm::ProtectedJfRodas5p => "protected_jf_rodas5p",
        }
    }

    fn uses_pc(self) -> bool {
        !matches!(self, Arm::PcOff | Arm::ProtectedJfRodas5p)
    }
}

fn candidate_cfg() -> FrgCurrentWConfig {
    FrgCurrentWConfig {
        projection_dim: 16,
        min_projection_cosine: 0.1,
        max_basis_amplification: 1000.0,
        transpose_adaptive_tol: false,
        stage_safety: 0.001,
        poly_degree: 4,
        contraction_gate: 0.5,
    }
}

struct RunSummary {
    arm: &'static str,
    ok: bool,
    msg: String,
    peak_err: Option<f64>,
    end_err: Option<f64>,
    attempts: usize,
    accepted: usize,
    rejected: usize,
    state_reuses: usize,
    jvp_calls: u64,
    rhs_calls: u64,
    pc_calls: u64,
    pc_preps: u64,
    poly_steps: u64,
    poly_exits: u64,
    projection_checks: u64,
    projection_hits: u64,
    projection_exact_exits: u64,
    projection_warm_starts: u64,
    projection_skips: u64,
    projection_rejected: u64,
    basis_inserts: u64,
    arnoldi_columns: u64,
    cycles: u64,
    restarts: u64,
    failed_confirmations: u64,
    budget_exhausted_solves: u64,
    max_true_rel_resid: f64,
    max_true_abs_resid: f64,
    max_resid_over_thresh: f64,
    failure_cost_jvp: u64,
    failure_cost_rhs: u64,
    failure_cost_pc: u64,
    stage0_mean_cols: f64,
    stages17_mean_cols: f64,
    stage_records_count: usize,
    workspace_growth_total: u64,
    y_final: Vec<f64>,
    dense_segments: Option<FastDenseSegments>,
}

impl RunSummary {
    fn to_json(&self) -> Value {
        json!({
            "arm": self.arm,
            "ok": self.ok,
            "msg": self.msg,
            "peak_err": self.peak_err,
            "end_err": self.end_err,
            "attempts": self.attempts,
            "accepted_steps": self.accepted,
            "rejected_steps": self.rejected,
            "state_reuses": self.state_reuses,
            "jvp_calls": self.jvp_calls,
            "rhs_calls": self.rhs_calls,
            "preconditioner_calls": self.pc_calls,
            "preconditioner_preparations": self.pc_preps,
            "poly_steps": self.poly_steps,
            "poly_exits": self.poly_exits,
            "projection_checks": self.projection_checks,
            "projection_hits": self.projection_hits,
            "projection_exact_exits": self.projection_exact_exits,
            "projection_warm_starts": self.projection_warm_starts,
            "projection_skips": self.projection_skips,
            "projection_rejected": self.projection_rejected,
            "basis_inserts": self.basis_inserts,
            "arnoldi_columns": self.arnoldi_columns,
            "cycles": self.cycles,
            "restarts": self.restarts,
            "failed_confirmations": self.failed_confirmations,
            "budget_exhausted_solves": self.budget_exhausted_solves,
            "max_true_rel_resid": self.max_true_rel_resid,
            "max_true_abs_resid": self.max_true_abs_resid,
            "max_resid_over_thresh": self.max_resid_over_thresh,
            "failure_cost": {
                "jvp_calls": self.failure_cost_jvp,
                "rhs_calls": self.failure_cost_rhs,
                "pc_calls": self.failure_cost_pc,
                "jvp_fraction": if self.jvp_calls > 0 { self.failure_cost_jvp as f64 / self.jvp_calls as f64 } else { 0.0 },
            },
            "stage0_mean_cols": self.stage0_mean_cols,
            "stages17_mean_cols": self.stages17_mean_cols,
            "stage_records_count": self.stage_records_count,
            "workspace_growth_total": self.workspace_growth_total,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn run_arm_on_ode(
    arm: Arm,
    ode: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    opt: &AdaptiveStepConfig,
    clock: &[f64],
    pc_diag: &[f64],
    pc_scale: f64,
    rhs_live: &Arc<AtomicU64>,
    jvp_live: &Arc<AtomicU64>,
    ref_obs: Option<&[Vec<f64>]>,
    record_dense: bool,
    custom_frg: Option<FrgCurrentWConfig>,
) -> CoreResult<RunSummary> {
    rhs_live.store(0, Ordering::Relaxed);
    jvp_live.store(0, Ordering::Relaxed);
    let pc_prep_live = Arc::new(AtomicU64::new(0));
    let pc_apply_live = Arc::new(AtomicU64::new(0));

    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;

    match arm {
        Arm::ProtectedJfRodas5p => {
            // Exact default protected matrix-free RODAS5P (`RoutingOptions::default().matrix_free`: restart=40, Shipped)
            lin.restart = 40;
        }
        _ => {
            lin.restart = 16;
        }
    }

    let mut w = Rodas5pMfFastWorkspace::new(ode, &lin)?;
    w.set_gmres_into(true);
    w.set_stage_solve_records(true);

    match arm {
        Arm::ProtectedJfRodas5p => {
            w.set_stage_solve_policy(MfStageSolvePolicy::Shipped)?;
        }
        Arm::Candidate002a8c19 => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(GeneralDiagPc::custom(
                pc_diag.to_vec(),
                pc_scale,
                "declared-three-quarters-diagonal",
                pc_prep_live.clone(),
                pc_apply_live.clone(),
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(custom_frg.unwrap_or_else(candidate_cfg)))?;
        }
        Arm::ProjectionOff => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(GeneralDiagPc::custom(
                pc_diag.to_vec(),
                pc_scale,
                "declared-three-quarters-diagonal",
                pc_prep_live.clone(),
                pc_apply_live.clone(),
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            let mut cfg = custom_frg.unwrap_or_else(candidate_cfg);
            cfg.projection_dim = 0;
            w.set_frg_current_w(Some(cfg))?;
        }
        Arm::PcOff => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_frg_current_w(Some(custom_frg.unwrap_or_else(candidate_cfg)))?;
        }
        Arm::ExactExitOff => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(GeneralDiagPc::custom(
                pc_diag.to_vec(),
                pc_scale,
                "declared-three-quarters-diagonal",
                pc_prep_live.clone(),
                pc_apply_live.clone(),
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: false,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(custom_frg.unwrap_or_else(candidate_cfg)))?;
        }
        Arm::PolyDegree1 => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(GeneralDiagPc::custom(
                pc_diag.to_vec(),
                pc_scale,
                "declared-three-quarters-diagonal",
                pc_prep_live.clone(),
                pc_apply_live.clone(),
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            let mut cfg = custom_frg.unwrap_or_else(candidate_cfg);
            cfg.poly_degree = 1;
            w.set_frg_current_w(Some(cfg))?;
        }
        Arm::FrgDefault => {
            w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
            w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            w.set_stage_preconditioner(Some(Box::new(GeneralDiagPc::custom(
                pc_diag.to_vec(),
                pc_scale,
                "declared-three-quarters-diagonal",
                pc_prep_live.clone(),
                pc_apply_live.clone(),
            ))))?;
            w.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(16),
            }))?;
            w.set_frg_current_w(Some(FrgCurrentWConfig::default()))?;
        }
    }

    let n = ode.dimension;
    let sched = OutputSchedule::new(clock.to_vec())?;
    let mut dense_segs = if record_dense {
        Some(FastDenseSegments::new(t_span.0, y0, 32)?)
    } else {
        None
    };
    let mut flat_u = if record_dense {
        vec![0.0_f64; 8 * n]
    } else {
        Vec::new()
    };

    let mut prev_jvp = 0u64;
    let mut prev_rhs = 0u64;
    let mut prev_pc = 0u64;
    let mut fail_jvp = 0u64;
    let mut fail_rhs = 0u64;
    let mut fail_pc = 0u64;

    let mut observer = |t_old: f64,
                        _y_old: &[f64],
                        trial_h: f64,
                        err_opt: Option<f64>,
                        ws: &Rodas5pMfFastWorkspace| {
        let cur_jvp = jvp_live.load(Ordering::Relaxed);
        let cur_rhs = rhs_live.load(Ordering::Relaxed);
        let cur_pc = pc_apply_live.load(Ordering::Relaxed);
        let accepted = err_opt.is_some_and(|e| e <= 1.0);
        if accepted {
            if let Some(segs) = dense_segs.as_mut() {
                for j in 0..8 {
                    flat_u[j * n..(j + 1) * n].copy_from_slice(ws.stage(j));
                }
                let _ = segs.push_step(t_old + trial_h, ws.y_new(), &flat_u);
            }
        } else {
            fail_jvp += cur_jvp.saturating_sub(prev_jvp);
            fail_rhs += cur_rhs.saturating_sub(prev_rhs);
            fail_pc += cur_pc.saturating_sub(prev_pc);
        }
        prev_jvp = cur_jvp;
        prev_rhs = cur_rhs;
        prev_pc = cur_pc;
    };

    let (r, ..) = w.integrate_observed_with_observer(ode, t_span, y0, opt, &sched, &mut observer)?;
    let obs = &r.observed;
    let ok = obs.success
        && obs.t.len() == clock.len()
        && obs
            .y
            .iter()
            .all(|row| row.len() == n && row.iter().all(|v| v.is_finite()));

    let (peak_err, end_err) = if ok {
        if let Some(refs) = ref_obs {
            let mut pk = 0.0_f64;
            for (row, rrow) in obs.y.iter().zip(refs.iter()) {
                for (&a, &b) in row.iter().zip(rrow.iter()) {
                    pk = pk.max((a - b).abs());
                }
            }
            let mut ee = 0.0_f64;
            if let (Some(a_end), Some(b_end)) = (obs.y.last(), refs.last()) {
                for (&a, &b) in a_end.iter().zip(b_end.iter()) {
                    ee = ee.max((a - b).abs());
                }
            }
            (Some(pk), Some(ee))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let c = &obs.counters;
    let g3 = w.g3_current_w_statistics();
    let pc_work = w.stage_preconditioner_work();
    let policy = w.stage_solve_policy_statistics();
    let growth = w.krylov_workspace_growth();
    let growth_total = growth.gmres_growth
        + growth.least_squares_growth
        + growth.lgmres_into_inner_growth
        + growth.lgmres_into_snapshot_growth
        + growth.lgmres_into_pool_growth
        + growth.attempt_snapshot_growth;

    let mut max_rel = 0.0_f64;
    let mut max_abs = 0.0_f64;
    let mut max_ratio = 0.0_f64;
    let mut cycles = 0u64;
    let mut restarts = 0u64;
    let mut s0_cols = 0u64;
    let mut s0_cnt = 0u64;
    let mut s17_cols = 0u64;
    let mut s17_cnt = 0u64;
    let mut rec_cnt = 0usize;

    if let Some(recs) = w.stage_solve_records() {
        rec_cnt = recs.len();
        for rec in recs {
            let rel = if rec.right_norm > 0.0 {
                rec.residual_norm / rec.right_norm
            } else {
                rec.residual_norm
            };
            max_rel = max_rel.max(rel);
            max_abs = max_abs.max(rec.residual_norm);
            if rec.threshold > 0.0 {
                max_ratio = max_ratio.max(rec.residual_norm / rec.threshold);
            }
            cycles += rec.cycles;
            if rec.cycles > 1 {
                restarts += rec.cycles - 1;
            }
            if rec.stage == 0 {
                s0_cols += rec.columns;
                s0_cnt += 1;
            } else {
                s17_cols += rec.columns;
                s17_cnt += 1;
            }
        }
    }

    let y_final = obs.y.last().cloned().unwrap_or_default();

    Ok(RunSummary {
        arm: arm.name(),
        ok,
        msg: obs.message.clone(),
        peak_err,
        end_err,
        attempts: r.attempts,
        accepted: r.accepted_steps,
        rejected: r.rejected_steps,
        state_reuses: r.state_reuses,
        jvp_calls: c.jvp_calls,
        rhs_calls: c.rhs_calls,
        pc_calls: pc_work.applications,
        pc_preps: pc_work.preparations,
        poly_steps: g3.poly_steps,
        poly_exits: g3.poly_exits,
        projection_checks: g3.projection_checks,
        projection_hits: g3.projection_exact_exits + g3.projection_warm_starts,
        projection_exact_exits: g3.projection_exact_exits,
        projection_warm_starts: g3.projection_warm_starts,
        projection_skips: g3.projection_skips,
        projection_rejected: g3.projection_rejected,
        basis_inserts: g3.basis_inserts,
        arnoldi_columns: policy.columns,
        cycles,
        restarts,
        failed_confirmations: policy.failed_confirmations,
        budget_exhausted_solves: policy.budget_exhausted_solves,
        max_true_rel_resid: max_rel,
        max_true_abs_resid: max_abs,
        max_resid_over_thresh: max_ratio,
        failure_cost_jvp: fail_jvp,
        failure_cost_rhs: fail_rhs,
        failure_cost_pc: fail_pc,
        stage0_mean_cols: if s0_cnt > 0 { s0_cols as f64 / s0_cnt as f64 } else { 0.0 },
        stages17_mean_cols: if s17_cnt > 0 { s17_cols as f64 / s17_cnt as f64 } else { 0.0 },
        stage_records_count: rec_cnt,
        workspace_growth_total: growth_total,
        y_final,
        dense_segments: dense_segs,
    })
}

/// Build a dense-Jacobian reference solution with tight RODAS5P direct solver (`rtol=1e-11, atol=1e-13`).
fn dense_reference(
    name: &str,
    n: usize,
    autonomous: bool,
    rhs: Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>,
    jac: Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>,
    ft: Option<Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>>,
    t_span: (f64, f64),
    y0: &[f64],
    clock: &[f64],
) -> CoreResult<Vec<Vec<f64>>> {
    let jac_mat = Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
        let mut buf = vec![0.0_f64; n * n];
        jac(t, y, &mut buf)?;
        DenseMatrix::new(n, n, buf)
    });
    let ode = OdeProblem::new(name, n, rhs, None, Some(jac_mat), None, ft, autonomous, None, None)?;
    let opt = AdaptiveStepConfig {
        atol: 1.0e-13,
        rtol: 1.0e-11,
        initial_step: 1.0e-4,
        max_attempts: 4096,
        ..Default::default()
    };
    let sched = OutputSchedule::new(clock.to_vec())?;
    let r = integrate_rodas5p_fast_observed(&ode, t_span, y0, &opt, &sched)?;
    assert!(r.observed.success, "dense reference failed for {name}: {}", r.observed.message);
    Ok(r.observed.y)
}

/// Helper: run all 7 arms on a linear constant-matrix ODE `y' = A y` (dense A given in row-major).
fn run_linear_matrix_case(
    name: &str,
    n: usize,
    a_row_major: Vec<f64>,
    t_span: (f64, f64),
    y0: &[f64],
    clock: &[f64],
    opt: &AdaptiveStepConfig,
    pc_scale: f64,
    pc_diag_override: Option<Vec<f64>>,
    record_dense: bool,
) -> CoreResult<(Vec<RunSummary>, Vec<Vec<f64>>)> {
    let a = Arc::new(a_row_major);
    let a_r = a.clone();
    let a_j = a.clone();
    let ref_y = dense_reference(
        name,
        n,
        true,
        Arc::new(move |_, x, out| {
            for i in 0..n {
                let mut sum = 0.0;
                let row = &a_r[i * n..(i + 1) * n];
                for j in 0..n {
                    sum += row[j] * x[j];
                }
                out[i] = sum;
            }
            Ok(())
        }),
        Arc::new(move |_, _, jout| {
            jout.copy_from_slice(&a_j);
            Ok(())
        }),
        None,
        t_span,
        y0,
        clock,
    )?;

    let rhs_live = Arc::new(AtomicU64::new(0));
    let jvp_live = Arc::new(AtomicU64::new(0));
    let a1 = a.clone();
    let a2 = a.clone();
    let rc = rhs_live.clone();
    let jc = jvp_live.clone();
    let ode = OdeProblem::new(
        name,
        n,
        Arc::new(move |_, x, out| {
            rc.fetch_add(1, Ordering::Relaxed);
            for i in 0..n {
                let mut sum = 0.0;
                let row = &a1[i * n..(i + 1) * n];
                for j in 0..n {
                    sum += row[j] * x[j];
                }
                out[i] = sum;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, out| {
            jc.fetch_add(1, Ordering::Relaxed);
            for i in 0..n {
                let mut sum = 0.0;
                let row = &a2[i * n..(i + 1) * n];
                for j in 0..n {
                    sum += row[j] * v[j];
                }
                out[i] = sum;
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;

    let pc_diag = pc_diag_override.unwrap_or_else(|| (0..n).map(|i| a[i * n + i]).collect());
    let mut runs = Vec::new();
    for arm in ALL_ARMS {
        runs.push(run_arm_on_ode(
            arm,
            &ode,
            t_span,
            y0,
            opt,
            clock,
            &pc_diag,
            pc_scale,
            &rhs_live,
            &jvp_live,
            Some(&ref_y),
            record_dense,
            None,
        )?);
    }
    Ok((runs, ref_y))
}

fn crossover_alpha(cand_jvp: u64, cand_pc: u64, arm_jvp: u64, arm_pc: u64) -> Value {
    let dj = arm_jvp as i64 - cand_jvp as i64; // positive means candidate saved JVPs
    let dp = cand_pc as i64 - arm_pc as i64; // positive means candidate added PC calls
    let (alpha_star, regime) = if dj > 0 && dp > 0 {
        (Some(dj as f64 / dp as f64), "crossover_cand_wins_if_alpha_lt_star")
    } else if dj >= 0 && dp <= 0 {
        (None, "cand_dominates_all_alpha")
    } else if dj <= 0 && dp >= 0 {
        (None, "arm_dominates_all_alpha")
    } else {
        // dj < 0 && dp < 0 => candidate uses MORE JVP and FEWER PC => cand wins only if alpha > |dj|/|dp|
        (Some((-dj) as f64 / (-dp) as f64), "reverse_crossover_cand_wins_if_alpha_gt_star")
    };
    json!({
        "cand_jvp": cand_jvp,
        "cand_pc": cand_pc,
        "arm_jvp": arm_jvp,
        "arm_pc": arm_pc,
        "delta_jvp_saved_by_cand": dj,
        "delta_pc_added_by_cand": dp,
        "alpha_star": alpha_star,
        "regime": regime,
    })
}

fn main() -> CoreResult<()> {
    let std_opt = AdaptiveStepConfig {
        atol: 1.0e-8,
        rtol: 1.0e-6,
        initial_step: 1.0e-3,
        max_attempts: 512,
        ..Default::default()
    };
    let clock5 = vec![0.0, 0.0625, 0.125, 0.1875, 0.25];

    // =========================================================================
    // AXIS 1: Dimension growth (n = 24, 64, 128, 256)
    // Coupled nonnormal stiff 1D chain of n/2 2x2 blocks + inter-block coupling.
    // =========================================================================
    let mut axis1_dims = Vec::new();
    for n in [24usize, 64, 128, 256] {
        let mut a = vec![0.0_f64; n * n];
        let half = n / 2;
        for b in 0..half {
            let d = 1.0 + 48.0 * (b as f64) / (half.max(1) as f64);
            let i0 = 2 * b;
            let i1 = 2 * b + 1;
            a[i0 * n + i0] = -d;
            a[i0 * n + i1] = 16.0;
            a[i1 * n + i1] = -d;
            if b + 1 < half {
                // inter-block stiff advection/diffusion coupling so Krylov subspace grows with n
                a[i0 * n + (i0 + 2)] = 3.5;
                a[(i0 + 2) * n + i0] = -2.5;
                a[i1 * n + (i1 + 2)] = 1.8;
            }
        }
        let y0 = vec![1.0_f64; n];
        let (runs, _) = run_linear_matrix_case(
            &format!("axis1_dim_{n}"),
            n,
            a,
            (0.0, 0.25),
            &y0,
            &clock5,
            &std_opt,
            0.75,
            None,
            false,
        )?;
        let cand = &runs[0];
        let frg_def = &runs[5];
        let poly1 = &runs[4];
        let proj_off = &runs[1];
        let pc_off = &runs[2];
        let prot = &runs[6];
        axis1_dims.push(json!({
            "n": n,
            "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
            "crossovers": {
                "vs_frg_default": crossover_alpha(cand.jvp_calls, cand.pc_calls, frg_def.jvp_calls, frg_def.pc_calls),
                "vs_poly_degree_1": crossover_alpha(cand.jvp_calls, cand.pc_calls, poly1.jvp_calls, poly1.pc_calls),
                "vs_projection_off": crossover_alpha(cand.jvp_calls, cand.pc_calls, proj_off.jvp_calls, proj_off.pc_calls),
                "vs_pc_off": crossover_alpha(cand.jvp_calls, cand.pc_calls, pc_off.jvp_calls, pc_off.pc_calls),
                "vs_protected_jf": crossover_alpha(cand.jvp_calls, cand.pc_calls, prot.jvp_calls, prot.pc_calls),
            }
        }));
    }

    // =========================================================================
    // AXIS 2: Large nonnormality (Jordan chain + convection-diffusion Toeplitz)
    // =========================================================================
    let axis2 = {
        // 2a: 32x32 Jordan/upper-bidiagonal chain with strong superdiagonal (transient growth)
        let n_j = 32usize;
        let mut a_j = vec![0.0_f64; n_j * n_j];
        for i in 0..n_j {
            a_j[i * n_j + i] = -3.0 - 0.5 * (i as f64);
            if i + 1 < n_j {
                a_j[i * n_j + (i + 1)] = 18.0;
            }
        }
        let y0_j: Vec<f64> = (0..n_j).map(|i| if i + 1 == n_j { 1.0 } else { 0.1 }).collect();
        let (runs_j, _) = run_linear_matrix_case(
            "axis2a_jordan_chain_32",
            n_j,
            a_j,
            (0.0, 0.25),
            &y0_j,
            &clock5,
            &std_opt,
            0.75,
            None,
            false,
        )?;

        // 2b: 64x64 convection-diffusion Toeplitz shift (strong Peclet asymmetry)
        let n_c = 64usize;
        let dx = 1.0 / (n_c as f64);
        let nu = 0.02_f64;
        let vel = 14.0_f64;
        let mut a_c = vec![0.0_f64; n_c * n_c];
        for i in 0..n_c {
            let diff_c = nu / (dx * dx);
            let adv_c = vel / dx;
            a_c[i * n_c + i] = -2.0 * diff_c - adv_c;
            if i > 0 {
                a_c[i * n_c + (i - 1)] = diff_c + adv_c;
            }
            if i + 1 < n_c {
                a_c[i * n_c + (i + 1)] = diff_c;
            }
        }
        let y0_c: Vec<f64> = (0..n_c)
            .map(|i| {
                let x = (i as f64 + 0.5) * dx;
                (-(x - 0.25).powi(2) / 0.01).exp()
            })
            .collect();
        let (runs_c, _) = run_linear_matrix_case(
            "axis2b_convection_diffusion_64",
            n_c,
            a_c,
            (0.0, 0.08),
            &y0_c,
            &[0.0, 0.02, 0.04, 0.06, 0.08],
            &std_opt,
            0.75,
            None,
            false,
        )?;

        json!({
            "jordan_chain_32": {
                "arms": runs_j.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_poly1": crossover_alpha(runs_j[0].jvp_calls, runs_j[0].pc_calls, runs_j[4].jvp_calls, runs_j[4].pc_calls),
                "cand_vs_frg_default": crossover_alpha(runs_j[0].jvp_calls, runs_j[0].pc_calls, runs_j[5].jvp_calls, runs_j[5].pc_calls),
                "cand_vs_protected_jf": crossover_alpha(runs_j[0].jvp_calls, runs_j[0].pc_calls, runs_j[6].jvp_calls, runs_j[6].pc_calls),
            },
            "convection_diffusion_64": {
                "arms": runs_c.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_poly1": crossover_alpha(runs_c[0].jvp_calls, runs_c[0].pc_calls, runs_c[4].jvp_calls, runs_c[4].pc_calls),
                "cand_vs_frg_default": crossover_alpha(runs_c[0].jvp_calls, runs_c[0].pc_calls, runs_c[5].jvp_calls, runs_c[5].pc_calls),
                "cand_vs_protected_jf": crossover_alpha(runs_c[0].jvp_calls, runs_c[0].pc_calls, runs_c[6].jvp_calls, runs_c[6].pc_calls),
            }
        })
    };

    // =========================================================================
    // AXIS 3: Oscillatory stiff dynamics (high +/-i*omega + stiff real decay)
    // =========================================================================
    let axis3 = {
        let n = 32usize;
        let mut a = vec![0.0_f64; n * n];
        // 8 damped high-frequency 2x2 skew oscillators (indices 0..16)
        for k in 0..8 {
            let omega = 40.0 + 35.0 * (k as f64); // 40 .. 285 rad/s
            let damp = -0.3 - 0.2 * (k as f64);
            let i0 = 2 * k;
            let i1 = 2 * k + 1;
            a[i0 * n + i0] = damp;
            a[i0 * n + i1] = omega;
            a[i1 * n + i0] = -omega;
            a[i1 * n + i1] = damp;
        }
        // 16 stiff real modes (indices 16..32) coupled to oscillators
        for k in 0..16 {
            let i = 16 + k;
            a[i * n + i] = -25.0 * (1.25_f64).powi(k as i32); // -25 .. -710
            a[i * n + k] = 3.0;
            a[k * n + i] = -0.4;
        }
        let y0: Vec<f64> = (0..n).map(|i| (0.5 * i as f64).cos()).collect();
        let (runs, _) = run_linear_matrix_case(
            "axis3_oscillatory_stiff_32",
            n,
            a,
            (0.0, 0.20),
            &y0,
            &[0.0, 0.05, 0.10, 0.15, 0.20],
            &std_opt,
            0.75,
            None,
            false,
        )?;
        json!({
            "n": n,
            "omega_range": [40.0, 285.0],
            "stiff_real_range": [-25.0, -710.5],
            "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
            "cand_vs_poly1": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[4].jvp_calls, runs[4].pc_calls),
            "cand_vs_frg_default": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[5].jvp_calls, runs[5].pc_calls),
            "cand_vs_pc_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[2].jvp_calls, runs[2].pc_calls),
            "cand_vs_protected_jf": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[6].jvp_calls, runs[6].pc_calls),
        })
    };

    // =========================================================================
    // AXIS 4: Time-varying operators A(t) (smooth & abrupt)
    // =========================================================================
    let axis4 = {
        let run_tv = |abrupt: bool, tag: &str| -> CoreResult<Value> {
            let n = 32usize;
            let eval_a = move |t: f64| -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
                // Return (diag(t), ddiag_dt(t), off(t), doff_dt(t)) for tridiagonal-ish operator
                let mut d = vec![0.0_f64; n];
                let mut dd = vec![0.0_f64; n];
                let (s_fac, ds_fac, c_fac, dc_fac) = if !abrupt {
                    let w = 8.0 * PI;
                    (
                        1.0 + 0.7 * (w * t).sin(),
                        0.7 * w * (w * t).cos(),
                        12.0 * (6.0 * PI * t).cos(),
                        -72.0 * PI * (6.0 * PI * t).sin(),
                    )
                } else {
                    // Sharp smooth tanh transition at t=0.12 (width=0.01): 10x stiffness jump + coupling flip
                    let u = (t - 0.12) / 0.01;
                    let th = u.tanh();
                    let sech2 = 1.0 - th * th;
                    let step = 0.5 * (1.0 + th);
                    let dstep = 0.5 * sech2 / 0.01;
                    (
                        1.0 + 9.0 * step,
                        9.0 * dstep,
                        14.0 * (1.0 - 2.0 * step),
                        -28.0 * dstep,
                    )
                };
                for i in 0..n {
                    let base = -(2.0 + 4.0 * (i as f64));
                    d[i] = base * s_fac;
                    dd[i] = base * ds_fac;
                }
                (d, dd, vec![c_fac; n], vec![dc_fac; n])
            };

            let y0 = vec![1.0_f64; n];
            let eval_a_r = eval_a;
            let eval_a_j = eval_a;
            let eval_a_ft = eval_a;
            let ref_y = dense_reference(
                tag,
                n,
                false,
                Arc::new(move |t, x, out| {
                    let (d, _, off, _) = eval_a_r(t);
                    for i in 0..n {
                        let up = if i + 1 < n { off[i] * x[i + 1] } else { 0.0 };
                        let dn = if i > 0 { -0.25 * off[i] * x[i - 1] } else { 0.0 };
                        out[i] = d[i] * x[i] + up + dn;
                    }
                    Ok(())
                }),
                Arc::new(move |t, _, jout| {
                    jout.fill(0.0);
                    let (d, _, off, _) = eval_a_j(t);
                    for i in 0..n {
                        jout[i * n + i] = d[i];
                        if i + 1 < n {
                            jout[i * n + (i + 1)] = off[i];
                        }
                        if i > 0 {
                            jout[i * n + (i - 1)] = -0.25 * off[i];
                        }
                    }
                    Ok(())
                }),
                Some(Arc::new(move |t, x, out| {
                    let (_, dd, _, doff) = eval_a_ft(t);
                    for i in 0..n {
                        let up = if i + 1 < n { doff[i] * x[i + 1] } else { 0.0 };
                        let dn = if i > 0 { -0.25 * doff[i] * x[i - 1] } else { 0.0 };
                        out[i] = dd[i] * x[i] + up + dn;
                    }
                    Ok(())
                })),
                (0.0, 0.25),
                &y0,
                &clock5,
            )?;

            let rhs_live = Arc::new(AtomicU64::new(0));
            let jvp_live = Arc::new(AtomicU64::new(0));
            let rc = rhs_live.clone();
            let jc = jvp_live.clone();
            let ode = OdeProblem::new(
                tag,
                n,
                Arc::new(move |t, x, out| {
                    rc.fetch_add(1, Ordering::Relaxed);
                    let (d, _, off, _) = eval_a(t);
                    for i in 0..n {
                        let up = if i + 1 < n { off[i] * x[i + 1] } else { 0.0 };
                        let dn = if i > 0 { -0.25 * off[i] * x[i - 1] } else { 0.0 };
                        out[i] = d[i] * x[i] + up + dn;
                    }
                    Ok(())
                }),
                None,
                None,
                Some(Arc::new(move |t, _, v, out| {
                    jc.fetch_add(1, Ordering::Relaxed);
                    let (d, _, off, _) = eval_a(t);
                    for i in 0..n {
                        let up = if i + 1 < n { off[i] * v[i + 1] } else { 0.0 };
                        let dn = if i > 0 { -0.25 * off[i] * v[i - 1] } else { 0.0 };
                        out[i] = d[i] * v[i] + up + dn;
                    }
                    Ok(())
                })),
                Some(Arc::new(move |t, x, out| {
                    let (_, dd, _, doff) = eval_a(t);
                    for i in 0..n {
                        let up = if i + 1 < n { doff[i] * x[i + 1] } else { 0.0 };
                        let dn = if i > 0 { -0.25 * doff[i] * x[i - 1] } else { 0.0 };
                        out[i] = dd[i] * x[i] + up + dn;
                    }
                    Ok(())
                })),
                false,
                None,
                None,
            )?;

            // Frozen StagePreconditioner built from t=0 diagonal (StagePreconditioner::prepare takes shift only!)
            let (d0, _, _, _) = eval_a(0.0);
            let mut runs = Vec::new();
            for arm in ALL_ARMS {
                runs.push(run_arm_on_ode(
                    arm,
                    &ode,
                    (0.0, 0.25),
                    &y0,
                    &std_opt,
                    &clock5,
                    &d0,
                    0.75,
                    &rhs_live,
                    &jvp_live,
                    Some(&ref_y),
                    false,
                    None,
                )?);
            }
            Ok(json!({
                "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_pc_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[2].jvp_calls, runs[2].pc_calls),
                "cand_vs_frg_default": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[5].jvp_calls, runs[5].pc_calls),
                "cand_vs_poly1": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[4].jvp_calls, runs[4].pc_calls),
            }))
        };
        json!({
            "smooth_time_varying_32": run_tv(false, "axis4a_smooth_tv_32")?,
            "abrupt_time_varying_32": run_tv(true, "axis4b_abrupt_tv_32")?,
        })
    };

    // =========================================================================
    // AXIS 5: Nonlinear Jacobian drift (Brusselator 32D, van der Pol 24D, Robertson 24D)
    // =========================================================================
    let axis5 = {
        // 5a: 16-cell 1D stiff Brusselator (n=32)
        let bruss = {
            let m = 16usize;
            let n = 2 * m;
            let alpha_d = 0.02_f64 * (m as f64) * (m as f64); // ~5.12
            let a_p = 1.0_f64;
            let b_p = 3.0_f64;
            let mut y0 = vec![0.0_f64; n];
            for k in 0..m {
                let x = (k as f64 + 0.5) / (m as f64);
                y0[2 * k] = 1.0 + (2.0 * PI * x).sin();
                y0[2 * k + 1] = 3.0;
            }
            let rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
                for k in 0..m {
                    let u = y[2 * k];
                    let v = y[2 * k + 1];
                    let u_l = y[2 * ((k + m - 1) % m)];
                    let u_r = y[2 * ((k + 1) % m)];
                    let v_l = y[2 * ((k + m - 1) % m) + 1];
                    let v_r = y[2 * ((k + 1) % m) + 1];
                    out[2 * k] = a_p + u * u * v - (b_p + 1.0) * u + alpha_d * (u_l - 2.0 * u + u_r);
                    out[2 * k + 1] = b_p * u - u * u * v + alpha_d * (v_l - 2.0 * v + v_r);
                }
                Ok(())
            });
            let jac_fn = Arc::new(move |_t: f64, y: &[f64], jout: &mut [f64]| {
                jout.fill(0.0);
                for k in 0..m {
                    let u = y[2 * k];
                    let v = y[2 * k + 1];
                    let iu = 2 * k;
                    let iv = 2 * k + 1;
                    let kl = (k + m - 1) % m;
                    let kr = (k + 1) % m;
                    jout[iu * n + iu] = 2.0 * u * v - (b_p + 1.0) - 2.0 * alpha_d;
                    jout[iu * n + iv] = u * u;
                    jout[iu * n + 2 * kl] += alpha_d;
                    jout[iu * n + 2 * kr] += alpha_d;
                    jout[iv * n + iu] = b_p - 2.0 * u * v;
                    jout[iv * n + iv] = -u * u - 2.0 * alpha_d;
                    jout[iv * n + 2 * kl + 1] += alpha_d;
                    jout[iv * n + 2 * kr + 1] += alpha_d;
                }
                Ok(())
            });
            let clock = vec![0.0, 0.5, 1.0, 1.5, 2.0];
            let ref_y = dense_reference(
                "brusselator_32",
                n,
                true,
                rhs_fn.clone(),
                jac_fn,
                None,
                (0.0, 2.0),
                &y0,
                &clock,
            )?;
            let rhs_live = Arc::new(AtomicU64::new(0));
            let jvp_live = Arc::new(AtomicU64::new(0));
            let rc = rhs_live.clone();
            let jc = jvp_live.clone();
            let rf = rhs_fn.clone();
            let ode = OdeProblem::new(
                "brusselator_32",
                n,
                Arc::new(move |t, y, out| {
                    rc.fetch_add(1, Ordering::Relaxed);
                    rf(t, y, out)
                }),
                None,
                None,
                Some(Arc::new(move |_t, y, dv, out| {
                    jc.fetch_add(1, Ordering::Relaxed);
                    for k in 0..m {
                        let u = y[2 * k];
                        let v = y[2 * k + 1];
                        let du = dv[2 * k];
                        let dv_c = dv[2 * k + 1];
                        let du_l = dv[2 * ((k + m - 1) % m)];
                        let du_r = dv[2 * ((k + 1) % m)];
                        let dv_l = dv[2 * ((k + m - 1) % m) + 1];
                        let dv_r = dv[2 * ((k + 1) % m) + 1];
                        out[2 * k] = (2.0 * u * v - (b_p + 1.0)) * du
                            + (u * u) * dv_c
                            + alpha_d * (du_l - 2.0 * du + du_r);
                        out[2 * k + 1] = (b_p - 2.0 * u * v) * du
                            - (u * u) * dv_c
                            + alpha_d * (dv_l - 2.0 * dv_c + dv_r);
                    }
                    Ok(())
                })),
                None,
                true,
                None,
                None,
            )?;
            // Frozen initial diagonal at y0
            let mut pc_diag = vec![0.0_f64; n];
            for k in 0..m {
                let u = y0[2 * k];
                let v = y0[2 * k + 1];
                pc_diag[2 * k] = 2.0 * u * v - (b_p + 1.0) - 2.0 * alpha_d;
                pc_diag[2 * k + 1] = -u * u - 2.0 * alpha_d;
            }
            let mut runs = Vec::new();
            for arm in ALL_ARMS {
                runs.push(run_arm_on_ode(
                    arm,
                    &ode,
                    (0.0, 2.0),
                    &y0,
                    &std_opt,
                    &clock,
                    &pc_diag,
                    0.75,
                    &rhs_live,
                    &jvp_live,
                    Some(&ref_y),
                    false,
                    None,
                )?);
            }
            json!({
                "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_pc_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[2].jvp_calls, runs[2].pc_calls),
                "cand_vs_frg_default": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[5].jvp_calls, runs[5].pc_calls),
            })
        };

        // 5b: 12 coupled stiff van der Pol oscillators (n=24, mu=50.0) across relaxation spike!
        let vdp = {
            let m = 12usize;
            let n = 2 * m;
            let mu = 50.0_f64;
            let eps_c = 0.05_f64;
            let mut y0 = vec![0.0_f64; n];
            for k in 0..m {
                y0[2 * k] = 2.0 - 0.04 * (k as f64);
                y0[2 * k + 1] = -0.66 + 0.02 * (k as f64);
            }
            let rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
                for k in 0..m {
                    let y1 = y[2 * k];
                    let y2 = y[2 * k + 1];
                    let y1_next = y[2 * ((k + 1) % m)];
                    out[2 * k] = y2 + eps_c * (y1_next - y1);
                    out[2 * k + 1] = mu * (1.0 - y1 * y1) * y2 - y1;
                }
                Ok(())
            });
            let jac_fn = Arc::new(move |_t: f64, y: &[f64], jout: &mut [f64]| {
                jout.fill(0.0);
                for k in 0..m {
                    let y1 = y[2 * k];
                    let y2 = y[2 * k + 1];
                    let i1 = 2 * k;
                    let i2 = 2 * k + 1;
                    let kn = (k + 1) % m;
                    jout[i1 * n + i1] = -eps_c;
                    jout[i1 * n + 2 * kn] = eps_c;
                    jout[i1 * n + i2] = 1.0;
                    jout[i2 * n + i1] = -2.0 * mu * y1 * y2 - 1.0;
                    jout[i2 * n + i2] = mu * (1.0 - y1 * y1);
                }
                Ok(())
            });
            let clock = vec![0.0, 0.5, 1.0, 1.5, 2.0];
            let ref_y = dense_reference(
                "vdp_24",
                n,
                true,
                rhs_fn.clone(),
                jac_fn,
                None,
                (0.0, 2.0),
                &y0,
                &clock,
            )?;
            let rhs_live = Arc::new(AtomicU64::new(0));
            let jvp_live = Arc::new(AtomicU64::new(0));
            let rc = rhs_live.clone();
            let jc = jvp_live.clone();
            let rf = rhs_fn.clone();
            let ode = OdeProblem::new(
                "vdp_24",
                n,
                Arc::new(move |t, y, out| {
                    rc.fetch_add(1, Ordering::Relaxed);
                    rf(t, y, out)
                }),
                None,
                None,
                Some(Arc::new(move |_t, y, dv, out| {
                    jc.fetch_add(1, Ordering::Relaxed);
                    for k in 0..m {
                        let y1 = y[2 * k];
                        let y2 = y[2 * k + 1];
                        let d1 = dv[2 * k];
                        let d2 = dv[2 * k + 1];
                        let d1_next = dv[2 * ((k + 1) % m)];
                        out[2 * k] = d2 + eps_c * (d1_next - d1);
                        out[2 * k + 1] =
                            (-2.0 * mu * y1 * y2 - 1.0) * d1 + mu * (1.0 - y1 * y1) * d2;
                    }
                    Ok(())
                })),
                None,
                true,
                None,
                None,
            )?;
            let mut pc_diag = vec![0.0_f64; n];
            for k in 0..m {
                let y1 = y0[2 * k];
                pc_diag[2 * k] = -eps_c;
                pc_diag[2 * k + 1] = mu * (1.0 - y1 * y1);
            }
            let vdp_opt = AdaptiveStepConfig {
                atol: 1.0e-8,
                rtol: 1.0e-6,
                initial_step: 1.0e-3,
                max_attempts: 2048,
                ..Default::default()
            };
            let mut runs = Vec::new();
            for arm in ALL_ARMS {
                runs.push(run_arm_on_ode(
                    arm,
                    &ode,
                    (0.0, 2.0),
                    &y0,
                    &vdp_opt,
                    &clock,
                    &pc_diag,
                    0.75,
                    &rhs_live,
                    &jvp_live,
                    Some(&ref_y),
                    false,
                    None,
                )?);
            }
            json!({
                "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_pc_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[2].jvp_calls, runs[2].pc_calls),
                "cand_vs_frg_default": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[5].jvp_calls, runs[5].pc_calls),
            })
        };

        // 5c: 8 weakly coupled Robertson chemical kinetics triples (n=24, extreme stiffness + nonlinear drift)
        let robertson = {
            let m = 8usize;
            let n = 3 * m;
            let k1 = 0.04_f64;
            let k2 = 1.0e4_f64;
            let k3 = 3.0e7_f64;
            let c_mix = 1.0e-3_f64;
            let mut y0 = vec![0.0_f64; n];
            for b in 0..m {
                y0[3 * b] = 1.0 - 0.01 * (b as f64);
                y0[3 * b + 1] = 1.0e-5 * (b as f64 + 1.0);
                y0[3 * b + 2] = 0.01 * (b as f64);
            }
            let rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
                for b in 0..m {
                    let y1 = y[3 * b];
                    let y2 = y[3 * b + 1];
                    let y3 = y[3 * b + 2];
                    let y1_n = y[3 * ((b + 1) % m)];
                    out[3 * b] = -k1 * y1 + k2 * y2 * y3 + c_mix * (y1_n - y1);
                    out[3 * b + 1] = k1 * y1 - k2 * y2 * y3 - k3 * y2 * y2;
                    out[3 * b + 2] = k3 * y2 * y2;
                }
                Ok(())
            });
            let jac_fn = Arc::new(move |_t: f64, y: &[f64], jout: &mut [f64]| {
                jout.fill(0.0);
                for b in 0..m {
                    let y2 = y[3 * b + 1];
                    let y3 = y[3 * b + 2];
                    let i1 = 3 * b;
                    let i2 = 3 * b + 1;
                    let i3 = 3 * b + 2;
                    let bn = (b + 1) % m;
                    jout[i1 * n + i1] = -k1 - c_mix;
                    jout[i1 * n + 3 * bn] = c_mix;
                    jout[i1 * n + i2] = k2 * y3;
                    jout[i1 * n + i3] = k2 * y2;
                    jout[i2 * n + i1] = k1;
                    jout[i2 * n + i2] = -k2 * y3 - 2.0 * k3 * y2;
                    jout[i2 * n + i3] = -k2 * y2;
                    jout[i3 * n + i2] = 2.0 * k3 * y2;
                }
                Ok(())
            });
            let clock = vec![0.0, 0.01, 0.1, 0.5, 1.0];
            let ref_y = dense_reference(
                "robertson_24",
                n,
                true,
                rhs_fn.clone(),
                jac_fn,
                None,
                (0.0, 1.0),
                &y0,
                &clock,
            )?;
            let rhs_live = Arc::new(AtomicU64::new(0));
            let jvp_live = Arc::new(AtomicU64::new(0));
            let rc = rhs_live.clone();
            let jc = jvp_live.clone();
            let rf = rhs_fn.clone();
            let ode = OdeProblem::new(
                "robertson_24",
                n,
                Arc::new(move |t, y, out| {
                    rc.fetch_add(1, Ordering::Relaxed);
                    rf(t, y, out)
                }),
                None,
                None,
                Some(Arc::new(move |_t, y, dv, out| {
                    jc.fetch_add(1, Ordering::Relaxed);
                    for b in 0..m {
                        let y2 = y[3 * b + 1];
                        let y3 = y[3 * b + 2];
                        let d1 = dv[3 * b];
                        let d2 = dv[3 * b + 1];
                        let d3 = dv[3 * b + 2];
                        let d1_n = dv[3 * ((b + 1) % m)];
                        out[3 * b] = (-k1 - c_mix) * d1 + c_mix * d1_n + k2 * y3 * d2 + k2 * y2 * d3;
                        out[3 * b + 1] = k1 * d1 + (-k2 * y3 - 2.0 * k3 * y2) * d2 - k2 * y2 * d3;
                        out[3 * b + 2] = 2.0 * k3 * y2 * d2;
                    }
                    Ok(())
                })),
                None,
                true,
                None,
                None,
            )?;
            let mut pc_diag = vec![0.0_f64; n];
            for b in 0..m {
                pc_diag[3 * b] = -k1 - c_mix;
                pc_diag[3 * b + 1] = -k2 * y0[3 * b + 2] - 2.0 * k3 * y0[3 * b + 1];
                pc_diag[3 * b + 2] = 0.0;
            }
            let rob_opt = AdaptiveStepConfig {
                atol: 1.0e-10,
                rtol: 1.0e-6,
                initial_step: 1.0e-5,
                max_attempts: 2048,
                ..Default::default()
            };
            let mut runs = Vec::new();
            for arm in ALL_ARMS {
                runs.push(run_arm_on_ode(
                    arm,
                    &ode,
                    (0.0, 1.0),
                    &y0,
                    &rob_opt,
                    &clock,
                    &pc_diag,
                    0.75,
                    &rhs_live,
                    &jvp_live,
                    Some(&ref_y),
                    false,
                    None,
                )?);
            }
            json!({
                "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_pc_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[2].jvp_calls, runs[2].pc_calls),
                "cand_vs_frg_default": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[5].jvp_calls, runs[5].pc_calls),
            })
        };

        json!({
            "brusselator_32": bruss,
            "vanderpol_coupled_24": vdp,
            "robertson_chain_24": robertson,
        })
    };

    // =========================================================================
    // AXIS 6: Expensive preconditioner crossover (analytical alpha* = Delta_JVP/Delta_PC
    //         + poly_degree 1..4 sweep + synthetic weighted cost table for alpha in [0, 8])
    // =========================================================================
    let axis6 = {
        // Run exact paired_24 (s=0, s=16) across all 7 arms AND poly_degree=1,2,3,4
        let make_paired = |s: f64| -> Vec<f64> {
            let n = 24usize;
            let mut a = vec![0.0_f64; n * n];
            for i in 0..12 {
                let d = (i + 1) as f64;
                a[(2 * i) * n + (2 * i)] = -d;
                a[(2 * i) * n + (2 * i + 1)] = s;
                a[(2 * i + 1) * n + (2 * i + 1)] = -d;
            }
            a
        };
        let mut paired_cases = Vec::new();
        for s in [0.0_f64, 16.0] {
            let a = make_paired(s);
            let y0 = vec![1.0_f64; 24];
            let (runs, ref_y) = run_linear_matrix_case(
                &format!("axis6_paired24_s{}", s as i32),
                24,
                a.clone(),
                (0.0, 0.25),
                &y0,
                &clock5,
                &std_opt,
                0.75,
                None,
                false,
            )?;

            // Also sweep poly_degree = 1, 2, 3, 4 on candidate_002a8c19 directly
            let rhs_live = Arc::new(AtomicU64::new(0));
            let jvp_live = Arc::new(AtomicU64::new(0));
            let rc = rhs_live.clone();
            let jc = jvp_live.clone();
            let a_arc = Arc::new(a);
            let a1 = a_arc.clone();
            let a2 = a_arc.clone();
            let ode = OdeProblem::new(
                "axis6_poly_sweep",
                24,
                Arc::new(move |_, x, out| {
                    rc.fetch_add(1, Ordering::Relaxed);
                    for i in 0..24 {
                        let mut sum = 0.0;
                        for j in 0..24 {
                            sum += a1[i * 24 + j] * x[j];
                        }
                        out[i] = sum;
                    }
                    Ok(())
                }),
                None,
                None,
                Some(Arc::new(move |_, _, v, out| {
                    jc.fetch_add(1, Ordering::Relaxed);
                    for i in 0..24 {
                        let mut sum = 0.0;
                        for j in 0..24 {
                            sum += a2[i * 24 + j] * v[j];
                        }
                        out[i] = sum;
                    }
                    Ok(())
                })),
                None,
                true,
                None,
                None,
            )?;
            let pc_diag: Vec<f64> = (0..24).map(|i| a_arc[i * 24 + i]).collect();
            let mut poly_sweep = Vec::new();
            for pd in 1..=4usize {
                let mut cfg = candidate_cfg();
                cfg.poly_degree = pd;
                let r = run_arm_on_ode(
                    Arm::Candidate002a8c19,
                    &ode,
                    (0.0, 0.25),
                    &y0,
                    &std_opt,
                    &clock5,
                    &pc_diag,
                    0.75,
                    &rhs_live,
                    &jvp_live,
                    Some(&ref_y),
                    false,
                    Some(cfg),
                )?;
                poly_sweep.push(json!({
                    "poly_degree": pd,
                    "jvp_calls": r.jvp_calls,
                    "pc_calls": r.pc_calls,
                    "poly_steps": r.poly_steps,
                    "poly_exits": r.poly_exits,
                    "projection_hits": r.projection_hits,
                    "peak_err": r.peak_err,
                }));
            }

            // Compute synthetic operator cost JVP + alpha * PC for alpha in {0, 0.1, 0.25, 0.5, 0.75, 1.0, 2.0, 4.0, 8.0}
            let alphas = [0.0, 0.1, 0.25, 0.5, 0.75, 1.0, 2.0, 4.0, 8.0];
            let cand = &runs[0];
            let mut alpha_table = Vec::new();
            for alpha in alphas {
                let cand_cost = cand.jvp_calls as f64 + alpha * cand.pc_calls as f64;
                let mut ratios = serde_json::Map::new();
                let mut best_arm = cand.arm;
                let mut best_cost = cand_cost;
                for r in &runs {
                    let c = r.jvp_calls as f64 + alpha * r.pc_calls as f64;
                    ratios.insert(r.arm.to_string(), json!(cand_cost / c));
                    if c < best_cost {
                        best_cost = c;
                        best_arm = r.arm;
                    }
                }
                alpha_table.push(json!({
                    "alpha_pc_over_jvp": alpha,
                    "cand_effective_jvp_units": cand_cost,
                    "cand_over_arm_ratio": ratios,
                    "lowest_effective_cost_arm": best_arm,
                }));
            }

            paired_cases.push(json!({
                "s": s,
                "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "poly_degree_sweep_on_candidate": poly_sweep,
                "analytical_crossovers": {
                    "vs_frg_default": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[5].jvp_calls, runs[5].pc_calls),
                    "vs_poly_degree_1": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[4].jvp_calls, runs[4].pc_calls),
                    "vs_projection_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[1].jvp_calls, runs[1].pc_calls),
                    "vs_exact_exit_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[3].jvp_calls, runs[3].pc_calls),
                    "vs_pc_off": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[2].jvp_calls, runs[2].pc_calls),
                    "vs_protected_jf": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[6].jvp_calls, runs[6].pc_calls),
                },
                "alpha_sweep_effective_cost": alpha_table,
            }));
        }
        json!({
            "formula": "C(alpha) = JVP + alpha * PC where alpha = cost(PC)/cost(JVP); candidate beats control iff alpha < alpha* = (JVP_ctrl - JVP_cand) / (PC_cand - PC_ctrl) when both numerator and denominator are positive.",
            "cases": paired_cases,
        })
    };

    // =========================================================================
    // AXIS 7: Variable step & rejected attempts (sharp forcing pulse + aggressive h0)
    // =========================================================================
    let axis7 = {
        let n = 32usize;
        let pulse = |t: f64| -> (f64, f64) {
            let z = (t - 0.12) / 0.006;
            let e = (-z * z).exp();
            let g = 300.0 * e;
            let dg = 300.0 * e * (-2.0 * z / 0.006);
            (g, dg)
        };
        let mut a = vec![0.0_f64; n * n];
        for i in 0..n {
            a[i * n + i] = -(1.5 + 8.0 * (i as f64));
            if i + 1 < n {
                a[i * n + (i + 1)] = 10.0;
            }
        }
        let a_arc = Arc::new(a);
        let a1 = a_arc.clone();
        let a2 = a_arc.clone();
        let y0 = vec![0.5_f64; n];
        let ref_y = dense_reference(
            "axis7_pulse_32",
            n,
            false,
            Arc::new(move |t, x, out| {
                let (g, _) = pulse(t);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a1[i * n + j] * x[j];
                    }
                    out[i] = sum + if i % 4 == 0 { g } else { 0.0 };
                }
                Ok(())
            }),
            Arc::new(move |_, _, jout| {
                jout.copy_from_slice(&a2);
                Ok(())
            }),
            Some(Arc::new(move |t, _, out| {
                let (_, dg) = pulse(t);
                for i in 0..n {
                    out[i] = if i % 4 == 0 { dg } else { 0.0 };
                }
                Ok(())
            })),
            (0.0, 0.25),
            &y0,
            &clock5,
        )?;
        let rhs_live = Arc::new(AtomicU64::new(0));
        let jvp_live = Arc::new(AtomicU64::new(0));
        let rc = rhs_live.clone();
        let jc = jvp_live.clone();
        let a3 = a_arc.clone();
        let a4 = a_arc.clone();
        let ode = OdeProblem::new(
            "axis7_pulse_32",
            n,
            Arc::new(move |t, x, out| {
                rc.fetch_add(1, Ordering::Relaxed);
                let (g, _) = pulse(t);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a3[i * n + j] * x[j];
                    }
                    out[i] = sum + if i % 4 == 0 { g } else { 0.0 };
                }
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, out| {
                jc.fetch_add(1, Ordering::Relaxed);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a4[i * n + j] * v[j];
                    }
                    out[i] = sum;
                }
                Ok(())
            })),
            Some(Arc::new(move |t, _, out| {
                let (_, dg) = pulse(t);
                for i in 0..n {
                    out[i] = if i % 4 == 0 { dg } else { 0.0 };
                }
                Ok(())
            })),
            false,
            None,
            None,
        )?;
        let pc_diag: Vec<f64> = (0..n).map(|i| a_arc[i * n + i]).collect();
        let pulse_opt = AdaptiveStepConfig {
            atol: 1.0e-9,
            rtol: 1.0e-7,
            initial_step: 0.04, // Aggressive initial step + sharp pulse at t=0.12 forces rejections
            max_attempts: 1024,
            ..Default::default()
        };
        let mut runs = Vec::new();
        for arm in ALL_ARMS {
            runs.push(run_arm_on_ode(
                arm,
                &ode,
                (0.0, 0.25),
                &y0,
                &pulse_opt,
                &clock5,
                &pc_diag,
                0.75,
                &rhs_live,
                &jvp_live,
                Some(&ref_y),
                false,
                None,
            )?);
        }
        json!({
            "n": n,
            "pulse_center": 0.12,
            "pulse_width": 0.006,
            "initial_step": 0.04,
            "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
        })
    };

    // =========================================================================
    // AXIS 8: Restart & basis invalidation (high Krylov dim > 16 + workspace reuse across problems)
    // =========================================================================
    let axis8 = {
        let n = 64usize;
        let mut a = vec![0.0_f64; n * n];
        for i in 0..n {
            // Widely spread eigenvalues + strong skew/circulant coupling forcing >16 Arnoldi cols!
            a[i * n + i] = -(1.0 + 12.0 * (i as f64));
            let next = (i + 1) % n;
            let next2 = (i + 7) % n;
            a[i * n + next] += 45.0;
            a[next * n + i] -= 45.0;
            a[i * n + next2] += 18.0;
        }
        let y0: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.73).sin() + 0.5).collect();
        let (runs, _) = run_linear_matrix_case(
            "axis8_restart_stress_64",
            n,
            a.clone(),
            (0.0, 0.15),
            &y0,
            &[0.0, 0.05, 0.10, 0.15],
            &std_opt,
            0.75,
            None,
            false,
        )?;

        // Also explicitly verify workspace basis invalidation across two completely different operators
        // reused on the SAME Rodas5pMfFastWorkspace (must match a fresh workspace bit-for-bit!).
        let make_ode_pair = |scale: f64| -> CoreResult<OdeProblem> {
            OdeProblem::new(
                "invalidation_check",
                24,
                Arc::new(move |_, x, out| {
                    for i in 0..12 {
                        let d = scale * (i + 1) as f64;
                        out[2 * i] = -d * x[2 * i] + 12.0 * x[2 * i + 1];
                        out[2 * i + 1] = -d * x[2 * i + 1];
                    }
                    Ok(())
                }),
                None,
                None,
                Some(Arc::new(move |_, _, v, out| {
                    for i in 0..12 {
                        let d = scale * (i + 1) as f64;
                        out[2 * i] = -d * v[2 * i] + 12.0 * v[2 * i + 1];
                        out[2 * i + 1] = -d * v[2 * i + 1];
                    }
                    Ok(())
                })),
                None,
                true,
                None,
                None,
            )
        };
        let ode_a = make_ode_pair(1.0)?;
        let ode_b = make_ode_pair(5.0)?;
        let mut lin = RoutingOptions::default().matrix_free;
        lin.restart = 16;
        let sched = OutputSchedule::new(clock5.clone())?;
        let y24 = vec![1.0_f64; 24];

        // Fresh workspace on ode_b
        let mut w_fresh = Rodas5pMfFastWorkspace::new(&ode_b, &lin)?;
        w_fresh.set_gmres_into(true);
        w_fresh.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
        w_fresh.set_frg_current_w(Some(candidate_cfg()))?;
        let r_fresh = w_fresh.integrate_observed(&ode_b, (0.0, 0.25), &y24, &std_opt, &sched)?;

        // Reused workspace: integrate ode_a first, then ode_b on same workspace
        let mut w_reuse = Rodas5pMfFastWorkspace::new(&ode_a, &lin)?;
        w_reuse.set_gmres_into(true);
        w_reuse.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
        w_reuse.set_frg_current_w(Some(candidate_cfg()))?;
        let _ = w_reuse.integrate_observed(&ode_a, (0.0, 0.25), &y24, &std_opt, &sched)?;
        let r_reuse = w_reuse.integrate_observed(&ode_b, (0.0, 0.25), &y24, &std_opt, &sched)?;
        let cross_op_bitwise_match = r_fresh
            .observed
            .y
            .iter()
            .flatten()
            .zip(r_reuse.observed.y.iter().flatten())
            .all(|(x, y)| x.to_bits() == y.to_bits());

        // 8b: Hard restart stress (n=64, strong non-diagonal skew + circulant coupling forcing >16 Arnoldi cols per stage!)
        let mut a_hard = vec![0.0_f64; n * n];
        for i in 0..n {
            a_hard[i * n + i] = -(0.5 + 2.0 * (i as f64));
            let p1 = (i + 1) % n;
            let p5 = (i + 5) % n;
            let p13 = (i + 13) % n;
            a_hard[i * n + p1] += 220.0;
            a_hard[p1 * n + i] -= 220.0;
            a_hard[i * n + p5] += 140.0;
            a_hard[p5 * n + i] -= 140.0;
            a_hard[i * n + p13] += 85.0;
        }
        let hard_opt = AdaptiveStepConfig {
            atol: 1.0e-8,
            rtol: 1.0e-6,
            initial_step: 0.02,
            max_attempts: 512,
            ..Default::default()
        };
        let (runs_hard, _) = run_linear_matrix_case(
            "axis8b_restart_hard_64",
            n,
            a_hard,
            (0.0, 0.08),
            &y0,
            &[0.0, 0.04, 0.08],
            &hard_opt,
            0.75,
            None,
            false,
        )?;

        json!({
            "restart_stress_64": {
                "arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_restarts": runs[0].restarts,
                "protected_jf_restarts": runs[6].restarts,
                "cand_vs_protected_jf": crossover_alpha(runs[0].jvp_calls, runs[0].pc_calls, runs[6].jvp_calls, runs[6].pc_calls),
            },
            "restart_stress_hard_64": {
                "arms": runs_hard.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_restarts": runs_hard[0].restarts,
                "protected_jf_restarts": runs_hard[6].restarts,
                "cand_vs_protected_jf": crossover_alpha(runs_hard[0].jvp_calls, runs_hard[0].pc_calls, runs_hard[6].jvp_calls, runs_hard[6].pc_calls),
                "cand_vs_pc_off": crossover_alpha(runs_hard[0].jvp_calls, runs_hard[0].pc_calls, runs_hard[2].jvp_calls, runs_hard[2].pc_calls),
            },
            "cross_operator_basis_invalidation": {
                "fresh_vs_reused_workspace_bitwise_exact": cross_op_bitwise_match,
                "fresh_jvp": r_fresh.observed.counters.jvp_calls,
                "reused_jvp": r_reuse.observed.counters.jvp_calls,
            }
        })
    };

    // =========================================================================
    // AXIS 9: Multiple RHS & true common-W reuse across stages (smooth vs adversarial orthogonal RHS)
    // =========================================================================
    let axis9 = {
        // 9a: Standard multi-stage common-W reuse on 48D stiff chain (stage0 vs stages 1..7 column drop)
        let n = 48usize;
        let mut a = vec![0.0_f64; n * n];
        for i in 0..n {
            a[i * n + i] = -(2.0 + 3.0 * (i as f64));
            if i + 1 < n {
                a[i * n + (i + 1)] = 10.0;
            }
            if i > 0 {
                a[i * n + (i - 1)] = -2.0;
            }
        }
        let y0_smooth = vec![1.0_f64; n];
        let (runs_smooth, _) = run_linear_matrix_case(
            "axis9a_common_w_smooth_48",
            n,
            a.clone(),
            (0.0, 0.25),
            &y0_smooth,
            &clock5,
            &std_opt,
            0.75,
            None,
            false,
        )?;

        // 9b: Adversarial orthogonal nonautonomous forcing (each stage c_i hits an orthogonal Fourier harmonic!)
        let a_arc = Arc::new(a);
        let force = |t: f64, i: usize| -> (f64, f64) {
            let k = (i % 8) + 1;
            let w = 2.0 * PI * (k as f64) * 5.0;
            let val = (w * t + 0.3 * i as f64).sin();
            let dval = w * (w * t + 0.3 * i as f64).cos();
            (val, dval)
        };
        let a1 = a_arc.clone();
        let a2 = a_arc.clone();
        let ref_y = dense_reference(
            "axis9b_orth_rhs_48",
            n,
            false,
            Arc::new(move |t, x, out| {
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a1[i * n + j] * x[j];
                    }
                    out[i] = sum + 25.0 * force(t, i).0;
                }
                Ok(())
            }),
            Arc::new(move |_, _, jout| {
                jout.copy_from_slice(&a2);
                Ok(())
            }),
            Some(Arc::new(move |t, _, out| {
                for i in 0..n {
                    out[i] = 25.0 * force(t, i).1;
                }
                Ok(())
            })),
            (0.0, 0.25),
            &y0_smooth,
            &clock5,
        )?;
        let rhs_live = Arc::new(AtomicU64::new(0));
        let jvp_live = Arc::new(AtomicU64::new(0));
        let rc = rhs_live.clone();
        let jc = jvp_live.clone();
        let a3 = a_arc.clone();
        let a4 = a_arc.clone();
        let ode_orth = OdeProblem::new(
            "axis9b_orth_rhs_48",
            n,
            Arc::new(move |t, x, out| {
                rc.fetch_add(1, Ordering::Relaxed);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a3[i * n + j] * x[j];
                    }
                    out[i] = sum + 25.0 * force(t, i).0;
                }
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, out| {
                jc.fetch_add(1, Ordering::Relaxed);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a4[i * n + j] * v[j];
                    }
                    out[i] = sum;
                }
                Ok(())
            })),
            Some(Arc::new(move |t, _, out| {
                for i in 0..n {
                    out[i] = 25.0 * force(t, i).1;
                }
                Ok(())
            })),
            false,
            None,
            None,
        )?;
        let pc_diag: Vec<f64> = (0..n).map(|i| a_arc[i * n + i]).collect();
        let mut runs_orth = Vec::new();
        for arm in ALL_ARMS {
            runs_orth.push(run_arm_on_ode(
                arm,
                &ode_orth,
                (0.0, 0.25),
                &y0_smooth,
                &std_opt,
                &clock5,
                &pc_diag,
                0.75,
                &rhs_live,
                &jvp_live,
                Some(&ref_y),
                false,
                None,
            )?);
        }
        json!({
            "smooth_common_w_48": {
                "arms": runs_smooth.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_projection_off": crossover_alpha(runs_smooth[0].jvp_calls, runs_smooth[0].pc_calls, runs_smooth[1].jvp_calls, runs_smooth[1].pc_calls),
            },
            "adversarial_orthogonal_rhs_48": {
                "arms": runs_orth.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
                "cand_vs_projection_off": crossover_alpha(runs_orth[0].jvp_calls, runs_orth[0].pc_calls, runs_orth[1].jvp_calls, runs_orth[1].pc_calls),
            }
        })
    };

    // =========================================================================
    // AXIS 10: Dense output, event detection, and trajectory storage path
    // =========================================================================
    let axis10 = {
        let n = 24usize;
        let mut a = vec![0.0_f64; n * n];
        // Pair 0 is exact damped harmonic oscillator: y0' = -0.5 y0 + 10 y1, y1' = -10 y0 - 0.5 y1
        // With y0(0)=1, y1(0)=0: y0(t) = exp(-0.5 t) * cos(10 t). First crossing y0(t)=0 is EXACTLY t* = pi/20!
        a[0] = -0.5;
        a[1] = 10.0;
        a[n] = -10.0;
        a[n + 1] = -0.5;
        for b in 1..12 {
            let d = 2.0 + 8.0 * (b as f64);
            let i0 = 2 * b;
            let i1 = 2 * b + 1;
            a[i0 * n + i0] = -d;
            a[i0 * n + i1] = 12.0;
            a[i1 * n + i1] = -d;
        }
        let mut y0 = vec![1.0_f64; n];
        y0[0] = 1.0;
        y0[1] = 0.0;
        let dense_clock: Vec<f64> = (0..=32).map(|k| 0.25 * (k as f64) / 32.0).collect();
        let (runs, ref_y) = run_linear_matrix_case(
            "axis10_dense_event_24",
            n,
            a,
            (0.0, 0.25),
            &y0,
            &[0.0, 0.25], // Integrate endpoint-only so ALL interior evaluation comes from FastDenseSegments!
            &std_opt,
            0.75,
            None,
            true,
        )?;
        // Also compute exact reference on the 33-point grid
        let t_event_exact = PI / 20.0; // 0.15707963267948966
        let mut arm_rows = Vec::new();
        let mut eval_buf = vec![0.0_f64; n];
        for r in &runs {
            let segs = r.dense_segments.as_ref().expect("dense recorded");
            let mut max_dense_err = 0.0_f64;
            for &tq in &dense_clock {
                segs.evaluate_into(tq, &mut eval_buf)?;
                // Exact pair 0
                let ex0 = (-0.5 * tq).exp() * (10.0 * tq).cos();
                let ex1 = -(-0.5 * tq).exp() * (10.0 * tq).sin();
                max_dense_err = max_dense_err
                    .max((eval_buf[0] - ex0).abs())
                    .max((eval_buf[1] - ex1).abs());
                for b in 1..12 {
                    let d = 2.0 + 8.0 * (b as f64);
                    let v = (-d * tq).exp();
                    max_dense_err = max_dense_err
                        .max((eval_buf[2 * b] - v * (1.0 + 12.0 * tq)).abs())
                        .max((eval_buf[2 * b + 1] - v).abs());
                }
            }
            // Locate event y0(t) == 0 via bisection on FastDenseSegments continuous extension
            let mut lo = 0.10_f64;
            let mut hi = 0.20_f64;
            segs.evaluate_into(lo, &mut eval_buf)?;
            let mut flo = eval_buf[0];
            for _ in 0..64 {
                let mid = 0.5 * (lo + hi);
                segs.evaluate_into(mid, &mut eval_buf)?;
                let fm = eval_buf[0];
                if (flo >= 0.0) == (fm >= 0.0) {
                    lo = mid;
                    flo = fm;
                } else {
                    hi = mid;
                }
            }
            let t_event_found = 0.5 * (lo + hi);
            let event_err = (t_event_found - t_event_exact).abs();
            // Trajectory storage footprint in bytes: (steps+1) states + steps*8 stage vectors + times
            let steps = segs.len();
            let traj_bytes = ((steps + 1) * n + steps * 8 * n + (steps + 1)) * size_of::<f64>();
            let mut row = r.to_json();
            row["dense_interior_max_err"] = json!(max_dense_err);
            row["event_t_exact"] = json!(t_event_exact);
            row["event_t_found"] = json!(t_event_found);
            row["event_time_abs_err"] = json!(event_err);
            row["dense_segments_stored"] = json!(steps);
            row["trajectory_storage_bytes"] = json!(traj_bytes);
            arm_rows.push(row);
        }
        let _ = ref_y;
        json!({
            "n": n,
            "t_event_exact": t_event_exact,
            "interior_eval_points": dense_clock.len(),
            "arms": arm_rows,
        })
    };

    // =========================================================================
    // AXIS 11: Transpose & adjoint (`transpose_adaptive_tol=true` vs `false`,
    //          exact activation of `stage_safety`, and forward-adjoint duality!)
    // =========================================================================
    let axis11 = {
        // 11a: Show exact regime where `stage_safety` ACTIVATES under transpose_adaptive_tol=true!
        // Analytical proof from `frg_stage_threshold` (rodas5p_matrix_free_fast.rs L111-122):
        //   outer_stage_tol = stage_safety * eta_w * ||atol + rtol |y|||_2
        //   eff_rtol        = min(5e-4 * rtol * eta_w, gmres_rtol)
        //   stage_safety tightens the threshold iff outer_stage_tol < eff_rtol * ||rhs||_2.
        // At rtol = 1e-8 (<= 8e-8 so eff_rtol = 5e-4 * rtol * eta_w), both rtol and eta_w cancel,
        // giving exact dimensionless activation condition: ||rhs||_2 / ||y||_2 > 2000 * stage_safety!
        // With stiff eigenvalues up to -1.5e5 and h0 = 2e-3, ||h*gamma*f||/||y|| ~ 75, crossing
        // 2000 * 0.001 = 2, 2000 * 0.005 = 10, and 2000 * 0.02 = 40!
        let n = 32usize;
        let mut a = vec![0.0_f64; n * n];
        for i in 0..n {
            let d = 10.0 * (1.36_f64).powi(i as i32); // 10 .. ~137,000
            a[i * n + i] = -d;
            if i + 1 < n {
                a[i * n + (i + 1)] = 0.25 * d;
            }
        }
        let y0 = vec![1.0_f64; n];
        let a_arc = Arc::new(a);
        let a1 = a_arc.clone();
        let a2 = a_arc.clone();
        let ref_y = dense_reference(
            "axis11_stiff_rhs_32",
            n,
            true,
            Arc::new(move |_, x, out| {
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a1[i * n + j] * x[j];
                    }
                    out[i] = sum;
                }
                Ok(())
            }),
            Arc::new(move |_, _, jout| {
                jout.copy_from_slice(&a2);
                Ok(())
            }),
            None,
            (0.0, 0.05),
            &y0,
            &[0.0, 0.0125, 0.025, 0.0375, 0.05],
        )?;
        let rhs_live = Arc::new(AtomicU64::new(0));
        let jvp_live = Arc::new(AtomicU64::new(0));
        let rc = rhs_live.clone();
        let jc = jvp_live.clone();
        let a3 = a_arc.clone();
        let a4 = a_arc.clone();
        let ode_fwd = OdeProblem::new(
            "axis11_stiff_rhs_32",
            n,
            Arc::new(move |_, x, out| {
                rc.fetch_add(1, Ordering::Relaxed);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a3[i * n + j] * x[j];
                    }
                    out[i] = sum;
                }
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, out| {
                jc.fetch_add(1, Ordering::Relaxed);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += a4[i * n + j] * v[j];
                    }
                    out[i] = sum;
                }
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )?;
        let pc_diag: Vec<f64> = (0..n).map(|i| a_arc[i * n + i]).collect();
        let opt_a11 = AdaptiveStepConfig {
            atol: 1.0e-10,
            rtol: 1.0e-8,
            initial_step: 2.0e-3,
            max_attempts: 1024,
            ..Default::default()
        };
        let clock_a11 = vec![0.0, 0.0125, 0.025, 0.0375, 0.05];

        // Inspect precomputed frg_eta_weights
        let lin_tmp = RoutingOptions::default().matrix_free;
        let ws_tmp = Rodas5pMfFastWorkspace::new(&ode_fwd, &lin_tmp)?;
        let eta_weights = ws_tmp.frg_eta_weights();

        let mut safety_grid = Vec::new();
        for tat in [false, true] {
            for ss in [1.0e-4, 1.0e-3, 5.0e-3, 2.0e-2] {
                let mut cfg = candidate_cfg();
                cfg.transpose_adaptive_tol = tat;
                cfg.stage_safety = ss;
                let r = run_arm_on_ode(
                    Arm::Candidate002a8c19,
                    &ode_fwd,
                    (0.0, 0.05),
                    &y0,
                    &opt_a11,
                    &clock_a11,
                    &pc_diag,
                    0.75,
                    &rhs_live,
                    &jvp_live,
                    Some(&ref_y),
                    false,
                    Some(cfg),
                )?;
                safety_grid.push(json!({
                    "transpose_adaptive_tol": tat,
                    "stage_safety": ss,
                    "jvp_calls": r.jvp_calls,
                    "pc_calls": r.pc_calls,
                    "poly_steps": r.poly_steps,
                    "peak_err": r.peak_err,
                    "max_true_rel_resid": r.max_true_rel_resid,
                    "max_true_abs_resid": r.max_true_abs_resid,
                    "max_resid_over_thresh": r.max_resid_over_thresh,
                }));
            }
        }

        // 11b: Forward-Adjoint duality invariant check:
        // Forward y' = A y from 0..T, Adjoint dp/dtau = A^T p from 0..T with p(0)=p_T => <p_T, y(T)> == <p(T_adj), y(0)>!
        let a_t = {
            let mut at = vec![0.0_f64; n * n];
            for i in 0..n {
                for j in 0..n {
                    at[i * n + j] = a_arc[j * n + i];
                }
            }
            Arc::new(at)
        };
        let at1 = a_t.clone();
        let at2 = a_t.clone();
        let rhs_adj = Arc::new(AtomicU64::new(0));
        let jvp_adj = Arc::new(AtomicU64::new(0));
        let rca = rhs_adj.clone();
        let jca = jvp_adj.clone();
        let ode_adj = OdeProblem::new(
            "axis11_adjoint_32",
            n,
            Arc::new(move |_, x, out| {
                rca.fetch_add(1, Ordering::Relaxed);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += at1[i * n + j] * x[j];
                    }
                    out[i] = sum;
                }
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, out| {
                jca.fetch_add(1, Ordering::Relaxed);
                for i in 0..n {
                    let mut sum = 0.0;
                    for j in 0..n {
                        sum += at2[i * n + j] * v[j];
                    }
                    out[i] = sum;
                }
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )?;
        let p_term: Vec<f64> = (0..n).map(|i| 1.0 / (1.0 + 0.5 * i as f64)).collect();
        let mut duality_rows = Vec::new();
        for arm in ALL_ARMS {
            let rf = run_arm_on_ode(
                arm,
                &ode_fwd,
                (0.0, 0.05),
                &y0,
                &std_opt,
                &clock_a11,
                &pc_diag,
                0.75,
                &rhs_live,
                &jvp_live,
                Some(&ref_y),
                false,
                None,
            )?;
            let ra = run_arm_on_ode(
                arm,
                &ode_adj,
                (0.0, 0.05),
                &p_term,
                &std_opt,
                &clock_a11,
                &pc_diag,
                0.75,
                &rhs_adj,
                &jvp_adj,
                None,
                false,
                None,
            )?;
            let ip_t: f64 = p_term.iter().zip(&rf.y_final).map(|(a, b)| a * b).sum();
            let ip_0: f64 = ra.y_final.iter().zip(&y0).map(|(a, b)| a * b).sum();
            let duality_rel_err = (ip_t - ip_0).abs() / ip_t.abs().max(1.0e-30);
            duality_rows.push(json!({
                "arm": arm.name(),
                "fwd_jvp": rf.jvp_calls,
                "fwd_pc": rf.pc_calls,
                "adj_jvp": ra.jvp_calls,
                "adj_pc": ra.pc_calls,
                "inner_prod_T": ip_t,
                "inner_prod_0": ip_0,
                "duality_rel_err": duality_rel_err,
            }));
        }
        json!({
            "frg_eta_weights_rodas5p": eta_weights,
            "activation_condition": "stage_safety activates iff transpose_adaptive_tol==true AND stage_safety * eta_w * ||atol + rtol*|y|||_2 < min(5e-4 * rtol * eta_w, gmres_rtol) * ||rhs||_2; for rtol <= 8e-8 (eff_rtol unclamped), this reduces to ||rhs||_2 / ||y||_2 > 2000 * stage_safety",
            "stage_safety_activation_grid": safety_grid,
            "forward_adjoint_duality": duality_rows,
        })
    };

    // =========================================================================
    // AXIS 12: True residual in physical coordinates (||W_phys x - b_phys|| / ||b_phys||
    //          vs preconditioned Krylov residual under ill-conditioned/skewed PC!)
    // =========================================================================
    let axis12 = {
        let n = 32usize;
        let mut a = vec![0.0_f64; n * n];
        for i in 0..n {
            // Span stiff & slow scales so W_phys = I - h gamma A has condition number ~ 10^4
            let d = 1.0 * (1.35_f64).powi(i as i32); // 1 .. ~11,000
            a[i * n + i] = -d;
            if i + 1 < n {
                a[i * n + (i + 1)] = 0.4 * d;
            }
        }
        let y0 = vec![1.0_f64; n];
        // Intentionally skewed/mismatched diagonal PC (scale_factor=0.75 on skewed diagonal)
        let mut skewed_diag = vec![0.0_f64; n];
        for i in 0..n {
            // Deliberately distort PC scaling between low and high modes to expose P^{-1} residual masking
            skewed_diag[i] = if i < 16 { a[i * n + i] * 0.1 } else { a[i * n + i] * 1.35 };
        }
        let (runs, _) = run_linear_matrix_case(
            "axis12_true_physical_residual_32",
            n,
            a.clone(),
            (0.0, 0.10),
            &y0,
            &[0.0, 0.025, 0.05, 0.075, 0.10],
            &std_opt,
            0.75,
            Some(skewed_diag.clone()),
            false,
        )?;

        // Direct quantitative demonstration of physical vs preconditioned residual discrepancy on a single stage W_phys = I - hg A:
        let h_test = 0.02_f64;
        let gamma = rodas5p_core::rodas5p_coefficients()?.gamma;
        let hg = h_test * gamma;
        let shift = 1.0 / hg;
        let mut b_phys = vec![0.0_f64; n];
        for i in 0..n {
            b_phys[i] = 1.0 + 0.1 * (i as f64);
        }
        // Construct a candidate x_bad whose PRECONDITIONED residual r_prec = P^{-1}(b - W x_bad) is tiny (~1e-7),
        // concentrated in the strongly stiff modes where P^{-1} shrinks by ~1e-3..1e-4, so PHYSICAL residual is ~1e-3!
        // Specifically, let r_phys have energy in high-index stiff modes i=24..31 with norm 1e-3 * ||b_phys||.
        let b_norm = safe_l2(&b_phys);
        let mut r_phys = vec![0.0_f64; n];
        for i in 24..32 {
            r_phys[i] = 1.0;
        }
        let r_scale = 1.0e-3 * b_norm / safe_l2(&r_phys);
        for v in &mut r_phys {
            *v *= r_scale;
        }
        // Compute preconditioned residual P^{-1} r_phys and P^{-1} b_phys where P^{-1}_i = shift / (shift - 0.75*skewed_diag[i])
        let mut p_inv_r = vec![0.0_f64; n];
        let mut p_inv_b = vec![0.0_f64; n];
        for i in 0..n {
            let p_inv_i = shift / (shift - 0.75 * skewed_diag[i]);
            p_inv_r[i] = p_inv_i * r_phys[i];
            p_inv_b[i] = p_inv_i * b_phys[i];
        }
        let phys_rel = safe_l2(&r_phys) / b_norm;
        let prec_rel = safe_l2(&p_inv_r) / safe_l2(&p_inv_b);
        let masking_factor = phys_rel / prec_rel;

        json!({
            "n": n,
            "skewed_pc_integration_arms": runs.iter().map(|r| r.to_json()).collect::<Vec<_>>(),
            "residual_masking_counterexample": {
                "h_test": h_test,
                "physical_rel_residual": phys_rel,
                "left_preconditioned_rel_residual": prec_rel,
                "masking_amplification_factor": masking_factor,
                "all_7_arms_true_physical_residual_within_threshold": runs.iter().all(|r| r.ok && r.max_resid_over_thresh <= 1.0001),
            }
        })
    };

    let report = json!({
        "schema": "vigilode.rc.dag_exec.m21_12axis_falsification.v1",
        "candidate_id": "002a8c19885fa278c9704eef67e836e16d5e2f89a4609cd4f12e1861c5f94fed",
        "candidate_config": {
            "family": "FrgCurrentW",
            "restart": 16,
            "exact_exit": true,
            "retain_physical_basis": true,
            "projection_dim": 16,
            "poly_degree": 4,
            "min_projection_cosine": 0.1,
            "max_basis_amplification": 1000.0,
            "contraction_gate": 0.5,
            "transpose_adaptive_tol": false,
            "stage_safety": 0.001,
            "preconditioner": "three_quarters_diagonal",
        },
        "mandatory_controls": [
            "projection_off",
            "pc_off",
            "exact_exit_off",
            "poly_degree_1",
            "frg_default",
            "protected_jf_rodas5p",
        ],
        "axes": {
            "axis_01_dimension_growth": axis1_dims,
            "axis_02_large_nonnormality": axis2,
            "axis_03_oscillatory_stiff": axis3,
            "axis_04_time_varying_operators": axis4,
            "axis_05_nonlinear_jacobian_drift": axis5,
            "axis_06_expensive_pc_crossover": axis6,
            "axis_07_variable_step_rejected_attempts": axis7,
            "axis_08_restart_and_basis_invalidation": axis8,
            "axis_09_multiple_rhs_common_w_reuse": axis9,
            "axis_10_dense_output_events_trajectory": axis10,
            "axis_11_transpose_and_adjoint": axis11,
            "axis_12_true_physical_residual": axis12,
        }
    });

    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}
