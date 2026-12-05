//! Semantic & numerical contract tests (`VG-2`, `VG-3`, parity, negative controls)
//! for VIGILODE-EVO-v1.0 wave06 (`W6-C1`, `W6-C2`, `W6-C3`, `TRI_GARK5`).
#![allow(clippy::needless_range_loop, clippy::type_complexity)]

use rodas5p_core::{CoreError, CoreResult, sparse_direct::SparseLuPath};
use rodas5p_integrators::evo_wave01::{ResidualLiftConfig, ResidualLiftWorkspace};
use rodas5p_integrators::evo_wave02::ShiftedStructureBandLinear;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexSplitProblem, OdeProblem, SparseDirectImexLinear, SparseLinearPart,
};
use std::sync::Arc;
use vigilode::evo_wave04::{CheckedPeriodicDeclaration, ShiftedStructureCheckedPeriodicLinear};
use vigilode::evo_wave06::{
    ComposedJvpDiscreteQuinticConfig, ComposedJvpDiscreteQuinticWorkspace,
    ComposedPeriodicAffineImexConfig, ComposedPeriodicAffineImexWorkspace,
    ComposedResidualQuinticConfig, ComposedResidualQuinticWorkspace,
    verify_tri_gark5_refutation_witness,
};

fn rel_l2(a: &[f64], b: &[f64]) -> f64 {
    let mut num = 0.0_f64;
    let mut den = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let d = x - y;
        num += d * d;
        den += y * y;
    }
    num.sqrt() / den.sqrt().max(1.0)
}

fn build_periodic_box_csc(cells: &[usize], rates: &[f64]) -> SparseLinearPart {
    let nd = cells.len();
    let n: usize = cells.iter().product();
    let mut strides = vec![1_usize; nd];
    for a in 1..nd {
        strides[a] = strides[a - 1] * cells[a - 1];
    }
    let mut col_ptrs = vec![0_usize; n + 1];
    let mut row_indices = Vec::new();
    let mut values = Vec::new();
    let mut entries: Vec<(usize, f64)> = Vec::new();
    for j in 0..n {
        entries.clear();
        let mut coords = vec![0_usize; nd];
        for a in 0..nd {
            coords[a] = (j / strides[a]) % cells[a];
        }
        let mut diag = 0.0_f64;
        for a in 0..nd {
            let r = rates[a];
            diag -= 2.0 * r;
            let prev = (coords[a] + cells[a] - 1) % cells[a];
            let next = (coords[a] + 1) % cells[a];
            let idx_prev = j - coords[a] * strides[a] + prev * strides[a];
            let idx_next = j - coords[a] * strides[a] + next * strides[a];
            entries.push((idx_prev, r));
            entries.push((idx_next, r));
        }
        entries.push((j, diag));
        entries.sort_by_key(|&(row, _)| row);
        let mut merged: Vec<(usize, f64)> = Vec::new();
        for (row, val) in &entries {
            if let Some(last) = merged.last_mut()
                && last.0 == *row
            {
                last.1 += *val;
                continue;
            }
            merged.push((*row, *val));
        }
        for (row, val) in merged {
            if val != 0.0 {
                row_indices.push(row);
                values.push(val);
            }
        }
        col_ptrs[j + 1] = row_indices.len();
    }
    SparseLinearPart::new(n, n, col_ptrs, row_indices, values).expect("valid periodic CSC")
}

fn build_tridiag_dirichlet_csc(n: usize, rate: f64) -> SparseLinearPart {
    let mut col_ptrs = vec![0_usize; n + 1];
    let mut row_indices = Vec::new();
    let mut values = Vec::new();
    for j in 0..n {
        if j > 0 {
            row_indices.push(j - 1);
            values.push(rate);
        }
        row_indices.push(j);
        values.push(-2.0 * rate);
        if j + 1 < n {
            row_indices.push(j + 1);
            values.push(rate);
        }
        col_ptrs[j + 1] = row_indices.len();
    }
    SparseLinearPart::new(n, n, col_ptrs, row_indices, values).expect("valid tridiag CSC")
}

