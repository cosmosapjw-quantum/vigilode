//! VG-2 & VG-3 mathematical, convergence, spatial/temporal separation, conservation,
//! outward-bound, refusal, rollback, and short-span contracts for VIGILODE-EVO-v1.0 wave04.
use std::f64::consts::{PI, TAU};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use rodas5p_core::{CoreError, CoreResult, SparseLuPath, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
    mol::{Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid, SphereLaplacian},
};
use vigilode::{
    ExponentialChirpChart, ExponentialCofactor,
    evo_wave04::{
        CausalChartConfig, CausalChartWorkspace, CheckedPeriodicDeclaration,
        ShiftedStructureCheckedPeriodicLinear, SourceLiftMode, SourceSpatial1dLinear,
        SourceSpatial1dWorkspace, SourceSpatialConfig, SourceSpatialGeometry,
        verify_spatial_temporal_separation,
    },
};

fn build_2x2_csc(l: [[f64; 2]; 2]) -> SparseLinearPart {
    SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![l[0][0], l[1][0], l[0][1], l[1][1]],
    )
    .unwrap()
}

fn mat2_mv(m: [[f64; 2]; 2], x: &[f64]) -> [f64; 2] {
    [
        m[0][0] * x[0] + m[0][1] * x[1],
        m[1][0] * x[0] + m[1][1] * x[1],
    ]
}

fn build_noncommuting_pr(l: [[f64; 2]; 2]) -> (SparseLinearPart, ImexSplitProblem, Vec<f64>) {
    let a = [[-1.0, 0.4], [0.7, -2.0]];
    let q = [0.1, -0.08];
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let lp = build_2x2_csc(l);
    let rhs_n = Arc::new(move |t: f64, y: &[f64], o: &mut [f64]| -> CoreResult<()> {
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let lg = mat2_mv(l, &gt);
        let e = [y[0] - gt[0], y[1] - gt[1]];
        let ae = mat2_mv(a, &e);
        for i in 0..2 {
            o[i] = gd[i] - lg[i] + ae[i] + q[i] * e[i] * e[i];
        }
        Ok(())
    });
    let prob = ImexSplitProblem::new("pr-2x2", 2, false, rhs_n).unwrap();
    let y0 = g_fn(0.0).to_vec();
    (lp, prob, y0)
}

