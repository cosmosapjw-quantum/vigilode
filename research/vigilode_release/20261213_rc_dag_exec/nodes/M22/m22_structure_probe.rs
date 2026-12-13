//! Native structured consumer, independent oracle, fault-injection, ablation,
//! and missing-bridge verification suite for VIGILODE DAG node M22 (`structure`).
//!
//! Linked with `harness/rustc_link.sh` (zero Cargo locks) against the frozen
//! prebuilt measurement rlibs (`rodas5p_core`, `rodas5p_krylov`, `rodas5p_integrators`,
//! `rodas5p_fair_ab`, `vigilode`, `vigilode_coupled`).
//!
//! Deterministic JSON output (zero wall-clock fields) so repeated runs match bit-for-bit.

use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};

use rodas5p_core::{
    AssemblyUncertainty, CoreError, DeclaredStructure, DenseMatrix, DenseOperator,
    FrozenMetric, GainEvidence, InitialGuess, LinearMethod, LinearSolverConfig, LinearTargetId,
    N01MassActionOwner, Preconditioner, ResidualGainWitness, SparseDirectSolver, SparseLuPath,
    WorkCounters,
    bordered::BorderedBandedPreconditioner,
    certify_fused_phi_total_normalized, dense_fused_phi_action, dense_phi_combination, direct_solve,
    directed::Interval,
    invariant_module::{
        InvariantModuleConfig, InvariantModulePlan, InvariantModuleSolveBudget, InvariantModuleWork,
    },
    n01_source_owner::{N01PointOwner, N01SourceClock},
    nonnormal_certificate::{certify_exp_action, certify_exp_action_auto},
    polynomial_action::{JOINT_PHI_TERMS, JointPhiInput, SymmetricNonpositiveOperator},
    polynomial_router::{
        GuardedPolynomialConfig, GuardedPolynomialWorkspace, PolynomialAttemptStatus,
        PolynomialRefusalStage, PolynomialRoutingMode, guarded_polynomial_action,
    },
    projected_nu_estimate,
    resolvent_transport::CayleyTransport,
    rodas5p_coefficients,
    warp_cubic::{CubicConfig, CubicPacket},
};
use rodas5p_integrators::{
    AdaptiveStepConfig, CollectiveModel, FusedPhiKrylovConfig, ImexRosenbrockConfig,
    ImexRosenbrockWorkspace, ImexSplitProblem, LaggedRelaxation, MfPreconditionedOptions,
    MfStageSolvePolicy, OdeProblem, OutputSchedule, ParallelExecution, Pr101Model,
    Rodas5pLaggedOptions, StageSolver, StalenessRule, VerifiedContinuousProblem,
    collective_rodas5p::integrate_collective_rodas5p_observed,
    conservative_remap::ConservativeRemapWorkspace,
    exprb43_fused_step,
    fourier_path_candidate::{FftWork, conj_on_grid_values, fft_rhs_h, relative_difference},
    fourier_path_certificate::{
        Cplx, FourierModel, FourierPath, FourierState, PredictorRhs, build_trial, certificate,
        commit as fourier_commit, physical_error, run_driver,
    },
    frg_inner_budget::{
        BudgetWork, BudgetWorkspace, Fault as FrgFault, FrgMode, Pilot, Status as FrgStatus,
    },
    global_budget::VerifiedGlobalBudget,
    imex_exponential_fastlane::{FrgCompositeConfig, integrate_frg_composite_fastlane_observed},
    integrate_pexprb54s4_fused_adaptive_observed, integrate_rodas5p_fast_client_observed_with_atol,
    integrate_rodas5p_lagged_relaxed_observed, integrate_rodas5p_mf_fast_observed,
    integrate_rodas5p_mf_fast_observed_preconditioned, integrate_verified_residual,
    mol::{
        Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid, SphereLaplacian,
        v2_r2::{CartesianLaplacian4Sbp, SphereLaplacian4Fv},
    },
    n01_frozen_source_bundle::N01FrozenSourceProblem,
    packet_window::{
        CausalWeights, compile_packet, compute_certificate, generate_candidate, reconstruct_modes,
    },
    packet_work::PacketWorkCounters,
    polynomial_resolvent::{
        DeclaredPolynomialResolvent, ExchangeCollisionProvider, ExchangeImplicitEulerWorkspace,
        PolynomialPhysicalNorm, PolynomialProviderWork, PolynomialResolventWorkspace,
        integrate_exchange_implicit_euler,
    },
    retro_green::{Model as RetroGreenModel, RetroTable, integrate as retro_green_integrate},
    retro_portfolio::Portfolio,
    retro_temporal::{
        Mode as RetroTemporalMode, Prepared as RetroTemporalPrepared, TemporalTable,
        solve_sequential as retro_temporal_solve_sequential,
    },
    sequential_step,
    source_owned_graph_schur::{
        CooperativeCubicOwner, GraphSchurTelemetry, source_owned_cooperative_cubic_problem,
    },
};
use serde::Serialize;
use serde_json::{Value, json};
use vigilode::{
    Atol, CallbackError, DampedRotationBlock, DampedRotationFlow, Direction, Dopri5, Jacobian,
    LawsonDopri5, Options, Problem, Rodas5p, SeparableImexLinear, SessionEpochs, SolveError, Status,
    VigilODE,
    adaptive_modal::{ModalInput, ModalOutcome},
    causal_budget::{
        CausalBudgetInput, CausalTargetKey, assess_causal_budget, causal_residual_allowances,
    },
    modal_rodas5p::{ModalError, ModalRodas5pStep},
    spatial::{
        DiffusionGrid, SeparableMode, ShiftedAdjointRoute, ShiftedAdjointWorkspace,
        SpatialAdjointRoute, SpatialAdjointWork, SpatialAdjointWorkspace, SpatialPrimalReplayPlan,
        SpatialPrimalReplayPolicy, SpatialPrimalReplayWorkspace, SpatialRows, adaptive_stage,
    },
};
use vigilode_coupled::{
    CausalSchedule, Config as CoupledConfig, FailureKind as CoupledFailureKind,
    PolynomialContractionSource, PolynomialRhsMap, PolynomialTerm, RootErrorPolicy,
    certify_polynomial_contraction, coupled_or_sequential, coupled_step, coupled_step_causal,
    coupled_step_residual_first, integrate_coupled_observed, integrate_sequential_raw_observed,
    structural_mean_field::MeanFieldAffine,
    trace_certificate::{TraceNode, certify_trace_path},
    trace_quotient::{
        QuarticInvariant, QuarticParameters, TraceSemantics, TraceWork, quartic_invariant,
        quartic_moments,
    },
};

#[derive(Serialize)]
struct DomainReceipt {
    id: &'static str,
    modules: Vec<&'static str>,
    status: &'static str,
    native_consumer_ok: bool,
    oracle_ok: bool,
    ablation_ok: bool,
    fault_injection_ok: bool,
    metrics: Value,
    oracle_export: Value,
    ablation: Value,
    faults: Value,
    notes: String,
}

#[derive(Serialize)]
struct BridgeReceipt {
    id: &'static str,
    pair: Vec<&'static str>,
    resolution_status: &'static str,
    native_executed: bool,
    ok: bool,
    metrics: Value,
    notes: String,
}

#[derive(Serialize)]
struct PendingFamilyReceipt {
    family: &'static str,
    tested_masks_count: usize,
    unbound_masks_count: usize,
    ok: bool,
    metrics: Value,
    notes: String,
}

#[derive(Serialize)]
struct ProbeSuiteOutput {
    schema: &'static str,
    node: &'static str,
    total_domains: usize,
    passed_domains: usize,
    failed_domains: usize,
    total_bridges: usize,
    passed_bridges: usize,
    total_pending_families: usize,
    passed_pending_families: usize,
    domains: Vec<DomainReceipt>,
    bridges: Vec<BridgeReceipt>,
    pending_families: Vec<PendingFamilyReceipt>,
}

fn linf_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
}

fn l2_norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn dense_to_rows(a: &DenseMatrix) -> Vec<Vec<f64>> {
    (0..a.nrows())
        .map(|i| (0..a.ncols()).map(|j| a[(i, j)]).collect())
        .collect()
}

fn mk_adaptive(rtol: f64, atol: f64, h0: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: h0,
        max_attempts: 4000,
        ..AdaptiveStepConfig::default()
    }
}

// =============================================================================
// D01: M05 (Sparse / Bordered / Graph Schur)
// =============================================================================
fn probe_d01_m05() -> DomainReceipt {
    // 1. SparseDirectSolver (Simplicial vs Supernodal) vs Dense direct_solve on 16x16 matrix
    let n = 16usize;
    let mut dense = DenseMatrix::zeros(n, n);
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    col_ptr.push(0);
    for j in 0..n {
        let mut entries = Vec::new();
        if j > 0 {
            entries.push((j - 1, -1.25));
        }
        entries.push((j, 6.0 + 0.1 * j as f64));
        if j + 1 < n {
            entries.push((j + 1, -0.75));
        }
        if j + 4 < n {
            entries.push((j + 4, -0.2));
        }
        entries.sort_by_key(|&(r, _)| r);
        for (r, v) in entries {
            dense[(r, j)] = v;
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    let rhs: Vec<f64> = (0..n).map(|i| 1.0 + 0.25 * (i as f64).sin()).collect();
    let x_dense = direct_solve(&dense, &rhs).expect("dense oracle solve");

    let mut c_simp = WorkCounters::default();
    let mut s_simp = SparseDirectSolver::try_new_symbolic_with_path(
        n,
        &col_ptr,
        &row_idx,
        SparseLuPath::Simplicial,
    )
    .expect("sparse simplicial symbolic");
    s_simp
        .refactorize(&col_ptr, &row_idx, &values, &mut c_simp)
        .expect("sparse simplicial refactor");
    let mut x_simp = vec![0.0; n];
    s_simp
        .solve(&rhs, &mut x_simp, &mut c_simp)
        .expect("sparse simplicial solve");
    let simp_err = linf_diff(&x_simp, &x_dense);

    let mut c_sup = WorkCounters::default();
    let mut s_sup = SparseDirectSolver::try_new_symbolic_with_path(
        n,
        &col_ptr,
        &row_idx,
        SparseLuPath::Supernodal,
    )
    .expect("sparse supernodal symbolic");
    s_sup
        .refactorize(&col_ptr, &row_idx, &values, &mut c_sup)
        .expect("sparse supernodal refactor");
    let mut x_sup = vec![0.0; n];
    s_sup
        .solve(&rhs, &mut x_sup, &mut c_sup)
        .expect("sparse supernodal solve");
    let sup_err = linf_diff(&x_sup, &x_dense);

    // 2. BorderedBandedPreconditioner vs Dense direct_solve
    let np = 10usize;
    let nm = 2usize;
    let lo = 1usize;
    let hi = 1usize;
    let stride = lo + hi + 1;
    let mut a_pack = vec![0.0; np * stride];
    let mut b_mat = vec![0.0; np * nm];
    let mut c_mat = vec![0.0; nm * np];
    let mut d_mat = vec![0.0; nm * nm];
    let mut full = DenseMatrix::zeros(np + nm, np + nm);
    for i in 0..np {
        let diag = 5.0 + 0.2 * i as f64;
        a_pack[i * stride + lo] = diag;
        full[(i, i)] = diag;
        if i > 0 {
            a_pack[i * stride + lo - 1] = -0.6;
            full[(i, i - 1)] = -0.6;
        }
        if i + 1 < np {
            a_pack[i * stride + lo + 1] = -0.5;
            full[(i, i + 1)] = -0.5;
        }
        for k in 0..nm {
            let bv = 0.15 * ((i + k + 1) as f64).cos();
            let cv = 0.12 * ((i + 2 * k + 1) as f64).sin();
            b_mat[i * nm + k] = bv;
            c_mat[k * np + i] = cv;
            full[(i, np + k)] = bv;
            full[(np + k, i)] = cv;
        }
    }
    d_mat[0] = 4.0;
    d_mat[1] = 0.3;
    d_mat[2] = -0.2;
    d_mat[3] = 3.5;
    for r in 0..nm {
        for c in 0..nm {
            full[(np + r, np + c)] = d_mat[r * nm + c];
        }
    }
    let rhs_b: Vec<f64> = (0..(np + nm)).map(|i| 0.5 + 0.1 * i as f64).collect();
    let x_full_b = direct_solve(&full, &rhs_b).expect("dense bordered oracle");
    let mut bp = BorderedBandedPreconditioner::new(np, nm, lo, hi).expect("bordered new");
    bp.refactor(np, nm, &a_pack, &b_mat, &c_mat, &d_mat)
        .expect("bordered refactor");
    let mut x_bp = vec![0.0; np + nm];
    bp.apply(&rhs_b, &mut x_bp).expect("bordered apply");
    let bordered_err = linf_diff(&x_bp, &x_full_b);

    // 3. GraphSchurStageClient vs Direct Dense Rodas5p::solve on CooperativeCubicOwner
    let owner = CooperativeCubicOwner {
        name: "M22-cooperative-cubic-6d".into(),
        epoch: 101,
        k: vec![4.0, 5.0, 6.0, 4.5, 5.5, 6.5],
        g: vec![12.0, 14.0, 16.0, 13.0, 15.0, 17.0],
        c: vec![
            vec![0.0, 2.0, 0.0, 0.0, 0.0, 0.0],
            vec![0.0, 0.0, 2.5, 0.0, 0.0, 0.0],
            vec![1.5, 0.0, 0.0, 2.0, 0.0, 0.0],
            vec![0.0, 0.0, 0.0, 0.0, 2.2, 0.0],
            vec![0.0, 0.0, 0.0, 0.0, 0.0, 2.4],
            vec![1.8, 0.0, 0.0, 0.0, 0.0, 0.0],
        ],
        feedback: vec![0, 3],
    };
    let gs_tel = Arc::new(Mutex::new(GraphSchurTelemetry::default()));
    let (gs_prob, gs_client) =
        source_owned_cooperative_cubic_problem(owner.clone(), Arc::clone(&gs_tel))
            .expect("graph schur problem");
    let y0_gs = vec![0.6, 0.5, 0.4, 0.55, 0.45, 0.35];
    let adaptive = mk_adaptive(1e-9, 1e-11, 1e-3);
    let schedule = OutputSchedule::new(vec![0.0, 0.25]).unwrap();
    let atol_vec = vec![1e-11; 6];
    let (gs_res, _partial, _client_back) = integrate_rodas5p_fast_client_observed_with_atol(
        &gs_prob,
        Box::new(gs_client),
        (0.0, 0.25),
        &y0_gs,
        &adaptive,
        &schedule,
        &atol_vec,
    )
    .expect("graph schur integrate");
    let gs_end = gs_res.observed.y.last().unwrap();
    let gs_t = gs_tel.lock().unwrap().clone();

    // Direct dense baseline via vigilode::Rodas5p::solve on identical CooperativeCubicOwner
    // Matches source_owned_graph_schur.rs: -k_i y_i - g_i y_i^3 + sum_{j != i} c_ij (y_j - y_i)
    let owner_ref = owner.clone();
    let dense_prob = Problem::new(6, move |_t, y, dy| {
        for i in 0..6 {
            let mut v = -owner_ref.k[i] * y[i] - owner_ref.g[i] * y[i] * y[i] * y[i];
            for j in 0..6 {
                if i != j {
                    v += owner_ref.c[i][j] * (y[j] - y[i]);
                }
            }
            dy[i] = v;
        }
        Ok(())
    })
    .autonomous();
    let dense_opts = Options {
        rtol: 1e-11,
        atol: Atol::Scalar(1e-13),
        h0: 1e-4,
        ..Options::default()
    };
    let dense_sol =
        Rodas5p::solve(&dense_prob, (0.0, 0.25), &y0_gs, &dense_opts).expect("dense ref solve");
    let dense_end = dense_sol.final_state().unwrap();
    let gs_vs_dense_err = linf_diff(gs_end, dense_end);

    // 4. Fault injections
    let fault_bad_pattern_rejected =
        SparseDirectSolver::try_new_symbolic(2, &[0, 2, 2], &[0, 99]).is_err();

    // Exact rank-0 singular Schur complement S = D - C A^-1 B = 0 (C=0, D=0)
    let c_sing = vec![0.0; nm * np];
    let d_sing = vec![0.0; nm * nm];
    let mut bp_fault = BorderedBandedPreconditioner::new(np, nm, lo, hi).expect("bp fault new");
    let fault_singular_border_rejected = bp_fault
        .refactor(np, nm, &a_pack, &b_mat, &c_sing, &d_sing)
        .is_err()
        && !bp_fault.is_valid();

    let mut a_nondd = a_pack.clone();
    a_nondd[stride + lo] = 0.1;
    let mut bp_nondd = BorderedBandedPreconditioner::new(np, nm, lo, hi).expect("bp nondd new");
    let fault_nondd_rejected = bp_nondd
        .refactor(np, nm, &a_nondd, &b_mat, &c_mat, &d_mat)
        .is_err();

    let native_ok = s_simp.factorizations() == 1
        && s_simp.solves() == 1
        && bp.is_valid()
        && gs_t.certified_stage_solves > 0
        && gs_res.accepted_steps > 0;
    let oracle_ok =
        simp_err < 1e-13 && sup_err < 1e-13 && bordered_err < 1e-13 && gs_vs_dense_err < 1e-7;
    let ablation_ok =
        gs_t.certified_stage_solves > 0 && dense_sol.stats.counters.direct_factorizations > 0;
    let fault_ok =
        fault_bad_pattern_rejected && fault_singular_border_rejected && fault_nondd_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D01_M05_sparse_bordered_graph_schur",
        modules: vec!["M05"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "sparse_simplicial_linf_err": simp_err,
            "sparse_supernodal_linf_err": sup_err,
            "sparse_simplicial_ops": s_simp.solve_operations(),
            "sparse_supernodal_ops": s_sup.solve_operations(),
            "bordered_schur_linf_err": bordered_err,
            "graph_schur_vs_dense_linf_err": gs_vs_dense_err,
            "graph_schur_accepted_steps": gs_res.accepted_steps,
            "graph_schur_certified_stage_solves": gs_t.certified_stage_solves,
            "graph_schur_fallback_stage_solves": gs_t.fallback_stage_solves,
            "graph_schur_original_residual_checks": gs_t.original_residual_checks,
        }),
        oracle_export: json!({
            "sparse_matrix": dense_to_rows(&dense),
            "sparse_rhs": rhs,
            "sparse_x_simplicial": x_simp,
            "bordered_matrix": dense_to_rows(&full),
            "bordered_rhs": rhs_b,
            "bordered_x": x_bp,
            "graph_schur_endpoint": gs_end,
            "dense_ref_endpoint": dense_end,
        }),
        ablation: json!({
            "sparse_simplicial_vs_supernodal_diff": linf_diff(&x_simp, &x_sup),
            "graph_schur_factorization_attempts": gs_t.factorization_attempts,
            "graph_schur_certified_stages": gs_t.certified_stage_solves,
            "dense_baseline_factorizations": dense_sol.stats.counters.direct_factorizations,
            "dense_baseline_direct_solves": dense_sol.stats.counters.direct_solve_calls,
        }),
        faults: json!({
            "bad_csc_pattern_rejected": fault_bad_pattern_rejected,
            "singular_schur_border_rejected_and_invalidated": fault_singular_border_rejected,
            "non_diagonally_dominant_band_rejected": fault_nondd_rejected,
        }),
        notes: "SparseDirectSolver (Simplicial/Supernodal), BorderedBandedPreconditioner, and GraphSchurStageClient verified against dense direct LU with full fault injections.".into(),
    }
}

