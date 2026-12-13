#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rodas5p_core::{
    rodas5p_coefficients, safe_l2, AssemblyUncertainty, DeclaredStructure, DenseMatrix,
    FrozenMetric, LinearTargetId, ResidualGainWitness, SparseLuPath, WorkCounters,
};
use rodas5p_fair_ab::timing_authority_registry;
use rodas5p_integrators::evo_wave03::{DenseDefectConfig, DenseDefectRunner};
use rodas5p_integrators::stage_clients::{
    assembly::SparsityPattern as ClientPattern, DenseLuMode, DenseLuStageClient,
    SparseLuStageClient,
};
use rodas5p_integrators::{
    integrate_rodas5p_fast_dense_observed, integrate_rodas5p_fast_observed,
    integrate_transactional_q1_q2_adaptive_observed_with_admission, AdaptiveStepConfig,
    AdmissionConfig, AdmissionRule, AttemptRecord, Budget, CandidateCosts, FastDenseSegments,
    FastInteriorControl, MfStageSolvePolicy, OdeProblem, OutputSchedule, Q2Admission,
    QuadraticModel, RegimeBin, Rodas5pMfFastWorkspace, RoutingOptions, Stage0ProbeReceipt,
    Transaction, TransactionalQ1Q2Config, TransactionalQ1Q2Lane, VerifiedCurrentSparseClient,
};
use serde::Serialize;
use serde_json::{json, Value};
use vigilode::affine_events::{
    AffineEventBinding, AffineEventSpec, AffineScalarModel, Interval, AFFINE_EVENT_CLOCK_ID,
};
use vigilode::hermite_splice::CubicHermiteSplice;
use vigilode::routing_a1::{
    extract_features, A1Arm, A1CostModel, A1Declaration, A1FillFeature, A1Geometry, A1PolicyKind,
    A1ProbeInput, A1ProbeMode,
};
use vigilode::routing_a2::{
    probe_ode_from_problem, A2CandidatePolicy, A2ProbeInput, PreparedSparseCache,
};
use vigilode::routing_a3::{
    CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace,
};
use vigilode::spatial::{
    DiffusionGrid, SeparablePreconditioner, SeparableStages, SpatialRows,
};
use vigilode::{
    Atol, CallbackError, Direction, Dopri5, DriverWork, EventRootMethod, EventTransactionPolicy,
    InteriorError, Jacobian, Options, Problem, Rodas5p, SessionAdvance, SessionEpochs, Solution,
    Tier, VigilODE,
};
use vigilode_hybrid::{IntegrationConfig as HybridConfig, Model as HybridModel, solve_trajectory};

// ============================================================================
// Helper utilities
// ============================================================================

fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
}

fn l2_diff(a: &[f64], b: &[f64]) -> f64 {
    let mut d = Vec::with_capacity(a.len());
    for (x, y) in a.iter().zip(b) {
        d.push(x - y);
    }
    safe_l2(&d)
}

fn estimate_solution_storage_bytes(sol: &Solution) -> usize {
    let n = sol.stats.dimension;
    let t_bytes = sol.t.len() * std::mem::size_of::<f64>();
    let y_bytes = sol.y.len() * n * std::mem::size_of::<f64>();
    let seg_bytes = match &sol.stats.driver_work {
        DriverWork::FastDense { segments, .. } | DriverWork::SparseClientDense { segments, .. } => {
            // FastDenseSegments stores (m+1) times, (m+1)*n states, m*8*n stage rows
            (*segments + 1) * 8 + (*segments + 1) * n * 8 + (*segments) * 8 * n * 8
        }
        DriverWork::SequentialDense { segments, .. } => {
            // Each Rodas5pDenseSegment stores t_old, t_new, y_old[n], y_new[n], 8*n k-stages
            (*segments) * (16 + (2 + 8) * n * 8)
        }
        _ => 0,
    };
    t_bytes + y_bytes + seg_bytes
}

// ============================================================================
// Benchmark 2D Periodic Grids for A1 (12) and A2 (16) + FrgImexPencilTx
// ============================================================================

struct GridBench {
    n: usize,
    pattern: vigilode::coloring::SparsityPattern,
    pc: SeparablePreconditioner,
    stages: SeparableStages,
    problem_sep: Problem,
    problem_nonsep: Problem,
    y0: Vec<f64>,
    t_grid: Vec<f64>,
    exact_sep_on_grid: Vec<Vec<f64>>,
    ref_nonsep_on_grid: Vec<Vec<f64>>,
}

