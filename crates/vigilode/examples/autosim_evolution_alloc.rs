//! Dedicated instrumented heap-allocation audit binary for `VIGILODE-AUTOSIM-EVOLUTION-v1.0`.
//!
//! Strictly separated from `autosim_evolution_bench.rs` so wall-clock timing builds
//! never carry `CountingAlloc` instrumentation.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rodas5p_core::{CoreResult, DenseMatrix};
use rodas5p_integrators::OdeProblem;
use serde_json::json;
use vigilode::autosim_evolution::{
    PreallocatedBandDenseWorkspace, SupportAwareMassWorkspace, UnifiedRdiProblem,
    UnifiedRdiTableau, UnifiedRdiWorkspace,
};

struct CountingAlloc;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOC_REQS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ACTIVE.load(Ordering::Relaxed) {
            ALLOC_REQS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if ACTIVE.load(Ordering::Relaxed) {
            ALLOC_REQS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn measure<F: FnOnce()>(f: F) -> (u64, u64) {
    ALLOC_REQS.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    f();
    ACTIVE.store(false, Ordering::SeqCst);
    (
        ALLOC_REQS.load(Ordering::SeqCst),
        ALLOC_BYTES.load(Ordering::SeqCst),
    )
}

fn main() {
    // 1. Positive control: verify CountingAlloc actually catches a real heap allocation!
    let (pos_reqs, pos_bytes) = measure(|| {
        let v: Vec<f64> = vec![1.0; 128];
        std::hint::black_box(&v);
    });
    assert!(pos_reqs >= 1 && pos_bytes >= 1024);

    // 2. Reference band_as_dense (allocating per call) vs F06 PreallocatedBandDenseWorkspace (0/0)
    let n = 64usize;
    let y: Vec<f64> = (0..n).map(|i| 0.01 * (i as f64 + 1.0)).collect();
    let fill = |t_v: f64, y_v: &[f64], band: &mut [f64]| -> CoreResult<()> {
        for j in 0..n {
            let i_start = j.saturating_sub(2);
            let i_end = (j + 3).min(n);
            for (i, &yi) in y_v.iter().enumerate().take(i_end).skip(i_start) {
                let row = 2 + i - j;
                band[row * n + j] = if i == j { -2.0 - 0.1 * yi - t_v } else { 0.5 };
            }
        }
        Ok(())
    };
    let (ref_band_reqs, ref_band_bytes) = measure(|| {
        for k in 0..50 {
            let d = PreallocatedBandDenseWorkspace::reference_allocating_band_as_dense(
                n,
                2,
                2,
                k as f64 * 1e-3,
                &y,
                fill,
            )
            .unwrap();
            std::hint::black_box(d[0]);
        }
    });
    let mut ws_band = PreallocatedBandDenseWorkspace::new(n, 2, 2).unwrap();
    let (f06_band_reqs, f06_band_bytes) = measure(|| {
        for k in 0..50 {
            let d = ws_band
                .assemble_from_band_fill(k as f64 * 1e-3, &y, fill)
                .unwrap();
            std::hint::black_box(d[0]);
        }
    });

    // 3. SupportAwareMassWorkspace steady factor + solve (delegating to H30 MassDenseLuClient)
    let mut m_eye = DenseMatrix::zeros(16, 16);
    for i in 0..16 {
        m_eye[(i, i)] = 1.0;
    }
    let lin_ode = OdeProblem::new(
        "f06_alloc_mass",
        16,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(|_t, _y| {
            let mut jm = DenseMatrix::zeros(16, 16);
            for i in 0..16 {
                jm[(i, i)] = -2.0 - 0.1 * i as f64;
            }
            Ok(jm)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_jacobian_into(Arc::new(|_t, _y, out| {
        for i in 0..16 {
            out[(i, i)] = -2.0 - 0.1 * i as f64;
        }
        Ok(())
    }));
    let mut mws = SupportAwareMassWorkspace::new(&m_eye).unwrap();
    let y_zero = vec![0.0; 16];
    let mut rhs = [1.0; 16];
    // Warm up once before measuring steady-state zero-allocation loop
    mws.linearize_and_factor(&lin_ode, 0.0, &y_zero, 4.0)
        .unwrap();
    let (f06_mass_reqs, f06_mass_bytes) = measure(|| {
        for _ in 0..20 {
            mws.linearize_and_factor(&lin_ode, 0.0, &y_zero, 4.0)
                .unwrap();
            rhs.fill(1.0);
            let _ = mws.solve_batch_in_place(&mut [&mut rhs[..]]).unwrap();
        }
    });

    // 4. UnifiedRdiWorkspace fixed-step steady loop (F02/F03 noncommuting)
    let tab = UnifiedRdiTableau::f03_rosimex_lstable_sa(false);
    let f_e = |_t: f64, u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -2.0 * u[0] + u[1];
        out[1] = -3.0 * u[1];
        Ok(())
    };
    let f_i = |_t: f64, u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -u[1];
        out[1] = 2.0 * u[0];
        Ok(())
    };
    let j_i = |_t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out.copy_from_slice(&[0.0, -1.0, 2.0, 0.0]);
        Ok(())
    };
    let prob = UnifiedRdiProblem {
        dim: 2,
        mass: None,
        f_exp: &f_e,
        f_imp: &f_i,
        jac_imp: Some(&j_i),
        df_dt: None,
    };
    let mut ws_rdi = UnifiedRdiWorkspace::new(2, 4);
    let mut y_ode = [1.3, -0.7];
    let (rdi_ode_step_reqs, rdi_ode_step_bytes) = measure(|| {
        for k in 0..40 {
            ws_rdi
                .step_in_place(&tab, &prob, k as f64 * 0.025, &mut y_ode, 0.025)
                .unwrap();
        }
        std::hint::black_box(y_ode[0]);
    });

    // 5. UnifiedRdiWorkspace steady-state zero-alloc loop on index-1 DAE with J_aa projection
    let tab_dae = UnifiedRdiTableau::f03_rosimex_lstable_sa(true);
    let mass_dae = [1.0, 0.0, 0.0, 0.0];
    let f_zero = |_t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out.fill(0.0);
        Ok(())
    };
    let f_dae_i = |t: f64, u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = -2.0 * u[0] + u[1];
        out[1] = u[1] - u[0] - (-t).exp();
        Ok(())
    };
    let j_dae = |_t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out.copy_from_slice(&[-2.0, 1.0, -1.0, 1.0]);
        Ok(())
    };
    let ft_dae = |t: f64, _u: &[f64], out: &mut [f64]| -> CoreResult<()> {
        out[0] = 0.0;
        out[1] = (-t).exp();
        Ok(())
    };
    let prob_dae = UnifiedRdiProblem {
        dim: 2,
        mass: Some(&mass_dae),
        f_exp: &f_zero,
        f_imp: &f_dae_i,
        jac_imp: Some(&j_dae),
        df_dt: Some(&ft_dae),
    };
    let mut y_dae = [1.0, 2.0];
    let (rdi_dae_step_reqs, rdi_dae_step_bytes) = measure(|| {
        for k in 0..40 {
            ws_rdi
                .step_in_place(&tab_dae, &prob_dae, k as f64 * 0.025, &mut y_dae, 0.025)
                .unwrap();
        }
        std::hint::black_box(y_dae[0]);
    });

    let (rdi_reqs, rdi_bytes) = measure(|| {
        let r = ws_rdi
            .integrate_fixed(&tab, &prob, (0.0, 1.0), &[1.3, -0.7], 40, false)
            .unwrap();
        std::hint::black_box(r.y[1][0]);
    });

    let report = json!({
        "schema": "vigilode.autosim.alloc_audit.v1",
        "positive_control": {"reqs": pos_reqs, "bytes": pos_bytes, "passed": pos_reqs >= 1 && pos_bytes >= 1024},
        "ref_alloc_band_as_dense_50calls": {"reqs": ref_band_reqs, "bytes": ref_band_bytes},
        "f06_zero_alloc_band_dense_50calls": {"reqs": f06_band_reqs, "bytes": f06_band_bytes, "zero_alloc_passed": f06_band_reqs == 0 && f06_band_bytes == 0},
        "f06_support_aware_mass_20calls": {"reqs": f06_mass_reqs, "bytes": f06_mass_bytes, "zero_alloc_passed": f06_mass_reqs == 0 && f06_mass_bytes == 0},
        "f03_unified_rdi_step_in_place_40steps_ode": {"reqs": rdi_ode_step_reqs, "bytes": rdi_ode_step_bytes, "zero_alloc_passed": rdi_ode_step_reqs == 0 && rdi_ode_step_bytes == 0},
        "f03_unified_rdi_step_in_place_40steps_dae": {"reqs": rdi_dae_step_reqs, "bytes": rdi_dae_step_bytes, "zero_alloc_passed": rdi_dae_step_reqs == 0 && rdi_dae_step_bytes == 0},
        "f03_unified_rdi_fixed_40steps_output_vec_only": {"reqs": rdi_reqs, "bytes": rdi_bytes},
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
