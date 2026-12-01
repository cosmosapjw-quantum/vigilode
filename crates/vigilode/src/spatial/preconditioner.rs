//! Separable operators as right preconditioners of the matrix-free RODAS5P stage solves
//! (plan VIGILODE-UC-20261201, node UC-P2).
//!
//! A [`SeparablePreconditioner`] declares `J_0 = L_0 + c I` with constant coefficients and
//! applies `(z I - J_0)^-1` exactly, `z = 1/(h gamma)`:
//!
//! * [`SeparableStages::as_preconditioner`]: the grid of a separable stage solver (periodic
//!   box, sphere, periodic upwind line).
//! * [`SeparablePreconditioner::dirichlet_box`]: a box with homogeneous Dirichlet walls one
//!   spacing outside the first and the last point of every axis. Sine transforms diagonalize
//!   every axis but the last; the last axis is one Thomas solve per mode.
//!
//! The declaration is a preconditioner, not a model: a stage is accepted on the true residual
//! of the problem's own JVP. A poor declaration can increase iterations, cause
//! rejected attempts or an unsuccessful stop; it does not relax the true residual
//! check. No independent global accuracy guarantee follows from that check.

use std::f64::consts::PI;
use std::sync::Arc;

use rodas5p_core::{CoreError, CoreResult};
use rodas5p_integrators::StagePreconditioner;
use rustfft::{Fft, FftPlanner, num_complex::Complex64};

use super::separable::DeclaredKernel;
use super::{SeparableStages, dimension, invalid};
use crate::SolveError;

/// Identifier of the preconditioner of [`SeparableStages::as_preconditioner`].
pub const SEPARABLE_PRECONDITIONER_ID: &str = "vigilode-separable-fourier-preconditioner-v1";
/// Identifier of the preconditioner of [`SeparablePreconditioner::dirichlet_box`].
pub const DIRICHLET_PRECONDITIONER_ID: &str = "vigilode-dirichlet-sine-preconditioner-v1";

/// A declared constant-coefficient operator as a right preconditioner of the matrix-free
/// stage solves ([`crate::VigilODE::solve_matrix_free_preconditioned`]).
#[derive(Clone, Debug)]
pub struct SeparablePreconditioner {
    declaration: Declaration,
}

#[derive(Clone, Debug)]
enum Declaration {
    Declared(SeparableStages),
    Dirichlet(DirichletBox),
}

#[derive(Clone, Copy, Debug)]
struct DirichletBox {
    cells: [usize; 3],
    rates: [f64; 3],
    linear_rate: f64,
}

impl SeparableStages {
    /// This declared operator as a right preconditioner of the matrix-free stage solves. The
    /// mode of the stage solver does not matter here: GMRES on the problem's JVP replaces the
    /// verification and the corrections.
    pub fn as_preconditioner(&self) -> SeparablePreconditioner {
        SeparablePreconditioner {
            declaration: Declaration::Declared(self.clone()),
        }
    }
}

impl SeparablePreconditioner {
    /// The operator `sum_a kappa_a d^2/dx_a^2 + linear_rate` on a box of `cells` points with
    /// the given spacings, x fastest, and homogeneous Dirichlet walls one spacing outside the
    /// first and the last point of every axis: the three-point difference with a zero
    /// neighbour at a wall. `diffusivity` is a declared mean coefficient per axis and
    /// `linear_rate` a declared mean reaction rate.
    pub fn dirichlet_box<const D: usize>(
        cells: [usize; D],
        spacings: [f64; D],
        diffusivity: [f64; D],
        linear_rate: f64,
    ) -> Result<Self, SolveError> {
        if D != 2 && D != 3 {
            return Err(invalid("dirichlet_box expects two or three spatial axes"));
        }
        dimension(&cells)?;
        if !linear_rate.is_finite() {
            return Err(invalid("the declared linear rate must be finite"));
        }
        let mut counts = [1; 3];
        let mut rates = [0.0; 3];
        for axis in 0..D {
            let (h, kappa) = (spacings[axis], diffusivity[axis]);
            let rate = kappa / h / h;
            if !(h.is_finite() && h > 0.0 && kappa.is_finite() && kappa >= 0.0 && rate.is_finite())
            {
                return Err(invalid(
                    "box spacings must be positive and diffusivity nonnegative and finite",
                ));
            }
            counts[axis] = cells[axis];
            rates[axis] = rate;
        }
        Ok(Self {
            declaration: Declaration::Dirichlet(DirichletBox {
                cells: counts,
                rates,
                linear_rate,
            }),
        })
    }

    /// Number of unknowns of the declared operator.
    pub fn dimension(&self) -> usize {
        match &self.declaration {
            Declaration::Declared(stages) => stages.dimension(),
            Declaration::Dirichlet(b) => b.cells.iter().product(),
        }
    }