fn build_periodic_1d_csc(n: usize, rate: f64) -> SparseLinearPart {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for col in 0..n {
        let prev = (col + n - 1) % n;
        let next = (col + 1) % n;
        let mut entries = vec![(prev, rate), (col, -2.0 * rate), (next, rate)];
        entries.sort_by_key(|e| e.0);
        let mut merged: Vec<(usize, f64)> = Vec::with_capacity(3);
        for (r, v) in entries {
            if let Some(last) = merged.last_mut()
                && last.0 == r
            {
                last.1 += v;
            } else {
                merged.push((r, v));
            }
        }
        for (r, v) in merged {
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap()
}

fn csc_from_mol(op: &dyn MolOperator) -> SparseLinearPart {
    let pat = op.structure().pattern();
    let n = pat.dimension();
    let u = vec![0.0; n];
    let mut vals = vec![0.0; pat.nnz()];
    op.jacobian_values_into(0.0, &u, &mut vals).unwrap();
    SparseLinearPart::new(n, n, pat.col_ptr().to_vec(), pat.row_idx().to_vec(), vals).unwrap()
}

fn max_l2_err(states: &[Vec<f64>], times: &[f64]) -> f64 {
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    states
        .iter()
        .zip(times)
        .map(|(y, &t)| {
            let gt = g_fn(t);
            (y[0] - gt[0]).hypot(y[1] - gt[1])
        })
        .fold(0.0_f64, f64::max)
}

#[test]
fn vg2_nonstiff_order4_main_and_dense_for_sp03_and_cc11() {
    let l = [[-4.0, 1.0], [0.4, -6.0]];
    let (lp, prob, y0) = build_noncommuting_pr(l);
    let tf = 0.5;
    let times: Vec<f64> = (0..=10).map(|k| tf * k as f64 / 10.0).collect();
    let sched = OutputSchedule::new(times.clone()).unwrap();

    let mut sp_errs = Vec::new();
    let mut cc_errs = Vec::new();
    for &m in &[16usize, 32, 64] {
        let h = tf / m as f64;
        let adaptive = AdaptiveStepConfig {
            rtol: 1.0,
            atol: 1.0,
            initial_step: h,
            min_step: h,
            max_step: h,
            max_attempts: 4096,
            ..Default::default()
        };
        let mut lin_sp = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
        let mut ws_sp = SourceSpatial1dWorkspace::new(2).unwrap();
        let res_sp = ws_sp
            .integrate_sampled_observed(
                &prob,
                &mut lin_sp,
                (0.0, tf),
                &y0,
                &adaptive,
                &SourceSpatialConfig::candidate_03_1d_affine_phi(),
                &sched,
            )
            .unwrap();
        assert!(res_sp.observed.success);
        sp_errs.push(max_l2_err(&res_sp.observed.y, &times));

        let mut lin_cc = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
        let mut ws_cc = CausalChartWorkspace::new(2).unwrap();
        let res_cc = ws_cc
            .integrate_sampled_observed(
                &prob,
                &mut lin_cc,
                (0.0, tf),
                &y0,
                &adaptive,
                &CausalChartConfig::candidate_11_retrospective_deg3(),
                &sched,
            )
            .unwrap();
        assert!(res_cc.observed.success);
        assert!(res_cc.stats.retrospective_passes > 0);
        assert!(res_cc.stats.max_physical_reconstruction_roundoff_bound > 0.0);
        assert!(res_cc.stats.max_physical_reconstruction_roundoff_bound < 1e-12);
        cc_errs.push(max_l2_err(&res_cc.observed.y, &times));
    }
    let sp_order = (sp_errs[1] / sp_errs[2]).log2();
    let cc_order = (cc_errs[1] / cc_errs[2]).log2();
    assert!(sp_order >= 3.85, "SP-03 nonstiff order {sp_order} < 3.85");
    assert!(cc_order >= 3.85, "CC-11 nonstiff order {cc_order} < 3.85");
}

#[test]
fn vg2_stiff_prothero_robinson_improvement_sp03_and_cc11() {
    let l = [[-4000.0, 200.0], [0.0, -16000.0]];
    let (lp, prob, y0) = build_noncommuting_pr(l);
    let tf = 0.5;
    let times: Vec<f64> = (0..=10).map(|k| tf * k as f64 / 10.0).collect();
    let sched = OutputSchedule::new(times.clone()).unwrap();
    let h = tf / 64.0;
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0,
        initial_step: h,
        min_step: h,
        max_step: h,
        max_attempts: 4096,
        ..Default::default()
    };

    let mut lin_sp_seed = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
    let mut ws_sp = SourceSpatial1dWorkspace::new(2).unwrap();
    let r_sp_seed = ws_sp
        .integrate_sampled_observed(
            &prob,
            &mut lin_sp_seed,
            (0.0, tf),
            &y0,
            &adaptive,
            &SourceSpatialConfig::seed_1d_native(),
            &sched,
        )
        .unwrap();
    let mut lin_sp03 = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
    let r_sp03 = ws_sp
        .integrate_sampled_observed(
            &prob,
            &mut lin_sp03,
            (0.0, tf),
            &y0,
            &adaptive,
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &sched,
        )
        .unwrap();

    let sp_seed_err = max_l2_err(&r_sp_seed.observed.y, &times);
    let sp03_err = max_l2_err(&r_sp03.observed.y, &times);
    assert!(
        sp_seed_err / sp03_err > 15.0,
        "expected SP-03 stiff gain > 15x, got seed={sp_seed_err:.3e} sp03={sp03_err:.3e}"
    );

    let mut lin_cc_seed = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut ws_cc = CausalChartWorkspace::new(2).unwrap();
    let r_cc_seed = ws_cc
        .integrate_sampled_observed(
            &prob,
            &mut lin_cc_seed,
            (0.0, tf),
            &y0,
            &adaptive,
            &CausalChartConfig::seed_identity_deg3(),
            &sched,
        )
        .unwrap();
    let mut lin_cc11 = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let r_cc11 = ws_cc
        .integrate_sampled_observed(
            &prob,
            &mut lin_cc11,
            (0.0, tf),
            &y0,
            &adaptive,
            &CausalChartConfig::candidate_11_retrospective_deg3(),
            &sched,
        )
        .unwrap();
    let cc_seed_err = max_l2_err(&r_cc_seed.observed.y, &times);
    let cc11_err = max_l2_err(&r_cc11.observed.y, &times);
    assert!(
        cc_seed_err / cc11_err > 5.0,
        "expected CC-11 stiff gain > 5x, got seed={cc_seed_err:.3e} cc11={cc11_err:.3e}"
    );
    // Single LU factorization per step (fixed h -> 1 factorization total!)
    assert_eq!(
        r_cc11.observed.counters.direct_factorizations,
        r_cc_seed.observed.counters.direct_factorizations
    );
}

#[test]
fn vg2_vg3_ss04_checked_periodic_matches_ss_seed_and_refuses_invalid() {
    let n = 64usize;
    let rate = 0.05 * (n * n) as f64;
    let lp = build_periodic_1d_csc(n, rate);
    let decl = CheckedPeriodicDeclaration {
        cells: vec![n],
        rates: vec![rate],
    };
    let mut ss04 = ShiftedStructureCheckedPeriodicLinear::new(&lp, &decl).unwrap();
    let mut ss_seed = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.5 + 0.3 * (TAU * i as f64 / n as f64).sin())
        .collect();
    let prob = ImexSplitProblem::new(
        "periodic-1d-rd",
        n,
        true,
        Arc::new(|_t, y, out| {
            for (d, &v) in out.iter_mut().zip(y) {
                *d = v * (1.0 - v);
            }
            Ok(())
        }),
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1e-3,
        max_attempts: 4000,
        ..Default::default()
    };
    let times = vec![0.0, 0.05, 0.1, 0.15, 0.2];
    let sched = OutputSchedule::new(times).unwrap();
    let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
    let cfg = ImexRosenbrockConfig::default();
    let (r04, _) = ws
        .integrate_sampled_dense_observed(
            &prob,
            &mut ss04,
            (0.0, 0.2),
            &y0,
            &adaptive,
            &sched,
            &cfg,
        )
        .unwrap();
    let (rseed, _) = ws
        .integrate_sampled_dense_observed(
            &prob,
            &mut ss_seed,
            (0.0, 0.2),
            &y0,
            &adaptive,
            &sched,
            &cfg,
        )
        .unwrap();
    assert!(r04.observed.success && rseed.observed.success);
    let max_diff = r04
        .observed
        .y
        .iter()
        .zip(&rseed.observed.y)
        .flat_map(|(a, b)| a.iter().zip(b).map(|(x, y)| (x - y).abs()))
        .fold(0.0_f64, f64::max);
    assert!(max_diff < 1e-11, "SS-04 vs SS-seed mismatch {max_diff:.3e}");

    // Negative control 1: 1-ULP diagonal perturbation MUST be refused
    let mut bad_lp = lp.clone();
    let diag0 = bad_lp.row_idx[bad_lp.col_ptr[0]..bad_lp.col_ptr[1]]
        .binary_search(&0)
        .unwrap();
    bad_lp.values[bad_lp.col_ptr[0] + diag0] = bad_lp.values[bad_lp.col_ptr[0] + diag0].next_up();
    assert!(ShiftedStructureCheckedPeriodicLinear::new(&bad_lp, &decl).is_err());

    // Negative control 2: SphereLaplacian CSC MUST NEVER be admitted to periodic Fourier
    let sphere = SphereLaplacian::new(SphereGrid::new(8, 16, 1.0).unwrap(), 0.05).unwrap();
    let sphere_lp = csc_from_mol(&sphere);
    let sphere_decl = CheckedPeriodicDeclaration {
        cells: vec![16, 8],
        rates: vec![1.0, 1.0],
    };
    assert!(ShiftedStructureCheckedPeriodicLinear::new(&sphere_lp, &sphere_decl).is_err());

    // Negative control 3: Open-boundary Dirichlet 1D Laplacian MUST be refused by SS-04
    let dir1d = CartesianLaplacian::line(16, 1.0, 0.05, Boundary::DirichletZero).unwrap();
    let dir_lp = csc_from_mol(&dir1d);
    let dir_decl = CheckedPeriodicDeclaration {
        cells: vec![16],
        rates: vec![0.05 * 256.0],
    };
    assert!(ShiftedStructureCheckedPeriodicLinear::new(&dir_lp, &dir_decl).is_err());
}

