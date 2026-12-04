use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rodas5p_core::{
    CoreError, DenseMatrix, DenseOperator, IdentityPreconditioner, WorkCounters,
    directed::{div_down, div_up},
    leja_action::{
        CertifiedLejaWorkspace, leja_divided_differences_certified,
        leja_phi_action_enclosed_with_workspace, leja_points,
    },
    polynomial_action::{JointPhiInput, SymmetricNonpositiveOperator},
    safe_l2,
    sparse_direct::SparseLuPath,
    taylor_phi_total::{FusedPhiStatus, certify_fused_phi_total},
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, LinearJvpFn, OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
    evo_wave01::imex_config_for_inner_fraction,
    evo_wave02::{
        KrylovTransportW2Config, KrylovTransportW2Linear, PhiSourceConfig, PhiSourceWorkspace,
        ShiftedStructureBandLinear, inline_div_enclosure_for_test,
        stack_opitz_divided_differences_certified, validate_symmetric_nonpositive_sparse,
    },
};
use rodas5p_krylov::{GcrodrConfig, GcrodrState, solve_gcrodr};

fn dense_to_csc(n: usize, dense: &[f64]) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    col_ptr.push(0);
    for j in 0..n {
        for i in 0..n {
            let v = dense[i * n + j];
            if v != 0.0 {
                row_idx.push(i);
                values.push(v);
            }
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).expect("valid CSC")
}

fn tridiag_imex6_like(n: usize) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    col_ptr.push(0);
    let s_off: Vec<f64> = (0..n - 1)
        .map(|i| 10.0 + 400.0 * (i as f64 / (n - 2).max(1) as f64))
        .collect();
    for j in 0..n {
        if j > 0 {
            row_idx.push(j - 1);
            values.push(s_off[j - 1]);
        }
        let left = if j > 0 { s_off[j - 1] } else { 0.0 };
        let right = if j + 1 < n { s_off[j] } else { 0.0 };
        let damp = 1.0 + 0.5 * (std::f64::consts::PI * j as f64 / n as f64).cos();
        row_idx.push(j);
        values.push(-(left + right + damp));
        if j + 1 < n {
            row_idx.push(j + 1);
            values.push(s_off[j]);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).expect("valid tridiag CSC")
}

fn periodic_1d_laplacian(n: usize, rate: f64) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    col_ptr.push(0);
    for j in 0..n {
        let mut entries = [
            ((j + n - 1) % n, rate),
            (j, -2.0 * rate),
            ((j + 1) % n, rate),
        ];
        entries.sort_by_key(|e| e.0);
        for (r, v) in entries {
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).expect("valid periodic CSC")
}

fn l2_rel(a: &[f64], b: &[f64]) -> f64 {
    let diff: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    safe_l2(&diff) / safe_l2(b).max(1e-30)
}

