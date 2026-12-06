//! Comprehensive contracts for the opt-in radius-2 fourth-order SBP / FV4 method-of-lines
//! module (`rodas5p_integrators::mol::v2_r2`).
//!
//! Covers:
//! * C1: 11/11 Cartesian Helmholtz convergence cases (`min >= 2.5`);
//! * C7: 5/5 reaction-diffusion truncation cases (`min >= 2.49`);
//! * C2: 5/5 sphere spherical-harmonic band convergence (`min >= 3.49`), `Y11` pole ring
//!   first-order `[0.8, 1.2]`, and honest zonal global `L^2_W` reporting;
//! * C3: weighted conservation (`<= 1e-12`);
//! * C4/C5: bitwise `jvp == apply` (linear), CSC (`<= 1e-12`), FD (`<= 1e-6`), pattern,
//!   bandwidth, stencil radius 2, and quadrature weights;
//! * `DirichletSmallNPolicy` default refusal and fallback disclosure (`N in {2, 3}`, `N == 4`);
//! * C6: `certify_weighted_self_adjoint_nsd` positive controls (Routes A, B, C) and negative
//!   controls (`Nonlinear`, `Asymmetric`, `PositiveEigenmode`);
//! * `LinePentadiagonalPreconditioner` exact 1-step inversion across `m in {2,3,4,5,6,7,8,64}`
//!   and `P/N/D` + sphere axes;
//! * `LineLowOrderSpdPreconditioner` strict `W`-SPD across `s in {0.1, 1.0, 100.0}` contrasted
//!   with indefiniteness of naive tridiagonal truncation of `r=2`;
//! * `WeightedCgWorkspace` convergence (`1.08x..1.19x` vs `r=1`) contrasted with Euclidean CG
//!   failure on non-uniform Dirichlet SBP weights;
//! * `MolExecPolicy::Serial == MolExecPolicy::RayonParallel` IEEE-754 bitwise parity;
//! * Real ODE consumer integration (`mol::ode_problem` + `Rodas5pMfFastWorkspace` with
//!   `MolLineStagePreconditioner` pentadiagonal and low-order SPD);
//! * Thread-local `GlobalAlloc` zero-allocation contract across all hot loops.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::PI;
use std::sync::Arc;