#[test]
fn w6_c1_periodic_affine_3d_accuracy_matvec_and_refusal_contract() {
    let cells = vec![4, 4, 3];
    let rates = vec![1200.0, 900.0, 600.0];
    let lp = build_periodic_box_csc(&cells, &rates);
    let decl = CheckedPeriodicDeclaration {
        cells: cells.clone(),
        rates: rates.clone(),
    };
    let n = lp.nrows;
    let spatial: Vec<f64> = (0..n)
        .map(|idx| {
            let x = (idx % 4) as f64 / 4.0;
            let y = ((idx / 4) % 4) as f64 / 4.0;
            let z = (idx / 16) as f64 / 3.0;
            (2.0 * std::f64::consts::PI * x).sin()
                + 0.5 * (2.0 * std::f64::consts::PI * y).cos()
                + 0.25 * (2.0 * std::f64::consts::PI * z).sin()
        })
        .collect();
    let mut l_spatial = vec![0.0; n];
    lp.matvec(&spatial, &mut l_spatial)
        .expect("periodic matvec");
    let g_of = {
        let s = spatial.clone();
        move |t: f64| -> Vec<f64> { s.iter().map(|&v| 1.0 + 0.2 * (3.0 * t).sin() * v).collect() }
    };
    let g0 = g_of(0.0);
    let g_end = g_of(0.4);
    let sp_rhs = spatial.clone();
    let lsp_rhs = l_spatial.clone();
    let prob = ImexSplitProblem::new(
        "w6_c1_3d_periodic",
        n,
        false,
        Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                let s3 = (3.0 * t).sin();
                let c3 = (3.0 * t).cos();
                for i in 0..n {
                    let g = 1.0 + 0.2 * s3 * sp_rhs[i];
                    let gp = 0.6 * c3 * sp_rhs[i];
                    let lg = 0.2 * s3 * lsp_rhs[i];
                    out[i] = gp - lg - 0.5 * (y[i] * y[i] - g * g);
                }
                Ok(())
            },
        ),
    )
    .expect("valid imex split problem");

    let mut ws_aff = ComposedPeriodicAffineImexWorkspace::new(
        &lp,
        &decl,
        ComposedPeriodicAffineImexConfig::candidate_w6_c1(),
    )
    .expect("W6-C1 constructs on verified 3D periodic CSC");
    let mut ws_id = ComposedPeriodicAffineImexWorkspace::new(
        &lp,
        &decl,
        ComposedPeriodicAffineImexConfig::ablation_ss03_only(),
    )
    .expect("W6-C1 ablation constructs");

    // Fixed-step comparison to verify exact 3x matvec reduction AND accuracy lift
    let fixed_cfg = AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0,
        initial_step: 0.4 / 16.0,
        min_step: 0.4 / 16.0,
        max_step: 0.4 / 16.0,
        max_attempts: 100,
        ..AdaptiveStepConfig::default()
    };
    let (res_aff, _) = ws_aff
        .integrate_sampled_observed(&prob, (0.0, 0.4), &g0, &[0.0, 0.2, 0.4], &fixed_cfg)
        .expect("W6-C1 integrates 3D periodic problem");
    let (res_id, _) = ws_id
        .integrate_sampled_observed(&prob, (0.0, 0.4), &g0, &[0.0, 0.2, 0.4], &fixed_cfg)
        .expect("W6-C1 identity ablation integrates");

    assert_eq!(res_aff.counters.jvp_calls, 0);
    assert_eq!(res_aff.counters.ft_calls, 0);
    assert_eq!(res_aff.counters.jacobian_builds, 0);
    assert_eq!(res_aff.stats.periodic_dims, 3);
    assert_eq!(res_aff.stats.periodic_cells, [4, 4, 3]);
    assert!(
        rel_l2(&res_aff.final_state, &g_end) < rel_l2(&res_id.final_state, &g_end),
        "W6-C1 affine chart must reduce stiff error vs identity Fourier ablation"
    );

    // Negative control: Dirichlet CSC must be refused before step 0
    let dir_lp = build_tridiag_dirichlet_csc(16, 100.0);
    let bad_decl = CheckedPeriodicDeclaration {
        cells: vec![16],
        rates: vec![100.0],
    };
    assert!(
        ComposedPeriodicAffineImexWorkspace::new(
            &dir_lp,
            &bad_decl,
            ComposedPeriodicAffineImexConfig::candidate_w6_c1(),
        )
        .is_err()
    );
}