#[test]
fn ss07_admits_tridiagonal_matches_sparse_direct_and_refuses_cyclic_or_singular() {
    // 1. Refuses cyclic periodic 1D stencil (rank=0 band contract, zero silent fallback).
    let periodic = periodic_1d_laplacian(16, 4.0);
    let err = ShiftedStructureBandLinear::from_sparse_tridiagonal(&periodic)
        .err()
        .expect("periodic cyclic stencil must be refused by SS-07");
    assert!(matches!(err, CoreError::InvalidInput(_)), "got {err:?}");

    // 2. Admits inhomogeneous non-periodic tridiagonal and matches SparseDirect ARK43 < 1e-12.
    let n = 32;
    let lp = tridiag_imex6_like(n);
    let mut ss07 =
        ShiftedStructureBandLinear::from_sparse_tridiagonal(&lp).expect("tridiag admitted");
    let mut seed =
        SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).expect("SparseDirect seed");
    let problem = ImexSplitProblem::new(
        "ss07-tridiag",
        n,
        false,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..y.len() {
                let x = i as f64 / y.len() as f64;
                out[i] = -0.5 * y[i] * y[i] + 0.25 * (2.0 * std::f64::consts::PI * x + t).sin();
            }
            Ok(())
        }),
    )
    .expect("problem");
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.5 + 0.3 * (std::f64::consts::PI * i as f64 / n as f64).sin())
        .collect();
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-10,
        initial_step: 1e-3,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let cfg = ImexRosenbrockConfig {
        linear_rtol_factor: 1e-3,
        ..ImexRosenbrockConfig::default()
    };
    let schedule =
        OutputSchedule::new((0..=4).map(|k| 0.1 * k as f64 / 4.0).collect()).expect("sched");
    let mut ws1 = ImexRosenbrockWorkspace::new(n).unwrap();
    let (res_ss07, _) = ws1
        .integrate_sampled_dense_observed(
            &problem,
            &mut ss07,
            (0.0, 0.1),
            &y0,
            &adaptive,
            &schedule,
            &cfg,
        )
        .expect("SS-07 ARK43 integration");
    let mut ws2 = ImexRosenbrockWorkspace::new(n).unwrap();
    let (res_seed, _) = ws2
        .integrate_sampled_dense_observed(
            &problem,
            &mut seed,
            (0.0, 0.1),
            &y0,
            &adaptive,
            &schedule,
            &cfg,
        )
        .expect("SS-seed ARK43 integration");
    assert!(res_ss07.observed.success && res_seed.observed.success);
    assert_eq!(res_ss07.observed.y.len(), res_seed.observed.y.len());
    let max_diff = res_ss07
        .observed
        .y
        .iter()
        .zip(&res_seed.observed.y)
        .map(|(a, b)| l2_rel(a, b))
        .fold(0.0_f64, f64::max);
    assert!(
        max_diff < 1e-12,
        "SS-07 must match SparseDirect ARK43 to <1e-12, got {max_diff:e}"
    );
    assert_eq!(res_ss07.accepted_steps, res_seed.accepted_steps);
    assert!(ss07.stats().factorizations > 0 && ss07.stats().solves > 0);
    assert!(ss07.stats().max_live_residual_l2 <= 1e-9);

    // 3. Singular / non-diagonally-dominant shift is rejected cleanly without mutating output.
    let bad_dense = [1.0, 0.0, 0.0, 1.0]; // W = I - 1.0 * I = 0 (singular)
    let bad_lp = dense_to_csc(2, &bad_dense);
    let mut bad_ss = ShiftedStructureBandLinear::from_sparse_tridiagonal(&bad_lp).unwrap();
    let mut c = WorkCounters::default();
    assert!(bad_ss.prepare_shifted(0.0, 1.0, &mut c).is_err());
    let mut out = [42.0, -7.0];
    assert!(
        bad_ss
            .solve_shifted_into(&[1.0, 1.0], &mut out, 1e-8, &mut c)
            .is_err()
    );
    assert_eq!(out, [42.0, -7.0]);
}

