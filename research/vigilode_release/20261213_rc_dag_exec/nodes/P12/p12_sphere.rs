//! P12 (`sphere`: Sphere r=1) standalone native Rust spherical-harmonic oracle & diagnostic study
//! for VIGILODE-RC-PRODUCTION-DAG.
//!
//! Strictly evaluates ONLY the frozen radius-1 `SphereLaplacian` (`rodas5p_integrators::mol`).
//! NEVER imports or substitutes opt-in radius-2 `SphereLaplacian4Fv` to claim r=1 `c2` passes.

use std::env;
use std::f64::consts::PI;
use std::fs;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_integrators::mol::{
    MolOperator, SphereGrid, SphereLaplacian, certify_weighted_self_adjoint, ode_problem,
};
use rodas5p_integrators::stage_clients::krylov::{
    KrylovStageClient, PerStageGmresOptions, StageStoppingRule,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, OutputSchedule, integrate_rodas5p_fast_client_observed_with_atol,
};
use serde_json::{Value, json};

const RADIUS: f64 = 2.0;
const DIFFUSIVITY: f64 = 0.5;

fn lcg(seed: &mut u64) -> f64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 11) as f64 / (1u64 << 53) as f64
}

fn neumaier(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut c) = (0.0f64, 0.0f64);
    for v in values {
        let t = sum + v;
        if sum.abs() >= v.abs() {
            c += (sum - t) + v;
        } else {
            c += (v - t) + sum;
        }
        sum = t;
    }
    sum + c
}

fn orders_base(e: &[f64], factor: f64) -> Vec<f64> {
    e.windows(2)
        .map(|w| (w[0] / w[1]).ln() / factor.ln())
        .collect()
}

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |m, x| m.max(x.abs()))
}

fn apply(op: &dyn MolOperator, u: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; u.len()];
    op.apply_into(0.0, u, &mut out).unwrap();
    out
}

fn assemble(op: &dyn MolOperator, u: &[f64]) -> Vec<f64> {
    let mut values = vec![0.0; op.structure().pattern().nnz()];
    op.jacobian_values_into(0.0, u, &mut values).unwrap();
    values
}

fn csc_products(op: &dyn MolOperator, values: &[f64], v: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let p = op.structure().pattern();
    let n = p.dimension();
    let (mut jv, mut abs) = (vec![0.0; n], vec![0.0; n]);
    for col in 0..n {
        for k in p.col_ptr()[col]..p.col_ptr()[col + 1] {
            let row = p.row_idx()[k];
            jv[row] += values[k] * v[col];
            abs[row] += (values[k] * v[col]).abs();
        }
    }
    (jv, abs)
}

fn conservation(op: &dyn MolOperator, u: &[f64]) -> (f64, f64) {
    let w = op.structure().weights();
    let f = apply(op, u);
    let values = assemble(op, u);
    let (_, abs) = csc_products(op, &values, u);
    let total = neumaier(f.iter().zip(w).map(|(a, b)| a * b));
    let scale = neumaier(abs.iter().zip(w).map(|(a, b)| a * b));
    (total.abs() / scale, total.abs())
}

#[derive(Clone, Copy)]
struct HarmonicSpec {
    name: &'static str,
    degree: usize,
    order_m: usize,
    frozen_core: bool,
    eval: fn(f64, f64) -> f64,
}

fn all_harmonics() -> [HarmonicSpec; 9] {
    [
        // Exact 5 frozen harmonics from mol_sphere_contracts.rs
        HarmonicSpec {
            name: "Y10",
            degree: 1,
            order_m: 0,
            frozen_core: true,
            eval: |t, _| t.cos(),
        },
        HarmonicSpec {
            name: "Y20",
            degree: 2,
            order_m: 0,
            frozen_core: true,
            eval: |t, _| 1.5 * t.cos().powi(2) - 0.5,
        },
        HarmonicSpec {
            name: "Y11",
            degree: 1,
            order_m: 1,
            frozen_core: true,
            eval: |t, p| t.sin() * p.cos(),
        },
        HarmonicSpec {
            name: "Y21",
            degree: 2,
            order_m: 1,
            frozen_core: true,
            eval: |t, p| t.sin() * t.cos() * p.cos(),
        },
        HarmonicSpec {
            name: "Y22",
            degree: 2,
            order_m: 2,
            frozen_core: true,
            eval: |t, p| t.sin().powi(2) * (2.0 * p).cos(),
        },
        // Extended l=3 harmonics verifying the general |m| polar-cap law
        HarmonicSpec {
            name: "Y30",
            degree: 3,
            order_m: 0,
            frozen_core: false,
            eval: |t, _| 0.5 * (5.0 * t.cos().powi(3) - 3.0 * t.cos()),
        },
        HarmonicSpec {
            name: "Y31",
            degree: 3,
            order_m: 1,
            frozen_core: false,
            eval: |t, p| t.sin() * (5.0 * t.cos().powi(2) - 1.0) * p.cos(),
        },
        HarmonicSpec {
            name: "Y32",
            degree: 3,
            order_m: 2,
            frozen_core: false,
            eval: |t, p| t.sin().powi(2) * t.cos() * (2.0 * p).cos(),
        },
        HarmonicSpec {
            name: "Y33",
            degree: 3,
            order_m: 3,
            frozen_core: false,
            eval: |t, p| t.sin().powi(3) * (3.0 * p).cos(),
        },
    ]
}

