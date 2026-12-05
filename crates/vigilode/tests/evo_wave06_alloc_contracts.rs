//! VG-1 zero hot-loop heap allocation contracts for VIGILODE-EVO-v1.0 wave06.
//! MUST be executed with `-- --test-threads=1` so global CountingAlloc counters are thread-isolated.
#![allow(clippy::needless_range_loop)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use rodas5p_core::{CoreResult, sparse_direct::SparseLuPath};
use rodas5p_integrators::evo_wave02::ShiftedStructureBandLinear;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexSplitProblem, OdeProblem, SparseDirectImexLinear, SparseLinearPart,
};
use vigilode::evo_wave04::{CheckedPeriodicDeclaration, ShiftedStructureCheckedPeriodicLinear};
use vigilode::evo_wave06::{
    ComposedJvpDiscreteQuinticConfig, ComposedJvpDiscreteQuinticWorkspace,
    ComposedPeriodicAffineImexConfig, ComposedPeriodicAffineImexWorkspace,
    ComposedResidualQuinticConfig, ComposedResidualQuinticWorkspace,
};

struct CountingAlloc;
static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn measure_allocs<F: FnOnce()>(f: F) -> (usize, usize) {
    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);
    f();
    COUNTING.store(false, Ordering::SeqCst);
    (
        ALLOC_CALLS.load(Ordering::SeqCst),
        REALLOC_CALLS.load(Ordering::SeqCst),
    )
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
    SparseLinearPart::new(n, n, col_ptrs, row_indices, values).unwrap()
}

fn build_tridiag_csc(n: usize, rate: f64) -> SparseLinearPart {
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
    SparseLinearPart::new(n, n, col_ptrs, row_indices, values).unwrap()
}

#[test]
fn vg1_w6_c1_zero_alloc_1d_2d_3d_fresh_and_reuse() {
    let configs = [
        (vec![16], vec![120.0]),
        (vec![6, 5], vec![90.0, 60.0]),
        (vec![4, 4, 3], vec![60.0, 45.0, 30.0]),
    ];
    let times = [0.0, 0.053, 0.141, 0.25];
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-9,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    for (cells, rates) in configs {
        let lp = build_periodic_box_csc(&cells, &rates);
        let n = lp.nrows;
        let decl = CheckedPeriodicDeclaration { cells, rates };
        let prob = ImexSplitProblem::new(
            "vg1_c1",
            n,
            false,
            Arc::new(
                move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    for i in 0..n {
                        out[i] = 0.2 * (t + 0.1 * i as f64).sin() - 0.3 * y[i] * y[i];
                    }
                    Ok(())
                },
            ),
        )
        .unwrap();
        let mut ws = ComposedPeriodicAffineImexWorkspace::new(
            &lp,
            &decl,
            ComposedPeriodicAffineImexConfig::candidate_w6_c1(),
        )
        .unwrap();
        let y0 = vec![0.4; n];
        let mut out_states = vec![vec![0.0; n]; times.len()];
        let mut final_state = vec![0.0; n];

        let (a1, r1) = measure_allocs(|| {
            let res = ws
                .integrate_sampled_into(
                    &prob,
                    (0.0, 0.25),
                    &y0,
                    &times,
                    &adaptive,
                    &mut out_states,
                    &mut final_state,
                )
                .unwrap();
            assert!(res.3.is_none());
        });
        assert_eq!((a1, r1), (0, 0), "W6-C1 fresh must allocate (0,0)");

        ws.reset_for_reuse();
        let (a2, r2) = measure_allocs(|| {
            let res = ws
                .integrate_sampled_into(
                    &prob,
                    (0.0, 0.25),
                    &y0,
                    &times,
                    &adaptive,
                    &mut out_states,
                    &mut final_state,
                )
                .unwrap();
            assert!(res.3.is_none());
        });
        assert_eq!((a2, r2), (0, 0), "W6-C1 reuse must allocate (0,0)");
    }
}