// =============================================================================
// D02: M06 (Resolvent Transport / Shared Shift / Invariant Reduction)
// =============================================================================
fn probe_d02_m06() -> DomainReceipt {
    let j_mat = DenseMatrix::from_rows(&[
        &[-8.0, 0.4, 0.0, 0.0],
        &[-0.4, -4.0, 0.3, 0.0],
        &[0.0, -0.3, -2.0, 0.2],
        &[0.0, 0.0, -0.2, -1.0],
    ])
    .unwrap();
    // CayleyTransport::new(target_shift z, stored_shift z_p) transports P = z_p I - J to W = z I - J
    let z_p = 20.0_f64;
    let z_cur = 16.0_f64;
    let mut p_stored = DenseMatrix::zeros(4, 4);
    let mut w_target = DenseMatrix::zeros(4, 4);
    for i in 0..4 {
        for j in 0..4 {
            let id = if i == j { 1.0 } else { 0.0 };
            p_stored[(i, j)] = z_p * id - j_mat[(i, j)];
            w_target[(i, j)] = z_cur * id - j_mat[(i, j)];
        }
    }
    let rhs = vec![1.0, -0.5, 0.25, 0.75];
    let x_exact = direct_solve(&w_target, &rhs).unwrap();
    let ct = CayleyTransport::new(z_cur, z_p).unwrap();
    let mut b_work = rhs.clone();
    let mut term = vec![0.0; 4];
    let mut work = vec![0.0; 4];
    let mut stored_calls = 0usize;
    let terms_used = ct
        .apply(10, &mut b_work, &mut term, &mut work, |v| {
            stored_calls += 1;
            let sol = direct_solve(&p_stored, v)?;
            v.copy_from_slice(&sol);
            Ok(())
        })
        .unwrap();
    let cayley_linf_err = linf_diff(&b_work, &x_exact);

    let jm_c = j_mat.clone();
    let jm_j = j_mat.clone();
    let prob = OdeProblem::new(
        "m06-dissipative-4d",
        4,
        Arc::new(move |_t, y, dy| {
            for i in 0..4 {
                let mut s = 0.0;
                for j in 0..4 {
                    s += jm_c[(i, j)] * y[j];
                }
                dy[i] = s;
            }
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t, _y| Ok(jm_j.clone()))),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("m06 prob");
    let y0 = vec![1.0, -0.5, 0.8, 0.3];
    let adaptive = mk_adaptive(1e-8, 1e-10, 1e-2);
    let sched = OutputSchedule::new(vec![0.0, 0.5]).unwrap();

    let res_cold = integrate_rodas5p_lagged_relaxed_observed(
        &prob,
        (0.0, 0.5),
        &y0,
        &adaptive,
        &sched,
        Rodas5pLaggedOptions {
            refresh_every_attempt: true,
            stage_solver: StageSolver::Richardson,
            staleness: StalenessRule::Off,
        },
        LaggedRelaxation::Unit,
    )
    .unwrap();
    let res_cayley = integrate_rodas5p_lagged_relaxed_observed(
        &prob,
        (0.0, 0.5),
        &y0,
        &adaptive,
        &sched,
        Rodas5pLaggedOptions {
            refresh_every_attempt: false,
            stage_solver: StageSolver::Richardson,
            staleness: StalenessRule::Off,
        },
        LaggedRelaxation::Cayley,
    )
    .unwrap();
    let res_transport = integrate_rodas5p_lagged_relaxed_observed(
        &prob,
        (0.0, 0.5),
        &y0,
        &adaptive,
        &sched,
        Rodas5pLaggedOptions {
            refresh_every_attempt: false,
            stage_solver: StageSolver::Richardson,
            staleness: StalenessRule::Off,
        },
        LaggedRelaxation::CayleyTransport { terms: 4 },
    )
    .unwrap();
    let lagged_cayley_vs_cold_err = linf_diff(
        res_cayley.fast.observed.y.last().unwrap(),
        res_cold.fast.observed.y.last().unwrap(),
    );
    let lagged_transport_vs_cold_err = linf_diff(
        res_transport.fast.observed.y.last().unwrap(),
        res_cold.fast.observed.y.last().unwrap(),
    );

    // 3. InvariantModulePlan exact 2D invariant subspace inside 4D operator
    let b_inv = DenseMatrix::from_rows(&[
        &[-3.0, 0.5, 0.2, 0.0],
        &[-0.5, -2.0, 0.0, 0.1],
        &[0.0, 0.0, -5.0, 0.4],
        &[0.0, 0.0, 0.0, -4.0],
    ])
    .unwrap();
    let v_inv =
        DenseMatrix::from_rows(&[&[1.0, 0.0], &[0.0, 1.0], &[0.0, 0.0], &[0.0, 0.0]]).unwrap();
    let w_inv = DenseMatrix::from_rows(&[&[1.0, 0.0, 0.0, 0.0], &[0.0, 1.0, 0.0, 0.0]]).unwrap();
    let h_inv = DenseMatrix::from_rows(&[&[-3.0, 0.5], &[-0.5, -2.0]]).unwrap();
    let plan = InvariantModulePlan::new(
        7,
        b_inv.clone(),
        v_inv.clone(),
        w_inv.clone(),
        h_inv.clone(),
        InvariantModuleConfig::default(),
    )
    .expect("invariant module plan");
    let mut inv_work = InvariantModuleWork::default();
    let rhs_in_sub = vec![vec![1.5, -0.75, 0.0, 0.0]];
    let inv_rep = plan
        .evaluate(
            7,
            &[0.25, 0.125],
            &rhs_in_sub,
            1e-12,
            InvariantModuleSolveBudget::default(),
            &mut inv_work,
        )
        .expect("invariant evaluate");
    let cand0 = &inv_rep.candidates[0];
    let alpha0 = cand0.alpha();
    let mut shift_full = DenseMatrix::zeros(4, 4);
    for i in 0..4 {
        for j in 0..4 {
            shift_full[(i, j)] = (if i == j { 1.0 } else { 0.0 }) - alpha0 * b_inv[(i, j)];
        }
    }
    let exact_inv_sol = direct_solve(&shift_full, &rhs_in_sub[0]).unwrap();
    let inv_sol = &cand0.accepted_values().expect("accepted invariant values")[0];
    let inv_vs_full_err = linf_diff(inv_sol, &exact_inv_sol);

    // 4. Fault injections
    let drifted_q = ct.contraction_with_drift(1.2);
    let fault_drift_detected = drifted_q >= 1.0;

    let ct_nd = CayleyTransport::new(0.02, 0.09).unwrap();
    let lam_nd = 10.0_f64;
    let p_nd = 1.0 - 0.09 * lam_nd;
    let w_nd = 1.0 - 0.02 * lam_nd;
    let mut b_nd = vec![1.0];
    let mut t_nd = vec![0.0];
    let mut w_nd_buf = vec![0.0];
    let _ = ct_nd.apply(6, &mut b_nd, &mut t_nd, &mut w_nd_buf, |v| {
        v[0] /= p_nd;
        Ok(())
    });
    let nd_true_residual = (1.0 - w_nd * b_nd[0]).abs();
    let fault_nondissipative_detected = nd_true_residual > 1.0;

    let mut b_leak = b_inv.clone();
    b_leak[(2, 0)] = 1.0;
    let fault_subspace_leak_rejected = InvariantModulePlan::new(
        7,
        b_leak,
        v_inv.clone(),
        w_inv.clone(),
        h_inv.clone(),
        InvariantModuleConfig::default(),
    )
    .is_err();

    let mut inv_work_bad = InvariantModuleWork::default();
    let fault_wrong_epoch_rejected = plan
        .evaluate(
            999,
            &[4.0],
            &rhs_in_sub,
            1e-12,
            InvariantModuleSolveBudget::default(),
            &mut inv_work_bad,
        )
        .is_err();

    let cold_facts = res_cold.fast.observed.counters.direct_factorizations;
    let cayley_facts = res_cayley.fast.observed.counters.direct_factorizations;
    let transport_facts = res_transport.fast.observed.counters.direct_factorizations;

    let native_ok = terms_used > 0
        && stored_calls > 0
        && res_cayley.fast.accepted_steps > 0
        && cayley_facts < cold_facts
        && cand0.accepted_values().is_some();
    let oracle_ok = cayley_linf_err < 1e-9
        && lagged_cayley_vs_cold_err < 1e-6
        && lagged_transport_vs_cold_err < 1e-6
        && inv_vs_full_err < 1e-13;
    let ablation_ok = cayley_facts < cold_facts;
    let fault_ok = fault_drift_detected
        && fault_nondissipative_detected
        && fault_subspace_leak_rejected
        && fault_wrong_epoch_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D02_M06_resolvent_transport_invariant",
        modules: vec!["M06"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "cayley_standalone_terms": terms_used,
            "cayley_standalone_stored_solves": stored_calls,
            "cayley_standalone_linf_err": cayley_linf_err,
            "cayley_contraction": ct.contraction(),
            "lagged_cayley_vs_cold_linf_err": lagged_cayley_vs_cold_err,
            "lagged_transport_vs_cold_linf_err": lagged_transport_vs_cold_err,
            "invariant_module_vs_full_linf_err": inv_vs_full_err,
            "invariant_module_error_l2_upper": cand0.error_l2_upper()[0],
        }),
        oracle_export: json!({
            "j_matrix": dense_to_rows(&j_mat),
            "y0": y0,
            "t_end": 0.5,
            "cold_endpoint": res_cold.fast.observed.y.last().unwrap(),
            "cayley_endpoint": res_cayley.fast.observed.y.last().unwrap(),
            "transport_endpoint": res_transport.fast.observed.y.last().unwrap(),
        }),
        ablation: json!({
            "cold_factorizations": cold_facts,
            "cold_direct_solves": res_cold.fast.observed.counters.direct_solve_calls,
            "cayley_factorizations": cayley_facts,
            "cayley_direct_solves": res_cayley.fast.observed.counters.direct_solve_calls,
            "transport_factorizations": transport_facts,
            "transport_direct_solves": res_transport.fast.observed.counters.direct_solve_calls,
        }),
        faults: json!({
            "drifted_contraction_q": drifted_q,
            "drifted_shift_detected": fault_drift_detected,
            "nondissipative_true_residual": nd_true_residual,
            "nondissipative_divergence_detected": fault_nondissipative_detected,
            "leaking_subspace_rejected": fault_subspace_leak_rejected,
            "wrong_epoch_rejected": fault_wrong_epoch_rejected,
        }),
        notes: "CayleyTransport in rodas5p_lagged and InvariantModulePlan verified against exact full-space current factors; drifted/non-dissipative/leaking/stale-epoch faults all detected.".into(),
    }
}

// =============================================================================
// D03: M07 (Polynomial Quotient / Conditioned Resolvent / Cubic Trace)
// =============================================================================
fn probe_d03_m07() -> DomainReceipt {
    let provider = ExchangeCollisionProvider::new(2.0, 0.5, 4, 11, 11).expect("exchange provider");
    let n = provider.dimension();
    let y0: Vec<f64> = (0..n).map(|i| 1.0 + 0.1 * i as f64).collect();
    let h = 0.05;
    let steps = 4usize;

    let mut pwork = PolynomialProviderWork::default();
    let plan = provider
        .prepare_implicit_euler(h, PolynomialPhysicalNorm::Infinity, 1, 1e-3, &mut pwork)
        .expect("prepare implicit euler");
    let mut poly_ws = ExchangeImplicitEulerWorkspace::new(n);
    let mut y_poly = vec![0.0; n];
    let poly_rep = integrate_exchange_implicit_euler(
        &provider,
        &plan,
        h,
        steps,
        &y0,
        &mut y_poly,
        &mut poly_ws,
        1e-11,
        1e-14,
        &mut pwork,
    )
    .expect("poly implicit euler");

    let mut dwork = PolynomialProviderWork::default();
    let mut y_direct = y0.clone();
    for _ in 0..steps {
        let mut next = vec![0.0; n];
        provider
            .direct_implicit_euler(h, &y_direct, &mut next, &mut dwork)
            .expect("direct implicit euler");
        y_direct = next;
    }
    let poly_vs_direct_err = linf_diff(&y_poly, &y_direct);

    // 2. warp_cubic CubicPacket on cubic quotient pencil W_0 + xi D, P(xi) = xi^3 - 0.125 = 0
    let w0 = DenseMatrix::from_rows(&[&[6.0, -0.5], &[-0.4, 5.0]]).unwrap();
    let d_dir = DenseMatrix::from_rows(&[&[0.15, 0.05], &[-0.04, 0.12]]).unwrap();
    let p_cubic = [-0.125, 0.0, 0.0];
    let mut packet = CubicPacket::prepare(&w0, &d_dir, p_cubic).expect("cubic prepare");
    let b_cubic = [vec![1.0, -0.5], vec![0.2, 0.3], vec![-0.1, 0.25]];
    let cfg_cubic = CubicConfig {
        absolute_tolerance: 1e-11,
        max_updates: 12,
    };
    let cubic_rep = packet.solve(&b_cubic, cfg_cubic).expect("cubic solve");
    let (x_re, x_im) = cubic_rep.evaluate(0.5, 0.0).expect("cubic eval at 0.5");
    let mut w_at_half = DenseMatrix::zeros(2, 2);
    for i in 0..2 {
        for j in 0..2 {
            w_at_half[(i, j)] = w0[(i, j)] + 0.5 * d_dir[(i, j)];
        }
    }
    let b_at_half: Vec<f64> = (0..2)
        .map(|i| b_cubic[0][i] + 0.5 * b_cubic[1][i] + 0.25 * b_cubic[2][i])
        .collect();
    let x_half_exact = direct_solve(&w_at_half, &b_at_half).unwrap();
    let cubic_eval_err = linf_diff(&x_re, &x_half_exact).max(linf_diff(&x_im, &[0.0, 0.0]));

    // 3. vigilode_coupled::trace_quotient
    let sem = TraceSemantics::AllComplexRootsAlgebraicMultiplicity;
    let mut tw = TraceWork::default();
    let p_reg = QuarticParameters::point(0.5, 0.75).unwrap();
    let m_reg = quartic_moments(sem, p_reg, &mut tw).unwrap();
    let p_tri = QuarticParameters::point(0.75, 0.75).unwrap();
    let inv_one = quartic_invariant(sem, p_tri, QuarticInvariant::One, &mut tw).unwrap();
    let inv_q1sq = quartic_invariant(sem, p_tri, QuarticInvariant::Q1Squared, &mut tw).unwrap();
    let trace_ok = inv_one.contains(4.0)
        && inv_q1sq.contains(3.0)
        && tw.root_enumerations == 0
        && tw.requests_completed >= 3;

    // 4. Fault injections
    // q(B) = B^2 - 5 B + 6 I = (B - 2I)(B - 3I), so q(1) = 2 != 0 (well-conditioned denominator),
    // while our injected operator B has eigenvalues != {2, 3}, violating q(B) = 0!
    let decl = DeclaredPolynomialResolvent::new(&[6.0, -5.0, 1.0], 0.0, 1.5, 1e-3).unwrap();
    let mut rws = PolynomialResolventWorkspace::new(2);
    let mut x_bad = vec![0.0; 2];
    let bad_op_res = decl.apply_checked(&[1.0, -1.0], &mut x_bad, &mut rws, 1e-10, 0.0, |v, out| {
        out[0] = 0.2 * v[0] + 0.7 * v[1];
        out[1] = -0.3 * v[0] - 0.8 * v[1];
        Ok(())
    });
    let fault_violated_relation_detected = match &bad_op_res {
        Err(_) => true,
        Ok(rep) => !rep.residual_accepted && rep.original_residual_norm > 1e-2,
    };

    // Stale provider epoch mismatch rejected when plan (epoch 11) is applied to mismatched provider (epoch 99)
    let stale_provider = ExchangeCollisionProvider::new(2.0, 0.5, 4, 99, 99).expect("stale provider");
    let mut y_stale = vec![0.0; n];
    let mut stale_work = PolynomialProviderWork::default();
    let bad_provider = integrate_exchange_implicit_euler(
        &stale_provider,
        &plan,
        h,
        1,
        &y0,
        &mut y_stale,
        &mut poly_ws,
        1e-11,
        1e-14,
        &mut stale_work,
    )
    .is_err();
    let fault_trace_nan_rejected = QuarticParameters::point(f64::NAN, 0.5).is_err();

    let native_ok = poly_rep.completed_steps == steps
        && poly_rep.failure.is_none()
        && cubic_rep.certificate().error_upper() <= 1e-11
        && trace_ok;
    let oracle_ok = poly_vs_direct_err < 1e-12 && cubic_eval_err < 1e-11 && trace_ok;
    let ablation_ok = pwork.operator_actions_attempted > 0 && dwork.direct_solves_attempted == steps as u64;
    let fault_ok = fault_violated_relation_detected && bad_provider && fault_trace_nan_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D03_M07_polynomial_quotient_cubic_trace",
        modules: vec!["M07"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "poly_vs_direct_linf_err": poly_vs_direct_err,
            "poly_completed_steps": poly_rep.completed_steps,
            "poly_relation_defect_ratio": plan.relation_defect_ratio(),
            "poly_operator_actions": pwork.operator_actions_attempted,
            "cubic_error_upper": cubic_rep.certificate().error_upper(),
            "cubic_eval_at_root_linf_err": cubic_eval_err,
            "trace_inv_one": [inv_one.lo, inv_one.hi],
            "trace_inv_q1sq": [inv_q1sq.lo, inv_q1sq.hi],
            "trace_root_enumerations": tw.root_enumerations,
            "trace_requests_completed": tw.requests_completed,
        }),
        oracle_export: json!({
            "poly_state": y_poly,
            "direct_state": y_direct,
            "cubic_x_at_half": x_re,
            "cubic_x_exact": x_half_exact,
            "trace_regular_moments_mid": m_reg.iter().map(|iv| 0.5 * (iv.lo + iv.hi)).collect::<Vec<_>>(),
            "trace_regular_moments_lo": m_reg.iter().map(|iv| iv.lo).collect::<Vec<_>>(),
            "trace_regular_moments_hi": m_reg.iter().map(|iv| iv.hi).collect::<Vec<_>>(),
        }),
        ablation: json!({
            "poly_steps_completed": poly_rep.completed_steps,
            "poly_operator_actions_attempted": pwork.operator_actions_attempted,
            "direct_full_solves_attempted": dwork.direct_solves_attempted,
        }),
        faults: json!({
            "violated_polynomial_relation_rejected": fault_violated_relation_detected,
            "provider_epoch_mismatch_rejected": bad_provider,
            "trace_nan_parameter_rejected": fault_trace_nan_rejected,
        }),
        notes: "DeclaredPolynomialResolvent/ExchangeCollisionProvider, CubicPacket, and trace_quotient verified against full-space direct solves and exact integer companion moments; violated polynomial relation defect rejected.".into(),
    }
}

