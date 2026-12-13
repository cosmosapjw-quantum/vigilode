//! Standalone native Rust manufactured-solution study for DAG node P10 (`cartesian`: Cartesian r=1).
//!
//! Linked with `rustc_link.sh` (zero Cargo locks, zero edits to frozen crates or tests).
//! Exercises the unmodified frozen `rodas5p_integrators::mol::CartesianLaplacian` (r=1) and
//! native RODAS5P drivers (`integrate_fixed`, `integrate_rodas5p_fast_observed`,
//! `integrate_rodas5p_mf_fast_observed`) across 1D, 2D, and 3D with Periodic, Neumann, and
//! Dirichlet BCs.

use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_core::{CoreResult, DenseMatrix, LinearMethod, LinearSolverConfig};
use rodas5p_integrators::mol::{
    Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SpatialOrder,
    certify_weighted_self_adjoint,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, IntegrationMethod, OdeProblem, OutputSchedule, integrate_fixed,
    integrate_rodas5p_fast_observed, integrate_rodas5p_mf_fast_observed,
};
use serde_json::{Value, json};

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

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |m, x| m.max(x.abs()))
}

fn linf_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .fold(0.0f64, |m, (x, y)| m.max((x - y).abs()))
}

fn l2w_norm(v: &[f64], w: &[f64]) -> f64 {
    neumaier(v.iter().zip(w).map(|(x, wi)| wi * x * x)).sqrt()
}

fn l1w_norm(v: &[f64], w: &[f64]) -> f64 {
    neumaier(v.iter().zip(w).map(|(x, wi)| wi * x.abs()))
}

fn l2w_diff(a: &[f64], b: &[f64], w: &[f64]) -> f64 {
    neumaier(
        a.iter()
            .zip(b)
            .zip(w)
            .map(|((x, y), wi)| wi * (x - y) * (x - y)),
    )
    .sqrt()
}

fn orders(e: &[f64]) -> Vec<f64> {
    e.windows(2)
        .map(|w| {
            if w[0] > 0.0 && w[1] > 0.0 {
                (w[0] / w[1]).log2()
            } else {
                0.0
            }
        })
        .collect()
}

fn bc_name(b: Boundary) -> &'static str {
    match b {
        Boundary::Periodic => "P",
        Boundary::NeumannZero => "N",
        Boundary::DirichletZero => "D",
    }
}

fn apply_op(op: &dyn MolOperator, u: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; u.len()];
    op.apply_into(0.0, u, &mut out).unwrap();
    out
}

fn assemble_csc(op: &dyn MolOperator, u: &[f64]) -> Vec<f64> {
    let mut values = vec![0.0; op.structure().pattern().nnz()];
    op.jacobian_values_into(0.0, u, &mut values).unwrap();
    values
}

fn assemble_dense(op: &dyn MolOperator) -> DenseMatrix {
    let n = op.dimension();
    let zero = vec![0.0; n];
    let values = assemble_csc(op, &zero);
    let p = op.structure().pattern();
    let mut mat = DenseMatrix::zeros(n, n);
    for col in 0..n {
        for k in p.col_ptr()[col]..p.col_ptr()[col + 1] {
            let row = p.row_idx()[k];
            mat[(row, col)] = values[k];
        }
    }
    mat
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

/// Exact frozen manufactured 1D factor `(g, g', g'')` matching `mol_cartesian_contracts.rs`.
fn factor_frozen(b: Boundary, x: f64, l: f64) -> (f64, f64, f64) {
    match b {
        Boundary::Periodic => {
            let k = 2.0 * PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = s.exp();
            (g, k * c * g, k * k * (c * c - s) * g)
        }
        Boundary::NeumannZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = c.exp();
            (g, -k * s * g, k * k * (s * s - c) * g)
        }
        Boundary::DirichletZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let e = (x / l).exp();
            let g = s * e;
            let gp = e * (k * c + s / l);
            let gpp = e * (-k * k * s + 2.0 * k * c / l + s / (l * l));
            (g, gp, gpp)
        }
    }
}

/// Pure Dirichlet eigenfunction `sin(pi x / L)` where `g''(0) = g''(L) = 0`.
fn factor_dirichlet_eigen(x: f64, l: f64) -> (f64, f64, f64) {
    let k = PI / l;
    let (s, c) = (k * x).sin_cos();
    (s, k * c, -k * k * s)
}

/// Asymmetric Neumann polynomial `(x/L)^3 (1 - x/L)^2`: `g'(0) = g'(L) = 0`, `g'''(0) = 6/L^3 != 0`.
fn factor_neumann_asym(x: f64, l: f64) -> (f64, f64, f64) {
    let xi = x / l;
    let g = xi.powi(3) * (1.0 - xi).powi(2);
    let gp = (3.0 * xi.powi(2) - 8.0 * xi.powi(3) + 5.0 * xi.powi(4)) / l;
    let gpp = (6.0 * xi - 24.0 * xi.powi(2) + 20.0 * xi.powi(3)) / (l * l);
    (g, gp, gpp)
}

#[derive(Clone, Copy)]
enum FactorKind {
    Frozen,
    DirichletEigen,
    NeumannAsym,
}

fn manufactured(grid: &CartesianGrid, diffusivity: &[f64], kind: FactorKind) -> (Vec<f64>, Vec<f64>) {
    let dims = grid.dims();
    let mut u = vec![0.0; grid.count()];
    let mut lap = vec![0.0; grid.count()];
    for cell in 0..grid.count() {
        let x = grid.centre(cell);
        let parts: Vec<(f64, f64, f64)> = (0..dims)
            .map(|a| match kind {
                FactorKind::Frozen => factor_frozen(grid.boundaries()[a], x[a], grid.lengths()[a]),
                FactorKind::DirichletEigen => factor_dirichlet_eigen(x[a], grid.lengths()[a]),
                FactorKind::NeumannAsym => factor_neumann_asym(x[a], grid.lengths()[a]),
            })
            .collect();
        let product: f64 = parts.iter().map(|p| p.0).product();
        u[cell] = product;
        lap[cell] = (0..dims)
            .map(|a| {
                let others: f64 = (0..dims).filter(|&b| b != a).map(|b| parts[b].0).product();
                diffusivity[a] * parts[a].2 * others
            })
            .sum();
    }
    (u, lap)
}

/// Time modulation `phi(t) = exp(-0.5 t) + 0.3 sin(2 pi t)` and its first two derivatives.
fn phi_and_derivs(t: f64) -> (f64, f64, f64) {
    let e = (-0.5 * t).exp();
    let w = 2.0 * PI;
    let (s, c) = (w * t).sin_cos();
    let p0 = e + 0.3 * s;
    let p1 = -0.5 * e + 0.3 * w * c;
    let p2 = 0.25 * e - 0.3 * w * w * s;
    (p0, p1, p2)
}