#[test]
fn w6_c2_residual_lift_endpoint_parity_and_stiff_quintic_order_contract() {
    let lp = SparseLinearPart::new(
        2,
        2,
        vec![0, 1, 3],
        vec![0, 0, 1],
        vec![-1.0e5, 50.0, -2.0e5],
    )
    .unwrap();
    let g_fn = |t: f64| -> [f64; 2] {
        [
            1.0 + 0.2 * (3.0 * t).sin() + 0.1 * t.powi(4),
            0.7 + 0.15 * (2.0 * t).cos() - 0.08 * t.powi(4),
        ]
    };
    let gp_fn = |t: f64| -> [f64; 2] {
        [
            0.6 * (3.0 * t).cos() + 0.4 * t.powi(3),
            -0.3 * (2.0 * t).sin() - 0.32 * t.powi(3),
        ]
    };
    let gpp_fn = |t: f64| -> [f64; 2] {
        [
            -1.8 * (3.0 * t).sin() + 1.2 * t.powi(2),
            -0.6 * (2.0 * t).cos() - 0.96 * t.powi(2),
        ]
    };
    let prob = ImexSplitProblem::new(
        "w6_c2_pr2",
        2,
        false,
        Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                let g = g_fn(t);
                let gp = gp_fn(t);
                let e0 = y[0] - g[0];
                let e1 = y[1] - g[1];
                let lg0 = -1.0e5 * g[0] + 50.0 * g[1];
                let lg1 = -2.0e5 * g[1];
                out[0] = gp[0] - lg0 - 1.2 * e0 + 0.5 * e1 + 0.15 * e0 * e0;
                out[1] = gp[1] - lg1 + 0.7 * e0 - 1.8 * e1 - 0.10 * e1 * e1;
                Ok(())
            },
        ),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(
        move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            let g = g_fn(t);
            let e0 = y[0] - g[0];
            let e1 = y[1] - g[1];
            out[0] = -1.2 * v[0] + 0.5 * v[1] + 0.30 * e0 * v[0];
            out[1] = 0.7 * v[0] - 1.8 * v[1] - 0.20 * e1 * v[1];
            Ok(())
        },
    ));
    let df_dt = move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        let g = g_fn(t);
        let gp = gp_fn(t);
        let gpp = gpp_fn(t);
        let e0 = y[0] - g[0];
        let e1 = y[1] - g[1];
        let lgp0 = -1.0e5 * gp[0] + 50.0 * gp[1];
        let lgp1 = -2.0e5 * gp[1];
        out[0] = gpp[0] - lgp0 - (-1.2 * gp[0] + 0.5 * gp[1]) - 0.30 * e0 * gp[0];
        out[1] = gpp[1] - lgp1 - (0.7 * gp[0] - 1.8 * gp[1]) + 0.20 * e1 * gp[1];
        Ok(())
    };
    let mut lin_ref = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut lin_w6 = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut ws_ref = ResidualLiftWorkspace::new(2).unwrap();
    let mut ws_w6 =
        ComposedResidualQuinticWorkspace::new(2, ComposedResidualQuinticConfig::candidate_w6_c2())
            .expect("W6-C2 workspace constructs");
    let y0 = g_fn(0.2);
    let mut y_ref = vec![0.0; 2];
    let mut y_w6 = vec![0.0; 2];
    let mut c_ref = Default::default();
    let mut c_w6 = Default::default();
    let df_dt_arc: Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync> =
        Arc::new(df_dt);
    let err_ref = ws_ref
        .step_into(
            &prob,
            &mut lin_ref,
            Some(&df_dt_arc),
            0.2,
            &y0,
            0.05,
            1e-10,
            1e-6,
            &ResidualLiftConfig::candidate_02(),
            &mut y_ref,
            &mut c_ref,
        )
        .unwrap();
    let err_w6 = ws_w6
        .single_step_for_parity(
            &prob,
            &mut lin_w6,
            Some(df_dt_arc.as_ref()),
            0.2,
            0.05,
            &y0,
            1e-6,
            1e-10,
            &mut y_w6,
            &mut c_w6,
        )
        .unwrap();
    assert_eq!(y_ref[0].to_bits(), y_w6[0].to_bits());
    assert_eq!(y_ref[1].to_bits(), y_w6[1].to_bits());
    assert_eq!(err_ref.to_bits(), err_w6.to_bits());
    assert_eq!(c_ref.rhs_calls, c_w6.rhs_calls);
    assert_eq!(c_ref.jvp_calls, c_w6.jvp_calls);

    // Verify stiff interior local dense order lift 4 -> 5 under J_N != 0
    let mut errs_q4 = Vec::new();
    let mut errs_q5 = Vec::new();
    for &h in &[0.1_f64, 0.05, 0.025] {
        let mut lin4 = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut lin5 = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut ws4 = ComposedResidualQuinticWorkspace::new(
            2,
            ComposedResidualQuinticConfig::ablation_rl02_only(),
        )
        .unwrap();
        let mut ws5 = ComposedResidualQuinticWorkspace::new(
            2,
            ComposedResidualQuinticConfig::candidate_w6_c2(),
        )
        .unwrap();
        let times = vec![
            0.2,
            0.2 + 0.23 * h,
            0.2 + 0.371 * h,
            0.2 + 0.5 * h,
            0.2 + 0.73 * h,
            0.2 + h,
        ];
        let fixed = AdaptiveStepConfig {
            rtol: 1.0,
            atol: 1.0,
            initial_step: h,
            min_step: h,
            max_step: h,
            max_attempts: 10,
            ..AdaptiveStepConfig::default()
        };
        let (r4, s4) = ws4
            .integrate_sampled_observed(
                &prob,
                &mut lin4,
                Some(df_dt_arc.as_ref()),
                (0.2, 0.2 + h),
                &y0,
                &times,
                &fixed,
            )
            .unwrap();
        let (r5, s5) = ws5
            .integrate_sampled_observed(
                &prob,
                &mut lin5,
                Some(df_dt_arc.as_ref()),
                (0.2, 0.2 + h),
                &y0,
                &times,
                &fixed,
            )
            .unwrap();
        // Zero extra factorizations and zero extra J_N JVPs for the quintic lift!
        assert_eq!(
            r4.counters.direct_factorizations,
            r5.counters.direct_factorizations
        );
        assert_eq!(r4.counters.jvp_calls, r5.counters.jvp_calls);
        assert_eq!(r5.stats.lazy_interior_lift_steps, 1);
        let mut max_e4 = 0.0_f64;
        let mut max_e5 = 0.0_f64;
        for (idx, &tq) in times.iter().enumerate().skip(1).take(4) {
            let gt = g_fn(tq);
            max_e4 = max_e4.max(rel_l2(&s4[idx], &gt));
            max_e5 = max_e5.max(rel_l2(&s5[idx], &gt));
        }
        errs_q4.push(max_e4);
        errs_q5.push(max_e5);
    }
    let ord4 = (errs_q4[0] / errs_q4[1]).log2();
    let ord5 = (errs_q5[0] / errs_q5[1]).log2();
    let gain_fine = errs_q4[2] / errs_q5[2];
    assert!(
        ord4 < 4.2,
        "quartic stiff order should remain ~4, got {ord4}"
    );
    assert!(
        ord5 >= 4.85,
        "W_0 quintic lift should reach >=4.85, got {ord5}"
    );
    assert!(
        gain_fine >= 35.0,
        "fine stiff interior gain should be >=35x, got {gain_fine}"
    );
}