#[test]
fn kt05_kt_pooled0_kt_seed_modes_mutation_guard_and_gcrodr0_rejection() {
    // 1. GCRO-DR(0) is explicitly rejected by rodas5p_krylov::solve_gcrodr (negative control).
    let op_mat = DenseMatrix::identity(2);
    let op = DenseOperator::new(op_mat).expect("op");
    let id = IdentityPreconditioner::new(2);
    let gcfg = GcrodrConfig {
        recycle_dim: 0,
        ..GcrodrConfig::default()
    };
    let mut gws = GcrodrState::default();
    let mut gc = WorkCounters::default();
    assert!(solve_gcrodr(&op, &id, &[1.0, 2.0], None, &gcfg, &mut gws, &mut gc).is_err());

    // 2. Compare KT-seed, KT-pooled-0, and KT-05 (k=4) on 1D periodic diffusion + reaction.
    let n = 48;
    let lp = Arc::new(periodic_1d_laplacian(n, 16.0));
    let lp_fn: LinearJvpFn = {
        let lp = Arc::clone(&lp);
        Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| lp.matvec(x, out))
    };
    let mut kt_seed = KrylovTransportW2Linear::new(
        n,
        true,
        Arc::clone(&lp_fn),
        KrylovTransportW2Config::seed_bypass(),
    )
    .expect("KT-seed");
    let mut kt_pooled = KrylovTransportW2Linear::new(
        n,
        true,
        Arc::clone(&lp_fn),
        KrylovTransportW2Config::pooled_no_recycle(),
    )
    .expect("KT-pooled-0");
    let mut kt_05 = KrylovTransportW2Linear::new(
        n,
        true,
        Arc::clone(&lp_fn),
        KrylovTransportW2Config::candidate_05_transport(),
    )
    .expect("KT-05");

    let problem = ImexSplitProblem::new(
        "kt05-rd48",
        n,
        false,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..y.len() {
                let th = 2.0 * std::f64::consts::PI * i as f64 / y.len() as f64;
                out[i] = 0.4 * y[i] * (1.0 - y[i]) + 0.1 * (th + t).cos();
            }
            Ok(())
        }),
    )
    .unwrap();
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.5 + 0.2 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).sin())
        .collect();
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 2e-3,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let cfg = imex_config_for_inner_fraction(0.1).expect("cfg");
    let sched = OutputSchedule::new(vec![0.0, 0.1]).expect("sched");

    let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
    let (r_seed, _) = ws
        .integrate_sampled_dense_observed(
            &problem,
            &mut kt_seed,
            (0.0, 0.1),
            &y0,
            &adaptive,
            &sched,
            &cfg,
        )
        .expect("KT-seed run");
    let (r_pooled, _) = ws
        .integrate_sampled_dense_observed(
            &problem,
            &mut kt_pooled,
            (0.0, 0.1),
            &y0,
            &adaptive,
            &sched,
            &cfg,
        )
        .expect("KT-pooled-0 run");
    let (r_05, _) = ws
        .integrate_sampled_dense_observed(
            &problem,
            &mut kt_05,
            (0.0, 0.1),
            &y0,
            &adaptive,
            &sched,
            &cfg,
        )
        .expect("KT-05 run");

    let y_seed = r_seed.observed.y.last().expect("seed end");
    let y_pooled = r_pooled.observed.y.last().expect("pooled end");
    let y_05 = r_05.observed.y.last().expect("05 end");

    assert!(l2_rel(y_pooled, y_seed) < 1e-11, "pooled-0 must match seed");
    assert!(
        l2_rel(y_05, y_seed) < 1e-7,
        "KT-05 must match seed within tol"
    );
    assert_eq!(kt_seed.stats().carried_bytes, 0);
    assert_eq!(kt_seed.stats().refreshes, 0);
    assert!(kt_seed.stats().gmres_bypass_calls > 0);
    assert_eq!(kt_pooled.stats().carried_bytes, 0);
    assert_eq!(kt_pooled.stats().refreshes, 0);
    assert!(kt_pooled.stats().pooled_gmres_calls > 0);
    assert!(kt_05.stats().carried_rank >= 2 && kt_05.stats().carried_rank <= 4);
    assert!(kt_05.stats().refreshes > 0);
    assert!(
        r_05.observed.counters.recycle_updates > 0
            && r_05.observed.counters.recycle_cross_operator_refreshes > 0
    );
    assert_eq!(r_pooled.observed.counters.recycle_updates, 0);
    assert_eq!(r_seed.observed.counters.recycle_updates, 0);

    // 3. Live operator mutation is caught by stage-1 mismatch check and invalidates basis cleanly.
    let mutated = Arc::new(AtomicBool::new(false));
    let mut_flag = Arc::clone(&mutated);
    let lp_mut = Arc::clone(&lp);
    let mut kt_mut = KrylovTransportW2Linear::new(
        n,
        true,
        Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
            lp_mut.matvec(x, out)?;
            if mut_flag.load(Ordering::Relaxed) {
                for v in out.iter_mut() {
                    *v *= 1.5;
                }
            }
            Ok(())
        }),
        KrylovTransportW2Config::candidate_05_transport(),
    )
    .unwrap();
    let mut c = WorkCounters::default();
    let rhs: Vec<f64> = (0..n).map(|i| (i as f64 * 0.2).sin() + 1.0).collect();
    let mut sol = vec![0.0; n];
    kt_mut.prepare_shifted(0.0, 0.01, &mut c).unwrap();
    kt_mut
        .solve_shifted_into(&rhs, &mut sol, 1e-10, &mut c)
        .unwrap();
    assert_eq!(kt_mut.stats().carried_rank, 1);
    mutated.store(true, Ordering::Relaxed);
    kt_mut.prepare_shifted(0.01, 0.012, &mut c).unwrap();
    kt_mut
        .solve_shifted_into(&rhs, &mut sol, 1e-10, &mut c)
        .unwrap();
    assert!(kt_mut.stats().live_residual_mismatches >= 1);
    assert!(kt_mut.stats().invalidations >= 1);
    let mut live_lu = vec![0.0; n];
    lp.matvec(&sol, &mut live_lu).unwrap();
    let live_res: Vec<f64> = (0..n)
        .map(|i| rhs[i] - (sol[i] - 0.012 * 1.5 * live_lu[i]))
        .collect();
    assert!(safe_l2(&live_res) <= 1e-9);
}