fn field(grid: &SphereGrid, f: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    (0..grid.count())
        .map(|cell| {
            let (t, p) = grid.centre(cell);
            f(t, p)
        })
        .collect()
}

fn analytic_eigenvalue(degree: usize) -> f64 {
    let l = degree as f64;
    -DIFFUSIVITY * l * (l + 1.0) / (RADIUS * RADIUS)
}

/// Evaluate a full ladder of grids `nt` with `np = 2 * nt` on all harmonics, separating:
/// - pole ring (ring 0, nt-1)
/// - transition ring 1 (ring 1, nt-2)
/// - transition ring 2 (ring 2, nt-3)
/// - frozen sampled band [pi/6, 5 pi/6] max error + exact argmax colatitude & boundary flag
/// - area-weighted band L2 error on [pi/6, 5 pi/6]
/// - area-weighted global L2 error
/// - global Linf error
/// - per-harmonic conservation defect
fn run_ladder(label: &str, ladder: &[usize], refine_factor: f64, modes: &[HarmonicSpec]) -> Value {
    let nm = modes.len();
    let mut pole_err = vec![Vec::new(); nm];
    let mut trans1_err = vec![Vec::new(); nm];
    let mut trans2_err = vec![Vec::new(); nm];
    let mut band_err = vec![Vec::new(); nm];
    let mut band_l2_err = vec![Vec::new(); nm];
    let mut weighted_l2_err = vec![Vec::new(); nm];
    let mut global_linf_err = vec![Vec::new(); nm];
    let mut cons_rel = vec![Vec::new(); nm];
    let mut cons_abs = vec![Vec::new(); nm];
    let mut band_argmax_details = vec![Vec::new(); nm];
    let mut levels = Vec::new();

    for &nt in ladder {
        let np = 2 * nt;
        let grid = SphereGrid::new(nt, np, RADIUS).unwrap();
        let op = SphereLaplacian::new(grid.clone(), DIFFUSIVITY).unwrap();
        let w = op.structure().weights().to_vec();
        let dtheta = grid.dtheta();

        let mut band_cells = 0usize;
        let mut first_band_ring = None;
        let mut last_band_ring = None;
        for ring in 0..nt {
            let theta = (ring as f64 + 0.5) * dtheta;
            if (PI / 6.0..=5.0 * PI / 6.0).contains(&theta) {
                band_cells += np;
                if first_band_ring.is_none() {
                    first_band_ring = Some(ring);
                }
                last_band_ring = Some(ring);
            }
        }
        let fbr = first_band_ring.unwrap();
        let lbr = last_band_ring.unwrap();
        let first_band_theta = (fbr as f64 + 0.5) * dtheta;
        let boundary_offset_dtheta = (first_band_theta - PI / 6.0) / dtheta;

        levels.push(json!({
            "rings": nt,
            "longitudes": np,
            "dtheta_rad": dtheta,
            "dphi_rad": grid.dphi(),
            "band_cells": band_cells,
            "first_band_ring": fbr,
            "last_band_ring": lbr,
            "first_band_theta_rad": first_band_theta,
            "first_band_theta_deg": first_band_theta.to_degrees(),
            "boundary_offset_in_dtheta": boundary_offset_dtheta,
            "nt_mod_6": nt % 6,
            "pole_ring_theta_rad": 0.5 * dtheta,
            "trans1_ring_theta_rad": 1.5 * dtheta,
            "trans2_ring_theta_rad": 2.5 * dtheta,
        }));

        for (m, spec) in modes.iter().enumerate() {
            let y = field(&grid, spec.eval);
            let ly = apply(&op, &y);
            let lambda = analytic_eigenvalue(spec.degree);
            let scale = lambda.abs() * max_abs(&y);

            let mut pole = 0.0f64;
            let mut trans1 = 0.0f64;
            let mut trans2 = 0.0f64;
            let mut band = -1.0f64;
            let mut band_argmax_ring = 0usize;
            let mut band_argmax_theta = 0.0f64;
            let mut global_linf = 0.0f64;

            let mut band_num_terms = Vec::with_capacity(band_cells);
            let mut band_den_terms = Vec::with_capacity(band_cells);

            for cell in 0..grid.count() {
                let (t, _) = grid.centre(cell);
                let ring = cell / np;
                let e = (ly[cell] - lambda * y[cell]).abs() / scale;
                global_linf = global_linf.max(e);
                if ring == 0 || ring + 1 == nt {
                    pole = pole.max(e);
                }
                if ring == 1 || ring + 2 == nt {
                    trans1 = trans1.max(e);
                }
                if ring == 2 || ring + 3 == nt {
                    trans2 = trans2.max(e);
                }
                if (PI / 6.0..=5.0 * PI / 6.0).contains(&t) {
                    if e > band {
                        band = e;
                        band_argmax_ring = ring;
                        band_argmax_theta = t;
                    }
                    band_num_terms.push(w[cell] * (ly[cell] - lambda * y[cell]).powi(2));
                    band_den_terms.push(w[cell] * (lambda * y[cell]).powi(2));
                }
            }

            let band_l2 = (neumaier(band_num_terms.into_iter())
                / neumaier(band_den_terms.into_iter()))
            .sqrt();
            let num = neumaier(
                ly.iter()
                    .zip(&y)
                    .zip(&w)
                    .map(|((a, b), c)| c * (a - lambda * b).powi(2)),
            );
            let den = neumaier(y.iter().zip(&w).map(|(b, c)| c * (lambda * b).powi(2)));
            let wl2 = (num / den).sqrt();
            let (c_rel, c_abs) = conservation(&op, &y);

            pole_err[m].push(pole);
            trans1_err[m].push(trans1);
            trans2_err[m].push(trans2);
            band_err[m].push(band);
            band_l2_err[m].push(band_l2);
            weighted_l2_err[m].push(wl2);
            global_linf_err[m].push(global_linf);
            cons_rel[m].push(c_rel);
            cons_abs[m].push(c_abs);
            band_argmax_details[m].push(json!({
                "rings": nt,
                "argmax_ring": band_argmax_ring,
                "argmax_theta_rad": band_argmax_theta,
                "argmax_theta_deg": band_argmax_theta.to_degrees(),
                "is_band_boundary_ring": band_argmax_ring == fbr || band_argmax_ring == lbr,
                "band_error": band,
            }));
        }
    }

    let mut rows = Vec::new();
    for (m, spec) in modes.iter().enumerate() {
        let bo = orders_base(&band_err[m], refine_factor);
        let po = orders_base(&pole_err[m], refine_factor);
        let t1o = orders_base(&trans1_err[m], refine_factor);
        let t2o = orders_base(&trans2_err[m], refine_factor);
        let bl2o = orders_base(&band_l2_err[m], refine_factor);
        let wl2o = orders_base(&weighted_l2_err[m], refine_factor);
        let glinfo = orders_base(&global_linf_err[m], refine_factor);

        // Frozen c2 rule applies strictly to the first 4 levels [16, 32, 64, 128] on pow2
        let frozen_band_orders: Vec<f64> = bo.iter().take(3).copied().collect();
        let frozen_band_pass = frozen_band_orders.iter().all(|&x| x >= 1.9);

        rows.push(json!({
            "mode": spec.name,
            "degree": spec.degree,
            "order_m": spec.order_m,
            "axisymmetric": spec.order_m == 0,
            "frozen_core": spec.frozen_core,
            "analytic_eigenvalue": analytic_eigenvalue(spec.degree),
            "pole_ring_errors": pole_err[m],
            "pole_ring_orders": po,
            "transition_ring1_errors": trans1_err[m],
            "transition_ring1_orders": t1o,
            "transition_ring2_errors": trans2_err[m],
            "transition_ring2_orders": t2o,
            "band_errors": band_err[m],
            "band_orders": bo,
            "frozen_3step_band_pass_ge_1p9": frozen_band_pass,
            "all_step_band_pass_ge_1p9": bo.iter().all(|&x| x >= 1.9),
            "band_argmax_details": band_argmax_details[m],
            "band_weighted_l2_errors": band_l2_err[m],
            "band_weighted_l2_orders": bl2o,
            "weighted_l2_errors": weighted_l2_err[m],
            "weighted_l2_orders": wl2o,
            "global_linf_errors": global_linf_err[m],
            "global_linf_orders": glinfo,
            "conservation_rel_defects": cons_rel[m],
            "conservation_abs_defects": cons_abs[m],
        }));
    }

    json!({
        "label": label,
        "radius": RADIUS,
        "diffusivity": DIFFUSIVITY,
        "refine_factor": refine_factor,
        "levels": levels,
        "rows": rows,
    })
}

