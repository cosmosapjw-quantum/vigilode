//! Standalone native Rust manufactured-solution & ablation driver for DAG node P11
//! (`reaction`: Reaction r=1) of VIGILODE-RC-PRODUCTION-DAG.
//!
//! Strictly exercises ONLY the frozen r=1 `rodas5p_integrators::mol` operators
//! (`GrayScott`, `Brusselator`, `AllenCahn`, `SineGordon`, `CartesianLaplacian`)
//! together with protected `vigilode::Rodas5p` and `rodas5p_integrators::integrate_fixed`.
//! Does NOT import, invoke, or substitute any r=2 (`mol::v2_r2`) operator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use rodas5p_core::DenseMatrix;
use rodas5p_integrators::mol::{
    AllenCahn, Boundary, Brusselator, CartesianGrid, CartesianLaplacian, CertificateRefusal,
    GrayScott, MolOperator, SineGordon, SpatialOrder, certify_weighted_self_adjoint,
};
use rodas5p_integrators::{IntegrationMethod, OdeProblem, integrate_fixed};
use serde_json::{Value, json};
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, Status};

// ---- Counting allocator for zero-alloc hot-loop verification ----

struct CountingAlloc;

static TRACK_ALLOC: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACK_ALLOC.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn measure_allocs<F: FnOnce()>(f: F) -> (usize, usize) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    TRACK_ALLOC.store(true, Ordering::SeqCst);
    f();
    TRACK_ALLOC.store(false, Ordering::SeqCst);
    (
        ALLOC_COUNT.load(Ordering::SeqCst),
        ALLOC_BYTES.load(Ordering::SeqCst),
    )
}

// ---- Exact frozen constants from mol_reaction_contracts.rs ----

const GS: (f64, f64, f64, f64) = (2.0e-3, 1.0e-3, 0.04, 0.06);
const BR: (f64, f64, f64, f64) = (1.0, 3.4, 2.0e-3, 4.0e-3);
const AC: f64 = 1.0e-2;
const SG: f64 = 0.5;

#[derive(Clone, Copy, Debug)]
enum Model {
    GrayScott,
    Brusselator,
    AllenCahn,
    SineGordon,
}

impl Model {
    fn name(self) -> &'static str {
        match self {
            Model::GrayScott => "GrayScott",
            Model::Brusselator => "Brusselator",
            Model::AllenCahn => "AllenCahn",
            Model::SineGordon => "SineGordon",
        }
    }

    fn species(self) -> usize {
        match self {
            Model::AllenCahn => 1,
            _ => 2,
        }
    }

    fn diffusivities(self) -> [f64; 2] {
        match self {
            Model::GrayScott => [GS.0, GS.1],
            Model::Brusselator => [BR.2, BR.3],
            Model::AllenCahn => [AC, 0.0],
            Model::SineGordon => [SG, 0.0],
        }
    }
}

fn build_model(model: Model, grid: CartesianGrid) -> Box<dyn MolOperator> {
    match model {
        Model::GrayScott => Box::new(GrayScott::new(grid, GS.0, GS.1, GS.2, GS.3).unwrap()),
        Model::Brusselator => Box::new(Brusselator::new(grid, BR.0, BR.1, BR.2, BR.3).unwrap()),
        Model::AllenCahn => Box::new(AllenCahn::new(grid, AC).unwrap()),
        Model::SineGordon => Box::new(SineGordon::new(grid, SG).unwrap()),
    }
}

fn build_model_arc(model: Model, grid: CartesianGrid) -> Arc<dyn MolOperator> {
    match model {
        Model::GrayScott => Arc::new(GrayScott::new(grid, GS.0, GS.1, GS.2, GS.3).unwrap()),
        Model::Brusselator => Arc::new(Brusselator::new(grid, BR.0, BR.1, BR.2, BR.3).unwrap()),
        Model::AllenCahn => Arc::new(AllenCahn::new(grid, AC).unwrap()),
        Model::SineGordon => Arc::new(SineGordon::new(grid, SG).unwrap()),
    }
}

fn build_zero_diff(model: Model, grid: CartesianGrid) -> Box<dyn MolOperator> {
    match model {
        Model::GrayScott => Box::new(GrayScott::new(grid, 0.0, 0.0, GS.2, GS.3).unwrap()),
        Model::Brusselator => Box::new(Brusselator::new(grid, BR.0, BR.1, 0.0, 0.0).unwrap()),
        Model::AllenCahn => Box::new(AllenCahn::new(grid, 0.0).unwrap()),
        Model::SineGordon => Box::new(SineGordon::new(grid, 0.0).unwrap()),
    }
}

// ---- Math helpers ----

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
    e.windows(2)
        .map(|w| {
            if w[0] == 0.0 && w[1] == 0.0 {
                0.0
            } else {
                (w[0] / w[1]).log2()
            }
        })
        .collect()
}

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |m, x| m.max(x.abs()))
}

fn max_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .fold(0.0f64, |m, (x, y)| m.max((x - y).abs()))
}

fn l2_weighted_diff(a: &[f64], b: &[f64], w: &[f64]) -> f64 {
    neumaier(
        a.iter()
            .zip(b)
            .zip(w)
            .map(|((x, y), wi)| wi * (x - y) * (x - y)),
    )
    .sqrt()
}

fn apply_op(op: &dyn MolOperator, u: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; u.len()];
    op.apply_into(0.0, u, &mut out).unwrap();
    out
}

