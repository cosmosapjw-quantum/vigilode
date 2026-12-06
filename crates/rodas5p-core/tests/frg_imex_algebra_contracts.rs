use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use rodas5p_core::frg_connection::{
    ChamberDecision, ChamberMarginCertificate, ConnectionError, GuardedModeWitness,
    certify_subspace_complement_norms, estimate_pencil_contraction_from_vectors,
};
use rodas5p_core::frg_imex_algebra::{
    ARK4_3_6L2SA_TABLEAU, allocate_transpose_stage_tolerances, verify_partitioned_imex_order4,
};

struct CountingAlloc;

thread_local! {
    static COUNT_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_ACTIVE.try_with(|active| {
            if active.get() {
                let _ = ALLOC_COUNT.try_with(|c| c.set(c.get().saturating_add(1)));
            }
        });
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn count_allocs<T>(f: impl FnOnce() -> T) -> (T, usize) {
    ALLOC_COUNT.with(|c| c.set(0));
    COUNT_ACTIVE.with(|a| a.set(true));
    let out = f();
    COUNT_ACTIVE.with(|a| a.set(false));
    (out, ALLOC_COUNT.with(Cell::get))
}

#[test]
fn vg1_vg2_ark4_3_6l2sa_certified_order4_l_stable_and_zero_alloc() {
    let (report_res, allocs) =
        count_allocs(|| verify_partitioned_imex_order4(&ARK4_3_6L2SA_TABLEAU));
    assert_eq!(allocs, 0, "FRG IMEX order verifier must allocate 0 times");
    let report = report_res.expect("ARK4(3)6L[2]SA must verify cleanly");
    assert!(
        report.passes_order4_l_stable(1.0e-12),
        "ARK4(3)6L[2]SA failed order4/L-stability check: {report:?}"
    );
    assert!(report.max_order4_tree_err < 1.0e-14);
    assert!(report.max_embedded_order3_err < 1.0e-14);
    assert!(report.max_tau_i2_err < 1.0e-14);
    assert!(report.stiff_error_tau2_contamination < 1.0e-14);
    assert!(report.r_inf_main_lo.abs().max(report.r_inf_main_hi.abs()) < 1.0e-13);
    assert!(
        (report.r_inf_embedded_lo + 0.15).abs() < 1.0e-12
            && (report.r_inf_embedded_hi + 0.15).abs() < 1.0e-12
    );
    assert!(report.max_dense_order3_err < 1.0e-13);
    assert!(report.max_dense_stiff_blowup_coeff < 1.0e-13);
    assert!(report.dense_r_inf_max_abs <= 1.0 + 1.0e-12);
}

#[test]
fn negative_control_perturbed_tableau_rejected() {
    let mut bad = ARK4_3_6L2SA_TABLEAU;
    bad.a_exp[3][2] += 1.0e-4;
    let rep = verify_partitioned_imex_order4(&bad).expect("finite bad tableau computes report");
    assert!(!rep.passes_order4_l_stable(1.0e-10));
    assert!(rep.max_order4_tree_err > 1.0e-6);

    let mut upper = ARK4_3_6L2SA_TABLEAU;
    upper.a_exp[0][1] = 0.1;
    assert!(verify_partitioned_imex_order4(&upper).is_err());

    let mut nan_tab = ARK4_3_6L2SA_TABLEAU;
    nan_tab.gamma = f64::NAN;
    assert!(verify_partitioned_imex_order4(&nan_tab).is_err());
}

#[test]
fn vg1_vg2_transpose_stage_budget_monotonic_and_zero_alloc() {
    let mut beta = [[0.0; 6]; 6];
    for (i, row) in beta.iter_mut().enumerate().skip(1) {
        for (j, slot) in row.iter_mut().enumerate().take(i) {
            *slot = ARK4_3_6L2SA_TABLEAU.a_imp[i][j].abs() + ARK4_3_6L2SA_TABLEAU.a_exp[i][j].abs();
        }
    }
    let mut b_err = [0.0; 6];
    for (i, slot) in b_err.iter_mut().enumerate() {
        *slot = ARK4_3_6L2SA_TABLEAU.b[i] - ARK4_3_6L2SA_TABLEAU.b_hat[i];
    }
    let cost = [1.0; 6];

    let (loose_res, allocs) = count_allocs(|| {
        allocate_transpose_stage_tolerances(
            &beta,
            &ARK4_3_6L2SA_TABLEAU.b,
            &b_err,
            1.5,
            &cost,
            1.0e-4,
            1.0e-15,
            1.0e-2,
        )
    });
    assert_eq!(
        allocs, 0,
        "transpose budget allocator must allocate 0 times"
    );
    let loose = loose_res.expect("valid loose budget");
    let tight = allocate_transpose_stage_tolerances(
        &beta,
        &ARK4_3_6L2SA_TABLEAU.b,
        &b_err,
        1.5,
        &cost,
        1.0e-8,
        1.0e-15,
        1.0e-2,
    )
    .expect("valid tight budget");

    for i in 0..6 {
        assert!(tight.eta[i] < loose.eta[i]);
        assert!(loose.omega[i] > 0.0);
    }
    assert!(loose.omega[0] > loose.omega[5]);
    assert!(loose.eta[0] < loose.eta[5]);

    let mut bad_beta = beta;
    bad_beta[1][1] = 0.5;
    assert!(
        allocate_transpose_stage_tolerances(
            &bad_beta,
            &ARK4_3_6L2SA_TABLEAU.b,
            &b_err,
            1.0,
            &cost,
            1.0e-6,
            1.0e-15,
            1.0e-2,
        )
        .is_err()
    );
    assert!(
        allocate_transpose_stage_tolerances(
            &beta,
            &ARK4_3_6L2SA_TABLEAU.b,
            &b_err,
            0.5,
            &cost,
            1.0e-6,
            1.0e-15,
            1.0e-2,
        )
        .is_err()
    );
}

#[test]
fn vg1_vg2_pencil_contraction_complement_and_chamber_margin_zero_alloc() {
    let n = 512;
    let probe: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.13).cos()).collect();
    let defect: Vec<f64> = probe.iter().map(|&v| 0.25 * v).collect();
    let wx: Vec<f64> = probe.iter().map(|&v| 0.9 * v).collect();
    let rem: Vec<f64> = probe.iter().map(|&v| 0.1 * v).collect();

    let (rep_res, allocs_p) =
        count_allocs(|| estimate_pencil_contraction_from_vectors(&probe, &defect));
    assert_eq!(allocs_p, 0, "pencil contraction must allocate 0 times");
    let rep = rep_res.expect("valid pencil vectors");
    assert!(rep.theta_lo <= 0.25 && 0.25 <= rep.theta_hi);
    assert!((rep.theta_hi - rep.theta_lo) < 1.0e-13);

    let (comp_res, allocs_c) =
        count_allocs(|| certify_subspace_complement_norms(&probe, &wx, &rem));
    assert_eq!(allocs_c, 0, "complement norm check must allocate 0 times");
    let comp = comp_res.expect("valid complement vectors");
    assert!(comp.complement_norm_hi >= 0.1 * comp.rhs_norm_lo);

    let (cert_fast, allocs_m) =
        count_allocs(|| ChamberMarginCertificate::classify(rep.theta_hi, 0.42, 0.05));
    assert_eq!(allocs_m, 0);
    assert_eq!(cert_fast.unwrap().decision, ChamberDecision::CertifiedFast);
    assert_eq!(
        ChamberMarginCertificate::classify(0.39, 0.42, 0.05)
            .unwrap()
            .decision,
        ChamberDecision::BoundaryAbstainToSafe
    );
    assert_eq!(
        ChamberMarginCertificate::classify(0.55, 0.42, 0.05)
            .unwrap()
            .decision,
        ChamberDecision::RefuseFast
    );

    let mut witness = GuardedModeWitness::default();
    witness.record_accept(0.1, 1, rep.theta_hi);
    assert!(witness.should_hysteresis_hold(3));
    witness.record_accept(0.2, 1, rep.theta_hi);
    witness.record_accept(0.3, 1, rep.theta_hi);
    assert!(!witness.should_hysteresis_hold(3));

    let zeros = vec![0.0; n];
    assert_eq!(
        estimate_pencil_contraction_from_vectors(&zeros, &defect),
        Err(ConnectionError::MissingFullInput)
    );
    assert_eq!(
        estimate_pencil_contraction_from_vectors(&probe[..10], &defect),
        Err(ConnectionError::Shape)
    );
    let mut bad = defect.clone();
    bad[7] = f64::NAN;
    assert_eq!(
        estimate_pencil_contraction_from_vectors(&probe, &bad),
        Err(ConnectionError::Nonfinite)
    );
}