/// Conjugate gradients on `(I - L_h) u_h = f_h`.
fn helmholtz_cg(op: &dyn MolOperator, f: &[f64]) -> (Vec<f64>, usize, f64) {
    let n = f.len();
    let dot = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(x, y)| x * y).sum() };
    let a_times = |x: &[f64], out: &mut Vec<f64>| {
        op.apply_into(0.0, x, out).unwrap();
        for (o, xi) in out.iter_mut().zip(x) {
            *o = xi - *o;
        }
    };
    let fnorm = dot(f, f).sqrt();
    let mut x = vec![0.0; n];
    let mut r = f.to_vec();
    let mut p = r.clone();
    let mut ap = vec![0.0; n];
    let mut rr = dot(&r, &r);
    let mut iterations = 0;
    while rr.sqrt() > 1e-13 * fnorm && iterations < 200_000 {
        a_times(&p, &mut ap);
        let alpha = rr / dot(&p, &ap);
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        let next = dot(&r, &r);
        let beta = next / rr;
        rr = next;
        for i in 0..n {
            p[i] = r[i] + beta * p[i];
        }
        iterations += 1;
    }
    a_times(&x, &mut ap);
    let true_residual = ap
        .iter()
        .zip(f)
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f64>()
        .sqrt()
        / fnorm;
    (x, iterations, true_residual)
}

fn is_interior_cell(grid: &CartesianGrid, cell: usize) -> bool {
    let coords = grid.coordinates(cell);
    for a in 0..grid.dims() {
        if grid.boundaries()[a] != Boundary::Periodic {
            if coords[a] == 0 || coords[a] + 1 == grid.cells()[a] {
                return false;
            }
        }
    }
    true
}

fn make_forced_ode_problem(
    op: Arc<CartesianLaplacian>,
    g: Arc<Vec<f64>>,
    lap: Arc<Vec<f64>>,
    with_dense_jacobian: bool,
) -> OdeProblem {
    let n = op.dimension();
    let rhs_op = op.clone();
    let rhs_g = g.clone();
    let rhs_lap = lap.clone();
    let rhs = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        rhs_op.apply_into(t, y, out)?;
        let (p0, p1, _) = phi_and_derivs(t);
        for i in 0..n {
            out[i] += p1 * rhs_g[i] - p0 * rhs_lap[i];
        }
        Ok(())
    });

    let jvp_op = op.clone();
    let jvp = Arc::new(
        move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            jvp_op.jvp_into(t, y, v, out)
        },
    );

    let pt_g = g.clone();
    let pt_lap = lap.clone();
    let partial_t = Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        let (_, p1, p2) = phi_and_derivs(t);
        for i in 0..n {
            out[i] = p2 * pt_g[i] - p1 * pt_lap[i];
        }
        Ok(())
    });

    let jacobian = if with_dense_jacobian {
        let mat = Arc::new(assemble_dense(op.as_ref()));
        Some(Arc::new(move |_t: f64, _y: &[f64]| -> CoreResult<DenseMatrix> {
            Ok((*mat).clone())
        }) as _)
    } else {
        None
    };

    OdeProblem::new(
        format!("p10-forced-{}", op.name()),
        n,
        rhs,
        None,
        jacobian,
        Some(jvp),
        Some(partial_t),
        false,
        None,
        None,
    )
    .unwrap()
}

fn make_homogeneous_ode_problem(op: Arc<CartesianLaplacian>) -> OdeProblem {
    let n = op.dimension();
    let mat = Arc::new(assemble_dense(op.as_ref()));
    let rhs_op = op.clone();
    let jvp_op = op.clone();
    OdeProblem::new(
        format!("p10-homog-{}", op.name()),
        n,
        Arc::new(move |t, y, out| rhs_op.apply_into(t, y, out)),
        None,
        Some(Arc::new(move |_t, _y| Ok((*mat).clone()))),
        Some(Arc::new(move |t, y, v, out| jvp_op.jvp_into(t, y, v, out))),
        None,
        true,
        None,
        None,
    )
    .unwrap()
}