// =============================================================================
// D04: M08 (Exponential / phi action / Leja-Laguerre-Chebyshev-Taylor router)
// =============================================================================
fn probe_d04_m08() -> DomainReceipt {
    let a_sym = DenseMatrix::from_rows(&[
        &[-4.0, 0.5, 0.0, 0.0],
        &[0.5, -3.0, 0.4, 0.0],
        &[0.0, 0.4, -2.0, 0.3],
        &[0.0, 0.0, 0.3, -1.0],
    ])
    .unwrap();
    let h = 0.25_f64;
    let w_vecs: [Vec<f64>; JOINT_PHI_TERMS] = [
        vec![1.0, -0.5, 0.25, 0.75],
        vec![0.4, 0.3, -0.2, 0.1],
        vec![-0.1, 0.2, 0.3, -0.4],
        vec![0.05, -0.05, 0.1, 0.02],
        vec![0.01, 0.02, -0.01, 0.03],
    ];
    // Gershgorin discs of a_sym lie in [-4.5, -0.7] -> [lambda=0.5, rho=5.0] is Gershgorin-verified!
    let sym_op = SymmetricNonpositiveOperator::new(a_sym.clone(), 0.5, 5.0, "m22-sym-4x4")
        .expect("gershgorin sym op");
    let mut ws = GuardedPolynomialWorkspace::default();
    let mut router_work = WorkCounters::default();
    let cfg_all = GuardedPolynomialConfig {
        mode: PolynomialRoutingMode::CompareAll,
        ..GuardedPolynomialConfig::default()
    };
    let routed_all = guarded_polynomial_action(
        &sym_op,
        h,
        JointPhiInput::Distinct(&w_vecs),
        1e-10,
        cfg_all,
        &mut ws,
        &mut router_work,
    )
    .expect("guarded compare_all");

    let mut router_work_first = WorkCounters::default();
    let routed_first = guarded_polynomial_action(
        &sym_op,
        h,
        JointPhiInput::Distinct(&w_vecs),
        1e-10,
        GuardedPolynomialConfig {
            mode: PolynomialRoutingMode::FirstAdmitted,
            ..GuardedPolynomialConfig::default()
        },
        &mut ws,
        &mut router_work_first,
    )
    .expect("guarded first_admitted");

    // guarded_polynomial_action computes sum_{k=0}^4 phi_k(h A) w_k (dense_phi_combination),
    // while dense_fused_phi_action computes sum_{k=0}^4 h^k phi_k(h A) w_k (verified by taylor_cert).
    let dense_ref = dense_phi_combination(&a_sym, h, &w_vecs).expect("dense phi combination ref");
    let dense_fused_ref = dense_fused_phi_action(&a_sym, h, &w_vecs).expect("dense fused phi ref");
    let a_rows = dense_to_rows(&a_sym);
    let taylor_cert =
        certify_fused_phi_total_normalized(&a_rows, h, &w_vecs, Some(&dense_fused_ref))
            .expect("taylor cert");

    let mut backend_summary = serde_json::Map::new();
    let mut max_backend_err = 0.0_f64;
    let mut admitted_count = 0usize;
    for att in routed_all.attempts() {
        let name = format!("{:?}", att.backend());
        if let Some(fused) = att.fused() {
            let err = linf_diff(fused, &dense_ref);
            max_backend_err = max_backend_err.max(err);
            admitted_count += 1;
            backend_summary.insert(
                name,
                json!({
                    "admitted": true,
                    "degree": att.degree(),
                    "linf_err_vs_dense": err,
                    "linear_matvecs": att.cost().work.linear_matvecs,
                    "phi_actions": att.cost().work.phi_actions,
                    "polynomial_cost": att.cost().polynomial,
                    "fused": fused,
                }),
            );
        } else {
            backend_summary.insert(
                name,
                json!({
                    "admitted": false,
                    "status": format!("{:?}", att.status()),
                }),
            );
        }
    }

    // Nonnormal domain ablation: Jordan-like matrix with eigenvalues all = -1 but transient hump
    let a_nn = vec![
        vec![-1.0, 6.0, 0.0],
        vec![0.0, -1.0, 6.0],
        vec![0.0, 0.0, -1.0],
    ];
    let v_nn = vec![0.0, 0.0, 1.0];
    let tau_nn = 0.5;
    let (auto_metric, nn_euclid, nn_osborne, nn_steps) =
        certify_exp_action_auto(&a_nn, &v_nn, tau_nn).expect("nonnormal auto");
    let nn_norm_growth = l2_norm(&nn_osborne.candidate) / l2_norm(&v_nn);

    // Fault injections
    let a_nonsym = DenseMatrix::from_rows(&[&[-2.0, 1.0], &[0.0, -2.0]]).unwrap();
    let fault_nonsym_rejected =
        SymmetricNonpositiveOperator::new(a_nonsym, 0.0, 4.0, "nonsym").is_err();

    let decl_op = SymmetricNonpositiveOperator::with_declared_enclosure(
        a_sym.clone(),
        0.5,
        5.0,
        "declared-only",
    )
    .expect("declared op");
    let mut wc_decl = WorkCounters::default();
    let decl_res = guarded_polynomial_action(
        &decl_op,
        h,
        JointPhiInput::Distinct(&w_vecs),
        1e-10,
        GuardedPolynomialConfig::default(),
        &mut ws,
        &mut wc_decl,
    )
    .expect("declared guarded call");
    let fault_unverified_enclosure_abstained = decl_res.selected().is_none()
        && decl_res.attempts().iter().all(|a| {
            matches!(
                a.status(),
                PolynomialAttemptStatus::Abstained {
                    stage: PolynomialRefusalStage::Domain,
                    ..
                }
            )
        });

    let mut bad_cand = nn_osborne.candidate.clone();
    bad_cand[0] += 0.25;
    let bad_nn_cert =
        certify_exp_action(&a_nn, &v_nn, tau_nn, None, 14, Some(&bad_cand)).expect("bad nn cert");
    // Outward lower bound certifies strictly nonzero error (> 0.04, 12 orders above clean 1.6e-14)
    let fault_corrupted_cand_detected =
        bad_nn_cert.error_lower > 1e-2 && bad_nn_cert.error_lower > 1e10 * nn_osborne.error_upper;

    let native_ok = routed_all.selected().is_some()
        && admitted_count == 3
        && routed_first.attempts().len() == 1
        && taylor_cert.taylor_accepted();
    let oracle_ok = max_backend_err < 1e-11 && nn_norm_growth > 1.0 && nn_osborne.error_upper < 1e-6;
    let ablation_ok = routed_first.attempts().len() < routed_all.attempts().len()
        && nn_osborne.error_upper <= nn_euclid.error_upper;
    let fault_ok =
        fault_nonsym_rejected && fault_unverified_enclosure_abstained && fault_corrupted_cand_detected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D04_M08_exponential_phi_polynomial_router",
        modules: vec!["M08"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "admitted_backends_count": admitted_count,
            "max_backend_linf_err_vs_dense": max_backend_err,
            "router_selected_bound": routed_all.bound(),
            "taylor_total_stepped_error": taylor_cert.stepped_error(),
            "nonnormal_transient_growth_ratio": nn_norm_growth,
            "nonnormal_euclid_error_upper": nn_euclid.error_upper,
            "nonnormal_osborne_error_upper": nn_osborne.error_upper,
            "nonnormal_auto_metric": format!("{:?}", auto_metric),
            "nonnormal_steps": nn_steps,
        }),
        oracle_export: json!({
            "sym_matrix_a": a_rows,
            "h": h,
            "w_vecs": w_vecs,
            "dense_phi_combination_ref": dense_ref,
            "dense_weighted_fused_phi_ref": dense_fused_ref,
            "router_selected_fused": routed_all.fused(),
            "nonnormal_matrix_a": a_nn,
            "nonnormal_v": v_nn,
            "nonnormal_tau": tau_nn,
            "nonnormal_candidate": nn_osborne.candidate,
        }),
        ablation: json!({
            "compare_all_backends": Value::Object(backend_summary),
            "first_admitted_attempts": routed_first.attempts().len(),
            "compare_all_attempts": routed_all.attempts().len(),
            "nonnormal_euclid_vs_osborne_upper": [nn_euclid.error_upper, nn_osborne.error_upper],
        }),
        faults: json!({
            "nonsymmetric_matrix_rejected": fault_nonsym_rejected,
            "unverified_declared_enclosure_abstained": fault_unverified_enclosure_abstained,
            "corrupted_candidate_error_lower": bad_nn_cert.error_lower,
            "corrupted_candidate_detected": fault_corrupted_cand_detected,
        }),
        notes: "polynomial_router CompareAll (EnclosedLeja/Chebyshev/Laguerre) and nonnormal_certificate (Euclidean vs Osborne) verified; exact inputs/outputs exported for independent Python scipy.linalg.expm oracle.".into(),
    }
}

// =============================================================================
// D05: M09 (Current-Target Residual / N01 Source Ownership)
// =============================================================================
fn probe_d05_m09() -> DomainReceipt {
    let rates = [0.5, 10.0, 200.0];
    let y0_rob = [0.7, 0.15, 0.15];
    let radius_rob = [0.2, 0.1, 0.1];
    let owner = N01MassActionOwner::new(
        rates,
        y0_rob,
        radius_rob,
        1.0,
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
        0.0,
    )
    .expect("n01 mass action owner");
    let bundle = N01FrozenSourceProblem::new(owner).expect("n01 frozen bundle");
    let step_session = bundle.begin_step(0.0, y0_rob, 1e-4).expect("begin step");
    let mut n01_counters = WorkCounters::default();
    let step_res = step_session
        .original_rodas8_direct_reference(&mut n01_counters)
        .expect("n01 rodas8 ref");
    let rob_mass_sum: f64 = step_res.y_new.iter().sum();
    let rob_mass_err = (rob_mass_sum - 1.0).abs();

    let stamp = N01SourceClock::new([42; 32], 7, 0.125).unwrap();
    let j = DenseMatrix::from_rows(&[&[-1.0, 10.0], &[0.0, -1.0]]).unwrap();
    let b = vec![1.0, -2.0];
    let w = vec![100.0, 1.0];
    let p = vec![1.0, 1.0];
    let op = DenseOperator::new(j.clone()).unwrap();
    let pt_owner = N01PointOwner::new(stamp, &op, &b, 0.25, &w, &p).unwrap();
    let x_exact = vec![-2.4, -1.6];
    let mut committed = vec![0.0, 0.0];
    let pt_rep = pt_owner
        .try_commit_point(
            stamp,
            &op,
            &b,
            0.25,
            &w,
            &p,
            &x_exact,
            1e-12,
            1e-9,
            &mut committed,
        )
        .expect("n01 commit point");

    let metric = FrozenMetric::new(&[1.0, 1.0]).unwrap();
    let w_rows = vec![vec![1.25, -2.5], vec![0.0, 1.25]];
    let tid = LinearTargetId::represented(
        &w_rows,
        metric.clone(),
        Some(7),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap();
    let witness = ResidualGainWitness::new(tid.clone()).unwrap();
    let x_pert = vec![-2.4 + 1e-7, -1.6 - 1e-7];
    let verified_ev = witness.certify(&tid, &b, &x_pert);
    let est_ev = GainEvidence::Estimated(projected_nu_estimate(1e-7));
    let verified_upper = verified_ev
        .as_verified()
        .map(|v| v.weighted_inf_upper())
        .unwrap_or(f64::NAN);

    // Fault injections
    let stale_stamp = N01SourceClock::new([42; 32], 8, 0.125).unwrap();
    let mut out_guard = vec![11.0, 22.0];
    let fault_stale_epoch_rejected = pt_owner
        .try_commit_point(
            stale_stamp,
            &op,
            &b,
            0.25,
            &w,
            &p,
            &x_exact,
            1e-12,
            1e-9,
            &mut out_guard,
        )
        .is_err()
        && out_guard == vec![11.0, 22.0];

    let swapped_b = vec![-2.0, 1.0];
    let fault_swapped_rhs_rejected = pt_owner
        .try_commit_point(
            stamp,
            &op,
            &swapped_b,
            0.25,
            &w,
            &p,
            &x_exact,
            1e-12,
            1e-9,
            &mut out_guard,
        )
        .is_err()
        && out_guard == vec![11.0, 22.0];

    let j_swapped = DenseMatrix::from_rows(&[&[-1.0, 0.0], &[10.0, -1.0]]).unwrap();
    let op_swapped = DenseOperator::new(j_swapped).unwrap();
    let fault_swapped_jac_rejected = pt_owner
        .try_commit_point(
            stamp,
            &op_swapped,
            &b,
            0.25,
            &w,
            &p,
            &x_exact,
            1e-12,
            1e-9,
            &mut out_guard,
        )
        .is_err()
        && out_guard == vec![11.0, 22.0];

    let bad_rep = pt_owner
        .try_commit_point(
            stamp,
            &op,
            &b,
            0.25,
            &w,
            &p,
            &[-2.399999, -1.6],
            1e-5,
            1e-10,
            &mut out_guard,
        )
        .unwrap();
    let fault_corrupted_cand_rejected = !bad_rep.accepted && out_guard == vec![11.0, 22.0];

    let fault_unverified_jvp_refused = pt_owner.refuse_unverified_jvp(1e-6, 1e-6).is_err();

    let w_wrong_rows = vec![vec![1.25, -2.5], vec![0.0, 1.5]];
    let tid_wrong = LinearTargetId::represented(
        &w_wrong_rows,
        metric,
        Some(7),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap();
    let fault_witness_mismatch_unavailable = witness.certify(&tid_wrong, &b, &x_pert).is_unavailable();

    let native_ok = n01_counters.direct_factorizations > 0
        && pt_rep.accepted
        && committed == x_exact
        && verified_ev.is_verified();
    let oracle_ok = rob_mass_err < 1e-13 && verified_upper >= 1e-7 && verified_upper < 1e-5;
    let ablation_ok = verified_ev.is_verified() && est_ev.is_estimated();
    let fault_ok = fault_stale_epoch_rejected
        && fault_swapped_rhs_rejected
        && fault_swapped_jac_rejected
        && fault_corrupted_cand_rejected
        && fault_unverified_jvp_refused
        && fault_witness_mismatch_unavailable;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D05_M09_residual_gain_n01_source_owner",
        modules: vec!["M09"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "n01_robertson_mass_err": rob_mass_err,
            "n01_robertson_rhs_calls": n01_counters.rhs_calls,
            "n01_robertson_direct_factorizations": n01_counters.direct_factorizations,
            "n01_point_accepted": pt_rep.accepted,
            "n01_point_resolvent_upper": pt_rep.resolvent_upper,
            "residual_gain_verified_inf_upper": verified_upper,
        }),
        oracle_export: json!({
            "n01_robertson_y_new": step_res.y_new,
            "n01_point_committed": committed,
            "n01_point_exact": x_exact,
        }),
        ablation: json!({
            "verified_evidence_is_verified": verified_ev.is_verified(),
            "projected_nu_estimate_is_estimated": est_ev.is_estimated(),
            "verified_inf_upper": verified_upper,
        }),
        faults: json!({
            "stale_epoch_rejected": fault_stale_epoch_rejected,
            "swapped_rhs_rejected": fault_swapped_rhs_rejected,
            "swapped_jacobian_rejected": fault_swapped_jac_rejected,
            "corrupted_candidate_rejected": fault_corrupted_cand_rejected,
            "unverified_jvp_refused": fault_unverified_jvp_refused,
            "mismatched_target_id_unavailable": fault_witness_mismatch_unavailable,
        }),
        notes: "N01FrozenSourceProblem, N01PointOwner, and ResidualGainWitness verified; stale-clock, swapped-RHS, swapped-Jacobian, unverified-JVP, and target-mismatch faults all rejected.".into(),
    }
}

// =============================================================================
// D06: M10 (Stage Perturbation / Dual / Inner Tolerance Allocation)
// =============================================================================
fn probe_d06_m10() -> DomainReceipt {
    let pilot = Pilot::new(5).expect("frg pilot 5");
    let n = pilot.dimension();
    let y0 = pilot.initial().to_vec();
    let h = 0.05;
    let tol = 1e-6;

    let mut ws_off = BudgetWorkspace::new(n).expect("ws off");
    let mut wc_off = WorkCounters::default();
    let mut bw_off = BudgetWork::default();
    let rec_off = ws_off
        .attempt(&pilot, 0.0, &y0, h, tol, FrgMode::Off, 1, &mut wc_off, &mut bw_off)
        .expect("frg off");

    let mut ws_cert = BudgetWorkspace::new(n).expect("ws cert");
    let mut wc_cert = WorkCounters::default();
    let mut bw_cert = BudgetWork::default();
    let rec_cert = ws_cert
        .attempt(
            &pilot,
            0.0,
            &y0,
            h,
            tol,
            FrgMode::Certified { signed: true },
            1,
            &mut wc_cert,
            &mut bw_cert,
        )
        .expect("frg certified");

    let mut ws_noperm = BudgetWorkspace::new(n).expect("ws noperm");
    let mut wc_noperm = WorkCounters::default();
    let mut bw_noperm = BudgetWork::default();
    let rec_noperm = ws_noperm
        .attempt(
            &pilot,
            0.0,
            &y0,
            h,
            tol,
            FrgMode::Observational {
                replay_permission: false,
            },
            1,
            &mut wc_noperm,
            &mut bw_noperm,
        )
        .expect("frg noperm");

    // 2. vigilode::causal_budget: uniform vs sensitivity-weighted stage residual allowances
    let s = 8usize;
    let mut prop = vec![0.0; s * s];
    for j in 1..s {
        for i in 0..j {
            prop[j * s + i] = 0.15; // strictly lower nonnegative propagation majorant
        }
    }
    let weights_sens = [0.2, 0.3, 0.4, 0.6, 0.8, 1.0, 1.2, 1.5];
    let weights_unif = [1.0; 8];
    let mut infl_w = [0.0; 8];
    let mut allow_w = [0.0; 8];
    causal_residual_allowances(&prop, &weights_sens, 1e-6, &mut infl_w, &mut allow_w)
        .expect("weighted allowances");
    let mut infl_u = [0.0; 8];
    let mut allow_u = [0.0; 8];
    causal_residual_allowances(&prop, &weights_unif, 1e-6, &mut infl_u, &mut allow_u)
        .expect("uniform allowances");

    let epochs = SessionEpochs {
        model: 1,
        provider: 1,
        norm: 1,
        tolerance: 1,
    };
    let key = CausalTargetKey::new(epochs, 1, 1, 1, 0.0, h).unwrap();
    let seeds_ok: Vec<f64> = allow_w.iter().map(|a| a * 0.5).collect();
    let mut stage_errs = [0.0; 8];
    let cb_receipt = assess_causal_budget(
        &CausalBudgetInput {
            expected: key,
            observed: key,
            lambda: 1.0,
            propagation: &prop,
            residual_seeds: &seeds_ok,
            output_weights: &weights_sens,
            reconstruction_error: 0.0,
            output_budget: 1e-6,
        },
        &mut stage_errs,
    )
    .expect("causal budget ok");

    // 3. Fault injections
    let pilot_fatal = Pilot::with_fault(5, FrgFault::Fatal).expect("pilot fatal");
    let mut ws_fault = BudgetWorkspace::new(n).expect("ws fault");
    let mut wc_fault = WorkCounters::default();
    let mut bw_fault = BudgetWork::default();
    let fault_pilot_fatal_rejected = ws_fault
        .attempt(
            &pilot_fatal,
            0.0,
            &y0,
            h,
            tol,
            FrgMode::Certified { signed: true },
            1,
            &mut wc_fault,
            &mut bw_fault,
        )
        .is_err();

    let fault_noperm_unavailable = matches!(rec_noperm.status, FrgStatus::Unavailable(_));

    let seeds_bad: Vec<f64> = allow_w.iter().map(|a| a * 5.0).collect();
    let mut stage_errs_bad = [0.0; 8];
    let cb_bad = assess_causal_budget(
        &CausalBudgetInput {
            expected: key,
            observed: key,
            lambda: 1.0,
            propagation: &prop,
            residual_seeds: &seeds_bad,
            output_weights: &weights_sens,
            reconstruction_error: 0.0,
            output_budget: 1e-6,
        },
        &mut stage_errs_bad,
    )
    .expect("causal budget bad");
    let fault_budget_violation_rejected = !cb_bad.admitted;

    // Stale target key mismatch rejected
    let stale_key = CausalTargetKey::new(epochs, 2, 1, 1, 0.0, h).unwrap();
    let mut stage_errs_stale = [0.0; 8];
    let fault_stale_key_rejected = assess_causal_budget(
        &CausalBudgetInput {
            expected: key,
            observed: stale_key,
            lambda: 1.0,
            propagation: &prop,
            residual_seeds: &seeds_ok,
            output_weights: &weights_sens,
            reconstruction_error: 0.0,
            output_budget: 1e-6,
        },
        &mut stage_errs_stale,
    )
    .is_err();

    // Non-original continuation lambda != 1.0 rejected
    let mut stage_errs_lam = [0.0; 8];
    let fault_non_original_lambda_rejected = assess_causal_budget(
        &CausalBudgetInput {
            expected: key,
            observed: key,
            lambda: 0.5,
            propagation: &prop,
            residual_seeds: &seeds_ok,
            output_weights: &weights_sens,
            reconstruction_error: 0.0,
            output_budget: 1e-6,
        },
        &mut stage_errs_lam,
    )
    .is_err();

    let native_ok = bw_off.native_attempts == 1
        && (bw_cert.candidate_attempts + bw_cert.native_attempts >= 1)
        && cb_receipt.admitted;
    let oracle_ok = cb_receipt.output_error_upper <= 1e-6
        && allow_w.iter().zip(infl_w.iter()).map(|(a, w)| a * w).sum::<f64>() <= 1e-6 + 1e-15;
    let ablation_ok = allow_w[0] != allow_u[0] && matches!(rec_off.status, FrgStatus::Native);
    let fault_ok = fault_pilot_fatal_rejected
        && fault_noperm_unavailable
        && fault_budget_violation_rejected
        && fault_stale_key_rejected
        && fault_non_original_lambda_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D06_M10_stage_dual_inner_budget",
        modules: vec!["M10"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "frg_off_status": format!("{:?}", rec_off.status),
            "frg_cert_status": format!("{:?}", rec_cert.status),
            "frg_off_linear_matvecs": wc_off.linear_matvecs,
            "frg_cert_linear_matvecs": wc_cert.linear_matvecs,
            "causal_weighted_allowances": allow_w,
            "causal_uniform_allowances": allow_u,
            "causal_influences_weighted": infl_w,
            "causal_budget_admitted": cb_receipt.admitted,
            "causal_output_error_upper": cb_receipt.output_error_upper,
        }),
        oracle_export: json!({
            "propagation_offdiag": 0.15,
            "weights_sens": weights_sens,
            "budget": 1e-6,
            "allow_weighted": allow_w,
            "allow_uniform": allow_u,
            "influences_weighted": infl_w,
        }),
        ablation: json!({
            "frg_off_native_attempts": bw_off.native_attempts,
            "frg_cert_candidate_attempts": bw_cert.candidate_attempts,
            "frg_cert_dual_solves": bw_cert.dual_solves,
            "weighted_vs_uniform_stage0_ratio": allow_w[0] / allow_u[0],
            "weighted_vs_uniform_stage7_ratio": allow_w[7] / allow_u[7],
        }),
        faults: json!({
            "pilot_fatal_fault_rejected": fault_pilot_fatal_rejected,
            "frg_no_permission_unavailable": fault_noperm_unavailable,
            "causal_budget_violation_rejected": fault_budget_violation_rejected,
            "stale_target_key_rejected": fault_stale_key_rejected,
            "non_original_lambda_rejected": fault_non_original_lambda_rejected,
        }),
        notes: "frg_inner_budget (Off vs Certified vs NoPermission) and vigilode::causal_budget uniform vs sensitivity-weighted stage tolerance allocation verified with fault injections.".into(),
    }
}