#[test]
fn vg2_vg3_multi_geometry_spatial_temporal_separation_and_conservation() {
    let rep = verify_spatial_temporal_separation().unwrap();
    assert!(
        rep.cartesian_1d_periodic_spatial_order >= 1.95,
        "1D periodic spatial order {}",
        rep.cartesian_1d_periodic_spatial_order
    );
    assert!(
        rep.cartesian_1d_neumann_spatial_order >= 1.95,
        "1D Neumann spatial order {}",
        rep.cartesian_1d_neumann_spatial_order
    );
    assert!(
        rep.cartesian_1d_dirichlet_spatial_order >= 1.95,
        "1D Dirichlet spatial order {}",
        rep.cartesian_1d_dirichlet_spatial_order
    );
    assert!(
        rep.cartesian_2d_spatial_order >= 1.95,
        "2D spatial order {}",
        rep.cartesian_2d_spatial_order
    );
    assert!(
        rep.cartesian_3d_spatial_order >= 1.95,
        "3D spatial order {}",
        rep.cartesian_3d_spatial_order
    );
    assert!(
        rep.cartesian_1d_fixed_grid_temporal_order >= 3.85,
        "1D fixed-grid temporal order {}",
        rep.cartesian_1d_fixed_grid_temporal_order
    );
    assert!(
        (0.85..=1.15).contains(&rep.sphere_y11_pole_ring_order),
        "Sphere Y11 pole ring order {}",
        rep.sphere_y11_pole_ring_order
    );
    assert!(
        rep.sphere_y11_interior_band_order >= 1.90,
        "Sphere Y11 interior order {}",
        rep.sphere_y11_interior_band_order
    );
    assert!(
        rep.max_conservation_drift < 1e-12,
        "conservation drift {}",
        rep.max_conservation_drift
    );
}