/// Exact fixed-point nested refinement on factor-3 ladder [18, 54, 162] with np = 2*nt.
/// Every coarse cell centre (i + 0.5)*pi/18, (j + 0.5)*2*pi/36 is an EXACT cell centre
/// of the 54x108 and 162x324 grids, eliminating ALL moving-boundary discretization jitter!
fn run_exact_nested_factor3(modes: &[HarmonicSpec]) -> Value {
    let base_nt = 18usize;
    let base_np = 36usize;
    let factors = [1usize, 3usize, 9usize];
    let base_grid = SphereGrid::new(base_nt, base_np, RADIUS).unwrap();

    // Collect exact fixed interior band cell indices on the base 18x36 grid
    let mut base_band_coords: Vec<(usize, usize, f64, f64)> = Vec::new();
    for ring in 0..base_nt {
        for j in 0..base_np {
            let cell = ring * base_np + j;
            let (t, p) = base_grid.centre(cell);
            if (PI / 6.0..=5.0 * PI / 6.0).contains(&t) {
                base_band_coords.push((ring, j, t, p));
            }
        }
    }

    let nm = modes.len();
    let mut fixed_pt_max_err = vec![Vec::new(); nm];
    let mut max_coord_mismatch = 0.0f64;

    for &fac in &factors {
        let nt = base_nt * fac;
        let np = base_np * fac;
        let grid = SphereGrid::new(nt, np, RADIUS).unwrap();
        let op = SphereLaplacian::new(grid.clone(), DIFFUSIVITY).unwrap();

        for (m, spec) in modes.iter().enumerate() {
            let y = field(&grid, spec.eval);
            let ly = apply(&op, &y);
            let lambda = analytic_eigenvalue(spec.degree);
            // Fixed analytic normalization scale (independent of grid sampling!)
            let scale = lambda.abs() * max_abs(&y);
            let mut max_e = 0.0f64;
            for &(br, bj, bt, bp) in &base_band_coords {
                let fr = br * fac + (fac - 1) / 2;
                let fj = bj * fac + (fac - 1) / 2;
                let fcell = fr * np + fj;
                let (ft, fp) = grid.centre(fcell);
                max_coord_mismatch = max_coord_mismatch.max((ft - bt).abs()).max((fp - bp).abs());
                let e = (ly[fcell] - lambda * y[fcell]).abs() / scale;
                max_e = max_e.max(e);
            }
            fixed_pt_max_err[m].push(max_e);
        }
    }

    let mut rows = Vec::new();
    for (m, spec) in modes.iter().enumerate() {
        let ord = orders_base(&fixed_pt_max_err[m], 3.0);
        rows.push(json!({
            "mode": spec.name,
            "degree": spec.degree,
            "order_m": spec.order_m,
            "fixed_point_band_errors": fixed_pt_max_err[m],
            "fixed_point_band_orders_log3": ord,
            "all_orders_ge_1p99": ord.iter().all(|&x| x >= 1.99),
        }));
    }

    json!({
        "description": "Exact cell-centre nested refinement (nt = 18, 54, 162; np = 2*nt) evaluating pointwise truncation error at the exact same physical (theta, phi) points in [pi/6, 5*pi/6]",
        "ladder_rings": [18, 54, 162],
        "fixed_band_points": base_band_coords.len(),
        "max_coordinate_mismatch_rad": max_coord_mismatch,
        "rows": rows,
    })
}