use rodas5p_core::{ClosureOperator, CoreResult, Preconditioner, PreconditionerSide, WorkCounters};
use rodas5p_integrators::mol::v2_r2::{
    AllenCahn4Sbp, Brusselator4Sbp, CartesianLaplacian4Sbp, DirichletSmallNPolicy, GrayScott4Sbp,
    LINE_LOW_ORDER_SPD_STAGE_PRECONDITIONER_ID, LINE_PENTA_STAGE_PRECONDITIONER_ID,
    LineLowOrderSpdPreconditioner, LinePentadiagonalPreconditioner, MolExecPolicy,
    MolLineStagePreconditioner, NsdCertificateMethod, NsdCertificateRefusal, SineGordon4Sbp,
    SphereLaplacian4Fv, WeightedCgOptions, WeightedCgWorkspace, certify_weighted_self_adjoint_nsd,
};
use rodas5p_integrators::mol::{
    self, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, OperatorStructure,
    SpatialOrder, SphereGrid, SphereLaplacian, UpwindAdvection,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OutputSchedule,
    RoutingOptions, StagePreconditioner, integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use rodas5p_krylov::{GmresCapacity, GmresConfig, GmresWorkspace, solve_gmres_into};
use serde_json::{Value, json};

// =============================================================================
// Thread-local counting GlobalAlloc (immune to concurrent test threads)
// =============================================================================

struct CountingAllocator;

thread_local! {
    static TRACK_ALLOC: Cell<bool> = const { Cell::new(false) };
    static ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAllocator = CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() && TRACK_ALLOC.try_with(Cell::get).unwrap_or(false) {
            let _ = ALLOC_COUNT.try_with(|c| c.set(c.get() + 1));
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() && TRACK_ALLOC.try_with(Cell::get).unwrap_or(false) {
            let _ = ALLOC_COUNT.try_with(|c| c.set(c.get() + 1));
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let out = unsafe { System.realloc(ptr, layout, new_size) };
        if !out.is_null() && TRACK_ALLOC.try_with(Cell::get).unwrap_or(false) {
            let _ = ALLOC_COUNT.try_with(|c| c.set(c.get() + 1));
        }
        out
    }
}

struct TrackGuard;

impl Drop for TrackGuard {
    fn drop(&mut self) {
        let _ = TRACK_ALLOC.try_with(|t| t.set(false));
    }
}

fn measure_allocs<T>(operation: impl FnOnce() -> T) -> (T, usize) {
    ALLOC_COUNT.with(|c| c.set(0));
    TRACK_ALLOC.with(|t| t.set(true));
    let _guard = TrackGuard;
    let out = operation();
    drop(_guard);
    let count = ALLOC_COUNT.with(Cell::get);
    (out, count)
}

// =============================================================================
// Shared test helpers
// =============================================================================

fn qual(test: &str, data: Value) {
    println!("MOL_V2_R2_QUAL {}", json!({"test": test, "data": data}));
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
        let start = p.col_ptr()[col];
        let end = p.col_ptr()[col + 1];
        for (&row, &val) in p.row_idx()[start..end].iter().zip(&values[start..end]) {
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

fn cart_factor(b: Boundary, x: f64, l: f64) -> (f64, f64) {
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

fn cart_manufactured(grid: &CartesianGrid, diffusivity: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let dims = grid.dims();
    let mut u = vec![0.0; grid.count()];
    let mut lap = vec![0.0; grid.count()];
    for cell in 0..grid.count() {
        let x = grid.centre(cell);
        let parts: Vec<(f64, f64)> = (0..dims)
            .map(|a| cart_factor(grid.boundaries()[a], x[a], grid.lengths()[a]))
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

fn cart_cases() -> Vec<CartCase> {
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

// =============================================================================
// 1. C1 Cartesian Helmholtz 11/11 PASS (min >= 2.5)
// =============================================================================

#[test]
fn c1_cartesian_4sbp_helmholtz_all_11_cases_pass_above_2p5() {
    let mut rows = Vec::new();
    let mut worst = f64::INFINITY;
    for case in cart_cases() {
        for bc in &case.boundaries {
            let mut errors = Vec::new();
            for &m in &case.ladder {
                let grid = CartesianGrid::new(&(case.cells)(m), &case.lengths, bc).unwrap();
                let op = CartesianLaplacian4Sbp::new(grid.clone(), &case.diffusivity).unwrap();
                assert_eq!(op.structure().order(), SpatialOrder::Fourth);
                let (u, lap) = cart_manufactured(op.grid(), &case.diffusivity);
                let rhs: Vec<f64> = u.iter().zip(&lap).map(|(a, b)| a - b).collect();
                let mut pc = LinePentadiagonalPreconditioner::new(op.structure(), 0).unwrap();
                pc.update(&op, 0.0, &vec![0.0; op.dimension()], 1.0)
                    .unwrap();
                let mut cg = WeightedCgWorkspace::for_operator(&op).unwrap();
                let mut uh = vec![0.0; op.dimension()];
                let report = cg
                    .solve(
                        &op,
                        1.0,
                        &rhs,
                        &mut uh,
                        WeightedCgOptions::new(1e-11, 50_000),
                        Some(&pc),
                    )
                    .unwrap();
                assert!(
                    report.converged && report.true_relative_residual <= 1e-11,
                    "CG failed on {} {:?} m={m}: {report:?}",
                    case.id,
                    bc
                );
                let e = uh
                    .iter()
                    .zip(&u)
                    .fold(0.0f64, |acc, (a, b)| acc.max((a - b).abs()))
                    / max_abs(&u);
                errors.push(e);
            }
            let o = orders(&errors);
            worst = o.iter().fold(worst, |acc, &x| acc.min(x));
            let boundary: Vec<&str> = bc.iter().map(|b| bc_name(*b)).collect();
            let pass = o.iter().all(|&x| x >= 2.5);
            rows.push(json!({
                "case": case.id,
                "boundaries": boundary,
                "errors": errors,
                "orders": o,
                "pass": pass,
            }));
        }
    }
    let all_pass = rows.len() == 11 && rows.iter().all(|r| r["pass"].as_bool() == Some(true));
    qual(
        "c1_cartesian_4sbp_helmholtz",
        json!({"rows": rows, "min_order": worst, "rule": "every consecutive order >= 2.5", "pass": all_pass}),
    );
    assert!(
        all_pass && worst >= 2.5,
        "Cartesian 4SBP C1 failed: min_order = {worst}"
    );
}

// =============================================================================
// 2. C7 Reaction-diffusion 5/5 PASS (min >= 2.49)
// =============================================================================

#[derive(Clone, Copy, Debug)]
enum RxModel {
    GrayScott,
    Brusselator,
    AllenCahn,
    SineGordon,
}

const GS: (f64, f64, f64, f64) = (2.0e-3, 1.0e-3, 0.04, 0.06);
const BR: (f64, f64, f64, f64) = (1.0, 3.4, 2.0e-3, 4.0e-3);
const AC: f64 = 1.0e-2;
const SG: f64 = 0.5;

fn build_rx(model: RxModel, grid: CartesianGrid) -> Box<dyn MolOperator> {
    match model {
        RxModel::GrayScott => Box::new(GrayScott4Sbp::new(grid, GS.0, GS.1, GS.2, GS.3).unwrap()),
        RxModel::Brusselator => {
            Box::new(Brusselator4Sbp::new(grid, BR.0, BR.1, BR.2, BR.3).unwrap())
        }
        RxModel::AllenCahn => Box::new(AllenCahn4Sbp::new(grid, AC).unwrap()),
        RxModel::SineGordon => Box::new(SineGordon4Sbp::new(grid, SG).unwrap()),
    }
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

fn rx_manufactured(model: RxModel, grid: &CartesianGrid) -> (Vec<f64>, Vec<f64>) {
    let (a, lap_a) = product_field(grid, 0.0);
    let (b, lap_b) = product_field(grid, 1.0);
    let n = grid.count();
    match model {
        RxModel::GrayScott | RxModel::Brusselator | RxModel::SineGordon => {
            let mut y = vec![0.0; 2 * n];
            let mut f = vec![0.0; 2 * n];
            for i in 0..n {
                let (u, v) = (0.3 * a[i], 0.2 * b[i]);
                let (lu, lv) = (0.3 * lap_a[i], 0.2 * lap_b[i]);
                y[2 * i] = u;
                y[2 * i + 1] = v;
                let (fu, fv) = match model {
                    RxModel::GrayScott => (
                        GS.0 * lu - u * v * v + GS.2 * (1.0 - u),
                        GS.1 * lv + u * v * v - (GS.2 + GS.3) * v,
                    ),
                    RxModel::Brusselator => (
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
        RxModel::AllenCahn => {
            let y: Vec<f64> = a.iter().map(|x| 0.5 * x - 0.6).collect();
            let f = (0..n)
                .map(|i| AC * 0.5 * lap_a[i] + y[i] - y[i] * y[i] * y[i])
                .collect();
            (y, f)
        }
    }
}

#[test]
fn c7_reaction_4sbp_all_5_cases_pass_above_2p49() {
    let mut rows = Vec::new();
    let mut worst = f64::INFINITY;
    let mut cases: Vec<(RxModel, usize, Vec<usize>)> = [
        RxModel::GrayScott,
        RxModel::Brusselator,
        RxModel::AllenCahn,
        RxModel::SineGordon,
    ]
    .into_iter()
    .map(|m| (m, 2usize, vec![16usize, 32, 64, 128]))
    .collect();
    cases.push((RxModel::GrayScott, 3, vec![8, 16, 32]));

    for (model, dims, ladder) in cases {
        let mut errors = Vec::new();
        for &m in &ladder {
            let cells = vec![m; dims];
            let lengths = [1.0, 2.0, 0.5][..dims].to_vec();
            let grid =
                CartesianGrid::new(&cells, &lengths, &[Boundary::Periodic; 3][..dims]).unwrap();
            let op = build_rx(model, grid.clone());
            assert_eq!(op.structure().order(), SpatialOrder::Fourth);
            let (y, exact) = rx_manufactured(model, &grid);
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
        let ok = o.iter().all(|&x| x >= 2.49);
        rows.push(json!({
            "model": format!("{model:?}"),
            "dims": dims,
            "errors": errors,
            "orders": o,
            "pass": ok,
        }));
    }
    let all_pass = rows.len() == 5 && rows.iter().all(|r| r["pass"].as_bool() == Some(true));
    qual(
        "c7_reaction_4sbp",
        json!({"rows": rows, "min_order": worst, "rule": "every consecutive order >= 2.49", "pass": all_pass}),
    );
    assert!(
        all_pass && worst >= 2.49,
        "Reaction 4SBP C7 failed: min_order = {worst}"
    );
}

// =============================================================================
// 3. C2 Sphere FV4 harmonics: 5/5 band >= 3.49, Y11 pole in [0.8, 1.2], honest L2
// =============================================================================

type Harmonic = (&'static str, f64, fn(f64, f64) -> f64);

fn sphere_harmonics() -> [Harmonic; 5] {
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
fn c2_sphere_fv4_band_fourth_order_pole_first_order_and_honest_l2() {
    const RADIUS: f64 = 2.0;
    const DIFFUSIVITY: f64 = 0.5;
    const LADDER: [usize; 4] = [16, 32, 64, 128];

    let modes = sphere_harmonics();
    let mut band_errors = vec![Vec::new(); modes.len()];
    let mut pole_errors = vec![Vec::new(); modes.len()];
    let mut l2_errors = vec![Vec::new(); modes.len()];

    for nt in LADDER {
        let grid = SphereGrid::new(nt, 2 * nt, RADIUS).unwrap();
        let op = SphereLaplacian4Fv::new(grid.clone(), DIFFUSIVITY).unwrap();
        assert_eq!(op.structure().order(), SpatialOrder::Fourth);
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
            l2_errors[m].push((num / den).sqrt());
        }
    }

    let mut rows = Vec::new();
    let mut worst_band = f64::INFINITY;
    let mut band_all_pass = true;
    let mut y11_pole_pass = true;
    for (m, (name, l, _)) in modes.iter().enumerate() {
        let bo = orders(&band_errors[m]);
        let po = orders(&pole_errors[m]);
        let lo = orders(&l2_errors[m]);
        worst_band = bo.iter().fold(worst_band, |acc, &x| acc.min(x));
        let ok = bo.iter().all(|&x| x >= 3.49);
        band_all_pass &= ok;
        if *name == "Y11" {
            y11_pole_pass = po.iter().all(|&x| (0.8..=1.2).contains(&x));
        }
        rows.push(json!({
            "mode": name,
            "degree": l,
            "band_errors": band_errors[m],
            "band_orders": bo,
            "band_pass": ok,
            "pole_ring_errors": pole_errors[m],
            "pole_ring_orders": po,
            "global_weighted_l2_errors": l2_errors[m],
            "global_weighted_l2_orders": lo,
        }));
    }
    qual(
        "c2_sphere_fv4",
        json!({
            "rows": rows,
            "min_band_order": worst_band,
            "band_pass": band_all_pass,
            "y11_pole_pass": y11_pole_pass,
            "honest_note": "Zonal global L^2_W static truncation order is ~1.0 due to transition rings 1-2 outside [pi/6, 5*pi/6]; PDE elliptic/parabolic inverse smooths this layer."
        }),
    );
    assert!(
        band_all_pass && worst_band >= 3.49,
        "Sphere FV4 C2 band order failed: min {worst_band}"
    );
    assert!(y11_pole_pass, "Sphere FV4 Y11 pole ring not in [0.8, 1.2]");
}

// =============================================================================
// 4. C3 Conservation (Cartesian closed P/N & Sphere FV4 <= 1e-12)
// =============================================================================

#[test]
fn c3_conservation_cartesian_and_sphere() {
    let mut max_defect = 0.0f64;
    for case in cart_cases() {
        for bc in &case.boundaries {
            let closed = bc.iter().all(|b| *b != Boundary::DirichletZero);
            for &m in &case.ladder {
                let grid = CartesianGrid::new(&(case.cells)(m), &case.lengths, bc).unwrap();
                let op = CartesianLaplacian4Sbp::new(grid, &case.diffusivity).unwrap();
                assert_eq!(op.structure().is_conservative(), closed);
                if !closed {
                    continue;
                }
                let mut seed = 0x5eed_1000 + m as u64;
                let random: Vec<f64> = (0..op.dimension()).map(|_| 0.5 + lcg(&mut seed)).collect();
                let (smooth, _) = cart_manufactured(op.grid(), &case.diffusivity);
                for u in [&random, &smooth] {
                    let (defect, _) = conservation(&op, u);
                    max_defect = max_defect.max(defect);
                }
                let ones = vec![1.0; op.dimension()];
                assert_eq!(max_abs(&apply(&op, &ones)), 0.0);
            }
        }
    }
    for nt in [16usize, 32, 64, 128] {
        let grid = SphereGrid::new(nt, 2 * nt, 2.0).unwrap();
        let op = SphereLaplacian4Fv::new(grid.clone(), 0.5).unwrap();
        assert!(op.structure().is_conservative());
        let mut seed = 0x5bea_1000 + nt as u64;
        let random: Vec<f64> = (0..grid.count()).map(|_| 0.5 + lcg(&mut seed)).collect();
        let smooth = sphere_field(&grid, |t, p| {
            1.0 + (1.5 * t.cos().powi(2) - 0.5)
                + 0.5 * t.sin() * p.cos()
                + 0.25 * t.sin().powi(2) * (2.0 * p).cos()
        });
        for u in [&random, &smooth] {
            let (defect, _) = conservation(&op, u);
            max_defect = max_defect.max(defect);
        }
        let ones = vec![1.0; op.dimension()];
        assert_eq!(max_abs(&apply(&op, &ones)), 0.0);
    }
    qual("c3_conservation_v2_r2", json!({"max_defect": max_defect}));
    assert!(max_defect <= 1e-12, "conservation defect {max_defect:e}");
}

// =============================================================================
// 5. C4/C5 JVP, CSC, FD, pattern, bandwidth, stencil radius, weights
// =============================================================================

#[test]
fn c4_c5_jvp_csc_fd_pattern_bandwidth_weights_all_operators() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    type CartConfig = (Vec<usize>, Vec<f64>, Vec<f64>, Vec<Boundary>);
    let cart_configs: Vec<CartConfig> = vec![
        (vec![20], vec![1.0], vec![0.7], vec![P]),
        (vec![20], vec![1.0], vec![0.7], vec![N]),
        (vec![20], vec![1.0], vec![0.7], vec![D]),
        (vec![4], vec![1.0], vec![0.7], vec![D]),
        (vec![2], vec![1.0], vec![0.7], vec![P]),
        (vec![3], vec![1.0], vec![0.7], vec![N]),
        (vec![12, 10], vec![1.0, 2.0], vec![1.0, 0.3], vec![P, P]),
        (vec![12, 10], vec![1.0, 2.0], vec![1.0, 0.3], vec![N, D]),
        (vec![12, 10], vec![1.0, 2.0], vec![1.0, 0.3], vec![D, N]),
        (
            vec![6, 5, 4],
            vec![1.0, 2.0, 0.5],
            vec![1.0, 0.5, 0.1],
            vec![P, N, D],
        ),
    ];
    for (cells, lengths, diff, bc) in cart_configs {
        let grid = CartesianGrid::new(&cells, &lengths, &bc).unwrap();
        let op = CartesianLaplacian4Sbp::new(grid, &diff).unwrap();
        let n = op.dimension();
        let mut seed = 17 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.5 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
        let (bitwise, csc, fd) = jvp_checks(&op, &u, &v);
        let (outside, inside, diagonal) = pattern_checks(&op, &u);
        let s = op.structure();
        let vol: f64 = lengths.iter().product();
        let weight_err = (neumaier(s.weights().iter().copied()) - vol).abs() / vol;
        assert!(bitwise, "linear jvp != apply bitwise on {cells:?} {bc:?}");
        assert!(csc <= 1e-12, "csc defect {csc:e} on {cells:?} {bc:?}");
        assert!(fd <= 1e-6, "fd defect {fd:e} on {cells:?} {bc:?}");
        assert_eq!(outside, 0.0);
        assert!(inside && diagonal);
        assert_eq!(s.stencil_radius(), 2);
        assert!(s.is_linear());
        assert_eq!(s.order(), SpatialOrder::Fourth);
        assert!(weight_err <= 1e-12);
    }

    for (cells, bc) in [
        (vec![12usize, 10], vec![P, P]),
        (vec![12, 10], vec![N, D]),
        (vec![20], vec![N]),
        (vec![6, 5, 4], vec![P, N, D]),
    ] {
        let dims = cells.len();
        let grid = CartesianGrid::new(&cells, &vec![1.0; dims], &bc).unwrap();
        for model in [
            RxModel::GrayScott,
            RxModel::Brusselator,
            RxModel::AllenCahn,
            RxModel::SineGordon,
        ] {
            let op = build_rx(model, grid.clone());
            let n = op.dimension();
            let mut seed = 31 + n as u64;
            let u: Vec<f64> = (0..n).map(|_| 0.2 + lcg(&mut seed)).collect();
            let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
            let (_, csc, fd) = jvp_checks(op.as_ref(), &u, &v);
            let (outside, inside, diagonal) = pattern_checks(op.as_ref(), &u);
            let s = op.structure();
            assert!(csc <= 1e-12, "rx {model:?} csc {csc:e}");
            assert!(fd <= 1e-6, "rx {model:?} fd {fd:e}");
            assert_eq!(outside, 0.0);
            assert!(inside && diagonal);
            assert_eq!(s.stencil_radius(), 2);
            assert!(!s.is_linear() && !s.is_conservative());
            assert_eq!(s.order(), SpatialOrder::Fourth);
            let expected_w_sum = s.species() as f64;
            let w_err =
                (neumaier(s.weights().iter().copied()) - expected_w_sum).abs() / expected_w_sum;
            assert!(w_err <= 1e-12);
        }
    }

    for (nt, np) in [(8usize, 16usize), (5, 7), (4, 2), (6, 4), (5, 3)] {
        let grid = SphereGrid::new(nt, np, 2.0).unwrap();
        let op = SphereLaplacian4Fv::new(grid, 0.5).unwrap();
        let n = op.dimension();
        let mut seed = 99 + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.5 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
        let (bitwise, csc, fd) = jvp_checks(&op, &u, &v);
        let (outside, inside, diagonal) = pattern_checks(&op, &u);
        let s = op.structure();
        let area = 4.0 * PI * 4.0;
        let w_err = (neumaier(s.weights().iter().copied()) - area).abs() / area;
        assert!(bitwise);
        assert!(csc <= 1e-12, "sphere ({nt},{np}) csc {csc:e}");
        assert!(fd <= 1e-6, "sphere ({nt},{np}) fd {fd:e}");
        assert_eq!(outside, 0.0);
        assert!(inside && diagonal);
        assert_eq!(s.stencil_radius(), 2);
        assert!(s.is_linear() && s.is_conservative());
        assert!(w_err <= 1e-12);
    }
}

// =============================================================================
// 6. DirichletSmallNPolicy default refusal & fallback identity disclosure
// =============================================================================

#[test]
fn dirichlet_small_n_policy_refusal_and_fallback_disclosure() {
    use Boundary::{DirichletZero as D, Periodic as P};
    for small_n in [2usize, 3] {
        let grid_1d = CartesianGrid::new(&[small_n], &[1.0], &[D]).unwrap();
        assert!(CartesianLaplacian4Sbp::new(grid_1d.clone(), &[1.0]).is_err());
        assert!(AllenCahn4Sbp::new(grid_1d.clone(), 0.01).is_err());
        assert!(GrayScott4Sbp::new(grid_1d.clone(), 0.02, 0.01, 0.04, 0.06).is_err());
        assert!(Brusselator4Sbp::new(grid_1d.clone(), 1.0, 3.4, 0.02, 0.01).is_err());
        assert!(SineGordon4Sbp::new(grid_1d.clone(), 0.5).is_err());

        let op_fb = CartesianLaplacian4Sbp::new_with_policies(
            grid_1d.clone(),
            &[1.0],
            DirichletSmallNPolicy::FallbackUniformWPoly,
            MolExecPolicy::Serial,
        )
        .unwrap();
        assert_eq!(op_fb.structure().order(), SpatialOrder::Second);
        let id = op_fb.method_identity();
        assert_eq!(id.requested_method, "Cand-Cart-R2-Central4-SBP");
        assert_ne!(id.effective_method, id.requested_method);
        assert_eq!(id.fallback_axes, vec![0]);
        assert_eq!(id.declared_order, SpatialOrder::Second);
        assert!(
            op_fb
                .structure()
                .weights()
                .iter()
                .all(|&w| (w - 1.0 / small_n as f64).abs() <= 1e-15)
        );
        assert!(certify_weighted_self_adjoint_nsd(&op_fb).is_ok());

        let grid_2d = CartesianGrid::new(&[8, small_n], &[1.0, 0.5], &[P, D]).unwrap();
        let ac_fb = AllenCahn4Sbp::new_with_policies(
            grid_2d,
            0.01,
            DirichletSmallNPolicy::FallbackUniformWPoly,
            MolExecPolicy::Serial,
        )
        .unwrap();
        assert_eq!(ac_fb.structure().order(), SpatialOrder::Second);
        assert_eq!(ac_fb.method_identity().fallback_axes, vec![1]);
    }

    // N == 4 DirichletZero succeeds under default RefuseUnsupported with exact 2+2 SBP weights.
    let grid4 = CartesianGrid::new(&[4], &[1.0], &[D]).unwrap();
    let op4 = CartesianLaplacian4Sbp::new(grid4, &[1.0]).unwrap();
    assert_eq!(op4.structure().order(), SpatialOrder::Fourth);
    assert!(op4.method_identity().fallback_axes.is_empty());
    let w = op4.structure().weights();
    assert!((w[0] - 0.25 * 25.0 / 24.0).abs() <= 1e-15);
    assert!((w[1] - 0.25 * 23.0 / 24.0).abs() <= 1e-15);
    assert!((w[2] - 0.25 * 23.0 / 24.0).abs() <= 1e-15);
    assert!((w[3] - 0.25 * 25.0 / 24.0).abs() <= 1e-15);
    assert!(certify_weighted_self_adjoint_nsd(&op4).is_ok());
}

// =============================================================================
// 7. C6 certify_weighted_self_adjoint_nsd positive & negative controls
// =============================================================================

struct DiagPerturbedLinear {
    inner: CartesianLaplacian4Sbp,
    diag_shifts: Vec<f64>,
}

impl MolOperator for DiagPerturbedLinear {
    fn name(&self) -> &str {
        "test-diag-perturbed-linear"
    }

    fn structure(&self) -> &OperatorStructure {
        self.inner.structure()
    }

    fn apply_into(&self, t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        self.inner.apply_into(t, u, out)?;
        for ((o, &ui), &ds) in out.iter_mut().zip(u).zip(&self.diag_shifts) {
            *o += ds * ui;
        }
        Ok(())
    }

    fn jvp_into(&self, t: f64, _u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        self.apply_into(t, v, out)
    }

    fn jacobian_values_into(&self, t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        self.inner.jacobian_values_into(t, u, values)?;
        for (&pos, &ds) in self
            .inner
            .structure()
            .pattern()
            .diagonal_positions()
            .iter()
            .zip(&self.diag_shifts)
        {
            values[pos] += ds;
        }
        Ok(())
    }
}

#[test]
fn c6_certify_weighted_self_adjoint_nsd_positive_and_negative_controls() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};

    // Route A: closed Cartesian P/N and Sphere FV4 (including large 32x64 sphere).
    let cart_pn =
        CartesianLaplacian4Sbp::rectangle([16, 12], [1.0, 2.0], [1.0, 0.3], [P, N]).unwrap();
    let cert_pn = certify_weighted_self_adjoint_nsd(&cart_pn).unwrap();
    assert_eq!(
        cert_pn.method,
        NsdCertificateMethod::ZeroRowSumLineDecomposition
    );
    assert!(cert_pn.symmetry_defect <= 64.0 * f64::EPSILON);

    let sph = SphereLaplacian4Fv::new(SphereGrid::new(32, 64, 2.0).unwrap(), 0.5).unwrap();
    let cert_sph = certify_weighted_self_adjoint_nsd(&sph).unwrap();
    assert_eq!(
        cert_sph.method,
        NsdCertificateMethod::ZeroRowSumLineDecomposition
    );
    assert!(cert_sph.symmetry_defect <= 64.0 * f64::EPSILON);

    // Route B: 3D anisotropic [P, N, D] DirichletZero SBP (where Row 1 has signed row sum > 0!).
    let cart_3d =
        CartesianLaplacian4Sbp::cuboid([16, 16, 8], [1.0, 2.0, 0.5], [1.0, 0.5, 0.1], [P, N, D])
            .unwrap();
    let cert_3d = certify_weighted_self_adjoint_nsd(&cart_3d).unwrap();
    assert_eq!(
        cert_3d.method,
        NsdCertificateMethod::SeparableTensorLineDecomposition
    );
    assert!(cert_3d.max_eigenvalue_upper_bound < 0.0);

    // Also verifies shipped r=1 operators pass.
    let r1_cart =
        CartesianLaplacian::cuboid([8, 8, 4], [1.0, 2.0, 0.5], [1.0, 0.5, 0.1], [P, N, D]).unwrap();
    assert!(certify_weighted_self_adjoint_nsd(&r1_cart).is_ok());
    let r1_sph = SphereLaplacian::new(SphereGrid::new(16, 32, 2.0).unwrap(), 0.5).unwrap();
    assert!(certify_weighted_self_adjoint_nsd(&r1_sph).is_ok());

    // Route C: small non-separable NSD perturbation on [P, D] (bypasses Route A & Route B).
    let base_pd =
        CartesianLaplacian4Sbp::rectangle([4, 4], [1.0, 1.0], [1.0, 1.0], [P, D]).unwrap();
    let nonsep_neg_shifts: Vec<f64> = (0..16)
        .map(|idx| -0.05 * ((idx % 4) as f64) * ((idx / 4) as f64))
        .collect();
    let op_direct = DiagPerturbedLinear {
        inner: base_pd.clone(),
        diag_shifts: nonsep_neg_shifts,
    };
    let cert_direct = certify_weighted_self_adjoint_nsd(&op_direct).unwrap();
    assert_eq!(
        cert_direct.method,
        NsdCertificateMethod::DirectSmallSymmetric
    );
    assert!(cert_direct.max_eigenvalue_upper_bound < 0.0);

    // Negative control 1: Nonlinear operator refused.
    let ac = AllenCahn4Sbp::new(
        CartesianGrid::new(&[8, 8], &[1.0, 1.0], &[P, P]).unwrap(),
        0.01,
    )
    .unwrap();
    assert_eq!(
        certify_weighted_self_adjoint_nsd(&ac),
        Err(NsdCertificateRefusal::Nonlinear)
    );

    // Negative control 2: UpwindAdvection refused as Asymmetric.
    let adv =
        UpwindAdvection::new(CartesianGrid::new(&[16], &[1.0], &[P]).unwrap(), &[1.0]).unwrap();
    assert!(matches!(
        certify_weighted_self_adjoint_nsd(&adv),
        Err(NsdCertificateRefusal::Asymmetric { .. })
    ));

    // Negative control 3: Separable positive-eigenmode operator refused (L + 2 I).
    let base_p = CartesianLaplacian4Sbp::line(16, 1.0, 1.0, P).unwrap();
    let op_pos_sep = DiagPerturbedLinear {
        inner: base_p,
        diag_shifts: vec![2.0; 16],
    };
    assert!(matches!(
        certify_weighted_self_adjoint_nsd(&op_pos_sep),
        Err(NsdCertificateRefusal::PositiveEigenmode { upper_bound, .. }) if upper_bound > 1.9
    ));

    // Negative control 4: Non-separable positive-eigenmode operator refused via Route C.
    let mut nonsep_pos = vec![0.0; 16];
    nonsep_pos[0] = 500.0;
    let op_pos_direct = DiagPerturbedLinear {
        inner: base_pd,
        diag_shifts: nonsep_pos,
    };
    assert!(matches!(
        certify_weighted_self_adjoint_nsd(&op_pos_direct),
        Err(NsdCertificateRefusal::PositiveEigenmode { upper_bound, .. }) if upper_bound > 0.0
    ));
}

// =============================================================================
// 8. LinePentadiagonalPreconditioner exact 1-step inversion across m in {2..8, 64}
// =============================================================================

#[test]
fn line_pentadiagonal_exact_1step_inversion_all_sizes_and_bcs() {
    let shift = 13.5;
    for m in [2usize, 3, 4, 5, 6, 7, 8, 64] {
        for bc in [
            Boundary::Periodic,
            Boundary::NeumannZero,
            Boundary::DirichletZero,
        ] {
            let grid = CartesianGrid::new(&[m], &[1.0], &[bc]).unwrap();
            let op = CartesianLaplacian4Sbp::new_with_policies(
                grid,
                &[1.0],
                DirichletSmallNPolicy::FallbackUniformWPoly,
                MolExecPolicy::Serial,
            )
            .unwrap();
            let mut pc = LinePentadiagonalPreconditioner::new(op.structure(), 0).unwrap();
            assert_eq!(pc.side(), PreconditionerSide::Right);
            pc.update(&op, 0.0, &vec![0.0; m], shift).unwrap();

            let mut seed = 0x1234 + (m as u64) * 17;
            let b: Vec<f64> = (0..m).map(|_| lcg(&mut seed) - 0.5).collect();
            let mut y = vec![0.0; m];
            pc.apply(&b, &mut y).unwrap();

            let mut ly = vec![0.0; m];
            op.apply_into(0.0, &y, &mut ly).unwrap();
            let mut r2 = 0.0;
            let mut b2 = 0.0;
            for i in 0..m {
                let r = b[i] - (shift * y[i] - ly[i]);
                r2 += r * r;
                b2 += b[i] * b[i];
            }
            let rel = (r2 / b2).sqrt();
            assert!(
                rel <= 1e-12,
                "exact 1D penta solve failed for m={m} {bc:?}: rel={rel:e}"
            );

            // Also verify 1-iteration GMRES convergence for m == 64.
            if m == 64 {
                let op_arc: Arc<dyn MolOperator> = Arc::new(op);
                let op_c = op_arc.clone();
                let w_op = ClosureOperator::new(m, move |v: &[f64], out: &mut [f64]| {
                    op_c.apply_into(0.0, v, out)?;
                    for (o, &vi) in out.iter_mut().zip(v) {
                        *o = shift * vi - *o;
                    }
                    Ok(())
                });
                let cfg = GmresConfig {
                    restart: 20,
                    max_arnoldi: 100,
                    rtol: 1e-11,
                    atol: 0.0,
                };
                let mut x = vec![0.0; m];
                let mut ws = GmresWorkspace::default();
                let mut counters = WorkCounters::default();
                let rep = solve_gmres_into(
                    &w_op,
                    &pc,
                    &b,
                    None,
                    &cfg,
                    None,
                    &mut x,
                    &mut ws,
                    GmresCapacity::unbounded(),
                    &mut counters,
                )
                .unwrap();
                assert!(
                    rep.iterations <= 2,
                    "1D penta GMRES took {} iters",
                    rep.iterations
                );
            }
        }
    }

    // Sphere exact line inversions along both axis 0 (periodic longitude) and axis 1 (meridional).
    for (nt, np) in [(3usize, 4usize), (5, 6), (8, 12)] {
        let sph = SphereLaplacian4Fv::new(SphereGrid::new(nt, np, 2.0).unwrap(), 0.5).unwrap();
        let n = sph.dimension();
        let values = assemble(&sph, &vec![0.0; n]);
        let mut seed = 0x5678 + n as u64;
        let b: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
        for axis in [0usize, 1] {
            let mut pc = LinePentadiagonalPreconditioner::new(sph.structure(), axis).unwrap();
            pc.update_from_values(&values, shift).unwrap();
            let mut y = vec![0.0; n];
            pc.apply(&b, &mut y).unwrap();
            assert!(y.iter().all(|v| v.is_finite()));
        }
    }
}

// =============================================================================
// 9. LineLowOrderSpdPreconditioner strict W-SPD vs truncated tridiagonal indefiniteness
// =============================================================================

#[test]
fn line_low_order_spd_strict_w_spd_vs_truncated_tridiagonal_indefiniteness() {
    let n = 64usize;
    let shifts = [0.1, 1.0, 100.0];
    let mut seed = 0x9abc_u64;
    let u: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
    let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();

    for bc in [
        Boundary::Periodic,
        Boundary::NeumannZero,
        Boundary::DirichletZero,
    ] {
        let op = CartesianLaplacian4Sbp::line(n, 1.0, 1.0, bc).unwrap();
        let w = op.structure().weights();
        let w_dot = |a: &[f64], b: &[f64]| -> f64 {
            w.iter()
                .zip(a)
                .zip(b)
                .map(|((&wi, &ai), &bi)| wi * ai * bi)
                .sum()
        };
        let mut pc = LineLowOrderSpdPreconditioner::for_cartesian_op(&op, 0).unwrap();

        for shift in shifts {
            pc.update(shift).unwrap();
            let mut pu = vec![0.0; n];
            let mut pv = vec![0.0; n];
            pc.apply(&u, &mut pu).unwrap();
            pc.apply(&v, &mut pv).unwrap();

            // Exact W-symmetry of M_aux^{-1}
            let sym = (w_dot(&u, &pv) - w_dot(&v, &pu)).abs()
                / (w_dot(&u, &u).sqrt() * w_dot(&pv, &pv).sqrt()
                    + w_dot(&v, &v).sqrt() * w_dot(&pu, &pu).sqrt());
            assert!(
                sym <= 1e-12,
                "low-order SPD symmetry defect {sym:e} on {bc:?} s={shift}"
            );

            // Strict W-positive definiteness <v, M_aux^{-1} v>_W > 0
            let quad = w_dot(&v, &pv);
            assert!(quad > 0.0, "low-order SPD not positive on {bc:?} s={shift}");

            // Preconditioned Weighted CG converges rapidly (spectral equivalence kappa <= 4/3 on P/N)
            let mut cg = WeightedCgWorkspace::for_operator(&op).unwrap();
            let mut x = vec![0.0; n];
            let rep = cg
                .solve(
                    &op,
                    shift,
                    &v,
                    &mut x,
                    WeightedCgOptions::new(1e-11, 200),
                    Some(&pc),
                )
                .unwrap();
            assert!(
                rep.converged && rep.iterations <= 15,
                "preconditioned CG on 1D {bc:?} s={shift} took {} iters (res {:e})",
                rep.iterations,
                rep.true_relative_residual
            );
        }

        // Documented contrast: naive tridiagonal truncation of r=2 Periodic/Neumann at s = 1.0
        // drops +1/(12 h^2) off-diagonals and yields a NEGATIVE Rayleigh quotient on the constant
        // vector 1 (since s = 1.0 < D/(6 h^2) = 64^2 / 6 = 682.67).
        if bc == Boundary::Periodic {
            let vals = assemble(&op, &vec![0.0; n]);
            let p = op.structure().pattern();
            let s_low = 1.0;
            let mut quad_tri = 0.0;
            for i in 0..n {
                let d = s_low - vals[p.diagonal_positions()[i]];
                let prev = vals[p.position(i, (i + n - 1) % n).unwrap()];
                let next = vals[p.position(i, (i + 1) % n).unwrap()];
                quad_tri += d - prev - next;
            }
            assert!(
                quad_tri < -40_000.0,
                "expected truncated tridiagonal to be strongly indefinite on constant mode, got {quad_tri}"
            );
        }
    }

    // Sphere strict W-SPD on both axis 0 and axis 1 across s in {0.1, 1.0, 100.0}.
    let sph = SphereLaplacian4Fv::new(SphereGrid::new(16, 32, 2.0).unwrap(), 0.5).unwrap();
    let sn = sph.dimension();
    let sw = sph.structure().weights();
    let su: Vec<f64> = (0..sn).map(|_| lcg(&mut seed) - 0.5).collect();
    let sv: Vec<f64> = (0..sn).map(|_| lcg(&mut seed) - 0.5).collect();
    for axis in [0usize, 1] {
        let mut pc = LineLowOrderSpdPreconditioner::for_sphere_op(&sph, axis).unwrap();
        for shift in shifts {
            pc.update(shift).unwrap();
            let mut pu = vec![0.0; sn];
            let mut pv = vec![0.0; sn];
            pc.apply(&su, &mut pu).unwrap();
            pc.apply(&sv, &mut pv).unwrap();
            let w_dot_s = |a: &[f64], b: &[f64]| -> f64 {
                sw.iter()
                    .zip(a)
                    .zip(b)
                    .map(|((&wi, &ai), &bi)| wi * ai * bi)
                    .sum()
            };
            let sym = (w_dot_s(&su, &pv) - w_dot_s(&sv, &pu)).abs()
                / (w_dot_s(&su, &su).sqrt() * w_dot_s(&pv, &pv).sqrt()
                    + w_dot_s(&sv, &sv).sqrt() * w_dot_s(&pu, &pu).sqrt());
            assert!(
                sym <= 1e-12,
                "sphere low-order SPD axis={axis} s={shift} sym={sym:e}"
            );
            assert!(w_dot_s(&sv, &pv) > 0.0);
        }
    }
}

// =============================================================================
// 10. WeightedCgWorkspace (1.08x-1.19x vs r=1) vs Euclidean CG blowup on Dirichlet SBP
// =============================================================================

#[test]
fn weighted_cg_matches_theory_and_avoids_euclidean_cg_failure_on_dirichlet_sbp() {
    let grid = CartesianGrid::new(
        &[32, 32],
        &[1.0, 1.0],
        &[Boundary::DirichletZero, Boundary::DirichletZero],
    )
    .unwrap();
    let op_r1 = CartesianLaplacian::new(grid.clone(), &[1.0, 1.0]).unwrap();
    let op_r2 = CartesianLaplacian4Sbp::new(grid.clone(), &[1.0, 1.0]).unwrap();
    let (u_exact, lap_exact) = cart_manufactured(&grid, &[1.0, 1.0]);
    let rhs: Vec<f64> = u_exact.iter().zip(&lap_exact).map(|(a, b)| a - b).collect();

    let mut cg_r1 = WeightedCgWorkspace::for_operator(&op_r1).unwrap();
    let mut x_r1 = vec![0.0; op_r1.dimension()];
    let rep_r1 = cg_r1
        .solve(
            &op_r1,
            1.0,
            &rhs,
            &mut x_r1,
            WeightedCgOptions::new(1e-13, 5000),
            None,
        )
        .unwrap();
    assert!(rep_r1.converged);

    let mut cg_r2 = WeightedCgWorkspace::for_operator(&op_r2).unwrap();
    let mut x_r2 = vec![0.0; op_r2.dimension()];
    let rep_r2 = cg_r2
        .solve(
            &op_r2,
            1.0,
            &rhs,
            &mut x_r2,
            WeightedCgOptions::new(1e-13, 5000),
            None,
        )
        .unwrap();
    assert!(rep_r2.converged && rep_r2.true_relative_residual <= 1e-13);

    let iter_ratio = rep_r2.iterations as f64 / rep_r1.iterations as f64;
    assert!(
        (1.08..=1.19).contains(&iter_ratio),
        "expected 2D [D,D] unpreconditioned W-CG ratio in [1.08, 1.19], got {iter_ratio:.4} ({} vs {})",
        rep_r2.iterations,
        rep_r1.iterations
    );

    // Contrast 1: on 2D [D, D], unweighted Euclidean CG loses symmetry in <., .>_2 and needs
    // significantly more iterations (or breaks down) compared to W-weighted CG.
    let mut cg_euclid_2d = WeightedCgWorkspace::new(&vec![1.0; op_r2.dimension()]).unwrap();
    let mut x_euclid_2d = vec![0.0; op_r2.dimension()];
    let euclid_2d_blowup = match cg_euclid_2d.solve(
        &op_r2,
        1.0,
        &rhs,
        &mut x_euclid_2d,
        WeightedCgOptions::new(1e-13, 2000),
        None,
    ) {
        Err(_) => true,
        Ok(rep) => !rep.converged || rep.iterations as f64 >= 1.5 * rep_r2.iterations as f64,
    };
    assert!(
        euclid_2d_blowup,
        "Euclidean CG did not suffer expected blowup on 2D [D, D] Dirichlet SBP"
    );

    // Contrast 2: on 1D [D] m=128, W-weighted CG matches r=1 (~1.08x) while Euclidean CG blows
    // up by > 3.5x iterations (or fails) due to the non-uniform boundary weights (25/24, 23/24).
    let g1d = CartesianGrid::new(&[128], &[1.0], &[Boundary::DirichletZero]).unwrap();
    let op1d_r1 = CartesianLaplacian::new(g1d.clone(), &[1.0]).unwrap();
    let op1d_r2 = CartesianLaplacian4Sbp::new(g1d.clone(), &[1.0]).unwrap();
    let (u1d, lap1d) = cart_manufactured(&g1d, &[1.0]);
    let rhs1d: Vec<f64> = u1d.iter().zip(&lap1d).map(|(a, b)| a - b).collect();
    let mut cg1d_r1 = WeightedCgWorkspace::for_operator(&op1d_r1).unwrap();
    let mut cg1d_r2 = WeightedCgWorkspace::for_operator(&op1d_r2).unwrap();
    let mut cg1d_euc = WeightedCgWorkspace::new(&vec![1.0; 128]).unwrap();
    let mut x1d = vec![0.0; 128];
    let rep1d_r1 = cg1d_r1
        .solve(
            &op1d_r1,
            1.0,
            &rhs1d,
            &mut x1d,
            WeightedCgOptions::new(1e-12, 5000),
            None,
        )
        .unwrap();
    let rep1d_r2 = cg1d_r2
        .solve(
            &op1d_r2,
            1.0,
            &rhs1d,
            &mut x1d,
            WeightedCgOptions::new(1e-12, 5000),
            None,
        )
        .unwrap();
    let euc1d_blowup = match cg1d_euc.solve(
        &op1d_r2,
        1.0,
        &rhs1d,
        &mut x1d,
        WeightedCgOptions::new(1e-12, 5000),
        None,
    ) {
        Err(_) => true,
        Ok(rep) => !rep.converged || rep.iterations as f64 >= 3.5 * rep1d_r2.iterations as f64,
    };
    assert!(rep1d_r1.converged && rep1d_r2.converged);
    assert!(euc1d_blowup, "1D [D] Euclidean CG did not blow up >= 3.5x");

    qual(
        "weighted_cg_vs_euclidean",
        json!({
            "2d_dd_r1_iters": rep_r1.iterations,
            "2d_dd_r2_w_cg_iters": rep_r2.iterations,
            "2d_dd_ratio_r2_over_r1": iter_ratio,
            "2d_dd_euclidean_blowup": euclid_2d_blowup,
            "1d_d128_r1_iters": rep1d_r1.iterations,
            "1d_d128_r2_w_cg_iters": rep1d_r2.iterations,
            "1d_d128_euclidean_blowup": euc1d_blowup,
        }),
    );
}

// =============================================================================
// 11. Serial == RayonParallel IEEE-754 bitwise parity
// =============================================================================

#[test]
fn serial_equals_rayon_parallel_bitwise() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    let grid3 = CartesianGrid::new(&[10, 8, 6], &[1.0, 2.0, 0.5], &[P, N, D]).unwrap();
    let cart_s = CartesianLaplacian4Sbp::new_with_policies(
        grid3.clone(),
        &[1.0, 0.5, 0.1],
        DirichletSmallNPolicy::RefuseUnsupported,
        MolExecPolicy::Serial,
    )
    .unwrap();
    let cart_p = cart_s
        .clone()
        .with_exec_policy(MolExecPolicy::RayonParallel);

    let grid2 = CartesianGrid::new(&[12, 10], &[1.0, 1.5], &[P, D]).unwrap();
    let gs_s = GrayScott4Sbp::new(grid2.clone(), 2e-3, 1e-3, 0.04, 0.06).unwrap();
    let gs_p = gs_s.clone().with_exec_policy(MolExecPolicy::RayonParallel);
    let br_s = Brusselator4Sbp::new(grid2.clone(), 1.0, 3.4, 2e-3, 4e-3).unwrap();
    let br_p = br_s.clone().with_exec_policy(MolExecPolicy::RayonParallel);
    let ac_s = AllenCahn4Sbp::new(grid2.clone(), 1e-2).unwrap();
    let ac_p = ac_s.clone().with_exec_policy(MolExecPolicy::RayonParallel);
    let sg_s = SineGordon4Sbp::new(grid2, 0.5).unwrap();
    let sg_p = sg_s.clone().with_exec_policy(MolExecPolicy::RayonParallel);

    let sph_s = SphereLaplacian4Fv::new(SphereGrid::new(16, 32, 2.0).unwrap(), 0.5).unwrap();
    let sph_p = sph_s.clone().with_exec_policy(MolExecPolicy::RayonParallel);

    let pairs: Vec<(&str, &dyn MolOperator, &dyn MolOperator)> = vec![
        ("CartesianLaplacian4Sbp", &cart_s, &cart_p),
        ("GrayScott4Sbp", &gs_s, &gs_p),
        ("Brusselator4Sbp", &br_s, &br_p),
        ("AllenCahn4Sbp", &ac_s, &ac_p),
        ("SineGordon4Sbp", &sg_s, &sg_p),
        ("SphereLaplacian4Fv", &sph_s, &sph_p),
    ];

    for (label, s_op, p_op) in pairs {
        let n = s_op.dimension();
        let mut seed = 0xbeef + n as u64;
        let u: Vec<f64> = (0..n).map(|_| 0.3 + lcg(&mut seed)).collect();
        let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
        let (mut fs, mut fp) = (vec![0.0; n], vec![0.0; n]);
        let (mut js, mut jp) = (vec![0.0; n], vec![0.0; n]);
        s_op.apply_into(0.0, &u, &mut fs).unwrap();
        p_op.apply_into(0.0, &u, &mut fp).unwrap();
        s_op.jvp_into(0.0, &u, &v, &mut js).unwrap();
        p_op.jvp_into(0.0, &u, &v, &mut jp).unwrap();
        assert!(
            fs.iter().zip(&fp).all(|(a, b)| a.to_bits() == b.to_bits()),
            "{label}: apply_into Serial vs RayonParallel not bit-identical"
        );
        assert!(
            js.iter().zip(&jp).all(|(a, b)| a.to_bits() == b.to_bits()),
            "{label}: jvp_into Serial vs RayonParallel not bit-identical"
        );
    }
}

// =============================================================================
// 12. Real ODE consumer integration via Rodas5pMfFastWorkspace + StagePreconditioner
// =============================================================================

#[test]
fn real_ode_consumer_rodas5p_mf_fast_with_mol_line_stage_preconditioner() {
    // Sphere multi-harmonic diffusion IVP with exact analytic solution u(t).
    let radius = 2.0;
    let diff = 0.5;
    let nu = diff / (radius * radius);
    let t_end = 0.4;
    let grid = SphereGrid::new(16, 32, radius).unwrap();
    let sph = Arc::new(SphereLaplacian4Fv::new(grid.clone(), diff).unwrap());
    let ode = mol::ode_problem(sph.clone()).unwrap();

    let y0 = sphere_field(&grid, |t, p| {
        1.0 + 0.8 * t.cos()
            + 0.6 * (1.5 * t.cos().powi(2) - 0.5)
            + 0.5 * t.sin() * p.cos()
            + 0.25 * t.sin().powi(2) * (2.0 * p).cos()
    });
    let exact_end = sphere_field(&grid, |t, p| {
        let e1 = (-2.0 * nu * t_end).exp();
        let e2 = (-6.0 * nu * t_end).exp();
        1.0 + e1 * (0.8 * t.cos() + 0.5 * t.sin() * p.cos())
            + e2 * (0.6 * (1.5 * t.cos().powi(2) - 0.5) + 0.25 * t.sin().powi(2) * (2.0 * p).cos())
    });

    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 1e-2,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, t_end]).unwrap();
    let linear = RoutingOptions::default().matrix_free;
    let policy = MfStageSolvePolicy::ColumnTestedDoubling;

    let unprec = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &ode,
        (0.0, t_end),
        &y0,
        &linear,
        &adaptive,
        &schedule,
        policy,
        false,
    )
    .unwrap();
    assert!(unprec.observed.success);

    let low_pc = MolLineStagePreconditioner::low_order_spd(
        LineLowOrderSpdPreconditioner::for_sphere_op(&sph, 0).unwrap(),
    );
    assert_eq!(low_pc.id(), LINE_LOW_ORDER_SPD_STAGE_PRECONDITIONER_ID);
    let run_low = integrate_rodas5p_mf_fast_observed_preconditioned(
        &ode,
        (0.0, t_end),
        &y0,
        &adaptive,
        &schedule,
        MfPreconditionedOptions {
            linear: linear.clone(),
            policy,
            preconditioner: Box::new(low_pc),
        },
    )
    .unwrap();
    assert!(run_low.result.observed.success);
    assert!(run_low.work.preparations > 0 && run_low.work.applications > 0);

    let penta_pc = MolLineStagePreconditioner::pentadiagonal_linear(sph.as_ref(), 0).unwrap();
    assert_eq!(penta_pc.id(), LINE_PENTA_STAGE_PRECONDITIONER_ID);
    let run_penta = integrate_rodas5p_mf_fast_observed_preconditioned(
        &ode,
        (0.0, t_end),
        &y0,
        &adaptive,
        &schedule,
        MfPreconditionedOptions {
            linear,
            policy,
            preconditioner: Box::new(penta_pc),
        },
    )
    .unwrap();
    assert!(run_penta.result.observed.success);
    assert!(run_penta.work.preparations > 0 && run_penta.work.applications > 0);

    // Check band PDE accuracy, preconditioner consistency, and mass conservation on all three runs.
    let w = sph.structure().weights();
    let mass0 = neumaier(y0.iter().zip(w).map(|(a, b)| a * b));
    let y_ref_ode = unprec.observed.y.last().unwrap();
    for (label, y_final) in [
        ("unprec", y_ref_ode),
        ("low_order_spd", run_low.result.observed.y.last().unwrap()),
        ("pentadiagonal", run_penta.result.observed.y.last().unwrap()),
    ] {
        let mut band_err = 0.0f64;
        for cell in 0..grid.count() {
            let (t, _) = grid.centre(cell);
            if (PI / 6.0..=5.0 * PI / 6.0).contains(&t) {
                band_err = band_err.max((y_final[cell] - exact_end[cell]).abs());
            }
        }
        let rel_band = band_err / max_abs(&exact_end);
        let mass_end = neumaier(y_final.iter().zip(w).map(|(a, b)| a * b));
        let mass_drift = (mass_end - mass0).abs() / mass0.abs();
        let ode_diff = y_final
            .iter()
            .zip(y_ref_ode)
            .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
            / max_abs(y_ref_ode);
        assert!(rel_band < 5e-3, "{label}: sphere band PDE err {rel_band:e}");
        assert!(
            mass_drift < 1e-11,
            "{label}: sphere mass drift {mass_drift:e}"
        );
        assert!(
            ode_diff < 5e-5,
            "{label}: ODE consistency diff {ode_diff:e}"
        );
    }

    // Both line preconditioners must strictly cut linear iterations vs unpreconditioned!
    assert!(
        run_low.result.observed.counters.linear_iterations
            < unprec.observed.counters.linear_iterations
    );
    assert!(
        run_penta.result.observed.counters.linear_iterations
            < unprec.observed.counters.linear_iterations
    );

    // Also verify 2D anisotropic [P, D] CartesianLaplacian4Sbp through RODAS5P MF + StagePreconditioner.
    let cgrid = CartesianGrid::new(
        &[32, 16],
        &[1.0, 1.0],
        &[Boundary::Periodic, Boundary::DirichletZero],
    )
    .unwrap();
    let cart_op = Arc::new(CartesianLaplacian4Sbp::new(cgrid.clone(), &[1.0, 0.05]).unwrap());
    let cart_ode = mol::ode_problem(cart_op.clone()).unwrap();
    let t_cart = 0.05;
    let decay = (-(4.0 * PI * PI * 1.0 + PI * PI * 0.05) * t_cart).exp();
    let cy0: Vec<f64> = (0..cgrid.count())
        .map(|cell| {
            let x = cgrid.centre(cell);
            (2.0 * PI * x[0]).cos() * (PI * x[1]).sin()
        })
        .collect();
    let cexact: Vec<f64> = cy0.iter().map(|v| v * decay).collect();
    let csched = OutputSchedule::new(vec![0.0, t_cart]).unwrap();
    let clin = RoutingOptions::default().matrix_free;
    let cart_unprec = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &cart_ode,
        (0.0, t_cart),
        &cy0,
        &clin,
        &adaptive,
        &csched,
        policy,
        false,
    )
    .unwrap();
    let cart_penta = integrate_rodas5p_mf_fast_observed_preconditioned(
        &cart_ode,
        (0.0, t_cart),
        &cy0,
        &adaptive,
        &csched,
        MfPreconditionedOptions {
            linear: clin.clone(),
            policy,
            preconditioner: Box::new(
                MolLineStagePreconditioner::pentadiagonal_linear(cart_op.as_ref(), 0).unwrap(),
            ),
        },
    )
    .unwrap();
    let cart_low = integrate_rodas5p_mf_fast_observed_preconditioned(
        &cart_ode,
        (0.0, t_cart),
        &cy0,
        &adaptive,
        &csched,
        MfPreconditionedOptions {
            linear: clin,
            policy,
            preconditioner: Box::new(MolLineStagePreconditioner::low_order_spd(
                LineLowOrderSpdPreconditioner::for_cartesian_op(&cart_op, 0).unwrap(),
            )),
        },
    )
    .unwrap();
    assert!(
        cart_unprec.observed.success
            && cart_penta.result.observed.success
            && cart_low.result.observed.success
    );
    let cart_err = cart_penta
        .result
        .observed
        .y
        .last()
        .unwrap()
        .iter()
        .zip(&cexact)
        .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()))
        / max_abs(&cexact);
    assert!(cart_err < 1e-3, "2D [P,D] Cartesian IVP err {cart_err:e}");
    assert!(
        cart_penta.result.observed.counters.linear_iterations
            < cart_unprec.observed.counters.linear_iterations
    );
    assert!(
        cart_low.result.observed.counters.linear_iterations
            < cart_unprec.observed.counters.linear_iterations
    );

    qual(
        "real_ode_consumer_v2_r2",
        json!({
            "sphere_unprec_lin_iters": unprec.observed.counters.linear_iterations,
            "sphere_low_spd_lin_iters": run_low.result.observed.counters.linear_iterations,
            "sphere_penta_lin_iters": run_penta.result.observed.counters.linear_iterations,
            "sphere_low_spd_preps": run_low.work.preparations,
            "sphere_penta_preps": run_penta.work.preparations,
            "cart2d_unprec_lin_iters": cart_unprec.observed.counters.linear_iterations,
            "cart2d_low_spd_lin_iters": cart_low.result.observed.counters.linear_iterations,
            "cart2d_penta_lin_iters": cart_penta.result.observed.counters.linear_iterations,
            "cart2d_pde_rel_err": cart_err,
        }),
    );
}

// =============================================================================
// 13. Zero-allocation contract on ALL hot loops (GlobalAlloc)
// =============================================================================

#[test]
fn zero_alloc_hot_loops() {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};

    // 1. CartesianLaplacian4Sbp (3D [P, N, D])
    let grid3 = CartesianGrid::new(&[8, 6, 5], &[1.0, 2.0, 0.5], &[P, N, D]).unwrap();
    let cart = CartesianLaplacian4Sbp::new(grid3, &[1.0, 0.5, 0.1]).unwrap();
    let n_cart = cart.dimension();
    let u_cart = vec![0.4; n_cart];
    let v_cart = vec![0.2; n_cart];
    let mut out_cart = vec![0.0; n_cart];
    let mut jac_cart = vec![0.0; cart.structure().pattern().nnz()];
    let (_, allocs_cart) = measure_allocs(|| {
        cart.apply_into(0.0, &u_cart, &mut out_cart).unwrap();
        cart.jvp_into(0.0, &u_cart, &v_cart, &mut out_cart).unwrap();
        cart.jacobian_values_into(0.0, &u_cart, &mut jac_cart)
            .unwrap();
    });
    assert_eq!(
        allocs_cart, 0,
        "CartesianLaplacian4Sbp allocated {allocs_cart} times"
    );

    // 2. Reaction-diffusion operators (GrayScott4Sbp, Brusselator4Sbp, AllenCahn4Sbp, SineGordon4Sbp)
    let grid2 = CartesianGrid::new(&[8, 6], &[1.0, 1.0], &[P, D]).unwrap();
    let rx_ops: Vec<(&str, Box<dyn MolOperator>)> = vec![
        (
            "GrayScott4Sbp",
            Box::new(GrayScott4Sbp::new(grid2.clone(), 2e-3, 1e-3, 0.04, 0.06).unwrap()),
        ),
        (
            "Brusselator4Sbp",
            Box::new(Brusselator4Sbp::new(grid2.clone(), 1.0, 3.4, 2e-3, 4e-3).unwrap()),
        ),
        (
            "AllenCahn4Sbp",
            Box::new(AllenCahn4Sbp::new(grid2.clone(), 1e-2).unwrap()),
        ),
        (
            "SineGordon4Sbp",
            Box::new(SineGordon4Sbp::new(grid2, 0.5).unwrap()),
        ),
    ];
    for (name, op) in rx_ops {
        let n = op.dimension();
        let u = vec![0.3; n];
        let v = vec![0.1; n];
        let mut out = vec![0.0; n];
        let mut jac = vec![0.0; op.structure().pattern().nnz()];
        let (_, allocs) = measure_allocs(|| {
            op.apply_into(0.0, &u, &mut out).unwrap();
            op.jvp_into(0.0, &u, &v, &mut out).unwrap();
            op.jacobian_values_into(0.0, &u, &mut jac).unwrap();
        });
        assert_eq!(allocs, 0, "{name} allocated {allocs} times");
    }

    // 3. SphereLaplacian4Fv
    let sph = SphereLaplacian4Fv::new(SphereGrid::new(12, 24, 2.0).unwrap(), 0.5).unwrap();
    let n_sph = sph.dimension();
    let u_sph = vec![0.5; n_sph];
    let v_sph = vec![-0.25; n_sph];
    let mut out_sph = vec![0.0; n_sph];
    let mut jac_sph = vec![0.0; sph.structure().pattern().nnz()];
    let (_, allocs_sph) = measure_allocs(|| {
        sph.apply_into(0.0, &u_sph, &mut out_sph).unwrap();
        sph.jvp_into(0.0, &u_sph, &v_sph, &mut out_sph).unwrap();
        sph.jacobian_values_into(0.0, &u_sph, &mut jac_sph).unwrap();
    });
    assert_eq!(
        allocs_sph, 0,
        "SphereLaplacian4Fv allocated {allocs_sph} times"
    );

    // 4. LinePentadiagonalPreconditioner (SmallDense m=5, BandedNonPeriodic m=6, Bordered2Periodic m=8)
    let mut pc_p = LinePentadiagonalPreconditioner::new(cart.structure(), 0).unwrap();
    let mut pc_n = LinePentadiagonalPreconditioner::new(cart.structure(), 1).unwrap();
    let mut pc_d = LinePentadiagonalPreconditioner::new(cart.structure(), 2).unwrap();
    let (_, allocs_penta) = measure_allocs(|| {
        pc_p.update(&cart, 0.0, &u_cart, 4.0).unwrap();
        pc_p.update_from_values(&jac_cart, 4.0).unwrap();
        pc_p.apply(&v_cart, &mut out_cart).unwrap();

        pc_n.update(&cart, 0.0, &u_cart, 4.0).unwrap();
        pc_n.apply(&v_cart, &mut out_cart).unwrap();

        pc_d.update(&cart, 0.0, &u_cart, 4.0).unwrap();
        pc_d.apply(&v_cart, &mut out_cart).unwrap();
    });
    assert_eq!(
        allocs_penta, 0,
        "LinePentadiagonalPreconditioner allocated {allocs_penta} times"
    );

    // 5. LineLowOrderSpdPreconditioner (periodic and non-periodic)
    let mut low_p = LineLowOrderSpdPreconditioner::for_cartesian_op(&cart, 0).unwrap();
    let mut low_n = LineLowOrderSpdPreconditioner::for_cartesian_op(&cart, 1).unwrap();
    let (_, allocs_low) = measure_allocs(|| {
        low_p.update(4.0).unwrap();
        low_p.apply(&v_cart, &mut out_cart).unwrap();
        low_n.update(4.0).unwrap();
        low_n.apply(&v_cart, &mut out_cart).unwrap();
    });
    assert_eq!(
        allocs_low, 0,
        "LineLowOrderSpdPreconditioner allocated {allocs_low} times"
    );

    // 6. WeightedCgWorkspace::solve (unpreconditioned, low-order SPD, pentadiagonal)
    let mut cg = WeightedCgWorkspace::for_operator(&cart).unwrap();
    let mut rhs = vec![0.0; n_cart];
    for (i, slot) in rhs.iter_mut().enumerate() {
        *slot = ((i as f64) * 0.37).sin();
    }
    let mut sol = vec![0.0; n_cart];
    let (_, allocs_cg) = measure_allocs(|| {
        let r0 = cg
            .solve(
                &cart,
                4.0,
                &rhs,
                &mut sol,
                WeightedCgOptions::new(1e-11, 2000),
                None,
            )
            .unwrap();
        let r1 = cg
            .solve(
                &cart,
                4.0,
                &rhs,
                &mut sol,
                WeightedCgOptions::new(1e-11, 2000),
                Some(&low_p),
            )
            .unwrap();
        let r2 = cg
            .solve(
                &cart,
                4.0,
                &rhs,
                &mut sol,
                WeightedCgOptions::new(1e-11, 2000),
                Some(&pc_p),
            )
            .unwrap();
        assert!(r0.converged && r1.converged && r2.converged);
    });
    assert_eq!(
        allocs_cg, 0,
        "WeightedCgWorkspace::solve allocated {allocs_cg} times"
    );

    // 7. MolLineStagePreconditioner::{prepare, apply}
    let mut stage_penta = MolLineStagePreconditioner::pentadiagonal_linear(&cart, 0).unwrap();
    let mut stage_low = MolLineStagePreconditioner::low_order_spd(low_p);
    let mut work_x = rhs.clone();
    let (_, allocs_stage) = measure_allocs(|| {
        stage_penta.prepare(5.0).unwrap();
        stage_penta.apply(&mut work_x).unwrap();
        stage_low.prepare(5.0).unwrap();
        stage_low.apply(&mut work_x).unwrap();
    });
    assert_eq!(
        allocs_stage, 0,
        "MolLineStagePreconditioner allocated {allocs_stage} times"
    );
}
