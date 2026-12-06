//! Contract tests for Step 1 (`ADV-WS1`):
//! - Tableau algebraic order conditions & L-stability for all 5 RK-IMEX peers
//! - Structural / CSC / sphere-ring parity across all 10 benchmark cases (`IMEX-1..6`, `ADV-1..4`)
//! - `VG-1` Zero hot-loop allocations (`CountingAlloc` with positive control `> 0`) across ALL integrators & Krylov backends
//! - `VG-2` Empirical convergence slopes (endpoint + non-nodal cubic Hermite dense output) for all 7 peer solvers + 1-solve/step SBDF verification
//! - `VG-3` `ADV-1` compensated defect-sweep (`ROS-IMEX-DC`) advantage & `CurrentWProjection` Krylov recycling matvec reduction.

#[path = "../examples/imex_adversarial_bench/cases.rs"]
mod cases;
#[path = "../examples/imex_adversarial_bench/peers.rs"]
mod peers;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::sync::Arc;

use cases::{WallCapGuard, build_all_cases, non_nodal_dense_times, rel_l2_err, traj_rel_l2_err};
use peers::{
    ARK3_2_4L2SA_TABLEAU, ARK5_4_8L2SA_TABLEAU, ARS_4_4_3_TABLEAU, ArkPeerWorkspace, ArkTableau,
    BPR_3_5_3_TABLEAU, IMEX_SSP3_4_3_3_TABLEAU, SbdfPeerWorkspace,
};
use rodas5p_core::WorkCounters;
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
};
use rodas5p_krylov::GmresConfig;

// ---------------------------------------------------------------------------
// Thread-local CountingAlloc with explicit positive control
// ---------------------------------------------------------------------------