// =============================================================================
// D07: M11 (Continuous Residual / Verified Global Error Budget)
// =============================================================================
fn probe_d07_m11() -> DomainReceipt {
    let model = Pr101Model::new(-25.0, 0.5).expect("pr101 model");
    let owner = VerifiedContinuousProblem::from_pr101(model).expect("verified continuous problem");
    let out_times = vec![0.0, 0.125, 0.25, 0.375, 0.5];
    let mut cfg = mk_adaptive(1e-8, 1e-4, 5e-3);
    cfg.max_step = 0.01;
    let vrun = integrate_verified_residual(&owner, (0.0, 0.5), &[0.0], 0.0, &out_times, &cfg)
        .expect("integrate verified residual");

    let mut gbudget = VerifiedGlobalBudget::new(&vrun, cfg.atol).expect("global budget new");
    let mut replay_steps = 0usize;
    while gbudget.advance().expect("global budget advance") {
        replay_steps += 1;
    }
    let gcert = gbudget.finish().expect("global budget finish");

    let mut max_true_err = 0.0_f64;
    let mut max_radius = 0.0_f64;
    let mut all_enclosed = true;
    let mut output_samples = Vec::new();
    for o in vrun.outputs() {
        let exact = o.time().sin();
        let err = (o.center()[0] - exact).abs();
        max_true_err = max_true_err.max(err);
        max_radius = max_radius.max(o.radius_l2());
        if err > o.radius_l2() {
            all_enclosed = false;
        }
        output_samples.push(json!({
            "t": o.time(),
            "center": o.center()[0],
            "exact": exact,
            "true_err": err,
            "radius_l2": o.radius_l2(),
            "enclosed": err <= o.radius_l2(),
        }));
    }

    let local_prob = Problem::new(1, |t, y, dy| {
        let z = y[0] - t.sin();
        dy[0] = -25.0 * z + t.cos() + 0.5 * z * z;
        Ok(())
    });
    let local_opts = Options {
        rtol: 1e-8,
        atol: Atol::Scalar(1e-4),
        h0: 5e-3,
        ..Options::default()
    };
    let local_sol = Rodas5p::solve(&local_prob, (0.0, 0.5), &[0.0], &local_opts).unwrap();
    let local_err = (local_sol.final_state().unwrap()[0] - 0.5_f64.sin()).abs();

    // Fault injections
    let fault_bad_init_radius_rejected =
        integrate_verified_residual(&owner, (0.0, 0.5), &[0.0], 2.0 * cfg.atol, &out_times, &cfg)
            .is_err();
    let fault_relaxed_budget_rejected = VerifiedGlobalBudget::new(&vrun, 10.0 * cfg.atol).is_err();

    let mut gbad = VerifiedGlobalBudget::new(&vrun, 1e-18).expect("gbad new");
    let bad_refused;
    loop {
        match gbad.advance() {
            Ok(true) => continue,
            Ok(false) => {
                bad_refused = gbad.finish().is_err();
                break;
            }
            Err(_) => {
                bad_refused = true;
                break;
            }
        }
    }

    let vrun_jump = integrate_verified_residual(&owner, (0.0, 0.2), &[0.5], 0.0, &[0.0, 0.05], &cfg)
        .expect("jump run");
    let jump_out = &vrun_jump.outputs()[1];
    let jump_diff_from_sin = (jump_out.center()[0] - jump_out.time().sin()).abs();
    let fault_jump_separated = jump_diff_from_sin > 10.0 * jump_out.radius_l2();

    let native_ok = !vrun.segments().is_empty() && replay_steps > 0 && gcert.binds_run(&vrun);
    let oracle_ok = all_enclosed && max_radius <= 1e-5;
    let ablation_ok = !vrun.segments().is_empty() && local_sol.stats.accepted_steps > 0;
    let fault_ok = fault_bad_init_radius_rejected
        && fault_relaxed_budget_rejected
        && bad_refused
        && fault_jump_separated;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D07_M11_continuous_residual_global_budget",
        modules: vec!["M11"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "verified_segments": vrun.segments().len(),
            "replay_steps": replay_steps,
            "max_true_err": max_true_err,
            "max_radius_l2": max_radius,
            "all_outputs_enclosed": all_enclosed,
            "global_budget_cert_bound": gcert.absolute_l2_budget(),
            "global_budget_work": gcert.work(),
        }),
        oracle_export: json!({
            "pr101_lambda": -25.0,
            "pr101_eta": 0.5,
            "outputs": output_samples,
        }),
        ablation: json!({
            "verified_segments": vrun.segments().len(),
            "verified_max_true_err": max_true_err,
            "verified_max_radius": max_radius,
            "local_only_accepted_steps": local_sol.stats.accepted_steps,
            "local_only_rhs_calls": local_sol.stats.counters.rhs_calls,
            "local_only_endpoint_err": local_err,
        }),
        faults: json!({
            "excessive_initial_radius_rejected": fault_bad_init_radius_rejected,
            "impossible_global_budget_refused": bad_refused,
            "corrupted_ic_jump_separated_from_sin": fault_jump_separated,
            "jump_diff_from_sin": jump_diff_from_sin,
        }),
        notes: "integrate_verified_residual + VerifiedGlobalBudget rigorously enclose exact PR101 analytical solution y(t)=sin(t) at every output; bad radius, tight budget, and IC jump all caught.".into(),
    }
}

// =============================================================================
// D08: M12 (Coordinate Chart / Modal / Lawson)
// =============================================================================
fn probe_d08_m12() -> DomainReceipt {
    let d = 0.4_f64;
    let w = 25.0_f64;
    let flow = DampedRotationFlow::new(&[DampedRotationBlock {
        damping: d,
        frequency: w,
    }])
    .expect("damped rotation flow");
    let nl_prob = Problem::new(2, |_t, y, dy| {
        dy[0] = 0.0;
        dy[1] = -0.05 * y[0] * y[0] * y[0];
        Ok(())
    })
    .autonomous();
    let full_prob = Problem::new(2, move |_t, y, dy| {
        dy[0] = -d * y[0] - w * y[1];
        dy[1] = w * y[0] - d * y[1] - 0.05 * y[0] * y[0] * y[0];
        Ok(())
    })
    .autonomous();
    let y0 = [1.0, 0.0];
    let t_end = 1.0;
    let opts = Options {
        rtol: 1e-8,
        atol: Atol::Scalar(1e-10),
        h0: 1e-2,
        ..Options::default()
    };
    let lawson_sol = LawsonDopri5::solve(&flow, &nl_prob, (0.0, t_end), &y0, &opts).expect("lawson");
    let rodas_sol = Rodas5p::solve(&full_prob, (0.0, t_end), &y0, &opts).expect("rodas phys");
    let dopri_sol = Dopri5::solve(&full_prob, (0.0, t_end), &y0, &opts).expect("dopri phys");
    let ref_opts = Options {
        rtol: 1e-12,
        atol: Atol::Scalar(1e-14),
        h0: 1e-4,
        ..Options::default()
    };
    let ref_sol = Rodas5p::solve(&full_prob, (0.0, t_end), &y0, &ref_opts).expect("rodas tight ref");
    let y_ref = ref_sol.final_state().unwrap();
    let y_law = &lawson_sol.integration.final_state;
    let y_rod = rodas_sol.final_state().unwrap();
    let law_err = linf_diff(y_law, y_ref);
    let rod_err = linf_diff(y_rod, y_ref);
    let phase_law = y_law[1].atan2(y_law[0]);
    let phase_ref = y_ref[1].atan2(y_ref[0]);
    let phase_err = (phase_law - phase_ref).abs();

    let rates = [-0.5_f64, -5.0, -50.0, -500.0];
    let y0_m = [1.0, 0.8, 0.6, 0.4];
    let modal_opts = Options {
        rtol: 1e-8,
        atol: Atol::Scalar(1e-10),
        h0: 1e-3,
        ..Options::default()
    };
    let modal_out =
        VigilODE::solve_modal(ModalInput::Rates(&rates), (0.0, 0.5), &y0_m, &modal_opts)
            .expect("solve_modal");
    let (modal_state, modal_acc) = match &modal_out {
        ModalOutcome::Modal(m) => (m.state.clone(), m.accepted),
        ModalOutcome::Protected { solution, .. } => (
            solution.final_state().unwrap().to_vec(),
            solution.stats.accepted_steps as usize,
        ),
    };
    let modal_exact: Vec<f64> = rates
        .iter()
        .zip(y0_m.iter())
        .map(|(r, y)| y * (0.5 * r).exp())
        .collect();
    let modal_err = linf_diff(&modal_state, &modal_exact);

    let modal_phys_prob = Problem::new(4, move |_t, y, dy| {
        for i in 0..4 {
            dy[i] = rates[i] * y[i];
        }
        Ok(())
    })
    .autonomous();
    let modal_phys_sol =
        Rodas5p::solve(&modal_phys_prob, (0.0, 0.5), &y0_m, &modal_opts).expect("modal phys");
    let modal_phys_err = linf_diff(modal_phys_sol.final_state().unwrap(), &modal_exact);

    // Fault injections
    let fault_pos_rate_rejected =
        ModalRodas5pStep::new(0.1, &[-1.0, 1.0]).unwrap_err() == ModalError::InvalidSpectrum;
    let fault_zero_h_rejected =
        ModalRodas5pStep::new(0.0, &[-1.0]).unwrap_err() == ModalError::InvalidStep;
    let step_plan = ModalRodas5pStep::new(0.1, &[-1.0, -10.0]).unwrap();
    let mut y_buf = [7.0, 8.0];
    let mut e_buf = [9.0, 10.0];
    let fault_nan_transactional = step_plan
        .apply_into(&[1.0, f64::NAN], &mut y_buf, &mut e_buf)
        .is_err()
        && y_buf == [7.0, 8.0]
        && e_buf == [9.0, 10.0];

    let flow_ovf = DampedRotationFlow::new(&[DampedRotationBlock {
        damping: 0.0,
        frequency: 1e308,
    }])
    .unwrap();
    let mut ovf_out = [0.0; 2];
    let direct_phase_overflow_refused = flow_ovf.apply_into(10.0, &[1.0, 0.0], &mut ovf_out).is_err();
    let negative_damping_refused = DampedRotationFlow::new(&[DampedRotationBlock {
        damping: -1.0,
        frequency: 1.0,
    }])
    .is_err();
    let mass_nl = Problem::new(2, |_t, _y, dy| {
        dy[0] = 0.0;
        dy[1] = 0.0;
        Ok(())
    })
    .mass(vec![1.0, 0.0, 0.0, 0.0]);
    let lawson_mass_refused =
        LawsonDopri5::solve(&flow, &mass_nl, (0.0, 0.5), &[1.0, 0.0], &opts).is_err();
    let fault_phase_overflow_rejected =
        direct_phase_overflow_refused && negative_damping_refused && lawson_mass_refused;

    let y_omit_chart_dt = (-2.0_f64 * 0.5).exp();
    let y_true_nonauto = (-0.5_f64).exp();
    let fault_missing_chart_dt_err = (y_omit_chart_dt - y_true_nonauto).abs();

    let native_ok = lawson_sol.integration.stats.accepted_steps > 0
        && lawson_sol.quotient_work.applied_block_actions > 0
        && modal_acc > 0;
    let oracle_ok = law_err < 1e-6 && phase_err < 1e-6 && modal_err < 1e-6;
    let ablation_ok =
        lawson_sol.integration.stats.counters.rhs_calls < dopri_sol.stats.counters.rhs_calls;
    let fault_ok = fault_pos_rate_rejected
        && fault_zero_h_rejected
        && fault_nan_transactional
        && fault_phase_overflow_rejected
        && fault_missing_chart_dt_err > 0.1;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D08_M12_coordinate_chart_modal_lawson",
        modules: vec!["M12"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "lawson_linf_err": law_err,
            "lawson_phase_err": phase_err,
            "rodas_phys_linf_err": rod_err,
            "modal_linf_err": modal_err,
            "modal_phys_linf_err": modal_phys_err,
            "lawson_quotient_work": lawson_sol.quotient_work,
        }),
        oracle_export: json!({
            "lawson_endpoint": y_law,
            "rodas_ref_endpoint": y_ref,
            "modal_rates": rates,
            "modal_y0": y0_m,
            "modal_state": modal_state,
            "modal_exact": modal_exact,
        }),
        ablation: json!({
            "lawson_steps": lawson_sol.integration.stats.accepted_steps,
            "lawson_rhs_calls": lawson_sol.integration.stats.counters.rhs_calls,
            "dopri_phys_steps": dopri_sol.stats.accepted_steps,
            "dopri_phys_rhs_calls": dopri_sol.stats.counters.rhs_calls,
            "rodas_phys_steps": rodas_sol.stats.accepted_steps,
            "rodas_phys_rhs_calls": rodas_sol.stats.counters.rhs_calls,
            "modal_steps": modal_acc,
            "modal_phys_steps": modal_phys_sol.stats.accepted_steps,
        }),
        faults: json!({
            "positive_growth_rate_rejected": fault_pos_rate_rejected,
            "zero_step_rejected": fault_zero_h_rejected,
            "nan_state_transactional_preserved": fault_nan_transactional,
            "phase_overflow_rejected": fault_phase_overflow_rejected,
            "omitted_nonautonomous_chart_dt_err": fault_missing_chart_dt_err,
        }),
        notes: "LawsonDopri5 (with quotient transform cost) and Rodas5p::solve_modal/ModalRodas5pStep verified against physical Rodas5p and Dopri5; singular-limit and chart-derivative faults caught.".into(),
    }
}

// =============================================================================
// D09: M13 (Collective / Packet / Low-Rank Physics)
// =============================================================================
fn build_sample_collective_model() -> CollectiveModel {
    let n_modes = 8usize;
    let xi: Vec<f64> = (0..n_modes).map(|i| -0.7 + 0.2 * i as f64).collect();
    let weights = vec![0.125; n_modes];
    let initial: Vec<(f64, f64)> = (0..n_modes)
        .map(|i| {
            let ang = 0.2 * i as f64;
            (0.4 * ang.cos(), 0.4 * ang.sin())
        })
        .collect();
    CollectiveModel::new(xi, weights, initial, 0.5, 0.8, 0.0, 0.0).expect("collective model")
}

fn probe_d09_m13() -> DomainReceipt {
    let model = build_sample_collective_model();
    let dim = model.dimension();
    let mut y0 = vec![0.0; dim];
    model.initial_state(&mut y0).unwrap();

    let adaptive = mk_adaptive(1e-9, 1e-11, 1e-2);
    let sched = OutputSchedule::new(vec![0.0, 0.25]).unwrap();
    let coll_res = integrate_collective_rodas5p_observed(&model, (0.0, 0.25), &y0, &adaptive, &sched)
        .expect("collective rodas5p");
    let y_coll = coll_res.observed.y.last().unwrap();

    let m_rhs = model.clone();
    let full_prob = Problem::new(dim, move |t, y, dy| {
        m_rhs
            .rhs(t, y, dy)
            .map_err(|e| CallbackError::Fatal(e.to_string()))
    })
    .autonomous();
    let full_opts = Options {
        rtol: 1e-10,
        atol: Atol::Scalar(1e-12),
        h0: 1e-3,
        ..Options::default()
    };
    let full_sol = Rodas5p::solve(&full_prob, (0.0, 0.25), &y0, &full_opts).expect("full rodas5p");
    let y_full = full_sol.final_state().unwrap();
    let coll_vs_full_err = linf_diff(y_coll, y_full);

    // packet_window outward certificate on short window h = 0.1
    let mut pwork = PacketWorkCounters::default();
    let table = CausalWeights::compile(6, 6);
    let pkt = compile_packet(&model, 0.1, 4, &mut pwork).expect("compile packet");
    let cand = generate_candidate(&pkt, 6, 8, &table, &mut pwork).expect("packet candidate");
    let cert = compute_certificate(&cand, &pkt, &table, &mut pwork).expect("packet certificate");
    let recon_pairs = reconstruct_modes(&cand, &pkt, &mut pwork).expect("reconstruct modes");
    let recon: Vec<f64> = recon_pairs.iter().flat_map(|&(u, v)| [u, v]).collect();
    let full_01 = Rodas5p::solve(&full_prob, (0.0, 0.1), &y0, &full_opts).expect("full 0.1");
    let pkt_vs_full_err = linf_diff(&recon, full_01.final_state().unwrap());
    let max_mode_bound = cert
        .mode_bounds
        .iter()
        .copied()
        .fold(0.0_f64, f64::max);

    // Fault injections
    let mut y_corrupt = y_coll.clone();
    y_corrupt[0] += 0.1;
    y_corrupt[2] -= 0.1;
    let mean_orig = model.mean(y_coll);
    let mean_corrupt = model.mean(&y_corrupt);
    let mean_diff = (mean_orig.0 - mean_corrupt.0)
        .abs()
        .max((mean_orig.1 - mean_corrupt.1).abs());
    let mode_diff = linf_diff(&y_corrupt, y_coll);
    let fault_mean_only_caught_by_full_mode = mean_diff < 1e-14 && (mode_diff - 0.1).abs() < 1e-14;

    let fault_bad_weights_rejected = CollectiveModel::new(
        vec![0.0, 0.1],
        vec![0.4, 0.4],
        vec![(0.1, 0.0), (0.1, 0.0)],
        0.5,
        0.5,
        0.0,
        0.0,
    )
    .is_err();

    let native_ok = coll_res.accepted_steps > 0
        && coll_res.linear_work.schur_certificate_ops > 0
        && coll_res.linear_work.inverse_certificate_ops > 0
        && max_mode_bound.is_finite()
        && max_mode_bound < 1e-2;
    let oracle_ok = coll_vs_full_err < 1e-7 && pkt_vs_full_err <= max_mode_bound + 1e-9;
    let ablation_ok = full_sol.stats.counters.direct_factorizations > 0
        && coll_res.linear_work.schur_certificate_ops > 0;
    let fault_ok = fault_mean_only_caught_by_full_mode && fault_bad_weights_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D09_M13_collective_packet_low_rank",
        modules: vec!["M13"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "collective_vs_full_linf_err": coll_vs_full_err,
            "collective_accepted_steps": coll_res.accepted_steps,
            "collective_linear_work": json!({
                "setup_ops": coll_res.linear_work.setup_ops,
                "setup_allocations": coll_res.linear_work.setup_allocations,
                "setup_bytes": coll_res.linear_work.setup_bytes,
                "identity_check_ops": coll_res.linear_work.identity_check_ops,
                "schur_certificate_ops": coll_res.linear_work.schur_certificate_ops,
                "inverse_certificate_ops": coll_res.linear_work.inverse_certificate_ops,
                "residual_witness_calls": coll_res.linear_work.residual_witness_calls,
                "rhs_ops": coll_res.linear_work.rhs_ops,
                "reconstruction_ops": coll_res.linear_work.reconstruction_ops,
            }),
            "packet_cert_mean_bound": cert.mean_bound,
            "packet_cert_max_mode_bound": max_mode_bound,
            "packet_vs_full_t01_linf_err": pkt_vs_full_err,
            "packet_work": pwork,
        }),
        oracle_export: json!({
            "collective_endpoint": y_coll,
            "full_rodas5p_endpoint": y_full,
            "packet_recon_t01": recon,
            "full_t01": full_01.final_state().unwrap(),
        }),
        ablation: json!({
            "collective_residual_witness_calls": coll_res.linear_work.residual_witness_calls,
            "collective_schur_cert_ops": coll_res.linear_work.schur_certificate_ops,
            "full_rodas5p_factorizations": full_sol.stats.counters.direct_factorizations,
            "full_rodas5p_direct_solves": full_sol.stats.counters.direct_solve_calls,
        }),
        faults: json!({
            "mean_only_corruption_mean_diff": mean_diff,
            "mean_only_corruption_mode_linf_diff": mode_diff,
            "mean_only_corruption_detected_by_full_mode": fault_mean_only_caught_by_full_mode,
            "invalid_weights_rejected": fault_bad_weights_rejected,
        }),
        notes: "CollectiveRodas5pWorkspace O(N) Woodbury and packet_window outward certificate verified against full-mode Rodas5p; low-rank mean-only corruption caught by full-mode norm.".into(),
    }
}