    /// Identifier of the preconditioner in run records.
    pub fn id(&self) -> &'static str {
        match &self.declaration {
            Declaration::Declared(_) => SEPARABLE_PRECONDITIONER_ID,
            Declaration::Dirichlet(_) => DIRICHLET_PRECONDITIONER_ID,
        }
    }

    /// The operator with its transform plans and buffers, for the driver slot
    /// [`rodas5p_integrators::Rodas5pMfFastWorkspace::set_stage_preconditioner`].
    pub fn operator(&self) -> Box<dyn StagePreconditioner> {
        let kernel = match &self.declaration {
            Declaration::Declared(stages) => Kernel::Declared(Box::new(stages.declared_kernel())),
            Declaration::Dirichlet(b) => Kernel::Dirichlet(Box::new(SineKernel::new(*b))),
        };
        Box::new(Operator {
            source: self.clone(),
            dimension: self.dimension(),
            kernel,
            prepared: false,
        })
    }
}

enum Kernel {
    Declared(Box<DeclaredKernel>),
    Dirichlet(Box<SineKernel>),
}

struct Operator {
    source: SeparablePreconditioner,
    dimension: usize,
    kernel: Kernel,
    prepared: bool,
}

impl StagePreconditioner for Operator {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn id(&self) -> &'static str {
        self.source.id()
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prepared = false;
        match &mut self.kernel {
            Kernel::Declared(k) => k.prepare(shift)?,
            Kernel::Dirichlet(k) => k.prepare(shift)?,
        }
        self.prepared = true;
        Ok(())
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        if !self.prepared {
            return Err(CoreError::InvalidInput(
                "separable preconditioner applied before a preparation".into(),
            ));
        }
        if x.len() != self.dimension {
            return Err(CoreError::Dimension(
                "separable preconditioner/state length mismatch".into(),
            ));
        }
        match &mut self.kernel {
            Kernel::Declared(k) => k.solve(x),
            Kernel::Dirichlet(k) => k.solve(x),
        }
        Ok(())
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        self.source.operator()
    }
}

/// Sine transform (DST-I) of real lines of length `m`, two lines per complex FFT of length
/// `2 (m + 1)`: the odd extension of `a + i b` has the spectrum `2 B_k - 2 i A_k` with
/// `A_k = sum_j a_j sin(pi j k / (m + 1))`. The transform is its own inverse up to the factor
/// `2 / (m + 1)`.
struct SineTransform {
    m: usize,
    plan: Arc<dyn Fft<f64>>,
    buffer: Vec<Complex64>,
    scratch: Vec<Complex64>,
}

impl SineTransform {
    /// `lines` is the largest number of real lines of one batch.
    fn new(m: usize, lines: usize, planner: &mut FftPlanner<f64>) -> Self {
        let plan = planner.plan_fft_forward(2 * (m + 1));
        let scratch = plan.get_inplace_scratch_len();
        Self {
            m,
            buffer: vec![Complex64::default(); lines.div_ceil(2) * 2 * (m + 1)],
            scratch: vec![Complex64::default(); scratch],
            plan,
        }
    }

    /// Transform `lines` real lines in place: value `j` of line `l` is
    /// `data[l * line_stride + j * stride]`.
    fn run(&mut self, data: &mut [f64], lines: usize, line_stride: usize, stride: usize) {
        let length = 2 * (self.m + 1);
        let used = lines.div_ceil(2) * length;
        for (q, line) in self.buffer[..used].chunks_exact_mut(length).enumerate() {
            let first = 2 * q * line_stride;
            let second = (2 * q + 1 < lines).then_some(first + line_stride);
            line[0] = Complex64::default();
            line[self.m + 1] = Complex64::default();
            for j in 0..self.m {
                let im = second.map_or(0.0, |s| data[s + j * stride]);
                let value = Complex64::new(data[first + j * stride], im);
                line[j + 1] = value;
                line[length - 1 - j] = -value;
            }
        }
        self.plan
            .process_with_scratch(&mut self.buffer[..used], &mut self.scratch);
        for (q, line) in self.buffer[..used].chunks_exact(length).enumerate() {
            let first = 2 * q * line_stride;
            for j in 0..self.m {
                data[first + j * stride] = -0.5 * line[j + 1].im;
            }
            if 2 * q + 1 < lines {
                for j in 0..self.m {
                    data[first + line_stride + j * stride] = 0.5 * line[j + 1].re;
                }
            }
        }
    }
}

/// `(z I - J_0)^-1` on a Dirichlet box. `nx` by `ny` modes in three dimensions (`nx` in two),
/// one tridiagonal system along the last axis per mode.
struct SineKernel {
    declaration: DirichletBox,
    /// Product of the transformed axes: the number of tridiagonal systems.
    modes: usize,
    /// Length of the last active axis.
    layers: usize,
    /// Declared rate of the last active axis.
    layer_rate: f64,
    /// Eigenvalues of `-L_0` on the transformed axes, per mode.
    spectrum: Vec<f64>,
    /// Scale of the two transforms of every transformed axis.
    scale: f64,
    x: SineTransform,
    y: Option<SineTransform>,
    /// Inverse Thomas pivots, layer-major.
    inverse_pivot: Vec<f64>,
}