fn assemble_op(op: &dyn MolOperator, u: &[f64]) -> Vec<f64> {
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

// ---- Exact 1D factor derivatives (g, g', g'', g'''', g'''''') ----

/// Periodic `exp(sin(k x + phase))` with exact derivatives up to 6th order.
#[derive(Clone, Copy)]
struct AxisJet {
    g: f64,
    g1: f64,
    g2: f64,
    g4: f64,
    g6: f64,
}

fn jet_exp_sin(x: f64, l: f64, phase: f64) -> AxisJet {
    let k = 2.0 * PI / l;
    let k2 = k * k;
    let k4 = k2 * k2;
    let k6 = k4 * k2;
    let (s, c) = (k * x + phase).sin_cos();
    let s2 = s * s;
    let s3 = s2 * s;
    let c2 = c * c;
    let c4 = c2 * c2;
    let c6 = c4 * c2;
    let g = s.exp();
    let p1 = c;
    let p2 = c2 - s;
    let p4 = c4 - 6.0 * s * c2 - 4.0 * c2 + 3.0 * s2 + s;
    let p6 = c6 - 15.0 * s * c4 - 20.0 * c4 + 45.0 * s2 * c2 + 75.0 * s * c2 + 16.0 * c2
        - 15.0 * s3
        - 15.0 * s2
        - s;
    AxisJet {
        g,
        g1: k * p1 * g,
        g2: k2 * p2 * g,
        g4: k4 * p4 * g,
        g6: k6 * p6 * g,
    }
}

/// Pure periodic harmonic `1.2 + 0.5 * sin(2 pi x / L + phase)` (shifted positive).
fn jet_harmonic_periodic(x: f64, l: f64, phase: f64) -> AxisJet {
    let k = 2.0 * PI / l;
    let k2 = k * k;
    let k4 = k2 * k2;
    let k6 = k4 * k2;
    let (s, c) = (k * x + phase).sin_cos();
    AxisJet {
        g: 1.2 + 0.5 * s,
        g1: 0.5 * k * c,
        g2: -0.5 * k2 * s,
        g4: 0.5 * k4 * s,
        g6: -0.5 * k6 * s,
    }
}

/// Even-symmetric NeumannZero `exp(cos(pi x / L))` with g'(0)=g'(L)=0, g'''(0)=g'''(L)=0.
fn jet_neumann_even(x: f64, l: f64) -> AxisJet {
    let k = PI / l;
    let k2 = k * k;
    let k4 = k2 * k2;
    let (s, c) = (k * x).sin_cos();
    let s2 = s * s;
    let s4 = s2 * s2;
    let c2 = c * c;
    let g = c.exp();
    // d/dth exp(cos(th)) = -sin exp(cos), same as exp(sin(th + pi/2)) with sign flips:
    let p1 = -s;
    let p2 = s2 - c;
    let p4 = s4 - 6.0 * c * s2 - 4.0 * s2 + 3.0 * c2 + c;
    AxisJet {
        g,
        g1: k * p1 * g,
        g2: k2 * p2 * g,
        g4: k4 * p4 * g,
        g6: 0.0,
    }
}

/// Asymmetric NeumannZero polynomial on [0, L]: g(xi) = 0.5 + xi^2 (1-xi)^2 (1 + 0.4 xi)
/// satisfies g'(0) = g'(L) = 0, but g'''(0) = -9.6 / L^3 != 0 and g'''(L) = 19.2 / L^3 != 0.
fn jet_neumann_asym_poly(x: f64, l: f64) -> AxisJet {
    // Expand: p(t) = 0.5 + t^2 - 1.6 t^3 + 0.2 t^4 + 0.4 t^5
    let t = x / l;
    let inv_l = 1.0 / l;
    let inv_l2 = inv_l * inv_l;
    let inv_l4 = inv_l2 * inv_l2;
    let t2 = t * t;
    let t3 = t2 * t;
    let t4 = t3 * t;
    let t5 = t4 * t;
    let g = 0.5 + t2 - 1.6 * t3 + 0.2 * t4 + 0.4 * t5;
    let g1 = (2.0 * t - 4.8 * t2 + 0.8 * t3 + 2.0 * t4) * inv_l;
    let g2 = (2.0 - 9.6 * t + 2.4 * t2 + 8.0 * t3) * inv_l2;
    let g4 = (4.8 + 48.0 * t) * inv_l4;
    AxisJet {
        g,
        g1,
        g2,
        g4,
        g6: 0.0,
    }
}

/// Odd-symmetric DirichletZero `sin(pi x / L)`: g(0)=g(L)=0 and g''(0)=g''(L)=0.
fn jet_dirichlet_sym(x: f64, l: f64) -> AxisJet {
    let k = PI / l;
    let k2 = k * k;
    let k4 = k2 * k2;
    let k6 = k4 * k2;
    let (s, c) = (k * x).sin_cos();
    AxisJet {
        g: s,
        g1: k * c,
        g2: -k2 * s,
        g4: k4 * s,
        g6: -k6 * s,
    }
}

/// Asymmetric DirichletZero `sin(pi x / L) * exp(x / L)` (identical to mol_cartesian_contracts.rs):
/// g(0)=g(L)=0, g''(0) = 2 pi / L^2 != 0, g''(L) = -2 pi e / L^2 != 0.
fn jet_dirichlet_asym(x: f64, l: f64) -> AxisJet {
    let k = PI / l;
    let a = 1.0 / l;
    let (s, c) = (k * x).sin_cos();
    let e = (a * x).exp();
    // g = Im(exp((a + i k) x)), so g^(n) = Im((a + i k)^n exp((a + i k) x))
    let (r1, i1) = (a, k);
    let (r2, i2) = (a * a - k * k, 2.0 * a * k);
    let (r4, i4) = (r2 * r2 - i2 * i2, 2.0 * r2 * i2);
    let g = e * s;
    let g1 = e * (r1 * s + i1 * c);
    let g2 = e * (r2 * s + i2 * c);
    let g4 = e * (r4 * s + i4 * c);
    AxisJet {
        g,
        g1,
        g2,
        g4,
        g6: 0.0,
    }
}

#[derive(Clone, Copy, Debug)]
enum AxisFieldKind {
    PeriodicExpSin(f64),
    PeriodicHarmonic(f64),
    NeumannEven,
    NeumannAsymPoly,
    DirichletSym,
    DirichletAsym,
}

fn eval_axis(kind: AxisFieldKind, x: f64, l: f64) -> AxisJet {
    match kind {
        AxisFieldKind::PeriodicExpSin(ph) => jet_exp_sin(x, l, ph),
        AxisFieldKind::PeriodicHarmonic(ph) => jet_harmonic_periodic(x, l, ph),
        AxisFieldKind::NeumannEven => jet_neumann_even(x, l),
        AxisFieldKind::NeumannAsymPoly => jet_neumann_asym_poly(x, l),
        AxisFieldKind::DirichletSym => jet_dirichlet_sym(x, l),
        AxisFieldKind::DirichletAsym => jet_dirichlet_asym(x, l),
    }
}

struct FieldEval {
    u: Vec<f64>,
    lap: Vec<f64>,
    tau2_unit: Vec<f64>, // sum_a (h_a^2 / 12) d_a^4 u (per unit D)
    tau4_unit: Vec<f64>, // sum_a (h_a^4 / 360) d_a^6 u (per unit D)
}

fn eval_product_field(grid: &CartesianGrid, kinds: &[AxisFieldKind]) -> FieldEval {
    let n = grid.count();
    let dims = grid.dims();
    let mut u = vec![0.0; n];
    let mut lap = vec![0.0; n];
    let mut tau2_unit = vec![0.0; n];
    let mut tau4_unit = vec![0.0; n];
    for cell in 0..n {
        let x = grid.centre(cell);
        let mut jets = [AxisJet {
            g: 1.0,
            g1: 0.0,
            g2: 0.0,
            g4: 0.0,
            g6: 0.0,
        }; 3];
        for a in 0..dims {
            jets[a] = eval_axis(kinds[a], x[a], grid.lengths()[a]);
        }
        let mut prod = 1.0;
        for a in 0..dims {
            prod *= jets[a].g;
        }
        u[cell] = prod;
        let mut lsum = 0.0;
        let mut t2sum = 0.0;
        let mut t4sum = 0.0;
        for a in 0..dims {
            let mut others = 1.0;
            for b in 0..dims {
                if b != a {
                    others *= jets[b].g;
                }
            }
            let h = grid.spacing()[a];
            let h2 = h * h;
            let h4 = h2 * h2;
            lsum += jets[a].g2 * others;
            t2sum += (h2 / 12.0) * jets[a].g4 * others;
            t4sum += (h4 / 360.0) * jets[a].g6 * others;
        }
        lap[cell] = lsum;
        tau2_unit[cell] = t2sum;
        tau4_unit[cell] = t4sum;
    }
    FieldEval {
        u,
        lap,
        tau2_unit,
        tau4_unit,
    }
}

/// Evaluate reaction term R(y) directly (pointwise exact).
fn exact_reaction(model: Model, y: &[f64]) -> Vec<f64> {
    let mut r = vec![0.0; y.len()];
    match model {
        Model::GrayScott => {
            let n = y.len() / 2;
            for i in 0..n {
                let (u, v) = (y[2 * i], y[2 * i + 1]);
                r[2 * i] = -u * v * v + GS.2 * (1.0 - u);
                r[2 * i + 1] = u * v * v - (GS.2 + GS.3) * v;
            }
        }
        Model::Brusselator => {
            let n = y.len() / 2;
            for i in 0..n {
                let (u, v) = (y[2 * i], y[2 * i + 1]);
                r[2 * i] = BR.0 + u * u * v - (BR.1 + 1.0) * u;
                r[2 * i + 1] = BR.1 * u - u * u * v;
            }
        }
        Model::AllenCahn => {
            for (i, &u) in y.iter().enumerate() {
                r[i] = u - u * u * u;
            }
        }
        Model::SineGordon => {
            let n = y.len() / 2;
            for i in 0..n {
                let (phi, psi) = (y[2 * i], y[2 * i + 1]);
                r[2 * i] = psi;
                r[2 * i + 1] = -phi.sin();
            }
        }
    }
    r
}

struct ManufacturedState {
    y: Vec<f64>,
    f_exact: Vec<f64>,
    diff_exact: Vec<f64>,
    react_exact: Vec<f64>,
    tau2_exact: Vec<f64>,
    tau4_exact: Vec<f64>,
}

fn build_manufactured(
    model: Model,
    grid: &CartesianGrid,
    kinds_a: &[AxisFieldKind],
    kinds_b: &[AxisFieldKind],
    ac_offset: f64,
) -> ManufacturedState {
    let fa = eval_product_field(grid, kinds_a);
    let fb = eval_product_field(grid, kinds_b);
    let n = grid.count();
    match model {
        Model::GrayScott | Model::Brusselator | Model::SineGordon => {
            let mut y = vec![0.0; 2 * n];
            let mut diff_exact = vec![0.0; 2 * n];
            let mut tau2_exact = vec![0.0; 2 * n];
            let mut tau4_exact = vec![0.0; 2 * n];
            let [d0, d1] = model.diffusivities();
            for i in 0..n {
                let (u, v) = (0.3 * fa.u[i], 0.2 * fb.u[i]);
                let (lu, lv) = (0.3 * fa.lap[i], 0.2 * fb.lap[i]);
                y[2 * i] = u;
                y[2 * i + 1] = v;
                match model {
                    Model::GrayScott | Model::Brusselator => {
                        diff_exact[2 * i] = d0 * lu;
                        diff_exact[2 * i + 1] = d1 * lv;
                        tau2_exact[2 * i] = d0 * 0.3 * fa.tau2_unit[i];
                        tau2_exact[2 * i + 1] = d1 * 0.2 * fb.tau2_unit[i];
                        tau4_exact[2 * i] = d0 * 0.3 * fa.tau4_unit[i];
                        tau4_exact[2 * i + 1] = d1 * 0.2 * fb.tau4_unit[i];
                    }
                    Model::SineGordon => {
                        diff_exact[2 * i] = 0.0;
                        diff_exact[2 * i + 1] = SG * lu;
                        tau2_exact[2 * i] = 0.0;
                        tau2_exact[2 * i + 1] = SG * 0.3 * fa.tau2_unit[i];
                        tau4_exact[2 * i] = 0.0;
                        tau4_exact[2 * i + 1] = SG * 0.3 * fa.tau4_unit[i];
                    }
                    Model::AllenCahn => unreachable!(),
                }
            }
            let react_exact = exact_reaction(model, &y);
            let f_exact: Vec<f64> = diff_exact
                .iter()
                .zip(&react_exact)
                .map(|(d, r)| d + r)
                .collect();
            ManufacturedState {
                y,
                f_exact,
                diff_exact,
                react_exact,
                tau2_exact,
                tau4_exact,
            }
        }
        Model::AllenCahn => {
            let y: Vec<f64> = fa.u.iter().map(|x| 0.5 * x + ac_offset).collect();
            let diff_exact: Vec<f64> = fa.lap.iter().map(|l| AC * 0.5 * l).collect();
            let tau2_exact: Vec<f64> = fa.tau2_unit.iter().map(|t| AC * 0.5 * t).collect();
            let tau4_exact: Vec<f64> = fa.tau4_unit.iter().map(|t| AC * 0.5 * t).collect();
            let react_exact = exact_reaction(model, &y);
            let f_exact: Vec<f64> = diff_exact
                .iter()
                .zip(&react_exact)
                .map(|(d, r)| d + r)
                .collect();
            ManufacturedState {
                y,
                f_exact,
                diff_exact,
                react_exact,
                tau2_exact,
                tau4_exact,
            }
        }
    }
}

fn is_boundary_cell(grid: &CartesianGrid, cell: usize) -> bool {
    let c = grid.coordinates(cell);
    for a in 0..grid.dims() {
        if grid.boundaries()[a] != Boundary::Periodic && (c[a] == 0 || c[a] + 1 == grid.cells()[a])
        {
            return true;
        }
    }
    false
}

fn is_dirichlet_boundary_cell(grid: &CartesianGrid, cell: usize) -> bool {
    let c = grid.coordinates(cell);
    for a in 0..grid.dims() {
        if grid.boundaries()[a] == Boundary::DirichletZero
            && (c[a] == 0 || c[a] + 1 == grid.cells()[a])
        {
            return true;
        }
    }
    false
}

// ---- Section 1: Exact frozen c7 + c4/c5/c6 + constructor replay ----

fn run_frozen_replay() -> Value {
    // 1a. Exact c7 cases matching mol_reaction_contracts.rs + extended N=256 ladder
    let mut frozen_c7_rows = Vec::new();
    let mut frozen_c7_pass = true;
    let mut frozen_cases: Vec<(Model, usize, Vec<usize>)> = [
        Model::GrayScott,
        Model::Brusselator,
        Model::AllenCahn,
        Model::SineGordon,
    ]
    .into_iter()
    .map(|m| (m, 2usize, vec![16usize, 32, 64, 128]))
    .collect();
    frozen_cases.push((Model::GrayScott, 3, vec![8, 16, 32]));

    for (model, dims, ladder) in frozen_cases {
        let mut errors = Vec::new();
        for &m in &ladder {
            let cells = vec![m; dims];
            let lengths = [1.0, 2.0, 0.5][..dims].to_vec();
            let grid =
                CartesianGrid::new(&cells, &lengths, &[Boundary::Periodic; 3][..dims]).unwrap();
            let op = build_model(model, grid.clone());
            assert_eq!(op.structure().order(), SpatialOrder::Second);
            let ka = vec![AxisFieldKind::PeriodicExpSin(0.0); dims];
            let kb = vec![AxisFieldKind::PeriodicExpSin(1.0); dims];
            let ms = build_manufactured(model, &grid, &ka, &kb, -0.6);
            let fh = apply_op(op.as_ref(), &ms.y);
            errors.push(max_diff(&fh, &ms.f_exact) / max_abs(&ms.f_exact));
        }
        let o = orders(&errors);
        let ok = o.iter().all(|&x| x >= 1.9);
        frozen_c7_pass &= ok;
        frozen_c7_rows.push(json!({
            "model": model.name(),
            "dims": dims,
            "ladder": ladder,
            "errors": errors,
            "orders": o,
            "pass": ok,
        }));
    }

    // 1b. Extended periodic ladder N in {16, 32, 64, 128, 256} (1D & 2D) + 3D GrayScott {8,16,32,64}
    let mut extended_rows = Vec::new();
    for dims in [1usize, 2usize] {
        for model in [
            Model::GrayScott,
            Model::Brusselator,
            Model::AllenCahn,
            Model::SineGordon,
        ] {
            let ladder = vec![16usize, 32, 64, 128, 256];
            let mut rel_errors = Vec::new();
            let mut abs_errors = Vec::new();
            let mut l2_errors = Vec::new();
            let mut rem_h2 = Vec::new();
            let mut rem_h4 = Vec::new();
            let mut f_exact_norms = Vec::new();
            let mut tau2_norms = Vec::new();
            for &m in &ladder {
                let cells = vec![m; dims];
                let lengths = [1.0, 2.0, 0.5][..dims].to_vec();
                let grid =
                    CartesianGrid::new(&cells, &lengths, &[Boundary::Periodic; 3][..dims]).unwrap();
                let op = build_model(model, grid.clone());
                let ka = vec![AxisFieldKind::PeriodicExpSin(0.0); dims];
                let kb = vec![AxisFieldKind::PeriodicExpSin(1.0); dims];
                let ms = build_manufactured(model, &grid, &ka, &kb, -0.6);
                let fh = apply_op(op.as_ref(), &ms.y);
                let err_vec: Vec<f64> = fh.iter().zip(&ms.f_exact).map(|(a, b)| a - b).collect();
                let f_norm = max_abs(&ms.f_exact);
                let abs_e = max_abs(&err_vec);
                let l2_e = l2_weighted_diff(&fh, &ms.f_exact, op.structure().weights());
                let r2: Vec<f64> = err_vec
                    .iter()
                    .zip(&ms.tau2_exact)
                    .map(|(e, t2)| e - t2)
                    .collect();
                let r4: Vec<f64> = r2
                    .iter()
                    .zip(&ms.tau4_exact)
                    .map(|(e, t4)| e - t4)
                    .collect();
                abs_errors.push(abs_e);
                rel_errors.push(abs_e / f_norm);
                l2_errors.push(l2_e);
                rem_h2.push(max_abs(&r2));
                rem_h4.push(max_abs(&r4));
                f_exact_norms.push(f_norm);
                tau2_norms.push(max_abs(&ms.tau2_exact));
            }
            extended_rows.push(json!({
                "model": model.name(),
                "dims": dims,
                "ladder": ladder,
                "rel_errors": rel_errors,
                "rel_orders": orders(&rel_errors),
                "abs_errors": abs_errors,
                "abs_orders": orders(&abs_errors),
                "l2_errors": l2_errors,
                "l2_orders": orders(&l2_errors),
                "rem_after_tau2": rem_h2,
                "rem_after_tau2_orders": orders(&rem_h2),
                "rem_after_tau4": rem_h4,
                "rem_after_tau4_orders": orders(&rem_h4),
                "f_exact_inf_norms": f_exact_norms,
                "tau2_inf_norms": tau2_norms,
            }));
        }
    }
    // 3D GrayScott extended to N=64
    {
        let ladder = vec![8usize, 16, 32, 64];
        let mut rel_errors = Vec::new();
        let mut abs_errors = Vec::new();
        let mut rem_h2 = Vec::new();
        for &m in &ladder {
            let grid =
                CartesianGrid::new(&[m, m, m], &[1.0, 2.0, 0.5], &[Boundary::Periodic; 3]).unwrap();
            let op = build_model(Model::GrayScott, grid.clone());
            let ka = [AxisFieldKind::PeriodicExpSin(0.0); 3];
            let kb = [AxisFieldKind::PeriodicExpSin(1.0); 3];
            let ms = build_manufactured(Model::GrayScott, &grid, &ka, &kb, -0.6);
            let fh = apply_op(op.as_ref(), &ms.y);
            let err_vec: Vec<f64> = fh.iter().zip(&ms.f_exact).map(|(a, b)| a - b).collect();
            let r2: Vec<f64> = err_vec
                .iter()
                .zip(&ms.tau2_exact)
                .map(|(e, t2)| e - t2)
                .collect();
            let abs_e = max_abs(&err_vec);
            abs_errors.push(abs_e);
            rel_errors.push(abs_e / max_abs(&ms.f_exact));
            rem_h2.push(max_abs(&r2));
        }
        extended_rows.push(json!({
            "model": "GrayScott",
            "dims": 3,
            "ladder": ladder,
            "rel_errors": rel_errors,
            "rel_orders": orders(&rel_errors),
            "abs_errors": abs_errors,
            "abs_orders": orders(&abs_errors),
            "rem_after_tau2": rem_h2,
            "rem_after_tau2_orders": orders(&rem_h2),
        }));
    }

    // 1c. Exact c4_c5_c6 replay (16 rows)
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    let mut c456_rows = Vec::new();
    let mut c456_ok = true;
    for (cells, bc) in [
        (vec![12usize, 10], vec![P, P]),
        (vec![12, 10], vec![N, D]),
        (vec![20], vec![N]),
        (vec![6, 5, 4], vec![P, N, D]),
    ] {
        let dims = cells.len();
        let grid = CartesianGrid::new(&cells, &vec![1.0; dims], &bc).unwrap();
        for model in [
            Model::GrayScott,
            Model::Brusselator,
            Model::AllenCahn,
            Model::SineGordon,
        ] {
            let op = build_model(model, grid.clone());
            let s = op.structure();
            let n = op.dimension();
            let mut seed = 31 + n as u64;
            let u: Vec<f64> = (0..n).map(|_| 0.2 + lcg(&mut seed)).collect();
            let v: Vec<f64> = (0..n).map(|_| lcg(&mut seed) - 0.5).collect();
            let mut jvp = vec![0.0; n];
            op.jvp_into(0.0, &u, &v, &mut jvp).unwrap();
            let values = assemble_op(op.as_ref(), &u);
            let (jv, abs) = csc_products(op.as_ref(), &values, &v);
            let scale = max_abs(&abs);
            let csc = max_diff(&jv, &jvp) / scale;
            let delta = 1e-6 * max_abs(&u).max(1.0) / max_abs(&v);
            let up: Vec<f64> = u.iter().zip(&v).map(|(a, b)| a + delta * b).collect();
            let um: Vec<f64> = u.iter().zip(&v).map(|(a, b)| a - delta * b).collect();
            let (fp, fm) = (apply_op(op.as_ref(), &up), apply_op(op.as_ref(), &um));
            let fd = fp.iter().zip(&fm).zip(&jvp).fold(0.0f64, |m, ((a, b), c)| {
                m.max(((a - b) / (2.0 * delta) - c).abs())
            }) / scale;
            let p = s.pattern();
            let (lower, upper) = s.bandwidth();
            let mut outside = 0.0f64;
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
            let inside = (0..n).all(|c| {
                (p.col_ptr()[c]..p.col_ptr()[c + 1]).all(|k| {
                    let r = p.row_idx()[k];
                    r <= c + lower && c <= r + upper
                })
            });
            let weights_ok = s.weights().len() == n
                && s.weights()
                    .iter()
                    .all(|w| *w == grid.cell_volume() && *w > 0.0);
            let certificate = certify_weighted_self_adjoint(op.as_ref());
            let row_ok = csc <= 1e-12
                && fd <= 1e-6
                && outside == 0.0
                && inside
                && weights_ok
                && s.stencil_radius() == 1
                && !s.is_linear()
                && !s.is_conservative()
                && certificate == Err(CertificateRefusal::Nonlinear)
                && s.lines().len() == dims;
            c456_ok &= row_ok;
            c456_rows.push(json!({
                "model": model.name(),
                "cells": cells,
                "boundaries": bc.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>(),
                "n": n,
                "csc_relative_defect": csc,
                "fd_relative_defect": fd,
                "outside": outside,
                "inside": inside,
                "weights_ok": weights_ok,
                "certificate": format!("{certificate:?}"),
                "pass": row_ok,
            }));
        }
    }

    // 1d. Constructor refusal checks
    let g8 = CartesianGrid::new(&[8, 8], &[1.0, 1.0], &[Boundary::Periodic; 2]).unwrap();
    let ctor_ok = GrayScott::new(g8.clone(), -1.0, 1.0, 0.04, 0.06).is_err()
        && GrayScott::new(g8.clone(), 1.0, 1.0, f64::NAN, 0.06).is_err()
        && Brusselator::new(g8.clone(), f64::INFINITY, 3.4, 1.0, 1.0).is_err()
        && AllenCahn::new(g8.clone(), -0.1).is_err()
        && SineGordon::new(g8, f64::NAN).is_err();

    json!({
        "frozen_c7": {
            "rule": "every consecutive order >= 1.9",
            "pass": frozen_c7_pass,
            "rows": frozen_c7_rows,
        },
        "extended_periodic_taylor": extended_rows,
        "c4_c5_c6": {
            "pass": c456_ok,
            "row_count": c456_rows.len(),
            "rows": c456_rows,
        },
        "constructor_refusals_pass": ctor_ok,
    })
}

// ---- Section 2: Ablation 1 — Pure Diffusion vs Reaction vs Boundary Source ----

fn run_ablation_1_diffusion_reaction_boundary() -> Value {
    let ladder = [16usize, 32, 64, 128, 256];

    // 2a. Exact decomposition check: F_h(u) == D * L_h(u) + R(u) AND F_h(D=0, u) == R(u)
    let mut decomp_rows = Vec::new();
    for bc in [
        Boundary::Periodic,
        Boundary::NeumannZero,
        Boundary::DirichletZero,
    ] {
        let grid = CartesianGrid::new(&[64], &[1.0], &[bc]).unwrap();
        let (ka, kb, ac_off) = match bc {
            Boundary::Periodic => (
                [AxisFieldKind::PeriodicExpSin(0.0)],
                [AxisFieldKind::PeriodicExpSin(1.0)],
                -0.6,
            ),
            Boundary::NeumannZero => (
                [AxisFieldKind::NeumannEven],
                [AxisFieldKind::NeumannEven],
                -0.6,
            ),
            Boundary::DirichletZero => (
                [AxisFieldKind::DirichletAsym],
                [AxisFieldKind::DirichletAsym],
                0.0,
            ),
        };
        for model in [
            Model::GrayScott,
            Model::Brusselator,
            Model::AllenCahn,
            Model::SineGordon,
        ] {
            let ms = build_manufactured(model, &grid, &ka, &kb, ac_off);
            let op = build_model(model, grid.clone());
            let op0 = build_zero_diff(model, grid.clone());
            let fh = apply_op(op.as_ref(), &ms.y);
            let f0 = apply_op(op0.as_ref(), &ms.y);
            let react_isolation_err = max_diff(&f0, &ms.react_exact);

            // Pure diffusion operator via CartesianLaplacian
            let [d0, d1] = model.diffusivities();
            let lap0 = CartesianLaplacian::new(grid.clone(), &[d0]).unwrap();
            let lap1 = CartesianLaplacian::new(grid.clone(), &[d1]).unwrap();
            let mut pure_diff = vec![0.0; ms.y.len()];
            match model {
                Model::AllenCahn => {
                    lap0.apply_into(0.0, &ms.y, &mut pure_diff).unwrap();
                }
                Model::GrayScott | Model::Brusselator => {
                    let u_s: Vec<f64> = (0..grid.count()).map(|i| ms.y[2 * i]).collect();
                    let v_s: Vec<f64> = (0..grid.count()).map(|i| ms.y[2 * i + 1]).collect();
                    let lu = apply_op(&lap0, &u_s);
                    let lv = apply_op(&lap1, &v_s);
                    for i in 0..grid.count() {
                        pure_diff[2 * i] = lu[i];
                        pure_diff[2 * i + 1] = lv[i];
                    }
                }
                Model::SineGordon => {
                    let phi: Vec<f64> = (0..grid.count()).map(|i| ms.y[2 * i]).collect();
                    let lphi = apply_op(&lap0, &phi);
                    for i in 0..grid.count() {
                        pure_diff[2 * i] = 0.0;
                        pure_diff[2 * i + 1] = lphi[i];
                    }
                }
            }
            let diff_plus_react: Vec<f64> = pure_diff
                .iter()
                .zip(&ms.react_exact)
                .map(|(d, r)| d + r)
                .collect();
            let split_identity_defect = max_diff(&fh, &diff_plus_react);
            let rhs_err = max_diff(&fh, &ms.f_exact);
            let pure_diff_err = max_diff(&pure_diff, &ms.diff_exact);
            let err_equality_defect = (rhs_err - pure_diff_err).abs();

            decomp_rows.push(json!({
                "model": model.name(),
                "boundary": format!("{bc:?}"),
                "n_cells": 64,
                "react_isolation_err_d0": react_isolation_err,
                "split_identity_defect": split_identity_defect,
                "rhs_max_err": rhs_err,
                "pure_diffusion_max_err": pure_diff_err,
                "rhs_vs_pure_diff_err_gap": err_equality_defect,
            }));
        }
    }

    // 2b. 1D Boundary-case ladder across N in {16, 32, 64, 128, 256}:
    //     Periodic (ExpSin + Harmonic), NeumannZero (Even + AsymPoly), DirichletZero (Sym + Asym)
    let bc_scenarios: Vec<(&str, Boundary, AxisFieldKind, AxisFieldKind, f64, &str)> = vec![
        (
            "periodic_exp_sin_c7",
            Boundary::Periodic,
            AxisFieldKind::PeriodicExpSin(0.0),
            AxisFieldKind::PeriodicExpSin(1.0),
            -0.6,
            "c7 frozen field on Periodic: O(h^2) asymptotically; coarse pre-asymptotic dip on phase=0",
        ),
        (
            "periodic_harmonic_single_mode",
            Boundary::Periodic,
            AxisFieldKind::PeriodicHarmonic(0.0),
            AxisFieldKind::PeriodicHarmonic(1.0),
            -0.6,
            "Single-mode periodic harmonic: clean >1.99 order from N=16",
        ),
        (
            "neumann_even_exp_cos",
            Boundary::NeumannZero,
            AxisFieldKind::NeumannEven,
            AxisFieldKind::NeumannEven,
            -0.6,
            "Normal passing NeumannZero (u'=u'''=0 at boundary): O(h^2) globally and on boundary",
        ),
        (
            "neumann_asym_nonzero_u3",
            Boundary::NeumannZero,
            AxisFieldKind::NeumannAsymPoly,
            AxisFieldKind::NeumannAsymPoly,
            -0.6,
            "Asymmetric NeumannZero (u'=0, u'''!=0 at boundary): O(h) boundary defect (h/24)*D*u''', O(h^2) interior",
        ),
        (
            "dirichlet_sym_sin",
            Boundary::DirichletZero,
            AxisFieldKind::DirichletSym,
            AxisFieldKind::DirichletSym,
            0.0,
            "Odd-symmetric DirichletZero (u=u''=0 at boundary): ghost u_{-1}=-u_0 exact to O(h^4), O(h^2) globally",
        ),
        (
            "dirichlet_asym_sin_exp",
            Boundary::DirichletZero,
            AxisFieldKind::DirichletAsym,
            AxisFieldKind::DirichletAsym,
            0.0,
            "Failing DirichletZero (u=0, u''!=0 at boundary): O(1) pointwise defect -(1/4)*D*u'' at boundary cells, O(h^2) interior",
        ),
    ];

    let mut boundary_1d_rows = Vec::new();
    for &(case_id, bc, ka, kb, ac_off, note) in &bc_scenarios {
        for model in [
            Model::GrayScott,
            Model::Brusselator,
            Model::AllenCahn,
            Model::SineGordon,
        ] {
            let mut global_abs = Vec::new();
            let mut global_rel = Vec::new();
            let mut interior_abs = Vec::new();
            let mut boundary_abs = Vec::new();
            let mut corrected_abs = Vec::new();
            let mut bdry_left_ratio = Vec::new();
            let mut bdry_right_ratio = Vec::new();
            let mut l2_err = Vec::new();

            // Exact theoretical Dirichlet O(1) boundary defect -(1/4) D u''(0) and -(1/4) D u''(1)
            let j0 = eval_axis(ka, 0.0, 1.0);
            let j1 = eval_axis(ka, 1.0, 1.0);
            let jb0 = eval_axis(kb, 0.0, 1.0);
            let jb1 = eval_axis(kb, 1.0, 1.0);

            for &m in &ladder {
                let grid = CartesianGrid::new(&[m], &[1.0], &[bc]).unwrap();
                let op = build_model(model, grid.clone());
                let ms = build_manufactured(model, &grid, &[ka], &[kb], ac_off);
                let fh = apply_op(op.as_ref(), &ms.y);
                let sp = model.species();

                let mut g_max = 0.0f64;
                let mut i_max = 0.0f64;
                let mut b_max = 0.0f64;
                let mut corr_max = 0.0f64;

                let [d0, d1] = model.diffusivities();
                for cell in 0..m {
                    let bdry = is_boundary_cell(&grid, cell);
                    for s in 0..sp {
                        let idx = s + sp * cell;
                        let e = fh[idx] - ms.f_exact[idx];
                        let ae = e.abs();
                        g_max = g_max.max(ae);
                        if bdry {
                            b_max = b_max.max(ae);
                        } else {
                            i_max = i_max.max(ae);
                        }
                        // Diagnostic boundary-source correction for DirichletZero: add +(1/4)*D*u''_bdry
                        let mut corr = 0.0;
                        if bc == Boundary::DirichletZero && (cell == 0 || cell + 1 == m) {
                            let (ja_end, jb_end) = if cell == 0 { (j0, jb0) } else { (j1, jb1) };
                            corr = match (model, s) {
                                (Model::GrayScott | Model::Brusselator, 0) => {
                                    0.25 * d0 * 0.3 * ja_end.g2
                                }
                                (Model::GrayScott | Model::Brusselator, 1) => {
                                    0.25 * d1 * 0.2 * jb_end.g2
                                }
                                (Model::AllenCahn, 0) => 0.25 * AC * 0.5 * ja_end.g2,
                                (Model::SineGordon, 1) => 0.25 * SG * 0.3 * ja_end.g2,
                                _ => 0.0,
                            };
                        }
                        corr_max = corr_max.max((e + corr).abs());
                    }
                }

                // Track signed boundary ratio for primary diffused species on asymmetric Dirichlet
                if matches!(ka, AxisFieldKind::DirichletAsym) {
                    let (idx_l, idx_r, theo_l, theo_r) = match model {
                        Model::GrayScott | Model::Brusselator => (
                            0,
                            2 * (m - 1),
                            -0.25 * d0 * 0.3 * j0.g2,
                            -0.25 * d0 * 0.3 * j1.g2,
                        ),
                        Model::AllenCahn => {
                            (0, m - 1, -0.25 * AC * 0.5 * j0.g2, -0.25 * AC * 0.5 * j1.g2)
                        }
                        Model::SineGordon => (
                            1,
                            2 * (m - 1) + 1,
                            -0.25 * SG * 0.3 * j0.g2,
                            -0.25 * SG * 0.3 * j1.g2,
                        ),
                    };
                    bdry_left_ratio.push((fh[idx_l] - ms.f_exact[idx_l]) / theo_l);
                    bdry_right_ratio.push((fh[idx_r] - ms.f_exact[idx_r]) / theo_r);
                }

                global_abs.push(g_max);
                global_rel.push(g_max / max_abs(&ms.f_exact));
                interior_abs.push(i_max);
                boundary_abs.push(b_max);
                corrected_abs.push(corr_max);
                l2_err.push(l2_weighted_diff(&fh, &ms.f_exact, op.structure().weights()));
            }

            let mut row = json!({
                "case_id": case_id,
                "model": model.name(),
                "boundary": format!("{bc:?}"),
                "ladder": ladder,
                "global_abs_errors": global_abs,
                "global_abs_orders": orders(&global_abs),
                "global_rel_errors": global_rel,
                "global_rel_orders": orders(&global_rel),
                "interior_abs_errors": interior_abs,
                "interior_abs_orders": orders(&interior_abs),
                "boundary_abs_errors": boundary_abs,
                "boundary_abs_orders": orders(&boundary_abs),
                "l2_errors": l2_err,
                "l2_orders": orders(&l2_err),
                "note": note,
            });
            if matches!(ka, AxisFieldKind::DirichletAsym) {
                row["boundary_corrected_abs_errors"] = json!(corrected_abs);
                row["boundary_corrected_abs_orders"] = json!(orders(&corrected_abs));
                row["boundary_left_ratio_to_minus_quarter_d_u2"] = json!(bdry_left_ratio);
                row["boundary_right_ratio_to_minus_quarter_d_u2"] = json!(bdry_right_ratio);
            }
            boundary_1d_rows.push(row);
        }
    }

    // 2c. 2D Mixed [NeumannZero, DirichletZero] vs [Periodic, Periodic] & [NeumannZero, NeumannZero]
    let mut mixed_2d_rows = Vec::new();
    let mixed_cases: Vec<(&str, [Boundary; 2], [AxisFieldKind; 2], [AxisFieldKind; 2], f64)> = vec![
        (
            "2d_neumann_neumann_passing",
            [Boundary::NeumannZero, Boundary::NeumannZero],
            [AxisFieldKind::NeumannEven, AxisFieldKind::NeumannEven],
            [AxisFieldKind::NeumannEven, AxisFieldKind::NeumannEven],
            -0.6,
        ),
        (
            "2d_mixed_neumann_dirichlet_asym_failing",
            [Boundary::NeumannZero, Boundary::DirichletZero],
            [AxisFieldKind::NeumannEven, AxisFieldKind::DirichletAsym],
            [AxisFieldKind::NeumannEven, AxisFieldKind::DirichletAsym],
            0.0,
        ),
        (
            "2d_dirichlet_dirichlet_asym_failing",
            [Boundary::DirichletZero, Boundary::DirichletZero],
            [AxisFieldKind::DirichletAsym, AxisFieldKind::DirichletAsym],
            [AxisFieldKind::DirichletAsym, AxisFieldKind::DirichletAsym],
            0.0,
        ),
    ];
    for &(case_id, bcs, ka, kb, ac_off) in &mixed_cases {
        for model in [
            Model::GrayScott,
            Model::Brusselator,
            Model::AllenCahn,
            Model::SineGordon,
        ] {
            let mut global_abs = Vec::new();
            let mut global_rel = Vec::new();
            let mut interior_abs = Vec::new();
            let mut dirichlet_face_abs = Vec::new();
            let mut l2_err = Vec::new();
            for &m in &ladder {
                let grid = CartesianGrid::new(&[m, m], &[1.0, 2.0], &bcs).unwrap();
                let op = build_model(model, grid.clone());
                let ms = build_manufactured(model, &grid, &ka, &kb, ac_off);
                let fh = apply_op(op.as_ref(), &ms.y);
                let sp = model.species();
                let mut g_max = 0.0f64;
                let mut i_max = 0.0f64;
                let mut d_max = 0.0f64;
                for cell in 0..grid.count() {
                    let on_d = is_dirichlet_boundary_cell(&grid, cell);
                    for s in 0..sp {
                        let idx = s + sp * cell;
                        let ae = (fh[idx] - ms.f_exact[idx]).abs();
                        g_max = g_max.max(ae);
                        if on_d {
                            d_max = d_max.max(ae);
                        } else {
                            i_max = i_max.max(ae);
                        }
                    }
                }
                global_abs.push(g_max);
                global_rel.push(g_max / max_abs(&ms.f_exact));
                interior_abs.push(i_max);
                dirichlet_face_abs.push(d_max);
                l2_err.push(l2_weighted_diff(&fh, &ms.f_exact, op.structure().weights()));
            }
            mixed_2d_rows.push(json!({
                "case_id": case_id,
                "model": model.name(),
                "boundaries": [format!("{:?}", bcs[0]), format!("{:?}", bcs[1])],
                "ladder": ladder,
                "global_abs_errors": global_abs,
                "global_abs_orders": orders(&global_abs),
                "global_rel_errors": global_rel,
                "global_rel_orders": orders(&global_rel),
                "non_dirichlet_cells_abs_errors": interior_abs,
                "non_dirichlet_cells_abs_orders": orders(&interior_abs),
                "dirichlet_face_abs_errors": dirichlet_face_abs,
                "l2_errors": l2_err,
                "l2_orders": orders(&l2_err),
            }));
        }
    }

    // 2d. Intrinsic boundary-kinetics incompatibility check on DirichletZero:
    // For GrayScott (R_u(0,0) = F = 0.04) and Brusselator (R_u(0,0) = A = 1.0),
    // any smooth DirichletZero steady profile satisfies D_u u''(0) = -R_u(0,0),
    // e.g. u(x) = (R_u(0,0)/(2 D_u)) * x * (1 - x) has exact u(0)=u(1)=0, u'' = -R_u(0,0)/D_u,
    // so D_u u'' + R_u(0,0) = 0 at boundary, yet frozen r=1 ghost gives defect +(1/4)*R_u(0,0)!
    let mut kinetic_bdry_incompat = Vec::new();
    for (name, du, r0) in [("GrayScott_u", GS.0, GS.2), ("Brusselator_u", BR.2, BR.0)] {
        let mut bdry_defects = Vec::new();
        let expected_limit = 0.25 * r0;
        for &m in &ladder {
            let grid = CartesianGrid::new(&[m], &[1.0], &[Boundary::DirichletZero]).unwrap();
            let lap = CartesianLaplacian::new(grid.clone(), &[du]).unwrap();
            let u: Vec<f64> = (0..m)
                .map(|i| {
                    let x = grid.centre(i)[0];
                    (r0 / (2.0 * du)) * x * (1.0 - x)
                })
                .collect();
            let lu = apply_op(&lap, &u);
            // Exact D_u u''(x) == -r0 everywhere
            let defect_cell0 = (lu[0] - (-r0)).abs();
            bdry_defects.push(defect_cell0);
        }
        kinetic_bdry_incompat.push(json!({
            "species": name,
            "diffusivity": du,
            "boundary_reaction_r_at_zero": r0,
            "theoretical_r1_ghost_defect_quarter_r0": expected_limit,
            "ladder": ladder,
            "observed_cell0_defects": bdry_defects,
            "ratio_to_quarter_r0": bdry_defects.iter().map(|d| d / expected_limit).collect::<Vec<_>>(),
        }));
    }

    json!({
        "pure_diffusion_vs_reaction_decomposition": decomp_rows,
        "boundary_ablation_1d": boundary_1d_rows,
        "boundary_ablation_2d_mixed": mixed_2d_rows,
        "dirichlet_nonzero_kinetics_incompatibility": kinetic_bdry_incompat,
    })
}

// ---- Section 3: Ablation 2 — Mass-Balance & Conservation Checks ----

fn run_ablation_2_mass_balance() -> Value {
    let ladder = [16usize, 32, 64, 128, 256];

    // 3a. Static discrete mass-balance & Dirichlet boundary flux accuracy
    let mut static_rows = Vec::new();
    for (bc_label, bc, kind_a, kind_b, ac_off) in [
        (
            "Periodic_ExpSin",
            Boundary::Periodic,
            AxisFieldKind::PeriodicExpSin(0.0),
            AxisFieldKind::PeriodicExpSin(1.0),
            -0.6,
        ),
        (
            "NeumannZero_Even",
            Boundary::NeumannZero,
            AxisFieldKind::NeumannEven,
            AxisFieldKind::NeumannEven,
            -0.6,
        ),
        (
            "DirichletZero_Sym",
            Boundary::DirichletZero,
            AxisFieldKind::DirichletSym,
            AxisFieldKind::DirichletSym,
            0.0,
        ),
        (
            "DirichletZero_Asym",
            Boundary::DirichletZero,
            AxisFieldKind::DirichletAsym,
            AxisFieldKind::DirichletAsym,
            0.0,
        ),
    ] {
        for model in [
            Model::GrayScott,
            Model::Brusselator,
            Model::AllenCahn,
            Model::SineGordon,
        ] {
            let mut diff_int_defects = Vec::new();
            let mut flux_vs_exact_errs = Vec::new();
            let [d0, d1] = model.diffusivities();
            let ja0 = eval_axis(kind_a, 0.0, 1.0);
            let ja1 = eval_axis(kind_a, 1.0, 1.0);
            let jb0 = eval_axis(kind_b, 0.0, 1.0);
            let jb1 = eval_axis(kind_b, 1.0, 1.0);
            let exact_flux_sp0 = match model {
                Model::GrayScott | Model::Brusselator => d0 * 0.3 * (ja1.g1 - ja0.g1),
                Model::AllenCahn => AC * 0.5 * (ja1.g1 - ja0.g1),
                Model::SineGordon => 0.0,
            };
            let exact_flux_sp1 = match model {
                Model::GrayScott | Model::Brusselator => d1 * 0.2 * (jb1.g1 - jb0.g1),
                Model::SineGordon => SG * 0.3 * (ja1.g1 - ja0.g1),
                Model::AllenCahn => 0.0,
            };

            for &m in &ladder {
                let grid = CartesianGrid::new(&[m], &[1.0], &[bc]).unwrap();
                let h = grid.spacing()[0];
                let op = build_model(model, grid.clone());
                let ms = build_manufactured(model, &grid, &[kind_a], &[kind_b], ac_off);
                let fh = apply_op(op.as_ref(), &ms.y);
                let sp = model.species();

                // Discrete weighted integral of (F_h - R) = discrete weighted integral of D L_h
                let int_s0 = neumaier((0..m).map(|i| h * (fh[sp * i] - ms.react_exact[sp * i])));
                let int_s1 = if sp == 2 {
                    neumaier((0..m).map(|i| h * (fh[2 * i + 1] - ms.react_exact[2 * i + 1])))
                } else {
                    0.0
                };

                // Exact discrete boundary flux implied by ghost rule
                let (disc_flux_0, disc_flux_1) = if bc == Boundary::DirichletZero {
                    match model {
                        Model::GrayScott | Model::Brusselator => (
                            -(2.0 * d0 / h) * (ms.y[0] + ms.y[2 * (m - 1)]),
                            -(2.0 * d1 / h) * (ms.y[1] + ms.y[2 * (m - 1) + 1]),
                        ),
                        Model::AllenCahn => (-(2.0 * AC / h) * (ms.y[0] + ms.y[m - 1]), 0.0),
                        Model::SineGordon => (0.0, -(2.0 * SG / h) * (ms.y[0] + ms.y[2 * (m - 1)])),
                    }
                } else {
                    (0.0, 0.0)
                };

                let scale = neumaier((0..m * sp).map(|i| h * ms.diff_exact[i].abs())).max(1e-12);
                let balance_defect =
                    ((int_s0 - disc_flux_0).abs().max((int_s1 - disc_flux_1).abs())) / scale;
                diff_int_defects.push(balance_defect);

                let flux_err = (disc_flux_0 - exact_flux_sp0)
                    .abs()
                    .max((disc_flux_1 - exact_flux_sp1).abs());
                flux_vs_exact_errs.push(flux_err);
            }

            static_rows.push(json!({
                "bc_case": bc_label,
                "model": model.name(),
                "ladder": ladder,
                "discrete_mass_balance_rel_defects": diff_int_defects,
                "max_discrete_balance_defect": diff_int_defects.iter().copied().fold(0.0f64, f64::max),
                "dirichlet_flux_vs_exact_errors": flux_vs_exact_errs,
                "dirichlet_flux_orders": if bc == Boundary::DirichletZero { json!(orders(&flux_vs_exact_errs)) } else { json!(null) },
                "exact_flux_sp0": exact_flux_sp0,
                "exact_flux_sp1": exact_flux_sp1,
            }));
        }
    }

    // 3b. Dynamic Rodas5p mass conservation on conservative GrayScott (F=0, k=0, D_u=2e-3 != D_v=1e-3):
    // u_t = D_u L_h u - u v^2, v_t = D_v L_h v + u v^2 => sum_i h (u_i + v_i) is an exact invariant on Periodic & NeumannZero!
    let mut dynamic_cons_rows = Vec::new();
    for bc in [
        Boundary::NeumannZero,
        Boundary::Periodic,
        Boundary::DirichletZero,
    ] {
        let mut per_n = Vec::new();
        for &m in &ladder {
            let grid = CartesianGrid::new(&[m], &[1.0], &[bc]).unwrap();
            let h = grid.spacing()[0];
            let op = Arc::new(GrayScott::new(grid.clone(), GS.0, GS.1, 0.0, 0.0).unwrap());
            let n = op.dimension();
            let mut y0 = vec![0.0; n];
            for i in 0..m {
                let x = grid.centre(i)[0];
                match bc {
                    Boundary::DirichletZero => {
                        let s = (PI * x).sin();
                        y0[2 * i] = 0.6 * s * (0.4 * x).exp();
                        y0[2 * i + 1] = 0.35 * s;
                    }
                    _ => {
                        y0[2 * i] = 0.7 + 0.25 * (2.0 * PI * x).cos();
                        y0[2 * i + 1] = 0.3 + 0.15 * (2.0 * PI * x + 0.7).sin();
                    }
                }
            }
            let mass0 = neumaier((0..m).map(|i| h * (y0[2 * i] + y0[2 * i + 1])));

            let rhs_op = op.clone();
            let jac_op = op.clone();
            let (lower, upper) = op.structure().bandwidth();
            let prob = if bc == Boundary::Periodic {
                // Periodic has wrap-around corners; use dense analytic Jacobian (n <= 512 is fast)
                let p_op = jac_op.clone();
                Problem::new(n, move |t, y, dy| {
                    rhs_op
                        .apply_into(t, y, dy)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))
                })
                .jacobian(Jacobian::dense(move |t, y, jac| {
                    let pat = p_op.structure().pattern();
                    let mut vals = vec![0.0; pat.nnz()];
                    p_op.jacobian_values_into(t, y, &mut vals)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))?;
                    for col in 0..n {
                        for k in pat.col_ptr()[col]..pat.col_ptr()[col + 1] {
                            let row = pat.row_idx()[k];
                            jac[row * n + col] = vals[k];
                        }
                    }
                    Ok(())
                }))
                .autonomous()
            } else {
                let width = lower + upper + 1;
                Problem::new(n, move |t, y, dy| {
                    rhs_op
                        .apply_into(t, y, dy)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))
                })
                .jacobian(Jacobian::banded(lower, upper, move |t, y, band| {
                    let pat = jac_op.structure().pattern();
                    let mut vals = vec![0.0; pat.nnz()];
                    jac_op
                        .jacobian_values_into(t, y, &mut vals)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))?;
                    for col in 0..n {
                        for k in pat.col_ptr()[col]..pat.col_ptr()[col + 1] {
                            let row = pat.row_idx()[k];
                            band[row * width + (col + lower - row)] = vals[k];
                        }
                    }
                    Ok(())
                }))
                .banded(lower, upper)
                .autonomous()
            };

            let opts = Options {
                rtol: 1e-11,
                atol: Atol::Scalar(1e-13),
                h0: 1e-2,
                max_steps: 50_000,
                ..Default::default()
            };
            let sol = Rodas5p::solve(&prob, (0.0, 1.0), &y0, &opts).unwrap();
            assert_eq!(sol.status, Status::Success);
            let yf = sol.final_state().unwrap();
            let mass_f = neumaier((0..m).map(|i| h * (yf[2 * i] + yf[2 * i + 1])));
            let rel_drift = (mass_f - mass0).abs() / mass0.abs();
            // Also verify nonlinear transfer actually occurred (u decreased, v increased)
            let mass_u0 = neumaier((0..m).map(|i| h * y0[2 * i]));
            let mass_uf = neumaier((0..m).map(|i| h * yf[2 * i]));
            per_n.push(json!({
                "n_cells": m,
                "mass_t0": mass0,
                "mass_t1": mass_f,
                "rel_total_mass_drift": rel_drift,
                "u_mass_transferred": mass_u0 - mass_uf,
                "accepted_steps": sol.stats.accepted_steps,
                "rejected_steps": sol.stats.rejected_steps,
            }));
        }
        dynamic_cons_rows.push(json!({
            "boundary": format!("{bc:?}"),
            "model": "GrayScott_conservative_F0_k0",
            "diffusivities": [GS.0, GS.1],
            "t_span": [0.0, 1.0],
            "runs": per_n,
        }));
    }

    json!({
        "static_mass_balance": static_rows,
        "dynamic_rodas5p_conservation": dynamic_cons_rows,
    })
}