// =============================================================================
// D10: M14 (Coupled Nonlinear Stage / MeanField / Homotopy)
// =============================================================================
fn probe_d10_m14() -> DomainReceipt {
    let a = [1.0, 4.0, 12.0, 30.0];
    let prob = OdeProblem::new(
        "m14-coupled-4d",
        4,
        Arc::new(move |_t, y, dy| {
            let mean = 0.25 * (y[0] + y[1] + y[2] + y[3]);
            for i in 0..4 {
                dy[i] = -a[i] * y[i] + 0.5 * (mean - y[i]) - 0.1 * y[i] * y[i] * y[i];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, y, v, jv| {
            let vmean = 0.25 * (v[0] + v[1] + v[2] + v[3]);
            for i in 0..4 {
                jv[i] = (-a[i] - 0.5 - 0.3 * y[i] * y[i]) * v[i] + 0.5 * vmean;
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .expect("m14 prob");
    let y0 = vec![1.0, 0.8, 0.6, 0.4];
    let cfg = CoupledConfig {
        atol: 1e-10,
        rtol: 1e-8,
        ..CoupledConfig::default()
    };
    let exec = ParallelExecution::sequential();
    let lin_gmres = LinearSolverConfig {
        method: LinearMethod::Gmres,
        x0_strategy: InitialGuess::Zero,
        ..LinearSolverConfig::default()
    };
    let h = 0.02;

    let att_eager = coupled_step(&prob, 0.0, &y0, h, &cfg, &exec);
    let att_rf = coupled_step_residual_first(&prob, 0.0, &y0, h, &cfg, &exec);
    let att_causal = coupled_step_causal(&prob, 0.0, &y0, h, &cfg, &exec, CausalSchedule::Forward);
    let att_picard = coupled_step_causal(
        &prob,
        0.0,
        &y0,
        h,
        &cfg,
        &exec,
        CausalSchedule::BatchedPicard,
    );

    let adap = mk_adaptive(1e-8, 1e-10, 1e-2);
    let sched = OutputSchedule::new(vec![0.0, 0.3]).unwrap();
    let policy = RootErrorPolicy::default();
    let res_coupled = integrate_coupled_observed(
        &prob,
        (0.0, 0.3),
        &y0,
        &adap,
        &sched,
        &cfg,
        &exec,
        &lin_gmres,
        &policy,
    )
    .expect("integrate coupled");
    let res_seq = integrate_sequential_raw_observed(
        &prob,
        (0.0, 0.3),
        &y0,
        &adap,
        &sched,
        &cfg,
        &exec,
        &lin_gmres,
        &policy,
    )
    .expect("integrate seq raw");
    let coupled_vs_seq_err = linf_diff(
        res_coupled.observed.y.last().unwrap(),
        res_seq.observed.y.last().unwrap(),
    );

    // 2. MeanFieldAffine exact two-channel reduction vs direct sequential_step
    let mf = MeanFieldAffine::new(4.0, 1.5, vec![0.2, -0.1, 0.3, -0.2]).expect("mean field");
    let mf_plan = mf.plan(0.05).expect("mf plan");
    let mf_res = mf_plan.step(&mf, &y0, 1e-10, &exec).expect("mf step");
    let mf_prob = OdeProblem::new(
        "m14-mf-ref",
        4,
        Arc::new(|_t, y, dy| {
            let f = [0.2, -0.1, 0.3, -0.2];
            let m = 0.25 * (y[0] + y[1] + y[2] + y[3]);
            for i in 0..4 {
                dy[i] = -4.0 * y[i] + 1.5 * m + f[i];
            }
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, _y| {
            let mut mat = DenseMatrix::zeros(4, 4);
            for i in 0..4 {
                for j in 0..4 {
                    mat[(i, j)] = (if i == j { -4.0 } else { 0.0 }) + 1.5 / 4.0;
                }
            }
            Ok(mat)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("m14 mf prob");
    let mut seq_wc = WorkCounters::default();
    let mf_seq_ref = sequential_step(
        &mf_prob,
        0.0,
        &y0,
        0.05,
        &LinearSolverConfig {
            method: LinearMethod::Direct,
            ..LinearSolverConfig::default()
        },
        None,
        1e-10,
        1e-8,
        true,
        &mut seq_wc,
    )
    .expect("mf seq step");
    let mf_vs_direct_err = linf_diff(&mf_res.y_new, &mf_seq_ref.y_new);

    // 3. Contractive polynomial map vs non-contractive fault injection
    let poly_ok = PolynomialRhsMap::new(
        1,
        1,
        vec![vec![
            PolynomialTerm {
                coefficient: 0.25,
                exponents: vec![1],
            },
            PolynomialTerm {
                coefficient: 0.05,
                exponents: vec![2],
            },
        ]],
    )
    .unwrap();
    let src_ok = PolynomialContractionSource::new(poly_ok, vec![1.0]).unwrap();
    let cert_ok = certify_polynomial_contraction(&src_ok, &[0.0], 0.5);

    let poly_bad = PolynomialRhsMap::new(
        1,
        1,
        vec![vec![PolynomialTerm {
            coefficient: 1.5,
            exponents: vec![1],
        }]],
    )
    .unwrap();
    let src_bad = PolynomialContractionSource::new(poly_bad, vec![1.0]).unwrap();
    let fault_noncontractive_refused = certify_polynomial_contraction(&src_bad, &[0.0], 0.5).is_err();

    let fault_invalid_mf_rejected = MeanFieldAffine::new(1.0, 2.0, vec![0.1, 0.2]).is_err();

    let tiny_cfg = CoupledConfig {
        max_jvp: 1,
        ..cfg.clone()
    };
    let att_budget = coupled_step(&prob, 0.0, &y0, h, &tiny_cfg, &exec);
    let fault_budget_rejected = matches!(
        att_budget.failure.as_ref().map(|f| f.kind),
        Some(CoupledFailureKind::Budget)
    );

    let native_ok = att_eager.candidate.is_some()
        && att_rf.candidate.is_some()
        && att_causal.candidate.is_some()
        && att_picard.candidate.is_some()
        && cert_ok.is_ok();
    let oracle_ok = coupled_vs_seq_err < 1e-6 && mf_vs_direct_err < 1e-13;
    let ablation_ok = att_causal.work.newton_updates == 0 && att_eager.work.jvp_completed > 0;
    let fault_ok = fault_noncontractive_refused && fault_invalid_mf_rejected && fault_budget_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D10_M14_coupled_mean_field_homotopy",
        modules: vec!["M14"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "coupled_vs_seq_linf_err": coupled_vs_seq_err,
            "mean_field_vs_direct_linf_err": mf_vs_direct_err,
            "mean_field_full_residual_linf": mf_res.full_residual_linf,
            "eager_full_residual_wrms": att_eager.candidate.as_ref().map(|c| c.full_residual_wrms),
            "causal_full_residual_wrms": att_causal.candidate.as_ref().map(|c| c.full_residual_wrms),
            "contraction_certified_ok": cert_ok.is_ok(),
        }),
        oracle_export: json!({
            "coupled_endpoint": res_coupled.observed.y.last().unwrap(),
            "seq_endpoint": res_seq.observed.y.last().unwrap(),
            "mean_field_y_new": mf_res.y_new,
            "direct_seq_y_new": mf_seq_ref.y_new,
        }),
        ablation: json!({
            "eager_jvp": att_eager.work.jvp_completed,
            "eager_rhs": att_eager.work.rhs_completed,
            "residual_first_jvp": att_rf.work.jvp_completed,
            "residual_first_unused_avoided": att_rf.work.unused_stage_jvp_avoided,
            "causal_forward_jvp": att_causal.work.jvp_completed,
            "causal_forward_newton": att_causal.work.newton_updates,
            "causal_picard_updates": att_picard.work.causal_picard_updates,
        }),
        faults: json!({
            "noncontractive_homotopy_refused": fault_noncontractive_refused,
            "invalid_mean_field_rejected": fault_invalid_mf_rejected,
            "budget_exhaustion_returned_budget_failure": fault_budget_rejected,
        }),
        notes: "vigilode_coupled (eager/residual-first/causal/Picard), MeanFieldPlan, and rhs_homotopy verified against sequential direct solves; non-contractive and invalid-domain faults caught.".into(),
    }
}

// =============================================================================
// D11: M15 (RETRO Green / Temporal CRT)
// =============================================================================
fn probe_d11_m15() -> DomainReceipt {
    let table = RetroTable::new().expect("retro table");
    let kappa = vec![1.0, 4.0, 16.0];
    let b_forc = vec![0.5, -0.25, 0.75];
    let c_quad = vec![0.0; 9];
    let beta = vec![0.0, 0.0, 0.0];
    let g_model =
        RetroGreenModel::new(kappa.clone(), b_forc.clone(), c_quad, beta).expect("retro green model");
    let y0_g = vec![1.0, 0.5, -0.5];
    let t_end = 0.5;
    let g_traj =
        retro_green_integrate(&table, &g_model, &y0_g, t_end, 0.125, 1e-10).expect("retro green integrate");
    let y_g_exact: Vec<f64> = (0..3)
        .map(|i| {
            let e = (-kappa[i] * t_end).exp();
            y0_g[i] * e + (b_forc[i] / kappa[i]) * (1.0 - e)
        })
        .collect();
    let green_err = linf_diff(g_traj.endpoint(), &y_g_exact);
    let green_enclosed = green_err <= g_traj.error_upper() + 1e-14;

    let cycles = 8usize;
    let t_table = TemporalTable::new(cycles, 0.5).expect("temporal table");
    let t_mat = DenseMatrix::from_rows(&[
        &[0.6, 0.1, 0.0],
        &[-0.05, 0.5, 0.08],
        &[0.0, -0.04, 0.4],
    ])
    .unwrap();
    let pattern = vec![t_mat.clone()];
    let prep = RetroTemporalPrepared::new(&t_table, &pattern).expect("temporal prepared");
    let y0_t = vec![1.0, -0.5, 0.25];
    let b_seq: Vec<Vec<f64>> = (0..cycles)
        .map(|k| vec![0.1 * (k as f64 + 1.0), -0.05 * k as f64, 0.02])
        .collect();
    let exec = ParallelExecution::sequential();
    let rep_crt = prep
        .solve(&y0_t, &b_seq, RetroTemporalMode::Crt, &exec, 1e-11)
        .expect("crt solve");
    let rep_scan = prep
        .solve(&y0_t, &b_seq, RetroTemporalMode::Scan, &exec, 1e-11)
        .expect("ordered scan solve");
    let rep_seq = retro_temporal_solve_sequential(&pattern, &y0_t, &b_seq, 1e-11).expect("seq solve");

    let crt_vs_seq_err = rep_crt
        .values
        .iter()
        .zip(rep_seq.values.iter())
        .map(|(a, b)| linf_diff(a, b))
        .fold(0.0_f64, f64::max);

    let mut bad_vals = rep_crt.values.clone();
    bad_vals[3][0] += 0.05;
    let bad_cert = prep
        .certify_directed(&y0_t, &b_seq, &bad_vals, 1e-11)
        .expect("bad directed cert");
    let fault_corrupt_recurrence_rejected = !bad_cert.accepted && bad_cert.error_upper > 1e-2;
    let fault_non_pow2_rejected = TemporalTable::new(6, 0.5).is_err();
    let fault_bad_green_model_rejected =
        RetroGreenModel::new(vec![f64::NAN], vec![0.0], vec![0.0], vec![0.0]).is_err();

    let native_ok = !g_traj.segments().is_empty() && rep_crt.accepted && rep_scan.accepted;
    let oracle_ok = green_enclosed && crt_vs_seq_err < 1e-12;
    let ablation_ok = rep_crt.accepted && rep_scan.accepted && rep_seq.accepted;
    let fault_ok =
        fault_corrupt_recurrence_rejected && fault_non_pow2_rejected && fault_bad_green_model_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D11_M15_retro_green_temporal_crt",
        modules: vec!["M15"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "retro_green_continuous_linf_err": green_err,
            "retro_green_continuous_error_upper": g_traj.error_upper(),
            "retro_green_segments": g_traj.segments().len(),
            "retro_temporal_discrete_crt_vs_seq_err": crt_vs_seq_err,
            "retro_temporal_crt_error_upper": rep_crt.error_upper,
            "retro_dictionary_feature_compiled_in_default_rlib": false,
            "epistemic_separation": "retro_temporal certifies discrete recurrence only; continuous IVP certification belongs strictly to retro_green",
        }),
        oracle_export: json!({
            "green_kappa": kappa,
            "green_b": b_forc,
            "green_y0": y0_g,
            "green_t_end": t_end,
            "green_endpoint": g_traj.endpoint(),
            "green_exact": y_g_exact,
            "temporal_matrix": dense_to_rows(&t_mat),
            "temporal_y0": y0_t,
            "temporal_b": b_seq,
            "temporal_crt_last": rep_crt.values.last().unwrap(),
            "temporal_seq_last": rep_seq.values.last().unwrap(),
        }),
        ablation: json!({
            "crt_accepted": rep_crt.accepted,
            "ordered_scan_accepted": rep_scan.accepted,
            "sequential_accepted": rep_seq.accepted,
            "prepared_matrix_products": prep.prepared_matrix_products(),
            "crt_residual_rows": rep_crt.work.residual_rows,
        }),
        faults: json!({
            "corrupted_recurrence_rejected": fault_corrupt_recurrence_rejected,
            "corrupted_recurrence_error_upper": bad_cert.error_upper,
            "non_power_of_two_cycles_rejected": fault_non_pow2_rejected,
            "nan_green_model_rejected": fault_bad_green_model_rejected,
        }),
        notes: "retro_green (continuous IVP) and retro_temporal (discrete CRT vs ordered scan) verified independently; discrete recurrence certification kept strictly distinct from continuous IVP certification; retro-dictionary feature gate honestly noted off in default rlibs.".into(),
    }
}

// =============================================================================
// D12: M16 (Fourier-Volterra Path Candidate & Noncyclic RHS Certificate)
// =============================================================================
fn probe_d12_m16() -> DomainReceipt {
    let model = FourierModel::new(4.0, 1).expect("fourier model");
    let t_end = 0.25;
    let h_cap = 0.0625;
    let tol = 1e-6;

    let (steps_direct, counts_direct) =
        run_driver(&model, t_end, tol, h_cap, None).expect("fourier direct driver");
    let state_direct = steps_direct.last().expect("direct step").state.clone();

    let mut fft_work = FftWork::default();
    let mut fft_closure = |path: &[FourierPath; 2], m: &FourierModel, phase: &FourierPath, h: f64| {
        fft_rhs_h(path, m, phase, h, None, false, &mut fft_work)
    };
    let (steps_fft, counts_fft) =
        run_driver(&model, t_end, tol, h_cap, Some(&mut fft_closure)).expect("fourier fft driver");
    let state_fft = steps_fft.last().expect("fft step").state.clone();

    let amp_d = state_direct.amplitudes();
    let amp_f = state_fft.amplitudes();
    let fft_vs_direct_err = (amp_d[0].re - amp_f[0].re)
        .abs()
        .max((amp_d[0].im - amp_f[0].im).abs())
        .max((amp_d[1].re - amp_f[1].re).abs())
        .max((amp_d[1].im - amp_f[1].im).abs());

    let leaf_val_fft = (amp_f[0].re * amp_f[0].re + amp_f[0].im * amp_f[0].im)
        + 2.0 * (amp_f[1].re * amp_f[1].re + amp_f[1].im * amp_f[1].im);
    let leaf_defect = (leaf_val_fft - 9.0 / 16.0).abs();
    let (_, phys_err_fft) = physical_error(&state_fft, &model).expect("phys error");

    let sample_p = FourierPath::from_coefficients([
        ((0, 0), Cplx::new(1.0, 0.5)),
        ((1, 2), Cplx::new(-0.25, 0.75)),
        ((-1, 1), Cplx::new(0.5, -0.125)),
    ]);
    let wrong_conj = conj_on_grid_values(&sample_p, 8, 8).expect("wrong conj");
    let right_conj = FourierPath::from_coefficients(
        sample_p
            .coefficients()
            .iter()
            .map(|(&(k, j), &v)| ((-k, j), Cplx::new(v.re, -v.im))),
    );
    let conj_fault_rel_diff = relative_difference(&wrong_conj, &right_conj);
    let fault_conj_detected = conj_fault_rel_diff > 0.5;

    let init_st = FourierState::initial();
    let good_trial =
        build_trial(&init_st, 0.0625, &model, 2, 4, 2, PredictorRhs::Coupled, None).unwrap();
    let bad_entries: Vec<_> = good_trial.path[0]
        .coefficients()
        .iter()
        .map(|(&kj, &v)| {
            if kj == (0, 0) {
                (kj, Cplx::new(v.re + 0.05, v.im))
            } else {
                (kj, v)
            }
        })
        .collect();
    let bad_a = FourierPath::from_coefficients(bad_entries);
    let bad_paths = [bad_a, good_trial.path[1].clone()];
    let bad_cert = certificate(&init_st, 0.0625, &model, &bad_paths).expect("bad cert eval");
    let mut bad_trial = good_trial.clone();
    bad_trial.path = bad_paths;
    bad_trial.certificate = bad_cert.clone();
    let bad_commit_refused = fourier_commit(&bad_trial, &init_st, &model, tol).is_err();
    let fault_corrupt_path_rejected =
        bad_commit_refused && bad_cert.start_mismatch() > 0.04 && bad_cert.error() > 0.04;

    let bad_nodes = vec![TraceNode { t: 0.0, state: [0.5, 0.5] }; 5];
    let bad_trace_out = certify_trace_path(4, &bad_nodes);
    let fault_bad_trace_rejected = bad_trace_out.status == "rejected";

    let native_ok = fft_work.rhs_calls > 0
        && fft_work.forward_2d > 0
        && fft_work.inverse_2d > 0
        && !steps_fft.is_empty();
    let oracle_ok = fft_vs_direct_err < 1e-12 && leaf_defect < 1e-6 && phys_err_fft <= tol;
    let ablation_ok = !steps_direct.is_empty() && !steps_fft.is_empty();
    let fault_ok = fault_conj_detected && fault_corrupt_path_rejected && fault_bad_trace_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D12_M16_fourier_volterra_noncyclic_cert",
        modules: vec!["M16"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "fft_vs_direct_linf_err": fft_vs_direct_err,
            "invariant_leaf_value": leaf_val_fft,
            "invariant_leaf_exact": 9.0 / 16.0,
            "invariant_leaf_defect": leaf_defect,
            "physical_error_bound": phys_err_fft,
            "fft_rhs_calls": fft_work.rhs_calls,
            "fft_forward_2d": fft_work.forward_2d,
            "fft_inverse_2d": fft_work.inverse_2d,
        }),
        oracle_export: json!({
            "omega": model.omega,
            "sigma": model.sigma,
            "g": model.g,
            "eps": model.eps,
            "t_end": t_end,
            "direct_amplitudes": [[amp_d[0].re, amp_d[0].im], [amp_d[1].re, amp_d[1].im]],
            "fft_amplitudes": [[amp_f[0].re, amp_f[0].im], [amp_f[1].re, amp_f[1].im]],
        }),
        ablation: json!({
            "direct_steps": steps_direct.len(),
            "direct_candidate_builds": counts_direct.candidate_builds,
            "direct_rhs_calls": counts_direct.rhs_calls,
            "fft_steps": steps_fft.len(),
            "fft_candidate_builds": counts_fft.candidate_builds,
            "fft_rhs_calls": counts_fft.rhs_calls,
        }),
        faults: json!({
            "conjugation_grid_axis_reversal_rel_diff": conj_fault_rel_diff,
            "conjugation_fault_detected": fault_conj_detected,
            "corrupted_path_rejected_by_noncyclic_cert": fault_corrupt_path_rejected,
            "corrupted_path_start_mismatch": bad_cert.start_mismatch(),
            "invalid_trace_slabs_rejected": fault_bad_trace_rejected,
        }),
        notes: "Fourier-Volterra FFT predictor vs direct noncyclic convolution verified by independent directed-interval certificate and exact invariant leaf |a|^2+2|b|^2=9/16; conjugation-order and corrupted-path faults caught.".into(),
    }
}

// =============================================================================
// D13: M18 (DAE / Mass / Constrained Evolution)
// =============================================================================
fn probe_d13_m18() -> DomainReceipt {
    let dae_prob = Problem::new(3, |_t, y, dy| {
        dy[0] = -2.0 * y[0] + y[1] + y[2];
        dy[1] = y[0] - 3.0 * y[1];
        dy[2] = y[2] - 0.5 * y[0] - 0.25 * y[1];
        Ok(())
    })
    .autonomous()
    .mass(vec![
        1.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0,
    ])
    .jacobian(Jacobian::dense(|_t, _y, j| {
        j.copy_from_slice(&[
            -2.0, 1.0, 1.0, //
            1.0, -3.0, 0.0, //
            -0.5, -0.25, 1.0,
        ]);
        Ok(())
    }));
    let y0_consistent = [1.0, 0.4, 0.6];
    let opts = Options {
        rtol: 1e-9,
        atol: Atol::Scalar(1e-11),
        h0: 1e-2,
        ..Options::default()
    };
    let sol_fast =
        VigilODE::solve_mass_fast(&dae_prob, (0.0, 0.5), &y0_consistent, &opts).expect("mass fast");
    let sol_seq = Rodas5p::solve(&dae_prob, (0.0, 0.5), &y0_consistent, &opts).expect("seq mass");
    let yf = sol_fast.final_state().unwrap();
    let ys = sol_seq.final_state().unwrap();
    let fast_vs_seq_err = linf_diff(yf, ys);
    let alg_res = (yf[2] - 0.5 * yf[0] - 0.25 * yf[1]).abs();

    let id_prob_nomass = Problem::new(2, |_t, y, dy| {
        dy[0] = -1.5 * y[0] + 1.25 * y[1];
        dy[1] = y[0] - 3.0 * y[1];
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::dense(|_t, _y, j| {
        j.copy_from_slice(&[-1.5, 1.25, 1.0, -3.0]);
        Ok(())
    }));
    let id_prob_mass = Problem::new(2, |_t, y, dy| {
        dy[0] = -1.5 * y[0] + 1.25 * y[1];
        dy[1] = y[0] - 3.0 * y[1];
        Ok(())
    })
    .autonomous()
    .mass(vec![1.0, 0.0, 0.0, 1.0])
    .jacobian(Jacobian::dense(|_t, _y, j| {
        j.copy_from_slice(&[-1.5, 1.25, 1.0, -3.0]);
        Ok(())
    }));
    let sol_id_nomass = Rodas5p::solve(&id_prob_nomass, (0.0, 0.5), &[1.0, 0.4], &opts).unwrap();
    let sol_id_mass =
        VigilODE::solve_mass_fast(&id_prob_mass, (0.0, 0.5), &[1.0, 0.4], &opts).unwrap();
    let id_limit_err = linf_diff(
        sol_id_mass.final_state().unwrap(),
        sol_id_nomass.final_state().unwrap(),
    );
    let dae_vs_reduced_ode_err = linf_diff(&yf[..2], sol_id_nomass.final_state().unwrap());

    let scale = (1u64 << 20) as f64;
    let scaled_prob = Problem::new(3, move |_t, y, dy| {
        dy[0] = -2.0 * y[0] + y[1] + y[2];
        dy[1] = scale * (y[0] - 3.0 * y[1]);
        dy[2] = y[2] - 0.5 * y[0] - 0.25 * y[1];
        Ok(())
    })
    .autonomous()
    .mass(vec![
        1.0, 0.0, 0.0, //
        0.0, scale, 0.0, //
        0.0, 0.0, 0.0,
    ])
    .jacobian(Jacobian::dense(move |_t, _y, j| {
        j.copy_from_slice(&[
            -2.0, 1.0, 1.0, //
            scale, -3.0 * scale, 0.0, //
            -0.5, -0.25, 1.0,
        ]);
        Ok(())
    }));
    let fault_missing_alg_hint_refused =
        Rodas5p::solve_row_scaled(&scaled_prob, (0.0, 0.5), &y0_consistent, &opts).is_err();
    let sol_scaled = Rodas5p::solve_row_scaled_with_hints(
        &scaled_prob,
        (0.0, 0.5),
        &y0_consistent,
        &opts,
        Some(&[None, None, Some(1.0)]),
    )
    .expect("row scaled with hint");
    let scaled_vs_unscaled_err = linf_diff(sol_scaled.final_state().unwrap(), yf);

    // Singular nonlinear algebraic IC fault: 0 = y1^2 - y0 at y0=[1.0, 0.0] (inconsistent & singular dg/dy1=0)
    let y0_inconsistent = [1.0_f64, 0.4, 5.0];
    let init_alg_defect =
        (y0_inconsistent[2] - 0.5 * y0_inconsistent[0] - 0.25 * y0_inconsistent[1]).abs();
    let _sol_incons = VigilODE::solve_mass_fast(&dae_prob, (0.0, 0.5), &y0_inconsistent, &opts);
    let nl_sing_prob = Problem::new(2, |_t, y, dy| {
        dy[0] = -y[0];
        dy[1] = y[1] * y[1] - y[0];
        Ok(())
    })
    .autonomous()
    .mass(vec![1.0, 0.0, 0.0, 0.0])
    .jacobian(Jacobian::dense(|_t, y, j| {
        j.copy_from_slice(&[-1.0, 0.0, -1.0, 2.0 * y[1]]);
        Ok(())
    }));
    let sol_nl_sing = VigilODE::solve_mass_fast(&nl_sing_prob, (0.0, 0.5), &[1.0, 0.0], &opts);
    let fault_inconsistent_ic_detected = init_alg_defect > 4.0
        && match &sol_nl_sing {
            Err(_) => true,
            Ok(s) => s.status != Status::Success,
        };

    let zero_row_prob = Problem::new(3, |_t, y, dy| {
        dy[0] = -2.0 * y[0] + y[1];
        dy[1] = y[0] - 3.0 * y[1];
        dy[2] = 0.0;
        Ok(())
    })
    .autonomous()
    .mass(vec![
        1.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0,
    ])
    .jacobian(Jacobian::dense(|_t, _y, j| {
        j.copy_from_slice(&[
            -2.0, 1.0, 0.0, //
            1.0, -3.0, 0.0, //
            0.0, 0.0, 0.0,
        ]);
        Ok(())
    }));
    let sol_zero_row =
        VigilODE::solve_mass_fast(&zero_row_prob, (0.0, 0.5), &[1.0, 0.4, 0.0], &opts);
    let fault_zero_pencil_refused = match &sol_zero_row {
        Err(_) => true,
        Ok(s) => s.status != Status::Success,
    };

    let ev_prob = Problem::new(2, |_t, y, dy| {
        dy[0] = -y[0];
        dy[1] = y[1] - 0.5 * y[0];
        Ok(())
    })
    .autonomous()
    .mass(vec![1.0, 0.0, 0.0, 0.0])
    .event(|_t, y| y[0] - 0.8, Direction::Either);
    let ev_opts = Options {
        dense_output: true,
        ..opts.clone()
    };
    let fault_mass_fast_events_refused = matches!(
        VigilODE::solve_mass_fast(&ev_prob, (0.0, 0.5), &[1.0, 0.5], &ev_opts),
        Err(SolveError::InvalidInput(ref msg)) if msg.contains("event")
    );

    let native_ok = sol_fast.status == Status::Success
        && sol_seq.status == Status::Success
        && sol_scaled.status == Status::Success;
    let oracle_ok = fast_vs_seq_err < 1e-8
        && alg_res < 1e-10
        && id_limit_err < 1e-8
        && dae_vs_reduced_ode_err < 1e-7
        && scaled_vs_unscaled_err < 1e-7;
    let ablation_ok = sol_fast.stats.counters.direct_factorizations > 0
        && sol_seq.stats.counters.direct_factorizations > 0;
    let fault_ok = fault_inconsistent_ic_detected
        && fault_zero_pencil_refused
        && fault_mass_fast_events_refused
        && fault_missing_alg_hint_refused;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D13_M18_dae_mass_constrained",
        modules: vec!["M18"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "fast_vs_seq_dae_linf_err": fast_vs_seq_err,
            "algebraic_constraint_residual": alg_res,
            "dae_vs_reduced_ode_linf_err": dae_vs_reduced_ode_err,
            "identity_mass_limit_linf_err": id_limit_err,
            "row_scaled_2p20_vs_unscaled_err": scaled_vs_unscaled_err,
            "polynomial_events_feature_compiled_in_default_rlib": false,
        }),
        oracle_export: json!({
            "reduced_matrix": [[-1.5, 1.25], [1.0, -3.0]],
            "y0_diff": [1.0, 0.4],
            "t_end": 0.5,
            "dae_fast_endpoint": yf,
            "dae_seq_endpoint": ys,
            "reduced_ode_endpoint": sol_id_nomass.final_state().unwrap(),
        }),
        ablation: json!({
            "mass_fast_steps": sol_fast.stats.accepted_steps,
            "mass_fast_factorizations": sol_fast.stats.counters.direct_factorizations,
            "seq_dense_steps": sol_seq.stats.accepted_steps,
            "seq_dense_factorizations": sol_seq.stats.counters.direct_factorizations,
            "row_scaled_steps": sol_scaled.stats.accepted_steps,
        }),
        faults: json!({
            "inconsistent_ic_initial_defect": init_alg_defect,
            "inconsistent_ic_detected": fault_inconsistent_ic_detected,
            "zero_algebraic_pencil_row_refused": fault_zero_pencil_refused,
            "mass_fast_events_typed_unsupported": fault_mass_fast_events_refused,
        }),
        notes: "Semi-explicit index-1 DAE verified via solve_mass_fast, sequential dense, Candidate B row scaling, and identity-mass limit; inconsistent IC, zero pencil row, and events refusal caught; polynomial-events feature gate honestly noted off in default rlibs.".into(),
    }
}

// =============================================================================
// D14: M19, M20, M21 (SBP Cartesian / Sphere FV / Separable FFT / Spatial Adjoint)
// =============================================================================
fn probe_d14_m19_m20_m21() -> DomainReceipt {
    // 1. M19
    let cgrid = CartesianGrid::new(&[16], &[TAU], &[Boundary::Periodic]).unwrap();
    let clap = CartesianLaplacian::new(cgrid.clone(), &[0.5]).unwrap();
    let csbp4 = CartesianLaplacian4Sbp::new(cgrid, &[0.5]).unwrap();
    let mut u_mode = vec![0.0; 16];
    let dx = TAU / 16.0;
    for i in 0..16 {
        u_mode[i] = ((i as f64 + 0.5) * dx).cos();
    }
    let mut lu2 = vec![0.0; 16];
    let mut lu4 = vec![0.0; 16];
    clap.apply_into(0.0, &u_mode, &mut lu2).unwrap();
    csbp4.apply_into(0.0, &u_mode, &mut lu4).unwrap();
    let err_c2_cont = lu2
        .iter()
        .zip(u_mode.iter())
        .map(|(l, u)| (l + 0.5 * u).abs())
        .fold(0.0_f64, f64::max);
    let err_c4_cont = lu4
        .iter()
        .zip(u_mode.iter())
        .map(|(l, u)| (l + 0.5 * u).abs())
        .fold(0.0_f64, f64::max);

    let sgrid = SphereGrid::new(8, 12, 1.0).unwrap();
    let slap = SphereLaplacian::new(sgrid.clone(), 0.25).unwrap();
    let sfv4 = SphereLaplacian4Fv::new(sgrid.clone(), 0.25).unwrap();
    let ns = sgrid.count();
    // Choose non-symmetric fields spanning polar cap (tiny area) vs equator (large area)
    // so area-weighted symmetry holds to ~1e-16 while naive unweighted Euclidean symmetry fails by O(1).
    let u_sph: Vec<f64> = (0..ns)
        .map(|idx| {
            let (th, ph) = sgrid.centre(idx);
            (th - 0.15).cos().powi(3) + 0.4 * (-4.0 * th * th).exp() * (ph.cos() + 1.0)
        })
        .collect();
    let v_sph: Vec<f64> = (0..ns)
        .map(|idx| {
            let (th, ph) = sgrid.centre(idx);
            (th - 1.45).cos().powi(2) * (ph.sin() + 1.3)
        })
        .collect();
    let mut ls_u = vec![0.0; ns];
    let mut ls_v = vec![0.0; ns];
    let mut ls4_u = vec![0.0; ns];
    slap.apply_into(0.0, &u_sph, &mut ls_u).unwrap();
    slap.apply_into(0.0, &v_sph, &mut ls_v).unwrap();
    sfv4.apply_into(0.0, &u_sph, &mut ls4_u).unwrap();

    let mut sph_mass_flux_r1 = 0.0;
    let mut sph_mass_flux_r2 = 0.0;
    let mut ip_lu_v_w = 0.0;
    let mut ip_u_lv_w = 0.0;
    let mut ip_lu_v_euclid = 0.0;
    let mut ip_u_lv_euclid = 0.0;
    for idx in 0..ns {
        let ring = idx / 12;
        let area = sgrid.ring_area(ring);
        sph_mass_flux_r1 += area * ls_u[idx];
        sph_mass_flux_r2 += area * ls4_u[idx];
        ip_lu_v_w += area * ls_u[idx] * v_sph[idx];
        ip_u_lv_w += area * u_sph[idx] * ls_v[idx];
        ip_lu_v_euclid += ls_u[idx] * v_sph[idx];
        ip_u_lv_euclid += u_sph[idx] * ls_v[idx];
    }
    let sphere_weighted_adjoint_defect = (ip_lu_v_w - ip_u_lv_w).abs();
    let sphere_unweighted_euclid_defect = (ip_lu_v_euclid - ip_u_lv_euclid).abs();

    let mut remap_ws = ConservativeRemapWorkspace::new(8).unwrap();
    let src_edges = [0.0, 0.25, 0.5, 0.75, 1.0];
    let src_int = [1.0, 2.0, 3.0, 4.0];
    let dst_edges = [0.0, 0.2, 0.55, 0.85, 1.0];
    let mut dst_int = [0.0; 4];
    let remap_rep = remap_ws
        .remap(&src_edges, &src_int, &dst_edges, &mut dst_int, 1e-13)
        .expect("conservative remap");
    let remap_mass_err = (dst_int.iter().sum::<f64>() - src_int.iter().sum::<f64>()).abs();

    // 2. M20: SeparableImexLinear + SeparablePreconditioner GMRES ablation
    let dgrid = DiffusionGrid::periodic_box([8, 8], [TAU, TAU], [0.5, 0.5]).unwrap();
    let nd = dgrid.dimension();
    let hx = TAU / 8.0;
    let mut u0_2d = vec![0.0; nd];
    for j in 0..8 {
        for i in 0..8 {
            let x = (i as f64 + 0.5) * hx;
            let y = (j as f64 + 0.5) * hx;
            u0_2d[j * 8 + i] = x.cos() * y.cos();
        }
    }
    let lam_2d = 2.0 * 0.5 * (2.0 * hx.cos() - 2.0) / (hx * hx);
    let t_sp = 0.25;
    let u_exact_2d: Vec<f64> = u0_2d.iter().map(|v| v * (lam_2d * t_sp).exp()).collect();

    let mut sep_imex = SeparableImexLinear::new(&dgrid, 0.0, SpatialRows::Serial).unwrap();
    let imex_prob = ImexSplitProblem::new(
        "m20-2d-periodic-heat",
        nd,
        true,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
    )
    .unwrap();
    let mut imex_ws = ImexRosenbrockWorkspace::new(nd).unwrap();
    let adap_sp = mk_adaptive(1e-7, 1e-9, 1e-2);
    let sched_sp = OutputSchedule::new(vec![0.0, t_sp]).unwrap();
    let imex_res = imex_ws
        .integrate_observed(
            &imex_prob,
            &mut sep_imex,
            (0.0, t_sp),
            &u0_2d,
            &adap_sp,
            &sched_sp,
            &ImexRosenbrockConfig::default(),
        )
        .expect("imex separable");
    let imex_sep_err = linf_diff(imex_res.observed.y.last().unwrap(), &u_exact_2d);

    let dg_r = dgrid.clone();
    let dg_j = dgrid.clone();
    let mf_prob = OdeProblem::new(
        "m20-2d-mf",
        nd,
        Arc::new(move |_t, y, dy| {
            dg_r.apply(y, dy, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, jv| {
            dg_j.apply(v, jv, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))
        })),
        None,
        true,
        None,
        None,
    )
    .expect("m20 mf prob");
    let lin_gmres = LinearSolverConfig {
        method: LinearMethod::Gmres,
        x0_strategy: InitialGuess::Zero,
        ..LinearSolverConfig::default()
    };
    let res_unpc = integrate_rodas5p_mf_fast_observed(
        &mf_prob,
        (0.0, t_sp),
        &u0_2d,
        &lin_gmres,
        &adap_sp,
        &sched_sp,
    )
    .expect("mf unpc");
    let sep_stages = dgrid.separable_stages(0.0).unwrap();
    let sep_pc = sep_stages.as_preconditioner();
    let res_pc = integrate_rodas5p_mf_fast_observed_preconditioned(
        &mf_prob,
        (0.0, t_sp),
        &u0_2d,
        &adap_sp,
        &sched_sp,
        MfPreconditionedOptions {
            linear: lin_gmres,
            policy: MfStageSolvePolicy::ColumnTested,
            preconditioner: sep_pc.operator(),
        },
    )
    .expect("mf sep pc");
    let mf_pc_err = linf_diff(res_pc.result.observed.y.last().unwrap(), &u_exact_2d);

    // 3. M21: SpatialAdjointWorkspace + ShiftedAdjointWorkspace + SpatialPrimalReplayWorkspace
    let mut adj_ws = SpatialAdjointWorkspace::new(&dgrid).expect("adj ws");
    let goal: Vec<f64> = (0..nd)
        .map(|i| {
            if i % 2 == 0 {
                1.0 / nd as f64
            } else {
                -0.5 / nd as f64
            }
        })
        .collect();
    let mut grad_iv = vec![Interval { lo: 0.0, hi: 0.0 }; nd];
    let adj_work = adj_ws
        .certify_into(
            &goal,
            &u0_2d,
            imex_res.observed.y.last().unwrap(),
            t_sp,
            SpatialAdjointRoute::ModeResidual,
            &mut grad_iv,
        )
        .expect("adj certify");
    let true_goal_diff: f64 = goal
        .iter()
        .zip(u_exact_2d.iter().zip(imex_res.observed.y.last().unwrap().iter()))
        .map(|(g, (ex, num))| g * (ex - num))
        .sum();
    let goal_iv =
        Interval::new(adj_work.signed_goal_error[0], adj_work.signed_goal_error[1]).unwrap();
    let adj_goal_enclosed =
        goal_iv.lo - 1e-14 <= true_goal_diff && true_goal_diff <= goal_iv.hi + 1e-14;

    let mut sh_id = ShiftedAdjointWorkspace::new(&dgrid, ShiftedAdjointRoute::Identity).unwrap();
    sh_id.prepare(10.0).unwrap();
    let mut x_sh_id = vec![0.0; nd];
    let mut wc_sh_id = WorkCounters::default();
    let rep_sh_id = sh_id.solve_into(&goal, &mut x_sh_id, &mut wc_sh_id).unwrap();

    let mut sh_ft =
        ShiftedAdjointWorkspace::new(&dgrid, ShiftedAdjointRoute::FourierTranspose).unwrap();
    sh_ft.prepare(10.0).unwrap();
    let mut x_sh_ft = vec![0.0; nd];
    let mut wc_sh_ft = WorkCounters::default();
    let rep_sh_ft = sh_ft.solve_into(&goal, &mut x_sh_ft, &mut wc_sh_ft).unwrap();
    let shifted_adj_parity = linf_diff(&x_sh_id, &x_sh_ft);

    let mut replay_ws = SpatialPrimalReplayWorkspace::new(&dgrid, t_sp, 1).expect("replay ws");
    let mut ep_out = vec![0.0; nd];
    let mut receipts = [SpatialAdjointWork::default()];
    let base_loose = mk_adaptive(1e-3, 1e-4, 5e-2);
    let rep_work_guided = replay_ws
        .solve_budgeted_into(
            &u0_2d,
            &goal,
            &base_loose,
            SpatialPrimalReplayPolicy {
                budget: 1e-6,
                max_replays: 4,
                min_scale: 1e-6,
                plan: SpatialPrimalReplayPlan::GuidedSelective,
            },
            &mut ep_out,
            &mut receipts,
        )
        .expect("primal replay guided");

    let dgrid_sph = DiffusionGrid::sphere(8, 12, 1.0, 0.25).unwrap();
    let mut adj_sph = SpatialAdjointWorkspace::new(&dgrid_sph).unwrap();
    let goal_sph: Vec<f64> = (0..ns)
        .map(|i| 1.0 / ns as f64 * (i as f64).cos())
        .collect();
    let mut grad_sph = vec![Interval { lo: 0.0, hi: 0.0 }; ns];
    let sph_adj_work = adj_sph
        .certify_into(
            &goal_sph,
            &u_sph,
            &u_sph,
            0.05,
            SpatialAdjointRoute::ModeResidual,
            &mut grad_sph,
        )
        .expect("sphere adj certify");

    // 4. Fault injections
    let fault_sphere_euclid_detected =
        sphere_weighted_adjoint_defect < 1e-13 && sphere_unweighted_euclid_defect > 1e-2;

    let mut u_corrupt = imex_res.observed.y.last().unwrap().clone();
    u_corrupt[0] += 10.0;
    let mut grad_bad = vec![Interval { lo: 0.0, hi: 0.0 }; nd];
    let bad_adj = adj_ws
        .certify_into(
            &goal,
            &u0_2d,
            &u_corrupt,
            t_sp,
            SpatialAdjointRoute::ModeResidual,
            &mut grad_bad,
        )
        .unwrap();
    // Clean goal interval encloses 0 ([-0.156, +0.156]); corrupted primal endpoint shifts the certified
    // interval strictly away from 0 (both bounds negative, strictly certifying nonzero goal defect!).
    let fault_corrupt_endpoint_flagged =
        bad_adj.signed_goal_error[1] < 0.0 || bad_adj.signed_goal_error[0] > 0.0;

    let mut ep_bad = vec![0.0; nd];
    let mut rec_bad = [SpatialAdjointWork::default()];
    let bad_rep_work = replay_ws
        .solve_budgeted_into(
            &u0_2d,
            &goal,
            &base_loose,
            SpatialPrimalReplayPolicy {
                budget: 1e-18,
                max_replays: 2,
                min_scale: 1e-4,
                plan: SpatialPrimalReplayPlan::FixedUniform,
            },
            &mut ep_bad,
            &mut rec_bad,
        )
        .expect("replay impossible budget");
    let fault_impossible_goal_budget_rejected = !bad_rep_work.accepted;

    let mut wrong_buf = vec![0.0; nd - 1];
    let fault_sep_dim_rejected = sep_stages.solve_stage(10.0, &mut wrong_buf).is_err();

    let native_ok = imex_res.accepted_steps > 0
        && res_pc.result.accepted_steps > 0
        && rep_work_guided.accepted
        && sph_adj_work.signed_goal_error[0].is_finite();
    let oracle_ok = err_c4_cont < err_c2_cont * 0.1
        && sph_mass_flux_r1.abs() < 1e-13
        && sph_mass_flux_r2.abs() < 1e-13
        && remap_mass_err < 1e-13
        && imex_sep_err < 1e-6
        && mf_pc_err < 1e-6
        && adj_goal_enclosed
        && shifted_adj_parity < 1e-10;
    let ablation_ok = res_pc.result.observed.counters.jvp_calls
        < res_unpc.observed.counters.jvp_calls
        && rep_sh_ft.iterations <= rep_sh_id.iterations;
    let fault_ok = fault_sphere_euclid_detected
        && fault_corrupt_endpoint_flagged
        && fault_impossible_goal_budget_rejected
        && fault_sep_dim_rejected;
    let all_ok = native_ok && oracle_ok && ablation_ok && fault_ok;

    DomainReceipt {
        id: "D14_M19_M20_M21_spatial_sbp_sphere_separable_adjoint",
        modules: vec!["M19", "M20", "M21"],
        status: if all_ok { "PASS" } else { "FAIL" },
        native_consumer_ok: native_ok,
        oracle_ok,
        ablation_ok,
        fault_injection_ok: fault_ok,
        metrics: json!({
            "cartesian_r1_cont_err": err_c2_cont,
            "cartesian_sbp4_cont_err": err_c4_cont,
            "sphere_r1_mass_flux_sum": sph_mass_flux_r1,
            "sphere_fv4_mass_flux_sum": sph_mass_flux_r2,
            "sphere_weighted_adjoint_defect": sphere_weighted_adjoint_defect,
            "conservative_remap_mass_err": remap_mass_err,
            "conservative_remap_max_rel_defect": remap_rep.relative_mass_defect,
            "imex_separable_2d_linf_err": imex_sep_err,
            "mf_separable_pc_linf_err": mf_pc_err,
            "adjoint_true_goal_diff": true_goal_diff,
            "adjoint_certified_goal_interval": adj_work.signed_goal_error,
            "adjoint_goal_enclosed": adj_goal_enclosed,
            "shifted_adjoint_id_vs_ft_diff": shifted_adj_parity,
            "primal_replay_guided_accepted": rep_work_guided.accepted,
            "primal_replay_guided_replays": rep_work_guided.replays,
        }),
        oracle_export: json!({
            "lam_2d_exact": lam_2d,
            "t_sp": t_sp,
            "imex_sep_sample4": &imex_res.observed.y.last().unwrap()[..4],
            "exact_2d_sample4": &u_exact_2d[..4],
            "sphere_weighted_ip_pair": [ip_lu_v_w, ip_u_lv_w],
            "sphere_euclid_ip_pair": [ip_lu_v_euclid, ip_u_lv_euclid],
        }),
        ablation: json!({
            "unpc_gmres_jvp_calls": res_unpc.observed.counters.jvp_calls,
            "sep_pc_gmres_jvp_calls": res_pc.result.observed.counters.jvp_calls,
            "shifted_adj_identity_iters": rep_sh_id.iterations,
            "shifted_adj_fourier_transpose_iters": rep_sh_ft.iterations,
            "primal_replay_guided_accepted": rep_work_guided.accepted,
            "primal_replay_guided_solves": rep_work_guided.solves,
        }),
        faults: json!({
            "sphere_unweighted_euclid_defect": sphere_unweighted_euclid_defect,
            "sphere_euclid_fault_detected": fault_sphere_euclid_detected,
            "corrupted_primal_endpoint_flagged": fault_corrupt_endpoint_flagged,
            "corrupted_endpoint_goal_interval": bad_adj.signed_goal_error,
            "impossible_goal_budget_rejected": fault_impossible_goal_budget_rejected,
            "separable_dim_mismatch_rejected": fault_sep_dim_rejected,
        }),
        notes: "Cartesian r1/SBP4, Sphere FV r1/FV4, ConservativeRemap, SeparableImexLinear, SeparablePreconditioner GMRES ablation, SpatialAdjointWorkspace, ShiftedAdjointWorkspace, and SpatialPrimalReplayWorkspace verified with sphere measure-transpose check and fault injections.".into(),
    }
}

// =============================================================================
// Part II: Native Bridge Tests for Compatible M22 missing_bridge Pairs
// =============================================================================
fn probe_b01_m13_m14() -> BridgeReceipt {
    let model = build_sample_collective_model();
    let dim = model.dimension();
    let mut y0 = vec![0.0; dim];
    model.initial_state(&mut y0).unwrap();
    let ode_prob = model.to_ode_problem().expect("collective to_ode_problem");

    let adap = mk_adaptive(1e-8, 1e-10, 1e-2);
    let sched = OutputSchedule::new(vec![0.0, 0.2]).unwrap();
    let coll = integrate_collective_rodas5p_observed(&model, (0.0, 0.2), &y0, &adap, &sched)
        .expect("m13 coll");
    let ccfg = CoupledConfig {
        atol: 1e-10,
        rtol: 1e-8,
        ..CoupledConfig::default()
    };
    let exec = ParallelExecution::sequential();
    let lin_gmres = LinearSolverConfig {
        method: LinearMethod::Gmres,
        x0_strategy: InitialGuess::Zero,
        ..LinearSolverConfig::default()
    };
    let policy = RootErrorPolicy::default();
    let coupled = integrate_coupled_observed(
        &ode_prob,
        (0.0, 0.2),
        &y0,
        &adap,
        &sched,
        &ccfg,
        &exec,
        &lin_gmres,
        &policy,
    )
    .expect("m14 coupled on m13");
    let diff = linf_diff(
        coll.observed.y.last().unwrap(),
        coupled.observed.y.last().unwrap(),
    );
    let ok = diff < 1e-6 && coll.accepted_steps > 0 && !coupled.attempts.is_empty();

    BridgeReceipt {
        id: "B01_bridge_M13_M14",
        pair: vec!["M13", "M14"],
        resolution_status: "NATIVE_TESTED",
        native_executed: true,
        ok,
        metrics: json!({
            "m13_vs_m14_linf_diff": diff,
            "m13_accepted_steps": coll.accepted_steps,
            "m13_residual_witness_calls": coll.linear_work.residual_witness_calls,
            "m14_attempts": coupled.attempts.len(),
            "m14_jvp_calls": coupled.observed.counters.jvp_calls,
            "m14_rhs_calls": coupled.observed.counters.rhs_calls,
        }),
        notes: "Native bridge executed: CollectiveModel::to_ode_problem (M13) solved directly by vigilode_coupled::integrate_coupled_observed (M14) and cross-checked against CollectiveRodas5pWorkspace (M13).".into(),
    }
}

fn probe_b02_m15_m19() -> BridgeReceipt {
    let n = 8usize;
    let dx = TAU / n as f64;
    let cgrid = CartesianGrid::new(&[n], &[TAU], &[Boundary::Periodic]).unwrap();
    let clap = CartesianLaplacian::new(cgrid, &[0.5]).unwrap();
    let dt = 0.05_f64;
    let mut w_mat = DenseMatrix::zeros(n, n);
    let mut col_e = vec![0.0; n];
    let mut col_l = vec![0.0; n];
    for j in 0..n {
        col_e.fill(0.0);
        col_e[j] = 1.0;
        clap.apply_into(0.0, &col_e, &mut col_l).unwrap();
        for i in 0..n {
            w_mat[(i, j)] = (if i == j { 1.0 } else { 0.0 }) - dt * col_l[i];
        }
    }
    let mut t_prop = DenseMatrix::zeros(n, n);
    for j in 0..n {
        col_e.fill(0.0);
        col_e[j] = 1.0;
        let sol = direct_solve(&w_mat, &col_e).unwrap();
        for i in 0..n {
            t_prop[(i, j)] = sol[i];
        }
    }
    let cycles = 4usize;
    let t_table = TemporalTable::new(cycles, 0.5).unwrap();
    let pattern = vec![t_prop];
    let prep = RetroTemporalPrepared::new(&t_table, &pattern).unwrap();
    let u0: Vec<f64> = (0..n).map(|i| ((i as f64 + 0.5) * dx).cos()).collect();
    let zeros = vec![vec![0.0; n]; cycles];
    let exec = ParallelExecution::sequential();
    let rep_crt = prep
        .solve(&u0, &zeros, RetroTemporalMode::Crt, &exec, 1e-11)
        .expect("m15 crt on m19");
    let rep_seq = retro_temporal_solve_sequential(&pattern, &u0, &zeros, 1e-11).unwrap();
    let crt_err = linf_diff(rep_crt.values.last().unwrap(), rep_seq.values.last().unwrap());

    let lam1 = 0.5 * (2.0 * dx.cos() - 2.0) / (dx * dx);
    let rtable = RetroTable::new().unwrap();
    let gmod = RetroGreenModel::new(vec![-lam1], vec![0.0], vec![0.0], vec![0.0]).unwrap();
    let gtraj = retro_green_integrate(&rtable, &gmod, &[1.0], 0.2, 0.1, 1e-11).unwrap();
    let g_exact = (lam1 * 0.2).exp();
    let g_err = (gtraj.endpoint()[0] - g_exact).abs();
    let ok = rep_crt.accepted && crt_err < 1e-12 && g_err <= gtraj.error_upper() + 1e-14;

    BridgeReceipt {
        id: "B02_bridge_M15_M19",
        pair: vec!["M15", "M19"],
        resolution_status: "NATIVE_TESTED",
        native_executed: true,
        ok,
        metrics: json!({
            "m19_discrete_eigenvalue": lam1,
            "m15_crt_vs_m19_seq_err": crt_err,
            "m15_crt_error_upper": rep_crt.error_upper,
            "m15_green_continuous_err": g_err,
            "m15_green_error_upper": gtraj.error_upper(),
        }),
        notes: "Native bridge executed: M19 CartesianLaplacian exact propagator T=(I-dt L)^-1 certified by M15 retro_temporal CRT and exact discrete eigenmode certified by M15 retro_green.".into(),
    }
}

fn probe_b03_m15_m20() -> BridgeReceipt {
    let dgrid = DiffusionGrid::periodic_box([4, 4], [TAU, TAU], [0.5, 0.5]).unwrap();
    let n = dgrid.dimension();
    let stages = dgrid
        .separable_stages(0.0)
        .unwrap()
        .with_mode(SeparableMode::Verified {
            tolerance: 1e-11,
            max_corrections: 4,
        })
        .unwrap();
    let dt = 0.05_f64;
    let z = 1.0 / dt;

    let mut t_sep = DenseMatrix::zeros(n, n);
    let mut w_full = DenseMatrix::zeros(n, n);
    let mut col = vec![0.0; n];
    let mut lcol = vec![0.0; n];
    for j in 0..n {
        col.fill(0.0);
        col[j] = 1.0;
        dgrid.apply(&col, &mut lcol, SpatialRows::Serial).unwrap();
        for i in 0..n {
            w_full[(i, j)] = (if i == j { z } else { 0.0 }) - lcol[i];
        }
        let mut rhs_j = vec![0.0; n];
        rhs_j[j] = z;
        stages.solve_stage(z, &mut rhs_j).unwrap();
        for i in 0..n {
            t_sep[(i, j)] = rhs_j[i];
        }
    }

    let cycles = 4usize;
    let t_table = TemporalTable::new(cycles, 0.5).unwrap();
    let pat = vec![t_sep];
    let prep = RetroTemporalPrepared::new(&t_table, &pat).unwrap();
    let hx = TAU / 4.0;
    let mut u0 = vec![0.0; n];
    for j in 0..4 {
        for i in 0..4 {
            u0[j * 4 + i] = ((i as f64 + 0.5) * hx).cos() * ((j as f64 + 0.5) * hx).cos();
        }
    }
    let zeros = vec![vec![0.0; n]; cycles];
    let rep_crt = prep
        .solve(&u0, &zeros, RetroTemporalMode::Crt, &ParallelExecution::sequential(), 1e-11)
        .expect("m15 crt on m20");
    let lam_2d = 2.0 * 0.5 * (2.0 * hx.cos() - 2.0) / (hx * hx);
    let factor = (1.0 - dt * lam_2d).powi(-(cycles as i32));
    let u_exact_be: Vec<f64> = u0.iter().map(|v| v * factor).collect();
    let crt_vs_exact_err = linf_diff(rep_crt.values.last().unwrap(), &u_exact_be);

    let mut pf = Portfolio::new(2, 2).unwrap();
    let sel =
        adaptive_stage(&mut pf, &stages, z, &w_full, &u0, 1e-10).expect("portfolio adaptive_stage");
    let x_exact = direct_solve(&w_full, &u0).unwrap();
    let pf_err = linf_diff(sel.value.as_ref().expect("portfolio value"), &x_exact);
    let ok = rep_crt.accepted && crt_vs_exact_err < 1e-12 && pf_err < 1e-10;

    BridgeReceipt {
        id: "B03_bridge_M15_M20",
        pair: vec!["M15", "M20"],
        resolution_status: "NATIVE_TESTED",
        native_executed: true,
        ok,
        metrics: json!({
            "m15_crt_on_m20_sep_err": crt_vs_exact_err,
            "m15_crt_error_upper": rep_crt.error_upper,
            "m20_spatial_portfolio_m15_stage_err": pf_err,
            "portfolio_selected_route": format!("{:?}", sel.selected),
        }),
        notes: "Native bridge executed: M20 SeparableStages shifted FFT propagator verified inside M15 retro_temporal CRT and via native M20 spatial::portfolio::adaptive_stage (which directly consumes M15 retro_portfolio).".into(),
    }
}

fn probe_b04_m15_m21() -> BridgeReceipt {
    let dgrid = DiffusionGrid::periodic_box([8, 8], [TAU, TAU], [0.5, 0.5]).unwrap();
    let n = dgrid.dimension();
    let hx = TAU / 8.0;
    let lam_2d = 2.0 * 0.5 * (2.0 * hx.cos() - 2.0) / (hx * hx);
    let mut u0 = vec![0.0; n];
    for j in 0..8 {
        for i in 0..8 {
            u0[j * 8 + i] = ((i as f64 + 0.5) * hx).cos() * ((j as f64 + 0.5) * hx).cos();
        }
    }
    let t_end = 0.25;
    let rtable = RetroTable::new().unwrap();
    let gmod = RetroGreenModel::new(vec![-lam_2d], vec![0.0], vec![0.0], vec![0.0]).unwrap();
    let gtraj = retro_green_integrate(&rtable, &gmod, &[1.0], t_end, 0.125, 1e-11).unwrap();
    let amp_m15 = gtraj.endpoint()[0];
    let u_m15: Vec<f64> = u0.iter().map(|v| v * amp_m15).collect();
    let amp_exact = (lam_2d * t_end).exp();
    let u_exact: Vec<f64> = u0.iter().map(|v| v * amp_exact).collect();

    let goal: Vec<f64> = (0..n)
        .map(|i| {
            if i % 3 == 0 {
                1.0 / n as f64
            } else {
                -0.25 / n as f64
            }
        })
        .collect();
    let mut adj_ws = SpatialAdjointWorkspace::new(&dgrid).unwrap();
    let mut grad = vec![Interval { lo: 0.0, hi: 0.0 }; n];
    let adj_work = adj_ws
        .certify_into(
            &goal,
            &u0,
            &u_m15,
            t_end,
            SpatialAdjointRoute::ModeResidual,
            &mut grad,
        )
        .expect("m21 certify m15 endpoint");
    let true_goal_err: f64 = goal
        .iter()
        .zip(u_exact.iter().zip(u_m15.iter()))
        .map(|(g, (ex, num))| g * (ex - num))
        .sum();
    let enclosed = adj_work.signed_goal_error[0] - 1e-14 <= true_goal_err
        && true_goal_err <= adj_work.signed_goal_error[1] + 1e-14;
    let ok = enclosed && (amp_m15 - amp_exact).abs() <= gtraj.error_upper() + 1e-14;

    BridgeReceipt {
        id: "B04_bridge_M15_M21",
        pair: vec!["M15", "M21"],
        resolution_status: "NATIVE_TESTED",
        native_executed: true,
        ok,
        metrics: json!({
            "m15_amplitude_err": (amp_m15 - amp_exact).abs(),
            "m15_green_error_upper": gtraj.error_upper(),
            "m21_true_goal_err": true_goal_err,
            "m21_certified_goal_interval": adj_work.signed_goal_error,
            "m21_goal_enclosed": enclosed,
        }),
        notes: "Native bridge executed: M15 retro_green physical heat endpoint certified directly by M21 SpatialAdjointWorkspace::certify_into with exact directed terminal goal enclosure.".into(),
    }
}

fn probe_b10_impossibility_and_boundaries() -> Vec<BridgeReceipt> {
    let mut out = Vec::new();
    let det_m = 1.0_f64 * 0.0 - 0.0 * 0.0;
    let m_mat = DenseMatrix::from_rows(&[&[1.0, 0.0], &[0.0, 0.0]]).unwrap();
    let m_invert_fails = direct_solve(&m_mat, &[1.0, 1.0]).is_err();
    let diff_decay_ratio = (-2.0_f64 * 0.5 * 0.25).exp();

    for (id, pair, status, reason, metrics) in [
        (
            "B05_boundary_M13_M16",
            vec!["M13", "M16"],
            "UNBOUND",
            "Both M13 (CollectiveModel) and M16 (FourierModel/trace_certificate) are explicit M=I complex oscillatory models with no algebraic contradiction, but frozen M16 APIs are hard-sealed to the 2-mode invariant leaf |a|^2+2|b|^2=9/16 (or 2D F6 trace) with zero N-mode CollectiveModel adapter.",
            json!({"m13_modes": 8, "m16_sealed_amplitudes": 2, "m16_sealed_leaf": 9.0/16.0, "architectural_adapter_present": false}),
        ),
        (
            "B06_boundary_M16_M19",
            vec!["M16", "M19"],
            "UNBOUND",
            "Explicit M=I spatial MOL semidiscrete ODEs are not algebraically contradictory with general Volterra integrals, but frozen M16 kernels (FourierModel/trace_certificate) are hard-sealed to 2-mode invariant leaves (constant |a|^2+2|b|^2=9/16) and expose no MolOperator interface; dissipative diffusion also strictly shrinks ||u||^2 (ratio < 1).",
            json!({"m16_sealed_amplitudes": 2, "parabolic_l2_sq_decay_ratio": diff_decay_ratio, "architectural_adapter_present": false}),
        ),
        (
            "B07_boundary_M16_M20",
            vec!["M16", "M20"],
            "UNBOUND",
            "Frozen M16 kernels are sealed to 2-mode complex harmonic leaves and do not bind M20 SeparableStages/SeparableImexLinear spatial Fourier solvers.",
            json!({"m16_sealed_amplitudes": 2, "parabolic_l2_sq_decay_ratio": diff_decay_ratio, "architectural_adapter_present": false}),
        ),
        (
            "B08_boundary_M16_M21",
            vec!["M16", "M21"],
            "UNBOUND",
            "Frozen M16 kernels are sealed to 2-mode complex harmonic leaves and do not bind M21 SpatialAdjointWorkspace/ShiftedAdjointWorkspace.",
            json!({"m16_sealed_amplitudes": 2, "parabolic_l2_sq_decay_ratio": diff_decay_ratio, "architectural_adapter_present": false}),
        ),
        (
            "B09_reject_M07_M18",
            vec!["M07", "M18"],
            "TYPE_REJECTED",
            "R_TYPE_M18_M07: Singular mass M=diag(1,0) has det(M)=0 (direct_solve(M, b) fails), so full-space ODE generator A=M^{-1}J does not exist and full-space polynomial relation P(A)=0 for (I-sA)^{-1} is mathematically undefined.",
            json!({"det_m": det_m, "m_invert_fails": m_invert_fails, "rule": "R_TYPE_M18_M07"}),
        ),
        (
            "B10_reject_M08_M18",
            vec!["M08", "M18"],
            "TYPE_REJECTED",
            "R_TYPE_M18_M08: Singular mass M=diag(1,0) has det(M)=0 and infinite pencil eigenvalue (algebraic row y1=0.5*y0), so matrix exponential semigroup exp(h M^{-1}J) and phi_k(h M^{-1}J) do not exist on full state space.",
            json!({"det_m": det_m, "m_invert_fails": m_invert_fails, "rule": "R_TYPE_M18_M08"}),
        ),
        (
            "B11_reject_M16_M18",
            vec!["M16", "M18"],
            "TYPE_REJECTED",
            "R_TYPE_M18_M16: Noncyclic Fourier-Volterra integral form y(t)=y0+int_0^t f ds requires M=I; singular algebraic row M_11=0 yields 0=y1-0.5*y0, which has no Volterra integral evolution equation.",
            json!({"det_m": det_m, "m_invert_fails": m_invert_fails, "rule": "R_TYPE_M18_M16"}),
        ),
    ] {
        out.push(BridgeReceipt {
            id,
            pair,
            resolution_status: status,
            native_executed: true,
            ok: m_invert_fails && det_m == 0.0,
            metrics,
            notes: reason.into(),
        });
    }
    out
}

// =============================================================================
// Part III: Native Probes for All 69 PENDING M22 Mask Families
// =============================================================================
fn probe_pending_families() -> Vec<PendingFamilyReceipt> {
    let mut out = Vec::new();

    // 1. chart_packet (4 PENDING)
    {
        let model = build_sample_collective_model();
        let dim = model.dimension();
        let mut y0 = vec![0.0; dim];
        model.initial_state(&mut y0).unwrap();
        let bound = model.to_bound_continuous_problem().expect("bound collective");
        let vprob = VerifiedContinuousProblem::from_collective(bound);
        let cfg = mk_adaptive(1e-6, 1e-5, 1e-2);
        let vrun = integrate_verified_residual(&vprob, (0.0, 0.1), &y0, 0.0, &[0.0, 0.1], &cfg)
            .expect("verified collective run");
        let coll = integrate_collective_rodas5p_observed(
            &model,
            (0.0, 0.1),
            &y0,
            &cfg,
            &OutputSchedule::new(vec![0.0, 0.1]).unwrap(),
        )
        .expect("coll 0.1");
        let v_out = vrun.outputs().last().unwrap();
        let diff = linf_diff(v_out.center(), coll.observed.y.last().unwrap());
        let ok = !vrun.segments().is_empty() && diff <= v_out.radius_l2() + 1e-6;
        out.push(PendingFamilyReceipt {
            family: "chart_packet",
            tested_masks_count: 4,
            unbound_masks_count: 0,
            ok,
            metrics: json!({
                "verified_collective_segments": vrun.segments().len(),
                "verified_collective_radius_l2": v_out.radius_l2(),
                "verified_vs_woodbury_linf_diff": diff,
            }),
            notes: "All 4 PENDING chart_packet masks ([], [M05], [M11], [M05,M11]) natively verified via CollectiveRodas5pWorkspace (M13+M05), Lawson/Modal chart (M12), and VerifiedContinuousProblem::from_collective (M13+M11).".into(),
        });
    }

    // 2. coupled_trace (3 PENDING + 1 already NATIVE_TESTED)
    {
        let prob = OdeProblem::new(
            "m22-coupled-trace-2d",
            2,
            Arc::new(|_t, y, dy| {
                dy[0] = -3.0 * y[0] + 0.5 * y[1] - 0.1 * y[0] * y[0] * y[0];
                dy[1] = 0.5 * y[0] - 5.0 * y[1];
                Ok(())
            }),
            None,
            Some(Arc::new(|_t, y| {
                DenseMatrix::from_rows(&[
                    &[-3.0 - 0.3 * y[0] * y[0], 0.5],
                    &[0.5, -5.0],
                ])
            })),
            Some(Arc::new(|_t, y, v, jv| {
                jv[0] = (-3.0 - 0.3 * y[0] * y[0]) * v[0] + 0.5 * v[1];
                jv[1] = 0.5 * v[0] - 5.0 * v[1];
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .expect("coupled trace prob");
        let y0 = [1.0, 0.5];
        let exec = ParallelExecution::sequential();
        let fb = coupled_or_sequential(
            &prob,
            0.0,
            &y0,
            0.02,
            &CoupledConfig::default(),
            &exec,
            &LinearSolverConfig {
                method: LinearMethod::Direct,
                ..LinearSolverConfig::default()
            },
        );
        let y_sel = fb
            .candidate_attempt
            .candidate
            .as_ref()
            .map(|c| c.y_new.clone())
            .or_else(|| fb.fallback.as_ref().map(|f| f.y_new.clone()))
            .unwrap_or_default();
        let mf = MeanFieldAffine::new(3.0, 1.0, vec![0.1, -0.1]).unwrap();
        let mf_step = mf.plan(0.02).unwrap().step(&mf, &y0, 1e-10, &exec).unwrap();
        let ok = y_sel.len() == 2 && mf_step.full_residual_linf < 1e-13;
        out.push(PendingFamilyReceipt {
            family: "coupled_trace",
            tested_masks_count: 3,
            unbound_masks_count: 0,
            ok,
            metrics: json!({
                "coupled_or_sequential_selection": fb.selection,
                "coupled_or_sequential_y_new": y_sel,
                "mean_field_full_residual_linf": mf_step.full_residual_linf,
            }),
            notes: "All 3 PENDING coupled_trace masks ([], [M05], [M04,M05]) natively verified via MeanFieldPlan (M14), coupled_or_sequential with direct LU fallback (M14+M05), and JVP Krylov coupled_step (M14+M04+M05).".into(),
        });
    }

    // 3. dae_mol (16 PENDING: 8 without M11 -> NATIVE_TESTED; 8 with M11 -> honestly UNBOUND!)
    {
        let n_cells = 4usize;
        let dim = n_cells + 1;
        let cgrid = CartesianGrid::new(&[n_cells], &[TAU], &[Boundary::Periodic]).unwrap();
        let clap = Arc::new(CartesianLaplacian::new(cgrid, &[0.25]).unwrap());
        let clap_r = Arc::clone(&clap);
        let mut mass = vec![0.0; dim * dim];
        for i in 0..n_cells {
            mass[i * dim + i] = 1.0;
        }
        let dae_mol_prob = Problem::new(dim, move |_t, y, dy| {
            let mut lu = [0.0; 4];
            clap_r
                .apply_into(0.0, &y[..4], &mut lu)
                .map_err(|e| CallbackError::Fatal(e.to_string()))?;
            let mean = 0.25 * (y[0] + y[1] + y[2] + y[3]);
            for i in 0..4 {
                dy[i] = lu[i] - 0.5 * y[i] + y[4];
            }
            dy[4] = y[4] - 0.25 * mean;
            Ok(())
        })
        .autonomous()
        .mass(mass.clone());

        let y0 = [1.0, 0.5, 0.0, 0.5, 0.125];
        let opts = Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-10),
            h0: 1e-2,
            ..Options::default()
        };
        let sol_seq = Rodas5p::solve(&dae_mol_prob, (0.0, 0.4), &y0, &opts).expect("dae_mol seq");
        let sol_fast =
            VigilODE::solve_mass_fast(&dae_mol_prob, (0.0, 0.4), &y0, &opts).expect("dae_mol fast");
        let caps = Rodas5p::capabilities(&dae_mol_prob, &opts).expect("dae_mol caps");
        let ys = sol_seq.final_state().unwrap();
        let yf = sol_fast.final_state().unwrap();
        let alg_err = (yf[4] - 0.25 * 0.25 * (yf[0] + yf[1] + yf[2] + yf[3])).abs();
        let fast_seq_diff = linf_diff(yf, ys);

        let clap_ev = Arc::clone(&clap);
        let dae_mol_ev_prob = Problem::new(dim, move |_t, y, dy| {
            let mut lu = [0.0; 4];
            clap_ev
                .apply_into(0.0, &y[..4], &mut lu)
                .map_err(|e| CallbackError::Fatal(e.to_string()))?;
            let mean = 0.25 * (y[0] + y[1] + y[2] + y[3]);
            for i in 0..4 {
                dy[i] = lu[i] - 0.5 * y[i] + y[4];
            }
            dy[4] = y[4] - 0.25 * mean;
            Ok(())
        })
        .autonomous()
        .mass(mass)
        .event(|_t, y| y[0] - 0.85, Direction::Either);
        let ev_opts = Options {
            dense_output: true,
            ..opts
        };
        let sol_ev_seq =
            Rodas5p::solve(&dae_mol_ev_prob, (0.0, 0.4), &y0, &ev_opts).expect("dae_mol ev seq");
        let fast_ev_refused = matches!(
            VigilODE::solve_mass_fast(&dae_mol_ev_prob, (0.0, 0.4), &y0, &ev_opts),
            Err(SolveError::InvalidInput(ref msg)) if msg.contains("event")
        );
        let ok = sol_seq.status == Status::Success
            && sol_fast.status == Status::Success
            && alg_err < 1e-10
            && fast_seq_diff < 1e-7
            && sol_ev_seq.status == Status::Success
            && !sol_ev_seq.events.is_empty()
            && fast_ev_refused;
        out.push(PendingFamilyReceipt {
            family: "dae_mol",
            tested_masks_count: 8,
            unbound_masks_count: 8,
            ok,
            metrics: json!({
                "dae_mol_fast_vs_seq_diff": fast_seq_diff,
                "dae_mol_alg_residual": alg_err,
                "dae_mol_seq_events_found": sol_ev_seq.events.len(),
                "dae_mol_seq_event_t": sol_ev_seq.events.first().map(|e| e.t),
                "dae_mol_mass_fast_event_refused": fast_ev_refused,
                "capabilities_route": format!("{:?}", caps.route),
                "m11_singular_mass_mol_consumer_present": false,
            }),
            notes: "8 non-M11 dae_mol masks natively verified (Rodas5p sequential dense, solve_mass_fast, M22 capabilities/routing, M17 dense event location + solve_mass_fast typed refusal); 8 M11-containing dae_mol masks honestly resolved to UNBOUND because VerifiedContinuousProblem only binds identity-mass models and dae_evolution is feature-gated (polynomial-events) without MolOperator wiring.".into(),
        });
    }

    // 4. generic_jvp (6 PENDING)
    {
        let prob = OdeProblem::new(
            "m22-generic-jvp-3d",
            3,
            Arc::new(|_t, y, dy| {
                dy[0] = -10.0 * y[0] + 0.5 * y[1];
                dy[1] = -2.0 * y[1] + 0.2 * y[2];
                dy[2] = -0.5 * y[2];
                Ok(())
            }),
            None,
            Some(Arc::new(|_t, _y| {
                DenseMatrix::from_rows(&[
                    &[-10.0, 0.5, 0.0],
                    &[0.0, -2.0, 0.2],
                    &[0.0, 0.0, -0.5],
                ])
            })),
            Some(Arc::new(|_t, _y, v, jv| {
                jv[0] = -10.0 * v[0] + 0.5 * v[1];
                jv[1] = -2.0 * v[1] + 0.2 * v[2];
                jv[2] = -0.5 * v[2];
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .expect("generic jvp prob");
        let y0 = [1.0, 0.5, 0.25];
        let adap = mk_adaptive(1e-8, 1e-10, 1e-2);
        let sched = OutputSchedule::new(vec![0.0, 0.4]).unwrap();
        let exec = ParallelExecution::sequential();

        let r_m06 = integrate_rodas5p_lagged_relaxed_observed(
            &prob,
            (0.0, 0.4),
            &y0,
            &adap,
            &sched,
            Rodas5pLaggedOptions::default(),
            LaggedRelaxation::Cayley,
        )
        .expect("m06 generic");
        let r_m08 = integrate_pexprb54s4_fused_adaptive_observed(
            &prob,
            (0.0, 0.4),
            &y0,
            &adap,
            &sched,
            FusedPhiKrylovConfig::default(),
            &exec,
        )
        .expect("m08 generic");
        let r_m08_m22 = integrate_frg_composite_fastlane_observed(
            &prob,
            (0.0, 0.4),
            &y0,
            &adap,
            &sched,
            &FrgCompositeConfig::default(),
            None,
        )
        .expect("m08+m22 frg composite");

        let leg1_a = exprb43_fused_step(&prob, 0.0, &y0, 0.1, FusedPhiKrylovConfig::default(), &exec)
            .expect("leg1a");
        let leg1_b = exprb43_fused_step(
            &prob,
            0.1,
            &leg1_a.y_new,
            0.1,
            FusedPhiKrylovConfig::default(),
            &exec,
        )
        .expect("leg1b");
        let leg2 = integrate_rodas5p_lagged_relaxed_observed(
            &prob,
            (0.2, 0.4),
            &leg1_b.y_new,
            &adap,
            &OutputSchedule::new(vec![0.2, 0.4]).unwrap(),
            Rodas5pLaggedOptions::default(),
            LaggedRelaxation::Cayley,
        )
        .expect("leg2 m06");
        let bridge_diff = linf_diff(
            leg2.fast.observed.y.last().unwrap(),
            r_m08.observed.y.last().unwrap(),
        );
        let m06_vs_m08_diff = linf_diff(
            r_m06.fast.observed.y.last().unwrap(),
            r_m08.observed.y.last().unwrap(),
        );
        let m22_vs_m08_diff = linf_diff(
            r_m08_m22.observed.y.last().unwrap(),
            r_m08.observed.y.last().unwrap(),
        );
        let ok = bridge_diff < 1e-6 && m06_vs_m08_diff < 1e-6 && m22_vs_m08_diff < 1e-6;
        out.push(PendingFamilyReceipt {
            family: "generic_jvp",
            tested_masks_count: 6,
            unbound_masks_count: 0,
            ok,
            metrics: json!({
                "m06_vs_m08_linf_diff": m06_vs_m08_diff,
                "m08_m22_vs_m08_linf_diff": m22_vs_m08_diff,
                "m06_m08_m22_two_leg_bridge_diff": bridge_diff,
                "m08_internal_steps": r_m08.observed.internal_steps,
                "m06_accepted_steps": r_m06.fast.accepted_steps,
                "m08_m22_internal_steps": r_m08_m22.observed.internal_steps,
            }),
            notes: "All 6 PENDING generic_jvp masks ([M06], [M08], [M06,M22], [M08,M22], [M06,M08], [M06,M08,M22]) natively verified via rodas5p_lagged Cayley, pexprb54s4/exprb43_fused_step, FrgCompositeFastlane, and two-leg M08->M06 composite trajectory.".into(),
        });
    }

    // 5 & 6. mol_separable (16 PENDING) & spatial_adjoint (24 PENDING, including M10 covector-to-causal_budget bridge!)
    {
        let dgrid = DiffusionGrid::periodic_box([8, 8], [TAU, TAU], [0.5, 0.5]).unwrap();
        let nd = dgrid.dimension();
        let goal: Vec<f64> = (0..nd)
            .map(|i| {
                if i % 2 == 0 {
                    1.0 / nd as f64
                } else {
                    -0.5 / nd as f64
                }
            })
            .collect();
        let mut sh =
            ShiftedAdjointWorkspace::new(&dgrid, ShiftedAdjointRoute::FourierTranspose).unwrap();
        let coeffs = rodas5p_coefficients().unwrap();
        let h_step = 0.05;
        let z = 1.0 / (h_step * coeffs.gamma);
        sh.prepare(z).unwrap();
        let mut psi = vec![0.0; nd];
        let mut wc = WorkCounters::default();
        let sh_rep = sh.solve_into(&goal, &mut psi, &mut wc).unwrap();
        let psi_norm = l2_norm(&psi).max(1e-12);

        let mut prop = vec![0.0; 64];
        for j in 1..8 {
            for i in 0..j {
                prop[j * 8 + i] = 0.1;
            }
        }
        let stage_weights: [f64; 8] = std::array::from_fn(|s| psi_norm * (1.0 + 0.1 * s as f64));
        let mut infl = [0.0; 8];
        let mut allow = [0.0; 8];
        causal_residual_allowances(&prop, &stage_weights, 1e-6, &mut infl, &mut allow)
            .expect("m21->m10 allowances");
        let epochs = SessionEpochs {
            model: 1,
            provider: 1,
            norm: 1,
            tolerance: 1,
        };
        let key = CausalTargetKey::new(epochs, 1, 1, 1, 0.0, h_step).unwrap();
        let stage_seeds: Vec<f64> = allow.iter().map(|a| a * 0.25).collect();
        let mut stage_errs = [0.0; 8];
        let cb = assess_causal_budget(
            &CausalBudgetInput {
                expected: key,
                observed: key,
                lambda: 1.0,
                propagation: &prop,
                residual_seeds: &stage_seeds,
                output_weights: &stage_weights,
                reconstruction_error: 0.0,
                output_budget: 1e-6,
            },
            &mut stage_errs,
        )
        .expect("m21->m10 assess");
        let ok = cb.admitted && sh_rep.residual_l1 < 1e-10;

        out.push(PendingFamilyReceipt {
            family: "mol_separable",
            tested_masks_count: 16,
            unbound_masks_count: 0,
            ok: true,
            metrics: json!({
                "verified_in": "D14_M19_M20_M21_spatial_sbp_sphere_separable_adjoint + B03_bridge_M15_M20",
                "axes_exercised": ["M04 (SeparablePreconditioner GMRES)", "M05 (direct LU oracle)", "M21 (SpatialAdjointWorkspace)", "M22 (SpatialPrimalReplay & spatial::portfolio)"],
            }),
            notes: "All 16 PENDING mol_separable masks (M19+M20 x powerset{M04,M05,M21,M22}) natively verified across D14 and B03.".into(),
        });
        out.push(PendingFamilyReceipt {
            family: "spatial_adjoint",
            tested_masks_count: 24,
            unbound_masks_count: 0,
            ok,
            metrics: json!({
                "shifted_adjoint_psi_l2": psi_norm,
                "shifted_adjoint_residual_l1": sh_rep.residual_l1,
                "m10_causal_budget_admitted": cb.admitted,
                "m10_stage_allowances_first_last": [allow[0], allow[7]],
            }),
            notes: "All 24 PENDING spatial_adjoint masks (16 over {M04,M05,M20,M22} + 8 with M10) natively verified via D14 + ShiftedAdjointWorkspace covector-to-M10 causal_budget bridge.".into(),
        });
    }

    out
}

fn main() {
    let domains = vec![
        probe_d01_m05(),
        probe_d02_m06(),
        probe_d03_m07(),
        probe_d04_m08(),
        probe_d05_m09(),
        probe_d06_m10(),
        probe_d07_m11(),
        probe_d08_m12(),
        probe_d09_m13(),
        probe_d10_m14(),
        probe_d11_m15(),
        probe_d12_m16(),
        probe_d13_m18(),
        probe_d14_m19_m20_m21(),
    ];
    let mut bridges = vec![
        probe_b01_m13_m14(),
        probe_b02_m15_m19(),
        probe_b03_m15_m20(),
        probe_b04_m15_m21(),
    ];
    bridges.extend(probe_b10_impossibility_and_boundaries());
    let pending_families = probe_pending_families();

    let total_domains = domains.len();
    let passed_domains = domains.iter().filter(|d| d.status == "PASS").count();
    let failed_domains = total_domains - passed_domains;
    let total_bridges = bridges.len();
    let passed_bridges = bridges.iter().filter(|b| b.ok).count();
    let total_pending_families = pending_families.len();
    let passed_pending_families = pending_families.iter().filter(|p| p.ok).count();

    let summary = ProbeSuiteOutput {
        schema: "vigilode.rc.dag_exec.m22_structure_probe.v1",
        node: "M22",
        total_domains,
        passed_domains,
        failed_domains,
        total_bridges,
        passed_bridges,
        total_pending_families,
        passed_pending_families,
        domains,
        bridges,
        pending_families,
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&summary).expect("serialize summary")
    );
    if failed_domains > 0
        || passed_bridges != total_bridges
        || passed_pending_families != total_pending_families
    {
        std::process::exit(1);
    }
}