/// Vary azimuthal resolution np = mult * nt at fixed nt to prove Y11/Y21 pole-ring 1st-order
/// error is intrinsic to r=1 polar-cap geometry and worsens (0.125*d -> 5/24*d) as dphi -> 0.
fn run_aspect_ratio_diagnostic() -> Value {
    let modes = all_harmonics();
    let y11 = modes[2];
    let y21 = modes[3];
    let mut rows = Vec::new();
    for &mult in &[2usize, 4usize, 8usize] {
        let mut y11_pole = Vec::new();
        let mut y21_pole = Vec::new();
        for &nt in &[16usize, 32usize, 64usize] {
            let np = mult * nt;
            let grid = SphereGrid::new(nt, np, RADIUS).unwrap();
            let op = SphereLaplacian::new(grid.clone(), DIFFUSIVITY).unwrap();
            for (spec, out_vec) in [(y11, &mut y11_pole), (y21, &mut y21_pole)] {
                let y = field(&grid, spec.eval);
                let ly = apply(&op, &y);
                let lambda = analytic_eigenvalue(spec.degree);
                let scale = lambda.abs() * max_abs(&y);
                let mut pole = 0.0f64;
                for cell in 0..grid.count() {
                    let ring = cell / np;
                    if ring == 0 || ring + 1 == nt {
                        let e = (ly[cell] - lambda * y[cell]).abs() / scale;
                        pole = pole.max(e);
                    }
                }
                out_vec.push(pole);
            }
        }
        rows.push(json!({
            "np_over_nt": mult,
            "rings_ladder": [16, 32, 64],
            "Y11_pole_errors": y11_pole,
            "Y11_pole_orders": orders_base(&y11_pole, 2.0),
            "Y11_pole_err_over_dtheta_at_64": y11_pole[2] / (PI / 64.0),
            "Y21_pole_errors": y21_pole,
            "Y21_pole_orders": orders_base(&y21_pole, 2.0),
            "Y21_pole_err_over_dtheta_at_64": y21_pole[2] / (PI / 64.0),
        }));
    }
    json!({
        "description": "Azimuthal aspect ratio sweep proving Y11/Y21 pole-ring first-order error is intrinsic to r=1 polar-cap geometry (lim_{dphi->0} Y11 pole coeff = 5/24 = 0.208333 > 1/8 = 0.125 at np=2*nt)",
        "rows": rows,
    })
}

/// Exact replay of C3 conservation contract from mol_sphere_contracts.rs
fn run_c3_conservation_replay() -> Value {
    let mut rows = Vec::new();
    let mut worst = 0.0f64;
    for nt in [16usize, 32, 64, 128, 256] {
        let grid = SphereGrid::new(nt, 2 * nt, RADIUS).unwrap();
        let op = SphereLaplacian::new(grid.clone(), DIFFUSIVITY).unwrap();
        assert!(op.structure().is_conservative());
        let mut seed = 0x5bea_0000 + nt as u64;
        let random: Vec<f64> = (0..grid.count()).map(|_| 0.5 + lcg(&mut seed)).collect();
        let smooth = field(&grid, |t, p| {
            1.0 + (1.5 * t.cos().powi(2) - 0.5)
                + 0.5 * t.sin() * p.cos()
                + 0.25 * t.sin().powi(2) * (2.0 * p).cos()
        });
        for (name, u) in [("random", &random), ("smooth", &smooth)] {
            let (defect, absolute) = conservation(&op, u);
            if nt <= 128 {
                worst = worst.max(defect);
            }
            rows.push(json!({
                "rings": nt,
                "field": name,
                "defect": defect,
                "absolute": absolute,
                "in_frozen_ladder": nt <= 128,
            }));
        }
    }
    json!({
        "rows": rows,
        "frozen_max_defect": worst,
        "rule": "defect <= 1e-12",
        "pass": worst <= 1e-12,
    })
}