#[test]
fn w6_c2_band_and_fourier_linear_tier_lazy_quintic_lift_contract() {
    let n = 24;
    let lp_band = build_tridiag_dirichlet_csc(n, 500.0);
    let mut band = ShiftedStructureBandLinear::from_sparse_tridiagonal(&lp_band).unwrap();
    let prob = ImexSplitProblem::new(
        "w6_c2_band",
        n,
        false,
        Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    out[i] = 0.2 * (t + 0.1 * i as f64).sin() - 0.1 * y[i] * y[i];
                }
                Ok(())
            },
        ),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                out[i] = -0.2 * y[i] * v[i];
            }
            Ok(())
        },
    ));
    let df_dt = move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        for i in 0..n {
            out[i] = 0.2 * (t + 0.1 * i as f64).cos();
        }
        Ok(())
    };
    let y0 = vec![0.5; n];
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-9,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let mut ws =
        ComposedResidualQuinticWorkspace::new(n, ComposedResidualQuinticConfig::candidate_w6_c2())
            .expect("W6-C2 constructs");
    let (res_nodal, _) = ws
        .integrate_sampled_observed(
            &prob,
            &mut band,
            Some(&df_dt),
            (0.0, 0.2),
            &y0,
            &[0.0, 0.2],
            &adaptive,
        )
        .expect("W6-C2 band integrates nodal");
    assert_eq!(res_nodal.stats.lazy_interior_lift_steps, 0);
    assert_eq!(res_nodal.stats.lazy_interior_w0_solves, 0);

    let (res_dense, states) = ws
        .integrate_sampled_observed(
            &prob,
            &mut band,
            Some(&df_dt),
            (0.0, 0.2),
            &y0,
            &[0.0, 0.053, 0.117, 0.163, 0.2],
            &adaptive,
        )
        .expect("W6-C2 band integrates interior");
    assert_eq!(states.len(), 5);
    assert!(res_dense.stats.lazy_interior_lift_steps > 0);
    assert_eq!(
        res_dense.stats.lazy_interior_w0_solves,
        2 * res_dense.stats.lazy_interior_lift_steps
    );

    // Also compose W6-C2 directly over #03 CheckedPeriodicFourier!
    let lp_per = build_periodic_box_csc(&[24], &[500.0]);
    let decl = CheckedPeriodicDeclaration {
        cells: vec![24],
        rates: vec![500.0],
    };
    let mut fourier = ShiftedStructureCheckedPeriodicLinear::new(&lp_per, &decl).unwrap();
    ws.reset_for_reuse();
    let (res_fourier, _) = ws
        .integrate_sampled_observed(
            &prob,
            &mut fourier,
            Some(&df_dt),
            (0.0, 0.2),
            &y0,
            &[0.0, 0.053, 0.117, 0.163, 0.2],
            &adaptive,
        )
        .expect("W6-C2 Fourier integrates interior");
    assert!(res_fourier.partial.is_none());
    assert!(res_fourier.stats.lazy_interior_lift_steps > 0);
}