// ---- Section 4: Ablation 3 — Spatial vs Temporal Refinement via Rodas5p ----

struct TimeManufacturedSpec {
    model: Model,
    grid: CartesianGrid,
    u_base: Vec<f64>,
    v_base: Vec<f64>,
    lap_u_base: Vec<f64>,
    lap_v_base: Vec<f64>,
    ac_base: Vec<f64>,
    lap_ac_base: Vec<f64>,
    alpha_u: f64,
    alpha_v: f64,
}

impl TimeManufacturedSpec {
    fn new(
        model: Model,
        grid: CartesianGrid,
        kinds_a: &[AxisFieldKind],
        kinds_b: &[AxisFieldKind],
    ) -> Self {
        let fa = eval_product_field(&grid, kinds_a);
        let fb = eval_product_field(&grid, kinds_b);
        let u_base: Vec<f64> = fa.u.iter().map(|x| 0.3 * x).collect();
        let v_base: Vec<f64> = fb.u.iter().map(|x| 0.2 * x).collect();
        let lap_u_base: Vec<f64> = fa.lap.iter().map(|x| 0.3 * x).collect();
        let lap_v_base: Vec<f64> = fb.lap.iter().map(|x| 0.2 * x).collect();
        let ac_base: Vec<f64> = fa.u.iter().map(|x| 0.5 * x).collect();
        let lap_ac_base: Vec<f64> = fa.lap.iter().map(|x| 0.5 * x).collect();
        Self {
            model,
            grid,
            u_base,
            v_base,
            lap_u_base,
            lap_v_base,
            ac_base,
            lap_ac_base,
            alpha_u: 0.5,
            alpha_v: 0.3,
        }
    }