/// Exact replay of C4-C6 JVP, structure, weights, weighted self-adjoint NSD certificate,
/// plus constructor refusal checks.
fn run_c4_c5_c6_contracts() -> Value {
    let mut rows = Vec::new();
    let mut ok = true;
    for (nt, np) in [(8usize, 16usize), (5, 7), (4, 2), (16, 32), (32, 64)] {
        let grid = SphereGrid::new(nt, np, RADIUS).unwrap();
        let op = SphereLaplacian::new(grid.clone(), DIFFUSIVITY).unwrap();
        let n = op.dimension();
        let mut seed = 99 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.5 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
        let mut jvp = vec![0.0; n];
        op.jvp_into(0.0, &u, &v, &mut jvp).unwrap();
        let bitwise = apply(&op, &v)
            .iter()
            .zip(&jvp)
            .all(|(a, b)| a.to_bits() == b.to_bits());
        let values = assemble(&op, &u);
        let (jv, abs) = csc_products(&op, &values, &v);
        let scale = max_abs(&abs);
        let csc = jv
            .iter()
            .zip(&jvp)
            .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
            / scale;
        let delta = 1e-6 * max_abs(&u).max(1.0) / max_abs(&v);
        let up: Vec<f64> = u.iter().zip(&v).map(|(a, b)| a + delta * b).collect();
        let um: Vec<f64> = u.iter().zip(&v).map(|(a, b)| a - delta * b).collect();
        let (fp, fm) = (apply(&op, &up), apply(&op, &um));
        let fd = fp.iter().zip(&fm).zip(&jvp).fold(0.0f64, |m, ((a, b), c)| {
            m.max(((a - b) / (2.0 * delta) - c).abs())
        }) / scale;
        let s = op.structure();
        let p = s.pattern();
        let (lower, upper) = s.bandwidth();

        // Check full pattern against dense JVP columns only up to n <= 512 (exact frozen cases are 128, 35, 8; 16x32=512)
        let mut outside = 0.0f64;
        if n <= 512 {
            let mut e = vec![0.0; n];
            let mut col = vec![0.0; n];
            for j in 0..n {
                e.fill(0.0);
                e[j] = 1.0;
                op.jvp_into(0.0, &u, &e, &mut col).unwrap();
                for (i, &value) in col.iter().enumerate() {
                    if value != 0.0 && p.position(i, j).is_none() {
                        outside = outside.max(value.abs());
                    }
                }
            }
        }
        let inside = (0..n).all(|c| {
            (p.col_ptr()[c]..p.col_ptr()[c + 1]).all(|k| {
                let r = p.row_idx()[k];
                r <= c + lower && c <= r + upper
            })
        });
        let weights_positive = s.weights().iter().all(|w| w.is_finite() && *w > 0.0);
        let area = 4.0 * PI * RADIUS * RADIUS;
        let weight_error = (neumaier(s.weights().iter().copied()) - area).abs() / area;
        let certificate = certify_weighted_self_adjoint(&op);
        let (cert_ok, cert_sym, cert_diss, cert_tol) = match &certificate {
            Ok(c) => (
                true,
                Some(c.symmetry_defect),
                Some(c.dissipativity_margin),
                Some(c.tolerance),
            ),
            Err(_) => (false, None, None, None),
        };
        let w = s.weights();
        let dot = |a: &[f64], b: &[f64]| -> f64 { (0..n).map(|i| w[i] * a[i] * b[i]).sum() };
        let (lu, lv) = (apply(&op, &u), apply(&op, &v));
        let sym = (dot(&u, &lv) - dot(&v, &lu)).abs()
            / (dot(&u, &u).sqrt() * dot(&lv, &lv).sqrt()
                + dot(&v, &v).sqrt() * dot(&lu, &lu).sqrt());
        let rayleigh = dot(&v, &lv) / dot(&v, &v);
        let constant = max_abs(&apply(&op, &vec![1.0; n]));
        let row_ok = bitwise
            && csc <= 1e-12
            && fd <= 1e-6
            && outside == 0.0
            && inside
            && s.stencil_radius() == 1
            && weights_positive
            && weight_error <= 1e-12
            && cert_ok
            && sym <= 1e-12
            && rayleigh <= 0.0
            && constant == 0.0;
        ok &= row_ok;
        rows.push(json!({
            "rings": nt,
            "longitudes": np,
            "n": n,
            "in_frozen_test": matches!((nt, np), (8, 16) | (5, 7) | (4, 2)),
            "jvp_equals_apply_bitwise": bitwise,
            "csc_relative_defect": csc,
            "fd_relative_defect": fd,
            "largest_entry_outside_pattern": outside,
            "pattern_inside_bandwidth": inside,
            "bandwidth": [lower, upper],
            "stencil_radius": s.stencil_radius(),
            "weights_positive": weights_positive,
            "weight_sum_relative_error": weight_error,
            "certificate_ok": cert_ok,
            "certificate_symmetry_defect": cert_sym,
            "certificate_dissipativity_margin": cert_diss,
            "certificate_tolerance": cert_tol,
            "certificate_debug": format!("{certificate:?}"),
            "random_symmetry_defect": sym,
            "random_rayleigh": rayleigh,
            "constant_mode_max": constant,
            "pass": row_ok,
        }));
    }

    let invalid_grid = SphereGrid::new(8, 16, 1.0).unwrap();
    let refusal_checks = json!({
        "rings_lt_2_refused": SphereGrid::new(1, 8, 1.0).is_err(),
        "longitudes_lt_2_refused": SphereGrid::new(8, 1, 1.0).is_err(),
        "zero_radius_refused": SphereGrid::new(8, 16, 0.0).is_err(),
        "inf_radius_refused": SphereGrid::new(8, 16, f64::INFINITY).is_err(),
        "neg_diffusivity_refused": SphereLaplacian::new(invalid_grid.clone(), -1.0).is_err(),
        "nan_diffusivity_refused": SphereLaplacian::new(invalid_grid, f64::NAN).is_err(),
    });
    let all_refused = refusal_checks
        .as_object()
        .unwrap()
        .values()
        .all(|v| v.as_bool() == Some(true));

    json!({
        "rows": rows,
        "pass": ok,
        "constructor_refusal_checks": refusal_checks,
        "constructor_refusals_all_pass": all_refused,
    })
}