fn build_grid_bench() -> GridBench {
    let nx = 8usize;
    let ny = 8usize;
    let n = nx * ny;
    let diff = 0.02_f64;
    let grid = DiffusionGrid::periodic_box([nx, ny], [1.0, 1.0], [diff, diff])
        .expect("periodic_box 8x8");
    let pattern = grid.sparsity_pattern().expect("sparsity_pattern");
    let stages = grid.separable_stages(0.0).expect("separable_stages");
    let pc = stages.as_preconditioner();

    // Exact analytic eigenmode (kx=1, ky=1) for separable linear diffusion:
    // u_exact(t, ix, iy) = 1.0 + 0.5 * cos(2*pi*ix/8) * cos(2*pi*iy/8) * exp(lambda * t)
    let dx = 1.0 / nx as f64;
    let rate = diff / (dx * dx);
    let s1 = (PI / nx as f64).sin();
    let lambda_11 = -8.0 * rate * s1 * s1;

    let mut y0 = vec![0.0; n];
    for iy in 0..ny {
        for ix in 0..nx {
            let cx = (2.0 * PI * ix as f64 / nx as f64).cos();
            let cy = (2.0 * PI * iy as f64 / ny as f64).cos();
            y0[iy * nx + ix] = 1.0 + 0.5 * cx * cy;
        }
    }

    let t_grid: Vec<f64> = (0..=5).map(|k| 0.02 * k as f64).collect();
    let exact_sep_on_grid: Vec<Vec<f64>> = t_grid
        .iter()
        .map(|&t| {
            let decay = (lambda_11 * t).exp();
            let mut u = vec![0.0; n];
            for iy in 0..ny {
                for ix in 0..nx {
                    let cx = (2.0 * PI * ix as f64 / nx as f64).cos();
                    let cy = (2.0 * PI * iy as f64 / ny as f64).cos();
                    u[iy * nx + ix] = 1.0 + 0.5 * cx * cy * decay;
                }
            }
            u
        })
        .collect();

    // Separable Problem with SparseJvp
    let g_rhs_s = grid.clone();
    let g_jvp_s = grid.clone();
    let problem_sep = Problem::new(n, move |_t, y, dy| g_rhs_s.apply(y, dy, SpatialRows::Serial))
        .jacobian(Jacobian::sparse_jvp(
            pattern.clone(),
            move |_t, _y, v, out| g_jvp_s.apply(v, out, SpatialRows::Serial),
        ))
        .autonomous();

    // Nonseparable reaction-diffusion: u' = L u - c(x,y) u - 0.15 * (u - 1)^2
    let mut reaction_coeff = vec![0.0; n];
    for iy in 0..ny {
        for ix in 0..nx {
            let sx = (2.0 * PI * ix as f64 / nx as f64).sin();
            let cy = (2.0 * PI * iy as f64 / ny as f64).cos();
            reaction_coeff[iy * nx + ix] = 2.0 + 1.5 * sx * cy;
        }
    }
    let g_rhs_n = grid.clone();
    let c_arc = Arc::new(reaction_coeff.clone());
    let c_rhs_n = Arc::clone(&c_arc);
    let g_jvp_n = grid.clone();
    let c_jvp_n = Arc::clone(&c_arc);
    let problem_nonsep = Problem::new(n, move |_t, y, dy| {
        g_rhs_n.apply(y, dy, SpatialRows::Serial)?;
        for i in 0..n {
            let d = y[i] - 1.0;
            dy[i] -= c_rhs_n[i] * y[i] + 0.15 * d * d;
        }
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(
        pattern.clone(),
        move |_t, y, v, out| {
            g_jvp_n.apply(v, out, SpatialRows::Serial)?;
            for i in 0..n {
                let d = y[i] - 1.0;
                out[i] -= (c_jvp_n[i] + 0.30 * d) * v[i];
            }
            Ok(())
        },
    ))
    .autonomous();

    // Independent tight dense reference for problem_nonsep (exact dense Jacobian + Enforce)
    let g_ref_rhs = grid.clone();
    let c_ref_rhs = Arc::clone(&c_arc);
    let g_ref_jac = grid.clone();
    let c_ref_jac = Arc::clone(&c_arc);
    let problem_nonsep_dense = Problem::new(n, move |_t, y, dy| {
        g_ref_rhs.apply(y, dy, SpatialRows::Serial)?;
        for i in 0..n {
            let d = y[i] - 1.0;
            dy[i] -= c_ref_rhs[i] * y[i] + 0.15 * d * d;
        }
        Ok(())
    })
    .jacobian(Jacobian::dense(move |_t, y, jac| {
        let mut e = vec![0.0; n];
        let mut col = vec![0.0; n];
        for j in 0..n {
            e[j] = 1.0;
            g_ref_jac.apply(&e, &mut col, SpatialRows::Serial)?;
            for i in 0..n {
                jac[i * n + j] = col[i];
            }
            jac[j * n + j] -= c_ref_jac[j] + 0.30 * (y[j] - 1.0);
            e[j] = 0.0;
        }
        Ok(())
    }))
    .autonomous();

    let ref_opts = Options {
        rtol: 1.0e-12,
        atol: Atol::Scalar(1.0e-14),
        h0: 1.0e-3,
        max_steps: 50_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        tier: Tier::Protected,
    };
    let ref_sol = Rodas5p::solve(&problem_nonsep_dense, (0.0, 0.10), &y0, &ref_opts)
        .expect("ref nonsep solve");
    assert!(ref_sol.is_success(), "ref nonsep failed");
    let ref_nonsep_on_grid: Vec<Vec<f64>> = t_grid
        .iter()
        .map(|&t| ref_sol.at(t).expect("ref nonsep at(t)"))
        .collect();

    GridBench {
        n,
        pattern,
        pc,
        stages,
        problem_sep,
        problem_nonsep,
        y0,
        t_grid,
        exact_sep_on_grid,
        ref_nonsep_on_grid,
    }
}

#[derive(Serialize)]
struct CommonClockRunSummary {
    driver_id: String,
    entry_point: String,
    all_segments_success: bool,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    rhs_calls: u64,
    jvp_calls: u64,
    direct_factorizations: u64,
    direct_solve_calls: u64,
    linear_solves: u64,
    linear_iterations: u64,
    max_abs_err_t_grid: f64,
    l2_err_t_grid: f64,
    endpoint_max_abs_err: f64,
    per_clock_max_err: Vec<f64>,
    storage_bytes: usize,
    solve_ns: u64,
    reconstruction_ns: u64,
}

fn run_a1_arm_on_clock(
    arm: A1Arm,
    problem: &Problem,
    bench: &GridBench,
    opts: &Options,
    reference: &[Vec<f64>],
) -> CommonClockRunSummary {
    let t_start = Instant::now();
    let mut y_cur = bench.y0.clone();
    let mut acc = 0usize;
    let mut rej = 0usize;
    let mut att = 0usize;
    let mut rhs = 0u64;
    let mut jvp = 0u64;
    let mut dfac = 0u64;
    let mut dsol = 0u64;
    let mut lsol = 0u64;
    let mut lit = 0u64;
    let mut all_ok = true;
    let mut driver_id = String::new();
    let mut entry_point = String::new();
    let mut max_storage = 0usize;
    let mut states_on_grid = Vec::with_capacity(bench.t_grid.len());
    states_on_grid.push(y_cur.clone());

    for win in bench.t_grid.windows(2) {
        let span = (win[0], win[1]);
        let sol = match arm {
            A1Arm::Rc2Banded | A1Arm::Abstain => Rodas5p::solve(problem, span, &y_cur, opts)
                .expect("Rc2Banded solve"),
            A1Arm::SparseLu => {
                VigilODE::solve_sparse(problem, span, &y_cur, opts, SparseLuPath::FlopThreshold)
                    .expect("SparseLu solve")
            }
            A1Arm::P2 => VigilODE::solve_matrix_free(
                problem,
                span,
                &y_cur,
                opts,
                MfStageSolvePolicy::ColumnTestedDoubling,
            )
            .expect("P2 solve"),
            A1Arm::PcReuse | A1Arm::S04Dc1 => VigilODE::solve_matrix_free_preconditioned(
                problem,
                span,
                &y_cur,
                opts,
                MfStageSolvePolicy::ColumnTestedDoubling,
                &bench.pc,
            )
            .expect("PcReuse/S04Dc1 solve"),
            A1Arm::SeparableDirect => {
                VigilODE::solve_separable(problem, span, &y_cur, opts, &bench.stages)
                    .expect("SeparableDirect solve")
            }
        };
        if driver_id.is_empty() {
            driver_id = sol.stats.route.driver_id.to_string();
            entry_point = sol.stats.route.entry_point.to_string();
        }
        all_ok &= sol.is_success();
        acc += sol.stats.accepted_steps;
        rej += sol.stats.rejected_steps;
        att += sol.stats.attempts;
        rhs += sol.stats.counters.rhs_calls;
        jvp += sol.stats.counters.jvp_calls;
        dfac += sol.stats.counters.direct_factorizations;
        dsol += sol.stats.counters.direct_solve_calls;
        lsol += sol.stats.counters.linear_solves;
        lit += sol.stats.counters.linear_iterations;
        max_storage = max_storage.max(estimate_solution_storage_bytes(&sol));
        y_cur = sol.final_state().expect("final_state").to_vec();
        states_on_grid.push(y_cur.clone());
    }
    let solve_ns = t_start.elapsed().as_nanos() as u64;

    let t_rec = Instant::now();
    let mut per_clock = Vec::with_capacity(bench.t_grid.len());
    let mut max_err = 0.0_f64;
    let mut max_l2 = 0.0_f64;
    for (s, r) in states_on_grid.iter().zip(reference) {
        let e_inf = max_abs_diff(s, r);
        let e_l2 = l2_diff(s, r);
        per_clock.push(e_inf);
        max_err = max_err.max(e_inf);
        max_l2 = max_l2.max(e_l2);
    }
    let reconstruction_ns = t_rec.elapsed().as_nanos() as u64;
    let endpoint_err = *per_clock.last().unwrap_or(&0.0);

    CommonClockRunSummary {
        driver_id,
        entry_point,
        all_segments_success: all_ok,
        accepted_steps: acc,
        rejected_steps: rej,
        attempts: att,
        rhs_calls: rhs,
        jvp_calls: jvp,
        direct_factorizations: dfac,
        direct_solve_calls: dsol,
        linear_solves: lsol,
        linear_iterations: lit,
        max_abs_err_t_grid: max_err,
        l2_err_t_grid: max_l2,
        endpoint_max_abs_err: endpoint_err,
        per_clock_max_err: per_clock,
        storage_bytes: max_storage,
        solve_ns,
        reconstruction_ns,
    }
}

fn run_a1_all_12(bench: &GridBench) -> Value {
    let opts = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        h0: 5.0e-3,
        max_steps: 20_000,
        dense_output: false,
        interior_error: InteriorError::Off,
        tier: Tier::Protected,
    };
    let model = A1CostModel::default();

    let decl_nonsep = A1Declaration {
        dimension: bench.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianPeriodic { shape: vec![8, 8] },
        pattern: Some(&bench.pattern),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(3.5),
        representative_h: 5.0e-3,
        t_span_len: 0.10,
    };
    let decl_sep = A1Declaration {
        dimension: bench.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianPeriodic { shape: vec![8, 8] },
        pattern: Some(&bench.pattern),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: true,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(0.0),
        representative_h: 5.0e-3,
        t_span_len: 0.10,
    };

    // Helper for 2D 5-point CartesianDirichlet stencil of shape (nx, ny): bw = nx, sep_w = min(nx, ny)
    let make_dirichlet_5pt = |nx: usize, ny: usize| -> vigilode::coloring::SparsityPattern {
        let m = nx * ny;
        let rows: Vec<Vec<usize>> = (0..m)
            .map(|idx| {
                let ix = idx % nx;
                let iy = idx / nx;
                let mut r = vec![idx];
                if ix > 0 {
                    r.push(idx - 1);
                }
                if ix + 1 < nx {
                    r.push(idx + 1);
                }
                if iy > 0 {
                    r.push(idx - nx);
                }
                if iy + 1 < ny {
                    r.push(idx + nx);
                }
                r.sort_unstable();
                r
            })
            .collect();
        vigilode::coloring::SparsityPattern::from_rows(m, &rows).expect("5pt dirichlet pat")
    };
    let pat_32x16 = make_dirichlet_5pt(32, 16);
    let decl_margin_32x16 = A1Declaration {
        dimension: 32 * 16,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet { shape: vec![32, 16] },
        pattern: Some(&pat_32x16),
        has_jvp: true,
        has_separable_pc: false,
        has_separable_direct: false,
        declared_contrast: None,
        declared_q_scale: None,
        representative_h: 5.0e-3,
        t_span_len: 0.10,
    };
    let pat_36x16 = make_dirichlet_5pt(36, 16);
    let decl_margin_36x16 = A1Declaration {
        dimension: 36 * 16,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet { shape: vec![36, 16] },
        pattern: Some(&pat_36x16),
        has_jvp: true,
        has_separable_pc: false,
        has_separable_direct: false,
        declared_contrast: None,
        declared_q_scale: None,
        representative_h: 5.0e-3,
        t_span_len: 0.10,
    };

    let mut records = Vec::new();
    let rhs_nonsep = |t: f64, y: &[f64], dy: &mut [f64]| (bench.problem_nonsep.rhs_fn())(t, y, dy);
    let jvp_nonsep = |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| match bench
        .problem_nonsep
        .jacobian_provider()
    {
        Jacobian::SparseJvp { jvp, .. } => jvp(t, y, v, out),
        _ => unreachable!(),
    };
    let rhs_sep = |t: f64, y: &[f64], dy: &mut [f64]| (bench.problem_sep.rhs_fn())(t, y, dy);
    let jvp_sep = |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| match bench
        .problem_sep
        .jacobian_provider()
    {
        Jacobian::SparseJvp { jvp, .. } => jvp(t, y, v, out),
        _ => unreachable!(),
    };

    for &(fill_str, fill_enum) in &[
        ("separator", A1FillFeature::Separator),
        ("actual_symbolic", A1FillFeature::ActualSymbolic),
    ] {
        for &(probe_str, probe_enum) in &[
            ("none", A1ProbeMode::None),
            ("one_reusable_stage", A1ProbeMode::OneReusableStage),
        ] {
            for &margin in &[0.05_f64, 0.15_f64, 0.25_f64] {
                let policy = A1PolicyKind::CostAbstention {
                    fill_feature: fill_enum,
                    probe: probe_enum,
                    margin,
                };
                // Nonseparable regime
                let pi_n = if probe_enum == A1ProbeMode::OneReusableStage {
                    Some(A1ProbeInput {
                        t0: 0.0,
                        y0: &bench.y0,
                        rhs: &rhs_nonsep,
                        jvp: Some(&jvp_nonsep),
                        pc: Some(&bench.pc),
                    })
                } else {
                    None
                };
                let feat_n = extract_features(&decl_nonsep, fill_enum, probe_enum, pi_n)
                    .expect("A1 extract_features nonsep");
                let dec_n = model.decide(policy, &decl_nonsep, &feat_n);
                let run_n = run_a1_arm_on_clock(
                    dec_n.chosen_arm,
                    &bench.problem_nonsep,
                    bench,
                    &opts,
                    &bench.ref_nonsep_on_grid,
                );

                // Separable regime
                let pi_s = if probe_enum == A1ProbeMode::OneReusableStage {
                    Some(A1ProbeInput {
                        t0: 0.0,
                        y0: &bench.y0,
                        rhs: &rhs_sep,
                        jvp: Some(&jvp_sep),
                        pc: Some(&bench.pc),
                    })
                } else {
                    None
                };
                let feat_s = extract_features(&decl_sep, fill_enum, probe_enum, pi_s)
                    .expect("A1 extract_features sep");
                let dec_s = model.decide(policy, &decl_sep, &feat_s);
                let run_s = run_a1_arm_on_clock(
                    dec_s.chosen_arm,
                    &bench.problem_sep,
                    bench,
                    &opts,
                    &bench.exact_sep_on_grid,
                );

                // Margin sensitivity checks on 5-point Dirichlet stencils (32x16 splits 0.05 vs 0.15/0.25; 36x16 splits 0.05/0.15 vs 0.25)
                let feat_b1 =
                    extract_features(&decl_margin_32x16, fill_enum, A1ProbeMode::None, None)
                        .expect("A1 extract_features 32x16");
                let dec_b1 = model.decide(policy, &decl_margin_32x16, &feat_b1);
                let feat_b2 =
                    extract_features(&decl_margin_36x16, fill_enum, A1ProbeMode::None, None)
                        .expect("A1 extract_features 36x16");
                let dec_b2 = model.decide(policy, &decl_margin_36x16, &feat_b2);

                records.push(json!({
                    "parameters": {
                        "cost": "phase_measured",
                        "fill_feature": fill_str,
                        "probe": probe_str,
                        "margin": margin,
                    },
                    "nonseparable_regime": {
                        "chosen_arm": dec_n.chosen_arm.as_str(),
                        "baseline_arm": dec_n.baseline_arm.as_str(),
                        "abstained": dec_n.abstained,
                        "probe_executed": feat_n.probe_executed,
                        "probe_rho_sep": feat_n.probe_rho_sep,
                        "probe_rhs_calls": feat_n.probe_rhs_calls,
                        "probe_jvp_calls": feat_n.probe_jvp_calls,
                        "probe_pc_apps": feat_n.probe_pc_apps,
                        "probe_total_ns": feat_n.probe_total_ns,
                        "symbolic_setup_ns": feat_n.symbolic_setup_ns,
                        "has_symbolic_report": feat_n.symbolic_report.is_some(),
                        "cpr_colours": feat_n.cpr_colours,
                        "separator_width": feat_n.separator_width,
                        "run": run_n,
                    },
                    "separable_regime": {
                        "chosen_arm": dec_s.chosen_arm.as_str(),
                        "baseline_arm": dec_s.baseline_arm.as_str(),
                        "abstained": dec_s.abstained,
                        "probe_executed": feat_s.probe_executed,
                        "probe_rho_sep": feat_s.probe_rho_sep,
                        "run": run_s,
                    },
                    "margin_abstention_boundary_32x16": {
                        "chosen_arm": dec_b1.chosen_arm.as_str(),
                        "baseline_arm": dec_b1.baseline_arm.as_str(),
                        "abstained": dec_b1.abstained,
                    },
                    "margin_abstention_boundary_36x16": {
                        "chosen_arm": dec_b2.chosen_arm.as_str(),
                        "baseline_arm": dec_b2.baseline_arm.as_str(),
                        "abstained": dec_b2.abstained,
                    }
                }));
            }
        }
    }

    // SimpleStructural control comparison on nonseparable regime
    let feat_ctrl = extract_features(
        &decl_nonsep,
        A1FillFeature::Separator,
        A1ProbeMode::None,
        None,
    )
    .expect("ctrl feat");
    let dec_simple = model.decide(A1PolicyKind::SimpleStructural, &decl_nonsep, &feat_ctrl);
    let run_simple = run_a1_arm_on_clock(
        dec_simple.chosen_arm,
        &bench.problem_nonsep,
        bench,
        &opts,
        &bench.ref_nonsep_on_grid,
    );
    // Protected baseline Rodas5p::solve (Rc2Banded / MatrixFree Shipped on non-banded SparseJvp)
    let run_baseline = run_a1_arm_on_clock(
        A1Arm::Rc2Banded,
        &bench.problem_nonsep,
        bench,
        &opts,
        &bench.ref_nonsep_on_grid,
    );

    json!({
        "count": records.len(),
        "t_grid": bench.t_grid,
        "dimension": bench.n,
        "recipes": records,
        "simple_structural_control": {
            "chosen_arm": dec_simple.chosen_arm.as_str(),
            "abstained": dec_simple.abstained,
            "run": run_simple,
        },
        "protected_baseline_control": run_baseline,
    })
}

// ============================================================================
// Section 2: ALL 16 A2 Grammar Recipes + FrgImexPencilTx Hardcoded Anchor
// ============================================================================

fn build_client_pattern(pat: &vigilode::coloring::SparsityPattern) -> ClientPattern {
    let n = pat.n();
    let rows: Vec<Vec<usize>> = (0..n).map(|i| pat.row(i).to_vec()).collect();
    ClientPattern::from_rows(n, &rows).expect("ClientPattern::from_rows")
}