fn run_steady_helmholtz_study() -> Value {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    struct Spec {
        id: &'static str,
        cells_fn: fn(usize) -> Vec<usize>,
        ladder: Vec<usize>,
        lengths: Vec<f64>,
        diffusivity: Vec<f64>,
        boundaries: Vec<Boundary>,
        kind: FactorKind,
        frozen_contract_case: bool,
    }
    let specs = vec![
        Spec {
            id: "1D-P",
            cells_fn: |m| vec![m],
            ladder: vec![16, 32, 64, 128, 256],
            lengths: vec![1.0],
            diffusivity: vec![1.0],
            boundaries: vec![P],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "1D-N",
            cells_fn: |m| vec![m],
            ladder: vec![16, 32, 64, 128, 256],
            lengths: vec![1.0],
            diffusivity: vec![1.0],
            boundaries: vec![N],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "1D-D",
            cells_fn: |m| vec![m],
            ladder: vec![16, 32, 64, 128, 256],
            lengths: vec![1.0],
            diffusivity: vec![1.0],
            boundaries: vec![D],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "1D-D-eigenfunction",
            cells_fn: |m| vec![m],
            ladder: vec![16, 32, 64, 128],
            lengths: vec![1.0],
            diffusivity: vec![1.0],
            boundaries: vec![D],
            kind: FactorKind::DirichletEigen,
            frozen_contract_case: false,
        },
        Spec {
            id: "1D-N-asymmetric",
            cells_fn: |m| vec![m],
            ladder: vec![16, 32, 64, 128],
            lengths: vec![1.0],
            diffusivity: vec![1.0],
            boundaries: vec![N],
            kind: FactorKind::NeumannAsym,
            frozen_contract_case: false,
        },
        Spec {
            id: "2D-PP",
            cells_fn: |m| vec![m, m],
            ladder: vec![16, 32, 64, 128],
            lengths: vec![1.0, 1.0],
            diffusivity: vec![1.0, 1.0],
            boundaries: vec![P, P],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "2D-NN",
            cells_fn: |m| vec![m, m],
            ladder: vec![16, 32, 64, 128],
            lengths: vec![1.0, 1.0],
            diffusivity: vec![1.0, 1.0],
            boundaries: vec![N, N],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "2D-DD",
            cells_fn: |m| vec![m, m],
            ladder: vec![16, 32, 64, 128],
            lengths: vec![1.0, 1.0],
            diffusivity: vec![1.0, 1.0],
            boundaries: vec![D, D],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "2D-PD",
            cells_fn: |m| vec![m, m],
            ladder: vec![16, 32, 64, 128],
            lengths: vec![1.0, 1.0],
            diffusivity: vec![1.0, 1.0],
            boundaries: vec![P, D],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "3D-PPP-extended",
            cells_fn: |m| vec![m, m, m],
            ladder: vec![8, 16, 32, 64],
            lengths: vec![1.0, 1.0, 1.0],
            diffusivity: vec![1.0, 1.0, 1.0],
            boundaries: vec![P, P, P],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "3D-NNN",
            cells_fn: |m| vec![m, m, m],
            ladder: vec![8, 16, 32],
            lengths: vec![1.0, 1.0, 1.0],
            diffusivity: vec![1.0, 1.0, 1.0],
            boundaries: vec![N, N, N],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "3D-DDD",
            cells_fn: |m| vec![m, m, m],
            ladder: vec![8, 16, 32],
            lengths: vec![1.0, 1.0, 1.0],
            diffusivity: vec![1.0, 1.0, 1.0],
            boundaries: vec![D, D, D],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
        Spec {
            id: "3D-anisotropic-PND-extended",
            cells_fn: |m| vec![m, m, m / 2],
            ladder: vec![8, 16, 32, 64],
            lengths: vec![1.0, 2.0, 0.5],
            diffusivity: vec![1.0, 0.5, 0.1],
            boundaries: vec![P, N, D],
            kind: FactorKind::Frozen,
            frozen_contract_case: true,
        },
    ];

    let mut rows = Vec::new();
    for spec in specs {
        let mut h_linf_errs = Vec::new();
        let mut h_l2w_errs = Vec::new();
        let mut trunc_linf_errs = Vec::new();
        let mut trunc_l2w_errs = Vec::new();
        let mut trunc_l1w_errs = Vec::new();
        let mut trunc_int_errs = Vec::new();
        let mut exact_flux_errs_0 = Vec::new();
        let mut solved_flux_errs_0 = Vec::new();
        let mut levels = Vec::new();

        for &m in &spec.ladder {
            let cells = (spec.cells_fn)(m);
            let grid = CartesianGrid::new(&cells, &spec.lengths, &spec.boundaries).unwrap();
            let op = CartesianLaplacian::new(grid, &spec.diffusivity).unwrap();
            let w = op.structure().weights();
            let (u, lap) = manufactured(op.grid(), &spec.diffusivity, spec.kind);
            let f: Vec<f64> = u.iter().zip(&lap).map(|(a, b)| a - b).collect();
            let (uh, cg_iters, cg_res) = helmholtz_cg(&op, &f);

            let u_linf = max_abs(&u);
            let u_l2w = l2w_norm(&u, w);
            let h_linf = linf_diff(&uh, &u) / u_linf;
            let h_l2w = l2w_diff(&uh, &u, w) / u_l2w;

            let lu = apply_op(&op, &u);
            let tau: Vec<f64> = lu.iter().zip(&lap).map(|(a, b)| a - b).collect();
            let trunc_abs_linf = max_abs(&tau);
            let trunc_rel_linf = trunc_abs_linf / max_abs(&lap);
            let trunc_l2w = l2w_norm(&tau, w);
            let trunc_l1w = l1w_norm(&tau, w);
            let mut trunc_int = 0.0f64;
            for (i, &ti) in tau.iter().enumerate() {
                if is_interior_cell(op.grid(), i) {
                    trunc_int = trunc_int.max(ti.abs());
                }
            }

            h_linf_errs.push(h_linf);
            h_l2w_errs.push(h_l2w);
            trunc_linf_errs.push(trunc_abs_linf);
            trunc_l2w_errs.push(trunc_l2w);
            trunc_l1w_errs.push(trunc_l1w);
            trunc_int_errs.push(trunc_int);

            let mut detail = json!({
                "m": m,
                "cells": op.grid().cells(),
                "spacing": op.grid().spacing(),
                "cg_iterations": cg_iters,
                "cg_true_relative_residual": cg_res,
                "helmholtz_rel_linf": h_linf,
                "helmholtz_rel_l2w": h_l2w,
                "trunc_abs_linf": trunc_abs_linf,
                "trunc_rel_linf": trunc_rel_linf,
                "trunc_l2w": trunc_l2w,
                "trunc_l1w": trunc_l1w,
                "trunc_interior_linf": trunc_int,
            });

            if spec.id == "1D-D" || spec.id == "1D-D-eigenfunction" {
                let h = op.grid().spacing()[0];
                let l = spec.lengths[0];
                let d0 = spec.diffusivity[0];
                let (_, gp0, gpp0) = match spec.kind {
                    FactorKind::Frozen => factor_frozen(Boundary::DirichletZero, 0.0, l),
                    FactorKind::DirichletEigen => factor_dirichlet_eigen(0.0, l),
                    _ => unreachable!(),
                };
                let (_, gpl, gppl) = match spec.kind {
                    FactorKind::Frozen => factor_frozen(Boundary::DirichletZero, l, l),
                    FactorKind::DirichletEigen => factor_dirichlet_eigen(l, l),
                    _ => unreachable!(),
                };
                let exact_flux_0 = (2.0 * u[0] / h - gp0).abs();
                let exact_flux_l = (-2.0 * u[m - 1] / h - gpl).abs();
                let solved_flux_0 = (2.0 * uh[0] / h - gp0).abs();
                let solved_flux_l = (-2.0 * uh[m - 1] / h - gpl).abs();
                exact_flux_errs_0.push(exact_flux_0);
                solved_flux_errs_0.push(solved_flux_0);
                detail["dirichlet_boundary_audit"] = json!({
                    "tau_0": tau[0],
                    "tau_last": tau[m - 1],
                    "predicted_leading_tau_0": -0.25 * d0 * gpp0,
                    "predicted_leading_tau_last": -0.25 * d0 * gppl,
                    "tau_0_residual_from_minus_quarter_upp": tau[0] - (-0.25 * d0 * gpp0),
                    "tau_last_residual_from_minus_quarter_upp": tau[m - 1] - (-0.25 * d0 * gppl),
                    "exact_data_flux_err_0": exact_flux_0,
                    "exact_data_flux_err_L": exact_flux_l,
                    "predicted_exact_data_flux_err_0": (0.25 * h * gpp0).abs(),
                    "solved_flux_err_0": solved_flux_0,
                    "solved_flux_err_L": solved_flux_l,
                    "bdry_state_err_0": uh[0] - u[0],
                    "predicted_bdry_state_err_0_poisson": -0.125 * h * h * gpp0,
                });
            } else if spec.id == "1D-N-asymmetric" {
                let h = op.grid().spacing()[0];
                let d0 = spec.diffusivity[0];
                let u3_0 = 6.0 / spec.lengths[0].powi(3);
                let u3_l = -12.0 / spec.lengths[0].powi(3);
                detail["neumann_asym_boundary_audit"] = json!({
                    "tau_0": tau[0],
                    "tau_last": tau[m - 1],
                    "predicted_leading_tau_0": (1.0 / 24.0) * d0 * h * u3_0,
                    "predicted_leading_tau_last": -(1.0 / 24.0) * d0 * h * u3_l,
                });
            }
            levels.push(detail);
        }

        let mut row = json!({
            "case": spec.id,
            "boundaries": spec.boundaries.iter().map(|b| bc_name(*b)).collect::<Vec<_>>(),
            "lengths": spec.lengths,
            "diffusivity": spec.diffusivity,
            "ladder": spec.ladder,
            "frozen_contract_case": spec.frozen_contract_case,
            "levels": levels,
            "helmholtz_linf_orders": orders(&h_linf_errs),
            "helmholtz_l2w_orders": orders(&h_l2w_errs),
            "trunc_linf_orders": orders(&trunc_linf_errs),
            "trunc_l2w_orders": orders(&trunc_l2w_errs),
            "trunc_l1w_orders": orders(&trunc_l1w_errs),
            "trunc_interior_linf_orders": orders(&trunc_int_errs),
        });
        if !exact_flux_errs_0.is_empty() {
            row["exact_data_flux_err_0_orders"] = json!(orders(&exact_flux_errs_0));
            row["solved_flux_err_0_orders"] = json!(orders(&solved_flux_errs_0));
        }
        rows.push(row);
    }
    json!(rows)
}

fn run_anisotropic_3d_pnd_ablation() -> Value {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    let lengths = [1.0, 2.0, 0.5];
    let diff = [1.0, 0.5, 0.1];
    let bc = [P, N, D];

    let configs: Vec<(&str, [usize; 3])> = vec![
        ("coarse_8_8_4", [8, 8, 4]),
        ("refine_P_only_16_8_4", [16, 8, 4]),
        ("refine_N_only_8_16_4", [8, 16, 4]),
        ("refine_D_only_8_8_8", [8, 8, 8]),
        ("refine_PD_16_8_8", [16, 8, 8]),
        ("refine_all_16_16_8", [16, 16, 8]),
        ("refine_P32_32_8_4", [32, 8, 4]),
        ("refine_all_32_32_16", [32, 32, 16]),
    ];

    let mut ablation_rows = Vec::new();
    for (label, cells) in configs {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = CartesianLaplacian::new(grid, &diff).unwrap();
        let (u, lap) = manufactured(op.grid(), &diff, FactorKind::Frozen);
        let f: Vec<f64> = u.iter().zip(&lap).map(|(a, b)| a - b).collect();
        let (uh, iters, res) = helmholtz_cg(&op, &f);
        let err = linf_diff(&uh, &u) / max_abs(&u);
        let lu = apply_op(&op, &u);
        let tau_linf = linf_diff(&lu, &lap);
        ablation_rows.push(json!({
            "label": label,
            "cells": cells,
            "helmholtz_rel_linf": err,
            "trunc_abs_linf": tau_linf,
            "cg_iterations": iters,
            "cg_true_relative_residual": res,
        }));
    }

    // Also isolated 1D axis Helmholtz errors at the exact same (L_a, D_a, N_a) as the 3D box.
    let mut axis_1d = Vec::new();
    for (axis_label, b, l, d, ladder) in [
        ("axis0_P_L1p0_D1p0", P, 1.0, 1.0, vec![8usize, 16, 32, 64]),
        ("axis1_N_L2p0_D0p5", N, 2.0, 0.5, vec![8, 16, 32, 64]),
        ("axis2_D_L0p5_D0p1", D, 0.5, 0.1, vec![4, 8, 16, 32]),
    ] {
        let mut errs = Vec::new();
        for &m in &ladder {
            let grid = CartesianGrid::new(&[m], &[l], &[b]).unwrap();
            let op = CartesianLaplacian::new(grid, &[d]).unwrap();
            let (u, lap) = manufactured(op.grid(), &[d], FactorKind::Frozen);
            let f: Vec<f64> = u.iter().zip(&lap).map(|(a, b)| a - b).collect();
            let (uh, _, _) = helmholtz_cg(&op, &f);
            errs.push(linf_diff(&uh, &u) / max_abs(&u));
        }
        axis_1d.push(json!({
            "axis": axis_label,
            "boundary": bc_name(b),
            "length": l,
            "diffusivity": d,
            "ladder": ladder,
            "helmholtz_rel_linf": errs,
            "orders": orders(&errs),
        }));
    }

    json!({
        "box_configs": ablation_rows,
        "isolated_1d_axes": axis_1d,
    })
}

fn run_parabolic_spatial_refinement() -> Value {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    let t_end = 0.1;
    let (phi_t, phi_p_t, _) = phi_and_derivs(t_end);
    let (phi_0, _, _) = phi_and_derivs(0.0);
    let schedule = OutputSchedule::new(vec![0.0, t_end]).unwrap();

    // 1D: exact dense RODAS5P at tight tolerance (rtol=1e-12, atol=1e-13) across N=16,32,64,128
    let mut rows_1d = Vec::new();
    for (id, b) in [("1D-P", P), ("1D-N", N), ("1D-D", D)] {
        let ladder = vec![16usize, 32, 64, 128];
        let mut state_linf_errs = Vec::new();
        let mut state_l2w_errs = Vec::new();
        let mut rhs_trunc_t_errs = Vec::new();
        let mut exact_flux_t_errs = Vec::new();
        let mut solved_flux_t_errs = Vec::new();
        let mut levels = Vec::new();

        for &m in &ladder {
            let grid = CartesianGrid::new(&[m], &[1.0], &[b]).unwrap();
            let op = Arc::new(CartesianLaplacian::new(grid, &[1.0]).unwrap());
            let (g, lap) = manufactured(op.grid(), &[1.0], FactorKind::Frozen);
            let y0: Vec<f64> = g.iter().map(|&v| phi_0 * v).collect();
            let u_exact_t: Vec<f64> = g.iter().map(|&v| phi_t * v).collect();

            let prob = make_forced_ode_problem(op.clone(), Arc::new(g.clone()), Arc::new(lap.clone()), true);
            let adaptive = AdaptiveStepConfig::legacy_rodas(1e-13, 1e-12, 1e-3, 100_000, t_end).unwrap();
            let res = integrate_rodas5p_fast_observed(&prob, (0.0, t_end), &y0, &adaptive, &schedule).unwrap();
            assert!(res.observed.success, "1D parabolic solve failed for {id} N={m}");
            let yh = res.observed.y.last().unwrap();

            let w = op.structure().weights();
            let state_linf = linf_diff(yh, &u_exact_t) / max_abs(&u_exact_t);
            let state_l2w = l2w_diff(yh, &u_exact_t, w) / l2w_norm(&u_exact_t, w);

            // Evaluate semi-discrete RHS defect at t = t_end on exact u(x, t_end):
            // (L_h u(T) + s(T)) - u_t(T) = L_h u(T) - Delta u(T) = phi(T) * (L_h g - lap).
            let lu_t = apply_op(op.as_ref(), &u_exact_t);
            let rhs_defect_t: Vec<f64> = lu_t
                .iter()
                .zip(&lap)
                .map(|(&a, &b_lap)| a - phi_t * b_lap)
                .collect();
            let rhs_trunc_linf = max_abs(&rhs_defect_t);

            // Initial time-derivative defect at t = 0: u_h'(0) - u_t(0) = phi(0) * (L_h g - lap).
            let lu_0 = apply_op(op.as_ref(), &y0);
            let init_dt_defect_linf = lu_0
                .iter()
                .zip(&lap)
                .fold(0.0f64, |acc, (&a, &b_lap)| acc.max((a - phi_0 * b_lap).abs()));

            // Also semi-discrete time derivative of the solved state at T vs exact u_t(T).
            let mut yh_dot_t = vec![0.0; m];
            op.apply_into(t_end, yh, &mut yh_dot_t).unwrap();
            for i in 0..m {
                yh_dot_t[i] += phi_p_t * g[i] - phi_t * lap[i];
            }
            let u_t_exact: Vec<f64> = g.iter().map(|&v| phi_p_t * v).collect();
            let solved_dt_defect_linf = linf_diff(&yh_dot_t, &u_t_exact);

            state_linf_errs.push(state_linf);
            state_l2w_errs.push(state_l2w);
            rhs_trunc_t_errs.push(rhs_trunc_linf);

            let mut detail = json!({
                "m": m,
                "accepted_steps": res.accepted_steps,
                "rejected_steps": res.rejected_steps,
                "state_rel_linf": state_linf,
                "state_rel_l2w": state_l2w,
                "exact_rhs_trunc_linf_at_T": rhs_trunc_linf,
                "init_dt_defect_linf_at_0": init_dt_defect_linf,
                "solved_dt_defect_linf_at_T": solved_dt_defect_linf,
            });
            if b == D {
                let h = op.grid().spacing()[0];
                let (_, gp0, gpp0) = factor_frozen(D, 0.0, 1.0);
                let (_, gpl, gppl) = factor_frozen(D, 1.0, 1.0);
                let exact_flux_0 = (2.0 * u_exact_t[0] / h - phi_t * gp0).abs();
                let solved_flux_0 = (2.0 * yh[0] / h - phi_t * gp0).abs();
                let exact_flux_l = (-2.0 * u_exact_t[m - 1] / h - phi_t * gpl).abs();
                let solved_flux_l = (-2.0 * yh[m - 1] / h - phi_t * gpl).abs();
                exact_flux_t_errs.push(exact_flux_0);
                solved_flux_t_errs.push(solved_flux_0);
                detail["dirichlet_parabolic_audit"] = json!({
                    "exact_data_flux_err_0": exact_flux_0,
                    "exact_data_flux_err_L": exact_flux_l,
                    "solved_flux_err_0": solved_flux_0,
                    "solved_flux_err_L": solved_flux_l,
                    "predicted_rhs_trunc_0": (0.25 * phi_t * gpp0).abs(),
                    "predicted_rhs_trunc_L": (0.25 * phi_t * gppl).abs(),
                });
            }
            levels.push(detail);
        }

        let mut row = json!({
            "case": id,
            "boundary": bc_name(b),
            "t_end": t_end,
            "driver": "integrate_rodas5p_fast_observed",
            "rtol": 1e-12,
            "atol": 1e-13,
            "ladder": ladder,
            "levels": levels,
            "state_linf_orders": orders(&state_linf_errs),
            "state_l2w_orders": orders(&state_l2w_errs),
            "exact_rhs_trunc_linf_orders": orders(&rhs_trunc_t_errs),
        });
        if !exact_flux_t_errs.is_empty() {
            row["exact_data_flux_err_0_orders"] = json!(orders(&exact_flux_t_errs));
            row["solved_flux_err_0_orders"] = json!(orders(&solved_flux_t_errs));
        }
        rows_1d.push(row);
    }

    // 2D & 3D parabolic PDE spatial refinement using matrix-free RODAS5P (GMRES via exact JVP).
    let mut lcfg = LinearSolverConfig::default();
    lcfg.method = LinearMethod::Gmres;
    lcfg.rtol = 1e-12;
    lcfg.atol = 1e-13;
    lcfg.restart = 100;
    lcfg.maxiter = 500;

    let mut rows_nd = Vec::new();
    let specs_nd: Vec<(&str, usize, Vec<Boundary>, Vec<usize>)> = vec![
        ("2D-PP", 2, vec![P, P], vec![8, 16, 32]),
        ("2D-NN", 2, vec![N, N], vec![8, 16, 32]),
        ("2D-DD", 2, vec![D, D], vec![8, 16, 32]),
        ("2D-PD", 2, vec![P, D], vec![8, 16, 32]),
        ("3D-PPP", 3, vec![P, P, P], vec![8, 16]),
        ("3D-NNN", 3, vec![N, N, N], vec![8, 16]),
        ("3D-DDD", 3, vec![D, D, D], vec![8, 16]),
    ];

    for (id, dims, bc, ladder) in specs_nd {
        let mut state_linf_errs = Vec::new();
        let mut state_l2w_errs = Vec::new();
        let mut rhs_trunc_errs = Vec::new();
        let mut levels = Vec::new();
        let lengths = vec![1.0; dims];
        let diff = vec![1.0; dims];

        for &m in &ladder {
            let cells = vec![m; dims];
            let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
            let op = Arc::new(CartesianLaplacian::new(grid, &diff).unwrap());
            let (g, lap) = manufactured(op.grid(), &diff, FactorKind::Frozen);
            let y0: Vec<f64> = g.iter().map(|&v| phi_0 * v).collect();
            let u_exact_t: Vec<f64> = g.iter().map(|&v| phi_t * v).collect();

            let prob = make_forced_ode_problem(op.clone(), Arc::new(g), Arc::new(lap.clone()), false);
            let adaptive = AdaptiveStepConfig::legacy_rodas(1e-11, 1e-10, 2e-3, 100_000, t_end).unwrap();
            let res = integrate_rodas5p_mf_fast_observed(&prob, (0.0, t_end), &y0, &lcfg, &adaptive, &schedule).unwrap();
            assert!(res.observed.success, "ND parabolic solve failed for {id} N={m}");
            let yh = res.observed.y.last().unwrap();

            let w = op.structure().weights();
            let state_linf = linf_diff(yh, &u_exact_t) / max_abs(&u_exact_t);
            let state_l2w = l2w_diff(yh, &u_exact_t, w) / l2w_norm(&u_exact_t, w);
            let lu_t = apply_op(op.as_ref(), &u_exact_t);
            let rhs_trunc = lu_t
                .iter()
                .zip(&lap)
                .fold(0.0f64, |acc, (&a, &b_lap)| acc.max((a - phi_t * b_lap).abs()));

            state_linf_errs.push(state_linf);
            state_l2w_errs.push(state_l2w);
            rhs_trunc_errs.push(rhs_trunc);

            levels.push(json!({
                "m": m,
                "cells": cells,
                "dimension": op.dimension(),
                "accepted_steps": res.accepted_steps,
                "rejected_steps": res.rejected_steps,
                "linear_iterations": res.observed.counters.linear_iterations,
                "state_rel_linf": state_linf,
                "state_rel_l2w": state_l2w,
                "exact_rhs_trunc_linf_at_T": rhs_trunc,
            }));
        }

        rows_nd.push(json!({
            "case": id,
            "boundaries": bc.iter().map(|b| bc_name(*b)).collect::<Vec<_>>(),
            "t_end": t_end,
            "driver": "integrate_rodas5p_mf_fast_observed",
            "rtol": 1e-10,
            "atol": 1e-11,
            "ladder": ladder,
            "levels": levels,
            "state_linf_orders": orders(&state_linf_errs),
            "state_l2w_orders": orders(&state_l2w_errs),
            "exact_rhs_trunc_linf_orders": orders(&rhs_trunc_errs),
        }));
    }

    json!({
        "one_d_direct": rows_1d,
        "multi_d_matrix_free": rows_nd,
    })
}

fn run_temporal_refinement_separation() -> Value {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    let t_end = 0.25;
    let (phi_0, _, _) = phi_and_derivs(0.0);
    let (phi_t, _, _) = phi_and_derivs(t_end);
    let schedule = OutputSchedule::new(vec![0.0, t_end]).unwrap();

    let cases: Vec<(&str, Vec<usize>, Vec<f64>, Vec<f64>, Vec<Boundary>)> = vec![
        ("1D-D-N32", vec![32], vec![1.0], vec![1.0], vec![D]),
        ("1D-D-N64", vec![64], vec![1.0], vec![1.0], vec![D]),
        ("1D-P-N32", vec![32], vec![1.0], vec![1.0], vec![P]),
        ("1D-N-N32", vec![32], vec![1.0], vec![1.0], vec![N]),
        ("2D-DD-16x16", vec![16, 16], vec![1.0, 1.0], vec![1.0, 1.0], vec![D, D]),
    ];

    let mut case_reports = Vec::new();
    for (id, cells, lengths, diff, bc) in cases {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = Arc::new(CartesianLaplacian::new(grid, &diff).unwrap());
        let (g, lap) = manufactured(op.grid(), &diff, FactorKind::Frozen);
        let y0: Vec<f64> = g.iter().map(|&v| phi_0 * v).collect();
        let u_exact_t: Vec<f64> = g.iter().map(|&v| phi_t * v).collect();
        let u_linf = max_abs(&u_exact_t);
        let prob = make_forced_ode_problem(op.clone(), Arc::new(g), Arc::new(lap.clone()), true);

        // Ultra-fine reference for the semi-discrete ODE u_h'(t) = L_h u_h + s(t):
        // Cross-check fixed h = T/256 vs adaptive rtol = 1e-13.
        let ref_fixed = integrate_fixed(
            &prob,
            (0.0, t_end),
            &y0,
            t_end / 256.0,
            IntegrationMethod::Sequential,
            None,
            None,
            1e-14,
            1e-13,
        )
        .unwrap();
        let y_ref_fixed = ref_fixed.y.last().unwrap();

        let adaptive_ref_cfg =
            AdaptiveStepConfig::legacy_rodas(1e-14, 1e-13, 1e-4, 200_000, t_end).unwrap();
        let ref_adap =
            integrate_rodas5p_fast_observed(&prob, (0.0, t_end), &y0, &adaptive_ref_cfg, &schedule)
                .unwrap();
        let y_ref_adap = ref_adap.observed.y.last().unwrap();
        let ref_cross_agreement = linf_diff(y_ref_fixed, y_ref_adap) / u_linf;

        let spatial_floor_abs = linf_diff(y_ref_fixed, &u_exact_t);
        let spatial_floor_rel = spatial_floor_abs / u_linf;

        // Exact RHS truncation defect at T (purely spatial, independent of time step).
        let lu_t = apply_op(op.as_ref(), &u_exact_t);
        let exact_rhs_trunc_linf = lu_t
            .iter()
            .zip(&lap)
            .fold(0.0f64, |acc, (&a, &b_lap)| acc.max((a - phi_t * b_lap).abs()));

        // Fixed-step temporal sweep: n_steps = 4, 8, 16, 32, 64
        let step_counts = [4usize, 8, 16, 32, 64];
        let mut temp_errs = Vec::new();
        let mut fixed_rows = Vec::new();
        for &n_steps in &step_counts {
            let ht = t_end / n_steps as f64;
            let res = integrate_fixed(
                &prob,
                (0.0, t_end),
                &y0,
                ht,
                IntegrationMethod::Sequential,
                None,
                None,
                1e-14,
                1e-13,
            )
            .unwrap();
            let yh = res.y.last().unwrap();
            let pure_temp_abs = linf_diff(yh, y_ref_fixed);
            let pure_temp_rel = pure_temp_abs / u_linf;
            let total_pde_abs = linf_diff(yh, &u_exact_t);
            let total_pde_rel = total_pde_abs / u_linf;
            temp_errs.push(pure_temp_abs);

            let mut row = json!({
                "n_steps": n_steps,
                "h_t": ht,
                "pure_temporal_abs_linf": pure_temp_abs,
                "pure_temporal_rel_linf": pure_temp_rel,
                "total_pde_abs_linf": total_pde_abs,
                "total_pde_rel_linf": total_pde_rel,
                "total_over_spatial_floor": total_pde_abs / spatial_floor_abs,
            });
            if cells.len() == 1 && bc[0] == D {
                let hx = op.grid().spacing()[0];
                let (_, gp0, _) = factor_frozen(D, 0.0, 1.0);
                let exact_flux_err = (2.0 * u_exact_t[0] / hx - phi_t * gp0).abs();
                let solved_flux_err = (2.0 * yh[0] / hx - phi_t * gp0).abs();
                row["exact_data_flux_err_0"] = json!(exact_flux_err);
                row["solved_flux_err_0"] = json!(solved_flux_err);
            }
            fixed_rows.push(row);
        }

        // Adaptive rtol sweep via integrate_rodas5p_fast_observed
        let rtols = [1e-3, 1e-5, 1e-7, 1e-9, 1e-11];
        let mut adaptive_rows = Vec::new();
        for &rtol in &rtols {
            let atol = rtol * 1e-2;
            let cfg = AdaptiveStepConfig::legacy_rodas(atol, rtol, 1e-2, 100_000, t_end).unwrap();
            let res =
                integrate_rodas5p_fast_observed(&prob, (0.0, t_end), &y0, &cfg, &schedule).unwrap();
            assert!(res.observed.success, "adaptive sweep failed for {id} rtol={rtol}");
            let yh = res.observed.y.last().unwrap();
            let pure_temp_abs = linf_diff(yh, y_ref_fixed);
            let total_pde_abs = linf_diff(yh, &u_exact_t);
            let mut row = json!({
                "rtol": rtol,
                "atol": atol,
                "accepted_steps": res.accepted_steps,
                "rejected_steps": res.rejected_steps,
                "pure_temporal_abs_linf": pure_temp_abs,
                "pure_temporal_rel_linf": pure_temp_abs / u_linf,
                "total_pde_abs_linf": total_pde_abs,
                "total_pde_rel_linf": total_pde_abs / u_linf,
                "total_over_spatial_floor": total_pde_abs / spatial_floor_abs,
            });
            if cells.len() == 1 && bc[0] == D {
                let hx = op.grid().spacing()[0];
                let (_, gp0, _) = factor_frozen(D, 0.0, 1.0);
                let exact_flux_err = (2.0 * u_exact_t[0] / hx - phi_t * gp0).abs();
                let solved_flux_err = (2.0 * yh[0] / hx - phi_t * gp0).abs();
                row["exact_data_flux_err_0"] = json!(exact_flux_err);
                row["solved_flux_err_0"] = json!(solved_flux_err);
            }
            adaptive_rows.push(row);
        }

        let temp_orders = orders(&temp_errs);
        case_reports.push(json!({
            "case": id,
            "cells": cells,
            "boundaries": bc.iter().map(|b| bc_name(*b)).collect::<Vec<_>>(),
            "t_end": t_end,
            "ref_fixed_vs_adaptive_rel_linf": ref_cross_agreement,
            "spatial_floor_abs_linf": spatial_floor_abs,
            "spatial_floor_rel_linf": spatial_floor_rel,
            "exact_rhs_trunc_linf_at_T": exact_rhs_trunc_linf,
            "fixed_step_sweep": fixed_rows,
            "fixed_step_temporal_orders": temp_orders,
            "adaptive_rtol_sweep": adaptive_rows,
        }));
    }

    json!(case_reports)
}

fn run_c1_secondary_c3_c4_c5_c6() -> Value {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};

    // 1. Independent C1-secondary eigenvector exactness
    let mut eigen = Vec::new();
    for (cells, lengths, diff, bc, modes) in [
        (vec![48], vec![1.0], vec![1.0], vec![P], vec![3usize]),
        (vec![48], vec![1.0], vec![1.0], vec![N], vec![3]),
        (vec![48], vec![1.0], vec![1.0], vec![D], vec![3]),
        (vec![24, 20], vec![1.0, 2.0], vec![1.0, 0.3], vec![P, N], vec![2, 1]),
        (vec![24, 20], vec![1.0, 2.0], vec![1.0, 0.3], vec![D, P], vec![1, 2]),
        (vec![12, 10, 8], vec![1.0, 2.0, 0.5], vec![1.0, 0.5, 0.1], vec![P, N, D], vec![1, 2, 1]),
    ] {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = CartesianLaplacian::new(grid.clone(), &diff).unwrap();
        let dims = cells.len();
        let mut v = vec![1.0; grid.count()];
        let mut lambda = 0.0;
        for a in 0..dims {
            let n = cells[a] as f64;
            let theta = match bc[a] {
                Boundary::Periodic => 2.0 * PI * modes[a] as f64 / n,
                _ => PI * modes[a] as f64 / n,
            };
            lambda += op.rates()[a] * (-4.0 * (0.5 * theta).sin().powi(2));
            for (cell, value) in v.iter_mut().enumerate() {
                let i = grid.coordinates(cell)[a] as f64 + 0.5;
                *value *= match bc[a] {
                    Boundary::DirichletZero => (theta * i).sin(),
                    _ => (theta * i).cos(),
                };
            }
        }
        let lv = apply_op(&op, &v);
        let defect = lv
            .iter()
            .zip(&v)
            .fold(0.0f64, |m, (a, b)| m.max((a - lambda * b).abs()))
            / (lambda.abs() * max_abs(&v));
        eigen.push(json!({
            "cells": cells,
            "boundaries": bc.iter().map(|b| bc_name(*b)).collect::<Vec<_>>(),
            "modes": modes,
            "lambda_h": lambda,
            "relative_defect": defect,
        }));
    }

    // Periodic truncation ladders (1D, 2D, 3D including 64^3)
    let mut periodic_trunc = Vec::new();
    for (id, ladder, dims) in [
        ("1D-P", vec![16usize, 32, 64, 128], 1usize),
        ("2D-PP", vec![16, 32, 64, 128], 2),
        ("3D-PPP-extended", vec![8, 16, 32, 64], 3),
    ] {
        let mut errs = Vec::new();
        for &m in &ladder {
            let grid = CartesianGrid::new(&vec![m; dims], &vec![1.0; dims], &vec![P; dims]).unwrap();
            let op = CartesianLaplacian::new(grid, &vec![1.0; dims]).unwrap();
            let (u, lap) = manufactured(op.grid(), &vec![1.0; dims], FactorKind::Frozen);
            let lu = apply_op(&op, &u);
            errs.push(linf_diff(&lu, &lap) / max_abs(&lap));
        }
        periodic_trunc.push(json!({
            "case": id,
            "ladder": ladder,
            "errors": errs,
            "orders": orders(&errs),
        }));
    }

    // 2. C3 Conservation: Static + Dynamic homogeneous diffusion under RODAS5P
    let mut c3_static_max = 0.0f64;
    let mut c3_static_rows = Vec::new();
    for (id, cells, lengths, diff, bc) in [
        ("1D-P-64", vec![64], vec![1.0], vec![1.0], vec![P]),
        ("1D-N-64", vec![64], vec![1.0], vec![1.0], vec![N]),
        ("2D-PP-32", vec![32, 32], vec![1.0, 1.0], vec![1.0, 1.0], vec![P, P]),
        ("2D-NN-32", vec![32, 32], vec![1.0, 1.0], vec![1.0, 1.0], vec![N, N]),
        ("3D-PPP-16", vec![16, 16, 16], vec![1.0, 1.0, 1.0], vec![1.0, 1.0, 1.0], vec![P, P, P]),
        ("3D-NNN-16", vec![16, 16, 16], vec![1.0, 1.0, 1.0], vec![1.0, 1.0, 1.0], vec![N, N, N]),
    ] {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = CartesianLaplacian::new(grid, &diff).unwrap();
        assert!(op.structure().is_conservative());
        let mut seed = 0x5eed_0000 + op.dimension() as u64;
        let random: Vec<f64> = (0..op.dimension()).map(|_| 0.5 + lcg(&mut seed)).collect();
        let w = op.structure().weights();
        let f = apply_op(&op, &random);
        let vals = assemble_csc(&op, &random);
        let (_, abs) = csc_products(&op, &vals, &random);
        let total = neumaier(f.iter().zip(w).map(|(a, b)| a * b)).abs();
        let scale = neumaier(abs.iter().zip(w).map(|(a, b)| a * b));
        let defect = total / scale;
        c3_static_max = c3_static_max.max(defect);
        c3_static_rows.push(json!({"case": id, "defect": defect, "absolute": total}));
    }

    let mut c3_dynamic_rows = Vec::new();
    let mut c3_dynamic_max = 0.0f64;
    let schedule = OutputSchedule::new(vec![0.0, 0.25]).unwrap();
    for (id, cells, lengths, diff, bc) in [
        ("1D-P-32", vec![32], vec![1.0], vec![1.0], vec![P]),
        ("1D-N-32", vec![32], vec![1.0], vec![1.0], vec![N]),
        ("2D-PP-16x16", vec![16, 16], vec![1.0, 1.0], vec![1.0, 1.0], vec![P, P]),
        ("2D-NN-16x16", vec![16, 16], vec![1.0, 1.0], vec![1.0, 1.0], vec![N, N]),
    ] {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = Arc::new(CartesianLaplacian::new(grid, &diff).unwrap());
        let (u0, _) = manufactured(op.grid(), &diff, FactorKind::Frozen);
        let w = op.structure().weights();
        let mass0 = neumaier(u0.iter().zip(w).map(|(a, b)| a * b));
        let prob = make_homogeneous_ode_problem(op.clone());
        let cfg = AdaptiveStepConfig::legacy_rodas(1e-12, 1e-11, 1e-3, 100_000, 0.25).unwrap();
        let res = integrate_rodas5p_fast_observed(&prob, (0.0, 0.25), &u0, &cfg, &schedule).unwrap();
        assert!(res.observed.success);
        let u_end = res.observed.y.last().unwrap();
        let mass_end = neumaier(u_end.iter().zip(w).map(|(a, b)| a * b));
        let rel_drift = (mass_end - mass0).abs() / mass0.abs();
        c3_dynamic_max = c3_dynamic_max.max(rel_drift);
        c3_dynamic_rows.push(json!({
            "case": id,
            "mass_initial": mass0,
            "mass_final": mass_end,
            "relative_mass_drift": rel_drift,
            "accepted_steps": res.accepted_steps,
        }));
    }

    // 3. C4 / C5 / C6 checks
    let mut c456_rows = Vec::new();
    let mut c456_all_pass = true;
    for (cells, lengths, diff, bc) in [
        (vec![20], vec![1.0], vec![0.7], vec![P]),
        (vec![20], vec![1.0], vec![0.7], vec![N]),
        (vec![20], vec![1.0], vec![0.7], vec![D]),
        (vec![12, 10], vec![1.0, 2.0], vec![1.0, 0.3], vec![P, P]),
        (vec![12, 10], vec![1.0, 2.0], vec![1.0, 0.3], vec![N, D]),
        (vec![6, 5, 4], vec![1.0, 2.0, 0.5], vec![1.0, 0.5, 0.1], vec![P, N, D]),
        (vec![6, 5, 4], vec![1.0, 1.0, 1.0], vec![1.0, 1.0, 1.0], vec![D, D, D]),
    ] {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = CartesianLaplacian::new(grid, &diff).unwrap();
        let n = op.dimension();
        let mut seed = 17 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.5 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();

        let mut jvp = vec![0.0; n];
        op.jvp_into(0.0, &u, &v, &mut jvp).unwrap();
        let bitwise = apply_op(&op, &v)
            .iter()
            .zip(&jvp)
            .all(|(a, b)| a.to_bits() == b.to_bits());
        let values = assemble_csc(&op, &u);
        let (jv, abs) = csc_products(&op, &values, &v);
        let scale = max_abs(&abs);
        let csc_rel = linf_diff(&jv, &jvp) / scale;
        let delta = 1e-6 * max_abs(&u).max(1.0) / max_abs(&v);
        let up: Vec<f64> = u.iter().zip(&v).map(|(a, b)| a + delta * b).collect();
        let um: Vec<f64> = u.iter().zip(&v).map(|(a, b)| a - delta * b).collect();
        let (fp, fm) = (apply_op(&op, &up), apply_op(&op, &um));
        let fd_rel = fp.iter().zip(&fm).zip(&jvp).fold(0.0f64, |m, ((a, b), c)| {
            m.max(((a - b) / (2.0 * delta) - c).abs())
        }) / scale;

        let s = op.structure();
        let cert = certify_weighted_self_adjoint(&op);
        let w = s.weights();
        let dot = |a: &[f64], b: &[f64]| -> f64 { (0..n).map(|i| w[i] * a[i] * b[i]).sum() };
        let (lu, lv) = (apply_op(&op, &u), apply_op(&op, &v));
        let sym = (dot(&u, &lv) - dot(&v, &lu)).abs()
            / (dot(&u, &u).sqrt() * dot(&lv, &lv).sqrt()
                + dot(&v, &v).sqrt() * dot(&lu, &lu).sqrt());
        let rayleigh = dot(&v, &lv) / dot(&v, &v);
        let closed = bc.iter().all(|b| *b != D);
        let pass = bitwise
            && csc_rel <= 1e-12
            && fd_rel <= 1e-6
            && s.stencil_radius() == 1
            && s.order() == SpatialOrder::Second
            && s.is_linear()
            && s.is_conservative() == closed
            && cert.is_ok()
            && sym <= 1e-12
            && rayleigh <= 0.0;
        c456_all_pass &= pass;
        c456_rows.push(json!({
            "cells": cells,
            "boundaries": bc.iter().map(|b| bc_name(*b)).collect::<Vec<_>>(),
            "jvp_bitwise": bitwise,
            "csc_rel_defect": csc_rel,
            "fd_rel_defect": fd_rel,
            "stencil_radius": s.stencil_radius(),
            "is_conservative": s.is_conservative(),
            "certificate_ok": cert.is_ok(),
            "certificate_symmetry_defect": cert.as_ref().ok().map(|c| c.symmetry_defect),
            "certificate_dissipativity_margin": cert.as_ref().ok().map(|c| c.dissipativity_margin),
            "random_symmetry_defect": sym,
            "random_rayleigh": rayleigh,
            "pass": pass,
        }));
    }

    json!({
        "c1_secondary_eigenvectors": eigen,
        "c1_secondary_periodic_truncation": periodic_trunc,
        "c3_static_conservation": {
            "max_defect": c3_static_max,
            "pass": c3_static_max <= 1e-12,
            "rows": c3_static_rows,
        },
        "c3_dynamic_conservation": {
            "max_relative_mass_drift": c3_dynamic_max,
            "pass": c3_dynamic_max <= 1e-12,
            "rows": c3_dynamic_rows,
        },
        "c4_c5_c6": {
            "all_pass": c456_all_pass,
            "rows": c456_rows,
        },
    })
}