struct CountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
    static THREAD_ALLOC_COUNT: Cell<u64> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, u64) {
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    THREAD_ALLOC_COUNT.with(|cnt| cnt.set(0));
    COUNT_THIS_THREAD.with(|flag| flag.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    let count = THREAD_ALLOC_COUNT.with(|cnt| cnt.get());
    (out, count)
}

fn check_tableau_order_3<const S: usize>(tab: &ArkTableau<S>, tol: f64, check_l_stable: bool) {
    // Abscissa row sums
    for i in 0..S {
        let sum_imp: f64 = tab.a_imp[i].iter().sum();
        let sum_exp: f64 = tab.a_exp[i].iter().sum();
        assert!(
            (sum_imp - tab.c_imp[i]).abs() < tol,
            "{} row {i} a_imp sum {sum_imp} != c_imp {}",
            tab.id,
            tab.c_imp[i]
        );
        assert!(
            (sum_exp - tab.c_exp[i]).abs() < tol,
            "{} row {i} a_exp sum {sum_exp} != c_exp {}",
            tab.id,
            tab.c_exp[i]
        );
    }

    let b = &tab.b;
    // Order 1
    let sum_b: f64 = b.iter().sum();
    assert!(
        (sum_b - 1.0).abs() < tol,
        "{} order 1 sum_b={sum_b}",
        tab.id
    );

    // Order 2
    let bc_imp: f64 = (0..S).map(|i| b[i] * tab.c_imp[i]).sum();
    let bc_exp: f64 = (0..S).map(|i| b[i] * tab.c_exp[i]).sum();
    assert!(
        (bc_imp - 0.5).abs() < tol,
        "{} order 2 imp={bc_imp}",
        tab.id
    );
    assert!(
        (bc_exp - 0.5).abs() < tol,
        "{} order 2 exp={bc_exp}",
        tab.id
    );

    // Order 3 (bushy + tall + IMEX coupling)
    let bc2_imp: f64 = (0..S).map(|i| b[i] * tab.c_imp[i].powi(2)).sum();
    let bc2_exp: f64 = (0..S).map(|i| b[i] * tab.c_exp[i].powi(2)).sum();
    let bc_cross: f64 = (0..S).map(|i| b[i] * tab.c_imp[i] * tab.c_exp[i]).sum();
    assert!(
        (bc2_imp - 1.0 / 3.0).abs() < tol,
        "{} bc2_imp={bc2_imp}",
        tab.id
    );
    assert!(
        (bc2_exp - 1.0 / 3.0).abs() < tol,
        "{} bc2_exp={bc2_exp}",
        tab.id
    );
    assert!(
        (bc_cross - 1.0 / 3.0).abs() < tol,
        "{} bc_cross={bc_cross}",
        tab.id
    );

    let mut bac_ii = 0.0;
    let mut bac_ee = 0.0;
    let mut bac_ie = 0.0;
    let mut bac_ei = 0.0;
    for (i, &bi) in b.iter().enumerate() {
        for j in 0..S {
            bac_ii += bi * tab.a_imp[i][j] * tab.c_imp[j];
            bac_ee += bi * tab.a_exp[i][j] * tab.c_exp[j];
            bac_ie += bi * tab.a_imp[i][j] * tab.c_exp[j];
            bac_ei += bi * tab.a_exp[i][j] * tab.c_imp[j];
        }
    }
    assert!(
        (bac_ii - 1.0 / 6.0).abs() < tol,
        "{} bac_ii={bac_ii}",
        tab.id
    );
    assert!(
        (bac_ee - 1.0 / 6.0).abs() < tol,
        "{} bac_ee={bac_ee}",
        tab.id
    );
    assert!(
        (bac_ie - 1.0 / 6.0).abs() < tol,
        "{} bac_ie={bac_ie}",
        tab.id
    );
    assert!(
        (bac_ei - 1.0 / 6.0).abs() < tol,
        "{} bac_ei={bac_ei}",
        tab.id
    );

    if check_l_stable {
        // Stiffly accurate: last implicit row == b (or for IMEX-SSP3(4,3,3), R_I(inf) = 1 - b^T A_imp^-1 1 == 0)
        if tab.explicit_first_stage {
            for (j, &bj) in b.iter().enumerate() {
                assert!(
                    (tab.a_imp[S - 1][j] - bj).abs() < tol,
                    "{} not stiffly accurate at col {j}",
                    tab.id
                );
            }
        } else {
            // Forward-substitute A_imp * x = 1 (A_imp is lower triangular with nonzero diagonal)
            let mut x = [0.0; S];
            for i in 0..S {
                let mut rhs = 1.0;
                for (j, &xj) in x.iter().enumerate().take(i) {
                    rhs -= tab.a_imp[i][j] * xj;
                }
                x[i] = rhs / tab.a_imp[i][i];
            }
            let r_inf = 1.0 - (0..S).map(|i| b[i] * x[i]).sum::<f64>();
            assert!(r_inf.abs() < tol, "{} R_I(inf)={r_inf}", tab.id);
        }
    }
}

#[test]
fn peer_tableaus_satisfy_order_and_l_stability_conditions() {
    check_tableau_order_3(&ARK3_2_4L2SA_TABLEAU, 1.0e-13, true);
    check_tableau_order_3(&ARK5_4_8L2SA_TABLEAU, 1.0e-12, true);
    check_tableau_order_3(&ARS_4_4_3_TABLEAU, 1.0e-14, true);
    check_tableau_order_3(&IMEX_SSP3_4_3_3_TABLEAU, 1.0e-13, true);
    check_tableau_order_3(&BPR_3_5_3_TABLEAU, 1.0e-14, true);

    // Embedded order 2 check for ARK3(2)4L[2]SA
    {
        let bh = ARK3_2_4L2SA_TABLEAU.b_hat.unwrap();
        assert!((bh.iter().sum::<f64>() - 1.0).abs() < 1.0e-13);
        let c = &ARK3_2_4L2SA_TABLEAU.c_imp;
        assert!(((0..4).map(|i| bh[i] * c[i]).sum::<f64>() - 0.5).abs() < 1.0e-13);
    }

    // Order 4 & 5 conditions + embedded order 4 check for ARK5(4)8L[2]SA
    {
        let tab = &ARK5_4_8L2SA_TABLEAU;
        let b = &tab.b;
        let bh = tab.b_hat.unwrap();
        let c = &tab.c_imp;
        let tol = 1.0e-11;

        // Embedded order 1..4
        assert!((bh.iter().sum::<f64>() - 1.0).abs() < tol);
        assert!(((0..8).map(|i| bh[i] * c[i]).sum::<f64>() - 0.5).abs() < tol);
        assert!(((0..8).map(|i| bh[i] * c[i].powi(2)).sum::<f64>() - 1.0 / 3.0).abs() < tol);
        assert!(((0..8).map(|i| bh[i] * c[i].powi(3)).sum::<f64>() - 0.25).abs() < tol);

        // Main order 4 & 5 quadrature + trees (both imp & exp)
        assert!(((0..8).map(|i| b[i] * c[i].powi(3)).sum::<f64>() - 0.25).abs() < tol);
        assert!(((0..8).map(|i| b[i] * c[i].powi(4)).sum::<f64>() - 0.2).abs() < tol);

        let mut bcac_i = 0.0;
        let mut bcac_e = 0.0;
        let mut bac2_i = 0.0;
        let mut bac2_e = 0.0;
        let mut baac_i = 0.0;
        let mut baac_e = 0.0;
        let mut coupling4 = 0.0;
        for i in 0..8 {
            for j in 0..8 {
                bcac_i += b[i] * c[i] * tab.a_imp[i][j] * c[j];
                bcac_e += b[i] * c[i] * tab.a_exp[i][j] * c[j];
                bac2_i += b[i] * tab.a_imp[i][j] * c[j].powi(2);
                bac2_e += b[i] * tab.a_exp[i][j] * c[j].powi(2);
                coupling4 += b[i] * c[i] * tab.a_imp[i][j] * tab.c_exp[j];
                for (k, &ck) in c.iter().enumerate() {
                    baac_i += b[i] * tab.a_imp[i][j] * tab.a_imp[j][k] * ck;
                    baac_e += b[i] * tab.a_exp[i][j] * tab.a_exp[j][k] * ck;
                }
            }
        }
        assert!((bcac_i - 1.0 / 8.0).abs() < tol, "bcac_i={bcac_i}");
        assert!((bcac_e - 1.0 / 8.0).abs() < tol, "bcac_e={bcac_e}");
        assert!((bac2_i - 1.0 / 12.0).abs() < tol, "bac2_i={bac2_i}");
        assert!((bac2_e - 1.0 / 12.0).abs() < tol, "bac2_e={bac2_e}");
        assert!((baac_i - 1.0 / 24.0).abs() < tol, "baac_i={baac_i}");
        assert!((baac_e - 1.0 / 24.0).abs() < tol, "baac_e={baac_e}");
        assert!((coupling4 - 1.0 / 8.0).abs() < tol, "coupling4={coupling4}");

        // Order 5 tall tree: b^T A^3 c = 1/120
        let mut baaac_i = 0.0;
        let mut baaac_e = 0.0;
        for (i, &bi) in b.iter().enumerate() {
            for j in 0..8 {
                for k in 0..8 {
                    for (l, &cl) in c.iter().enumerate() {
                        baaac_i += bi * tab.a_imp[i][j] * tab.a_imp[j][k] * tab.a_imp[k][l] * cl;
                        baaac_e += bi * tab.a_exp[i][j] * tab.a_exp[j][k] * tab.a_exp[k][l] * cl;
                    }
                }
            }
        }
        assert!((baaac_i - 1.0 / 120.0).abs() < tol, "baaac_i={baaac_i}");
        assert!((baaac_e - 1.0 / 120.0).abs() < tol, "baaac_e={baaac_e}");
    }
}

#[test]
fn all_10_cases_csc_sphere_and_splitting_identities_hold() {
    let cases = build_all_cases();
    assert_eq!(cases.len(), 10);

    for case in &cases {
        let mut lin = case.build_linear();
        let guard = WallCapGuard::new(30.0);
        let prob = case.build_imex_problem(&guard);
        let mut ctr = WorkCounters::default();

        let mut l_y0 = vec![0.0; case.n];
        let mut csc_y0 = vec![0.0; case.n];
        lin.apply_l(0.0, &case.y0, &mut l_y0, &mut ctr).unwrap();
        case.csc_apply(&case.y0, &mut csc_y0);
        let csc_err = rel_l2_err(&csc_y0, &l_y0);
        assert!(csc_err < 1.0e-12, "{} CSC mismatch: {csc_err:e}", case.id);

        // Verify sorted CSC with diagonal present in every column
        let (col_ptr, row_idx, _) = case.csc_slices();
        for col in 0..case.n {
            let s = col_ptr[col] as usize;
            let e = col_ptr[col + 1] as usize;
            let rows = &row_idx[s..e];
            assert!(rows.windows(2).all(|w| w[0] < w[1]));
            assert!(rows.binary_search(&(col as i64)).is_ok());
        }

        // Verify L*y + N(t, y) == full_rhs(t, y) and L*v + J_N(t, y) v == full_jvp(t, y, v)
        let t_test = 0.123;
        let v_test: Vec<f64> = (0..case.n).map(|i| 0.3 * (0.17 * i as f64).cos()).collect();
        let mut n_y = vec![0.0; case.n];
        let mut full_y = vec![0.0; case.n];
        let mut sum_y = vec![0.0; case.n];
        prob.eval_nonlinear_into(t_test, &case.y0, &mut n_y, &mut ctr)
            .unwrap();
        (case.full_rhs_fn)(t_test, &case.y0, &mut full_y).unwrap();
        for i in 0..case.n {
            sum_y[i] = l_y0[i] + n_y[i];
        }
        let split_err = rel_l2_err(&sum_y, &full_y);
        assert!(
            split_err < 1.0e-12,
            "{} L+N != full_rhs: {split_err:e}",
            case.id
        );

        let mut l_v = vec![0.0; case.n];
        let mut jn_v = vec![0.0; case.n];
        let mut full_jv = vec![0.0; case.n];
        let mut sum_jv = vec![0.0; case.n];
        lin.apply_l(t_test, &v_test, &mut l_v, &mut ctr).unwrap();
        prob.eval_nonlinear_jvp_into(t_test, &case.y0, &v_test, &mut jn_v, &mut ctr)
            .unwrap();
        (case.full_jvp_fn)(t_test, &case.y0, &v_test, &mut full_jv).unwrap();
        for i in 0..case.n {
            sum_jv[i] = l_v[i] + jn_v[i];
        }
        let jvp_err = rel_l2_err(&sum_jv, &full_jv);
        assert!(
            jvp_err < 1.0e-12,
            "{} Lv+J_N*v != full_jvp: {jvp_err:e}",
            case.id
        );

        if let Some(ref meta) = case.sphere_grid_meta {
            let mut ring_l = vec![0.0; case.n];
            for r in 0..meta.nt {
                let row = r * meta.np;
                for x in 0..meta.np {
                    let c = case.y0[row + x];
                    let xm = row + (x + meta.np - 1) % meta.np;
                    let xp = row + (x + 1) % meta.np;
                    let prev_r = r.saturating_sub(1);
                    let next_r = (r + 1).min(meta.nt - 1);
                    ring_l[row + x] = meta.azimuth[r] * ((case.y0[xm] - c) + (case.y0[xp] - c))
                        + meta.north[r] * (case.y0[prev_r * meta.np + x] - c)
                        + meta.south[r] * (case.y0[next_r * meta.np + x] - c)
                        + meta.linear_rate * c;
                }
            }
            assert!(rel_l2_err(&ring_l, &l_y0) < 1.0e-14);
        }
    }
}

#[test]
fn vg1_zero_hot_loop_allocations_with_positive_control() {
    let (_v, pos_allocs) = count_allocs_on_thread(|| {
        let v = Vec::<f64>::with_capacity(8);
        black_box(v)
    });
    assert!(pos_allocs > 0, "positive control must allocate > 0");

    let cases = build_all_cases();
    let adv4 = cases.iter().find(|c| c.id == "ADV-4").unwrap();
    let guard = WallCapGuard::new(30.0);
    let prob = adv4.build_imex_problem(&guard);
    let n = adv4.n;
    let warm_times = non_nodal_dense_times(0.02);
    let hot_times = non_nodal_dense_times(0.05);
    let mut flat = vec![0.0; warm_times.len() * n];

    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-7,
        initial_step: 1.0e-4,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };

    // 1. ARK3(2)4L[2]SA
    {
        let mut lin = adv4.build_linear();
        let mut ws = ArkPeerWorkspace::<4>::new(n).unwrap();
        assert!(
            ws.integrate_adaptive_into(
                &ARK3_2_4L2SA_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, 0.02),
                &adv4.y0,
                &adaptive,
                &warm_times,
                &mut flat,
            )
            .unwrap()
            .success
        );
        let (st, allocs) = count_allocs_on_thread(|| {
            ws.integrate_adaptive_into(
                &ARK3_2_4L2SA_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, 0.05),
                &adv4.y0,
                &adaptive,
                &hot_times,
                &mut flat,
            )
        });
        assert!(st.unwrap().success);
        assert_eq!(allocs, 0, "ARK3(2)4L[2]SA allocated {allocs}");
    }

    // 2. ARK5(4)8L[2]SA
    {
        let mut lin = adv4.build_linear();
        let mut ws = ArkPeerWorkspace::<8>::new(n).unwrap();
        assert!(
            ws.integrate_adaptive_into(
                &ARK5_4_8L2SA_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, 0.02),
                &adv4.y0,
                &adaptive,
                &warm_times,
                &mut flat,
            )
            .unwrap()
            .success
        );
        let (st, allocs) = count_allocs_on_thread(|| {
            ws.integrate_adaptive_into(
                &ARK5_4_8L2SA_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, 0.05),
                &adv4.y0,
                &adaptive,
                &hot_times,
                &mut flat,
            )
        });
        assert!(st.unwrap().success);
        assert_eq!(allocs, 0, "ARK5(4)8L[2]SA allocated {allocs}");
    }

    // 3. ARS(4,4,3), IMEX-SSP3(4,3,3), BPR(3,5,3)
    {
        let mut lin = adv4.build_linear();
        let mut ws5 = ArkPeerWorkspace::<5>::new(n).unwrap();
        for tab in [&ARS_4_4_3_TABLEAU, &BPR_3_5_3_TABLEAU] {
            assert!(
                ws5.integrate_fixed_steps_into(
                    tab,
                    &prob,
                    lin.as_mut(),
                    (0.0, 0.02),
                    &adv4.y0,
                    20,
                    &warm_times,
                    &mut flat,
                )
                .unwrap()
                .success
            );
            let (st, allocs) = count_allocs_on_thread(|| {
                ws5.integrate_fixed_steps_into(
                    tab,
                    &prob,
                    lin.as_mut(),
                    (0.0, 0.05),
                    &adv4.y0,
                    20,
                    &hot_times,
                    &mut flat,
                )
            });
            assert!(st.unwrap().success);
            assert_eq!(allocs, 0, "{} allocated {allocs}", tab.id);
        }

        let mut ws4 = ArkPeerWorkspace::<4>::new(n).unwrap();
        assert!(
            ws4.integrate_fixed_steps_into(
                &IMEX_SSP3_4_3_3_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, 0.02),
                &adv4.y0,
                20,
                &warm_times,
                &mut flat,
            )
            .unwrap()
            .success
        );
        let (st, allocs) = count_allocs_on_thread(|| {
            ws4.integrate_fixed_steps_into(
                &IMEX_SSP3_4_3_3_TABLEAU,
                &prob,
                lin.as_mut(),
                (0.0, 0.05),
                &adv4.y0,
                20,
                &hot_times,
                &mut flat,
            )
        });
        assert!(st.unwrap().success);
        assert_eq!(allocs, 0, "IMEX-SSP3(4,3,3) allocated {allocs}");
    }

    // 4. SBDF2 & SBDF3
    {
        let mut lin = adv4.build_linear();
        let mut ws = SbdfPeerWorkspace::new(n).unwrap();
        for order in [2usize, 3] {
            assert!(
                ws.integrate_fixed_steps_into(
                    order,
                    &prob,
                    lin.as_mut(),
                    (0.0, 0.02),
                    &adv4.y0,
                    20,
                    &warm_times,
                    &mut flat,
                )
                .unwrap()
                .success
            );
            let (st, allocs) = count_allocs_on_thread(|| {
                ws.integrate_fixed_steps_into(
                    order,
                    &prob,
                    lin.as_mut(),
                    (0.0, 0.05),
                    &adv4.y0,
                    20,
                    &hot_times,
                    &mut flat,
                )
            });
            assert!(st.unwrap().success);
            assert_eq!(allocs, 0, "SBDF{order} allocated {allocs}");
        }
    }

    // 5. MatrixFreeKrylovImexLinear & NoRecyclingKrylovImexLinear
    let gmres_cfg = GmresConfig {
        restart: 32,
        max_arnoldi: 160,
        rtol: 1.0e-8,
        atol: 1.0e-12,
    };
    for recycling in [true, false] {
        let mut lin = adv4
            .build_krylov_linear(recycling, gmres_cfg.clone())
            .unwrap();
        let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
        let cfg = ImexRosenbrockConfig::default();
        let mut y_out = vec![0.0; n];
        let mut ctr = WorkCounters::default();
        let (_, _, _, ok_w) = ws
            .integrate_endpoints_into(
                &prob,
                lin.as_mut(),
                (0.0, 0.02),
                &adv4.y0,
                &adaptive,
                &cfg,
                &mut y_out,
                &mut ctr,
            )
            .unwrap();
        assert!(ok_w);
        let (res, allocs) = count_allocs_on_thread(|| {
            ws.integrate_endpoints_into(
                &prob,
                lin.as_mut(),
                (0.0, 0.05),
                &adv4.y0,
                &adaptive,
                &cfg,
                &mut y_out,
                &mut ctr,
            )
        });
        assert!(res.unwrap().3);
        assert_eq!(
            allocs, 0,
            "Krylov(recycling={recycling}) allocated {allocs}"
        );
    }
}

