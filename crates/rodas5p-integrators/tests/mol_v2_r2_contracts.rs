//! Contract tests for `rodas5p_integrators::mol::v2_r2` (`OPT_IN_R2_SBP_FV4`).
//!
//! Covers:
//! * C1: 11 Cartesian SBP Helmholtz convergence cases (`min_order >= 2.5`, every order `>= 1.9`);
//! * C7: 5 reaction-diffusion SBP truncation cases (`min_order >= 2.4`, every order `>= 1.9`);
//! * C2: Sphere FV4 harmonic band convergence, `Y11` pole first-order contract, transition
//!   metadata, and quantitative physical time-integration impact (`t in [0, 0.2]`);
//! * C3-C6: conservation, bitwise JVP, CSC/FD Jacobian checks, structure invariants, exact
//!   weighted NSD certification (`LDL^T`, separable Kronecker, pair-conductance SOS) and
//!   negative controls (`Nonlinear`, `Asymmetric`, `Indefinite`);
//! * Dirichlet `N < 4` default refusal and opt-in `FallbackUniformWPoly` disclosure;
//! * Pentadiagonal & low-order SPD preconditioners (exact 1D inversion, indefiniteness of
//!   naive tridiagonal truncation at `s = 1`, `WeightedCgWorkspace` vs Euclidean CG, GMRES
//!   iteration reduction in 2D anisotropic & sphere);
//! * Bitwise identity between `SpatialExecMode::Serial` and `SpatialExecMode::RayonParallel`;
//! * Zero heap allocations in hot loops verified via a thread-local counting allocator;
//! * Real ODE time-integrator consumers (`mol::ode_problem` -> `Rodas5pMfFastWorkspace`) with
//!   `LinePentadiagonalStagePreconditioner` and `LineLowOrderSpdStagePreconditioner`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::PI;
use std::sync::Arc;

use rodas5p_core::{
    ClosureOperator, CoreResult, IdentityPreconditioner, Preconditioner, WorkCounters,
};
use rodas5p_integrators::mol::v2_r2::{
    AllenCahn4Sbp, AxisDiscretizationIdentity, Brusselator4Sbp, CartesianLaplacian4Sbp,
    DirichletSmallGridPolicy, GrayScott4Sbp, LineLowOrderSpdPreconditioner,
    LineLowOrderSpdStagePreconditioner, LinePentadiagonalPreconditioner,
    LinePentadiagonalStagePreconditioner, NsdCertificationMethod, SineGordon4Sbp, SpatialExecMode,
    SphereLaplacian4Fv, StructureNsdRefusal, WeightedCgConfig, WeightedCgWorkspace,
    certify_pair_conductance_nsd, certify_separable_axis_nsd, certify_sphere_fv4_nsd,
    certify_weighted_self_adjoint_nsd,
};
use rodas5p_integrators::mol::{
    self, Boundary, CartesianGrid, CartesianLaplacian, CertificateRefusal,
    LineTridiagonalPreconditioner, MolOperator, OperatorStructure, SpatialOrder, SphereGrid,
    UpwindAdvection, certify_weighted_self_adjoint,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions,
};
use rodas5p_krylov::{GmresCapacity, GmresConfig, GmresWorkspace, solve_gmres_into};
use serde_json::{Value, json};

struct CountingAllocator;

thread_local! {
    static ALLOC_COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}