impl SineKernel {
    fn new(declaration: DirichletBox) -> Self {
        let [nx, ny, nz] = declaration.cells;
        let [rx, ry, rz] = declaration.rates;
        let eigenvalue = |k: usize, n: usize, rate: f64| {
            let s = (0.5 * PI * (k + 1) as f64 / (n + 1) as f64).sin();
            4.0 * rate * s * s
        };
        let mut planner = FftPlanner::new();
        let three = nz > 1;
        let (modes, layers, layer_rate) = if three {
            (nx * ny, nz, rz)
        } else {
            (nx, ny, ry)
        };
        let mut spectrum = Vec::with_capacity(modes);
        for j in 0..if three { ny } else { 1 } {
            let ey = if three { eigenvalue(j, ny, ry) } else { 0.0 };
            spectrum.extend((0..nx).map(|i| eigenvalue(i, nx, rx) + ey));
        }
        let mut scale = 2.0 / (nx + 1) as f64;
        if three {
            scale *= 2.0 / (ny + 1) as f64;
        }
        Self {
            declaration,
            modes,
            layers,
            layer_rate,
            spectrum,
            scale,
            x: SineTransform::new(nx, if three { ny } else { ny.max(1) }, &mut planner),
            y: three.then(|| SineTransform::new(ny, nx, &mut planner)),
            inverse_pivot: vec![0.0; modes * layers],
        }
    }

    /// Thomas pivots; positive pivots are the certificate that `z I - J_0` is positive
    /// definite.
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        let z = shift - self.declaration.linear_rate;
        if !(shift.is_finite() && shift > 0.0 && z.is_finite()) {
            return Err(CoreError::LinearSolve(format!(
                "Dirichlet preconditioner: shift {shift} is not positive and finite"
            )));
        }
        let (r, r2) = (self.layer_rate, self.layer_rate * self.layer_rate);
        let mut smallest = f64::INFINITY;
        for layer in 0..self.layers {
            let (before, rest) = self.inverse_pivot.split_at_mut(layer * self.modes);
            let current = &mut rest[..self.modes];
            if layer == 0 {
                for (p, e) in current.iter_mut().zip(&self.spectrum) {
                    let pivot = z + e + 2.0 * r;
                    smallest = smallest.min(pivot);
                    *p = 1.0 / pivot;
                }
            } else {
                let previous = &before[(layer - 1) * self.modes..];
                for ((p, e), q) in current.iter_mut().zip(&self.spectrum).zip(previous) {
                    let pivot = z + e + 2.0 * r - r2 * q;
                    smallest = smallest.min(pivot);
                    *p = 1.0 / pivot;
                }
            }
        }
        if !(smallest > 0.0 && self.inverse_pivot.iter().all(|p| p.is_finite() && *p > 0.0)) {
            return Err(CoreError::LinearSolve(format!(
                "Dirichlet preconditioner: the declared Jacobian has an eigenvalue at or above \
                 1/(h gamma) = {shift}"
            )));
        }
        Ok(())
    }

    /// The transforms of every axis but the last, on all layers.
    fn transform(&mut self, b: &mut [f64]) {
        let [nx, ny, _] = self.declaration.cells;
        match self.y.as_mut() {
            Some(y) => {
                for plane in b.chunks_exact_mut(nx * ny) {
                    self.x.run(plane, ny, nx, 1);
                    y.run(plane, nx, 1, nx);
                }
            }
            None => self.x.run(b, ny, nx, 1),
        }
    }

    fn solve(&mut self, b: &mut [f64]) {
        self.transform(b);
        let (modes, r) = (self.modes, self.layer_rate);
        for layer in 1..self.layers {
            let (before, rest) = b.split_at_mut(layer * modes);
            let previous = &before[(layer - 1) * modes..];
            let pivots = &self.inverse_pivot[(layer - 1) * modes..layer * modes];
            for ((v, w), p) in rest[..modes].iter_mut().zip(previous).zip(pivots) {
                *v += r * p * w;
            }
        }
        let last = (self.layers - 1) * modes;
        let scale = self.scale;
        for (v, p) in b[last..].iter_mut().zip(&self.inverse_pivot[last..]) {
            *v *= scale * p;
        }
        for layer in (0..self.layers - 1).rev() {
            let (before, rest) = b.split_at_mut((layer + 1) * modes);
            let pivots = &self.inverse_pivot[layer * modes..(layer + 1) * modes];
            let next = &rest[..modes];
            for ((v, w), p) in before[layer * modes..].iter_mut().zip(next).zip(pivots) {
                *v = p * (scale * *v + r * w);
            }
        }
        self.transform(b);
    }
}