#[test]
fn ps12_opitz_bit_identity_dense_enclosure_crosscheck_and_nonnormal_witness() {
    // 1. Stack-fixed Opitz divided differences match rodas5p_core::leja_divided_differences_certified bit-for-bit.
    let xi = &leja_points()[..=8];
    for &(center, scale) in &[(-1.5, 0.5), (-4.25, 1.75), (-10.0, 4.0)] {
        let (d_ref, dr_ref) = leja_divided_differences_certified(center, scale, xi).unwrap();
        let (d_stk, dr_stk) = stack_opitz_divided_differences_certified(center, scale, 8).unwrap();
        for j in 0..=8 {
            for k in 0..5 {
                assert_eq!(d_stk[j][k].to_bits(), d_ref[j][k].to_bits());
                assert_eq!(dr_stk[j][k].to_bits(), dr_ref[j][k].to_bits());
            }
        }
    }

    // 2. Sparse CSC Newton-Leja fused phi_0..phi_3 cross-validated to < 1e-14 against dense leja_phi_action_enclosed_with_workspace.
    let n = 6;
    let mut dense_vals = vec![0.0; n * n];
    for i in 0..n {
        dense_vals[i * n + i] = -4.0 - 0.5 * i as f64;
        if i + 1 < n {
            dense_vals[i * n + (i + 1)] = 1.2;
            dense_vals[(i + 1) * n + i] = 1.2;
        }
    }
    let lp = dense_to_csc(n, &dense_vals);
    let mut ps_ws = PhiSourceWorkspace::new(&lp, PhiSourceConfig::candidate_12_order3()).unwrap();
    let v0: Vec<f64> = (0..n).map(|i| 0.7 + 0.1 * i as f64).collect();
    let v1: Vec<f64> = (0..n).map(|i| -0.3 + 0.2 * i as f64).collect();
    let v2: Vec<f64> = (0..n).map(|i| 0.4 * ((i as f64) * 0.5).cos()).collect();
    let v3: Vec<f64> = (0..n).map(|i| -0.2 * ((i as f64) * 0.7).sin()).collect();
    let v4 = vec![0.0; n];
    let h = 0.08;
    let scales = [1.0, h, h, h];
    let mut out_sparse = vec![0.0; n];
    let mut c_sparse = WorkCounters::default();
    let bounds = ps_ws
        .sparse_phi_action_certified(
            h,
            Some(&v0),
            Some(&v1),
            Some(&v2),
            Some(&v3),
            scales,
            &mut out_sparse,
            &mut c_sparse,
        )
        .expect("sparse certified phi action");
    assert!(bounds.iter().all(|b| b.is_finite() && *b >= 0.0));
    let total_sparse_bound: f64 = bounds.iter().sum();
    assert!(total_sparse_bound < 1e-8);

    let mut dm = DenseMatrix::zeros(n, n);
    for i in 0..n {
        for j in 0..n {
            dm[(i, j)] = dense_vals[i * n + j];
        }
    }
    let spec = ps_ws.spectrum();
    let sym_op =
        SymmetricNonpositiveOperator::new(dm, spec.lambda_min_neg, spec.rho_max_neg, "gershgorin")
            .unwrap();
    let mut dense_ws = CertifiedLejaWorkspace::new(n, 5);
    let mut c_dense = WorkCounters::default();
    let w_distinct = [
        v0.clone(),
        v1.iter().map(|&x| h * x).collect(),
        v2.iter().map(|&x| h * x).collect(),
        v3.iter().map(|&x| h * x).collect(),
        v4.clone(),
    ];
    let report = leja_phi_action_enclosed_with_workspace(
        &sym_op,
        h,
        JointPhiInput::Distinct(&w_distinct),
        1e-15,
        8,
        None,
        &mut c_dense,
        &mut dense_ws,
        None,
    )
    .expect("dense enclosed leja");
    let diff = l2_rel(&out_sparse, report.fused());
    assert!(
        diff < 1e-14,
        "sparse CSC Newton-Leja must match dense enclosed action <1e-14, got {diff:e}"
    );

    // 3. Domain refusal: non-symmetric or positive-spectrum CSC is refused cleanly.
    let nonsym = dense_to_csc(2, &[-10.0, 4.0, -4.0, -2.0]);
    assert!(validate_symmetric_nonpositive_sparse(&nonsym).is_err());
    let pos_spec = dense_to_csc(2, &[1.0, 0.0, 0.0, -2.0]);
    assert!(validate_symmetric_nonpositive_sparse(&pos_spec).is_err());

    // 4. Nonnormal transient growth witness via taylor_phi_total::certify_fused_phi_total.
    // Exact exp(0.5 * [[-1, 20], [0, -2]]) * [0, 1] = [20 * (e^-0.5 - e^-1.0), e^-1.0] (norm ~ 4.78 > 1).
    let a_nn = vec![vec![-1.0, 20.0], vec![0.0, -2.0]];
    let w_nn = [
        vec![0.0, 1.0],
        vec![0.0, 0.0],
        vec![0.0, 0.0],
        vec![0.0, 0.0],
        vec![0.0, 0.0],
    ];
    let exact_nn = vec![
        20.0 * ((-0.5_f64).exp() - (-1.0_f64).exp()),
        (-1.0_f64).exp(),
    ];
    let cert = certify_fused_phi_total(&a_nn, 0.5, &w_nn, &exact_nn).unwrap();
    assert_eq!(cert.status(), FusedPhiStatus::Bounded);
    assert!(cert.bound() < 1e-12, "bound={:e}", cert.bound());
    assert!(safe_l2(&exact_nn) > 1.0);
}

