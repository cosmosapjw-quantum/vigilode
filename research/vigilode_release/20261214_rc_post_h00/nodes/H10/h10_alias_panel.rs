//! H10 un-instrumented 4 KiB alias, row-stride padding, boundary dimension, and
//! faer transpose attribution panel.
//!
//! Strictly un-instrumented (`--profile measurement`, no global-allocator hook,
//! no per-stage Instant timers inside solver calls). Must run solo on pinned CPU.

use faer::Mat;
use rodas5p_core::{CoreResult, DenseMatrix};
use rodas5p_integrators::stage_clients::{MassDenseLuClient, MassSafetyMode};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

fn build_c8_ode(n: usize) -> (Vec<f64>, OdeProblem, Vec<f64>, Vec<f64>) {
    let dx = 1.0 / ((n - 1) as f64);
    let diff = 0.04 / (dx * dx);
    let mut mass = vec![0.0; n * n];
    for i in 0..n - 1 {
        mass[i * n + i] = 1.0;
    }
    let mut y0 = vec![0.0; n];
    for (i, slot) in y0.iter_mut().enumerate().take(n - 1) {
        let x = (i as f64) * dx;
        *slot = 0.4 + 0.3 * (std::f64::consts::PI * x).sin() + 0.1 * x;
    }
    y0[n - 1] = 0.5 * y0[0] + 0.5 * y0[n - 2];

    let fill_rhs = move |y: &[f64], out: &mut [f64]| {
        for i in 0..n - 1 {
            let yl = if i > 0 { y[i - 1] } else { y[0] };
            let yr = if i + 1 < n - 1 { y[i + 1] } else { y[n - 1] };
            out[i] = diff * (yl - 2.0 * y[i] + yr) - 0.5 * y[i] * (1.0 + 0.2 * y[i]);
        }
        out[n - 1] = y[n - 1] - 0.5 * y[0] - 0.5 * y[n - 2];
    };
    let fill_jac = move |y: &[f64], s: &mut [f64]| {
        s.fill(0.0);
        for i in 0..n - 1 {
            let row = &mut s[i * n..(i + 1) * n];
            let reac_d = -0.5 * (1.0 + 0.4 * y[i]);
            if i == 0 {
                row[0] = -diff + reac_d;
                row[1] = diff;
            } else {
                row[i - 1] = diff;
                row[i] = -2.0 * diff + reac_d;
                row[i + 1] = diff;
            }
        }
        let last = &mut s[(n - 1) * n..n * n];
        last[0] = -0.5;
        last[n - 2] = -0.5;
        last[n - 1] = 1.0;
    };

    let mut jac0 = vec![0.0; n * n];
    fill_jac(&y0, &mut jac0);

    let ode = OdeProblem::new(
        format!("h10_c8_{n}"),
        n,
        Arc::new(move |_, y, out| {
            fill_rhs(y, out);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            fill_jac(y, m.as_mut_slice());
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_jacobian_into(Arc::new(move |_, y, out: &mut DenseMatrix| {
        fill_jac(y, out.as_mut_slice());
        Ok(())
    }));

    (mass, ode, y0, jac0)
}

fn sha256_f64s(vals: &[f64]) -> String {
    let mut h = Sha256::new();
    for v in vals {
        h.update(v.to_le_bytes());
    }
    hex::encode(h.finalize())
}

fn residual_extent(row: &[f64]) -> (usize, usize) {
    let Some(lo) = row.iter().position(|v| *v != 0.0) else {
        return (0, 0);
    };
    let hi = row.iter().rposition(|v| *v != 0.0).expect("nonzero") + 1;
    (lo, hi)
}

/// Exact replica of current SafeDefault assembly + nonfinite + copy + validate_assembled_rows
/// for diagonal mass at fixed n=64 with configurable row stride (>= n).
#[inline(never)]
fn kernel_current_strided(
    n: usize,
    stride: usize,
    diag_m: &[f64],
    jac: &[f64],
    inv_h_gamma: f64,
    w: &mut [f64],
    w_asm: &mut [f64],
    w_row_norm: &mut [f64],
    span: &mut [(usize, usize)],
) -> bool {
    // 1. Assemble W = M/(h*gamma) - J
    for i in 0..n {
        let jr = &jac[i * stride..i * stride + n];
        let wr = &mut w[i * stride..i * stride + n];
        for (dst, &src) in wr.iter_mut().zip(jr.iter()) {
            *dst = -src;
        }
        wr[i] += diag_m[i] * inv_h_gamma;
    }
    // 2. Separate nonfinite scan
    for i in 0..n {
        let wr = &w[i * stride..i * stride + n];
        if wr.iter().any(|v| !v.is_finite()) {
            return false;
        }
    }
    // 3. Copy full W into w_asm (exact single slice copy as in MassDenseLuClient::factor when stride == n)
    if stride == n {
        w_asm[..n * n].copy_from_slice(&w[..n * n]);
    } else {
        for i in 0..n {
            w_asm[i * stride..i * stride + n].copy_from_slice(&w[i * stride..i * stride + n]);
        }
    }
    // 4. Validate assembled rows (exact current algorithm)
    for i in 0..n {
        let m_ii = diag_m[i];
        let mut row_max_op = 0.0_f64;
        if m_ii != 0.0 {
            let ms = m_ii * inv_h_gamma;
            if !ms.is_finite() {
                return false;
            }
            row_max_op = row_max_op.max(ms.abs());
        }
        let j_row = &jac[i * stride..i * stride + n];
        let w_row = &w_asm[i * stride..i * stride + n];
        let mut row_max_w = 0.0_f64;
        let (lo, hi) = residual_extent(w_row);
        span[i] = (lo, hi);
        row_max_op = row_max_op.max(j_row[i].abs());
        for &v in &w_row[lo..hi] {
            row_max_w = row_max_w.max(v.abs());
        }
        for &v in &j_row[lo..hi] {
            row_max_op = row_max_op.max(v.abs());
        }
        if row_max_w == 0.0 {
            return false;
        }
        w_row_norm[i] = row_max_w;
    }
    true
}

/// Fused single-pass assembly + nonfinite + span + support-only w_asm copy.
#[inline(never)]
fn kernel_fused_single_pass(
    n: usize,
    stride: usize,
    diag_m: &[f64],
    jac: &[f64],
    inv_h_gamma: f64,
    w: &mut [f64],
    w_asm: &mut [f64],
    w_row_norm: &mut [f64],
    span: &mut [(usize, usize)],
) -> bool {
    let mut first_row_err = false;
    for i in 0..n {
        let m_ii = diag_m[i];
        let ms = m_ii * inv_h_gamma;
        let jr = &jac[i * stride..i * stride + n];
        let wr = &mut w[i * stride..i * stride + n];
        let mut lo = n;
        let mut hi = 0usize;
        let mut row_max_w = 0.0_f64;
        let mut row_max_op = jr[i].abs();
        if m_ii != 0.0 {
            row_max_op = row_max_op.max(ms.abs());
        }
        for j in 0..n {
            let j_ij = jr[j];
            let w_ij = if j == i { -j_ij + ms } else { -j_ij };
            if !w_ij.is_finite() {
                return false;
            }
            wr[j] = w_ij;
            if w_ij != 0.0 {
                if lo == n {
                    lo = j;
                }
                hi = j + 1;
                let aw = w_ij.abs();
                row_max_w = row_max_w.max(aw);
                if j != i {
                    row_max_op = row_max_op.max(aw);
                }
            }
        }
        if lo < hi {
            w_asm[i * stride + lo..i * stride + hi].copy_from_slice(&wr[lo..hi]);
            span[i] = (lo, hi);
        } else {
            span[i] = (0, 0);
            first_row_err = true;
        }
        if row_max_w == 0.0 || (row_max_op > 0.0 && row_max_w <= 4.0 * (f64::EPSILON * 0.5) * row_max_op) {
            first_row_err = true;
        }
        w_row_norm[i] = row_max_w;
    }
    !first_row_err
}

/// Current FaerInPlaceLu double stride-n transpose + validate_assembled_rows.
#[inline(never)]
fn kernel_faer_current(
    n: usize,
    diag_m: &[f64],
    jac: &[f64],
    inv_h_gamma: f64,
    lu: &mut Mat<f64>,
    w_asm: &mut [f64],
    w_row_norm: &mut [f64],
    span: &mut [(usize, usize)],
) -> bool {
    for (j, &diag_val) in diag_m.iter().enumerate() {
        let col = lu.col_as_slice_mut(j);
        for (i, w_ij) in col.iter_mut().enumerate() {
            *w_ij = -jac[i * n + j];
        }
        col[j] += diag_val * inv_h_gamma;
    }
    for j in 0..n {
        let col = lu.col_as_slice(j);
        for (i, &w_ij) in col.iter().enumerate() {
            if !w_ij.is_finite() {
                return false;
            }
            w_asm[i * n + j] = w_ij;
        }
    }
    for i in 0..n {
        let m_ii = diag_m[i];
        let mut row_max_op = 0.0_f64;
        if m_ii != 0.0 {
            let ms = m_ii * inv_h_gamma;
            if !ms.is_finite() {
                return false;
            }
            row_max_op = row_max_op.max(ms.abs());
        }
        let j_row = &jac[i * n..(i + 1) * n];
        let w_row = &w_asm[i * n..(i + 1) * n];
        let (lo, hi) = residual_extent(w_row);
        span[i] = (lo, hi);
        let mut row_max_w = 0.0_f64;
        row_max_op = row_max_op.max(j_row[i].abs());
        for &v in &w_row[lo..hi] {
            row_max_w = row_max_w.max(v.abs());
        }
        for &v in &j_row[lo..hi] {
            row_max_op = row_max_op.max(v.abs());
        }
        if row_max_w == 0.0 {
            return false;
        }
        w_row_norm[i] = row_max_w;
    }
    true
}

/// Fused single-pass row scan + support-only w_asm + 16x16 tiled transpose into faer Mat.
#[inline(never)]
fn kernel_faer_tiled_fused(
    n: usize,
    diag_m: &[f64],
    jac: &[f64],
    inv_h_gamma: f64,
    lu: &mut Mat<f64>,
    w_asm: &mut [f64],
    w_row_norm: &mut [f64],
    span: &mut [(usize, usize)],
) -> bool {
    let mut first_row_err = false;
    let mut any_nonfinite = false;
    for i in 0..n {
        let m_ii = diag_m[i];
        let ms = m_ii * inv_h_gamma;
        let jr = &jac[i * n..(i + 1) * n];
        let mut lo = n;
        let mut hi = 0usize;
        let mut row_max_w = 0.0_f64;
        let mut row_max_op = jr[i].abs();
        if m_ii != 0.0 {
            row_max_op = row_max_op.max(ms.abs());
        }
        for j in 0..n {
            let j_ij = jr[j];
            let w_ij = if j == i { -j_ij + ms } else { -j_ij };
            if !w_ij.is_finite() {
                any_nonfinite = true;
            }
            if w_ij != 0.0 {
                if lo == n {
                    lo = j;
                }
                hi = j + 1;
                let aw = w_ij.abs();
                row_max_w = row_max_w.max(aw);
                if j != i {
                    row_max_op = row_max_op.max(aw);
                }
            }
        }
        if lo < hi {
            let w_row = &mut w_asm[i * n + lo..i * n + hi];
            for (k, slot) in w_row.iter_mut().enumerate() {
                let j = lo + k;
                *slot = if j == i { -jr[j] + ms } else { -jr[j] };
            }
            span[i] = (lo, hi);
        } else {
            span[i] = (0, 0);
            first_row_err = true;
        }
        if row_max_w == 0.0 || (row_max_op > 0.0 && row_max_w <= 4.0 * (f64::EPSILON * 0.5) * row_max_op) {
            first_row_err = true;
        }
        w_row_norm[i] = row_max_w;
    }
    if any_nonfinite || first_row_err {
        return false;
    }
    // 16x16 tiled transpose from row-major -jac into col-major lu + diagonal shift
    const TILE: usize = 16;
    let mut jj = 0;
    while jj < n {
        let j_end = (jj + TILE).min(n);
        let mut ii = 0;
        while ii < n {
            let i_end = (ii + TILE).min(n);
            for j in jj..j_end {
                let col = lu.col_as_slice_mut(j);
                for i in ii..i_end {
                    col[i] = -jac[i * n + j];
                }
            }
            ii += TILE;
        }
        for j in jj..j_end {
            lu.col_as_slice_mut(j)[j] += diag_m[j] * inv_h_gamma;
        }
        jj += TILE;
    }
    true
}

fn median_f64(vals: &mut [f64]) -> f64 {
    vals.sort_by(|a, b| a.total_cmp(b));
    let m = vals.len();
    if m % 2 == 1 {
        vals[m / 2]
    } else {
        0.5 * (vals[m / 2 - 1] + vals[m / 2])
    }
}

fn main() {
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };

    // =========================================================================
    // Experiment A: Fixed n=64 controlled mod 4096 address offset & stride panel
    // =========================================================================
    let n64 = 64usize;
    let (mass64, _ode64, _y064, jac64) = build_c8_ode(n64);
    let diag64: Vec<f64> = (0..n64).map(|i| mass64[i * n64 + i]).collect();
    let shifts: [f64; 14] = [
        4000.0, 2100.0, 1400.0, 950.0, 620.0, 410.0, 290.0, 210.0, 160.0, 130.0, 110.0, 95.0,
        85.0, 75.0,
    ];

    // Allocate one large slab (256 KiB = 32768 f64s) and find exact 4096-byte aligned base index.
    let mut slab = vec![0.0_f64; 32768];
    let base_addr = slab.as_ptr() as usize;
    let align_f64 = ((4096 - (base_addr & 4095)) & 4095) / 8;

    #[derive(Clone, Copy)]
    struct OffsetSpec {
        name: &'static str,
        delta_bytes: usize,
        stride: usize,
        fused: bool,
    }
    let specs = [
        OffsetSpec { name: "current_stride64_delta0", delta_bytes: 0, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta8", delta_bytes: 8, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta16", delta_bytes: 16, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta32", delta_bytes: 32, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta64", delta_bytes: 64, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta256", delta_bytes: 256, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta512", delta_bytes: 512, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta1024", delta_bytes: 1024, stride: 64, fused: false },
        OffsetSpec { name: "current_stride64_delta2048", delta_bytes: 2048, stride: 64, fused: false },
        OffsetSpec { name: "current_stride65_delta0", delta_bytes: 0, stride: 65, fused: false },
        OffsetSpec { name: "fused_stride64_delta0", delta_bytes: 0, stride: 64, fused: true },
        OffsetSpec { name: "fused_stride64_delta16", delta_bytes: 16, stride: 64, fused: true },
        OffsetSpec { name: "fused_stride64_delta512", delta_bytes: 512, stride: 64, fused: true },
    ];

    let mut exp_a_rows: Vec<Value> = Vec::new();
    let mut exp_a_by_name: std::collections::BTreeMap<&'static str, Vec<f64>> =
        std::collections::BTreeMap::new();
    let mut ref_digest_a: Option<String> = None;

    let inner_iters = 40usize;
    let mut w_row_norm = vec![0.0_f64; n64];
    let mut span = vec![(0usize, 0usize); n64];

    for block in 0..12usize {
        let m = specs.len();
        for pos in 0..m {
            let spec = specs[(block + pos) % m];
            let mat_elems = n64 * spec.stride;
            // Align each slot to a multiple of 4096 B (512 f64s), then add exact delta_bytes
            let block_f64 = ((mat_elems + 511) / 512) * 512 + 512; // >= 4096-byte spacing
            let df = spec.delta_bytes / 8;
            let idx_jac = align_f64;
            let idx_w = align_f64 + block_f64 + df;
            let idx_wasm = align_f64 + 2 * block_f64 + ((2 * df) % 512);

            // Populate strided jac
            slab[idx_jac..idx_jac + mat_elems].fill(0.0);
            for i in 0..n64 {
                slab[idx_jac + i * spec.stride..idx_jac + i * spec.stride + n64]
                    .copy_from_slice(&jac64[i * n64..(i + 1) * n64]);
            }
            slab[idx_w..idx_w + mat_elems].fill(0.0);
            slab[idx_wasm..idx_wasm + mat_elems].fill(0.0);

            let (s0, rest1) = slab.split_at_mut(idx_w);
            let jac_s = &s0[idx_jac..idx_jac + mat_elems];
            let (s1, rest2) = rest1.split_at_mut(idx_wasm - idx_w);
            let w_s = &mut s1[0..mat_elems];
            let wasm_s = &mut rest2[0..mat_elems];

            let jac_mod4k = (jac_s.as_ptr() as usize) & 4095;
            let w_mod4k = (w_s.as_ptr() as usize) & 4095;
            let wasm_mod4k = (wasm_s.as_ptr() as usize) & 4095;

            // Warmup
            for &sh in &shifts {
                let ok = if spec.fused {
                    kernel_fused_single_pass(n64, spec.stride, &diag64, jac_s, sh, w_s, wasm_s, &mut w_row_norm, &mut span)
                } else {
                    kernel_current_strided(n64, spec.stride, &diag64, jac_s, sh, w_s, wasm_s, &mut w_row_norm, &mut span)
                };
                assert!(ok);
            }

            let mut rep_ns = [0.0_f64; 3];
            for rep in 0..3 {
                let t0 = Instant::now();
                for _ in 0..inner_iters {
                    for &sh in &shifts {
                        let ok = if spec.fused {
                            kernel_fused_single_pass(n64, spec.stride, &diag64, jac_s, black_box(sh), w_s, wasm_s, &mut w_row_norm, &mut span)
                        } else {
                            kernel_current_strided(n64, spec.stride, &diag64, jac_s, black_box(sh), w_s, wasm_s, &mut w_row_norm, &mut span)
                        };
                        black_box(ok);
                    }
                }
                let ns_14 = (t0.elapsed().as_nanos() as f64) / (inner_iters as f64);
                rep_ns[rep] = ns_14;
            }
            // Verify bitwise equality of assembled active support, w_row_norm, and span!
            let mut active_vals = Vec::with_capacity(n64 * 4);
            for i in 0..n64 {
                let (lo, hi) = span[i];
                for j in lo..hi {
                    active_vals.push(wasm_s[i * spec.stride + j]);
                    assert_eq!(w_s[i * spec.stride + j].to_bits(), wasm_s[i * spec.stride + j].to_bits());
                }
                active_vals.push(w_row_norm[i]);
                active_vals.push(lo as f64);
                active_vals.push(hi as f64);
            }
            let dig = sha256_f64s(&active_vals);
            if let Some(ref r) = ref_digest_a {
                assert_eq!(r, &dig, "bitwise mismatch in Exp A at {}", spec.name);
            } else {
                ref_digest_a = Some(dig.clone());
            }

            let med = median_f64(&mut rep_ns.clone());
            exp_a_by_name.entry(spec.name).or_default().push(med);
            exp_a_rows.push(json!({
                "block": block,
                "pos": pos,
                "arm": spec.name,
                "delta_bytes": spec.delta_bytes,
                "stride": spec.stride,
                "fused": spec.fused,
                "jac_mod4k": jac_mod4k,
                "w_mod4k": w_mod4k,
                "wasm_mod4k": wasm_mod4k,
                "rep_ns_per_14_factors": rep_ns,
                "cell_median_ns": med,
                "active_digest": dig,
            }));
        }
    }

    let mut exp_a_summary = serde_json::Map::new();
    let base_med_a = median_f64(&mut exp_a_by_name["current_stride64_delta0"].clone());
    for (name, mut vals) in exp_a_by_name {
        let med = median_f64(&mut vals);
        exp_a_summary.insert(
            name.to_string(),
            json!({
                "median_ns_per_14_factors": med,
                "min_ns": vals[0],
                "max_ns": vals[vals.len() - 1],
                "ratio_vs_delta0": med / base_med_a,
            }),
        );
    }

    // =========================================================================
    // Experiment B: Boundary dimension sweep n in {60, 63, 64, 65, 66, 128, 180}
    // =========================================================================
    let dims = [60usize, 63, 64, 65, 66, 128, 180];
    let mut exp_b_summary = serde_json::Map::new();
    let mut exp_b_rows: Vec<Value> = Vec::new();

    for &n in &dims {
        let (mass, ode, y0, _jac0) = build_c8_ode(n);
        let atol_vec = vec![1.0e-8; n];

        // Observe live allocator mod-4096 offsets across 16 fresh clients
        let mut jac_mod4k_samples = Vec::with_capacity(16);
        let mut live_clients = Vec::with_capacity(16);
        for _ in 0..16 {
            let c = MassDenseLuClient::new(n, &mass).unwrap();
            jac_mod4k_samples.push((c.jacobian().as_slice().as_ptr() as usize) & 4095);
            live_clients.push(c);
        }
        drop(live_clients);

        // Warmup both modes
        for mode in [MassSafetyMode::LegacyGuard, MassSafetyMode::SafeDefault] {
            for _ in 0..3 {
                let c = Box::new(MassDenseLuClient::with_safety_mode(n, &mass, mode).unwrap());
                let res = integrate_rodas5p_fast_client_dense_observed_with_interior(
                    &ode,
                    c,
                    (0.0, 0.25),
                    &y0,
                    &adaptive,
                    &atol_vec,
                    FastInteriorControl::WFilteredEnforce,
                )
                .unwrap();
                assert!(res.partial.is_none());
            }
        }

        let mut ratios = Vec::with_capacity(12);
        let mut guard_meds = Vec::with_capacity(12);
        let mut safe_meds = Vec::with_capacity(12);
        let mut ref_witness: Option<(String, usize, u64, u64, u64)> = None;
        let mut eval_buf = vec![0.0_f64; n];

        for block in 0..12usize {
            let order = if block % 2 == 0 {
                [("legacy_guard", MassSafetyMode::LegacyGuard), ("safe_default", MassSafetyMode::SafeDefault)]
            } else {
                [("safe_default", MassSafetyMode::SafeDefault), ("legacy_guard", MassSafetyMode::LegacyGuard)]
            };
            let mut g_med = 0.0;
            let mut s_med = 0.0;
            for (pos, (mname, mode)) in order.iter().enumerate() {
                let mut reps = [0.0_f64; 3];
                for rep in 0..3 {
                    let t0 = Instant::now();
                    let c = Box::new(MassDenseLuClient::with_safety_mode(n, &mass, *mode).unwrap());
                    let res = integrate_rodas5p_fast_client_dense_observed_with_interior(
                        &ode,
                        c,
                        (0.0, 0.25),
                        &y0,
                        &adaptive,
                        &atol_vec,
                        FastInteriorControl::WFilteredEnforce,
                    )
                    .unwrap();
                    let ns = t0.elapsed().as_nanos() as f64;
                    assert!(res.partial.is_none());
                    reps[rep] = ns;

                    let mut w_vals = res.fast.observed.y.last().unwrap().clone();
                    for k in 0..=128 {
                        let t = 0.25 * (k as f64) / 128.0;
                        res.segments.evaluate_into(t, &mut eval_buf).unwrap();
                        w_vals.extend_from_slice(&eval_buf);
                    }
                    let dig = sha256_f64s(&w_vals);
                    let cnt = res.fast.observed.counters;
                    let fp = (
                        dig,
                        res.fast.attempts,
                        cnt.direct_factorizations,
                        cnt.direct_solve_calls,
                        cnt.jacobian_builds,
                    );
                    if let Some(ref r) = ref_witness {
                        assert_eq!(r, &fp, "witness/counter mismatch at n={n} mode={mname}");
                    } else {
                        ref_witness = Some(fp);
                    }
                }
                let med = median_f64(&mut reps.clone());
                if *mname == "legacy_guard" {
                    g_med = med;
                } else {
                    s_med = med;
                }
                exp_b_rows.push(json!({
                    "n": n,
                    "block": block,
                    "pos": pos,
                    "mode": mname,
                    "rep_ns": reps,
                    "cell_median_ns": med,
                }));
            }
            guard_meds.push(g_med);
            safe_meds.push(s_med);
            ratios.push(s_med / g_med);
        }

        let r_med = median_f64(&mut ratios.clone());
        let g_med = median_f64(&mut guard_meds.clone());
        let s_med = median_f64(&mut safe_meds.clone());
        let (dig, attempts, facs, solves, jacs) = ref_witness.unwrap();
        let mut r_sorted = ratios.clone();
        r_sorted.sort_by(|a, b| a.total_cmp(b));
        exp_b_summary.insert(
            n.to_string(),
            json!({
                "in_place_small_lu": n <= 64,
                "witness_sha256": dig,
                "attempts": attempts,
                "direct_factorizations": facs,
                "direct_solve_calls": solves,
                "jacobian_builds": jacs,
                "legacy_guard_median_ns": g_med,
                "safe_default_median_ns": s_med,
                "overhead_ns": s_med - g_med,
                "safe_over_guard_ratio_median": r_med,
                "safe_over_guard_ratio_min": r_sorted[0],
                "safe_over_guard_ratio_max": r_sorted[r_sorted.len() - 1],
                "jac_mod4k_samples": jac_mod4k_samples,
            }),
        );
    }

    // =========================================================================
    // Experiment C: FaerInPlaceLu stride-n double-transpose vs 16x16 tiled+fused
    // =========================================================================
    let mut exp_c_summary = serde_json::Map::new();
    for &(n, n_facs) in &[(65usize, 14usize), (180usize, 21usize)] {
        let (mass, _ode, _y0, jac) = build_c8_ode(n);
        let diag: Vec<f64> = (0..n).map(|i| mass[i * n + i]).collect();
        let mut lu = Mat::<f64>::zeros(n, n);
        let mut w_asm = vec![0.0_f64; n * n];
        let mut w_norm = vec![0.0_f64; n];
        let mut span_c = vec![(0usize, 0usize); n];
        let c_iters = if n == 65 { 30 } else { 10 };

        // Verify bitwise identity between current and tiled+fused!
        assert!(kernel_faer_current(n, &diag, &jac, 500.0, &mut lu, &mut w_asm, &mut w_norm, &mut span_c));
        let mut lu_bits_cur = Vec::with_capacity(n * n);
        for j in 0..n {
            lu_bits_cur.extend_from_slice(lu.col_as_slice(j));
        }
        let dig_cur = sha256_f64s(&lu_bits_cur);
        let norm_cur = w_norm.clone();
        let span_cur = span_c.clone();

        lu.fill(0.0);
        w_asm.fill(0.0);
        assert!(kernel_faer_tiled_fused(n, &diag, &jac, 500.0, &mut lu, &mut w_asm, &mut w_norm, &mut span_c));
        let mut lu_bits_new = Vec::with_capacity(n * n);
        for j in 0..n {
            lu_bits_new.extend_from_slice(lu.col_as_slice(j));
        }
        let dig_new = sha256_f64s(&lu_bits_new);
        assert_eq!(dig_cur, dig_new, "faer lu bitwise mismatch at n={n}");
        assert_eq!(norm_cur, w_norm, "w_norm mismatch at n={n}");
        assert_eq!(span_cur, span_c, "span mismatch at n={n}");

        let mut cur_meds = Vec::with_capacity(12);
        let mut new_meds = Vec::with_capacity(12);
        let mut ratios = Vec::with_capacity(12);
        for block in 0..12 {
            let mut cm = 0.0;
            let mut nm = 0.0;
            for &is_new in if block % 2 == 0 { &[false, true] } else { &[true, false] } {
                let mut reps = [0.0_f64; 3];
                for rep in 0..3 {
                    let t0 = Instant::now();
                    for _ in 0..c_iters {
                        for k in 0..n_facs {
                            let sh = shifts[k % shifts.len()];
                            let ok = if is_new {
                                kernel_faer_tiled_fused(n, &diag, &jac, black_box(sh), &mut lu, &mut w_asm, &mut w_norm, &mut span_c)
                            } else {
                                kernel_faer_current(n, &diag, &jac, black_box(sh), &mut lu, &mut w_asm, &mut w_norm, &mut span_c)
                            };
                            black_box(ok);
                        }
                    }
                    reps[rep] = (t0.elapsed().as_nanos() as f64) / (c_iters as f64);
                }
                let med = median_f64(&mut reps.clone());
                if is_new { nm = med; } else { cm = med; }
            }
            cur_meds.push(cm);
            new_meds.push(nm);
            ratios.push(nm / cm);
        }
        exp_c_summary.insert(
            n.to_string(),
            json!({
                "factor_calls": n_facs,
                "lu_sha256": dig_cur,
                "current_double_transpose_ns": median_f64(&mut cur_meds),
                "tiled_fused_support_only_ns": median_f64(&mut new_meds),
                "speedup_ratio_new_over_cur": median_f64(&mut ratios),
                "saved_ns": median_f64(&mut cur_meds) - median_f64(&mut new_meds),
            }),
        );
    }

    let out = json!({
        "schema": "vigilode-h10-alias-panel-raw-v1",
        "exp_a_fixed_n64_mod4096_and_stride": {
            "n": n64,
            "active_support_digest": ref_digest_a,
            "summary": exp_a_summary,
            "rows": exp_a_rows,
        },
        "exp_b_boundary_dimension_sweep": {
            "summary": exp_b_summary,
            "rows": exp_b_rows,
        },
        "exp_c_faer_transpose_isolation": exp_c_summary,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