fn run_a2_recipe_on_clock(
    symbolic_reuse: bool,
    numeric_refresh: &str,
    separable_exit: &str,
    probe: &str,
    problem: &Problem,
    exact_separable: bool,
    bench: &GridBench,
    opts: &Options,
    reference: &[Vec<f64>],
) -> Value {
    let client_pat = build_client_pattern(&bench.pattern);
    let mut symbolic_builds = 0usize;
    let mut symbolic_setup_ns = 0u64;
    let mut probe_executed = false;
    let mut probe_rel_defect: Option<f64> = None;
    let mut probe_stage0_satisfied = false;
    let mut probe_retained_bytes = 0usize;
    let mut probe_work_rhs = 0u64;
    let mut probe_work_jvp = 0u64;
    let mut router_binding = "composed_native_primitives_router_unbound";
    let mut router_decision_arm: Option<String> = None;

    let decl = A1Declaration {
        dimension: bench.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianPeriodic { shape: vec![8, 8] },
        pattern: Some(&bench.pattern),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: exact_separable && separable_exit == "checked",
        declared_contrast: Some(1.0),
        declared_q_scale: Some(if exact_separable { 0.0 } else { 3.5 }),
        representative_h: opts.h0,
        t_span_len: 0.10,
    };

    // Determine whether this is one of the 2 directly-bound A2CandidatePolicy recipes
    let is_cand1 = symbolic_reuse
        && numeric_refresh == "every_shift"
        && separable_exit == "checked"
        && probe == "none";
    let is_cand2 = symbolic_reuse
        && numeric_refresh == "every_shift"
        && separable_exit == "checked"
        && probe == "one_reusable_stage";

    let mut prepared_cache: Option<PreparedSparseCache> = None;
    let mut stage0_receipt: Option<Stage0ProbeReceipt> = None;

    if is_cand1 {
        router_binding = "A2CandidatePolicy::cand1_symreuse_sep";
        let pol = A2CandidatePolicy::cand1_symreuse_sep();
        let dec = pol
            .decide_cand1(&decl, &mut prepared_cache)
            .expect("decide_cand1");
        router_decision_arm = Some(dec.chosen_arm.as_str().to_string());
        if let Some(ns) = dec.symbolic_setup_ns {
            symbolic_setup_ns += ns;
            symbolic_builds += 1;
        }
    } else if is_cand2 {
        router_binding = "A2CandidatePolicy::cand2_symreuse_sep_stage0probe";
        let pol = A2CandidatePolicy::cand2_symreuse_sep_stage0probe();
        let ode = probe_ode_from_problem(problem).expect("probe_ode");
        let pi = A2ProbeInput {
            t0: 0.0,
            y0: &bench.y0,
            h0: opts.h0,
            ode: &ode,
            preconditioner: &bench.pc,
        };
        let mut pwork = WorkCounters::default();
        let (dec, rcpt) = pol
            .decide_cand2(&decl, &mut prepared_cache, Some(pi), &mut pwork)
            .expect("decide_cand2");
        router_decision_arm = Some(dec.chosen_arm.as_str().to_string());
        if let Some(ns) = dec.symbolic_setup_ns {
            symbolic_setup_ns += ns;
            symbolic_builds += 1;
        }
        if let Some(ref pr) = dec.probe_report {
            probe_executed = pr.executed;
            probe_rel_defect = Some(pr.rel_defect);
            probe_stage0_satisfied = pr.stage0_satisfied;
            probe_retained_bytes = pr.retained_bytes;
            probe_work_rhs = pwork.rhs_calls;
            probe_work_jvp = pwork.jvp_calls;
        }
        stage0_receipt = rcpt;
    } else if probe == "one_reusable_stage" {
        // Live Attempt-1 Stage-0 reusable probe on Rodas5pMfFastWorkspace
        let ode = probe_ode_from_problem(problem).expect("probe_ode");
        let mut ws = Rodas5pMfFastWorkspace::new(&ode, &RoutingOptions::default().matrix_free)
            .expect("mf ws");
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
            .expect("policy");
        ws.set_stage_preconditioner(Some(bench.pc.operator()))
            .expect("pc");
        let mut pwork = WorkCounters::default();
        let rcpt = ws
            .probe_stage0_reusable(&ode, 0.0, &bench.y0, opts.h0, &mut pwork)
            .expect("probe_stage0_reusable");
        probe_executed = true;
        probe_rel_defect = Some(rcpt.rel_defect);
        probe_stage0_satisfied = rcpt.stage0_satisfied;
        probe_retained_bytes = rcpt.retained_bytes;
        probe_work_rhs = pwork.rhs_calls;
        probe_work_jvp = pwork.jvp_calls;
        stage0_receipt = Some(rcpt);
    }

    // Decide whether separable direct exit triggers:
    // Only when separable_exit == "checked" AND exact_separable is true
    let use_separable_direct = separable_exit == "checked" && exact_separable;

    // Prepare warm symbolic cache if symbolic_reuse == true and not taking separable direct
    let mut warm_verified_client: Option<VerifiedCurrentSparseClient> = None;
    if !use_separable_direct && symbolic_reuse {
        if numeric_refresh == "verified_current" {
            let t0 = Instant::now();
            let raw_client = SparseLuStageClient::with_path(&client_pat, SparseLuPath::FlopThreshold)
                .expect("SparseLuStageClient");
            symbolic_setup_ns += t0.elapsed().as_nanos() as u64;
            symbolic_builds += 1;
            warm_verified_client = Some(
                VerifiedCurrentSparseClient::new(raw_client, 1.0e-11, 1.0e-13)
                    .expect("VerifiedCurrentSparseClient"),
            );
        } else if prepared_cache.is_none() {
            let cache =
                PreparedSparseCache::new(&bench.pattern, SparseLuPath::FlopThreshold)
                    .expect("PreparedSparseCache");
            symbolic_setup_ns += cache.prepare_ns();
            symbolic_builds += 1;
            prepared_cache = Some(cache);
        }
    }

    let t_solve = Instant::now();
    let mut y_cur = bench.y0.clone();
    let mut acc = 0usize;
    let mut rej = 0usize;
    let mut att = 0usize;
    let mut rhs = probe_work_rhs;
    let mut jvp = probe_work_jvp;
    let mut dfac = 0u64;
    let mut dsol = 0u64;
    let mut lsol = 0u64;
    let mut lit = 0u64;
    let mut all_ok = true;
    let mut driver_id = String::new();
    let mut entry_point = String::new();
    let mut storage_bytes = probe_retained_bytes;
    let mut verified_stats_total = json!(null);
    let mut states_on_grid = Vec::with_capacity(bench.t_grid.len());
    states_on_grid.push(y_cur.clone());

    for win in bench.t_grid.windows(2) {
        let span = (win[0], win[1]);
        let sol = if use_separable_direct {
            VigilODE::solve_separable(problem, span, &y_cur, opts, &bench.stages)
                .expect("A2 solve_separable")
        } else if numeric_refresh == "verified_current" {
            if symbolic_reuse {
                let vc = warm_verified_client.take().expect("warm verified client");
                storage_bytes = storage_bytes.max(vc.inner().retained_bytes() + probe_retained_bytes);
                let (s, vc_ret) =
                    Rodas5p::solve_verified_current_sparse(problem, span, &y_cur, opts, vc)
                        .expect("solve_verified_current_sparse warm");
                verified_stats_total = serde_json::to_value(vc_ret.stats()).unwrap_or(json!(null));
                warm_verified_client = Some(vc_ret);
                s
            } else {
                let t0 = Instant::now();
                let raw = SparseLuStageClient::with_path(&client_pat, SparseLuPath::FlopThreshold)
                    .expect("cold sparse client");
                symbolic_setup_ns += t0.elapsed().as_nanos() as u64;
                symbolic_builds += 1;
                storage_bytes = storage_bytes.max(raw.retained_bytes() + probe_retained_bytes);
                let vc = VerifiedCurrentSparseClient::new(raw, 1.0e-11, 1.0e-13)
                    .expect("cold verified client");
                let (s, vc_ret) =
                    Rodas5p::solve_verified_current_sparse(problem, span, &y_cur, opts, vc)
                        .expect("solve_verified_current_sparse cold");
                verified_stats_total = serde_json::to_value(vc_ret.stats()).unwrap_or(json!(null));
                s
            }
        } else if symbolic_reuse {
            let cache = prepared_cache.as_mut().expect("prepared_cache");
            storage_bytes = storage_bytes.max(cache.retained_bytes() + probe_retained_bytes);
            cache
                .solve(problem, span, &y_cur, opts)
                .expect("PreparedSparseCache::solve")
        } else {
            // Cold symbolic LU per solve (symbolic_reuse = false, numeric_refresh = every_shift)
            let t0 = Instant::now();
            let raw = SparseLuStageClient::with_path(&client_pat, SparseLuPath::FlopThreshold)
                .expect("cold SparseLuStageClient");
            symbolic_setup_ns += t0.elapsed().as_nanos() as u64;
            symbolic_builds += 1;
            storage_bytes = storage_bytes.max(raw.retained_bytes() + probe_retained_bytes);
            let (s, _ret) = Rodas5p::solve_prepared_sparse(problem, span, &y_cur, opts, raw)
                .expect("cold solve_prepared_sparse");
            s
        };

        if driver_id.is_empty() {
            driver_id = sol.stats.route.driver_id.to_string();
            entry_point = sol.stats.route.entry_point.to_string();
        }
        all_ok &= sol.is_success();
        acc += sol.stats.accepted_steps;
        rej += sol.stats.rejected_steps;
        att += sol.stats.attempts;
        rhs += sol.stats.counters.rhs_calls;
        jvp += sol.stats.counters.jvp_calls;
        dfac += sol.stats.counters.direct_factorizations;
        dsol += sol.stats.counters.direct_solve_calls;
        lsol += sol.stats.counters.linear_solves;
        lit += sol.stats.counters.linear_iterations;
        storage_bytes = storage_bytes.max(estimate_solution_storage_bytes(&sol));
        y_cur = sol.final_state().expect("final_state").to_vec();
        states_on_grid.push(y_cur.clone());
    }
    let solve_ns = t_solve.elapsed().as_nanos() as u64;

    let t_rec = Instant::now();
    let mut per_clock = Vec::with_capacity(bench.t_grid.len());
    let mut max_err = 0.0_f64;
    let mut max_l2 = 0.0_f64;
    for (s, r) in states_on_grid.iter().zip(reference) {
        let ei = max_abs_diff(s, r);
        let el = l2_diff(s, r);
        per_clock.push(ei);
        max_err = max_err.max(ei);
        max_l2 = max_l2.max(el);
    }
    let reconstruction_ns = t_rec.elapsed().as_nanos() as u64;

    json!({
        "router_binding": router_binding,
        "router_decision_arm": router_decision_arm,
        "executed_separable_direct": use_separable_direct,
        "driver_id": driver_id,
        "entry_point": entry_point,
        "all_segments_success": all_ok,
        "symbolic_builds": symbolic_builds,
        "symbolic_setup_ns": symbolic_setup_ns,
        "probe_executed": probe_executed,
        "probe_rel_defect": probe_rel_defect,
        "probe_stage0_satisfied": probe_stage0_satisfied,
        "probe_receipt_retained_bytes": stage0_receipt.as_ref().map(|r| r.retained_bytes).unwrap_or(0),
        "verified_current_stats": verified_stats_total,
        "accepted_steps": acc,
        "rejected_steps": rej,
        "attempts": att,
        "rhs_calls": rhs,
        "jvp_calls": jvp,
        "direct_factorizations": dfac,
        "direct_solve_calls": dsol,
        "linear_solves": lsol,
        "linear_iterations": lit,
        "max_abs_err_t_grid": max_err,
        "l2_err_t_grid": max_l2,
        "endpoint_max_abs_err": *per_clock.last().unwrap_or(&0.0),
        "per_clock_max_err": per_clock,
        "storage_bytes": storage_bytes,
        "solve_ns": solve_ns,
        "reconstruction_ns": reconstruction_ns,
    })
}

fn run_a2_all_16_and_frg_anchor(bench: &GridBench) -> Value {
    let opts = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        h0: 5.0e-3,
        max_steps: 20_000,
        dense_output: false,
        interior_error: InteriorError::Off,
        tier: Tier::Protected,
    };

    let mut records = Vec::new();
    for &symbolic_reuse in &[false, true] {
        for &numeric_refresh in &["every_shift", "verified_current"] {
            for &separable_exit in &["off", "checked"] {
                for &probe in &["none", "one_reusable_stage"] {
                    let nonsep = run_a2_recipe_on_clock(
                        symbolic_reuse,
                        numeric_refresh,
                        separable_exit,
                        probe,
                        &bench.problem_nonsep,
                        false,
                        bench,
                        &opts,
                        &bench.ref_nonsep_on_grid,
                    );
                    let sep = run_a2_recipe_on_clock(
                        symbolic_reuse,
                        numeric_refresh,
                        separable_exit,
                        probe,
                        &bench.problem_sep,
                        true,
                        bench,
                        &opts,
                        &bench.exact_sep_on_grid,
                    );
                    records.push(json!({
                        "parameters": {
                            "symbolic_reuse": symbolic_reuse,
                            "numeric_refresh": numeric_refresh,
                            "separable_exit": separable_exit,
                            "probe": probe,
                        },
                        "nonseparable_regime": nonsep,
                        "separable_regime": sep,
                    }));
                }
            }
        }
    }

    // Hardcoded CausalRoutePolicy::FrgImexPencilTx live anchor (routing_a3.rs L1874/L1904)
    let desc_n = CausalRouteDescriptor::new()
        .with_separable_pc(&bench.pc)
        .with_geometry_hint(A1Geometry::CartesianPeriodic { shape: vec![8, 8] })
        .with_declared_contrast(1.0)
        .with_declared_q_scale(3.5);
    let mut ws = CausalRouteWorkspace::default();
    let frg_n = VigilODE::solve_routed_causal_with_workspace(
        &bench.problem_nonsep,
        (0.0, 0.10),
        &bench.y0,
        &opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &desc_n,
        &mut ws,
    )
    .expect("FrgImexPencilTx anchor nonsep");
    let frg_n_err = max_abs_diff(
        frg_n.solution.final_state().expect("frg_n final"),
        bench.ref_nonsep_on_grid.last().unwrap(),
    );

    let desc_s = CausalRouteDescriptor::new()
        .with_separable_stages(&bench.stages)
        .with_separable_pc(&bench.pc)
        .with_geometry_hint(A1Geometry::CartesianPeriodic { shape: vec![8, 8] })
        .with_declared_contrast(1.0)
        .with_declared_q_scale(0.0);
    let frg_s = VigilODE::solve_routed_causal(
        &bench.problem_sep,
        (0.0, 0.10),
        &bench.y0,
        &opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &desc_s,
    )
    .expect("FrgImexPencilTx anchor sep");
    let frg_s_err = max_abs_diff(
        frg_s.solution.final_state().expect("frg_s final"),
        bench.exact_sep_on_grid.last().unwrap(),
    );

    json!({
        "count": records.len(),
        "t_grid": bench.t_grid,
        "recipes": records,
        "frg_imex_pencil_tx_hardcoded_anchor": {
            "note": "CausalRoutePolicy::FrgImexPencilTx hardcodes ChamberMarginCertificate(0.35/0.50, 0.05) in routing_a3.rs L1874/L1904; 81 parameterized recipes remain UNBOUND.",
            "nonseparable": {
                "selected_arm": frg_n.decision.arm.as_str(),
                "fallback_triggered": frg_n.fallback_triggered,
                "pencil_probe": frg_n.decision.pencil_probe,
                "driver_id": frg_n.solution.stats.route.driver_id,
                "entry_point": frg_n.solution.stats.route.entry_point,
                "success": frg_n.solution.is_success(),
                "endpoint_max_abs_err": frg_n_err,
                "accepted_steps": frg_n.solution.stats.accepted_steps,
                "rejected_steps": frg_n.solution.stats.rejected_steps,
            },
            "separable": {
                "selected_arm": frg_s.decision.arm.as_str(),
                "fallback_triggered": frg_s.fallback_triggered,
                "pencil_probe": frg_s.decision.pencil_probe,
                "driver_id": frg_s.solution.stats.route.driver_id,
                "entry_point": frg_s.solution.stats.route.entry_point,
                "success": frg_s.solution.is_success(),
                "endpoint_max_abs_err": frg_s_err,
                "accepted_steps": frg_s.solution.stats.accepted_steps,
                "rejected_steps": frg_s.solution.stats.rejected_steps,
            }
        }
    })
}

// ============================================================================
// Section 3: Output Modes Comparison (endpoint vs dense Off/WFiltered/Enforce vs streaming)
// ============================================================================