#[test]
fn vg3_domain_refusals_rollback_short_span_and_chart_carriers() {
    // Proposal #09 refusal: (Spherical, dimension=1) MUST be refused
    let bad_sphere_cfg = SourceSpatialConfig {
        geometry: SourceSpatialGeometry::Spherical,
        dimension: 1,
        source_lift: SourceLiftMode::Native,
    };
    assert!(bad_sphere_cfg.validate().is_err());

    // 2D Cartesian Laplacian MUST be refused by 1D line solver
    let rect = CartesianLaplacian::rectangle(
        [6, 6],
        [1.0, 1.0],
        [0.05, 0.05],
        [Boundary::Periodic, Boundary::Periodic],
    )
    .unwrap();
    let rect_lp = csc_from_mol(&rect);
    assert!(SourceSpatial1dLinear::from_checked_1d_csc(&rect_lp).is_err());

    // Short-span (0.0, 1e-14) < min_step MUST succeed without clamp panic (C9-W3-MAJOR-02 lesson)
    let l = [[-4.0, 1.0], [0.4, -6.0]];
    let (lp, prob, y0) = build_noncommuting_pr(l);
    let short_span = (0.0, 1e-14);
    let short_sched = OutputSchedule::new(vec![0.0, 1e-14]).unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1e-4,
        min_step: 1e-12,
        max_step: 1.0,
        max_attempts: 100,
        ..Default::default()
    };
    let mut lin_sp = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
    let mut ws_sp = SourceSpatial1dWorkspace::new(2).unwrap();
    let rs = ws_sp
        .integrate_sampled_observed(
            &prob,
            &mut lin_sp,
            short_span,
            &y0,
            &adaptive,
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &short_sched,
        )
        .unwrap();
    assert!(rs.observed.success);

    let mut lin_cc = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut ws_cc = CausalChartWorkspace::new(2).unwrap();
    let rc = ws_cc
        .integrate_sampled_observed(
            &prob,
            &mut lin_cc,
            short_span,
            &y0,
            &adaptive,
            &CausalChartConfig::candidate_11_retrospective_deg3(),
            &short_sched,
        )
        .unwrap();
    assert!(rc.observed.success);

    // Transactional rollback on injected Recoverable failure retains work counters and recovers cleanly
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_cb = calls.clone();
    let flakey_prob = ImexSplitProblem::new(
        "rollback-check",
        2,
        true,
        Arc::new(move |_t, y, out| {
            let k = calls_cb.fetch_add(1, Ordering::Relaxed);
            if k == 4 {
                return Err(CoreError::NonFinite("injected transient".into()));
            }
            out[0] = -0.5 * y[0];
            out[1] = -0.5 * y[1];
            Ok(())
        }),
    )
    .unwrap();
    let mut lin_rb = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
    let r_rb = ws_sp
        .integrate_sampled_observed(
            &flakey_prob,
            &mut lin_rb,
            (0.0, 0.1),
            &[1.0, 0.5],
            &AdaptiveStepConfig {
                rtol: 1e-6,
                atol: 1e-8,
                initial_step: 0.05,
                max_attempts: 200,
                ..Default::default()
            },
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &OutputSchedule::new(vec![0.0, 0.1]).unwrap(),
        )
        .unwrap();
    assert!(r_rb.observed.success);
    assert!(r_rb.rejected_steps >= 1);
    assert!(r_rb.observed.counters.rhs_calls >= calls.load(Ordering::Relaxed) as u64);

    // Pinned CAUSAL_CHART carrier modules: ExponentialCofactor & ExponentialChirpChart transport bounds
    let cof = ExponentialCofactor::new(0.0, 1.0, 100.0, 2.5).unwrap();
    let slow = cof.physical_slow(0.05, 1.2).unwrap();
    let expected = 1.2 + (2.5 / 100.0) * (1.0 - (-5.0_f64).exp());
    assert!((slow - expected).abs() < 1e-15);

    let chirp = ExponentialChirpChart::new(10.0, 0.2, 0.5, (0.0, 1.0)).unwrap();
    let phys = [0.8, -1.3];
    let rot = chirp.to_rotating(0.4, phys).unwrap();
    let back = chirp.to_physical(0.4, rot).unwrap();
    assert!((back[0] - phys[0]).abs() < 1e-14 && (back[1] - phys[1]).abs() < 1e-13);
    let lift = chirp.physical_error_bound(0.4, 1e-8).unwrap();
    assert!(lift >= 1e-8);

    // Verify 1D CartesianGrid NeumannZero & DirichletZero operators work with SourceSpatial1dLinear
    for bc in [
        Boundary::Periodic,
        Boundary::NeumannZero,
        Boundary::DirichletZero,
    ] {
        let grid = CartesianGrid::new(&[16], &[1.0], &[bc]).unwrap();
        let lap = CartesianLaplacian::new(grid, &[0.05]).unwrap();
        let clp = csc_from_mol(&lap);
        let mut lin = SourceSpatial1dLinear::from_checked_1d_csc(&clp).unwrap();
        assert_eq!(lin.is_periodic(), bc == Boundary::Periodic);
        let mut c = WorkCounters::default();
        lin.prepare_shifted(0.0, 0.01, &mut c).unwrap();
        let rhs: Vec<f64> = (0..16)
            .map(|i| (PI * (i as f64 + 0.5) / 16.0).sin())
            .collect();
        let mut u = vec![0.0; 16];
        lin.solve_shifted_into(&rhs, &mut u, 0.0, &mut c).unwrap();
        let mut lu = vec![0.0; 16];
        lin.apply_l(0.0, &u, &mut lu, &mut c).unwrap();
        let res = (0..16)
            .map(|i| (u[i] - 0.01 * lu[i] - rhs[i]).abs())
            .fold(0.0_f64, f64::max);
        assert!(res < 1e-12, "1D line solve residual {res:.3e} for {bc:?}");
    }
}