    fn exact_state(&self, t: f64) -> Vec<f64> {
        let n = self.grid.count();
        let eu = (-self.alpha_u * t).exp();
        let ev = (-self.alpha_v * t).exp();
        match self.model {
            Model::AllenCahn => self.ac_base.iter().map(|x| eu * x).collect(),
            Model::GrayScott | Model::Brusselator | Model::SineGordon => {
                let mut y = vec![0.0; 2 * n];
                for i in 0..n {
                    y[2 * i] = eu * self.u_base[i];
                    y[2 * i + 1] = ev * self.v_base[i];
                }
                y
            }
        }
    }

    /// Exact manufactured source S(t, x) = d/dt y*(t,x) - D Delta y*(t,x) - R(y*(t,x))
    /// and its exact time derivative dS/dt(t, x).
    fn source_and_dt(&self, t: f64, s_out: &mut [f64], ds_out: &mut [f64]) {
        let n = self.grid.count();
        let au = self.alpha_u;
        let av = self.alpha_v;
        let eu = (-au * t).exp();
        let ev = (-av * t).exp();
        match self.model {
            Model::GrayScott => {
                let (du, dv, f, k) = GS;
                for i in 0..n {
                    let u = eu * self.u_base[i];
                    let v = ev * self.v_base[i];
                    let lu = eu * self.lap_u_base[i];
                    let lv = ev * self.lap_v_base[i];
                    let ut = -au * u;
                    let vt = -av * v;
                    let utt = au * au * u;
                    let vtt = av * av * v;
                    let lut = -au * lu;
                    let lvt = -av * lv;
                    let uv2 = u * v * v;
                    let d_uv2_dt = -(au + 2.0 * av) * uv2;
                    // R_u = -u v^2 + F(1 - u), R_v = u v^2 - (F + k) v
                    let ru = -uv2 + f * (1.0 - u);
                    let rv = uv2 - (f + k) * v;
                    let dru_dt = -d_uv2_dt - f * ut;
                    let drv_dt = d_uv2_dt - (f + k) * vt;
                    s_out[2 * i] = ut - du * lu - ru;
                    s_out[2 * i + 1] = vt - dv * lv - rv;
                    ds_out[2 * i] = utt - du * lut - dru_dt;
                    ds_out[2 * i + 1] = vtt - dv * lvt - drv_dt;
                }
            }
            Model::Brusselator => {
                let (a, b, du, dv) = BR;
                for i in 0..n {
                    let u = eu * self.u_base[i];
                    let v = ev * self.v_base[i];
                    let lu = eu * self.lap_u_base[i];
                    let lv = ev * self.lap_v_base[i];
                    let ut = -au * u;
                    let vt = -av * v;
                    let utt = au * au * u;
                    let vtt = av * av * v;
                    let lut = -au * lu;
                    let lvt = -av * lv;
                    let u2v = u * u * v;
                    let d_u2v_dt = -(2.0 * au + av) * u2v;
                    let ru = a + u2v - (b + 1.0) * u;
                    let rv = b * u - u2v;
                    let dru_dt = d_u2v_dt - (b + 1.0) * ut;
                    let drv_dt = b * ut - d_u2v_dt;
                    s_out[2 * i] = ut - du * lu - ru;
                    s_out[2 * i + 1] = vt - dv * lv - rv;
                    ds_out[2 * i] = utt - du * lut - dru_dt;
                    ds_out[2 * i + 1] = vtt - dv * lvt - drv_dt;
                }
            }
            Model::AllenCahn => {
                for i in 0..n {
                    let u = eu * self.ac_base[i];
                    let lu = eu * self.lap_ac_base[i];
                    let ut = -au * u;
                    let utt = au * au * u;
                    let lut = -au * lu;
                    let u3 = u * u * u;
                    let du3_dt = -3.0 * au * u3;
                    let ru = u - u3;
                    let dru_dt = ut - du3_dt;
                    s_out[i] = ut - AC * lu - ru;
                    ds_out[i] = utt - AC * lut - dru_dt;
                }
            }
            Model::SineGordon => {
                for i in 0..n {
                    let phi = eu * self.u_base[i];
                    let psi = ev * self.v_base[i];
                    let lphi = eu * self.lap_u_base[i];
                    let phit = -au * phi;
                    let psit = -av * psi;
                    let phitt = au * au * phi;
                    let psitt = av * av * psi;
                    let lphit = -au * lphi;
                    s_out[2 * i] = phit - psi;
                    s_out[2 * i + 1] = psit - SG * lphi + phi.sin();
                    ds_out[2 * i] = phitt - psit;
                    ds_out[2 * i + 1] = psitt - SG * lphit + phi.cos() * phit;
                }
            }
        }
    }
}