/// Integrate u_t = D Delta_S u on [0, t_end] using VigilODE's native 5th-order stiffly accurate
/// RODAS5P driver with periodic longitude line-tridiagonal right preconditioner (axis 0).
fn integrate_sphere_rodas5p(
    op: Arc<SphereLaplacian>,
    y0: &[f64],
    t_end: f64,
    rtol: f64,
    atol_scalar: f64,
    stage_rtol: f64,
    stage_atol: f64,
) -> (Vec<f64>, usize, usize, u64, u64) {
    let dyn_op: Arc<dyn MolOperator> = op.clone();
    let problem = ode_problem(dyn_op.clone()).unwrap();
    let rule = StageStoppingRule::new(stage_rtol, stage_atol).unwrap();
    let opts = PerStageGmresOptions {
        restart: 60,
        max_arnoldi: 600,
        in_cycle_exit: true,
        recompute_final: true,
    };
    let client = KrylovStageClient::per_stage_line(dyn_op, 0, rule, opts).unwrap();
    let cfg = AdaptiveStepConfig {
        rtol,
        atol: atol_scalar,
        initial_step: (t_end / 10.0).min(0.05),
        min_step: 1e-14,
        max_step: t_end,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, t_end]).unwrap();
    let atol_vec = vec![atol_scalar; y0.len()];
    let (res, partial, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &problem,
        Box::new(client),
        (0.0, t_end),
        y0,
        &cfg,
        &schedule,
        &atol_vec,
    )
    .unwrap();
    assert!(
        res.observed.success && partial.is_none(),
        "RODAS5P sphere integration failed: {} (partial={:?})",
        res.observed.message,
        partial
    );
    let y_end = res.observed.y.last().unwrap().clone();
    (
        y_end,
        res.accepted_steps,
        res.rejected_steps,
        res.observed.counters.linear_iterations,
        res.observed.counters.preconditioner_apps,
    )
}

fn pde_error_metrics(
    grid: &SphereGrid,
    w: &[f64],
    y_num: &[f64],
    y_ref: &[f64],
) -> (f64, f64, f64, f64, f64) {
    let nt = grid.rings();
    let np = grid.longitudes();
    let scale = max_abs(y_ref).max(1e-30);
    let mut band = 0.0f64;
    let mut pole = 0.0f64;
    let mut trans1 = 0.0f64;
    let mut linf = 0.0f64;
    for cell in 0..grid.count() {
        let (t, _) = grid.centre(cell);
        let ring = cell / np;
        let e = (y_num[cell] - y_ref[cell]).abs() / scale;
        linf = linf.max(e);
        if (PI / 6.0..=5.0 * PI / 6.0).contains(&t) {
            band = band.max(e);
        }
        if ring == 0 || ring + 1 == nt {
            pole = pole.max(e);
        }
        if ring == 1 || ring + 2 == nt {
            trans1 = trans1.max(e);
        }
    }
    let num = neumaier(
        y_num
            .iter()
            .zip(y_ref)
            .zip(w)
            .map(|((a, b), c)| c * (a - b).powi(2)),
    );
    let den = neumaier(y_ref.iter().zip(w).map(|(b, c)| c * b.powi(2)));
    let wl2 = (num / den).sqrt();
    (band, pole, trans1, wl2, linf)
}