fn noncommuting_pde_test_problem(n: usize) -> (ImexSplitProblem, SparseLinearPart, Vec<f64>) {
    let diff = 4.0;
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut values = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for col in 0..n {
        let prev = (col + n - 1) % n;
        let next = (col + 1) % n;
        let mut entries = vec![(prev, diff), (col, -2.0 * diff), (next, diff)];
        entries.sort_by_key(|e| e.0);
        for (r, v) in entries {
            row_idx.push(r);
            values.push(v);
        }
        col_ptr.push(row_idx.len());
    }
    let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap();
    let prob = ImexSplitProblem::new(
        "noncomm-test",
        n,
        false,
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let next = (i + 1) % n;
                let alpha = 0.4 + 0.5 * ((i + 1) as f64 / n as f64);
                let drive = 0.2 * ((1.0 + 0.3 * (i % 5) as f64) * t).sin();
                out[i] = -alpha * y[i] * y[i] + 0.35 * y[i] * y[next] + drive;
            }
            Ok(())
        }),
    )
    .unwrap();
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.5 + 0.3 * (0.4 * (i as f64 + 1.0)).cos())
        .collect();
    (prob, lp, y0)
}

fn unflatten(flat: &[f64], m: usize, n: usize) -> Vec<Vec<f64>> {
    (0..m).map(|k| flat[k * n..(k + 1) * n].to_vec()).collect()
}