fn build_vigilode_manufactured_problem(
    op: Arc<dyn MolOperator>,
    spec: Arc<TimeManufacturedSpec>,
    use_banded: bool,
) -> Problem {
    let n = op.dimension();
    let rhs_op = op.clone();
    let rhs_spec = spec.clone();
    let dt_spec = spec.clone();
    let jac_op = op.clone();
    let (lower, upper) = op.structure().bandwidth();

    let base = Problem::new(n, move |t, y, dy| {
        rhs_op
            .apply_into(t, y, dy)
            .map_err(|e| CallbackError::Fatal(e.to_string()))?;
        let mut s = vec![0.0; n];
        let mut ds = vec![0.0; n];
        rhs_spec.source_and_dt(t, &mut s, &mut ds);
        for i in 0..n {
            dy[i] += s[i];
        }
        Ok(())
    })
    .time_derivative(move |t, _y, dft| {
        let mut s = vec![0.0; n];
        dt_spec.source_and_dt(t, &mut s, dft);
        Ok(())
    });

    if use_banded {
        let width = lower + upper + 1;
        base.jacobian(Jacobian::banded(lower, upper, move |t, y, band| {
            let pat = jac_op.structure().pattern();
            let mut vals = vec![0.0; pat.nnz()];
            jac_op
                .jacobian_values_into(t, y, &mut vals)
                .map_err(|e| CallbackError::Fatal(e.to_string()))?;
            for col in 0..n {
                for k in pat.col_ptr()[col]..pat.col_ptr()[col + 1] {
                    let row = pat.row_idx()[k];
                    band[row * width + (col + lower - row)] = vals[k];
                }
            }
            Ok(())
        }))
        .banded(lower, upper)
    } else {
        base.jacobian(Jacobian::dense(move |t, y, jac| {
            let pat = jac_op.structure().pattern();
            let mut vals = vec![0.0; pat.nnz()];
            jac_op
                .jacobian_values_into(t, y, &mut vals)
                .map_err(|e| CallbackError::Fatal(e.to_string()))?;
            for col in 0..n {
                for k in pat.col_ptr()[col]..pat.col_ptr()[col + 1] {
                    let row = pat.row_idx()[k];
                    jac[row * n + col] = vals[k];
                }
            }
            Ok(())
        }))
    }
}