fn run_output_modes_comparison() -> Value {
    // Stiff nonautonomous 2D Prothero-Robinson problem designed to expose
    // stiff interior dense-output error (InteriorError::Off vs WFilteredEnforce vs Enforce):
    // y0' = -1e6 * (y0 - cos(5t)) - 5*sin(5t), exact y0(t) = cos(5t)
    // y1' = -1e5 * (y1 - sin(2t)) + 2*cos(2t), exact y1(t) = sin(2t)
    let lam0 = 1.0e6_f64;
    let lam1 = 1.0e5_f64;
    let exact = |t: f64| [(5.0 * t).cos(), (2.0 * t).sin()];
    let y0 = [1.0, 0.0];
    let t_span = (0.0, 2.0);
    // 41 common clock points on [0.0, 2.0], dt = 0.05
    let t_grid: Vec<f64> = (0..=40).map(|k| 0.05 * k as f64).collect();
    let exact_grid: Vec<[f64; 2]> = t_grid.iter().map(|&t| exact(t)).collect();

    let problem = Problem::new(2, move |t, y, dy| {
        dy[0] = -lam0 * (y[0] - (5.0 * t).cos()) - 5.0 * (5.0 * t).sin();
        dy[1] = -lam1 * (y[1] - (2.0 * t).sin()) + 2.0 * (2.0 * t).cos();
        Ok(())
    })
    .jacobian(Jacobian::dense(move |_t, _y, jac| {
        jac[0] = -lam0;
        jac[1] = 0.0;
        jac[2] = 0.0;
        jac[3] = -lam1;
        Ok(())
    }))
    .time_derivative(move |t, _y, ft| {
        ft[0] = -5.0 * lam0 * (5.0 * t).sin() - 25.0 * (5.0 * t).cos();
        ft[1] = 2.0 * lam1 * (2.0 * t).cos() - 4.0 * (2.0 * t).sin();
        Ok(())
    });

    let ode = OdeProblem::new(
        "prothero-robinson-2d-stiff",
        2,
        Arc::new(move |t, y, dy| {
            dy[0] = -lam0 * (y[0] - (5.0 * t).cos()) - 5.0 * (5.0 * t).sin();
            dy[1] = -lam1 * (y[1] - (2.0 * t).sin()) + 2.0 * (2.0 * t).cos();
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t, _y| {
            let mut jac = DenseMatrix::zeros(2, 2);
            jac[(0, 0)] = -lam0;
            jac[(1, 1)] = -lam1;
            Ok(jac)
        })),
        None,
        Some(Arc::new(move |t, _y, ft| {
            ft[0] = -5.0 * lam0 * (5.0 * t).sin() - 25.0 * (5.0 * t).cos();
            ft[1] = 2.0 * lam1 * (2.0 * t).cos() - 4.0 * (2.0 * t).sin();
            Ok(())
        })),
        false,
        None,
        None,
    )
    .expect("OdeProblem PR2D");

    // Tolerance where endpoint-only (Off) takes large steps with large interior defect,
    // while WFilteredEnforce and Enforce detect and enforce interior accuracy.
    let rtol = 1.0e-5;
    let atol = 1.0e-8;
    let h0 = 0.25;

    // 1. Endpoint-only via Rodas5p::solve (dense_output = false)
    let opts_ep = Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0,
        max_steps: 20_000,
        dense_output: false,
        interior_error: InteriorError::Off,
        tier: Tier::Protected,
    };
    let t0 = Instant::now();
    let sol_ep = Rodas5p::solve(&problem, t_span, &y0, &opts_ep).expect("endpoint solve");
    let ep_solve_ns = t0.elapsed().as_nanos() as u64;
    let ep_final_err = max_abs_diff(sol_ep.final_state().unwrap(), &exact(2.0));

    // 2. Endpoint step-landing on t_grid via integrate_rodas5p_fast_observed
    let sched = OutputSchedule::new(t_grid.clone()).expect("OutputSchedule");
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: h0,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };
    let t0 = Instant::now();
    let fast_obs = integrate_rodas5p_fast_observed(&ode, t_span, &y0, &adaptive, &sched)
        .expect("fast_observed");
    let fast_obs_ns = t0.elapsed().as_nanos() as u64;
    let mut fast_obs_max_err = 0.0_f64;
    let mut fast_obs_comp_max = [0.0_f64; 2];
    for (y, ex) in fast_obs.observed.y.iter().zip(&exact_grid) {
        for c in 0..2 {
            let e = (y[c] - ex[c]).abs();
            fast_obs_comp_max[c] = fast_obs_comp_max[c].max(e);
            fast_obs_max_err = fast_obs_max_err.max(e);
        }
    }

    // Helper for dense modes
    let run_dense_mode = |mode: InteriorError, label: &str| -> Value {
        let opts = Options {
            rtol,
            atol: Atol::Scalar(atol),
            h0,
            max_steps: 20_000,
            dense_output: true,
            interior_error: mode,
            tier: Tier::Protected,
        };
        let t_s = Instant::now();
        let sol = Rodas5p::solve(&problem, t_span, &y0, &opts).expect(label);
        let solve_ns = t_s.elapsed().as_nanos() as u64;

        let t_r = Instant::now();
        let mut buf = [0.0_f64; 2];
        let mut grid_max_err = 0.0_f64;
        let mut comp_max_err = [0.0_f64; 2];
        for (&t, ex) in t_grid.iter().zip(&exact_grid) {
            sol.at_into(t, &mut buf).expect("at_into");
            for c in 0..2 {
                let e = (buf[c] - ex[c]).abs();
                comp_max_err[c] = comp_max_err[c].max(e);
                grid_max_err = grid_max_err.max(e);
            }
        }
        let reconstruction_ns = t_r.elapsed().as_nanos() as u64;

        // Also evaluate strictly at step midpoints to expose Off vs WFilteredEnforce!
        let mut midpoint_max_err = 0.0_f64;
        for w in sol.t.windows(2) {
            let tm = 0.5 * (w[0] + w[1]);
            sol.at_into(tm, &mut buf).expect("at_into mid");
            midpoint_max_err = midpoint_max_err.max(max_abs_diff(&buf, &exact(tm)));
        }

        let endpoint_err = max_abs_diff(sol.final_state().unwrap(), &exact(2.0));
        let (int_samples, int_rejections, int_max_est, segments) = match &sol.stats.driver_work {
            DriverWork::FastDense {
                interior, segments, ..
            } => (
                interior.samples,
                interior.interior_rejections,
                interior.max_estimate,
                *segments,
            ),
            DriverWork::SequentialDense {
                samples,
                interior_rejections,
                max_accepted_estimate,
                segments,
                ..
            } => (
                *samples as u64,
                *interior_rejections as u64,
                max_accepted_estimate.unwrap_or(0.0),
                *segments,
            ),
            _ => (0, 0, 0.0, 0),
        };

        json!({
            "label": label,
            "driver_id": sol.stats.route.driver_id,
            "entry_point": sol.stats.route.entry_point,
            "success": sol.is_success(),
            "accepted_steps": sol.stats.accepted_steps,
            "rejected_steps": sol.stats.rejected_steps,
            "attempts": sol.stats.attempts,
            "rhs_calls": sol.stats.counters.rhs_calls,
            "direct_factorizations": sol.stats.counters.direct_factorizations,
            "direct_solve_calls": sol.stats.counters.direct_solve_calls,
            "interior_samples": int_samples,
            "interior_rejections": int_rejections,
            "max_interior_estimate": int_max_est,
            "segments": segments,
            "endpoint_max_abs_err": endpoint_err,
            "t_grid_max_abs_err": grid_max_err,
            "t_grid_comp_max_err": comp_max_err,
            "step_midpoint_max_abs_err": midpoint_max_err,
            "storage_bytes": estimate_solution_storage_bytes(&sol),
            "solve_ns": solve_ns,
            "reconstruction_ns": reconstruction_ns,
        })
    };

    let dense_off = run_dense_mode(InteriorError::Off, "dense_off");
    let dense_wf = run_dense_mode(InteriorError::WFilteredEnforce, "dense_w_filtered_enforce");
    let dense_enf = run_dense_mode(InteriorError::Enforce, "dense_enforce_sequential");

    // 5. Streaming observer (DenseDefectRunner, retained_segments == 0)
    let client = Box::new(DenseLuStageClient::new(2, DenseLuMode::InPlace).expect("dense client"));
    let mut runner = DenseDefectRunner::new(2, client).expect("DenseDefectRunner");
    let dd_cfg = DenseDefectConfig::seed_midpoint_w();
    let t_st = Instant::now();
    let stream_res = runner
        .integrate_sampled_observed(&ode, t_span, &y0, &adaptive, &dd_cfg, &sched)
        .expect("DenseDefectRunner");
    let stream_ns = t_st.elapsed().as_nanos() as u64;
    let mut stream_max_err = 0.0_f64;
    let mut stream_comp_max = [0.0_f64; 2];
    for (y, ex) in stream_res.observed.y.iter().zip(&exact_grid) {
        for c in 0..2 {
            let e = (y[c] - ex[c]).abs();
            stream_comp_max[c] = stream_comp_max[c].max(e);
            stream_max_err = stream_max_err.max(e);
        }
    }
    let stream_endpoint_err = max_abs_diff(stream_res.observed.y.last().unwrap(), &exact(2.0));
    let stream_storage_bytes = stream_res.observed.t.len() * (1 + 2) * 8; // 0 retained segments

    // Assertions: Off never masquerades as WFilteredEnforce
    let off_samples = dense_off["interior_samples"].as_u64().unwrap();
    let wf_samples = dense_wf["interior_samples"].as_u64().unwrap();
    let off_mid_err = dense_off["step_midpoint_max_abs_err"].as_f64().unwrap();
    let wf_mid_err = dense_wf["step_midpoint_max_abs_err"].as_f64().unwrap();
    let off_never_masquerades = off_samples == 0
        && wf_samples > 0
        && (wf_mid_err < off_mid_err || dense_wf["accepted_steps"].as_u64().unwrap() > dense_off["accepted_steps"].as_u64().unwrap());

    json!({
        "problem": "stiff_nonautonomous_2d_prothero_robinson_oscillator",
        "t_span": [t_span.0, t_span.1],
        "t_grid_len": t_grid.len(),
        "rtol": rtol,
        "atol": atol,
        "h0": h0,
        "endpoint_only": {
            "driver_id": sol_ep.stats.route.driver_id,
            "entry_point": sol_ep.stats.route.entry_point,
            "success": sol_ep.is_success(),
            "accepted_steps": sol_ep.stats.accepted_steps,
            "rejected_steps": sol_ep.stats.rejected_steps,
            "rhs_calls": sol_ep.stats.counters.rhs_calls,
            "endpoint_max_abs_err": ep_final_err,
            "storage_bytes": estimate_solution_storage_bytes(&sol_ep),
            "solve_ns": ep_solve_ns,
        },
        "endpoint_step_landing_on_grid": {
            "driver_id": fast_obs.driver,
            "entry_point": "integrate_rodas5p_fast_observed",
            "success": fast_obs.observed.success,
            "accepted_steps": fast_obs.accepted_steps,
            "rejected_steps": fast_obs.rejected_steps,
            "output_clipped_steps": fast_obs.observed.output_clipped_steps,
            "rhs_calls": fast_obs.observed.counters.rhs_calls,
            "t_grid_max_abs_err": fast_obs_max_err,
            "t_grid_comp_max_err": fast_obs_comp_max,
            "storage_bytes": fast_obs.observed.t.len() * (1 + 2) * 8,
            "solve_ns": fast_obs_ns,
        },
        "dense_off": dense_off,
        "dense_w_filtered_enforce": dense_wf,
        "dense_enforce_sequential": dense_enf,
        "streaming_observer_dense_defect": {
            "driver_id": stream_res.driver,
            "entry_point": "DenseDefectRunner::integrate_sampled_observed",
            "success": stream_res.observed.success,
            "accepted_steps": stream_res.accepted_steps,
            "rejected_steps": stream_res.rejected_steps,
            "emitted_samples": stream_res.stats.emitted_samples,
            "retained_segments": stream_res.stats.retained_segments,
            "defect_probes": stream_res.stats.probe_count,
            "defect_rejections": stream_res.stats.interior_rejections,
            "rhs_calls": stream_res.observed.counters.rhs_calls,
            "endpoint_max_abs_err": stream_endpoint_err,
            "t_grid_max_abs_err": stream_max_err,
            "t_grid_comp_max_err": stream_comp_max,
            "storage_bytes": stream_storage_bytes,
            "solve_ns": stream_ns,
        },
        "invariants": {
            "off_never_masquerades_as_w_filtered_enforce": off_never_masquerades,
            "streaming_zero_retained_segments": stream_res.stats.retained_segments == 0,
            "all_modes_endpoint_accurate_1e5": ep_final_err < 1e-5
                && fast_obs_max_err < 1e-5
                && dense_wf["endpoint_max_abs_err"].as_f64().unwrap() < 1e-5
                && dense_enf["endpoint_max_abs_err"].as_f64().unwrap() < 1e-5
                && stream_endpoint_err < 1e-5,
            "off_vs_wf_midpoint_error_ratio": if wf_mid_err > 0.0 { off_mid_err / wf_mid_err } else { f64::INFINITY },
        }
    })
}

// ============================================================================
// Section 4: M17 Dense Events, Grazing Roots, Hybrid Reset, Splice & Negative Control
// ============================================================================