fn record_alloc() {
    let _ = ALLOC_COUNT.try_with(|c| {
        if let Some(n) = c.get() {
            c.set(Some(n + 1));
        }
    });
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_alloc();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_alloc();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_alloc();
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAllocator = CountingAllocator;

fn count_allocs<T>(f: impl FnOnce() -> T) -> (T, usize) {
    ALLOC_COUNT.with(|c| c.set(Some(0)));
    let out = f();
    let count = ALLOC_COUNT.with(|c| c.replace(None).unwrap_or(0));
    (out, count)
}

fn qual(test: &str, data: Value) {
    println!("V2_R2_QUAL {}", json!({"test": test, "data": data}));
}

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

fn orders(e: &[f64]) -> Vec<f64> {
    e.windows(2).map(|w| (w[0] / w[1]).log2()).collect()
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
    for (col, &vc) in v.iter().enumerate().take(n) {
        let range = p.col_ptr()[col]..p.col_ptr()[col + 1];
        for (&row, &val) in p.row_idx()[range.clone()].iter().zip(&values[range]) {
            jv[row] += val * vc;
            abs[row] += (val * vc).abs();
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

fn jvp_checks(op: &dyn MolOperator, u: &[f64], v: &[f64]) -> (bool, f64, f64) {
    let n = u.len();
    let mut jvp = vec![0.0; n];
    op.jvp_into(0.0, u, v, &mut jvp).unwrap();
    let bitwise = if op.structure().is_linear() {
        apply(op, v)
            .iter()
            .zip(&jvp)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    } else {
        true
    };
    let values = assemble(op, u);
    let (jv, abs) = csc_products(op, &values, v);
    let scale = max_abs(&abs);
    let csc = jv
        .iter()
        .zip(&jvp)
        .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
        / scale;
    let delta = 1e-6 * max_abs(u).max(1.0) / max_abs(v);
    let up: Vec<f64> = u.iter().zip(v).map(|(a, b)| a + delta * b).collect();
    let um: Vec<f64> = u.iter().zip(v).map(|(a, b)| a - delta * b).collect();
    let (fp, fm) = (apply(op, &up), apply(op, &um));
    let fd = fp.iter().zip(&fm).zip(&jvp).fold(0.0f64, |m, ((a, b), c)| {
        m.max(((a - b) / (2.0 * delta) - c).abs())
    }) / scale;
    (bitwise, csc, fd)
}

fn pattern_checks(op: &dyn MolOperator, u: &[f64]) -> (f64, bool, bool) {
    let s = op.structure();
    let p = s.pattern();
    let n = p.dimension();
    let (lower, upper) = s.bandwidth();
    let mut outside = 0.0f64;
    let mut e = vec![0.0; n];
    let mut col = vec![0.0; n];
    for j in 0..n {
        e.fill(0.0);
        e[j] = 1.0;
        op.jvp_into(0.0, u, &e, &mut col).unwrap();
        for (i, &value) in col.iter().enumerate() {
            if value != 0.0 && p.position(i, j).is_none() {
                outside = outside.max(value.abs());
            }
        }
    }
    let mut inside = true;
    for c in 0..n {
        for k in p.col_ptr()[c]..p.col_ptr()[c + 1] {
            let r = p.row_idx()[k];
            if r > c + lower || c > r + upper {
                inside = false;
            }
        }
    }
    let diagonal = (0..n).all(|i| p.position(i, i) == Some(p.diagonal_positions()[i]));
    (outside, inside, diagonal)
}

fn bc_name(b: Boundary) -> &'static str {
    match b {
        Boundary::Periodic => "P",
        Boundary::NeumannZero => "N",
        Boundary::DirichletZero => "D",
    }
}

fn factor(b: Boundary, x: f64, l: f64) -> (f64, f64) {
    match b {
        Boundary::Periodic => {
            let k = 2.0 * PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = s.exp();
            (g, k * k * (c * c - s) * g)
        }
        Boundary::NeumannZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = c.exp();
            (g, k * k * (s * s - c) * g)
        }
        Boundary::DirichletZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let e = (x / l).exp();
            (s * e, e * (-k * k * s + 2.0 * k * c / l + s / (l * l)))
        }
    }
}

fn manufactured_cartesian(grid: &CartesianGrid, diffusivity: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let dims = grid.dims();
    let mut u = vec![0.0; grid.count()];
    let mut lap = vec![0.0; grid.count()];
    for cell in 0..grid.count() {
        let x = grid.centre(cell);
        let parts: Vec<(f64, f64)> = (0..dims)
            .map(|a| factor(grid.boundaries()[a], x[a], grid.lengths()[a]))
            .collect();
        let product: f64 = parts.iter().map(|p| p.0).product();
        u[cell] = product;
        lap[cell] = (0..dims)
            .map(|a| {
                let others: f64 = (0..dims).filter(|&b| b != a).map(|b| parts[b].0).product();
                diffusivity[a] * parts[a].1 * others
            })
            .sum();
    }
    (u, lap)
}

struct CartCase {
    id: &'static str,
    cells: fn(usize) -> Vec<usize>,
    ladder: Vec<usize>,
    lengths: Vec<f64>,
    diffusivity: Vec<f64>,
    boundaries: Vec<Vec<Boundary>>,
}

fn cartesian_cases() -> Vec<CartCase> {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    vec![
        CartCase {
            id: "1D",
            cells: |m| vec![m],
            ladder: vec![32, 64, 128, 256],
            lengths: vec![1.0],
            diffusivity: vec![1.0],
            boundaries: vec![vec![P], vec![N], vec![D]],
        },
        CartCase {
            id: "2D",
            cells: |m| vec![m, m],
            ladder: vec![16, 32, 64, 128],
            lengths: vec![1.0, 1.0],
            diffusivity: vec![1.0, 1.0],
            boundaries: vec![vec![P, P], vec![N, N], vec![D, D], vec![P, D]],
        },
        CartCase {
            id: "3D",
            cells: |m| vec![m, m, m],
            ladder: vec![8, 16, 32],
            lengths: vec![1.0, 1.0, 1.0],
            diffusivity: vec![1.0, 1.0, 1.0],
            boundaries: vec![vec![P, P, P], vec![N, N, N], vec![D, D, D]],
        },
        CartCase {
            id: "3D-anisotropic-box",
            cells: |m| vec![m, m, m / 2],
            ladder: vec![8, 16, 32],
            lengths: vec![1.0, 2.0, 0.5],
            diffusivity: vec![1.0, 0.5, 0.1],
            boundaries: vec![vec![P, N, D]],
        },
    ]
}

#[test]
fn c1_v2_cartesian_sbp_all_11_cases_converge_above_1_9() {
    let mut rows = Vec::new();
    let mut worst = f64::INFINITY;
    let cg_cfg = WeightedCgConfig {
        rtol: 1e-11,
        atol: 0.0,
        max_iterations: 200_000,
        use_initial_guess: false,
    };

    for case in cartesian_cases() {
        for bc in &case.boundaries {
            let mut errors = Vec::new();
            let mut detail = Vec::new();
            for &m in &case.ladder {
                let grid = CartesianGrid::new(&(case.cells)(m), &case.lengths, bc).unwrap();
                let op = CartesianLaplacian4Sbp::new(grid, &case.diffusivity).unwrap();
                assert_eq!(op.structure().order(), SpatialOrder::Fourth);
                assert_eq!(op.structure().stencil_radius(), 2);
                let (u, lap) = manufactured_cartesian(op.grid(), &case.diffusivity);
                let f: Vec<f64> = u.iter().zip(&lap).map(|(a, b)| a - b).collect();

                let mut pc = LineLowOrderSpdPreconditioner::for_cartesian(&op, 0).unwrap();
                pc.update(1.0).unwrap();
                let mut cg = WeightedCgWorkspace::new(op.dimension()).unwrap();
                let mut uh = vec![0.0; op.dimension()];
                let rep = cg
                    .solve_shifted_into(&op, 1.0, &f, &mut uh, Some(&pc), &cg_cfg)
                    .unwrap();
                assert!(
                    rep.converged && !rep.breakdown && rep.true_w_rel_residual <= 1e-11,
                    "W-PCG failed on {} {:?} m={m}: {rep:?}",
                    case.id,
                    bc
                );

                let e = uh
                    .iter()
                    .zip(&u)
                    .fold(0.0f64, |acc, (a, b)| acc.max((a - b).abs()))
                    / max_abs(&u);
                errors.push(e);
                detail.push(json!({
                    "m": m,
                    "cells": op.grid().cells(),
                    "error": e,
                    "w_pcg_iterations": rep.iterations,
                    "w_pcg_true_rel_residual": rep.true_w_rel_residual,
                }));
            }
            let o = orders(&errors);
            worst = o.iter().fold(worst, |acc, &x| acc.min(x));
            let boundary: Vec<&str> = bc.iter().map(|b| bc_name(*b)).collect();
            let case_pass = o.iter().all(|&x| x >= 1.9);
            rows.push(json!({
                "case": case.id,
                "boundaries": boundary,
                "levels": detail,
                "errors": errors,
                "orders": o,
                "pass": case_pass,
            }));
        }
    }

    assert_eq!(rows.len(), 11);
    let pass = rows.iter().all(|r| r["pass"].as_bool() == Some(true)) && worst >= 2.5;
    qual(
        "c1_v2_cartesian_sbp",
        json!({"cases": rows.len(), "min_order": worst, "rows": rows, "pass": pass}),
    );
    assert!(
        pass,
        "Cartesian 4Sbp convergence failed: min_order={worst} (required >= 2.5 and all >= 1.9)"
    );
}

fn product_field(grid: &CartesianGrid, phase: f64) -> (Vec<f64>, Vec<f64>) {
    let n = grid.count();
    let dims = grid.dims();
    let (mut u, mut lap) = (vec![0.0; n], vec![0.0; n]);
    for cell in 0..n {
        let x = grid.centre(cell);
        let parts: Vec<(f64, f64)> = (0..dims)
            .map(|a| {
                let k = 2.0 * PI / grid.lengths()[a];
                let (s, c) = (k * x[a] + phase).sin_cos();
                let g = s.exp();
                (g, k * k * (c * c - s) * g)
            })
            .collect();
        u[cell] = parts.iter().map(|p| p.0).product();
        lap[cell] = (0..dims)
            .map(|a| {
                parts[a].1
                    * (0..dims)
                        .filter(|&b| b != a)
                        .map(|b| parts[b].0)
                        .product::<f64>()
            })
            .sum();
    }
    (u, lap)
}

#[derive(Clone, Copy, Debug)]
enum ReactionModel {
    GrayScott,
    Brusselator,
    AllenCahn,
    SineGordon,
}

const GS: (f64, f64, f64, f64) = (2.0e-3, 1.0e-3, 0.04, 0.06);
const BR: (f64, f64, f64, f64) = (1.0, 3.4, 2.0e-3, 4.0e-3);
const AC: f64 = 1.0e-2;
const SG: f64 = 0.5;

fn build_reaction(model: ReactionModel, grid: CartesianGrid) -> Box<dyn MolOperator> {
    match model {
        ReactionModel::GrayScott => {
            Box::new(GrayScott4Sbp::new(grid, GS.0, GS.1, GS.2, GS.3).unwrap())
        }
        ReactionModel::Brusselator => {
            Box::new(Brusselator4Sbp::new(grid, BR.0, BR.1, BR.2, BR.3).unwrap())
        }
        ReactionModel::AllenCahn => Box::new(AllenCahn4Sbp::new(grid, AC).unwrap()),
        ReactionModel::SineGordon => Box::new(SineGordon4Sbp::new(grid, SG).unwrap()),
    }
}

fn manufactured_reaction(model: ReactionModel, grid: &CartesianGrid) -> (Vec<f64>, Vec<f64>) {
    let (a, lap_a) = product_field(grid, 0.0);
    let (b, lap_b) = product_field(grid, 1.0);
    let n = grid.count();
    match model {
        ReactionModel::GrayScott | ReactionModel::Brusselator | ReactionModel::SineGordon => {
            let mut y = vec![0.0; 2 * n];
            let mut f = vec![0.0; 2 * n];
            for i in 0..n {
                let (u, v) = (0.3 * a[i], 0.2 * b[i]);
                let (lu, lv) = (0.3 * lap_a[i], 0.2 * lap_b[i]);
                y[2 * i] = u;
                y[2 * i + 1] = v;
                let (fu, fv) = match model {
                    ReactionModel::GrayScott => (
                        GS.0 * lu - u * v * v + GS.2 * (1.0 - u),
                        GS.1 * lv + u * v * v - (GS.2 + GS.3) * v,
                    ),
                    ReactionModel::Brusselator => (
                        BR.0 + u * u * v - (BR.1 + 1.0) * u + BR.2 * lu,
                        BR.1 * u - u * u * v + BR.3 * lv,
                    ),
                    _ => (v, SG * lu - u.sin()),
                };
                f[2 * i] = fu;
                f[2 * i + 1] = fv;
            }
            (y, f)
        }
        ReactionModel::AllenCahn => {
            let y: Vec<f64> = a.iter().map(|x| 0.5 * x - 0.6).collect();
            let f = (0..n)
                .map(|i| AC * 0.5 * lap_a[i] + y[i] - y[i] * y[i] * y[i])
                .collect();
            (y, f)
        }
    }
}

#[test]
fn c7_v2_reaction_sbp_all_5_cases_converge_above_1_9() {
    let mut rows = Vec::new();
    let mut worst = f64::INFINITY;
    let mut cases: Vec<(ReactionModel, usize, Vec<usize>)> = [
        ReactionModel::GrayScott,
        ReactionModel::Brusselator,
        ReactionModel::AllenCahn,
        ReactionModel::SineGordon,
    ]
    .into_iter()
    .map(|m| (m, 2usize, vec![16usize, 32, 64, 128]))
    .collect();
    cases.push((ReactionModel::GrayScott, 3, vec![8, 16, 32]));

    for (model, dims, ladder) in cases {
        let mut errors = Vec::new();
        for &m in &ladder {
            let cells = vec![m; dims];
            let lengths: Vec<f64> = [1.0, 2.0, 0.5][..dims].to_vec();
            let grid =
                CartesianGrid::new(&cells, &lengths, &[Boundary::Periodic; 3][..dims]).unwrap();
            let op = build_reaction(model, grid.clone());
            assert_eq!(op.structure().order(), SpatialOrder::Fourth);
            assert_eq!(op.structure().stencil_radius(), 2);
            let (y, exact) = manufactured_reaction(model, &grid);
            let fh = apply(op.as_ref(), &y);
            errors.push(
                fh.iter()
                    .zip(&exact)
                    .fold(0.0f64, |acc, (a, b)| acc.max((a - b).abs()))
                    / max_abs(&exact),
            );
        }
        let o = orders(&errors);
        worst = o.iter().fold(worst, |acc, &x| acc.min(x));
        let ok = o.iter().all(|&x| x >= 1.9);
        rows.push(json!({
            "model": format!("{model:?}"),
            "dims": dims,
            "ladder": ladder,
            "errors": errors,
            "orders": o,
            "pass": ok,
        }));
    }

    assert_eq!(rows.len(), 5);
    let pass = rows.iter().all(|r| r["pass"].as_bool() == Some(true)) && worst >= 2.4;
    qual(
        "c7_v2_reaction_sbp",
        json!({"cases": rows.len(), "min_order": worst, "rows": rows, "pass": pass}),
    );
    assert!(
        pass,
        "Reaction 4Sbp convergence failed: min_order={worst} (required >= 2.4 and all >= 1.9)"
    );
}

type Harmonic = (&'static str, f64, fn(f64, f64) -> f64);

fn harmonics() -> [Harmonic; 5] {
    [
        ("Y10", 1.0, |t, _| t.cos()),
        ("Y20", 2.0, |t, _| 1.5 * t.cos().powi(2) - 0.5),
        ("Y11", 1.0, |t, p| t.sin() * p.cos()),
        ("Y21", 2.0, |t, p| t.sin() * t.cos() * p.cos()),
        ("Y22", 2.0, |t, p| t.sin().powi(2) * (2.0 * p).cos()),
    ]
}

fn sphere_field(grid: &SphereGrid, f: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    (0..grid.count())
        .map(|cell| {
            let (t, p) = grid.centre(cell);
            f(t, p)
        })
        .collect()
}

#[test]
fn c2_v2_sphere_fv4_band_and_pole_and_transition_physical_impact() {
    const RADIUS: f64 = 2.0;
    const DIFFUSIVITY: f64 = 0.5;
    const LADDER: [usize; 4] = [16, 32, 64, 128];

    let modes = harmonics();
    let mut band_errors: Vec<Vec<f64>> = vec![Vec::new(); modes.len()];
    let mut pole_errors: Vec<Vec<f64>> = vec![Vec::new(); modes.len()];
    let mut weighted_errors: Vec<Vec<f64>> = vec![Vec::new(); modes.len()];

    for nt in LADDER {
        let grid = SphereGrid::new(nt, 2 * nt, RADIUS).unwrap();
        let op = SphereLaplacian4Fv::new(grid.clone(), DIFFUSIVITY).unwrap();
        assert_eq!(op.structure().order(), SpatialOrder::Fourth);
        assert_eq!(op.structure().stencil_radius(), 2);

        let meta = op.transition_ring_metadata();
        assert_eq!(meta.rings, nt);
        assert_eq!(meta.polar_cap_rings, [0, nt - 1]);
        assert_eq!(meta.transition_rings, vec![1, 2, nt - 3, nt - 2]);
        assert_eq!(meta.fourth_order_interior_range, (3, nt - 3));
        assert!(meta.transition_area_fraction > 0.0 && meta.transition_area_fraction < 0.25);

        let (c1, c2) = op.pair_conductances();
        assert_eq!(c1.len(), nt - 1);
        assert_eq!(c2.len(), nt - 2);
        assert!(certify_pair_conductance_nsd(c1, c2).is_ok());

        let np = grid.longitudes();
        let w = op.structure().weights();
        for (m, (_, l, f)) in modes.iter().enumerate() {
            let y = sphere_field(&grid, f);
            let ly = apply(&op, &y);
            let lambda = -DIFFUSIVITY * l * (l + 1.0) / (RADIUS * RADIUS);
            let scale = lambda.abs() * max_abs(&y);
            let mut band = 0.0f64;
            let mut pole = 0.0f64;
            for cell in 0..grid.count() {
                let (t, _) = grid.centre(cell);
                let e = (ly[cell] - lambda * y[cell]).abs() / scale;
                if (PI / 6.0..=5.0 * PI / 6.0).contains(&t) {
                    band = band.max(e);
                }
                let ring = cell / np;
                if ring == 0 || ring + 1 == nt {
                    pole = pole.max(e);
                }
            }
            let num = neumaier(
                ly.iter()
                    .zip(&y)
                    .zip(w)
                    .map(|((a, b), c)| c * (a - lambda * b).powi(2)),
            );
            let den = neumaier(y.iter().zip(w).map(|(b, c)| c * (lambda * b).powi(2)));
            band_errors[m].push(band);
            pole_errors[m].push(pole);
            weighted_errors[m].push((num / den).sqrt());
        }
    }

    let mut band_pass = true;
    let mut pole_pass = true;
    let mut mode_rows = Vec::new();
    for (m, (name, l, _)) in modes.iter().enumerate() {
        let bo = orders(&band_errors[m]);
        let po = orders(&pole_errors[m]);
        let ok = bo.iter().all(|&x| x >= 1.9);
        band_pass &= ok;
        if *name == "Y11" {
            pole_pass &= po.iter().all(|&x| (0.8..=1.2).contains(&x));
        }
        mode_rows.push(json!({
            "mode": name,
            "degree": l,
            "band_errors": band_errors[m],
            "band_orders": bo,
            "pole_orders": po,
            "weighted_l2_errors": weighted_errors[m],
            "weighted_l2_orders": orders(&weighted_errors[m]),
        }));
    }

    // Physical time-integration test over t in [0, 0.2] via mol::ode_problem & Rodas5pMfFastWorkspace.
    let t_end = 0.2;
    let linear_cfg = RoutingOptions::default().matrix_free;
    let adaptive_cfg = AdaptiveStepConfig {
        rtol: 1e-9,
        atol: 1e-11,
        initial_step: 1e-3,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let sched = OutputSchedule::new(vec![0.0, t_end]).unwrap();
    let coeffs = [(0usize, 0.4f64), (1, 0.3), (2, 0.25), (4, 0.2)];

    let mut phys_band_l2 = Vec::new();
    let mut phys_polar_l2 = Vec::new();
    let mut phys_modal_err = Vec::new();
    let mut phys_rows = Vec::new();

    for nt in [16usize, 32usize] {
        let grid = SphereGrid::new(nt, 2 * nt, RADIUS).unwrap();
        let op = Arc::new(SphereLaplacian4Fv::new(grid.clone(), DIFFUSIVITY).unwrap());
        let problem = mol::ode_problem(op.clone()).unwrap();
        let n = op.dimension();
        let np = grid.longitudes();
        let w = op.structure().weights();

        let mut y0 = vec![1.0; n];
        let mut exact = vec![1.0; n];
        let mut basis_fields = Vec::new();
        for &(m_idx, amp) in &coeffs {
            let (_, l, f) = modes[m_idx];
            let lambda = -DIFFUSIVITY * l * (l + 1.0) / (RADIUS * RADIUS);
            let decay = (lambda * t_end).exp();
            let phi = sphere_field(&grid, f);
            for ((y0_i, ex_i), &phi_i) in y0.iter_mut().zip(&mut exact).zip(&phi) {
                *y0_i += amp * phi_i;
                *ex_i += amp * decay * phi_i;
            }
            basis_fields.push((modes[m_idx].0, amp * decay, phi));
        }

        let pc = LinePentadiagonalStagePreconditioner::new(op.as_ref(), 0, 0.0, &y0).unwrap();
        let mut work = Rodas5pMfFastWorkspace::new(&problem, &linear_cfg).unwrap();
        work.set_gmres_into(true);
        work.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
            .unwrap();
        work.set_stage_preconditioner(Some(Box::new(pc))).unwrap();
        let res = work
            .integrate_observed(&problem, (0.0, t_end), &y0, &adaptive_cfg, &sched)
            .unwrap();
        assert!(
            res.observed.success,
            "sphere FV4 ODE solve failed for nt={nt}"
        );
        let y_end = res.observed.y.last().unwrap();

        let mass0 = neumaier(y0.iter().zip(w).map(|(a, b)| a * b));
        let mass1 = neumaier(y_end.iter().zip(w).map(|(a, b)| a * b));
        let mass_defect = (mass1 - mass0).abs() / mass0.abs();
        assert!(
            mass_defect <= 1e-13,
            "sphere FV4 mass conservation defect {mass_defect:e} exceeded 1e-13"
        );

        let mut band_num = 0.0;
        let mut band_den = 0.0;
        let mut polar_num = 0.0;
        let mut polar_den = 0.0;
        for cell in 0..n {
            let (t, _) = grid.centre(cell);
            let ring = cell / np;
            let diff2 = w[cell] * (y_end[cell] - exact[cell]).powi(2);
            let ref2 = w[cell] * exact[cell].powi(2);
            if (PI / 6.0..=5.0 * PI / 6.0).contains(&t) {
                band_num += diff2;
                band_den += ref2;
            }
            if ring <= 2 || ring + 3 >= nt {
                polar_num += diff2;
                polar_den += ref2;
            }
        }
        let b_l2 = (band_num / band_den).sqrt();
        let p_l2 = (polar_num / polar_den).sqrt();
        phys_band_l2.push(b_l2);
        phys_polar_l2.push(p_l2);

        let mut max_modal = 0.0f64;
        for (_, expected_amp, phi) in &basis_fields {
            let num = neumaier(
                y_end
                    .iter()
                    .zip(phi)
                    .zip(w)
                    .map(|((&u_i, &p_i), &wi)| wi * (u_i - 1.0) * p_i),
            );
            let den = neumaier(phi.iter().zip(w).map(|(&p_i, &wi)| wi * p_i * p_i));
            let err = (num / den - expected_amp).abs() / expected_amp.abs();
            max_modal = max_modal.max(err);
        }
        phys_modal_err.push(max_modal);
        phys_rows.push(json!({
            "nt": nt,
            "np": np,
            "mass_defect": mass_defect,
            "band_l2_error": b_l2,
            "polar_and_transition_l2_error": p_l2,
            "max_modal_decay_rel_error": max_modal,
            "accepted_steps": res.accepted_steps,
            "jvp_calls": res.observed.counters.jvp_calls,
        }));
    }

    qual(
        "c2_v2_sphere_fv4",
        json!({
            "harmonics": mode_rows,
            "band_pass": band_pass,
            "pole_pass": pole_pass,
            "time_integration_t02": phys_rows,
        }),
    );

    assert!(band_pass, "sphere FV4 band convergence failed (< 1.9)");
    assert!(pole_pass, "sphere FV4 Y11 pole first-order contract failed");
    assert!(
        phys_band_l2[1] < phys_band_l2[0] / 3.0 && phys_band_l2[1] < 1e-3,
        "sphere FV4 physical band L2 did not converge cleanly from nt=16 to nt=32: {phys_band_l2:?}"
    );
    assert!(
        phys_polar_l2[1] < phys_polar_l2[0],
        "sphere FV4 polar/transition L2 error did not decrease: {phys_polar_l2:?}"
    );
    assert!(
        phys_modal_err[1] < phys_modal_err[0] / 2.5 && phys_modal_err[1] < 2e-3,
        "sphere FV4 modal decay error did not converge cleanly: {phys_modal_err:?}"
    );
}

/// Custom linear symmetric indefinite operator reusing an existing CSC pattern for negative
/// control of [`certify_weighted_self_adjoint_nsd`].
struct IndefiniteDiagOperator {
    structure: OperatorStructure,
    diag: Vec<f64>,
}

impl MolOperator for IndefiniteDiagOperator {
    fn name(&self) -> &str {
        "test-indefinite-diag"
    }

    fn structure(&self) -> &OperatorStructure {
        &self.structure
    }

    fn apply_into(&self, _t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        for ((o, &d), &ui) in out.iter_mut().zip(&self.diag).zip(u) {
            *o = d * ui;
        }
        Ok(())
    }

    fn jvp_into(&self, t: f64, _u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        self.apply_into(t, v, out)
    }

    fn jacobian_values_into(&self, _t: f64, _u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        values.fill(0.0);
        for (&pos, &d) in self
            .structure
            .pattern()
            .diagonal_positions()
            .iter()
            .zip(&self.diag)
        {
            values[pos] = d;
        }
        Ok(())
    }
}

#[test]
fn c3_c4_c5_c6_v2_conservation_jvp_csc_fd_structure_nsd_and_refusals() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};

    // 1. Cartesian 4Sbp across 1D, 2D, 3D and all BCs (including N = 4 Dirichlet boundary).
    type CartCfg = (Vec<usize>, Vec<f64>, Vec<f64>, Vec<Boundary>);
    let cart_configs: Vec<CartCfg> = vec![
        (vec![20], vec![1.0], vec![0.7], vec![P]),
        (vec![20], vec![1.0], vec![0.7], vec![N]),
        (vec![20], vec![1.0], vec![0.7], vec![D]),
        (vec![4], vec![1.0], vec![0.7], vec![D]),
        (vec![2], vec![1.0], vec![0.7], vec![P]),
        (vec![3], vec![1.0], vec![0.7], vec![N]),
        (vec![10, 8], vec![1.0, 2.0], vec![1.0, 0.3], vec![P, P]),
        (vec![10, 8], vec![1.0, 2.0], vec![1.0, 0.3], vec![N, D]),
        (
            vec![6, 5, 4],
            vec![1.0, 2.0, 0.5],
            vec![1.0, 0.5, 0.1],
            vec![P, N, D],
        ),
        (
            vec![5, 5, 5],
            vec![1.0, 1.0, 1.0],
            vec![1.0, 1.0, 1.0],
            vec![N, N, N],
        ),
    ];

    for (cells, lengths, diffusivity, bc) in cart_configs {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = CartesianLaplacian4Sbp::new(grid, &diffusivity).unwrap();
        let n = op.dimension();
        let mut seed = 101 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.5 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();

        let (bitwise, csc, fd) = jvp_checks(&op, &u, &v);
        let (outside, inside, diagonal) = pattern_checks(&op, &u);
        assert!(
            bitwise && csc <= 1e-12 && fd <= 1e-6,
            "C4 fail on {cells:?} {bc:?}"
        );
        assert!(
            outside == 0.0 && inside && diagonal,
            "C5 fail on {cells:?} {bc:?}"
        );
        assert_eq!(op.structure().stencil_radius(), 2);

        let volume: f64 = lengths.iter().product();
        let w_err = (neumaier(op.structure().weights().iter().copied()) - volume).abs() / volume;
        assert!(w_err <= 1e-12, "weight sum defect {w_err:e}");

        let closed = bc.iter().all(|b| *b != D);
        assert_eq!(op.structure().is_conservative(), closed);
        if closed {
            let (defect, _) = conservation(&op, &u);
            assert!(defect <= 1e-12, "C3 conservation defect {defect:e}");
        }

        let cert_full = certify_weighted_self_adjoint_nsd(&op).unwrap();
        assert!(cert_full.symmetry_defect <= cert_full.symmetry_tolerance);
        assert!(cert_full.min_pivot > 0.0);

        let cert_sep = certify_separable_axis_nsd(&op).unwrap();
        assert_eq!(
            cert_sep.method,
            NsdCertificationMethod::SeparableAxisKronecker
        );
        assert!(cert_sep.min_pivot > 0.0);
    }

    // Legacy Gershgorin certificate refuses wide-stencil r=2 Cartesian (demonstrating why NSD
    // factorization is required).
    let wide_1d = CartesianLaplacian4Sbp::line(16, 1.0, 1.0, P).unwrap();
    assert!(matches!(
        certify_weighted_self_adjoint(&wide_1d),
        Err(CertificateRefusal::NotDissipative { .. })
    ));

    // 2. Sphere FV4 across small & regular grids.
    for (nt, np) in [(8usize, 16usize), (5, 7), (4, 2), (6, 4), (4, 3)] {
        let grid = SphereGrid::new(nt, np, 2.0).unwrap();
        let op = SphereLaplacian4Fv::new(grid, 0.5).unwrap();
        let n = op.dimension();
        let mut seed = 211 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.5 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();

        let (bitwise, csc, fd) = jvp_checks(&op, &u, &v);
        let (outside, inside, diagonal) = pattern_checks(&op, &u);
        assert!(
            bitwise && csc <= 1e-12 && fd <= 1e-6,
            "Sphere C4 fail {nt}x{np}"
        );
        assert!(
            outside == 0.0 && inside && diagonal,
            "Sphere C5 fail {nt}x{np}"
        );
        assert_eq!(op.structure().stencil_radius(), 2);

        let area = 4.0 * PI * 4.0;
        let w_err = (neumaier(op.structure().weights().iter().copied()) - area).abs() / area;
        assert!(w_err <= 1e-12);

        let (defect, _) = conservation(&op, &u);
        assert!(defect <= 1e-12, "Sphere C3 defect {defect:e}");
        assert!(max_abs(&apply(&op, &vec![1.0; n])) == 0.0);

        let cert_full = certify_weighted_self_adjoint_nsd(&op).unwrap();
        assert!(cert_full.min_pivot > 0.0);
        let cert_sos = certify_sphere_fv4_nsd(&op).unwrap();
        assert_eq!(cert_sos.method, NsdCertificationMethod::PairConductanceSos);
        assert!(cert_sos.min_pivot > 0.0);
    }

    // 3. Reaction-diffusion 4Sbp C4/C5 + Nonlinear refusal.
    let rgrid = CartesianGrid::new(&[8, 6], &[1.0, 2.0], &[N, D]).unwrap();
    for model in [
        ReactionModel::GrayScott,
        ReactionModel::Brusselator,
        ReactionModel::AllenCahn,
        ReactionModel::SineGordon,
    ] {
        let op = build_reaction(model, rgrid.clone());
        let n = op.dimension();
        let mut seed = 313 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.25 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
        let (_, csc, fd) = jvp_checks(op.as_ref(), &u, &v);
        let (outside, inside, diagonal) = pattern_checks(op.as_ref(), &u);
        assert!(csc <= 1e-12 && fd <= 1e-6, "Reaction C4 fail {model:?}");
        assert!(
            outside == 0.0 && inside && diagonal,
            "Reaction C5 fail {model:?}"
        );
        assert_eq!(op.structure().stencil_radius(), 2);
        assert_eq!(
            certify_weighted_self_adjoint_nsd(op.as_ref()),
            Err(StructureNsdRefusal::Nonlinear)
        );
    }

    // 4. Asymmetric refusal (UpwindAdvection).
    let adv =
        UpwindAdvection::new(CartesianGrid::new(&[12], &[1.0], &[P]).unwrap(), &[1.0]).unwrap();
    assert!(matches!(
        certify_weighted_self_adjoint_nsd(&adv),
        Err(StructureNsdRefusal::Asymmetric { .. })
    ));

    // 5. Indefinite negative controls (both direct LDL^T and pair-conductance SOS).
    let base_lin = CartesianLaplacian::line(4, 1.0, 1.0, P).unwrap();
    let indef = IndefiniteDiagOperator {
        structure: base_lin.structure().clone(),
        diag: vec![1.0, -2.0, -2.0, -2.0],
    };
    assert!(matches!(
        certify_weighted_self_adjoint_nsd(&indef),
        Err(StructureNsdRefusal::Indefinite { pivot_index: 0, .. })
    ));
    assert!(matches!(
        certify_pair_conductance_nsd(&[1.0, 1.0], &[-0.6]),
        Err(StructureNsdRefusal::Indefinite { .. })
    ));
}

#[test]
fn dirichlet_small_grid_n_lt_4_refuses_by_default_and_discloses_fallback_identity() {
    use Boundary::{DirichletZero as D, Periodic as P};

    for n in [2usize, 3usize] {
        let g1 = CartesianGrid::new(&[n], &[1.0], &[D]).unwrap();
        assert!(CartesianLaplacian4Sbp::new(g1.clone(), &[1.0]).is_err());
        assert!(GrayScott4Sbp::new(g1.clone(), 1e-3, 5e-4, 0.04, 0.06).is_err());
        assert!(Brusselator4Sbp::new(g1.clone(), 1.0, 3.4, 1e-3, 2e-3).is_err());
        assert!(AllenCahn4Sbp::new(g1.clone(), 1e-2).is_err());
        assert!(SineGordon4Sbp::new(g1.clone(), 0.5).is_err());

        let fb = CartesianLaplacian4Sbp::new_with_policy(
            g1.clone(),
            &[1.0],
            DirichletSmallGridPolicy::FallbackUniformWPoly,
            SpatialExecMode::Serial,
        )
        .unwrap();
        assert_eq!(
            fb.axis_identities(),
            &[AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4]
        );
        assert!(fb.used_small_grid_fallback());
        assert_eq!(fb.structure().order(), SpatialOrder::Second);
        assert!(certify_weighted_self_adjoint_nsd(&fb).is_ok());

        let fb_ac = AllenCahn4Sbp::new_with_policy(
            g1,
            1e-2,
            DirichletSmallGridPolicy::FallbackUniformWPoly,
            SpatialExecMode::Serial,
        )
        .unwrap();
        assert!(fb_ac.used_small_grid_fallback());
        assert_eq!(fb_ac.structure().order(), SpatialOrder::Second);
    }

    // Mixed 2D [P, D] with ny = 3: refuses by default, discloses per-axis identity on fallback.
    let g2 = CartesianGrid::new(&[8, 3], &[1.0, 1.0], &[P, D]).unwrap();
    assert!(CartesianLaplacian4Sbp::new(g2.clone(), &[1.0, 1.0]).is_err());
    let fb2 = CartesianLaplacian4Sbp::new_with_policy(
        g2,
        &[1.0, 1.0],
        DirichletSmallGridPolicy::FallbackUniformWPoly,
        SpatialExecMode::Serial,
    )
    .unwrap();
    assert_eq!(
        fb2.axis_identities(),
        &[
            AxisDiscretizationIdentity::FourthOrderPeriodic,
            AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4,
        ]
    );
    assert_eq!(fb2.structure().order(), SpatialOrder::Second);
    assert!(certify_weighted_self_adjoint_nsd(&fb2).is_ok());

    // N = 4 DirichletZero succeeds under default RefuseUnsupported with FourthOrderDirichletSbp24.
    let ok4 = CartesianLaplacian4Sbp::line(4, 1.0, 1.0, D).unwrap();
    assert_eq!(
        ok4.axis_identities(),
        &[AxisDiscretizationIdentity::FourthOrderDirichletSbp24]
    );
    assert!(!ok4.used_small_grid_fallback());
    assert_eq!(ok4.structure().order(), SpatialOrder::Fourth);
    assert!(certify_weighted_self_adjoint_nsd(&ok4).is_ok());
}

fn gmres_solve(
    op: Arc<dyn MolOperator>,
    pc: &dyn Preconditioner,
    shift: f64,
    b: &[f64],
) -> (u64, f64) {
    let n = b.len();
    let state = vec![0.0; n];
    let w_op = {
        let op = op.clone();
        let state = state.clone();
        ClosureOperator::new(n, move |v: &[f64], out: &mut [f64]| {
            op.jvp_into(0.0, &state, v, out)?;
            for (o, &x) in out.iter_mut().zip(v) {
                *o = shift * x - *o;
            }
            Ok(())
        })
    };
    let cfg = GmresConfig {
        restart: 40,
        max_arnoldi: 20_000,
        rtol: 1e-10,
        atol: 0.0,
    };
    let mut x = vec![0.0; n];
    let mut work = GmresWorkspace::default();
    let mut counters = WorkCounters::default();
    let rep = solve_gmres_into(
        &w_op,
        pc,
        b,
        None,
        &cfg,
        None,
        &mut x,
        &mut work,
        GmresCapacity::unbounded(),
        &mut counters,
    )
    .unwrap();
    let mut wx = vec![0.0; n];
    op.jvp_into(0.0, &state, &x, &mut wx).unwrap();
    let mut r2 = 0.0;
    let mut b2 = 0.0;
    for ((&bi, &xi), &wxi) in b.iter().zip(&x).zip(&wx) {
        let r = bi - (shift * xi - wxi);
        r2 += r * r;
        b2 += bi * bi;
    }
    (rep.iterations, (r2 / b2).sqrt())
}

#[test]
fn line_pentadiagonal_and_low_order_spd_preconditioners_exact_and_positive() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};

    // 1. Exact 1D inversion <= 1e-12 for non-periodic & cyclic m in {2, 3, 4, 5, 16, 64}.
    for &(bc, sizes) in &[
        (P, &[2usize, 3, 4, 5, 16, 64][..]),
        (N, &[2usize, 3, 4, 5, 16, 64][..]),
        (D, &[4usize, 5, 16, 64][..]),
    ] {
        for &m in sizes {
            let op = CartesianLaplacian4Sbp::line(m, 1.0, 1.0, bc).unwrap();
            let mut penta = LinePentadiagonalPreconditioner::new(op.structure(), 0).unwrap();
            let zero = vec![0.0; m];
            let mut seed = 700 + m as u64;
            let rhs: Vec<f64> = (0..m).map(|_| lcg(&mut seed) - 0.5).collect();
            for shift in [1.0, 100.0] {
                penta.update(&op, 0.0, &zero, shift).unwrap();
                let mut sol = vec![0.0; m];
                penta.apply(&rhs, &mut sol).unwrap();
                let mut lu = vec![0.0; m];
                op.apply_into(0.0, &sol, &mut lu).unwrap();
                let err = rhs
                    .iter()
                    .zip(&sol)
                    .zip(&lu)
                    .fold(0.0f64, |acc, ((&b, &s), &ls)| {
                        acc.max((b - (shift * s - ls)).abs())
                    })
                    / max_abs(&rhs);
                assert!(
                    err <= 1e-12,
                    "pentadiagonal 1D solve defect {err:e} on {bc:?} m={m} s={shift}"
                );
            }
        }
    }

    // 2. Indefiniteness of naive tridiagonal truncation at s = 1 on 1D Periodic n = 64
    //    (critical shift D/(6 h^2) = 682.67 >> 1.0) vs exact pentadiagonal & low-order SPD.
    let op64 = CartesianLaplacian4Sbp::line(64, 1.0, 1.0, P).unwrap();
    let zero64 = vec![0.0; 64];
    let ones64 = vec![1.0; 64];
    let mut tri_bad = LineTridiagonalPreconditioner::new(op64.structure(), 0).unwrap();
    tri_bad.update(&op64, 0.0, &zero64, 1.0).unwrap();
    let mut y_tri = vec![0.0; 64];
    tri_bad.apply(&ones64, &mut y_tri).unwrap();
    let rayleigh_tri: f64 = ones64.iter().zip(&y_tri).map(|(a, b)| a * b).sum();
    assert!(
        rayleigh_tri < 0.0,
        "expected naive tridiagonal truncation to be indefinite at s=1 (Rayleigh={rayleigh_tri})"
    );

    let mut spd64 = LineLowOrderSpdPreconditioner::for_cartesian(&op64, 0).unwrap();
    spd64.update(1.0).unwrap();
    let mut y_spd = vec![0.0; 64];
    spd64.apply(&ones64, &mut y_spd).unwrap();
    let rayleigh_spd: f64 = ones64
        .iter()
        .zip(&y_spd)
        .zip(op64.structure().weights())
        .map(|((a, b), w)| w * a * b)
        .sum();
    assert!(rayleigh_spd > 0.0);

    // W-PCG with LineLowOrderSpdPreconditioner on 1D Periodic n=64 converges in <= 13 iters
    // at rtol = 1e-13 (Chebyshev bound for kappa <= 4/3: q = (sqrt(4/3)-1)/(sqrt(4/3)+1) = 0.0718,
    // 2 * sqrt(4/3) * q^12 = 4.3e-14 < 1e-13).
    let mut seed = 808;
    let b64: Vec<f64> = (0..64).map(|_| lcg(&mut seed) - 0.5).collect();
    let mut cg64 = WeightedCgWorkspace::new(64).unwrap();
    let mut x64 = vec![0.0; 64];
    let rep_spd = cg64
        .solve_shifted_into(
            &op64,
            1.0,
            &b64,
            &mut x64,
            Some(&spd64),
            &WeightedCgConfig::default(),
        )
        .unwrap();
    assert!(
        rep_spd.converged && !rep_spd.breakdown && rep_spd.iterations <= 13,
        "low-order SPD 1D W-PCG expected <= 13 iters (kappa <= 4/3 at rtol=1e-13), got {rep_spd:?}"
    );

    // 3. 1D Dirichlet SBP: unweighted L is NOT symmetric, H L IS symmetric, WeightedCgWorkspace
    //    converges cleanly with zero breakdown while unweighted Euclidean CG loses symmetry.
    let op_d = CartesianLaplacian4Sbp::line(64, 1.0, 1.0, D).unwrap();
    let mut vals_d = vec![0.0; op_d.structure().pattern().nnz()];
    op_d.jacobian_values_into(0.0, &zero64, &mut vals_d)
        .unwrap();
    let pat = op_d.structure().pattern();
    let mut raw_asym = 0.0f64;
    let mut raw_scale = 0.0f64;
    for col in 0..64 {
        for k in pat.col_ptr()[col]..pat.col_ptr()[col + 1] {
            let row = pat.row_idx()[k];
            let a = vals_d[k];
            let b = pat.position(col, row).map_or(0.0, |p| vals_d[p]);
            raw_asym = raw_asym.max((a - b).abs());
            raw_scale = raw_scale.max(a.abs());
        }
    }
    assert!(
        raw_asym / raw_scale > 1e-2,
        "expected Dirichlet SBP unweighted L to be noticeably asymmetric"
    );
    let cert_d = certify_weighted_self_adjoint_nsd(&op_d).unwrap();
    assert!(cert_d.symmetry_defect <= 1e-14);

    let mut x_wcg = vec![0.0; 64];
    let rep_wcg = cg64
        .solve_shifted_into(
            &op_d,
            1.0,
            &b64,
            &mut x_wcg,
            None,
            &WeightedCgConfig::default(),
        )
        .unwrap();
    assert!(rep_wcg.converged && !rep_wcg.breakdown && rep_wcg.true_w_rel_residual <= 1e-12);

    // 4. GMRES iteration reduction (<= 0.5x) on 2D anisotropic 64x64 and Sphere 32x64.
    let aniso = Arc::new(
        CartesianLaplacian4Sbp::rectangle([64, 64], [1.0, 1.0], [1.0, 0.01], [P, N]).unwrap(),
    );
    let sphere =
        Arc::new(SphereLaplacian4Fv::new(SphereGrid::new(32, 64, 1.0).unwrap(), 1.0).unwrap());

    for (label, op_dyn, mut penta, mut spd) in [
        (
            "2D-aniso-64x64",
            aniso.clone() as Arc<dyn MolOperator>,
            LinePentadiagonalPreconditioner::new(aniso.structure(), 0).unwrap(),
            LineLowOrderSpdPreconditioner::for_cartesian(&aniso, 0).unwrap(),
        ),
        (
            "Sphere-32x64",
            sphere.clone() as Arc<dyn MolOperator>,
            LinePentadiagonalPreconditioner::new(sphere.structure(), 0).unwrap(),
            LineLowOrderSpdPreconditioner::for_sphere(&sphere, 0).unwrap(),
        ),
    ] {
        let n = op_dyn.dimension();
        let shift = 100.0;
        let zero = vec![0.0; n];
        penta.update(op_dyn.as_ref(), 0.0, &zero, shift).unwrap();
        spd.update(shift).unwrap();
        let mut s = 909 + n as u64;
        let rhs: Vec<f64> = (0..n).map(|_| lcg(&mut s) - 0.5).collect();

        let (it_none, r_none) =
            gmres_solve(op_dyn.clone(), &IdentityPreconditioner::new(n), shift, &rhs);
        let (it_penta, r_penta) = gmres_solve(op_dyn.clone(), &penta, shift, &rhs);
        let (it_spd, r_spd) = gmres_solve(op_dyn.clone(), &spd, shift, &rhs);

        assert!(r_none <= 1e-9 && r_penta <= 1e-9 && r_spd <= 1e-9);
        assert!(
            (it_penta as f64) <= 0.5 * (it_none as f64),
            "{label}: pentadiagonal iters {it_penta} not <= 0.5 * {it_none}"
        );
        assert!(
            (it_spd as f64) <= 0.5 * (it_none as f64),
            "{label}: low-order SPD iters {it_spd} not <= 0.5 * {it_none}"
        );
    }

    // 5. Error handling: missing axis, unfactored apply, NaN/nonpositive shift, mismatched pattern.
    assert!(LinePentadiagonalPreconditioner::new(op64.structure(), 1).is_err());
    assert!(LineLowOrderSpdPreconditioner::for_cartesian(&op64, 1).is_err());
    let mut unfactored = LinePentadiagonalPreconditioner::new(op64.structure(), 0).unwrap();
    let mut tmp = vec![0.0; 64];
    assert!(unfactored.apply(&ones64, &mut tmp).is_err());
    assert!(unfactored.update(&op64, 0.0, &zero64, f64::NAN).is_err());
    assert!(unfactored.update(&op_d, 0.0, &zero64, 1.0).is_err());
    assert!(spd64.update(0.0).is_err());
    assert!(spd64.update(-1.0).is_err());
    assert!(spd64.apply(&ones64, &mut tmp).is_err());
}