fn main() {
    let t0 = Instant::now();
    let steady = run_steady_helmholtz_study();
    let t_steady = t0.elapsed().as_secs_f64();

    let t1 = Instant::now();
    let ablation = run_anisotropic_3d_pnd_ablation();
    let t_ablation = t1.elapsed().as_secs_f64();

    let t2 = Instant::now();
    let parabolic = run_parabolic_spatial_refinement();
    let t_parabolic = t2.elapsed().as_secs_f64();

    let t3 = Instant::now();
    let temporal = run_temporal_refinement_separation();
    let t_temporal = t3.elapsed().as_secs_f64();

    let t4 = Instant::now();
    let contracts = run_c1_secondary_c3_c4_c5_c6();
    let t_contracts = t4.elapsed().as_secs_f64();

    let report = json!({
        "schema": "vigilode.rc.dag_exec.p10_cartesian_raw.v1",
        "node": "P10",
        "operator": "rodas5p_integrators::mol::CartesianLaplacian (frozen r=1)",
        "steady_helmholtz_spatial_refinement": steady,
        "anisotropic_3d_pnd_axis_ablation": ablation,
        "parabolic_pde_spatial_refinement": parabolic,
        "temporal_refinement_space_time_separation": temporal,
        "independent_c1_secondary_c3_c4_c5_c6": contracts,
        "timings_seconds": {
            "steady_helmholtz": t_steady,
            "anisotropic_ablation": t_ablation,
            "parabolic_spatial": t_parabolic,
            "temporal_separation": t_temporal,
            "contracts": t_contracts,
            "total": t0.elapsed().as_secs_f64(),
        }
    });

    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
