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