#[test]
fn serial_and_rayon_parallel_are_bitwise_identical() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    let par = SpatialExecMode::RayonParallel { min_cells: 1 };

    let g1 = CartesianGrid::new(&[64], &[1.0], &[D]).unwrap();
    let g2 = CartesianGrid::new(&[24, 20], &[1.0, 2.0], &[P, D]).unwrap();
    let g3 = CartesianGrid::new(&[10, 8, 6], &[1.0, 2.0, 0.5], &[P, N, D]).unwrap();
    let sg = SphereGrid::new(16, 32, 2.0).unwrap();

    let pairs: Vec<(Box<dyn MolOperator>, Box<dyn MolOperator>)> = vec![
        (
            Box::new(CartesianLaplacian4Sbp::new(g1.clone(), &[0.7]).unwrap()),
            Box::new(
                CartesianLaplacian4Sbp::new(g1, &[0.7])
                    .unwrap()
                    .with_exec_mode(par),
            ),
        ),
        (
            Box::new(CartesianLaplacian4Sbp::new(g2.clone(), &[1.0, 0.3]).unwrap()),
            Box::new(
                CartesianLaplacian4Sbp::new(g2.clone(), &[1.0, 0.3])
                    .unwrap()
                    .with_exec_mode(par),
            ),
        ),
        (
            Box::new(CartesianLaplacian4Sbp::new(g3.clone(), &[1.0, 0.5, 0.1]).unwrap()),
            Box::new(
                CartesianLaplacian4Sbp::new(g3, &[1.0, 0.5, 0.1])
                    .unwrap()
                    .with_exec_mode(par),
            ),
        ),
        (
            Box::new(GrayScott4Sbp::new(g2.clone(), GS.0, GS.1, GS.2, GS.3).unwrap()),
            Box::new(
                GrayScott4Sbp::new(g2.clone(), GS.0, GS.1, GS.2, GS.3)
                    .unwrap()
                    .with_exec_mode(par),
            ),
        ),
        (
            Box::new(Brusselator4Sbp::new(g2.clone(), BR.0, BR.1, BR.2, BR.3).unwrap()),
            Box::new(
                Brusselator4Sbp::new(g2.clone(), BR.0, BR.1, BR.2, BR.3)
                    .unwrap()
                    .with_exec_mode(par),
            ),
        ),
        (
            Box::new(AllenCahn4Sbp::new(g2.clone(), AC).unwrap()),
            Box::new(
                AllenCahn4Sbp::new(g2.clone(), AC)
                    .unwrap()
                    .with_exec_mode(par),
            ),
        ),
        (
            Box::new(SineGordon4Sbp::new(g2.clone(), SG).unwrap()),
            Box::new(SineGordon4Sbp::new(g2, SG).unwrap().with_exec_mode(par)),
        ),
        (
            Box::new(SphereLaplacian4Fv::new(sg.clone(), 0.5).unwrap()),
            Box::new(
                SphereLaplacian4Fv::new(sg, 0.5)
                    .unwrap()
                    .with_exec_mode(par),
            ),
        ),
    ];

    for (serial_op, par_op) in pairs {
        let n = serial_op.dimension();
        let mut seed = 1337 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.25 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();

        let (mut f_s, mut f_p) = (vec![0.0; n], vec![0.0; n]);
        let (mut j_s, mut j_p) = (vec![0.0; n], vec![0.0; n]);
        serial_op.apply_into(0.0, &u, &mut f_s).unwrap();
        par_op.apply_into(0.0, &u, &mut f_p).unwrap();
        serial_op.jvp_into(0.0, &u, &v, &mut j_s).unwrap();
        par_op.jvp_into(0.0, &u, &v, &mut j_p).unwrap();

        assert!(
            f_s.iter()
                .zip(&f_p)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "apply_into bitwise mismatch on {}",
            serial_op.name()
        );
        assert!(
            j_s.iter()
                .zip(&j_p)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "jvp_into bitwise mismatch on {}",
            serial_op.name()
        );
    }
}