/// Spatial vs temporal refinement separation using native 5th-order RODAS5P on SphereLaplacian.
fn run_spatial_vs_temporal_separation() -> Value {
    let modes = all_harmonics();
    let t_end = 0.5f64;
    let t_short = 0.01f64;

    // 1. Temporal refinement sweep at fixed spatial grid (nt=16 and nt=32) for Y10, Y20, Y11
    let mut temporal_sweeps = Vec::new();
    for &nt in &[16usize, 32usize] {
        let np = 2 * nt;
        let grid = SphereGrid::new(nt, np, RADIUS).unwrap();
        let op = Arc::new(SphereLaplacian::new(grid.clone(), DIFFUSIVITY).unwrap());
        let w = op.structure().weights().to_vec();
        let dtheta = grid.dtheta();

        for &idx in &[0usize, 1usize, 2usize] {
            let spec = modes[idx];
            let y0 = field(&grid, spec.eval);
            let lambda = analytic_eigenvalue(spec.degree);
            let exact_pde: Vec<f64> = y0.iter().map(|&v| v * (lambda * t_end).exp()).collect();

            // High-precision semi-discrete reference (rtol=1e-13, atol=1e-15)
            // For Y10, we ALSO verify against exact analytical semi-discrete eigenvector formula!
            let (ref_ode, ref_steps, _, _, _) =
                integrate_sphere_rodas5p(op.clone(), &y0, t_end, 1e-13, 1e-15, 1e-14, 1e-15);

            let y10_analytic_ode_defect = if spec.name == "Y10" {
                let lambda_h = lambda * dtheta.sin() / dtheta;
                let exact_ode: Vec<f64> =
                    y0.iter().map(|&v| v * (lambda_h * t_end).exp()).collect();
                let (_, _, _, _, linf) = pde_error_metrics(&grid, &w, &ref_ode, &exact_ode);
                Some(linf)
            } else {
                None
            };

            let (spatial_band, spatial_pole, spatial_trans1, spatial_wl2, _) =
                pde_error_metrics(&grid, &w, &ref_ode, &exact_pde);

            let mut tol_rows = Vec::new();
            for &rtol in &[1e-2f64, 1e-4, 1e-6, 1e-8, 1e-10, 1e-12] {
                let atol = rtol * 1e-2;
                let s_rtol = (rtol * 1e-3).min(1e-10);
                let s_atol = (atol * 1e-3).min(1e-14);
                let (y_num, acc, rej, lin_it, pc_apps) =
                    integrate_sphere_rodas5p(op.clone(), &y0, t_end, rtol, atol, s_rtol, s_atol);
                let (pde_band, pde_pole, pde_trans1, pde_wl2, _) =
                    pde_error_metrics(&grid, &w, &y_num, &exact_pde);
                let (_, _, _, temp_wl2, temp_linf) =
                    pde_error_metrics(&grid, &w, &y_num, &ref_ode);
                let mass0 = neumaier(y0.iter().zip(&w).map(|(a, b)| a * b));
                let mass_end = neumaier(y_num.iter().zip(&w).map(|(a, b)| a * b));
                tol_rows.push(json!({
                    "rtol": rtol,
                    "atol": atol,
                    "accepted_steps": acc,
                    "rejected_steps": rej,
                    "linear_iterations": lin_it,
                    "preconditioner_apps": pc_apps,
                    "temporal_err_wl2_vs_semidiscrete": temp_wl2,
                    "temporal_err_linf_vs_semidiscrete": temp_linf,
                    "total_pde_err_band": pde_band,
                    "total_pde_err_pole": pde_pole,
                    "total_pde_err_trans1": pde_trans1,
                    "total_pde_err_wl2": pde_wl2,
                    "mass_drift_abs": (mass_end - mass0).abs(),
                }));
            }

            temporal_sweeps.push(json!({
                "rings": nt,
                "longitudes": np,
                "mode": spec.name,
                "t_end": t_end,
                "semidiscrete_ref_steps": ref_steps,
                "y10_analytic_semidiscrete_linf_defect": y10_analytic_ode_defect,
                "spatial_floor_band": spatial_band,
                "spatial_floor_pole": spatial_pole,
                "spatial_floor_trans1": spatial_trans1,
                "spatial_floor_wl2": spatial_wl2,
                "tolerance_sweep": tol_rows,
            }));
        }
    }

    // 2. Spatial refinement sweep at tight fixed RODAS5P time tolerance (rtol=1e-11, atol=1e-13)
    //    across nt = [16, 32, 64] at both short time (T=0.01, exposing operator truncation directly)
    //    and O(1) diffusion time (T=0.5, showing parabolic smoothing + persistent moving-band dip).
    let core_modes = &modes[0..5];
    let mut spatial_sweeps = Vec::new();
    for &t_eval in &[t_short, t_end] {
        let mut band_e = vec![Vec::new(); core_modes.len()];
        let mut pole_e = vec![Vec::new(); core_modes.len()];
        let mut trans1_e = vec![Vec::new(); core_modes.len()];
        let mut wl2_e = vec![Vec::new(); core_modes.len()];
        let mut mass_drift_rel_list = Vec::new();

        for &nt in &[16usize, 32usize, 64usize] {
            let np = 2 * nt;
            let grid = SphereGrid::new(nt, np, RADIUS).unwrap();
            let op = Arc::new(SphereLaplacian::new(grid.clone(), DIFFUSIVITY).unwrap());
            let w = op.structure().weights().to_vec();

            for (m, spec) in core_modes.iter().enumerate() {
                let y0 = field(&grid, spec.eval);
                let lambda = analytic_eigenvalue(spec.degree);
                let exact_pde: Vec<f64> = y0.iter().map(|&v| v * (lambda * t_eval).exp()).collect();
                let (y_num, _, _, _, _) =
                    integrate_sphere_rodas5p(op.clone(), &y0, t_eval, 1e-11, 1e-13, 1e-13, 1e-15);
                let (be, pe, te, we, _) = pde_error_metrics(&grid, &w, &y_num, &exact_pde);
                band_e[m].push(be);
                pole_e[m].push(pe);
                trans1_e[m].push(te);
                wl2_e[m].push(we);
            }

            // Positive-mass conservation test on u0 = 1 + Y11 + 0.5*Y20
            let u0 = field(&grid, |t, p| {
                1.0 + t.sin() * p.cos() + 0.5 * (1.5 * t.cos().powi(2) - 0.5)
            });
            let (u_end, acc, _, _, _) =
                integrate_sphere_rodas5p(op.clone(), &u0, t_eval, 1e-11, 1e-13, 1e-13, 1e-15);
            let m0 = neumaier(u0.iter().zip(&w).map(|(a, b)| a * b));
            let m1 = neumaier(u_end.iter().zip(&w).map(|(a, b)| a * b));
            mass_drift_rel_list.push(json!({
                "rings": nt,
                "accepted_steps": acc,
                "initial_mass": m0,
                "final_mass": m1,
                "relative_mass_drift": (m1 - m0).abs() / m0.abs(),
            }));
        }

        let mut rows = Vec::new();
        for (m, spec) in core_modes.iter().enumerate() {
            rows.push(json!({
                "mode": spec.name,
                "degree": spec.degree,
                "order_m": spec.order_m,
                "pde_band_errors": band_e[m],
                "pde_band_orders": orders_base(&band_e[m], 2.0),
                "pde_pole_errors": pole_e[m],
                "pde_pole_orders": orders_base(&pole_e[m], 2.0),
                "pde_trans1_errors": trans1_e[m],
                "pde_trans1_orders": orders_base(&trans1_e[m], 2.0),
                "pde_wl2_errors": wl2_e[m],
                "pde_wl2_orders": orders_base(&wl2_e[m], 2.0),
            }));
        }

        spatial_sweeps.push(json!({
            "t_end": t_eval,
            "rtol": 1e-11,
            "atol": 1e-13,
            "rings_ladder": [16, 32, 64],
            "rows": rows,
            "positive_mass_conservation": mass_drift_rel_list,
        }));
    }

    json!({
        "driver": "RODAS5P fast client + KrylovStageClient::per_stage_line(axis=0)",
        "operator": "SphereLaplacian (frozen r=1)",
        "temporal_sweeps_at_fixed_grid": temporal_sweeps,
        "spatial_sweeps_at_tight_rtol": spatial_sweeps,
    })
}