#[test]
fn c9_regression_major_and_minor_hardening() {
    // C9-W4-MAJOR-01: Short-span rejection must break cleanly in 1 attempt instead of spinning to max_attempts
    let l = [[-4.0, 1.0], [0.4, -6.0]];
    let (lp, _prob, y0) = build_noncommuting_pr(l);
    let always_nf = ImexSplitProblem::new(
        "always-nf",
        2,
        false,
        Arc::new(|_t, _y, out| {
            out.fill(f64::NAN);
            Ok(())
        }),
    )
    .unwrap();
    let short_span = (0.0, 1e-14);
    let short_sched = OutputSchedule::new(vec![0.0, 1e-14]).unwrap();
    let short_adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1e-4,
        min_step: 1e-12,
        max_step: 1.0,
        max_attempts: 500,
        ..Default::default()
    };
    let mut lin_sp = SourceSpatial1dLinear::from_checked_1d_csc(&lp).unwrap();
    let mut ws_sp = SourceSpatial1dWorkspace::new(2).unwrap();
    let r_sp = ws_sp
        .integrate_sampled_observed(
            &always_nf,
            &mut lin_sp,
            short_span,
            &y0,
            &short_adaptive,
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &short_sched,
        )
        .unwrap();
    assert!(!r_sp.observed.success);
    assert_eq!(r_sp.attempts, 1, "short-span rejection must not spin");
    assert_eq!(r_sp.rejected_steps, 1);
    assert_eq!(r_sp.observed.counters.nonfinite_step_failures, 1);

    let mut lin_cc = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut ws_cc = CausalChartWorkspace::new(2).unwrap();
    let r_cc = ws_cc
        .integrate_sampled_observed(
            &always_nf,
            &mut lin_cc,
            short_span,
            &y0,
            &short_adaptive,
            &CausalChartConfig::candidate_11_retrospective_deg3(),
            &short_sched,
        )
        .unwrap();
    assert!(!r_cc.observed.success);
    assert_eq!(r_cc.attempts, 1, "CC-11 short-span rejection must not spin");
    assert_eq!(r_cc.observed.counters.nonfinite_step_failures, 1);
    // C9-W4-MINOR-03: Pass 0 failed before Pass 1 ran -> chart_rollbacks == 0 <= retrospective_passes
    assert_eq!(r_cc.stats.retrospective_passes, 0);
    assert_eq!(r_cc.stats.chart_rollbacks, 0);

    // C9-W4-MAJOR-02: Zero clock progress at large epoch (t + h == t) breaks cleanly without silent corruption
    let (_, prob, y0_pr) = build_noncommuting_pr(l);
    let large_t0 = 1.0e8_f64;
    let large_adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1.0e-10,
        min_step: 1.0e-12,
        max_step: 1.0,
        max_attempts: 50,
        ..Default::default()
    };
    let large_sched = OutputSchedule::new(vec![large_t0, large_t0 + 1.0]).unwrap();
    let r_large_sp = ws_sp
        .integrate_sampled_observed(
            &prob,
            &mut lin_sp,
            (large_t0, large_t0 + 1.0),
            &y0_pr,
            &large_adaptive,
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &large_sched,
        )
        .unwrap();
    assert_eq!(
        r_large_sp.attempts, 0,
        "zero clock progress must exit before stepping"
    );
    assert!(!r_large_sp.observed.success);
    let r_large_cc = ws_cc
        .integrate_sampled_observed(
            &prob,
            &mut lin_cc,
            (large_t0, large_t0 + 1.0),
            &y0_pr,
            &large_adaptive,
            &CausalChartConfig::candidate_11_retrospective_deg3(),
            &large_sched,
        )
        .unwrap();
    assert_eq!(
        r_large_cc.attempts, 0,
        "CC-11 zero clock progress must exit before stepping"
    );
    assert!(!r_large_cc.observed.success);

    // C9-W4-MAJOR-03: Non-retryable InvalidInput / Dimension errors propagate immediately (not swallowed)
    let bad_contract_prob = ImexSplitProblem::new(
        "invalid-input-cb",
        2,
        false,
        Arc::new(|_t, _y, _out| Err(CoreError::InvalidInput("contract error".into()))),
    )
    .unwrap();
    let norm_sched = OutputSchedule::new(vec![0.0, 0.1]).unwrap();
    let norm_adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-8,
        initial_step: 1e-2,
        max_attempts: 100,
        ..Default::default()
    };
    assert!(matches!(
        ws_sp.integrate_sampled_observed(
            &bad_contract_prob,
            &mut lin_sp,
            (0.0, 0.1),
            &y0_pr,
            &norm_adaptive,
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &norm_sched,
        ),
        Err(CoreError::InvalidInput(_))
    ));
    assert!(matches!(
        ws_cc.integrate_sampled_observed(
            &bad_contract_prob,
            &mut lin_cc,
            (0.0, 0.1),
            &y0_pr,
            &norm_adaptive,
            &CausalChartConfig::candidate_11_retrospective_deg3(),
            &norm_sched,
        ),
        Err(CoreError::InvalidInput(_))
    ));

    // C9-W4-MAJOR-05: Skew-periodic 1D advection at r = sqrt(2) AND ultra-stiff SPD periodic diffusion at r = 1e15
    let n_skew = 8usize;
    let r_skew = std::f64::consts::SQRT_2;
    let mut col_ptr = vec![0usize; n_skew + 1];
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    for j in 0..n_skew {
        let mut entries = vec![
            ((j + n_skew - 1) % n_skew, -r_skew),
            ((j + 1) % n_skew, r_skew),
        ];
        entries.sort_by_key(|e| e.0);
        for (row, val) in entries {
            row_idx.push(row);
            values.push(val);
        }
        col_ptr[j + 1] = row_idx.len();
    }
    let skew_lp = SparseLinearPart::new(n_skew, n_skew, col_ptr, row_idx, values).unwrap();
    let mut skew_lin = SourceSpatial1dLinear::from_checked_1d_csc(&skew_lp).unwrap();
    let mut c_skew = WorkCounters::default();
    skew_lin.prepare_shifted(0.0, 1.0, &mut c_skew).unwrap();
    let rhs_skew: Vec<f64> = (0..n_skew).map(|i| (i as f64 + 1.0).sin()).collect();
    let mut u_skew = vec![0.0; n_skew];
    let mut lu_skew = vec![0.0; n_skew];
    skew_lin
        .solve_shifted_into(&rhs_skew, &mut u_skew, 0.0, &mut c_skew)
        .unwrap();
    skew_lin
        .apply_l(0.0, &u_skew, &mut lu_skew, &mut c_skew)
        .unwrap();
    let res_skew = (0..n_skew)
        .map(|i| (u_skew[i] - lu_skew[i] - rhs_skew[i]).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        res_skew < 1e-13,
        "skew-periodic advection residual {res_skew:.3e}"
    );

    for (rate_stiff, tol_val) in [(1.0e11_f64, 1e-3_f64), (1.0e15_f64, 0.25_f64)] {
        let n_stiff = 3usize;
        let mut col_ptr_s = vec![0usize; n_stiff + 1];
        let mut row_idx_s = Vec::new();
        let mut values_s = Vec::new();
        for j in 0..n_stiff {
            let mut entries = vec![
                ((j + n_stiff - 1) % n_stiff, rate_stiff),
                (j, -2.0 * rate_stiff),
                ((j + 1) % n_stiff, rate_stiff),
            ];
            entries.sort_by_key(|e| e.0);
            for (row, val) in entries {
                row_idx_s.push(row);
                values_s.push(val);
            }
            col_ptr_s[j + 1] = row_idx_s.len();
        }
        let stiff_lp =
            SparseLinearPart::new(n_stiff, n_stiff, col_ptr_s, row_idx_s, values_s).unwrap();
        let mut stiff_lin = SourceSpatial1dLinear::from_checked_1d_csc(&stiff_lp).unwrap();
        let mut c_stiff = WorkCounters::default();
        stiff_lin.prepare_shifted(0.0, 1.0, &mut c_stiff).unwrap();
        let rhs_stiff = [1.0, 2.0, 3.0];
        let mut u_stiff = [0.0; 3];
        let mut lu_stiff = [0.0; 3];
        stiff_lin
            .solve_shifted_into(&rhs_stiff, &mut u_stiff, 0.0, &mut c_stiff)
            .unwrap();
        stiff_lin
            .apply_l(0.0, &u_stiff, &mut lu_stiff, &mut c_stiff)
            .unwrap();
        assert!(u_stiff.iter().all(|v| v.is_finite()));
        let rel_res = (0..3)
            .map(|i| (u_stiff[i] - lu_stiff[i] - rhs_stiff[i]).abs())
            .fold(0.0_f64, f64::max)
            / (4.0 * rate_stiff * 3.0);
        assert!(
            rel_res < 1e-14,
            "ultra-stiff periodic backward residual {rel_res:.3e} at rate={rate_stiff:.1e}"
        );
        for &v in &u_stiff {
            assert!(
                (v - 2.0).abs() < tol_val,
                "ultra-stiff periodic solution {v} at rate={rate_stiff:.1e}"
            );
        }
    }

    // C9-W4-MINOR-02: non-empty requested_times not ending at tf must be rejected
    let mut out_bad = vec![vec![0.0; 2]; 2];
    let mut c_bad = WorkCounters::default();
    assert!(matches!(
        ws_sp.integrate_into_preallocated(
            &prob,
            &mut lin_sp,
            (0.0, 1.0),
            &y0_pr,
            &norm_adaptive,
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &[0.0, 0.5],
            &mut out_bad,
            &mut c_bad,
        ),
        Err(CoreError::InvalidInput(_))
    ));

    // C9-W4-MINOR-04: SS-04 must refuse solve_shifted_into after reset_numeric_state() and charge shift=0
    let grid16 = CartesianGrid::new(&[16], &[1.0], &[Boundary::Periodic]).unwrap();
    let lap16 = CartesianLaplacian::new(grid16, &[0.05]).unwrap();
    let lp16 = csc_from_mol(&lap16);
    let decl16 = CheckedPeriodicDeclaration {
        cells: vec![16],
        rates: vec![0.05 * 256.0],
    };
    let mut ss04 = ShiftedStructureCheckedPeriodicLinear::new(&lp16, &decl16).unwrap();
    let rhs16 = vec![1.0; 16];
    let mut u16 = vec![0.0; 16];
    let mut c_ss = WorkCounters::default();
    assert!(matches!(
        ss04.solve_shifted_into(&rhs16, &mut u16, 0.0, &mut c_ss),
        Err(CoreError::LinearSolve(_))
    ));
    ss04.prepare_shifted(0.0, 0.01, &mut c_ss).unwrap();
    ss04.solve_shifted_into(&rhs16, &mut u16, 0.0, &mut c_ss)
        .unwrap();
    ss04.reset_numeric_state();
    assert!(matches!(
        ss04.solve_shifted_into(&rhs16, &mut u16, 0.0, &mut c_ss),
        Err(CoreError::LinearSolve(_))
    ));
    let before_f = c_ss.direct_factorizations;
    ss04.prepare_shifted(0.0, 0.0, &mut c_ss).unwrap();
    assert_eq!(c_ss.direct_factorizations, before_f + 1);
    ss04.solve_shifted_into(&rhs16, &mut u16, 0.0, &mut c_ss)
        .unwrap();
}