fn build_core_ode_problem(
    name: &str,
    op: Arc<dyn MolOperator>,
    spec: Arc<TimeManufacturedSpec>,
) -> OdeProblem {
    let n = op.dimension();
    let rhs_op = op.clone();
    let rhs_spec = spec.clone();
    let dt_spec = spec.clone();
    let jac_op = op.clone();
    let jvp_op = op.clone();

    OdeProblem::new(
        name,
        n,
        Arc::new(move |t, y, dy| {
            rhs_op.apply_into(t, y, dy)?;
            let mut s = vec![0.0; n];
            let mut ds = vec![0.0; n];
            rhs_spec.source_and_dt(t, &mut s, &mut ds);
            for i in 0..n {
                dy[i] += s[i];
            }
            Ok(())
        }),
        None,
        Some(Arc::new(move |t, y| {
            let pat = jac_op.structure().pattern();
            let mut vals = vec![0.0; pat.nnz()];
            jac_op.jacobian_values_into(t, y, &mut vals)?;
            let mut data = vec![0.0; n * n];
            for col in 0..n {
                for k in pat.col_ptr()[col]..pat.col_ptr()[col + 1] {
                    let row = pat.row_idx()[k];
                    data[row * n + col] = vals[k];
                }
            }
            DenseMatrix::new(n, n, data)
        })),
        Some(Arc::new(move |t, y, v, out| {
            jvp_op.jvp_into(t, y, v, out)
        })),
        Some(Arc::new(move |t, _y, dft| {
            let mut s = vec![0.0; n];
            dt_spec.source_and_dt(t, &mut s, dft);
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap()
}

fn run_ablation_3_spatial_vs_temporal() -> Value {
    let t_end = 0.2;
    let ladder_1d = [16usize, 32, 64, 128, 256];

    // 4a. Spatial refinement with Rodas5p (rtol=1e-12, atol=1e-14)
    let spatial_cases_1d: Vec<(&str, Model, Boundary, AxisFieldKind, AxisFieldKind, bool)> = vec![
        (
            "GrayScott_1D_NeumannEven",
            Model::GrayScott,
            Boundary::NeumannZero,
            AxisFieldKind::NeumannEven,
            AxisFieldKind::NeumannEven,
            true,
        ),
        (
            "GrayScott_1D_DirichletAsym",
            Model::GrayScott,
            Boundary::DirichletZero,
            AxisFieldKind::DirichletAsym,
            AxisFieldKind::DirichletAsym,
            true,
        ),
        (
            "Brusselator_1D_NeumannEven",
            Model::Brusselator,
            Boundary::NeumannZero,
            AxisFieldKind::NeumannEven,
            AxisFieldKind::NeumannEven,
            true,
        ),
        (
            "Brusselator_1D_DirichletAsym",
            Model::Brusselator,
            Boundary::DirichletZero,
            AxisFieldKind::DirichletAsym,
            AxisFieldKind::DirichletAsym,
            true,
        ),
        (
            "AllenCahn_1D_PeriodicExpSin",
            Model::AllenCahn,
            Boundary::Periodic,
            AxisFieldKind::PeriodicExpSin(0.0),
            AxisFieldKind::PeriodicExpSin(1.0),
            false,
        ),
        (
            "AllenCahn_1D_NeumannEven",
            Model::AllenCahn,
            Boundary::NeumannZero,
            AxisFieldKind::NeumannEven,
            AxisFieldKind::NeumannEven,
            true,
        ),
        (
            "AllenCahn_1D_DirichletAsym",
            Model::AllenCahn,
            Boundary::DirichletZero,
            AxisFieldKind::DirichletAsym,
            AxisFieldKind::DirichletAsym,
            true,
        ),
    ];

    let mut spatial_rows = Vec::new();
    for &(label, model, bc, ka, kb, use_banded) in &spatial_cases_1d {
        let mut linf_errs = Vec::new();
        let mut l2_errs = Vec::new();
        let mut bdry_sol_errs = Vec::new();
        let mut interior_sol_errs = Vec::new();
        let mut rhs_t0_errs = Vec::new();
        let mut steps_list = Vec::new();
        let mut wall_ms_list = Vec::new();

        for &m in &ladder_1d {
            let grid = CartesianGrid::new(&[m], &[1.0], &[bc]).unwrap();
            let op = build_model_arc(model, grid.clone());
            let spec = Arc::new(TimeManufacturedSpec::new(model, grid.clone(), &[ka], &[kb]));
            let y0 = spec.exact_state(0.0);
            let y_exact_t = spec.exact_state(t_end);

            // Measure initial RHS truncation error at t=0 for direct contrast
            let mut fh0 = vec![0.0; y0.len()];
            op.apply_into(0.0, &y0, &mut fh0).unwrap();
            let mut s0 = vec![0.0; y0.len()];
            let mut ds0 = vec![0.0; y0.len()];
            spec.source_and_dt(0.0, &mut s0, &mut ds0);
            // Exact dy/dt at t=0
            let sp = model.species();
            let mut rhs_trunc_0 = 0.0f64;
            for cell in 0..m {
                for s in 0..sp {
                    let idx = s + sp * cell;
                    let exact_dydt = if sp == 1 {
                        -spec.alpha_u * y0[idx]
                    } else if s == 0 {
                        -spec.alpha_u * y0[idx]
                    } else {
                        -spec.alpha_v * y0[idx]
                    };
                    rhs_trunc_0 = rhs_trunc_0.max(((fh0[idx] + s0[idx]) - exact_dydt).abs());
                }
            }
            rhs_t0_errs.push(rhs_trunc_0);

            let prob = build_vigilode_manufactured_problem(op.clone(), spec.clone(), use_banded);
            let opts = Options {
                rtol: 1e-12,
                atol: Atol::Scalar(1e-14),
                h0: 1e-2,
                max_steps: 50_000,
                ..Default::default()
            };
            let t0_clock = Instant::now();
            let sol = Rodas5p::solve(&prob, (0.0, t_end), &y0, &opts).unwrap();
            let wall_ms = t0_clock.elapsed().as_secs_f64() * 1e3;
            assert_eq!(sol.status, Status::Success);
            let yf = sol.final_state().unwrap();

            let mut b_max = 0.0f64;
            let mut i_max = 0.0f64;
            for cell in 0..m {
                let bdry = is_boundary_cell(&grid, cell);
                for s in 0..sp {
                    let idx = s + sp * cell;
                    let ae = (yf[idx] - y_exact_t[idx]).abs();
                    if bdry {
                        b_max = b_max.max(ae);
                    } else {
                        i_max = i_max.max(ae);
                    }
                }
            }
            linf_errs.push(max_diff(yf, &y_exact_t));
            l2_errs.push(l2_weighted_diff(yf, &y_exact_t, op.structure().weights()));
            bdry_sol_errs.push(b_max);
            interior_sol_errs.push(i_max);
            steps_list.push(sol.stats.accepted_steps);
            wall_ms_list.push(wall_ms);
        }

        spatial_rows.push(json!({
            "case": label,
            "dims": 1,
            "model": model.name(),
            "boundary": format!("{bc:?}"),
            "t_end": t_end,
            "ladder": ladder_1d,
            "rhs_t0_abs_errors": rhs_t0_errs,
            "rhs_t0_orders": orders(&rhs_t0_errs),
            "solution_linf_errors": linf_errs,
            "solution_linf_orders": orders(&linf_errs),
            "solution_l2_errors": l2_errs,
            "solution_l2_orders": orders(&l2_errs),
            "solution_boundary_cell_errors": bdry_sol_errs,
            "solution_boundary_cell_orders": orders(&bdry_sol_errs),
            "solution_interior_cell_errors": interior_sol_errs,
            "solution_interior_cell_orders": orders(&interior_sol_errs),
            "rodas5p_accepted_steps": steps_list,
            "wall_ms": wall_ms_list,
        }));
    }

    // 4b. 2D Mixed [NeumannZero, DirichletZero] AllenCahn spatial refinement via Rodas5p banded
    {
        let ladder_2d = [16usize, 32, 64];
        let mut linf_errs = Vec::new();
        let mut l2_errs = Vec::new();
        let mut rhs_t0_errs = Vec::new();
        let mut steps_list = Vec::new();
        let mut wall_ms_list = Vec::new();
        let bcs = [Boundary::NeumannZero, Boundary::DirichletZero];
        let ka = [AxisFieldKind::NeumannEven, AxisFieldKind::DirichletAsym];

        for &m in &ladder_2d {
            let grid = CartesianGrid::new(&[m, m], &[1.0, 2.0], &bcs).unwrap();
            let op = build_model_arc(Model::AllenCahn, grid.clone());
            let spec = Arc::new(TimeManufacturedSpec::new(
                Model::AllenCahn,
                grid.clone(),
                &ka,
                &ka,
            ));
            let y0 = spec.exact_state(0.0);
            let y_exact_t = spec.exact_state(t_end);
            let mut fh0 = vec![0.0; y0.len()];
            op.apply_into(0.0, &y0, &mut fh0).unwrap();
            let mut s0 = vec![0.0; y0.len()];
            let mut ds0 = vec![0.0; y0.len()];
            spec.source_and_dt(0.0, &mut s0, &mut ds0);
            let rhs_trunc = (0..y0.len())
                .map(|i| ((fh0[i] + s0[i]) - (-spec.alpha_u * y0[i])).abs())
                .fold(0.0f64, f64::max);
            rhs_t0_errs.push(rhs_trunc);

            let prob = build_vigilode_manufactured_problem(op.clone(), spec.clone(), true);
            let opts = Options {
                rtol: 1e-11,
                atol: Atol::Scalar(1e-13),
                h0: 1e-2,
                max_steps: 50_000,
                ..Default::default()
            };
            let t0_clock = Instant::now();
            let sol = Rodas5p::solve(&prob, (0.0, t_end), &y0, &opts).unwrap();
            let wall_ms = t0_clock.elapsed().as_secs_f64() * 1e3;
            assert_eq!(sol.status, Status::Success);
            let yf = sol.final_state().unwrap();
            linf_errs.push(max_diff(yf, &y_exact_t));
            l2_errs.push(l2_weighted_diff(yf, &y_exact_t, op.structure().weights()));
            steps_list.push(sol.stats.accepted_steps);
            wall_ms_list.push(wall_ms);
        }
        spatial_rows.push(json!({
            "case": "AllenCahn_2D_Mixed_Neumann_DirichletAsym",
            "dims": 2,
            "model": "AllenCahn",
            "boundary": "Mixed[NeumannZero, DirichletZero]",
            "t_end": t_end,
            "ladder": ladder_2d,
            "rhs_t0_abs_errors": rhs_t0_errs,
            "rhs_t0_orders": orders(&rhs_t0_errs),
            "solution_linf_errors": linf_errs,
            "solution_linf_orders": orders(&linf_errs),
            "solution_l2_errors": l2_errs,
            "solution_l2_orders": orders(&l2_errs),
            "rodas5p_accepted_steps": steps_list,
            "wall_ms": wall_ms_list,
        }));
    }

    // 4c. Temporal refinement at fixed spatial grid N=32 (separating temporal O(dt^5) vs spatial floor)
    let mut temporal_rows = Vec::new();
    let dts = [0.1, 0.05, 0.025, 0.0125, 0.00625];
    let rtols = [1e-2, 1e-4, 1e-6, 1e-8, 1e-10, 1e-12];
    for (label, model, bc, ka, kb, use_banded) in [
        (
            "GrayScott_1D_NeumannEven_N32",
            Model::GrayScott,
            Boundary::NeumannZero,
            AxisFieldKind::NeumannEven,
            AxisFieldKind::NeumannEven,
            true,
        ),
        (
            "GrayScott_1D_DirichletAsym_N32",
            Model::GrayScott,
            Boundary::DirichletZero,
            AxisFieldKind::DirichletAsym,
            AxisFieldKind::DirichletAsym,
            true,
        ),
        (
            "AllenCahn_1D_PeriodicExpSin_N32",
            Model::AllenCahn,
            Boundary::Periodic,
            AxisFieldKind::PeriodicExpSin(0.0),
            AxisFieldKind::PeriodicExpSin(1.0),
            false,
        ),
    ] {
        let m = 32usize;
        let grid = CartesianGrid::new(&[m], &[1.0], &[bc]).unwrap();
        let op = build_model_arc(model, grid.clone());
        let spec = Arc::new(TimeManufacturedSpec::new(model, grid.clone(), &[ka], &[kb]));
        let y0 = spec.exact_state(0.0);
        let y_pde_exact = spec.exact_state(t_end);

        // High-precision semi-discrete reference (Rodas5p at rtol=1e-14, atol=1e-15)
        let prob_ref = build_vigilode_manufactured_problem(op.clone(), spec.clone(), use_banded);
        let sol_ref = Rodas5p::solve(
            &prob_ref,
            (0.0, t_end),
            &y0,
            &Options {
                rtol: 1e-14,
                atol: Atol::Scalar(1e-15),
                h0: 1e-3,
                max_steps: 100_000,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sol_ref.status, Status::Success);
        let y_semidiscrete_ref = sol_ref.final_state().unwrap().to_vec();
        let spatial_floor = max_diff(&y_semidiscrete_ref, &y_pde_exact);

        // Fixed-step temporal convergence via rodas5p_integrators::integrate_fixed
        let core_prob = build_core_ode_problem(label, op.clone(), spec.clone());
        let mut temp_errs = Vec::new();
        let mut total_errs = Vec::new();
        for &dt in &dts {
            let res = integrate_fixed(
                &core_prob,
                (0.0, t_end),
                &y0,
                dt,
                IntegrationMethod::Sequential,
                None,
                None,
                1e-14,
                1e-12,
            )
            .unwrap();
            assert!(res.success);
            let yf = res.y.last().unwrap();
            temp_errs.push(max_diff(yf, &y_semidiscrete_ref));
            total_errs.push(max_diff(yf, &y_pde_exact));
        }

        // Adaptive Rodas5p tolerance sweep
        let mut adaptive_sweep = Vec::new();
        for &rtol in &rtols {
            let sol = Rodas5p::solve(
                &prob_ref,
                (0.0, t_end),
                &y0,
                &Options {
                    rtol,
                    atol: Atol::Scalar(rtol * 1e-2),
                    h0: 0.05,
                    max_steps: 50_000,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(sol.status, Status::Success);
            let yf = sol.final_state().unwrap();
            adaptive_sweep.push(json!({
                "rtol": rtol,
                "accepted_steps": sol.stats.accepted_steps,
                "rejected_steps": sol.stats.rejected_steps,
                "temporal_err_vs_semidiscrete": max_diff(yf, &y_semidiscrete_ref),
                "total_pde_err": max_diff(yf, &y_pde_exact),
            }));
        }

        temporal_rows.push(json!({
            "case": label,
            "n_cells": m,
            "t_end": t_end,
            "spatial_error_floor_linf": spatial_floor,
            "fixed_step_dts": dts,
            "fixed_step_temporal_errors": temp_errs,
            "fixed_step_temporal_orders": orders(&temp_errs),
            "fixed_step_total_pde_errors": total_errs,
            "adaptive_rtol_sweep": adaptive_sweep,
        }));
    }

    json!({
        "spatial_refinement": spatial_rows,
        "temporal_refinement": temporal_rows,
    })
}

// ---- Section 5: Zero-Allocation Hot-Loop Audit ----

fn run_zero_alloc_audit() -> Value {
    let grid = CartesianGrid::new(
        &[32, 32],
        &[1.0, 2.0],
        &[Boundary::NeumannZero, Boundary::DirichletZero],
    )
    .unwrap();
    let mut rows = Vec::new();
    let mut all_zero = true;
    for model in [
        Model::GrayScott,
        Model::Brusselator,
        Model::AllenCahn,
        Model::SineGordon,
    ] {
        let op = build_model(model, grid.clone());
        let n = op.dimension();
        let nnz = op.structure().pattern().nnz();
        let u = vec![0.4; n];
        let v = vec![0.1; n];
        let mut out = vec![0.0; n];
        let mut jvp = vec![0.0; n];
        let mut vals = vec![0.0; nnz];

        // Warmup
        op.apply_into(0.0, &u, &mut out).unwrap();
        op.jvp_into(0.0, &u, &v, &mut jvp).unwrap();
        op.jacobian_values_into(0.0, &u, &mut vals).unwrap();

        let (a_cnt, a_bytes) = measure_allocs(|| {
            for _ in 0..10 {
                op.apply_into(0.0, &u, &mut out).unwrap();
            }
        });
        let (j_cnt, j_bytes) = measure_allocs(|| {
            for _ in 0..10 {
                op.jvp_into(0.0, &u, &v, &mut jvp).unwrap();
            }
        });
        let (v_cnt, v_bytes) = measure_allocs(|| {
            for _ in 0..10 {
                op.jacobian_values_into(0.0, &u, &mut vals).unwrap();
            }
        });
        let ok = a_cnt == 0
            && a_bytes == 0
            && j_cnt == 0
            && j_bytes == 0
            && v_cnt == 0
            && v_bytes == 0;
        all_zero &= ok;
        rows.push(json!({
            "model": model.name(),
            "n": n,
            "nnz": nnz,
            "apply_allocs": a_cnt,
            "apply_bytes": a_bytes,
            "jvp_allocs": j_cnt,
            "jvp_bytes": j_bytes,
            "jacobian_values_allocs": v_cnt,
            "jacobian_values_bytes": v_bytes,
            "zero_alloc_pass": ok,
        }));
    }
    json!({
        "all_zero_alloc": all_zero,
        "rows": rows,
    })
}

fn main() {
    let out_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/P11/p11_raw.json".to_string());

    let t_start = Instant::now();
    let t0 = Instant::now();
    let frozen_replay = run_frozen_replay();
    let t_frozen_ns = t0.elapsed().as_nanos() as u64;

    let t1 = Instant::now();
    let ablation_1 = run_ablation_1_diffusion_reaction_boundary();
    let t_ab1_ns = t1.elapsed().as_nanos() as u64;

    let t2 = Instant::now();
    let ablation_2 = run_ablation_2_mass_balance();
    let t_ab2_ns = t2.elapsed().as_nanos() as u64;

    let t3 = Instant::now();
    let ablation_3 = run_ablation_3_spatial_vs_temporal();
    let t_ab3_ns = t3.elapsed().as_nanos() as u64;

    let t4 = Instant::now();
    let zero_alloc = run_zero_alloc_audit();
    let t_za_ns = t4.elapsed().as_nanos() as u64;

    let total_ns = t_start.elapsed().as_nanos() as u64;

    let payload = json!({
        "schema": "vigilode.rc.dag_exec.p11_raw.v1",
        "node": "P11",
        "operator_scope": "frozen_r1_only_no_r2_substitution",
        "phase_clocks_ns": {
            "total_ns": total_ns,
            "disjoint_phases_ns": {
                "frozen_replay_ns": t_frozen_ns,
                "ablation_1_diffusion_reaction_boundary_ns": t_ab1_ns,
                "ablation_2_mass_balance_ns": t_ab2_ns,
                "ablation_3_spatial_vs_temporal_ns": t_ab3_ns,
                "zero_alloc_audit_ns": t_za_ns,
            }
        },
        "frozen_replay": frozen_replay,
        "ablation_1_diffusion_reaction_boundary": ablation_1,
        "ablation_2_mass_balance": ablation_2,
        "ablation_3_spatial_vs_temporal": ablation_3,
        "zero_alloc_audit": zero_alloc,
    });

    let serialized = serde_json::to_string_pretty(&payload).unwrap();
    std::fs::write(&out_path, format!("{serialized}\n")).unwrap();
    println!(
        "P11_DRIVER_OK out={out_path} total_ms={:.2} frozen_c7_pass={} c456_pass={} zero_alloc={}",
        total_ns as f64 / 1e6,
        payload["frozen_replay"]["frozen_c7"]["pass"],
        payload["frozen_replay"]["c4_c5_c6"]["pass"],
        payload["zero_alloc_audit"]["all_zero_alloc"],
    );
}