fn min_slope(errs: &[f64]) -> f64 {
    errs.windows(2)
        .filter(|w| w[0] > 0.0 && w[1] > 1.0e-12)
        .map(|w| (w[0] / w[1]).log2())
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn vg2_empirical_convergence_slopes_endpoint_and_non_nodal_dense() {
    let n = 16usize;
    let tf = 0.5_f64;
    let times = non_nodal_dense_times(tf);
    let (prob, lp, y0) = noncommuting_pde_test_problem(n);

    // Ultra-tight 5th-order reference using ARK5(4)8L[2]SA at 640 steps (O(h^5) ~ 1e-16)
    let mut ref_lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();
    let mut ref_ws8 = ArkPeerWorkspace::<8>::new(n).unwrap();
    let mut flat_ref = vec![0.0; times.len() * n];
    let ref_st = ref_ws8
        .integrate_fixed_steps_into(
            &ARK5_4_8L2SA_TABLEAU,
            &prob,
            &mut ref_lin,
            (0.0, tf),
            &y0,
            640,
            &times,
            &mut flat_ref,
        )
        .unwrap();
    assert!(ref_st.success);
    let y_ref = &unflatten(&flat_ref, times.len(), n);

    let mut lin = SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap();

    // Check ARK3(2)4L[2]SA (order 3), ARS(4,4,3) (order 3), IMEX-SSP3(4,3,3) (order 3, c_imp != c_exp), BPR(3,5,3) (order 3)
    for (name, steps_list, min_ep, min_dn) in [
        ("ARK3(2)4L[2]SA", vec![20usize, 40, 80, 160], 2.8, 2.8),
        ("ARS(4,4,3)", vec![20usize, 40, 80, 160], 2.8, 2.8),
        ("IMEX-SSP3(4,3,3)", vec![20usize, 40, 80, 160], 2.8, 2.8),
        ("BPR(3,5,3)", vec![20usize, 40, 80, 160], 2.8, 2.8),
    ] {
        let mut ep_errs = Vec::new();
        let mut dn_errs = Vec::new();
        for &steps in &steps_list {
            let mut flat = vec![0.0; times.len() * n];
            let st = match name {
                "ARK3(2)4L[2]SA" => ArkPeerWorkspace::<4>::new(n)
                    .unwrap()
                    .integrate_fixed_steps_into(
                        &ARK3_2_4L2SA_TABLEAU,
                        &prob,
                        &mut lin,
                        (0.0, tf),
                        &y0,
                        steps,
                        &times,
                        &mut flat,
                    )
                    .unwrap(),
                "ARS(4,4,3)" => ArkPeerWorkspace::<5>::new(n)
                    .unwrap()
                    .integrate_fixed_steps_into(
                        &ARS_4_4_3_TABLEAU,
                        &prob,
                        &mut lin,
                        (0.0, tf),
                        &y0,
                        steps,
                        &times,
                        &mut flat,
                    )
                    .unwrap(),
                "IMEX-SSP3(4,3,3)" => ArkPeerWorkspace::<4>::new(n)
                    .unwrap()
                    .integrate_fixed_steps_into(
                        &IMEX_SSP3_4_3_3_TABLEAU,
                        &prob,
                        &mut lin,
                        (0.0, tf),
                        &y0,
                        steps,
                        &times,
                        &mut flat,
                    )
                    .unwrap(),
                "BPR(3,5,3)" => ArkPeerWorkspace::<5>::new(n)
                    .unwrap()
                    .integrate_fixed_steps_into(
                        &BPR_3_5_3_TABLEAU,
                        &prob,
                        &mut lin,
                        (0.0, tf),
                        &y0,
                        steps,
                        &times,
                        &mut flat,
                    )
                    .unwrap(),
                _ => unreachable!(),
            };
            assert!(st.success);
            let y_out = unflatten(&flat, times.len(), n);
            ep_errs.push(rel_l2_err(y_out.last().unwrap(), y_ref.last().unwrap()));
            dn_errs.push(traj_rel_l2_err(&y_out, y_ref));
        }
        let s_ep = min_slope(&ep_errs);
        let s_dn = min_slope(&dn_errs);
        assert!(
            s_ep >= min_ep,
            "{name} endpoint slope {s_ep:.3} < {min_ep} ({ep_errs:?})"
        );
        assert!(
            s_dn >= min_dn,
            "{name} dense slope {s_dn:.3} < {min_dn} ({dn_errs:?})"
        );
    }

    // ARK5(4)8L[2]SA: 5th-order endpoint, 4th-order cubic Hermite dense output
    {
        let mut ws8 = ArkPeerWorkspace::<8>::new(n).unwrap();
        let mut ep_errs = Vec::new();
        let mut dn_errs = Vec::new();
        for steps in [10usize, 20, 40, 80] {
            let mut flat = vec![0.0; times.len() * n];
            let st = ws8
                .integrate_fixed_steps_into(
                    &ARK5_4_8L2SA_TABLEAU,
                    &prob,
                    &mut lin,
                    (0.0, tf),
                    &y0,
                    steps,
                    &times,
                    &mut flat,
                )
                .unwrap();
            assert!(st.success);
            let y_out = unflatten(&flat, times.len(), n);
            ep_errs.push(rel_l2_err(y_out.last().unwrap(), y_ref.last().unwrap()));
            dn_errs.push(traj_rel_l2_err(&y_out, y_ref));
        }
        let s_ep = min_slope(&ep_errs);
        let mean_dn_slope = (dn_errs[0] / dn_errs[3]).log2() / 3.0;
        assert!(
            s_ep >= 4.7,
            "ARK5(4)8L[2]SA endpoint slope {s_ep:.3} < 4.7 ({ep_errs:?})"
        );
        assert!(
            dn_errs.windows(2).all(|w| w[1] < w[0]) && mean_dn_slope >= 4.0,
            "ARK5(4)8L[2]SA 4th-order Hermite dense convergence failed: mean_slope={mean_dn_slope:.3} ({dn_errs:?})"
        );
    }

    // SBDF2 (order 2, 1 linear solve/step) & SBDF3 (order 3, 1 linear solve/step)
    {
        let mut ws_sbdf = SbdfPeerWorkspace::new(n).unwrap();
        for (order, steps_list, min_s) in [
            (2usize, vec![40usize, 80, 160, 320], 1.9),
            (3usize, vec![20usize, 40, 80, 160], 2.8),
        ] {
            let mut ep_errs = Vec::new();
            let mut dn_errs = Vec::new();
            for &steps in &steps_list {
                let mut flat = vec![0.0; times.len() * n];
                let st = ws_sbdf
                    .integrate_fixed_steps_into(
                        order,
                        &prob,
                        &mut lin,
                        (0.0, tf),
                        &y0,
                        steps,
                        &times,
                        &mut flat,
                    )
                    .unwrap();
                assert!(st.success);
                let expected_solves = (order - 1) * 5 + (steps - (order - 1));
                assert_eq!(
                    st.counters.linear_solves as usize, expected_solves,
                    "SBDF{order} should do 1 solve/step after bootstrap"
                );
                let y_out = unflatten(&flat, times.len(), n);
                ep_errs.push(rel_l2_err(y_out.last().unwrap(), y_ref.last().unwrap()));
                dn_errs.push(traj_rel_l2_err(&y_out, y_ref));
            }
            let s_ep = min_slope(&ep_errs);
            let s_dn = min_slope(&dn_errs);
            assert!(
                s_ep >= min_s,
                "SBDF{order} endpoint slope {s_ep:.3} < {min_s} ({ep_errs:?})"
            );
            assert!(
                s_dn >= min_s,
                "SBDF{order} dense slope {s_dn:.3} < {min_s} ({dn_errs:?})"
            );
        }
    }
}

#[test]
fn vg3_adv1_dc_advantage_and_krylov_recycling() {
    let cases = build_all_cases();
    let adv1 = cases.iter().find(|c| c.id == "ADV-1").unwrap();
    let guard = WallCapGuard::new(30.0);
    let prob = adv1.build_imex_problem(&guard);
    let sched = OutputSchedule::new(vec![0.0, adv1.tf]).unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: 3.0e-3,
        atol: 3.0e-5,
        initial_step: 1.0e-4,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };

    let mut lin_plain = adv1.build_linear();
    let mut ws_plain = ImexRosenbrockWorkspace::new(adv1.n).unwrap();
    let res_plain = ws_plain
        .integrate_observed(
            &prob,
            lin_plain.as_mut(),
            (0.0, adv1.tf),
            &adv1.y0,
            &adaptive,
            &sched,
            &ImexRosenbrockConfig::default(),
        )
        .unwrap();
    assert!(res_plain.observed.success);

    let mut lin_dc = adv1.build_linear();
    let mut ws_dc = ImexRosenbrockWorkspace::new(adv1.n).unwrap();
    let res_dc = ws_dc
        .integrate_observed(
            &prob,
            lin_dc.as_mut(),
            (0.0, adv1.tf),
            &adv1.y0,
            &adaptive,
            &sched,
            &ImexRosenbrockConfig {
                linear_rtol_factor: 0.005,
                enable_ros_defect_sweep: true,
            },
        )
        .unwrap();
    assert!(res_dc.observed.success);
    assert!(
        res_dc.defect_sweeps_applied > 0,
        "expected ROS-IMEX-DC sweeps on stiff-reaction ADV-1"
    );
    assert!(
        res_dc.accepted_steps < res_plain.accepted_steps && res_dc.attempts < res_plain.attempts,
        "expected ROS-IMEX-DC ({} acc / {} att) to beat unsplit ARK43 ({} acc / {} att) on ADV-1",
        res_dc.accepted_steps,
        res_dc.attempts,
        res_plain.accepted_steps,
        res_plain.attempts
    );
    let diff_dc = rel_l2_err(
        res_dc.observed.y.last().unwrap(),
        res_plain.observed.y.last().unwrap(),
    );
    assert!(
        diff_dc < 1.0e-2,
        "ADV-1 DC vs plain disagreement too large: {diff_dc:e}"
    );

    // Krylov CurrentWProjection recycling vs no-recycling on IMEX-3
    let imex3 = cases.iter().find(|c| c.id == "IMEX-3").unwrap();
    let prob3 = imex3.build_imex_problem(&guard);
    let sched3 = OutputSchedule::new(vec![0.0, imex3.tf]).unwrap();
    let gmres_cfg = GmresConfig {
        restart: 40,
        max_arnoldi: 400,
        rtol: 1.0e-8,
        atol: 1.0e-12,
    };
    let mut lin_rec = imex3.build_krylov_linear(true, gmres_cfg.clone()).unwrap();
    let mut lin_norec = imex3.build_krylov_linear(false, gmres_cfg).unwrap();
    let mut ws3 = ImexRosenbrockWorkspace::new(imex3.n).unwrap();
    let adapt3 = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-7,
        initial_step: 1.0e-4,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };
    let res_rec = ws3
        .integrate_observed(
            &prob3,
            lin_rec.as_mut(),
            (0.0, imex3.tf),
            &imex3.y0,
            &adapt3,
            &sched3,
            &ImexRosenbrockConfig::default(),
        )
        .unwrap();
    let res_norec = ws3
        .integrate_observed(
            &prob3,
            lin_norec.as_mut(),
            (0.0, imex3.tf),
            &imex3.y0,
            &adapt3,
            &sched3,
            &ImexRosenbrockConfig::default(),
        )
        .unwrap();
    assert!(res_rec.observed.success && res_norec.observed.success);
    assert!(
        res_rec.observed.counters.linear_matvecs < res_norec.observed.counters.linear_matvecs,
        "expected CurrentWProjection recycling ({} matvecs) < no recycling ({} matvecs) on IMEX-3",
        res_rec.observed.counters.linear_matvecs,
        res_norec.observed.counters.linear_matvecs
    );
}
