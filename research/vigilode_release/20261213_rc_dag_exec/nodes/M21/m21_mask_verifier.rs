//! M21 Native Mask Verifier: executes all 14 newly executable PENDING M21 masks
//! through their exact real public runtime consumers in rodas5p_integrators and vigilode.
//! Deterministic accuracy & live counter checks only (zero wall-clock timing).
#![allow(dead_code)]

use rodas5p_core::{CoreResult, SparseLuPath, safe_l2};
use rodas5p_integrators::evo_wave03::{ResidualLiftW3Config, ResidualLiftW3Workspace};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCompositeConfig, FusedPhiKrylovConfig, G3CompositeConfig,
    ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem, MatrixFreeKrylovImexLinear,
    OdeProblem, OutputSchedule, ParallelExecution, SparseDirectImexLinear, SparseLinearPart,
    integrate_frg_composite_fastlane_observed, integrate_g3_composite_fastlane_observed,
    integrate_pexprb54s4_fused_adaptive_observed, integrate_rodas5p_routed_observed,
};
use rodas5p_krylov::GmresConfig;
use serde_json::json;
use std::sync::Arc;
use vigilode::routing_a3::solve_routed_imex_causal;
use vigilode::{Atol, Options};

fn make_jvp_ode_16() -> CoreResult<(OdeProblem, Vec<f64>, Vec<f64>)> {
    let n = 16usize;
    let ode = OdeProblem::new(
        "m21_mask_jvp_16",
        n,
        Arc::new(move |_, x, out| {
            for i in 0..8 {
                let d = (i + 1) as f64;
                out[2 * i] = -d * x[2 * i] + 4.0 * x[2 * i + 1];
                out[2 * i + 1] = -d * x[2 * i + 1];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, out| {
            for i in 0..8 {
                let d = (i + 1) as f64;
                out[2 * i] = -d * v[2 * i] + 4.0 * v[2 * i + 1];
                out[2 * i + 1] = -d * v[2 * i + 1];
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;
    let y0 = vec![1.0_f64; n];
    let t = 0.25_f64;
    let mut y_exact = vec![0.0_f64; n];
    for i in 0..8 {
        let d = (i + 1) as f64;
        let v = (-d * t).exp();
        y_exact[2 * i] = v * (1.0 + 4.0 * t);
        y_exact[2 * i + 1] = v;
    }
    Ok((ode, y0, y_exact))
}

fn make_imex_16() -> CoreResult<(
    ImexSplitProblem,
    SparseLinearPart,
    Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>,
    Vec<f64>,
)> {
    let n = 16usize;
    // Diagonal + upper bidiagonal stiff linear part L
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    col_ptr.push(0);
    for col in 0..n {
        if col > 0 {
            row_idx.push(col - 1);
            values.push(6.0);
        }
        row_idx.push(col);
        values.push(-(2.0 + 3.0 * (col as f64)));
        col_ptr.push(row_idx.len());
    }
    let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values)?;

    let apply_l: Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync> =
        Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let d = -(2.0 + 3.0 * (i as f64));
                let up = if i + 1 < n { 6.0 * x[i + 1] } else { 0.0 };
                out[i] = d * x[i] + up;
            }
            Ok(())
        });

    let prob = ImexSplitProblem::new(
        "m21_mask_imex_16",
        n,
        true,
        Arc::new(move |_t, y, out| {
            for i in 0..n {
                let yi = y[i];
                out[i] = -0.2 * yi * yi / (1.0 + yi * yi) + 0.05 * y[(i + 1) % n];
            }
            Ok(())
        }),
    )?
    .with_nonlinear_jvp(Arc::new(move |_t, y, v, out| {
        for i in 0..n {
            let yi = y[i];
            let denom = 1.0 + yi * yi;
            let df = -0.4 * yi / (denom * denom);
            out[i] = df * v[i] + 0.05 * v[(i + 1) % n];
        }
        Ok(())
    }));

    Ok((prob, lp, apply_l, vec![1.0_f64; n]))
}

fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
}

fn main() -> CoreResult<()> {
    let (ode, y0_jvp, y_exact_jvp) = make_jvp_ode_16()?;
    let opt = AdaptiveStepConfig {
        atol: 1.0e-8,
        rtol: 1.0e-6,
        initial_step: 1.0e-2,
        max_attempts: 512,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0.0, 0.125, 0.25])?;

    let mut probes = Vec::new();

    // 1. generic_jvp ['M04', 'M22'] -> integrate_rodas5p_routed_observed
    {
        let r = integrate_rodas5p_routed_observed(&ode, (0.0, 0.25), &y0_jvp, &opt, &sched)
            .map_err(|e| rodas5p_core::CoreError::InvalidInput(format!("{e:?}")))?;
        let err = max_abs_diff(r.run.observed().y.last().unwrap(), &y_exact_jvp);
        let c = &r.run.observed().counters;
        probes.push(json!({
            "mask_id": "4665c41527945e35baee56aff7787b5b901d42f8d3fd4fe5919c7e69c7eb9dfb",
            "family": "generic_jvp",
            "extra_modules": ["M04", "M22"],
            "consumer": "rodas5p_integrators::integrate_rodas5p_routed_observed",
            "ok": r.run.observed().success && err < 1.0e-6 && c.jvp_calls > 0 && c.jacobian_builds == 0,
            "end_err": err,
            "jvp_calls": c.jvp_calls,
            "rhs_calls": c.rhs_calls,
            "driver_id": r.routing.driver_id,
        }));
    }

    // 2. generic_jvp ['M04', 'M08'] -> integrate_pexprb54s4_fused_adaptive_observed
    {
        let r = integrate_pexprb54s4_fused_adaptive_observed(
            &ode,
            (0.0, 0.25),
            &y0_jvp,
            &opt,
            &sched,
            FusedPhiKrylovConfig::default(),
            &ParallelExecution::sequential(),
        )?;
        let err = max_abs_diff(r.observed.y.last().unwrap(), &y_exact_jvp);
        let c = &r.observed.counters;
        probes.push(json!({
            "mask_id": "fb023cb5f9627b955eb5d276c97c009ed5de9a2802982e38237ec2e0ae65c860",
            "family": "generic_jvp",
            "extra_modules": ["M04", "M08"],
            "consumer": "rodas5p_integrators::integrate_pexprb54s4_fused_adaptive_observed",
            "ok": r.observed.success && err < 1.0e-6 && c.jvp_calls > 0 && c.phi_actions > 0 && c.jacobian_builds == 0,
            "end_err": err,
            "jvp_calls": c.jvp_calls,
            "phi_actions": c.phi_actions,
            "rhs_calls": c.rhs_calls,
        }));
    }

    // 3. generic_jvp ['M04', 'M08', 'M22'] -> integrate_g3_composite_fastlane_observed
    {
        let mut cfg = G3CompositeConfig::default();
        cfg.min_shared_phi_dimension = 8;
        let r = integrate_g3_composite_fastlane_observed(
            &ode,
            (0.0, 0.25),
            &y0_jvp,
            &opt,
            &sched,
            &cfg,
            None,
        )?;
        let err = max_abs_diff(r.observed.y.last().unwrap(), &y_exact_jvp);
        let c = &r.observed.counters;
        probes.push(json!({
            "mask_id": "522c00d88761c7cb9a32d3b66a42078763f02e817cbc83496e9df79c42e413da",
            "family": "generic_jvp",
            "extra_modules": ["M04", "M08", "M22"],
            "consumer": "rodas5p_integrators::integrate_g3_composite_fastlane_observed",
            "ok": r.observed.success && err < 1.0e-6 && c.jvp_calls > 0 && c.jacobian_builds == 0,
            "end_err": err,
            "jvp_calls": c.jvp_calls,
            "phi_actions": c.phi_actions,
            "rhs_calls": c.rhs_calls,
        }));
    }

    // 4. generic_jvp ['M04', 'M10', 'M22'] -> integrate_frg_composite_fastlane_observed
    {
        let cfg = FrgCompositeConfig::default();
        let r = integrate_frg_composite_fastlane_observed(
            &ode,
            (0.0, 0.25),
            &y0_jvp,
            &opt,
            &sched,
            &cfg,
            None,
        )?;
        let err = max_abs_diff(r.observed.y.last().unwrap(), &y_exact_jvp);
        let c = &r.observed.counters;
        probes.push(json!({
            "mask_id": "f664f31fb2343546351d92334434472a2b3123085588f61a169019d57b3c5b4b",
            "family": "generic_jvp",
            "extra_modules": ["M04", "M10", "M22"],
            "consumer": "rodas5p_integrators::integrate_frg_composite_fastlane_observed",
            "ok": r.observed.success && err < 1.0e-6 && c.rhs_calls > 0 && c.jacobian_builds == 0,
            "end_err": err,
            "jvp_calls": c.jvp_calls,
            "rhs_calls": c.rhs_calls,
        }));
    }

    // IMEX pencil problem + tight SparseDirect reference
    let (imex_prob, lp, apply_l, y0_imex) = make_imex_16()?;
    let mut ws_ref = ImexRosenbrockWorkspace::new(16)?;
    let mut direct_ref = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold)?;
    let tight_opt = AdaptiveStepConfig {
        atol: 1.0e-12,
        rtol: 1.0e-10,
        initial_step: 1.0e-3,
        max_attempts: 2048,
        ..Default::default()
    };
    let ref_imex = ws_ref.integrate_observed(
        &imex_prob,
        &mut direct_ref,
        (0.0, 0.25),
        &y0_imex,
        &tight_opt,
        &sched,
        &ImexRosenbrockConfig::default(),
    )?;
    assert!(ref_imex.observed.success);
    let y_ref_imex = ref_imex.observed.y.last().unwrap().clone();

    let gmres_cfg = GmresConfig {
        restart: 16,
        max_arnoldi: 64,
        rtol: 1.0e-10,
        atol: 1.0e-12,
    };

    // 5. imex_pencil ['M04'] -> ImexRosenbrockWorkspace + MatrixFreeKrylovImexLinear
    {
        let mut ws = ImexRosenbrockWorkspace::new(16)?;
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let r = ws.integrate_observed(
            &imex_prob,
            &mut mf,
            (0.0, 0.25),
            &y0_imex,
            &opt,
            &sched,
            &ImexRosenbrockConfig::default(),
        )?;
        let err = max_abs_diff(r.observed.y.last().unwrap(), &y_ref_imex);
        let c = &r.observed.counters;
        probes.push(json!({
            "mask_id": "97f158e74486b517e90b1c5a46b892ee778377f81c7395cdacc92497a3930ad6",
            "family": "imex_pencil",
            "extra_modules": ["M04"],
            "consumer": "ImexRosenbrockWorkspace + MatrixFreeKrylovImexLinear",
            "ok": r.observed.success && err < 1.0e-6 && c.jvp_calls > 0 && c.linear_solves > 0,
            "end_err": err,
            "jvp_calls": c.jvp_calls,
            "linear_solves": c.linear_solves,
        }));
    }

    // 6. imex_pencil ['M04', 'M05'] -> ImexRosenbrockWorkspace + MatrixFreeKrylovImexLinear & SparseDirectImexLinear parity
    {
        let mut ws1 = ImexRosenbrockWorkspace::new(16)?;
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let r_mf = ws1.integrate_observed(
            &imex_prob,
            &mut mf,
            (0.0, 0.25),
            &y0_imex,
            &opt,
            &sched,
            &ImexRosenbrockConfig::default(),
        )?;
        let mut ws2 = ImexRosenbrockWorkspace::new(16)?;
        let mut sp = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold)?;
        let r_sp = ws2.integrate_observed(
            &imex_prob,
            &mut sp,
            (0.0, 0.25),
            &y0_imex,
            &opt,
            &sched,
            &ImexRosenbrockConfig::default(),
        )?;
        let cross_diff = max_abs_diff(r_mf.observed.y.last().unwrap(), r_sp.observed.y.last().unwrap());
        let err = max_abs_diff(r_mf.observed.y.last().unwrap(), &y_ref_imex);
        probes.push(json!({
            "mask_id": "c9dea9957b36957a177efc8432c25665215c89329524f9597badaca7041965a7",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M05"],
            "consumer": "ImexRosenbrockWorkspace + MatrixFreeKrylovImexLinear & SparseDirectImexLinear",
            "ok": r_mf.observed.success && r_sp.observed.success && cross_diff < 1.0e-7 && err < 1.0e-6,
            "end_err": err,
            "mf_vs_sparse_diff": cross_diff,
            "mf_jvp_calls": r_mf.observed.counters.jvp_calls,
            "sparse_factorizations": r_sp.observed.counters.direct_factorizations,
        }));
    }

    // 7. imex_pencil ['M04', 'M10'] -> ImexRosenbrockWorkspace(enable_ros_defect_sweep=true) + MatrixFreeKrylovImexLinear
    {
        let mut ws = ImexRosenbrockWorkspace::new(16)?;
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let cfg = ImexRosenbrockConfig {
            enable_ros_defect_sweep: true,
            ..Default::default()
        };
        let r = ws.integrate_observed(&imex_prob, &mut mf, (0.0, 0.25), &y0_imex, &opt, &sched, &cfg)?;
        let err = max_abs_diff(r.observed.y.last().unwrap(), &y_ref_imex);
        let c = &r.observed.counters;
        probes.push(json!({
            "mask_id": "c06a89ee0ccf3fb13c19d527f70e7c283cf9b229bd850097c91280ad9bc0f2fd",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M10"],
            "consumer": "ImexRosenbrockWorkspace(enable_ros_defect_sweep=true) + MatrixFreeKrylovImexLinear",
            "ok": r.observed.success && err < 1.0e-6 && c.jvp_calls > 0,
            "end_err": err,
            "jvp_calls": c.jvp_calls,
            "defect_sweeps_applied": r.defect_sweeps_applied,
        }));
    }

    // 8. imex_pencil ['M04', 'M05', 'M10'] -> ImexRosenbrockWorkspace(enable_ros_defect_sweep=true) + MF & SparseDirect
    {
        let cfg = ImexRosenbrockConfig {
            enable_ros_defect_sweep: true,
            ..Default::default()
        };
        let mut ws1 = ImexRosenbrockWorkspace::new(16)?;
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let r_mf = ws1.integrate_observed(&imex_prob, &mut mf, (0.0, 0.25), &y0_imex, &opt, &sched, &cfg)?;
        let mut ws2 = ImexRosenbrockWorkspace::new(16)?;
        let mut sp = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold)?;
        let r_sp = ws2.integrate_observed(&imex_prob, &mut sp, (0.0, 0.25), &y0_imex, &opt, &sched, &cfg)?;
        let cross_diff = max_abs_diff(r_mf.observed.y.last().unwrap(), r_sp.observed.y.last().unwrap());
        probes.push(json!({
            "mask_id": "17e6ef7d0bad0db4c4eb1d77012cc270f0500d9c4b6653ab944b63504b1c7397",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M05", "M10"],
            "consumer": "ImexRosenbrockWorkspace(enable_ros_defect_sweep=true) + MF & SparseDirect",
            "ok": r_mf.observed.success && r_sp.observed.success && cross_diff < 1.0e-7,
            "mf_vs_sparse_diff": cross_diff,
            "mf_jvp_calls": r_mf.observed.counters.jvp_calls,
            "sparse_factorizations": r_sp.observed.counters.direct_factorizations,
        }));
    }

    // 9. imex_pencil ['M04', 'M11'] -> ResidualLiftW3Workspace + MatrixFreeKrylovImexLinear
    {
        let mut ws = ResidualLiftW3Workspace::new(16)?;
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let r = ws.integrate_sampled_observed(
            &imex_prob,
            &mut mf,
            None,
            (0.0, 0.25),
            &y0_imex,
            &opt,
            &ResidualLiftW3Config::candidate_04_one_sweep(),
            &sched,
        )?;
        let err = max_abs_diff(r.observed.y.last().unwrap(), &y_ref_imex);
        probes.push(json!({
            "mask_id": "ca1df603ac5687db0c4d9ae4e27773ca787425a0be87089ef8ebec53e4ef8bb6",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M11"],
            "consumer": "evo_wave03::ResidualLiftW3Workspace + MatrixFreeKrylovImexLinear",
            "ok": r.observed.success && err < 1.0e-5 && r.observed.counters.jvp_calls > 0,
            "end_err": err,
            "jvp_calls": r.observed.counters.jvp_calls,
            "y_end_norm": safe_l2(r.observed.y.last().unwrap()),
        }));
    }

    // 10. imex_pencil ['M04', 'M05', 'M11'] -> ResidualLiftW3Workspace + MF & SparseDirect
    {
        let mut ws1 = ResidualLiftW3Workspace::new(16)?;
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let r_mf = ws1.integrate_sampled_observed(
            &imex_prob,
            &mut mf,
            None,
            (0.0, 0.25),
            &y0_imex,
            &opt,
            &ResidualLiftW3Config::candidate_04_one_sweep(),
            &sched,
        )?;
        let mut ws2 = ResidualLiftW3Workspace::new(16)?;
        let mut sp = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold)?;
        let r_sp = ws2.integrate_sampled_observed(
            &imex_prob,
            &mut sp,
            None,
            (0.0, 0.25),
            &y0_imex,
            &opt,
            &ResidualLiftW3Config::candidate_04_one_sweep(),
            &sched,
        )?;
        let cross_diff = max_abs_diff(r_mf.observed.y.last().unwrap(), r_sp.observed.y.last().unwrap());
        probes.push(json!({
            "mask_id": "092fc6ee055aebf717295fe134b59be57cd0416f419f3b0d333bc13ba8c06aa4",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M05", "M11"],
            "consumer": "evo_wave03::ResidualLiftW3Workspace + MF & SparseDirect",
            "ok": r_mf.observed.success && r_sp.observed.success && cross_diff < 1.0e-7,
            "mf_vs_sparse_diff": cross_diff,
            "mf_jvp_calls": r_mf.observed.counters.jvp_calls,
            "sparse_factorizations": r_sp.observed.counters.direct_factorizations,
        }));
    }

    // 11-14. imex_pencil with M22 -> vigilode::routing_a3::solve_routed_imex_causal
    let mut v_opts = Options::default();
    v_opts.rtol = 1.0e-6;
    v_opts.atol = Atol::Scalar(1.0e-8);
    v_opts.h0 = 1.0e-2;
    v_opts.max_steps = 512;

    // 11. ['M04', 'M22']
    {
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let (arm, sol) = solve_routed_imex_causal(
            &imex_prob,
            &mut mf,
            (0.0, 0.25),
            &y0_imex,
            &v_opts,
            &ImexRosenbrockConfig::default(),
        )
        .map_err(|e| rodas5p_core::CoreError::InvalidInput(format!("{e:?}")))?;
        let err = max_abs_diff(sol.y.last().unwrap(), &y_ref_imex);
        probes.push(json!({
            "mask_id": "853d590851fe8646284279bc78d11d8d28704b67509f2e1218a05d9b66f8c528",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M22"],
            "consumer": "vigilode::routing_a3::solve_routed_imex_causal + MatrixFreeKrylovImexLinear",
            "ok": err < 1.0e-6 && sol.stats.counters.jvp_calls > 0,
            "arm": arm.as_str(),
            "end_err": err,
            "jvp_calls": sol.stats.counters.jvp_calls,
        }));
    }

    // 12. ['M04', 'M05', 'M22']
    {
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let (_, sol_mf) = solve_routed_imex_causal(
            &imex_prob,
            &mut mf,
            (0.0, 0.25),
            &y0_imex,
            &v_opts,
            &ImexRosenbrockConfig::default(),
        )
        .map_err(|e| rodas5p_core::CoreError::InvalidInput(format!("{e:?}")))?;
        let mut sp = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold)?;
        let (_, sol_sp) = solve_routed_imex_causal(
            &imex_prob,
            &mut sp,
            (0.0, 0.25),
            &y0_imex,
            &v_opts,
            &ImexRosenbrockConfig::default(),
        )
        .map_err(|e| rodas5p_core::CoreError::InvalidInput(format!("{e:?}")))?;
        let cross_diff = max_abs_diff(sol_mf.y.last().unwrap(), sol_sp.y.last().unwrap());
        probes.push(json!({
            "mask_id": "c41af09c06fdad7308928bcf507561db2bfe963735d8a1570bcdfdaedeeb7685",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M05", "M22"],
            "consumer": "vigilode::routing_a3::solve_routed_imex_causal + MF & SparseDirect",
            "ok": cross_diff < 1.0e-7,
            "mf_vs_sparse_diff": cross_diff,
            "mf_jvp_calls": sol_mf.stats.counters.jvp_calls,
            "sparse_factorizations": sol_sp.stats.counters.direct_factorizations,
        }));
    }

    // 13. ['M04', 'M10', 'M22']
    {
        let cfg = ImexRosenbrockConfig {
            enable_ros_defect_sweep: true,
            ..Default::default()
        };
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let (arm, sol) = solve_routed_imex_causal(
            &imex_prob,
            &mut mf,
            (0.0, 0.25),
            &y0_imex,
            &v_opts,
            &cfg,
        )
        .map_err(|e| rodas5p_core::CoreError::InvalidInput(format!("{e:?}")))?;
        let err = max_abs_diff(sol.y.last().unwrap(), &y_ref_imex);
        probes.push(json!({
            "mask_id": "8ca1c3e8ffc59e7796b4c8bf41fb0c8841760bc79a45d8e75d8ca47778bd4a1e",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M10", "M22"],
            "consumer": "vigilode::routing_a3::solve_routed_imex_causal(enable_ros_defect_sweep=true) + MF",
            "ok": err < 1.0e-6 && sol.stats.counters.jvp_calls > 0,
            "arm": arm.as_str(),
            "end_err": err,
            "jvp_calls": sol.stats.counters.jvp_calls,
        }));
    }

    // 14. ['M04', 'M05', 'M10', 'M22']
    {
        let cfg = ImexRosenbrockConfig {
            enable_ros_defect_sweep: true,
            ..Default::default()
        };
        let mut mf = MatrixFreeKrylovImexLinear::new(16, true, apply_l.clone(), gmres_cfg.clone())?;
        let (_, sol_mf) = solve_routed_imex_causal(
            &imex_prob,
            &mut mf,
            (0.0, 0.25),
            &y0_imex,
            &v_opts,
            &cfg,
        )
        .map_err(|e| rodas5p_core::CoreError::InvalidInput(format!("{e:?}")))?;
        let mut sp = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold)?;
        let (_, sol_sp) = solve_routed_imex_causal(
            &imex_prob,
            &mut sp,
            (0.0, 0.25),
            &y0_imex,
            &v_opts,
            &cfg,
        )
        .map_err(|e| rodas5p_core::CoreError::InvalidInput(format!("{e:?}")))?;
        let cross_diff = max_abs_diff(sol_mf.y.last().unwrap(), sol_sp.y.last().unwrap());
        probes.push(json!({
            "mask_id": "8148f2c198e84f6b350797dee0fd4b80ed6a838c8aca94c9b004bdd5ed3c21bf",
            "family": "imex_pencil",
            "extra_modules": ["M04", "M05", "M10", "M22"],
            "consumer": "vigilode::routing_a3::solve_routed_imex_causal(enable_ros_defect_sweep=true) + MF & SparseDirect",
            "ok": cross_diff < 1.0e-7,
            "mf_vs_sparse_diff": cross_diff,
            "mf_jvp_calls": sol_mf.stats.counters.jvp_calls,
            "sparse_factorizations": sol_sp.stats.counters.direct_factorizations,
        }));
    }

    let report = json!({
        "schema": "vigilode.rc.dag_exec.m21_mask_verifier.v1",
        "total_probes": probes.len(),
        "passed_probes": probes.iter().filter(|p| p["ok"].as_bool() == Some(true)).count(),
        "probes": probes,
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}