#[test]
fn hot_loop_zero_heap_allocations_with_counting_allocator() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};

    let ops: Vec<Box<dyn MolOperator>> = vec![
        Box::new(CartesianLaplacian4Sbp::line(32, 1.0, 0.5, P).unwrap()),
        Box::new(CartesianLaplacian4Sbp::line(32, 1.0, 0.5, D).unwrap()),
        Box::new(CartesianLaplacian4Sbp::line(4, 1.0, 0.5, P).unwrap()),
        Box::new(
            CartesianLaplacian4Sbp::rectangle([10, 8], [1.0, 2.0], [0.2, 0.3], [P, N]).unwrap(),
        ),
        Box::new(
            CartesianLaplacian4Sbp::cuboid([5, 5, 4], [1.0, 1.0, 1.0], [0.1, 0.2, 0.3], [P, N, D])
                .unwrap(),
        ),
        Box::new(
            GrayScott4Sbp::new(
                CartesianGrid::new(&[8, 6], &[1.0, 1.0], &[P, P]).unwrap(),
                GS.0,
                GS.1,
                GS.2,
                GS.3,
            )
            .unwrap(),
        ),
        Box::new(
            Brusselator4Sbp::new(
                CartesianGrid::new(&[8, 6], &[1.0, 1.0], &[P, N]).unwrap(),
                BR.0,
                BR.1,
                BR.2,
                BR.3,
            )
            .unwrap(),
        ),
        Box::new(
            AllenCahn4Sbp::new(
                CartesianGrid::new(&[8, 6], &[1.0, 1.0], &[N, D]).unwrap(),
                AC,
            )
            .unwrap(),
        ),
        Box::new(
            SineGordon4Sbp::new(
                CartesianGrid::new(&[8, 6], &[1.0, 1.0], &[P, D]).unwrap(),
                SG,
            )
            .unwrap(),
        ),
        Box::new(SphereLaplacian4Fv::new(SphereGrid::new(12, 24, 1.0).unwrap(), 0.2).unwrap()),
        Box::new(SphereLaplacian4Fv::new(SphereGrid::new(4, 4, 1.0).unwrap(), 0.2).unwrap()),
    ];

    for op in &ops {
        let n = op.dimension();
        let y = vec![0.75; n];
        let v = vec![0.25; n];
        let mut out = vec![0.0; n];
        let mut vals = vec![0.0; op.structure().pattern().nnz()];
        let mut penta = LinePentadiagonalPreconditioner::new(op.structure(), 0).unwrap();

        let ((), allocs) = count_allocs(|| {
            for _ in 0..16 {
                op.apply_into(0.0, &y, &mut out).unwrap();
                op.jvp_into(0.0, &y, &v, &mut out).unwrap();
                op.jacobian_values_into(0.0, &y, &mut vals).unwrap();
                penta.update(op.as_ref(), 0.0, &y, 100.0).unwrap();
                penta.update_from_values(&vals, 100.0).unwrap();
                penta.apply(&v, &mut out).unwrap();
            }
        });
        assert_eq!(allocs, 0, "unexpected heap allocations on {}", op.name());
    }

    // Also verify LineLowOrderSpdPreconditioner + WeightedCgWorkspace (both None and Some(&pc)).
    let cart = CartesianLaplacian4Sbp::rectangle([12, 10], [1.0, 1.0], [1.0, 0.2], [P, D]).unwrap();
    let mut spd_cart = LineLowOrderSpdPreconditioner::for_cartesian(&cart, 0).unwrap();
    let mut cg = WeightedCgWorkspace::new(cart.dimension()).unwrap();
    let rhs: Vec<f64> = (0..cart.dimension())
        .map(|i| (i as f64 * 0.37).sin())
        .collect();
    let mut sol = vec![0.0; cart.dimension()];
    let cfg = WeightedCgConfig {
        rtol: 1e-12,
        atol: 0.0,
        max_iterations: 500,
        use_initial_guess: false,
    };

    let ((), cg_allocs) = count_allocs(|| {
        for _ in 0..4 {
            spd_cart.update(10.0).unwrap();
            let r1 = cg
                .solve_shifted_into(&cart, 10.0, &rhs, &mut sol, None, &cfg)
                .unwrap();
            assert!(r1.converged);
            let r2 = cg
                .solve_shifted_into(&cart, 10.0, &rhs, &mut sol, Some(&spd_cart), &cfg)
                .unwrap();
            assert!(r2.converged);
        }
    });
    assert_eq!(
        cg_allocs, 0,
        "WeightedCgWorkspace / LineLowOrderSpdPreconditioner allocated"
    );

    let sphere = SphereLaplacian4Fv::new(SphereGrid::new(10, 20, 1.0).unwrap(), 0.5).unwrap();
    let mut spd_s0 = LineLowOrderSpdPreconditioner::for_sphere(&sphere, 0).unwrap();
    let mut spd_s1 = LineLowOrderSpdPreconditioner::for_sphere(&sphere, 1).unwrap();
    let x_s = vec![0.5; sphere.dimension()];
    let mut y_s = vec![0.0; sphere.dimension()];
    let ((), s_allocs) = count_allocs(|| {
        for _ in 0..16 {
            spd_s0.update(50.0).unwrap();
            spd_s0.apply(&x_s, &mut y_s).unwrap();
            spd_s1.update(50.0).unwrap();
            spd_s1.apply(&x_s, &mut y_s).unwrap();
        }
    });
    assert_eq!(
        s_allocs, 0,
        "Sphere LineLowOrderSpdPreconditioner allocated"
    );
}