#[test]
fn vg1_w6_c2_zero_alloc_sparse_band_and_fourier() {
    let n = 16;
    let lp_band = build_tridiag_csc(n, 200.0);
    let lp_per = build_periodic_box_csc(&[16], &[200.0]);
    let decl = CheckedPeriodicDeclaration {
        cells: vec![16],
        rates: vec![200.0],
    };
    let prob = ImexSplitProblem::new(
        "vg1_c2",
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
    let times = [0.0, 0.053, 0.117, 0.2];
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-9,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let mut out_states = vec![vec![0.0; n]; times.len()];
    let mut final_state = vec![0.0; n];

    let mut ws =
        ComposedResidualQuinticWorkspace::new(n, ComposedResidualQuinticConfig::candidate_w6_c2())
            .unwrap();

    // 1. SparseDirect tier (warmup initializes frozen sparse LU numeric buffers, matching W5 VG-1)
    let mut sparse = SparseDirectImexLinear::new(&lp_band, SparseLuPath::FlopThreshold).unwrap();
    let _ = ws
        .integrate_sampled_into(
            &prob,
            &mut sparse,
            Some(&df_dt),
            (0.0, 0.2),
            &y0,
            &times,
            &adaptive,
            &mut out_states,
            &mut final_state,
        )
        .unwrap();
    ws.reset_for_reuse();
    let (a_sp, r_sp) = measure_allocs(|| {
        let res = ws
            .integrate_sampled_into(
                &prob,
                &mut sparse,
                Some(&df_dt),
                (0.0, 0.2),
                &y0,
                &times,
                &adaptive,
                &mut out_states,
                &mut final_state,
            )
            .unwrap();
        assert!(res.3.is_none());
        assert!(res.2.lazy_interior_lift_steps > 0);
    });
    assert_eq!(
        (a_sp, r_sp),
        (0, 0),
        "W6-C2 SparseDirect reuse must allocate (0,0)"
    );

    // 2. Band tier (#11)
    let mut band = ShiftedStructureBandLinear::from_sparse_tridiagonal(&lp_band).unwrap();
    ws.reset_for_reuse();
    let (a_bd, r_bd) = measure_allocs(|| {
        let res = ws
            .integrate_sampled_into(
                &prob,
                &mut band,
                Some(&df_dt),
                (0.0, 0.2),
                &y0,
                &times,
                &adaptive,
                &mut out_states,
                &mut final_state,
            )
            .unwrap();
        assert!(res.3.is_none());
        assert!(res.2.lazy_interior_lift_steps > 0);
    });
    assert_eq!((a_bd, r_bd), (0, 0), "W6-C2 Band must allocate (0,0)");

    // 3. Checked-periodic Fourier tier (#03)
    let mut fourier = ShiftedStructureCheckedPeriodicLinear::new(&lp_per, &decl).unwrap();
    ws.reset_for_reuse();
    let (a_ft, r_ft) = measure_allocs(|| {
        let res = ws
            .integrate_sampled_into(
                &prob,
                &mut fourier,
                Some(&df_dt),
                (0.0, 0.2),
                &y0,
                &times,
                &adaptive,
                &mut out_states,
                &mut final_state,
            )
            .unwrap();
        assert!(res.3.is_none());
        assert!(res.2.lazy_interior_lift_steps > 0);
    });
    assert_eq!((a_ft, r_ft), (0, 0), "W6-C2 Fourier must allocate (0,0)");
}

#[test]
fn vg1_w6_c3_zero_alloc_fresh_reuse_and_live_gmres_rejections() {
    let n = 12;
    let prob = OdeProblem::new(
        "vg1_c3",
        n,
        Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let left = if i > 0 { y[i - 1] } else { y[n - 1] };
                    let right = if i + 1 < n { y[i + 1] } else { y[0] };
                    let lam = 150.0 * (1.0 + 0.3 * (2.0 * t).sin());
                    out[i] = lam * (left - 2.0 * y[i] + right) + 0.2 * (t + 0.2 * i as f64).cos()
                        - 0.1 * y[i] * y[i];
                }
                Ok(())
            },
        ),
        None,
        None,
        Some(Arc::new(
            move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
                let lam = 150.0 * (1.0 + 0.3 * (2.0 * t).sin());
                for i in 0..n {
                    let left = if i > 0 { v[i - 1] } else { v[n - 1] };
                    let right = if i + 1 < n { v[i + 1] } else { v[0] };
                    out[i] = lam * (left - 2.0 * v[i] + right) - 0.2 * y[i] * v[i];
                }
                Ok(())
            },
        )),
        Some(Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                let lam_t = 150.0 * 0.6 * (2.0 * t).cos();
                for i in 0..n {
                    let left = if i > 0 { y[i - 1] } else { y[n - 1] };
                    let right = if i + 1 < n { y[i + 1] } else { y[0] };
                    out[i] = lam_t * (left - 2.0 * y[i] + right) - 0.2 * (t + 0.2 * i as f64).sin();
                }
                Ok(())
            },
        )),
        false,
        None,
        None,
    )
    .unwrap();
    let y0: Vec<f64> = (0..n).map(|i| 0.5 + 0.1 * (i as f64).sin()).collect();
    let times = [0.0, 0.053, 0.141, 0.25];
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-9,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let mut ws = ComposedJvpDiscreteQuinticWorkspace::new(
        n,
        ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
    )
    .unwrap();
    let mut out_states = vec![vec![0.0; n]; times.len()];
    let mut final_state = vec![0.0; n];

    let (a1, r1) = measure_allocs(|| {
        let res = ws
            .integrate_sampled_into(
                &prob,
                (0.0, 0.25),
                &y0,
                &times,
                &adaptive,
                &mut out_states,
                &mut final_state,
            )
            .unwrap();
        assert!(res.3.is_none());
        assert!(res.2.lazy_quintic_second_solves > 0);
        assert_eq!(res.1.jacobian_builds, 0);
    });
    assert_eq!((a1, r1), (0, 0), "W6-C3 fresh must allocate (0,0)");

    ws.reset_for_reuse();
    let (a2, r2) = measure_allocs(|| {
        let res = ws
            .integrate_sampled_into(
                &prob,
                (0.0, 0.25),
                &y0,
                &times,
                &adaptive,
                &mut out_states,
                &mut final_state,
            )
            .unwrap();
        assert!(res.3.is_none());
    });
    assert_eq!((a2, r2), (0, 0), "W6-C3 reuse must allocate (0,0)");

    // Live GMRES rejection retry path: force tight gmres_max_iters = 5 with huge initial_step
    // so early attempts reject, retry cleanly, and converge to t == tf with (0, 0) allocations.
    let mut tight_cfg = ComposedJvpDiscreteQuinticConfig::candidate_w6_c3();
    tight_cfg.gmres_restart = 5;
    tight_cfg.gmres_max_iters = 5;
    let mut ws_rej = ComposedJvpDiscreteQuinticWorkspace::new(n, tight_cfg).unwrap();
    let rej_adaptive = AdaptiveStepConfig {
        rtol: 1.0e-5,
        atol: 1.0e-9,
        initial_step: 0.25,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let (a_rej, r_rej) = measure_allocs(|| {
        let res = ws_rej
            .integrate_sampled_into(
                &prob,
                (0.0, 0.25),
                &y0,
                &times,
                &rej_adaptive,
                &mut out_states,
                &mut final_state,
            )
            .unwrap();
        assert!(res.3.is_none(), "live GMRES retry path must finish cleanly");
        assert!(
            res.1.linear_solve_failures > 0 || res.2.rejected_steps > 0,
            "expected live GMRES/step rejections to exercise retryable error path"
        );
    });
    assert_eq!(
        (a_rej, r_rej),
        (0, 0),
        "W6-C3 live GMRES rejection retries must allocate (0,0)"
    );
}