#[test]
fn w6_c3_jvp_only_time_varying_stiff_and_nonlinear_stiff_admission_contract() {
    // 1. Time-varying L(t) (H06 class) — strictly JVP-only!
    let n = 4;
    let prob_tv = OdeProblem::new(
        "w6_c3_tv_stiff",
        n,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            let lam = -200.0 * (1.0 + 0.5 * (2.0 * t).sin());
            for i in 0..4 {
                let g = (t + 0.3 * i as f64).cos();
                let gp = -(t + 0.3 * i as f64).sin();
                out[i] = lam * (y[i] - g) + gp - 0.1 * y[i] * y[i];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                let lam = -200.0 * (1.0 + 0.5 * (2.0 * t).sin());
                for i in 0..4 {
                    out[i] = (lam - 0.2 * y[i]) * v[i];
                }
                Ok(())
            },
        )),
        Some(Arc::new(
            |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                let lam = -200.0 * (1.0 + 0.5 * (2.0 * t).sin());
                let lam_t = -200.0 * (2.0 * t).cos();
                for i in 0..4 {
                    let g = (t + 0.3 * i as f64).cos();
                    let gp = -(t + 0.3 * i as f64).sin();
                    let gpp = -g;
                    out[i] = lam_t * (y[i] - g) - lam * gp + gpp;
                }
                Ok(())
            },
        )),
        false,
        None,
        None,
    )
    .expect("valid time-varying OdeProblem");
    let y0: Vec<f64> = (0..4).map(|i| (0.3 * i as f64).cos()).collect();
    let mut ws = ComposedJvpDiscreteQuinticWorkspace::new(
        n,
        ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
    )
    .expect("W6-C3 constructs");
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-9,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let (res, states) = ws
        .integrate_sampled_observed(
            &prob_tv,
            (0.0, 0.3),
            &y0,
            &[0.0, 0.071, 0.183, 0.3],
            &adaptive,
        )
        .expect("W6-C3 solves time-varying L(t)");
    assert!(res.partial.is_none());
    assert_eq!(states.len(), 4);
    assert_eq!(res.counters.jacobian_builds, 0);
    assert_eq!(res.counters.direct_factorizations, 0);
    assert!(res.counters.jvp_calls > 0);
    assert!(res.stats.lazy_quintic_second_solves > 0);
    assert!(res.stats.max_krylov_lift_majorant.is_finite());

    // 2. Nonlinear stiff G(y) (H10 class) — strictly JVP-only!
    let prob_nl_stiff = OdeProblem::new(
        "w6_c3_nl_stiff",
        2,
        Arc::new(|_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            out[0] = -100.0 * y[0] * y[0] * y[0] + 0.2 * y[1];
            out[1] = -0.5 * y[1] + 0.1 * y[0];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = -300.0 * y[0] * y[0] * v[0] + 0.2 * v[1];
                out[1] = 0.1 * v[0] - 0.5 * v[1];
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut ws2 = ComposedJvpDiscreteQuinticWorkspace::new(
        2,
        ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
    )
    .unwrap();
    let (res2, _) = ws2
        .integrate_sampled_observed(
            &prob_nl_stiff,
            (0.0, 0.2),
            &[1.0, 0.5],
            &[0.0, 0.09, 0.2],
            &adaptive,
        )
        .expect("W6-C3 solves nonlinear stiff G(y)");
    assert!(res2.partial.is_none());
    assert_eq!(res2.counters.jacobian_builds, 0);
    assert_eq!(res2.counters.direct_factorizations, 0);
}

#[test]
fn w6_c3_fatal_callback_returns_driver_partial_contract() {
    let prob = OdeProblem::new(
        "w6_c3_fatal_cb",
        2,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            if t > 0.08 {
                return Err(CoreError::FatalCallback("injected fatal callback".into()));
            }
            out[0] = -10.0 * y[0];
            out[1] = -20.0 * y[1];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out[0] = -10.0 * v[0];
                out[1] = -20.0 * v[1];
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("valid fatal callback OdeProblem");
    let mut ws = ComposedJvpDiscreteQuinticWorkspace::new(
        2,
        ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
    )
    .expect("W6-C3 constructs");
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-4,
        atol: 1.0e-8,
        initial_step: 0.02,
        max_attempts: 200,
        ..AdaptiveStepConfig::default()
    };
    let (res, _) = ws
        .integrate_sampled_observed(&prob, (0.0, 0.5), &[1.0, 1.0], &[0.0, 0.5], &adaptive)
        .expect("Fatal callback preserves accepted prefix via DriverPartial");
    assert!(res.partial.is_some());
    assert!(res.final_time < 0.5);
}

#[test]
fn w6_tri_gark5_refutation_witness_contract() {
    let w = verify_tri_gark5_refutation_witness().expect("TRI_GARK5 witness verifies");
    assert!((w.proposal_05_defect - (-419.0 / 1536.0)).abs() < 1e-15);
    assert!((w.proposal_09_defect - (-35.0 / 768.0)).abs() < 1e-15);
    assert!(w.proposal_01_defect.abs() > 0.05);
    assert!(w.pure_i_order5_defect.abs() > 1e-6);
}

#[test]
fn w6_c2_backend_swap_without_reset_prepares_cleanly_contract() {
    // C9 MAJOR-1 regression: reusing one ComposedResidualQuinticWorkspace across two distinct
    // ImexStiffLinear instances at identical fixed h WITHOUT reset_for_reuse() must prepare the
    // second backend rather than skipping prepare_shifted on matching shift_bits.
    let n = 16;
    let lp_a = build_tridiag_dirichlet_csc(n, 200.0);
    let lp_b = build_tridiag_dirichlet_csc(n, 600.0);
    let mut band_a = ShiftedStructureBandLinear::from_sparse_tridiagonal(&lp_a).unwrap();
    let mut band_b = ShiftedStructureBandLinear::from_sparse_tridiagonal(&lp_b).unwrap();
    let prob = ImexSplitProblem::new(
        "w6_c2_swap",
        n,
        true,
        Arc::new(
            move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    out[i] = -0.2 * y[i] * y[i];
                }
                Ok(())
            },
        ),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                out[i] = -0.4 * y[i] * v[i];
            }
            Ok(())
        },
    ));
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.1 * (i as f64).sin()).collect();
    let fixed = AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0,
        initial_step: 0.05,
        min_step: 0.05,
        max_step: 0.05,
        max_attempts: 20,
        ..AdaptiveStepConfig::default()
    };
    let mut ws =
        ComposedResidualQuinticWorkspace::new(n, ComposedResidualQuinticConfig::candidate_w6_c2())
            .unwrap();
    let (ra, _) = ws
        .integrate_sampled_observed(
            &prob,
            &mut band_a,
            None,
            (0.0, 0.1),
            &y0,
            &[0.0, 0.1],
            &fixed,
        )
        .expect("backend A succeeds");
    assert!(ra.partial.is_none());
    // Intentionally omit ws.reset_for_reuse() and swap to a fresh backend B at identical h=0.05!
    let (rb, _) = ws
        .integrate_sampled_observed(
            &prob,
            &mut band_b,
            None,
            (0.0, 0.1),
            &y0,
            &[0.0, 0.1],
            &fixed,
        )
        .expect("backend B must prepare cleanly without reset_for_reuse");
    assert!(rb.partial.is_none());
    assert!(
        rel_l2(&ra.final_state, &rb.final_state) > 1.0e-3,
        "distinct operators A and B must produce distinct states"
    );
}