#[test]
fn actual_ode_time_integrator_consumers_with_preconditioners() {
    use Boundary::{DirichletZero as D, Periodic as P};

    let linear = RoutingOptions::default().matrix_free;
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let span = (0.0, 0.05);
    let sched = OutputSchedule::new(vec![span.0, span.1]).unwrap();

    // Consumer 1: Anisotropic 2D CartesianLaplacian4Sbp [P, D]
    let cart = Arc::new(
        CartesianLaplacian4Sbp::rectangle([16, 16], [1.0, 1.0], [1.0, 0.02], [P, D]).unwrap(),
    );
    let cart_y0: Vec<f64> = (0..cart.dimension())
        .map(|cell| {
            let x = cart.grid().centre(cell);
            (2.0 * PI * x[0]).cos() * (PI * x[1]).sin()
        })
        .collect();
    let cart_spd = LineLowOrderSpdPreconditioner::for_cartesian(&cart, 0).unwrap();

    // Consumer 2: Nonlinear 2D GrayScott4Sbp [P, P]
    let gs_grid = CartesianGrid::new(&[12, 12], &[1.0, 1.0], &[P, P]).unwrap();
    let gs = Arc::new(GrayScott4Sbp::new(gs_grid.clone(), 2e-3, 1e-3, 0.04, 0.06).unwrap());
    let mut gs_y0 = vec![0.0; gs.dimension()];
    for cell in 0..gs_grid.count() {
        let x = gs_grid.centre(cell);
        let bump = ((2.0 * PI * x[0]).sin() * (2.0 * PI * x[1]).cos()).abs();
        gs_y0[2 * cell] = 0.8 - 0.2 * bump;
        gs_y0[2 * cell + 1] = 0.1 + 0.15 * bump;
    }
    let gs_spd = LineLowOrderSpdPreconditioner::for_cartesian_species(
        &gs_grid,
        &gs.diffusivities(),
        gs.dirichlet_policy(),
        0,
    )
    .unwrap();

    // Consumer 3: SphereLaplacian4Fv 12x24
    let sphere =
        Arc::new(SphereLaplacian4Fv::new(SphereGrid::new(12, 24, 1.0).unwrap(), 0.5).unwrap());
    let sphere_y0 = sphere_field(sphere.grid(), |t, p| {
        1.0 + 0.3 * t.cos() + 0.25 * t.sin() * p.cos() + 0.15 * t.sin().powi(2) * (2.0 * p).cos()
    });
    let sphere_spd = LineLowOrderSpdPreconditioner::for_sphere(&sphere, 0).unwrap();

    type ConsumerCase<'a> = (
        &'a str,
        Arc<dyn MolOperator>,
        Vec<f64>,
        LineLowOrderSpdPreconditioner,
        bool,
    );
    let consumers: Vec<ConsumerCase<'_>> = vec![
        (
            "CartesianLaplacian4Sbp-2D-aniso",
            cart,
            cart_y0,
            cart_spd,
            true,
        ),
        ("GrayScott4Sbp-2D", gs, gs_y0, gs_spd, false),
        (
            "SphereLaplacian4Fv-12x24",
            sphere,
            sphere_y0,
            sphere_spd,
            true,
        ),
    ];

    for (label, op, y0, spd_pc, expect_iter_reduction) in consumers {
        let problem = mol::ode_problem(op.clone()).unwrap();

        let run_arm = |pc: Option<Box<dyn rodas5p_integrators::StagePreconditioner>>| {
            let mut work = Rodas5pMfFastWorkspace::new(&problem, &linear).unwrap();
            work.set_gmres_into(true);
            work.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .unwrap();
            work.set_stage_preconditioner(pc).unwrap();
            let res = work
                .integrate_observed(&problem, span, &y0, &adaptive, &sched)
                .unwrap();
            let pc_work = work.stage_preconditioner_work();
            (res, pc_work)
        };

        let (res_none, work_none) = run_arm(None);
        let penta_stage =
            LinePentadiagonalStagePreconditioner::new(op.as_ref(), 0, span.0, &y0).unwrap();
        let (res_penta, work_penta) = run_arm(Some(Box::new(penta_stage)));
        let spd_stage = LineLowOrderSpdStagePreconditioner::new(spd_pc);
        let (res_spd, work_spd) = run_arm(Some(Box::new(spd_stage)));

        assert!(
            res_none.observed.success && res_penta.observed.success && res_spd.observed.success
        );
        assert_eq!(work_none.applications, 0);
        assert!(work_penta.applications > 0 && work_penta.preparations > 0);
        assert!(work_spd.applications > 0 && work_spd.preparations > 0);

        let y_ref = res_none.observed.y.last().unwrap();
        let y_penta = res_penta.observed.y.last().unwrap();
        let y_spd = res_spd.observed.y.last().unwrap();
        let diff_penta = y_ref
            .iter()
            .zip(y_penta)
            .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        let diff_spd = y_ref
            .iter()
            .zip(y_spd)
            .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        assert!(
            diff_penta <= 1e-5 && diff_spd <= 1e-5,
            "{label}: preconditioner changed ODE solution: diff_penta={diff_penta:e}, diff_spd={diff_spd:e}"
        );

        if expect_iter_reduction {
            let it_none = res_none.observed.counters.linear_iterations;
            let it_penta = res_penta.observed.counters.linear_iterations;
            let it_spd = res_spd.observed.counters.linear_iterations;
            assert!(
                it_penta < it_none && it_spd < it_none,
                "{label}: expected line preconditioners to reduce linear iterations (none={it_none}, penta={it_penta}, spd={it_spd})"
            );
        }

        qual(
            "actual_ode_consumer",
            json!({
                "consumer": label,
                "unpreconditioned_jvp": res_none.observed.counters.jvp_calls,
                "unpreconditioned_iters": res_none.observed.counters.linear_iterations,
                "pentadiagonal_jvp": res_penta.observed.counters.jvp_calls,
                "pentadiagonal_iters": res_penta.observed.counters.linear_iterations,
                "pentadiagonal_apps": work_penta.applications,
                "low_order_spd_jvp": res_spd.observed.counters.jvp_calls,
                "low_order_spd_iters": res_spd.observed.counters.linear_iterations,
                "low_order_spd_apps": work_spd.applications,
                "diff_penta": diff_penta,
                "diff_spd": diff_spd,
            }),
        );
    }
}