#[test]
fn ps12_order3_zero_l_nonstiff_stiff_dense_and_fatal_callback_atomicity() {
    let g_exact = |t: f64| -> [f64; 2] {
        [
            (1.3 * t).cos() + 0.4 * (2.1 * t).sin(),
            (1.7 * t).sin() + 0.5 * (0.9 * t).cos(),
        ]
    };
    let gp_exact = |t: f64| -> [f64; 2] {
        [
            -1.3 * (1.3 * t).sin() + 0.84 * (2.1 * t).cos(),
            1.7 * (1.7 * t).cos() - 0.45 * (0.9 * t).sin(),
        ]
    };

    let run_ladder =
        |l_dense: [f64; 4], cfg: PhiSourceConfig, steps_pair: (usize, usize)| -> (f64, f64) {
            let lp = dense_to_csc(2, &l_dense);
            let problem = ImexSplitProblem::new(
                "ps12-ladder",
                2,
                false,
                Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                    let g = g_exact(t);
                    let gp = gp_exact(t);
                    let lg0 = l_dense[0] * g[0] + l_dense[1] * g[1];
                    let lg1 = l_dense[2] * g[0] + l_dense[3] * g[1];
                    out[0] = gp[0] - lg0 - 0.7 * (y[0] - g[0]) - 0.4 * (y[0] * y[0] - g[0] * g[0]);
                    out[1] = gp[1] - lg1 - 0.7 * (y[1] - g[1]) - 0.4 * (y[1] * y[1] - g[1] * g[1]);
                    Ok(())
                }),
            )
            .unwrap();
            let y0 = g_exact(0.0);
            let t_dense = 0.237;
            let sched = OutputSchedule::new(vec![0.0, t_dense, 0.5]).expect("sched");
            let mut ws = PhiSourceWorkspace::new(&lp, cfg).unwrap();
            let eval_steps = |ws: &mut PhiSourceWorkspace, n_steps: usize| -> (f64, f64) {
                let res = ws
                    .integrate_fixed_steps_observed(
                        &problem,
                        (0.0, 0.5),
                        &y0,
                        n_steps,
                        1e-12,
                        1e-10,
                        &sched,
                    )
                    .expect("fixed-step ETD run");
                assert_eq!(res.observed.y.len(), 3);
                let e_dense = l2_rel(&res.observed.y[1], &g_exact(t_dense));
                let e_end = l2_rel(&res.observed.y[2], &g_exact(0.5));
                (e_end, e_dense)
            };
            let (e1, d1) = eval_steps(&mut ws, steps_pair.0);
            let (e2, d2) = eval_steps(&mut ws, steps_pair.1);
            let ratio = (steps_pair.1 as f64 / steps_pair.0 as f64).log2();
            ((e1 / e2).log2() / ratio, (d1 / d2).log2() / ratio)
        };

    // 1. PS-seed (source_order=1): order ~1.0
    let (s_seed, d_seed) = run_ladder(
        [-5.0, 2.0, 2.0, -3.0],
        PhiSourceConfig::seed_order1(),
        (32, 64),
    );
    assert!(
        s_seed > 0.9 && s_seed < 1.15,
        "PS-seed endpoint slope={s_seed}"
    );
    assert!(
        d_seed > 0.9 && d_seed < 1.15,
        "PS-seed dense slope={d_seed}"
    );

    // 2. PS-12 (source_order=3): zero-L limit, nonstiff nonlinear, and stiff symmetric (-80, 1; 1, -2)
    let (s_z0, d_z0) = run_ladder(
        [0.0, 0.0, 0.0, 0.0],
        PhiSourceConfig::candidate_12_order3(),
        (16, 32),
    );
    assert!(s_z0 > 2.85, "PS-12 zero-L endpoint slope={s_z0}");
    assert!(d_z0 > 2.85, "PS-12 zero-L dense slope={d_z0}");

    let (s_ns, d_ns) = run_ladder(
        [-5.0, 2.0, 2.0, -3.0],
        PhiSourceConfig::candidate_12_order3(),
        (32, 64),
    );
    assert!(s_ns > 2.85, "PS-12 nonstiff endpoint slope={s_ns}");
    assert!(d_ns > 2.85, "PS-12 nonstiff dense slope={d_ns}");

    let (s_st, d_st) = run_ladder(
        [-400.0, 1.0, 1.0, -2.0],
        PhiSourceConfig::candidate_12_order3(),
        (64, 128),
    );
    assert!(s_st > 2.85, "PS-12 stiff endpoint slope={s_st}");
    assert!(d_st > 2.85, "PS-12 stiff dense slope={d_st}");

    // 3. Adaptive integration & FatalCallback atomicity (retained_segments == 0, WorkCounters preserved).
    let lp = dense_to_csc(2, &[-5.0, 2.0, 2.0, -3.0]);
    let rhs_calls = Arc::new(AtomicUsize::new(0));
    let rhs_calls_clone = Arc::clone(&rhs_calls);
    let fail_problem = ImexSplitProblem::new(
        "ps12-fatal",
        2,
        false,
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            let k = rhs_calls_clone.fetch_add(1, Ordering::Relaxed);
            if k >= 10 {
                return Err(CoreError::FatalCallback("injected fatal".into()));
            }
            let g = g_exact(t);
            let gp = gp_exact(t);
            out[0] = gp[0] - (-5.0 * g[0] + 2.0 * g[1]) - 0.5 * (y[0] - g[0]);
            out[1] = gp[1] - (2.0 * g[0] - 3.0 * g[1]) - 0.5 * (y[1] - g[1]);
            Ok(())
        }),
    )
    .unwrap();
    let mut ws = PhiSourceWorkspace::new(&lp, PhiSourceConfig::candidate_12_order3()).unwrap();
    let acfg = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 0.05,
        max_attempts: 500,
        ..AdaptiveStepConfig::default()
    };
    let sched =
        OutputSchedule::new((0..=10).map(|k| 0.5 * k as f64 / 10.0).collect()).expect("sched");
    let res = ws
        .integrate_sampled_observed(&fail_problem, (0.0, 0.5), &g_exact(0.0), &acfg, &sched)
        .expect("FatalCallback returns committed prefix result");
    assert!(!res.observed.success);
    assert_eq!(res.stats.retained_segments, 0);
    assert_eq!(res.stats.emitted_samples, res.observed.t.len());
    assert!(res.observed.counters.rhs_calls >= 10);
    assert!(res.accepted_steps >= 1);
}