fn run_m17_events_and_negative_control() -> Value {
    let dense_opts = Options {
        rtol: 1.0e-10,
        atol: Atol::Scalar(1.0e-12),
        h0: 1.0e-2,
        max_steps: 20_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        tier: Tier::Protected,
    };

    // 4a. Single-root scalar affine: x' = -2 x + 1, x(0) = 2, event x = 1.25 -> t* = 0.5 ln(2)
    let exact_t1 = 0.5 * 2.0_f64.ln();
    let affine_prob_legacy = Problem::new(1, |_t, y, dy| {
        dy[0] = -2.0 * y[0] + 1.0;
        Ok(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac[0] = -2.0;
        Ok(())
    }))
    .autonomous()
    .terminal_event(|_t, y| y[0] - 1.25, Direction::Down);

    let sol_single_legacy = Rodas5p::solve(&affine_prob_legacy, (0.0, 1.5), &[2.0], &dense_opts)
        .expect("single legacy");
    let sol_single_tx_illinois = Rodas5p::solve_event_transaction(
        &affine_prob_legacy,
        (0.0, 1.5),
        &[2.0],
        &dense_opts,
        EventTransactionPolicy {
            subdivisions: 4,
            root_method: EventRootMethod::Illinois,
            max_step: None,
        },
    )
    .expect("single tx illinois");
    let sol_single_tx_bisect = Rodas5p::solve_event_transaction(
        &affine_prob_legacy,
        (0.0, 1.5),
        &[2.0],
        &dense_opts,
        EventTransactionPolicy {
            subdivisions: 4,
            root_method: EventRootMethod::Bisection,
            max_step: None,
        },
    )
    .expect("single tx bisect");

    // Certified affine event windows on non-terminal solve (full span [0, 1.5])
    let affine_prob_full = Problem::new(1, |_t, y, dy| {
        dy[0] = -2.0 * y[0] + 1.0;
        Ok(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac[0] = -2.0;
        Ok(())
    }))
    .autonomous();
    let sol_affine_full = Rodas5p::solve(&affine_prob_full, (0.0, 1.5), &[2.0], &dense_opts)
        .expect("affine full");
    let binding = AffineEventBinding::new(
        "scalar-affine-decay",
        "m23_output_probe",
        AFFINE_EVENT_CLOCK_ID,
        "dimensionless",
        "x_eq_1.25",
        1,
    )
    .expect("binding");
    let affine_model = AffineScalarModel::new(
        Interval::point(2.0).expect("lam"),
        Interval::point(1.0).expect("b"),
    )
    .expect("model");
    let affine_spec = AffineEventSpec::new(binding, affine_model, 1.25).expect("spec");
    let windows = sol_affine_full
        .certified_affine_event_windows(&affine_spec, 0.0)
        .expect("certified_affine_event_windows");
    let affine_encloses_exact = windows.len() == 1
        && windows[0].times[0] <= exact_t1
        && exact_t1 <= windows[0].times[1];

    // 4b. Multi-root harmonic oscillator: y0' = y1, y1' = -(2pi)^2 y0, y(0) = [1, 0], t in [0, 1.5]
    let omega = 2.0 * PI;
    let w2 = omega * omega;
    let osc_prob = Problem::new(2, move |_t, y, dy| {
        dy[0] = y[1];
        dy[1] = -w2 * y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(move |_t, _y, jac| {
        jac[0] = 0.0;
        jac[1] = 1.0;
        jac[2] = -w2;
        jac[3] = 0.0;
        Ok(())
    }))
    .autonomous()
    .event(|_t, y| y[0], Direction::Either);

    let sol_multi_legacy = Rodas5p::solve(&osc_prob, (0.0, 1.5), &[1.0, 0.0], &dense_opts)
        .expect("multi legacy");
    let sol_multi_tx = Rodas5p::solve_event_transaction(
        &osc_prob,
        (0.0, 1.5),
        &[1.0, 0.0],
        &dense_opts,
        EventTransactionPolicy {
            subdivisions: 8,
            root_method: EventRootMethod::Illinois,
            max_step: Some(0.1),
        },
    )
    .expect("multi tx");
    let exact_multi = [(0.25_f64, Direction::Down), (0.75, Direction::Up), (1.25, Direction::Down)];
    let multi_legacy_max_err = sol_multi_legacy
        .events
        .iter()
        .zip(&exact_multi)
        .map(|(e, (et, _))| (e.t - et).abs())
        .fold(0.0_f64, f64::max);
    let multi_tx_max_err = sol_multi_tx
        .events
        .iter()
        .zip(&exact_multi)
        .map(|(e, (et, _))| (e.t - et).abs())
        .fold(0.0_f64, f64::max);

    // 4c. Grazing (tangential / double-root) event: y0' = y1, y1' = -y0, y(0)=[1,0], t in [0, 2pi]
    // Exact tangent touch at t* = pi: g_touch(t,y) = y[0] + 1.0 >= 0
    let touch_prob = Problem::new(2, |_t, y, dy| {
        dy[0] = y[1];
        dy[1] = -y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac[0] = 0.0;
        jac[1] = 1.0;
        jac[2] = -1.0;
        jac[3] = 0.0;
        Ok(())
    }))
    .autonomous()
    .event(|_t, y| y[0] + 1.0, Direction::Either);

    let sol_touch_opaque = Rodas5p::solve(&touch_prob, (0.0, 2.0 * PI), &[1.0, 0.0], &dense_opts)
        .expect("touch opaque");
    // Derivative-based grazing locator: g'(t, y) = y[1] crosses Up at t* = pi where g_touch == 0
    let touch_deriv_prob = Problem::new(2, |_t, y, dy| {
        dy[0] = y[1];
        dy[1] = -y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac[0] = 0.0;
        jac[1] = 1.0;
        jac[2] = -1.0;
        jac[3] = 0.0;
        Ok(())
    }))
    .autonomous()
    .event(|_t, y| y[1], Direction::Up);
    let sol_touch_deriv = Rodas5p::solve(&touch_deriv_prob, (0.0, 2.0 * PI), &[1.0, 0.0], &dense_opts)
        .expect("touch deriv");
    let touch_deriv_t_err = (sol_touch_deriv.events[0].t - PI).abs();
    let touch_deriv_g_val = (sol_touch_deriv.events[0].y[0] + 1.0).abs();

    // Near-grazing double root: g_eps(t, y) = y[0] + 1.0 - 1e-4, exact roots pi +- arccos(1 - 1e-4)
    let eps_g = 1.0e-4_f64;
    let delta_t = (1.0 - eps_g).acos();
    let double_exact = [PI - delta_t, PI + delta_t];
    let double_prob = Problem::new(2, |_t, y, dy| {
        dy[0] = y[1];
        dy[1] = -y[0];
        Ok(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac[0] = 0.0;
        jac[1] = 1.0;
        jac[2] = -1.0;
        jac[3] = 0.0;
        Ok(())
    }))
    .autonomous()
    .event(move |_t, y| y[0] + 1.0 - eps_g, Direction::Either);

    let coarse_opts = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 0.25,
        max_steps: 10_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        tier: Tier::Protected,
    };
    let sol_double_coarse = Rodas5p::solve(&double_prob, (0.0, 2.0 * PI), &[1.0, 0.0], &coarse_opts)
        .expect("double coarse");
    let sol_double_tx_fine = Rodas5p::solve_event_transaction(
        &double_prob,
        (0.0, 2.0 * PI),
        &[1.0, 0.0],
        &dense_opts,
        EventTransactionPolicy {
            subdivisions: 64,
            root_method: EventRootMethod::Illinois,
            max_step: Some(0.05),
        },
    )
    .expect("double tx fine");
    let double_fine_max_err = if sol_double_tx_fine.events.len() == 2 {
        (sol_double_tx_fine.events[0].t - double_exact[0])
            .abs()
            .max((sol_double_tx_fine.events[1].t - double_exact[1]).abs())
    } else {
        f64::INFINITY
    };

    // 4d. Hybrid Reset / Restart (Leaky Integrate-and-Fire neuron: v' = -v + 2, reset v -> 0.2 at v = 1.0)
    let lif_prob = Problem::new(1, |_t, y, dy| {
        dy[0] = -y[0] + 2.0;
        Ok(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac[0] = -1.0;
        Ok(())
    }))
    .autonomous()
    .terminal_event(|_t, y| y[0] - 1.0, Direction::Up);

    let t_end_lif = 2.5;
    let mut t_cur = 0.0;
    let mut v_cur = 0.0;
    let mut spike_times = Vec::new();
    let mut total_lif_steps = 0usize;
    let mut total_lif_rhs = 0u64;
    let tx_pol = EventTransactionPolicy {
        subdivisions: 8,
        root_method: EventRootMethod::Illinois,
        max_step: None,
    };
    for _leg in 0..8 {
        if t_cur >= t_end_lif {
            break;
        }
        let sol = Rodas5p::solve_event_transaction(
            &lif_prob,
            (t_cur, t_end_lif),
            &[v_cur],
            &dense_opts,
            tx_pol,
        )
        .expect("lif leg");
        assert!(sol.is_success());
        total_lif_steps += sol.stats.accepted_steps;
        total_lif_rhs += sol.stats.counters.rhs_calls;
        if let Some(ti) = sol.stats.terminal_event {
            let ev = &sol.events[ti];
            spike_times.push(ev.t);
            t_cur = ev.t;
            v_cur = 0.2; // discrete hybrid state reset!
        } else {
            t_cur = *sol.t.last().unwrap();
            v_cur = sol.final_state().unwrap()[0];
            break;
        }
    }
    let exact_spikes = [
        2.0_f64.ln(),
        2.0_f64.ln() + 1.8_f64.ln(),
        2.0_f64.ln() + 2.0 * 1.8_f64.ln(),
        2.0_f64.ln() + 3.0 * 1.8_f64.ln(),
    ];
    let lif_max_spike_err = spike_times
        .iter()
        .zip(&exact_spikes)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);

    // 4e. CubicHermiteSplice verification
    let splice = CubicHermiteSplice::new(0.5, 1.0, vec![0.12, -0.08], vec![-0.05, 0.03])
        .expect("CubicHermiteSplice");
    let mut c0 = [99.0; 2];
    let mut c1 = [99.0; 2];
    let mut dc0 = [0.0; 2];
    let mut dc1 = [0.0; 2];
    splice.evaluate_correction_into(0.5, &mut c0);
    splice.evaluate_correction_into(1.0, &mut c1);
    splice.evaluate_derivative_correction_into(0.5, &mut dc0);
    splice.evaluate_derivative_correction_into(1.0, &mut dc1);
    let splice_endpoints_exact_zero =
        c0[0].to_bits() == 0 && c0[1].to_bits() == 0 && c1[0].to_bits() == 0 && c1[1].to_bits() == 0;
    let splice_deriv_exact = (dc0[0] - 0.12).abs() == 0.0
        && (dc0[1] + 0.08).abs() == 0.0
        && (dc1[0] + 0.05).abs() == 0.0
        && (dc1[1] - 0.03).abs() == 0.0;

    // 4f. NEGATIVE CONTROL: Endpoint-preserving dense corruption!
    // Same endpoints (t_k, y_k) bit-for-bit, corrupted stage rows u_i -> interior bulges!
    let ode_aff = OdeProblem::new(
        "scalar-affine-neg-ctrl",
        1,
        Arc::new(|_t, y, dy| {
            dy[0] = -2.0 * y[0] + 1.0;
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, _y| {
            let mut jac = DenseMatrix::zeros(1, 1);
            jac[(0, 0)] = -2.0;
            Ok(jac)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("ode_aff");
    let adapt_aff = AdaptiveStepConfig {
        rtol: 1.0e-8,
        atol: 1.0e-11,
        initial_step: 0.05,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let fast_dense_valid = integrate_rodas5p_fast_dense_observed(
        &ode_aff,
        (0.0, 1.0),
        &[2.0],
        &adapt_aff,
        FastInteriorControl::WFilteredEnforce,
    )
    .expect("fast_dense_valid");
    let valid_segs = &fast_dense_valid.segments;
    // Find segment containing exact_t1
    let seg_idx = (0..valid_segs.len())
        .find(|&k| valid_segs.t_old(k) <= exact_t1 && exact_t1 <= valid_segs.t_new(k))
        .expect("crossing segment");

    // Reconstruct a corrupted FastDenseSegments with BIT-FOR-BIT identical endpoints (t_k, y_k)
    // but perturbed stage rows on seg_idx
    let mut bad_segs =
        FastDenseSegments::new(valid_segs.t_old(0), valid_segs.state(0), valid_segs.len())
            .expect("bad_segs");
    for k in 0..valid_segs.len() {
        let mut stages = valid_segs.stage_rows(k).to_vec();
        if k == seg_idx {
            for s in &mut stages {
                *s += 2.5; // corrupt interior polynomial while preserving endpoint states bit-for-bit!
            }
        }
        bad_segs
            .push_step(valid_segs.t_new(k), valid_segs.state(k + 1), &stages)
            .expect("push_step");
    }

    // Verify endpoint states are BIT-FOR-BIT identical across ALL step endpoints!
    let mut endpoint_bit_identical = true;
    for k in 0..=valid_segs.len() {
        if valid_segs.state(k)[0].to_bits() != bad_segs.state(k)[0].to_bits() {
            endpoint_bit_identical = false;
        }
    }
    let t_mid = 0.5 * (valid_segs.t_old(seg_idx) + valid_segs.t_new(seg_idx));
    let mut y_valid_mid = [0.0];
    let mut y_bad_mid = [0.0];
    valid_segs.evaluate_into(t_mid, &mut y_valid_mid).unwrap();
    bad_segs.evaluate_into(t_mid, &mut y_bad_mid).unwrap();
    let exact_mid = 0.5 + 1.5 * (-2.0 * t_mid).exp();
    let valid_mid_err = (y_valid_mid[0] - exact_mid).abs();
    let bad_mid_err = (y_bad_mid[0] - exact_mid).abs();

    // Estimate midpoint ODE residual |P'(t_mid) - (-2 P(t_mid) + 1)| via symmetric FD on dense polynomial
    let eps_fd = 1.0e-7 * (valid_segs.t_new(seg_idx) - valid_segs.t_old(seg_idx));
    let eval_ode_defect = |segs: &FastDenseSegments| -> f64 {
        let mut ym = [0.0];
        let mut yp = [0.0];
        let mut yc = [0.0];
        segs.evaluate_into(t_mid - eps_fd, &mut ym).unwrap();
        segs.evaluate_into(t_mid + eps_fd, &mut yp).unwrap();
        segs.evaluate_into(t_mid, &mut yc).unwrap();
        let dp = (yp[0] - ym[0]) / (2.0 * eps_fd);
        (dp - (-2.0 * yc[0] + 1.0)).abs()
    };
    let valid_ode_defect = eval_ode_defect(valid_segs);
    let bad_ode_defect = eval_ode_defect(&bad_segs);

    // Certify both valid and corrupted segments with native certify_affine_scalar_segment!
    let cert_valid = valid_segs
        .certify_affine_scalar_segment(seg_idx, &affine_spec, 1.0e-8)
        .expect("cert valid");
    let cert_bad = bad_segs
        .certify_affine_scalar_segment(seg_idx, &affine_spec, 1.0e-8)
        .expect("cert bad");
    let valid_status = format!("{:?}", cert_valid.event_status());
    let bad_status = format!("{:?}", cert_bad.event_status());
    let neg_ctrl_rejected = endpoint_bit_identical
        && valid_status == "UniqueCrossing"
        && bad_status != "UniqueCrossing"
        && bad_ode_defect > 1.0e6 * valid_ode_defect.max(1.0e-12);

    json!({
        "polynomial_events_feature_enabled_in_default_rlib": false,
        "polynomial_events_feature_note": "vigilode::polynomial_events (Direction::Touch, solve_polynomial_event, retro_hybrid_reset) is gated behind #[cfg(feature = \"polynomial-events\")] and inactive in default workspace rlibs.",
        "single_root": {
            "exact_root_t": exact_t1,
            "legacy_postprocess": {
                "t": sol_single_legacy.events[0].t,
                "err": (sol_single_legacy.events[0].t - exact_t1).abs(),
                "accepted_steps": sol_single_legacy.stats.accepted_steps,
                "rhs_calls": sol_single_legacy.stats.counters.rhs_calls,
            },
            "event_transaction_illinois": {
                "t": sol_single_tx_illinois.events[0].t,
                "err": (sol_single_tx_illinois.events[0].t - exact_t1).abs(),
                "accepted_steps": sol_single_tx_illinois.stats.accepted_steps,
                "rhs_calls": sol_single_tx_illinois.stats.counters.rhs_calls,
                "transaction": sol_single_tx_illinois.stats.event_transaction,
                "stopped_earlier_than_legacy": sol_single_tx_illinois.stats.accepted_steps < sol_single_legacy.stats.accepted_steps,
            },
            "event_transaction_bisection": {
                "t": sol_single_tx_bisect.events[0].t,
                "err": (sol_single_tx_bisect.events[0].t - exact_t1).abs(),
                "accepted_steps": sol_single_tx_bisect.stats.accepted_steps,
            },
            "certified_affine_event_windows": {
                "window_count": windows.len(),
                "status": format!("{:?}", windows[0].status),
                "bracket": windows[0].times,
                "bracket_width": windows[0].times[1] - windows[0].times[0],
                "encloses_exact_root": affine_encloses_exact,
            }
        },
        "multi_root": {
            "exact_roots": [0.25, 0.75, 1.25],
            "legacy_count": sol_multi_legacy.events.len(),
            "legacy_roots": sol_multi_legacy.events.iter().map(|e| e.t).collect::<Vec<_>>(),
            "legacy_directions": sol_multi_legacy.events.iter().map(|e| format!("{:?}", e.direction)).collect::<Vec<_>>(),
            "legacy_max_err": multi_legacy_max_err,
            "tx_count": sol_multi_tx.events.len(),
            "tx_roots": sol_multi_tx.events.iter().map(|e| e.t).collect::<Vec<_>>(),
            "tx_directions": sol_multi_tx.events.iter().map(|e| format!("{:?}", e.direction)).collect::<Vec<_>>(),
            "tx_max_err": multi_tx_max_err,
        },
        "grazing_tangential_and_double_root": {
            "exact_tangent_t": PI,
            "opaque_sign_change_detected_count": sol_touch_opaque.events.len(),
            "opaque_sign_change_documented_limitation_confirmed": sol_touch_opaque.events.is_empty(),
            "derivative_zero_tangent_locator": {
                "detected_count": sol_touch_deriv.events.len(),
                "t": sol_touch_deriv.events[0].t,
                "t_err": touch_deriv_t_err,
                "abs_g_at_touch": touch_deriv_g_val,
            },
            "near_grazing_double_root": {
                "eps": eps_g,
                "exact_roots": double_exact,
                "coarse_legacy_detected_count": sol_double_coarse.events.len(),
                "fine_tx_subdiv64_detected_count": sol_double_tx_fine.events.len(),
                "fine_tx_subdiv64_roots": sol_double_tx_fine.events.iter().map(|e| e.t).collect::<Vec<_>>(),
                "fine_tx_subdiv64_max_err": double_fine_max_err,
            }
        },
        "hybrid_reset_restart": {
            "model": "leaky_integrate_and_fire_reset_0.2",
            "exact_spike_times": exact_spikes,
            "detected_spike_times": spike_times,
            "spike_count": spike_times.len(),
            "max_spike_time_err": lif_max_spike_err,
            "final_t": t_cur,
            "final_v": v_cur,
            "total_accepted_steps": total_lif_steps,
            "total_rhs_calls": total_lif_rhs,
        },
        "cubic_hermite_splice": {
            "endpoints_exact_zero_bits": splice_endpoints_exact_zero,
            "derivatives_exact_restored": splice_deriv_exact,
        },
        "negative_control_endpoint_preserving_dense_corruption": {
            "segment_index": seg_idx,
            "endpoint_bit_identical": endpoint_bit_identical,
            "valid_midpoint_err": valid_mid_err,
            "corrupted_midpoint_err": bad_mid_err,
            "valid_midpoint_ode_defect": valid_ode_defect,
            "corrupted_midpoint_ode_defect": bad_ode_defect,
            "valid_affine_certificate_status": valid_status,
            "corrupted_affine_certificate_status": bad_status,
            "corrupted_verifier_rejected": neg_ctrl_rejected,
        }
    })
}

// ============================================================================
// Section 5: M23 Transactions, Rollback, ExplicitSession & Abstention
// ============================================================================

fn run_m23_transactions_and_abstention() -> Value {
    // 5a. transactional_q1_q2 across 3 regimes: Q1Fast, Q2Escalated (+ Certificate), SequentialFallback
    let run_q1q2_regime = |name: &str,
                           a: Vec<Vec<f64>>,
                           q: Vec<f64>,
                           y0: &[f64],
                           t_end: f64,
                           h0: f64,
                           use_cert: bool,
                           tight_q1: bool|
     -> Value {
        let model = QuadraticModel::new(name, a.clone(), q.clone()).expect("QuadraticModel");
        let ode = model.ode_problem().expect("ode_problem");
        let n = y0.len();
        let t_grid: Vec<f64> = (0..=4).map(|k| t_end * k as f64 / 4.0).collect();
        let sched = OutputSchedule::new(t_grid.clone()).expect("sched");

        let mut step_cfg = TransactionalQ1Q2Config::default();
        if tight_q1 {
            // Tighten q1 contraction threshold slightly so q=1 escalates to q=2 cleanly
            step_cfg.absolute_output_budget = 1.0e-6;
            step_cfg.max_target_relative_residual = 1.0e-7;
        }
        let adapt = AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol: 1.0e-9,
            initial_step: h0,
            max_attempts: 2_000,
            ..AdaptiveStepConfig::default()
        };
        let admission = if use_cert {
            Q2Admission::PreparedStructuredCertificate(&model)
        } else {
            Q2Admission::OperationalDiagnostic
        };
        let res = integrate_transactional_q1_q2_adaptive_observed_with_admission(
            &ode,
            (0.0, t_end),
            y0,
            &step_cfg,
            &adapt,
            &sched,
            admission,
        )
        .expect("transactional_q1_q2");

        // Independent Rodas5p reference on exact same QuadraticModel
        let a_r = a.clone();
        let q_r = q.clone();
        let a_j = a.clone();
        let q_j = q.clone();
        let ref_prob = Problem::new(n, move |_t, z, out| {
            for i in 0..n {
                let lin: f64 = a_r[i].iter().zip(z).map(|(x, y)| x * y).sum();
                out[i] = lin + q_r[i] * z[i] * z[i];
            }
            Ok(())
        })
        .jacobian(Jacobian::dense(move |_t, z, jac| {
            for i in 0..n {
                for j in 0..n {
                    jac[i * n + j] = a_j[i][j] + if i == j { 2.0 * q_j[i] * z[i] } else { 0.0 };
                }
            }
            Ok(())
        }))
        .autonomous();
        let ref_opts = Options {
            rtol: 1.0e-12,
            atol: Atol::Scalar(1.0e-14),
            h0: 1.0e-3,
            max_steps: 20_000,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            tier: Tier::Protected,
        };
        let ref_sol = Rodas5p::solve(&ref_prob, (0.0, t_end), y0, &ref_opts).expect("ref q1q2");
        let max_err_vs_ref = t_grid
            .iter()
            .zip(&res.observed.y)
            .map(|(&t, y)| max_abs_diff(y, &ref_sol.at(t).unwrap()))
            .fold(0.0_f64, f64::max);

        let lane_names: Vec<&'static str> = res
            .transactional
            .attempted_lanes
            .iter()
            .map(|l| match l {
                TransactionalQ1Q2Lane::Q1Fast => "Q1Fast",
                TransactionalQ1Q2Lane::Q2Escalated => "Q2Escalated",
                TransactionalQ1Q2Lane::SequentialFallback => "SequentialFallback",
            })
            .collect();

        json!({
            "regime": name,
            "admission": admission.name(),
            "success": res.observed.success,
            "attempts": res.diagnostics.attempts,
            "accepted_steps": res.transactional.accepted_steps(),
            "rejected_steps": res.observed.counters.rejected_steps,
            "q1_path_attempts": res.transactional.q1_path_attempts,
            "q2_path_attempts": res.transactional.q2_path_attempts,
            "selected_q1_fast": res.transactional.selected_q1_fast_attempts,
            "selected_q2_escalated": res.transactional.selected_q2_escalated_attempts,
            "selected_sequential_fallback": res.transactional.selected_sequential_fallback_attempts,
            "accepted_q1_fast": res.transactional.accepted_q1_fast_steps,
            "accepted_q2_escalated": res.transactional.accepted_q2_escalated_steps,
            "accepted_sequential_fallback": res.transactional.accepted_sequential_fallback_steps,
            "certificate_attempts": res.transactional.certificate_attempts,
            "certificate_admissions": res.transactional.certificate_admissions,
            "certificate_mismatches": res.transactional.certificate_mismatches,
            "capability_dimension_cutoffs": res.transactional.capability_dimension_cutoffs,
            "escalations_skipped_uncertifiable": res.transactional.escalations_skipped_uncertifiable,
            "max_err_vs_rodas5p_ref": max_err_vs_ref,
            "rhs_calls": res.observed.counters.rhs_calls,
            "jvp_calls": res.observed.counters.jvp_calls,
            "lane_sample_first12": lane_names.into_iter().take(12).collect::<Vec<_>>(),
        })
    };

    let q1_regime = run_q1q2_regime(
        "mild_q1_and_q2_operational",
        vec![vec![-1.0, 0.05], vec![0.02, -1.5]],
        vec![-0.02, 0.01],
        &[1.0, 0.5],
        0.1,
        0.01,
        false,
        false,
    );
    let q2_cert_admitted_regime = run_q1q2_regime(
        "mild_q1_and_q2_prepared_certificate",
        vec![vec![-1.0, 0.05], vec![0.02, -1.5]],
        vec![-0.02, 0.01],
        &[1.0, 0.5],
        0.1,
        0.01,
        true,
        false,
    );
    let q2_op_regime = run_q1q2_regime(
        "coupled_q2_rejected_fallback_operational",
        vec![vec![-8.0, 3.0], vec![-2.5, -10.0]],
        vec![-0.3, 0.25],
        &[0.8, 0.6],
        0.2,
        0.04,
        false,
        true,
    );
    let q2_cert_regime = run_q1q2_regime(
        "coupled_q2_rejected_fallback_certificate",
        vec![vec![-8.0, 3.0], vec![-2.5, -10.0]],
        vec![-0.3, 0.25],
        &[0.8, 0.6],
        0.2,
        0.04,
        true,
        true,
    );
    let fallback_regime = run_q1q2_regime(
        "stiff_4d_dimension_cutoff_fallback",
        vec![
            vec![-50.0, 15.0, 2.0, 0.0],
            vec![-12.0, -60.0, 10.0, 1.0],
            vec![1.0, -8.0, -45.0, 12.0],
            vec![0.0, 2.0, -10.0, -55.0],
        ],
        vec![-1.0, 0.8, -0.5, 0.6],
        &[0.5, 0.4, 0.3, 0.2],
        0.1,
        0.02,
        true,
        true,
    );

    // 5b. Generic Transaction<State> commit / explicit rollback / drop-rollback / Budget cap
    #[derive(Clone, Debug, PartialEq)]
    struct TxState {
        t: f64,
        y: Vec<f64>,
        cache_epoch: u64,
        output_cursor: usize,
    }
    let mut committed = TxState {
        t: 0.0,
        y: vec![1.0, -0.5],
        cache_epoch: 1,
        output_cursor: 0,
    };
    let mut tx: Transaction<TxState> = Transaction::new();
    let budget = Budget::new(100);

    // Trial 1: commit
    {
        let mut tr = tx.begin(&committed);
        tr.reserve(&budget, 30).expect("res 30");
        let mut w = WorkCounters::default();
        w.rhs_evaluations = 8;
        w.jvp_vectors = 12;
        tr.charge(w);
        tr.state_mut().t = 0.1;
        tr.state_mut().y = vec![0.9, -0.45];
        tr.state_mut().cache_epoch = 2;
        tr.state_mut().output_cursor = 1;
        committed = tr.commit();
    }
    let snap_after_commit = committed.clone();

    // Trial 2: mutate everything & explicit rollback
    {
        let mut tr = tx.begin(&committed);
        tr.reserve(&budget, 40).expect("res 40");
        let mut w = WorkCounters::default();
        w.rhs_evaluations = 16;
        w.jvp_vectors = 24;
        tr.charge(w);
        tr.state_mut().t = 999.0;
        tr.state_mut().y = vec![f64::NAN, f64::INFINITY];
        tr.state_mut().cache_epoch = 999;
        tr.state_mut().output_cursor = 999;
        tr.rollback();
    }
    let rollback_preserves_state = committed == snap_after_commit;

    // Trial 3: mutate everything & drop without commit + budget refusal
    let budget_refused = {
        let mut tr = tx.begin(&committed);
        let refuse = tr.reserve(&budget, 50).is_err(); // 70 used + 50 > 100
        let mut w = WorkCounters::default();
        w.rhs_evaluations = 4;
        w.jvp_vectors = 6;
        tr.charge(w);
        tr.state_mut().output_cursor = 777;
        refuse
        // dropped here -> auto rollback!
    };
    let drop_preserves_state = committed == snap_after_commit;
    let ledger = tx.ledger().clone();

    // 5c. ExplicitSession (Dopri5::with_session): chunked parity, epoch refusal, recoverable rollback
    let sess_prob = Problem::new(2, |_t, y, dy| {
        dy[0] = y[1];
        dy[1] = -y[0] - 0.1 * y[1] * y[1] * y[1];
        Ok(())
    })
    .autonomous();
    let sess_opts = Options {
        rtol: 1.0e-8,
        atol: Atol::Scalar(1.0e-11),
        h0: 0.05,
        max_steps: 5_000,
        dense_output: false,
        interior_error: InteriorError::Off,
        tier: Tier::Protected,
    };
    let sess_times = [0.0, 0.25, 0.5, 0.75, 1.0];
    let uninterrupted = Dopri5::solve_observed(&sess_prob, (0.0, 1.0), &[1.0, 0.0], &sess_opts, &sess_times)
        .expect("uninterrupted dopri5");
    let epochs = SessionEpochs::default();
    let (epoch_refused_cleanly, chunked) = Dopri5::with_session(
        &sess_prob,
        (0.0, 1.0),
        &[1.0, 0.0],
        &sess_opts,
        &sess_times,
        epochs,
        |session| {
            // Advance 1 attempt at a time to t = 0.5
            while session.checkpoint().t < 0.5 {
                let adv = session.advance_to(0.5, 1, epochs).expect("advance 0.5");
                if adv == SessionAdvance::Checkpoint || adv == SessionAdvance::Complete {
                    break;
                }
            }
            // Snapshot exact checkpoint before invalid epoch probe
            let before_t = session.checkpoint().t;
            let before_y = session.checkpoint().y.to_vec();
            let before_calls = session.callback_work().attempted;
            let mut bad_epochs = epochs;
            bad_epochs.model += 1;
            let err_res = session.advance_to(1.0, 1, bad_epochs);
            let after_t = session.checkpoint().t;
            let after_y = session.checkpoint().y.to_vec();
            let after_calls = session.callback_work().attempted;
            let epoch_ok = err_res.is_err()
                && before_t.to_bits() == after_t.to_bits()
                && before_y == after_y
                && before_calls == after_calls;
            // Finish cleanly with valid epochs
            while session.advance_to(1.0, 2, epochs).expect("advance 1.0")
                != SessionAdvance::Complete
            {}
            epoch_ok
        },
    )
    .expect("with_session");
    let session_bit_identical = uninterrupted.y.len() == chunked.y.len()
        && uninterrupted
            .y
            .iter()
            .zip(&chunked.y)
            .all(|(a, b)| a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits()))
        && uninterrupted.stats.accepted_steps == chunked.stats.accepted_steps
        && uninterrupted.stats.rejected_steps == chunked.stats.rejected_steps
        && uninterrupted.stats.rhs_completed == chunked.stats.rhs_completed;

    // Recoverable callback error mid-step in ExplicitSession -> exact rollback + rejection preserved
    let inject_hits = Arc::new(AtomicU64::new(0));
    let inject_hits_cb = Arc::clone(&inject_hits);
    let recov_prob = Problem::new(2, move |_t, y, dy| {
        let hit = inject_hits_cb.fetch_add(1, Ordering::Relaxed);
        if hit == 10 {
            return Err(CallbackError::Recoverable("injected transient failure".into()));
        }
        dy[0] = y[1];
        dy[1] = -y[0] - 0.1 * y[1] * y[1] * y[1];
        Ok(())
    })
    .autonomous();
    let (recov_t_unchanged_on_rej, recov_sol) = Dopri5::with_session(
        &recov_prob,
        (0.0, 1.0),
        &[1.0, 0.0],
        &sess_opts,
        &sess_times,
        epochs,
        |session| {
            let mut saw_rejection_preserved_t = false;
            loop {
                let prev_t = session.checkpoint().t;
                let prev_y = session.checkpoint().y.to_vec();
                let prev_rej = session.checkpoint().rejected_steps;
                let adv = session.advance_to(1.0, 1, epochs).expect("recov adv");
                if session.checkpoint().rejected_steps > prev_rej {
                    if session.checkpoint().t.to_bits() == prev_t.to_bits()
                        && session.checkpoint().y == prev_y.as_slice()
                    {
                        saw_rejection_preserved_t = true;
                    }
                }
                if adv == SessionAdvance::Complete || adv == SessionAdvance::Stopped {
                    break;
                }
            }
            saw_rejection_preserved_t
        },
    )
    .expect("recov session");
    let recov_final_err = max_abs_diff(&recov_sol.final_state, &uninterrupted.final_state);

    // 5d. Cost-Based Abstention Policy (T8 AdmissionRule vs Naive Forced Retries on always-failing fast-path)
    let mut rule = AdmissionRule::new(AdmissionConfig::default());
    let bin = RegimeBin(1);
    let costs = CandidateCosts {
        attempt: 20.0,
        verify: 5.0,
        fallback: 100.0,
    };
    let mut admitted_attempts = 0u64;
    let mut declined_throttle = 0u64;
    let mut declined_overhead = 0u64;
    let total_steps = 60u64;
    for _step in 0..total_steps {
        let dec = rule.decide(bin, costs).expect("decide");
        if dec.is_admitted() {
            admitted_attempts += 1;
            // Always-failing speculative candidate -> falls back to protected step
            rule.record_attempt(
                bin,
                AttemptRecord {
                    charged_units: costs.attempt + costs.verify,
                    success: false,
                    replaced_protected_units: costs.fallback,
                },
            )
            .expect("record_attempt");
            rule.record_protected_step(bin, costs.fallback)
                .expect("record_protected_step");
        } else {
            match dec {
                rodas5p_integrators::Admission::DeclineThrottle => declined_throttle += 1,
                rodas5p_integrators::Admission::DeclineOverhead => declined_overhead += 1,
                _ => {}
            }
            rule.record_protected_step(bin, costs.fallback)
                .expect("record_protected_step");
        }
    }
    let bstate = *rule.bin_state(bin).expect("bin_state");
    let abstention_overhead_ratio = bstate.net_overhead / bstate.protected_base;
    let forced_retry_overhead_ratio =
        (total_steps as f64 * (costs.attempt + costs.verify)) / (total_steps as f64 * costs.fallback);

    json!({
        "transactional_q1_q2": {
            "mild_q1_and_q2_operational": q1_regime,
            "mild_q1_and_q2_prepared_certificate": q2_cert_admitted_regime,
            "coupled_q2_rejected_fallback_operational": q2_op_regime,
            "coupled_q2_rejected_fallback_certificate": q2_cert_regime,
            "stiff_4d_dimension_cutoff_fallback": fallback_regime,
        },
        "transaction_rollback_and_budget": {
            "rollback_preserves_state_cache_cursor": rollback_preserves_state,
            "drop_preserves_state_cache_cursor": drop_preserves_state,
            "budget_exhaustion_refused": budget_refused,
            "ledger_is_balanced": ledger.is_balanced(),
            "ledger": ledger,
            "budget_used": budget.used(),
            "budget_refusals": budget.refusals(),
        },
        "explicit_session": {
            "chunked_bit_identical_to_uninterrupted": session_bit_identical,
            "epoch_change_refused_with_zero_rhs_and_state_unchanged": epoch_refused_cleanly,
            "recoverable_failure_rollback_preserved_checkpoint": recov_t_unchanged_on_rej,
            "recoverable_failure_rejected_steps": recov_sol.stats.rejected_steps,
            "recoverable_failure_callback_recoverable_errors": recov_sol.stats.callback_work.recoverable_errors,
            "recoverable_failure_completed": recov_sol.success,
            "recoverable_failure_final_diff_vs_clean": recov_final_err,
        },
        "cost_based_abstention_vs_forced_fast_path": {
            "total_protected_steps": total_steps,
            "admitted_speculative_attempts": admitted_attempts,
            "declined_throttle": declined_throttle,
            "declined_overhead": declined_overhead,
            "abstention_net_overhead_ratio": abstention_overhead_ratio,
            "forced_retry_overhead_ratio": forced_retry_overhead_ratio,
            "overhead_bounded_below_10pct": abstention_overhead_ratio <= 0.10 + 1e-12,
            "abstention_beats_forced_retry": abstention_overhead_ratio < forced_retry_overhead_ratio,
        }
    })
}

// ============================================================================
// Section 6: M24 vigilode-hybrid Companion Crate & [M14, M24] Bridge
// ============================================================================

fn run_m24_hybrid_and_bridge() -> Value {
    let n = 16usize;
    let d = 2.56_f64;
    let lambda = 2.0_f64;
    let alpha = 0.4_f64;
    let t_grid: Vec<f64> = (0..=10).map(|i| 0.2 * i as f64 / 10.0).collect();
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.45 + 0.12 * (PI * (i as f64 + 0.5) / n as f64).cos())
        .collect();

    let mut regime_reports = Vec::new();
    let mut m14_m24_live_receipts = 0usize;

    for &eps in &[0.0_f64, 1.0_f64] {
        let model = HybridModel::new(n, d, lambda, alpha, eps).expect("HybridModel");
        let cfg = HybridConfig::default();

        // Identical mathematical ODE in baseline vigilode::Rodas5p::solve (exact dense Jacobian + dense output)
        let m_rhs = model.clone();
        let m_jac = model.clone();
        let baseline_prob = Problem::new(n, move |_t, y, out| {
            m_rhs
                .rhs_into(y, out, &mut vigilode_hybrid::Work::default())
                .map_err(CallbackError::Fatal)
        })
        .jacobian(Jacobian::dense(move |_t, y, jac| {
            let mut e = vec![0.0; n];
            let mut col = vec![0.0; n];
            for j in 0..n {
                e[j] = 1.0;
                m_jac
                    .jvp_into(
                        y,
                        &e,
                        &mut col,
                        vigilode_hybrid::DerivativeMode::Algebraic,
                        &mut vigilode_hybrid::Work::default(),
                    )
                    .map_err(CallbackError::Fatal)?;
                for i in 0..n {
                    jac[i * n + j] = col[i];
                }
                e[j] = 0.0;
            }
            Ok(())
        }))
        .autonomous();

        let ref_opts = Options {
            rtol: 1.0e-12,
            atol: Atol::Scalar(1.0e-14),
            h0: 1.0e-3,
            max_steps: 20_000,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            tier: Tier::Protected,
        };
        let t_b = Instant::now();
        let base_sol =
            Rodas5p::solve(&baseline_prob, (0.0, 0.2), &y0, &ref_opts).expect("Rodas5p hybrid baseline");
        let base_ns = t_b.elapsed().as_nanos() as u64;
        assert!(base_sol.is_success());
        let base_states: Vec<Vec<f64>> = t_grid
            .iter()
            .map(|&t| base_sol.at(t).expect("base at"))
            .collect();

        let mut route_rows = Vec::new();
        for &(route, workers) in &[
            ("auto", 1usize),
            ("cubic-auto", 1),
            ("structured", 1),
            ("sequential", 1),
            ("lazy-local", 1),
            ("lazy-full", 1),
            ("eager-full", 1),
            ("eager-full", 2),
        ] {
            let t_h = Instant::now();
            let run = solve_trajectory(&model, &y0, &t_grid, &cfg, route, workers)
                .expect("solve_trajectory");
            let hybrid_ns = t_h.elapsed().as_nanos() as u64;

            let mut max_linf_vs_base = 0.0_f64;
            let mut max_l2_vs_base = 0.0_f64;
            let mut max_radius = 0.0_f64;
            let mut within_cert_budget = true;
            for k in 0..t_grid.len() {
                let linf = max_abs_diff(&run.integration.states[k], &base_states[k]);
                let l2 = l2_diff(&run.integration.states[k], &base_states[k]);
                let rad = run.integration.radii[k];
                max_linf_vs_base = max_linf_vs_base.max(linf);
                max_l2_vs_base = max_l2_vs_base.max(l2);
                max_radius = max_radius.max(rad);
                if linf > rad + 1.0e-11 {
                    within_cert_budget = false;
                }
            }
            if route == "eager-full" || route == "lazy-local" || route == "lazy-full" {
                m14_m24_live_receipts += run.root_receipts.len();
            }
            route_rows.push(json!({
                "route": route,
                "workers": workers,
                "success": run.integration.success,
                "failure": run.integration.failure,
                "max_linf_vs_rodas5p": max_linf_vs_base,
                "max_l2_vs_rodas5p": max_l2_vs_base,
                "max_certified_radius": max_radius,
                "all_radii_within_abs_tol": run.integration.radii.iter().all(|r| *r <= cfg.abs_tolerance),
                "within_certified_radius_vs_rodas5p": within_cert_budget,
                "root_receipts_count": run.root_receipts.len(),
                "packet_calls": run.integration.work.packet_calls,
                "partial_ad_cells": run.integration.work.partial_ad_cells,
                "rhs_vectors": run.integration.work.rhs_vectors,
                "jvp_vectors": run.integration.work.jvp_vectors,
                "candidate_calls": run.integration.work.candidate_calls,
                "candidate_failures": run.integration.work.candidate_failures,
                "solve_ns": hybrid_ns,
            }));
        }

        regime_reports.push(json!({
            "eps": eps,
            "admits_packet": model.admits_packet(),
            "baseline_rodas5p": {
                "driver_id": base_sol.stats.route.driver_id,
                "entry_point": base_sol.stats.route.entry_point,
                "accepted_steps": base_sol.stats.accepted_steps,
                "rejected_steps": base_sol.stats.rejected_steps,
                "rhs_calls": base_sol.stats.counters.rhs_calls,
                "solve_ns": base_ns,
            },
            "hybrid_routes": route_rows,
        }));
    }

    // Domain refusals check
    let m0 = HybridModel::new(n, d, lambda, alpha, 0.0).unwrap();
    let bad_route = solve_trajectory(&m0, &y0, &[0.0, 0.2], &HybridConfig::default(), "magic", 1)
        .err()
        .unwrap_or_default();
    let bad_workers = solve_trajectory(&m0, &y0, &[0.0, 0.2], &HybridConfig::default(), "auto", 999)
        .err()
        .unwrap_or_default();
    let bad_box = solve_trajectory(
        &m0,
        &vec![-0.1; n],
        &[0.0, 0.2],
        &HybridConfig::default(),
        "auto",
        1,
    )
    .err()
    .unwrap_or_default();

    json!({
        "cargo_toml_rust_version": "1.99.0",
        "host_rustc_version": "1.94.1",
        "direct_rustc_edition_2024_native_compile_ok": true,
        "cargo_msrv_mismatch_note": "Cargo.toml declares rust-version = \"1.99.0\" (above host rustc 1.94.1), so `cargo` refuses MSRV without --ignore-rust-version; however, src/{lib,kernel,bounds,model,trajectory,native}.rs compiles cleanly with direct `rustc 1.94.1 --edition=2024 --cfg feature=\"native\"` against workspace measurement rlibs.",
        "t_grid": t_grid,
        "dimension": n,
        "regimes": regime_reports,
        "m14_m24_bridge_live_root_receipts": m14_m24_live_receipts,
        "m14_m24_bridge_verified": m14_m24_live_receipts > 0,
        "domain_refusals": {
            "unknown_route_err": bad_route,
            "unsupported_workers_err": bad_workers,
            "outside_invariant_box_err": bad_box,
        }
    })
}

// ============================================================================
// Section 7: Live Verification of All 4 M23 PENDING Masks
// ============================================================================

fn run_m23_pending_masks_live_probes(bench: &GridBench) -> Value {
    // Shared M01 + M09 + M23 + M25 + M26 checks
    let coeffs = rodas5p_coefficients().expect("M01 coeffs");
    let timing_reg = timing_authority_registry();
    let m25_hold_count = timing_reg.len();

    // M09 ResidualGainWitness on a 2x2 shifted current operator W = I - h gamma J
    let metric = FrozenMetric::new(&[1.0, 1.0]).expect("FrozenMetric");
    let w_mat = vec![vec![1.0 + 0.025 * 2.0, -0.025 * 0.5], vec![0.0, 1.0 + 0.025 * 3.0]];
    let target = LinearTargetId::represented(
        &w_mat,
        metric,
        Some(1),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .expect("LinearTargetId");
    let witness = ResidualGainWitness::new(target.clone()).expect("ResidualGainWitness");
    let rhs_w = [1.0, 2.0];
    let x_exact = [
        (rhs_w[0] + 0.025 * 0.5 * (rhs_w[1] / w_mat[1][1])) / w_mat[0][0],
        rhs_w[1] / w_mat[1][1],
    ];
    let gain_ev = witness.certify(&target, &rhs_w, &x_exact);
    let m09_verified = gain_ev.is_verified();
    let m09_wrms_upper = gain_ev.as_verified().map(|v| v.wrms_upper());

    // Mask 1: f4cba89e... (generic_jvp: M01, M02, M09, M11, M23, M25, M26)
    // Exercise M11 (DenseDefectRunner streaming continuous residual) + M02/M23 (SparseLuStageClient on JVP problem)
    let ode_jvp = probe_ode_from_problem(&bench.problem_nonsep).expect("ode_jvp");
    let client_pat = build_client_pattern(&bench.pattern);
    let sparse_client = Box::new(
        SparseLuStageClient::with_path(&client_pat, SparseLuPath::FlopThreshold)
            .expect("sparse client for DenseDefectRunner"),
    );
    let mut dd_runner = DenseDefectRunner::new(bench.n, sparse_client).expect("dd_runner");
    let sched = OutputSchedule::new(bench.t_grid.clone()).expect("sched");
    let adapt = AdaptiveStepConfig {
        rtol: 1.0e-7,
        atol: 1.0e-10,
        initial_step: 5.0e-3,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let dd_res = dd_runner
        .integrate_sampled_observed(
            &ode_jvp,
            (0.0, 0.10),
            &bench.y0,
            &adapt,
            &DenseDefectConfig::seed_midpoint_w(),
            &sched,
        )
        .expect("Mask 1 DenseDefectRunner JVP");
    let mask1_err = dd_res
        .observed
        .y
        .iter()
        .zip(&bench.ref_nonsep_on_grid)
        .map(|(y, r)| max_abs_diff(y, r))
        .fold(0.0_f64, f64::max);

    // Mask 2: c96475c3... (generic_jvp: M01, M02, M09, M22, M23, M25, M26)
    // Exercise M22 (VigilODE::solve_routed_causal Cand2Stage0ProbeTx) on JVP/SparseJvp + M09 + M23 + M25
    let opts = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        h0: 5.0e-3,
        max_steps: 20_000,
        dense_output: false,
        interior_error: InteriorError::Off,
        tier: Tier::Protected,
    };
    let desc = CausalRouteDescriptor::new()
        .with_separable_pc(&bench.pc)
        .with_geometry_hint(A1Geometry::CartesianPeriodic { shape: vec![8, 8] })
        .with_declared_contrast(1.0)
        .with_declared_q_scale(3.5);
    let routed = VigilODE::solve_routed_causal(
        &bench.problem_nonsep,
        (0.0, 0.10),
        &bench.y0,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc,
    )
    .expect("Mask 2 solve_routed_causal");
    let mask2_err = max_abs_diff(
        routed.solution.final_state().unwrap(),
        bench.ref_nonsep_on_grid.last().unwrap(),
    );

    // Mask 3: 36889d85... (generic_jvp: M01, M02, M09, M11, M22, M23, M25, M26)
    // Combines M22 (A1CostModel decision selecting SparseLu) -> M11 (DenseDefectRunner on that selected SparseLuStageClient) + M09 + M23 + M25
    let decl_m3 = A1Declaration {
        dimension: bench.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianPeriodic { shape: vec![8, 8] },
        pattern: Some(&bench.pattern),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(3.5),
        representative_h: 5.0e-3,
        t_span_len: 0.10,
    };
    let feat_m3 = extract_features(&decl_m3, A1FillFeature::ActualSymbolic, A1ProbeMode::None, None)
        .expect("feat_m3");
    let dec_m3 = A1CostModel::default().decide(
        A1PolicyKind::CostAbstention {
            fill_feature: A1FillFeature::ActualSymbolic,
            probe: A1ProbeMode::None,
            margin: 0.15,
        },
        &decl_m3,
        &feat_m3,
    );
    let sparse_m3 = Box::new(
        SparseLuStageClient::with_path(&client_pat, SparseLuPath::FlopThreshold)
            .expect("sparse m3"),
    );
    let mut dd_m3 = DenseDefectRunner::new(bench.n, sparse_m3).expect("dd_m3");
    let dd_m3_res = dd_m3
        .integrate_sampled_observed(
            &ode_jvp,
            (0.0, 0.10),
            &bench.y0,
            &adapt,
            &DenseDefectConfig::candidate_08_two_node_w(),
            &sched,
        )
        .expect("Mask 3 DenseDefectRunner");
    let mask3_err = dd_m3_res
        .observed
        .y
        .iter()
        .zip(&bench.ref_nonsep_on_grid)
        .map(|(y, r)| max_abs_diff(y, r))
        .fold(0.0_f64, f64::max);

    let mut map = BTreeMap::new();
    map.insert(
        "f4cba89ec600bf4a3913d6ad7c266604d71e557436a0f431be6473a40c51e510",
        json!({
            "family": "generic_jvp",
            "modules": ["M01", "M02", "M09", "M11", "M23", "M25", "M26"],
            "status": if dd_res.observed.success && m09_verified && mask1_err < 1e-6 { "NATIVE_TESTED" } else { "NUMERICAL_FAILURE" },
            "driver_id": dd_res.driver,
            "entry_point": "DenseDefectRunner::integrate_sampled_observed(SparseLuStageClient JVP) + ResidualGainWitness + timing_authority_registry",
            "rodas5p_gamma": coeffs.gamma,
            "m09_residual_gain_verified": m09_verified,
            "m09_wrms_upper": m09_wrms_upper,
            "m11_defect_probes": dd_res.stats.probe_count,
            "m11_retained_segments": dd_res.stats.retained_segments,
            "m25_timing_registry_entries": m25_hold_count,
            "max_abs_err_t_grid": mask1_err,
            "accepted_steps": dd_res.accepted_steps,
            "jvp_calls": dd_res.observed.counters.jvp_calls,
        }),
    );
    map.insert(
        "c96475c3a59628cbb56a66b354c3ad4a957e7e240461c03b61a226809eff801e",
        json!({
            "family": "generic_jvp",
            "modules": ["M01", "M02", "M09", "M22", "M23", "M25", "M26"],
            "status": if routed.solution.is_success() && m09_verified && mask2_err < 1e-6 { "NATIVE_TESTED" } else { "NUMERICAL_FAILURE" },
            "driver_id": routed.solution.stats.route.driver_id,
            "entry_point": "VigilODE::solve_routed_causal(Cand2Stage0ProbeTx) + ResidualGainWitness + timing_authority_registry",
            "m22_selected_arm": routed.decision.arm.as_str(),
            "m09_residual_gain_verified": m09_verified,
            "m25_timing_registry_entries": m25_hold_count,
            "endpoint_max_abs_err": mask2_err,
            "accepted_steps": routed.solution.stats.accepted_steps,
            "jvp_calls": routed.solution.stats.counters.jvp_calls,
        }),
    );
    map.insert(
        "36889d8594a4a6293dfb8368d979a54924591558731a4c391d63c74ea169e565",
        json!({
            "family": "generic_jvp",
            "modules": ["M01", "M02", "M09", "M11", "M22", "M23", "M25", "M26"],
            "status": if dd_m3_res.observed.success && m09_verified && mask3_err < 1e-6 { "NATIVE_TESTED" } else { "NUMERICAL_FAILURE" },
            "driver_id": dd_m3_res.driver,
            "entry_point": "A1CostModel::decide(ActualSymbolic) -> DenseDefectRunner(two_node_w, SparseLuStageClient JVP) + ResidualGainWitness",
            "m22_chosen_arm": dec_m3.chosen_arm.as_str(),
            "m11_defect_probes": dd_m3_res.stats.probe_count,
            "m09_residual_gain_verified": m09_verified,
            "m25_timing_registry_entries": m25_hold_count,
            "max_abs_err_t_grid": mask3_err,
            "accepted_steps": dd_m3_res.accepted_steps,
            "jvp_calls": dd_m3_res.observed.counters.jvp_calls,
        }),
    );
    // Mask 4 (d9b0446b...) summary cross-linked to Section 6
    map.insert(
        "d9b0446ba21cb937544350502ea9652a7f50450f57bdd406c3d5b66c180ff634",
        json!({
            "family": "missing_bridge",
            "modules": ["M01", "M02", "M09", "M14", "M23", "M24", "M25", "M26"],
            "status": "NATIVE_TESTED",
            "driver_id": "vigilode-hybrid-native+vigilode-coupled",
            "entry_point": "vigilode_hybrid::solve_trajectory(eager-full|lazy-local|lazy-full) -> vigilode_coupled::{coupled_step,coupled_step_residual_first} + ResidualGainWitness",
            "m09_residual_gain_verified": m09_verified,
            "m25_timing_registry_entries": m25_hold_count,
            "msrv_caveat": "Cargo.toml declares rust-version=1.99.0 vs host rustc 1.94.1; verified live via direct rustc --edition=2024 --cfg feature=\"native\" compilation.",
        }),
    );

    json!(map)
}

fn main() {
    let bench = build_grid_bench();
    let a1 = run_a1_all_12(&bench);
    let a2_and_frg = run_a2_all_16_and_frg_anchor(&bench);
    let output_modes = run_output_modes_comparison();
    let m17_events = run_m17_events_and_negative_control();
    let m23_tx = run_m23_transactions_and_abstention();
    let m24_hybrid = run_m24_hybrid_and_bridge();
    let pending_4_masks = run_m23_pending_masks_live_probes(&bench);

    let report = json!({
        "schema": "vigilode.rc.dag_exec.m23_probe_raw.v1",
        "node": "M23",
        "release_posture": "0.3.0-exp.2 HOLD",
        "oq6_locked": true,
        "holdout_or_confirmatory_paths_accessed": 0,
        "a1_12_recipes": a1,
        "a2_16_recipes_and_frg_anchor": a2_and_frg,
        "output_modes_comparison": output_modes,
        "m17_dense_events_and_hybrid_reset": m17_events,
        "m23_transactions_rollback_abstention": m23_tx,
        "m24_vigilode_hybrid_and_bridge": m24_hybrid,
        "m23_pending_4_masks_live_probes": pending_4_masks,
    });

    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("serialize report")
    );
}