fn main() {
    let t_total = Instant::now();
    let modes = all_harmonics();

    let t0 = Instant::now();
    let frozen_pow2 = run_ladder("frozen_pow2_extended", &[16, 32, 64, 128, 256], 2.0, &modes);
    let frozen_replay_ns = t0.elapsed().as_nanos() as u64;

    let t1 = Instant::now();
    let div6 = run_ladder("divisible_by_6", &[12, 24, 48, 96, 192], 2.0, &modes);
    let div6_ladder_ns = t1.elapsed().as_nanos() as u64;

    let t2 = Instant::now();
    let nested_f3 = run_exact_nested_factor3(&modes);
    let factor3_nested_ns = t2.elapsed().as_nanos() as u64;

    let t3 = Instant::now();
    let aspect = run_aspect_ratio_diagnostic();
    let aspect_ratio_ns = t3.elapsed().as_nanos() as u64;

    let t4 = Instant::now();
    let c3 = run_c3_conservation_replay();
    let c3_conservation_ns = t4.elapsed().as_nanos() as u64;

    let t5 = Instant::now();
    let c4_c5_c6 = run_c4_c5_c6_contracts();
    let c4_c5_c6_contracts_ns = t5.elapsed().as_nanos() as u64;

    let t6 = Instant::now();
    let spatial_temporal = run_spatial_vs_temporal_separation();
    let spatial_temporal_ns = t6.elapsed().as_nanos() as u64;

    let total_ns = t_total.elapsed().as_nanos() as u64;

    let payload = json!({
        "schema": "vigilode.rc.dag_exec.p12_sphere_raw.v1",
        "node": "P12",
        "operator_tested": "rodas5p_integrators::mol::SphereLaplacian (frozen r=1 only)",
        "r2_substitution_used": false,
        "parameters": {
            "radius": RADIUS,
            "diffusivity": DIFFUSIVITY,
        },
        "clocks": {
            "total_ns": total_ns,
            "disjoint_phases_ns": {
                "frozen_replay_ns": frozen_replay_ns,
                "div6_ladder_ns": div6_ladder_ns,
                "factor3_nested_ns": factor3_nested_ns,
                "aspect_ratio_ns": aspect_ratio_ns,
                "c3_conservation_ns": c3_conservation_ns,
                "c4_c5_c6_contracts_ns": c4_c5_c6_contracts_ns,
                "spatial_temporal_ns": spatial_temporal_ns,
            }
        },
        "frozen_pow2_ladder": frozen_pow2,
        "divisible_by_6_ladder": div6,
        "exact_nested_factor3": nested_f3,
        "aspect_ratio_diagnostic": aspect,
        "c3_conservation": c3,
        "c4_c5_c6_contracts": c4_c5_c6,
        "spatial_vs_temporal_separation": spatial_temporal,
    });

    let encoded = serde_json::to_string_pretty(&payload).unwrap() + "\n";
    if let Some(out_path) = env::args().nth(1) {
        fs::write(&out_path, &encoded).unwrap();
        eprintln!(
            "p12_sphere: wrote {} bytes to {} in {:.3}s",
            encoded.len(),
            out_path,
            total_ns as f64 * 1e-9
        );
    } else {
        print!("{encoded}");
    }
}