#[test]
fn c9_regression_inline_outward_division_matches_directed_in_subnormal_product_regime() {
    // Adversarial IEEE-754 witnesses identified in C9 audit (MAJOR #1):
    // |q| = |a / b| >= 1e-289 while |q * b| ≈ |a| < 1e-289 so FMA remainder underflows.
    for &(a, b) in &[
        (1e-308_f64, 7e-30_f64),
        (1.01e-304_f64, 1e-15_f64),
        (1e-307_f64, 3e-20_f64),
        (-1e-308_f64, 7e-30_f64),
        (1e-308_f64, -7e-30_f64),
        (1.0_f64, 3.0_f64),
        (-7.0_f64, 11.0_f64),
        (0.0_f64, 1e-30_f64),
    ] {
        let (inl_lo, inl_hi) = inline_div_enclosure_for_test(a, b);
        let ref_lo = div_down(a, b).unwrap();
        let ref_hi = div_up(a, b).unwrap();
        assert_eq!(
            inl_lo.to_bits(),
            ref_lo.to_bits(),
            "div_down_inl mismatch on ({a:e}, {b:e}): got {inl_lo:e}, ref {ref_lo:e}"
        );
        assert_eq!(
            inl_hi.to_bits(),
            ref_hi.to_bits(),
            "div_up_inl mismatch on ({a:e}, {b:e}): got {inl_hi:e}, ref {ref_hi:e}"
        );
        assert!(inl_lo <= inl_hi);
    }
}
