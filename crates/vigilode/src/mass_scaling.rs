//! Opt-in pre-assembly power-of-two row normalization for constant-mass problems
//! (Candidate B, `VIGILODE-RC-SAFE-MASS`).
//!
//! For `M y' = f(t, y)` with constant mass matrix `M`, multiplying every equation
//! row `i` on the left by a fixed exact power of two `d_i = 2^{-p_i}` produces the
//! algebraically equivalent system:
//!
//! ```text
//! (D M) y' = D f(t, y),    J' = D J,    f_t' = D f_t,    W' = D W
//! ```
//!
//! Because `D` is constant across the entire integration and acts on equations
//! (not on the state vector `y`), the stage increments `K_i`, embedded error
//! estimator `K_8`, continuous dense polynomial `P(t)`, and W-filtered interior
//! estimate are algebraically invariant while bringing extreme row scales back
//! into normal IEEE-754 binary64 arithmetic before stage assembly.
//!
//! This module is strictly opt-in and does not change the production default route.

use std::sync::{Arc, Mutex};

use rodas5p_core::{CoreError, CoreResult, WorkCounters};
use rodas5p_integrators::{
    AdaptiveFailureKind, AdaptiveStepConfig, DriverPartial, DriverStopReason, FastInteriorControl,
    OdeProblem, OutputSchedule, StageLinearSystem, integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_client_observed_with_atol,
    stage_clients::{MassDenseLuClient, StageMass},
};

use crate::{
    error::{CallbackError, SolveError},
    fd::Guard,
    mass_fast::{
        ENTRY_MASS_FAST_DENSE, ENTRY_MASS_FAST_DENSE_INTERIOR, ENTRY_MASS_FAST_ENDPOINT, admit,
    },
    options::{Atol, InteriorError, Options, Tier},
    problem::{DenseJacobianFn, Jacobian, Problem, RhsFn, TimeDerivativeFn},
    records::LuRecord,
    solution::{DriverWork, Extension, FailureReason, RouteRecord, Solution, Status, StopRecord},
};

/// Minimum representable binary64 nonzero exponent (`2^-1074`, smallest positive subnormal).
const MIN_EXPONENT: i32 = -1074;
/// Maximum representable binary64 finite exponent (`2^1023`).
const MAX_EXPONENT: i32 = 1023;

/// Failure to build or apply a [`RowScalePlan`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MassScaleError {
    /// Input vector or matrix length did not match the declared dimension.
    #[error("mass row scaling dimension mismatch: expected {expected}, got {actual}")]
    DimensionMismatch {
        /// Expected buffer length.
        expected: usize,
        /// Actual buffer length.
        actual: usize,
    },
    /// A raw mass entry, hint, or callback output was NaN or infinite.
    #[error("mass row scaling encountered non-finite value in row {row}")]
    NonFiniteInput {
        /// Zero-based row index.
        row: usize,
    },
    /// An algebraic (all-zero mass) row had no finite nonzero scale hint.
    #[error("algebraic zero-mass row {row} requires a finite nonzero scale hint")]
    ZeroMassAndHintRow {
        /// Zero-based algebraic row index.
        row: usize,
    },
    /// A requested power-of-two exponent fell outside `[-1074, 1023]`.
    #[error("row {row} power-of-two exponent {exponent} is outside [-1074, 1023]")]
    ExponentOutOfRange {
        /// Zero-based row index.
        row: usize,
        /// Out-of-range binary exponent.
        exponent: i32,
    },
    /// Applying `2^{-p_i}` overflowed, underflowed, or lost bits on round-trip check.
    #[error("lossy or irreversible power-of-two scaling in row {row}")]
    LossyOrIrreversibleTransform {
        /// Zero-based row index.
        row: usize,
    },
    /// The supplied problem has no constant mass matrix.
    #[error("row scaling requires a problem with a constant mass matrix")]
    MissingMassMatrix,
}

#[inline]
fn normal_pow2(exp: i32) -> f64 {
    debug_assert!((-1022..=1023).contains(&exp));
    f64::from_bits(((1023 + exp) as u64) << 52)
}

#[inline]
fn binary_exponent_pos(x: f64) -> i32 {
    debug_assert!(x > 0.0 && x.is_finite());
    let bits = x.to_bits();
    let e = (bits >> 52) as i32;
    if e == 0 {
        -1074 + (63 - bits.leading_zeros() as i32)
    } else {
        e - 1023
    }
}

/// Exact two-normal-factor power-of-two multiplier `2^{-p} = a * b` with exact
/// normal inverse `2^p = undo_b * undo_a`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowScaleFactor {
    exponent: i32,
    a: f64,
    b: f64,
    undo_a: f64,
    undo_b: f64,
}

impl RowScaleFactor {
    fn new(row: usize, p: i32) -> Result<Self, MassScaleError> {
        if !(MIN_EXPONENT..=MAX_EXPONENT).contains(&p) {
            return Err(MassScaleError::ExponentOutOfRange { row, exponent: p });
        }
        // Both forward factors and both inverse factors stay strictly normal for all p in [-1074, 1023].
        let k = (-p).clamp(-1022, 1022);
        let j = -p - k;
        Ok(Self {
            exponent: p,
            a: normal_pow2(k),
            b: normal_pow2(j),
            undo_a: normal_pow2(-k),
            undo_b: normal_pow2(-j),
        })
    }

    #[inline]
    fn apply(self, row: usize, x: f64) -> Result<f64, MassScaleError> {
        if !x.is_finite() {
            return Err(MassScaleError::NonFiniteInput { row });
        }
        if x == 0.0 {
            // Preserve signed zero bit pattern (+0.0 / -0.0).
            return Ok(x);
        }
        let y = (x * self.a) * self.b;
        if !y.is_finite() || y == 0.0 || ((y * self.undo_b) * self.undo_a).to_bits() != x.to_bits()
        {
            return Err(MassScaleError::LossyOrIrreversibleTransform { row });
        }
        Ok(y)
    }

    #[inline]
    fn unapply(self, row: usize, y: f64) -> Result<f64, MassScaleError> {
        if !y.is_finite() {
            return Err(MassScaleError::NonFiniteInput { row });
        }
        if y == 0.0 {
            return Ok(y);
        }
        let x = (y * self.undo_b) * self.undo_a;
        if !x.is_finite() || x == 0.0 || ((x * self.a) * self.b).to_bits() != y.to_bits() {
            return Err(MassScaleError::LossyOrIrreversibleTransform { row });
        }
        Ok(x)
    }
}

/// Fixed per-solve power-of-two left diagonal equation transform `D = diag(2^{-p_i})`.
#[derive(Clone, Debug, PartialEq)]
pub struct RowScalePlan {
    exponents: Arc<[i32]>,
    factors: Arc<[RowScaleFactor]>,
}

impl RowScalePlan {
    /// Construct a plan from explicit row binary exponents `p_i in [-1074, 1023]`,
    /// scaling equation row `i` by `2^{-p_i}`.
    pub fn fixed(exponents: &[i32]) -> Result<Self, MassScaleError> {
        if exponents.is_empty() {
            return Err(MassScaleError::DimensionMismatch {
                expected: 1,
                actual: 0,
            });
        }
        let mut factors = Vec::with_capacity(exponents.len());
        for (row, &p) in exponents.iter().enumerate() {
            factors.push(RowScaleFactor::new(row, p)?);
        }
        Ok(Self {
            exponents: Arc::from(exponents),
            factors: Arc::from(factors),
        })
    }

    /// Derive a row scaling plan from constant row-major mass matrix `mass` (`n * n`),
    /// using optional finite nonzero producer scale magnitudes (`algebraic_row_hints[i]`)
    /// for algebraic zero-mass rows.
    ///
    /// For any row `i` with `max_j |M_ij| > 0`, `p_i = floor(log2(max_j |M_ij|))` so that
    /// `max_j |(D M)_ij| in [1, 2)`. No fixed shift constant (such as 20 bits) is assumed.
    pub fn from_mass(
        n: usize,
        mass: &[f64],
        algebraic_row_hints: Option<&[Option<f64>]>,
    ) -> Result<Self, MassScaleError> {
        if n == 0 {
            return Err(MassScaleError::DimensionMismatch {
                expected: 1,
                actual: 0,
            });
        }
        let expected_len = n.checked_mul(n).ok_or(MassScaleError::DimensionMismatch {
            expected: usize::MAX,
            actual: mass.len(),
        })?;
        if mass.len() != expected_len {
            return Err(MassScaleError::DimensionMismatch {
                expected: expected_len,
                actual: mass.len(),
            });
        }
        if let Some(hints) = algebraic_row_hints
            && hints.len() != n
        {
            return Err(MassScaleError::DimensionMismatch {
                expected: n,
                actual: hints.len(),
            });
        }

        let mut exponents = Vec::with_capacity(n);
        for (row, m_row) in mass.chunks_exact(n).enumerate() {
            let mut row_max = 0.0_f64;
            for &val in m_row {
                if !val.is_finite() {
                    return Err(MassScaleError::NonFiniteInput { row });
                }
                row_max = row_max.max(val.abs());
            }
            if row_max > 0.0 {
                exponents.push(binary_exponent_pos(row_max));
            } else {
                let hint = algebraic_row_hints.and_then(|h| h[row]);
                match hint {
                    Some(h) if !h.is_finite() => {
                        return Err(MassScaleError::NonFiniteInput { row });
                    }
                    Some(h) if h != 0.0 => {
                        exponents.push(binary_exponent_pos(h.abs()));
                    }
                    _ => return Err(MassScaleError::ZeroMassAndHintRow { row }),
                }
            }
        }
        Self::fixed(&exponents)
    }

    /// Derive a row scaling plan from constant row-major `mass` (`n * n`), supplying
    /// explicit binary exponents `Some(p_i)` for algebraic zero-mass rows.
    pub fn from_mass_exponents(
        n: usize,
        mass: &[f64],
        algebraic_row_exponents: Option<&[Option<i32>]>,
    ) -> Result<Self, MassScaleError> {
        if n == 0 {
            return Err(MassScaleError::DimensionMismatch {
                expected: 1,
                actual: 0,
            });
        }
        let expected_len = n.checked_mul(n).ok_or(MassScaleError::DimensionMismatch {
            expected: usize::MAX,
            actual: mass.len(),
        })?;
        if mass.len() != expected_len {
            return Err(MassScaleError::DimensionMismatch {
                expected: expected_len,
                actual: mass.len(),
            });
        }
        if let Some(hints) = algebraic_row_exponents
            && hints.len() != n
        {
            return Err(MassScaleError::DimensionMismatch {
                expected: n,
                actual: hints.len(),
            });
        }
        let mut exponents = Vec::with_capacity(n);
        for (row, m_row) in mass.chunks_exact(n).enumerate() {
            let mut row_max = 0.0_f64;
            for &val in m_row {
                if !val.is_finite() {
                    return Err(MassScaleError::NonFiniteInput { row });
                }
                row_max = row_max.max(val.abs());
            }
            if row_max > 0.0 {
                exponents.push(binary_exponent_pos(row_max));
            } else if let Some(p) = algebraic_row_exponents.and_then(|h| h[row]) {
                exponents.push(p);
            } else {
                return Err(MassScaleError::ZeroMassAndHintRow { row });
            }
        }
        Self::fixed(&exponents)
    }

    /// System dimension `n`.
    pub fn dimension(&self) -> usize {
        self.exponents.len()
    }

    /// Per-row power-of-two exponents `p_i` (row `i` is multiplied by `2^{-p_i}`).
    pub fn exponents(&self) -> &[i32] {
        &self.exponents
    }

    /// Apply `2^{-p_row}` to a single scalar entry with bit-reversibility verification.
    pub fn scale_entry(&self, row: usize, value: f64) -> Result<f64, MassScaleError> {
        let factor = self
            .factors
            .get(row)
            .ok_or(MassScaleError::DimensionMismatch {
                expected: self.dimension(),
                actual: row + 1,
            })?;
        factor.apply(row, value)
    }

    /// Apply the exact inverse `2^{+p_row}` to a scaled scalar entry.
    pub fn unscale_entry(&self, row: usize, scaled_value: f64) -> Result<f64, MassScaleError> {
        let factor = self
            .factors
            .get(row)
            .ok_or(MassScaleError::DimensionMismatch {
                expected: self.dimension(),
                actual: row + 1,
            })?;
        factor.unapply(row, scaled_value)
    }

    /// Scale a length-`n` vector in place (`v_i <- 2^{-p_i} v_i`).
    /// On any error the entire buffer is poisoned with `f64::NAN`.
    pub fn scale_vector_in_place(&self, values: &mut [f64]) -> Result<(), MassScaleError> {
        let n = self.dimension();
        if values.len() != n {
            values.fill(f64::NAN);
            return Err(MassScaleError::DimensionMismatch {
                expected: n,
                actual: values.len(),
            });
        }
        for (row, (slot, &factor)) in values.iter_mut().zip(self.factors.iter()).enumerate() {
            match factor.apply(row, *slot) {
                Ok(v) => *slot = v,
                Err(err) => {
                    values.fill(f64::NAN);
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    /// Scale a row-major `n * n` dense matrix in place (`A_{ij} <- 2^{-p_i} A_{ij}`).
    /// On any error the entire matrix buffer is poisoned with `f64::NAN`.
    pub fn scale_dense_matrix_in_place(&self, matrix: &mut [f64]) -> Result<(), MassScaleError> {
        let n = self.dimension();
        let expected = n.checked_mul(n).ok_or(MassScaleError::DimensionMismatch {
            expected: usize::MAX,
            actual: matrix.len(),
        })?;
        if matrix.len() != expected {
            matrix.fill(f64::NAN);
            return Err(MassScaleError::DimensionMismatch {
                expected,
                actual: matrix.len(),
            });
        }
        for (row, (m_row, &factor)) in matrix
            .chunks_exact_mut(n)
            .zip(self.factors.iter())
            .enumerate()
        {
            for slot in m_row.iter_mut() {
                match factor.apply(row, *slot) {
                    Ok(v) => *slot = v,
                    Err(err) => {
                        matrix.fill(f64::NAN);
                        return Err(err);
                    }
                }
            }
        }
        Ok(())
    }

    /// Scale a row-major band matrix (`n * (lower + upper + 1)`) in place, touching
    /// only in-matrix columns `i - lower <= j <= i + upper`.
    /// On any error the entire band buffer is poisoned with `f64::NAN`.
    pub fn scale_band_matrix_in_place(
        &self,
        lower: usize,
        upper: usize,
        band: &mut [f64],
    ) -> Result<(), MassScaleError> {
        let n = self.dimension();
        let width = lower
            .checked_add(upper)
            .and_then(|w| w.checked_add(1))
            .ok_or(MassScaleError::DimensionMismatch {
                expected: usize::MAX,
                actual: band.len(),
            })?;
        let expected = n
            .checked_mul(width)
            .ok_or(MassScaleError::DimensionMismatch {
                expected: usize::MAX,
                actual: band.len(),
            })?;
        if band.len() != expected {
            band.fill(f64::NAN);
            return Err(MassScaleError::DimensionMismatch {
                expected,
                actual: band.len(),
            });
        }
        for (row, (b_row, &factor)) in band
            .chunks_exact_mut(width)
            .zip(self.factors.iter())
            .enumerate()
        {
            let j_start = row.saturating_sub(lower);
            let j_end = (row + upper).min(n - 1);
            for j in j_start..=j_end {
                let slot = &mut b_row[j + lower - row];
                match factor.apply(row, *slot) {
                    Ok(v) => *slot = v,
                    Err(err) => {
                        band.fill(f64::NAN);
                        return Err(err);
                    }
                }
            }
        }
        Ok(())
    }

    /// Transform an arbitrary [`Problem`] consistently by left-multiplying `(M, f, J, f_t)`
    /// by `D = diag(2^{-p_i})` while preserving every existing setting (`band`, `autonomous`,
    /// `events`, `invariants`, Jacobian variant, and finite-difference `J`/`f_t` semantics).
    pub fn transform_problem(&self, problem: &Problem) -> Result<Problem, MassScaleError> {
        let n = self.dimension();
        if problem.dimension != n {
            return Err(MassScaleError::DimensionMismatch {
                expected: n,
                actual: problem.dimension,
            });
        }
        let Some(raw_mass) = problem.mass.as_ref() else {
            return Err(MassScaleError::MissingMassMatrix);
        };
        let mut scaled_mass = raw_mass.clone();
        self.scale_dense_matrix_in_place(&mut scaled_mass)?;

        let plan_rhs = self.clone();
        let raw_rhs = Arc::clone(&problem.rhs);
        let scaled_rhs: RhsFn = Arc::new(move |t, y, out| {
            raw_rhs(t, y, out)?;
            plan_rhs
                .scale_vector_in_place(out)
                .map_err(|e| CallbackError::Fatal(e.to_string()))
        });

        let scaled_jacobian = match &problem.jacobian {
            Jacobian::Dense(raw_jac) => {
                let plan_j = self.clone();
                let raw_j = Arc::clone(raw_jac);
                Jacobian::Dense(Arc::new(move |t, y, jac| {
                    raw_j(t, y, jac)?;
                    plan_j
                        .scale_dense_matrix_in_place(jac)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))
                }))
            }
            Jacobian::Banded { lower, upper, fill } => {
                let plan_j = self.clone();
                let raw_fill = Arc::clone(fill);
                let (lo, up) = (*lower, *upper);
                Jacobian::Banded {
                    lower: lo,
                    upper: up,
                    fill: Arc::new(move |t, y, band| {
                        raw_fill(t, y, band)?;
                        plan_j
                            .scale_band_matrix_in_place(lo, up, band)
                            .map_err(|e| CallbackError::Fatal(e.to_string()))
                    }),
                }
            }
            Jacobian::Jvp(raw_jvp) => {
                let plan_j = self.clone();
                let raw_v = Arc::clone(raw_jvp);
                Jacobian::Jvp(Arc::new(move |t, y, v, out| {
                    raw_v(t, y, v, out)?;
                    plan_j
                        .scale_vector_in_place(out)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))
                }))
            }
            Jacobian::SparseJvp { pattern, jvp } => {
                let plan_j = self.clone();
                let raw_v = Arc::clone(jvp);
                Jacobian::SparseJvp {
                    pattern: pattern.clone(),
                    jvp: Arc::new(move |t, y, v, out| {
                        raw_v(t, y, v, out)?;
                        plan_j
                            .scale_vector_in_place(out)
                            .map_err(|e| CallbackError::Fatal(e.to_string()))
                    }),
                }
            }
            Jacobian::FiniteDifference => Jacobian::FiniteDifference,
        };

        let scaled_time_derivative: Option<TimeDerivativeFn> =
            problem.time_derivative.as_ref().map(|raw_ft| {
                let plan_ft = self.clone();
                let raw_ft = Arc::clone(raw_ft);
                let cb: TimeDerivativeFn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                    raw_ft(t, y, out)?;
                    plan_ft
                        .scale_vector_in_place(out)
                        .map_err(|e| CallbackError::Fatal(e.to_string()))
                });
                cb
            });

        Ok(Problem {
            dimension: problem.dimension,
            rhs: scaled_rhs,
            jacobian: scaled_jacobian,
            band: problem.band,
            mass: Some(scaled_mass),
            time_derivative: scaled_time_derivative,
            autonomous: problem.autonomous,
            events: problem.events.clone(),
            invariants: problem.invariants.clone(),
        })
    }

    /// Build a [`Problem`] from **producer-side already-scaled** callbacks `(M', f', J', f_t')`.
    ///
    /// Use this when raw unscaled user formulas would underflow to `0.0` or overflow to `Inf`
    /// in binary64 *before* entering the solver (e.g., `M = mu, f = mu/4` where `fl(mu/4) == 0.0`).
    /// The producer evaluates in normalized units directly without ever forming the lost `0.0`.
    pub fn build_prescaled_problem(
        &self,
        prescaled_mass: Vec<f64>,
        prescaled_rhs: RhsFn,
        prescaled_jacobian: Option<DenseJacobianFn>,
        prescaled_time_derivative: Option<TimeDerivativeFn>,
        autonomous: bool,
    ) -> Result<Problem, MassScaleError> {
        let n = self.dimension();
        let expected = n.checked_mul(n).ok_or(MassScaleError::DimensionMismatch {
            expected: usize::MAX,
            actual: prescaled_mass.len(),
        })?;
        if prescaled_mass.len() != expected {
            return Err(MassScaleError::DimensionMismatch {
                expected,
                actual: prescaled_mass.len(),
            });
        }
        for (idx, &v) in prescaled_mass.iter().enumerate() {
            if !v.is_finite() {
                return Err(MassScaleError::NonFiniteInput { row: idx / n });
            }
        }
        let mut p = Problem::new(n, move |t, y, out| prescaled_rhs(t, y, out)).mass(prescaled_mass);
        if let Some(jac) = prescaled_jacobian {
            p = p.jacobian(Jacobian::Dense(jac));
        }
        if let Some(ft) = prescaled_time_derivative {
            p = p.time_derivative(move |t, y, out| ft(t, y, out));
        }
        if autonomous {
            p = p.autonomous();
        }
        Ok(p)
    }
}

impl crate::Rodas5p {
    /// Opt-in pre-assembly row-normalized solve (Candidate B), deriving per-row
    /// power-of-two scales from `problem`'s constant mass matrix.
    ///
    /// Algebraic zero-mass rows require [`Self::solve_row_scaled_with_hints`].
    pub fn solve_row_scaled(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
    ) -> Result<Solution, SolveError> {
        Self::solve_row_scaled_with_hints(problem, t_span, y0, opts, None)
    }

    /// Opt-in pre-assembly row-normalized solve (Candidate B) with explicit finite
    /// nonzero scale hints for algebraic zero-mass rows.
    pub fn solve_row_scaled_with_hints(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        algebraic_row_hints: Option<&[Option<f64>]>,
    ) -> Result<Solution, SolveError> {
        let mass = problem.mass.as_deref().ok_or_else(|| {
            SolveError::InvalidInput(MassScaleError::MissingMassMatrix.to_string())
        })?;
        let plan = RowScalePlan::from_mass(problem.dimension, mass, algebraic_row_hints)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let scaled = plan
            .transform_problem(problem)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        Self::solve(&scaled, t_span, y0, opts)
    }
}

impl crate::VigilODE {
    /// Opt-in pre-assembly row-normalized MassFast solve (Candidate B), deriving
    /// per-row power-of-two scales from `problem`'s constant mass matrix.
    pub fn solve_mass_fast_row_scaled(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
    ) -> Result<Solution, SolveError> {
        Self::solve_mass_fast_row_scaled_with_hints(problem, t_span, y0, opts, None)
    }

    /// Opt-in pre-assembly row-normalized MassFast solve (Candidate B) with explicit
    /// finite nonzero scale hints for algebraic zero-mass rows.
    pub fn solve_mass_fast_row_scaled_with_hints(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        algebraic_row_hints: Option<&[Option<f64>]>,
    ) -> Result<Solution, SolveError> {
        let mass = problem.mass.as_deref().ok_or_else(|| {
            SolveError::InvalidInput(MassScaleError::MissingMassMatrix.to_string())
        })?;
        let plan = RowScalePlan::from_mass(problem.dimension, mass, algebraic_row_hints)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let scaled = plan
            .transform_problem(problem)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        Self::solve_mass_fast(&scaled, t_span, y0, opts)
    }
}

/// Shared handle allowing [`RowScaledMassWorkspace`] to reuse a preallocated
/// [`MassDenseLuClient`] across endpoint and dense-output solves without reallocating
/// `n x n` factor buffers.
struct SharedMassClient {
    mass_is_diag: bool,
    mass_values: Arc<[f64]>,
    inner: Arc<Mutex<MassDenseLuClient>>,
}

impl StageLinearSystem for SharedMassClient {
    fn dimension(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .dimension()
    }

    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .linearize(problem, t, y, counters)
    }

    fn begin_attempt(&mut self, t: f64, y: &[f64], h: f64) -> CoreResult<()> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .begin_attempt(t, y, h)
    }

    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .factor(inv_h_gamma, counters)
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .solve_in_place(b, counters)
    }

    fn stage_mass(&self) -> Option<StageMass<'_>> {
        if self.mass_is_diag {
            Some(StageMass::Diagonal(&self.mass_values))
        } else {
            Some(StageMass::Dense(&self.mass_values))
        }
    }

    fn configure_step_scales(&mut self, atol: f64, atol_vector: &[f64], rtol: f64, y: &[f64]) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .configure_step_scales(atol, atol_vector, rtol, y);
    }

    fn set_auxiliary_rhs_scale(&mut self, scale: f64) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_auxiliary_rhs_scale(scale);
    }

    fn observe_stage_rhs_assembly(&mut self, rhs_abs_bound_quarter: &[f64]) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .observe_stage_rhs_assembly(rhs_abs_bound_quarter);
    }
}

#[derive(Clone, PartialEq, Eq)]
struct CacheKey {
    dimension: usize,
    mass_bits: Vec<u64>,
    hint_bits: Option<Vec<Option<u64>>>,
}

struct CachedEntry {
    key: CacheKey,
    plan: RowScalePlan,
    mass_is_diag: bool,
    mass_values: Arc<[f64]>,
    client: Arc<Mutex<MassDenseLuClient>>,
}

/// Failure-safe reusable workspace for opt-in Candidate B row-scaled MassFast solves.
///
/// Caches the validated [`RowScalePlan`] and preallocated [`MassDenseLuClient`] keyed by
/// exact `(dimension, mass_bits, hint_bits)`. Invalidates stored LU factors before every
/// solve and after any failure so stale factors can never leak across runs.
#[derive(Default)]
pub struct RowScaledMassWorkspace {
    entry: Option<CachedEntry>,
    cache_hits: usize,
    cache_misses: usize,
}

impl RowScaledMassWorkspace {
    /// Create an empty failure-safe workspace.
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop any cached plan and client buffers.
    pub fn invalidate(&mut self) {
        if let Some(entry) = self.entry.as_ref() {
            entry
                .client
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .invalidate_factors();
        }
        self.entry = None;
    }

    /// Return the currently cached [`RowScalePlan`], if any.
    pub fn cached_plan(&self) -> Option<&RowScalePlan> {
        self.entry.as_ref().map(|e| &e.plan)
    }

    /// Number of solves that reused the cached plan and preallocated [`MassDenseLuClient`].
    pub fn cache_hits(&self) -> usize {
        self.cache_hits
    }

    /// Number of solves that prepared a fresh plan and [`MassDenseLuClient`].
    pub fn cache_misses(&self) -> usize {
        self.cache_misses
    }

    /// Execute an admitted MassFast solve with Candidate B pre-assembly row normalization,
    /// reusing the preallocated client when `(dimension, mass_bits, hints)` matches.
    pub fn solve_mass_fast(
        &mut self,
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        algebraic_row_hints: Option<&[Option<f64>]>,
    ) -> Result<Solution, SolveError> {
        let invalid = |msg: String| SolveError::InvalidInput(msg);
        admit(problem, opts).map_err(|refusal| {
            invalid(format!(
                "the fast mass route does not take this request: {}",
                refusal.as_str()
            ))
        })?;
        let n = problem.dimension;
        if n == 0 || y0.len() != n || !y0.iter().all(|v| v.is_finite()) {
            return Err(invalid(
                "the initial state must be finite with one entry per component".into(),
            ));
        }
        if !(t_span.0.is_finite() && t_span.1.is_finite()) || t_span.1 < t_span.0 {
            return Err(invalid("the time span must be finite and ordered".into()));
        }
        let component_atol = match &opts.atol {
            Atol::Scalar(value) => vec![*value; n],
            Atol::Vector(values) => {
                if values.len() != n {
                    return Err(invalid(
                        "the absolute tolerance vector needs one entry per component".into(),
                    ));
                }
                values.clone()
            }
        };
        let adaptive = AdaptiveStepConfig {
            rtol: opts.rtol,
            atol: component_atol.iter().copied().fold(0.0, f64::max),
            initial_step: opts.h0,
            max_attempts: opts.max_steps,
            ..AdaptiveStepConfig::default()
        };
        adaptive
            .validate()
            .map_err(|error| invalid(error.to_string()))?;

        let raw_mass = problem
            .mass
            .as_deref()
            .ok_or_else(|| invalid(MassScaleError::MissingMassMatrix.to_string()))?;
        let key = CacheKey {
            dimension: n,
            mass_bits: raw_mass.iter().map(|v| v.to_bits()).collect(),
            // An explicitly empty hint array must be validated even after a
            // no-hints solve. None and Some([]) are different cache keys.
            hint_bits: algebraic_row_hints.map(|h| h.iter().map(|v| v.map(f64::to_bits)).collect()),
        };

        let hit = self.entry.as_ref().is_some_and(|e| e.key == key);
        if hit {
            self.cache_hits += 1;
        } else {
            self.cache_misses += 1;
            let plan = RowScalePlan::from_mass(n, raw_mass, algebraic_row_hints).map_err(|e| {
                self.invalidate();
                invalid(e.to_string())
            })?;
            let mut scaled_mass = raw_mass.to_vec();
            plan.scale_dense_matrix_in_place(&mut scaled_mass)
                .map_err(|e| {
                    self.invalidate();
                    invalid(e.to_string())
                })?;
            let client = MassDenseLuClient::new(n, &scaled_mass).map_err(|e| {
                self.invalidate();
                invalid(e.to_string())
            })?;
            let mass_is_diag = client.mass_is_diagonal();
            let mass_values: Arc<[f64]> = if mass_is_diag {
                (0..n)
                    .map(|i| scaled_mass[i * n + i])
                    .collect::<Vec<_>>()
                    .into()
            } else {
                scaled_mass.into()
            };
            self.entry = Some(CachedEntry {
                key,
                plan,
                mass_is_diag,
                mass_values,
                client: Arc::new(Mutex::new(client)),
            });
        }

        let entry = self.entry.as_ref().expect("populated entry");
        // Guarantee no stale factor can survive into this run.
        entry
            .client
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .invalidate_factors();

        let scaled_problem = entry
            .plan
            .transform_problem(problem)
            .map_err(|e| invalid(e.to_string()))?;
        let stripped = Problem {
            mass: None,
            ..scaled_problem
        };
        let guard = Arc::new(Guard::default());
        let ode = crate::solve::lowered_driver_problem(&stripped, &guard)?;
        if !ode.has_explicit_jacobian() {
            return Err(invalid(
                "the fast mass route does not take this request: needs-explicit-jacobian".into(),
            ));
        }

        let shared = SharedMassClient {
            mass_is_diag: entry.mass_is_diag,
            mass_values: Arc::clone(&entry.mass_values),
            inner: Arc::clone(&entry.client),
        };
        let driver_error = |error: CoreError| {
            entry
                .client
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .invalidate_factors();
            match guard.fatal() {
                Some(fatal) => SolveError::Driver(format!(
                    "{error}; first fatal {:?} callback error at t = {:e}: {}",
                    fatal.callback, fatal.t, fatal.message
                )),
                None => SolveError::Driver(error.to_string()),
            }
        };

        let (entry_point, fast, partial, segments, driver_work) = if opts.dense_output {
            let (entry_point, result) = match opts.interior_error {
                InteriorError::Off => (
                    ENTRY_MASS_FAST_DENSE,
                    integrate_rodas5p_fast_client_dense_observed(
                        &ode,
                        Box::new(shared),
                        t_span,
                        y0,
                        &adaptive,
                        &component_atol,
                    ),
                ),
                InteriorError::WFilteredEnforce => (
                    ENTRY_MASS_FAST_DENSE_INTERIOR,
                    integrate_rodas5p_fast_client_dense_observed_with_interior(
                        &ode,
                        Box::new(shared),
                        t_span,
                        y0,
                        &adaptive,
                        &component_atol,
                        FastInteriorControl::WFilteredEnforce,
                    ),
                ),
                InteriorError::Enforce => unreachable!("refused by admission"),
            };
            let result = result.map_err(driver_error)?;
            let work = DriverWork::FastDense {
                banded: false,
                jacobian_reuses: result.fast.jacobian_reuses,
                lu: LuRecord::Client,
                band_work: None,
                interior: (&result.interior).into(),
                segments: result.segments.len(),
            };
            (
                entry_point,
                result.fast,
                result.partial,
                Some(Extension::Fast(result.segments)),
                work,
            )
        } else {
            let mut times = vec![t_span.0];
            if t_span.1 > t_span.0 {
                times.push(t_span.1);
            }
            let schedule = OutputSchedule::new(times).map_err(|e| invalid(e.to_string()))?;
            let (fast, partial, _client) = integrate_rodas5p_fast_client_observed_with_atol(
                &ode,
                Box::new(shared),
                t_span,
                y0,
                &adaptive,
                &schedule,
                &component_atol,
            )
            .map_err(driver_error)?;
            let work = DriverWork::Dense {
                jacobian_reuses: fast.jacobian_reuses,
                lu: LuRecord::Client,
            };
            (ENTRY_MASS_FAST_ENDPOINT, fast, partial, None, work)
        };

        let fd = guard.fd_work();
        let driver_counters = fast.observed.counters;
        let mut counters: WorkCounters = driver_counters;
        counters.rhs_calls += fd.rhs_calls;
        counters.rhs_evaluations += fd.rhs_calls;
        counters.jvp_vectors += guard.compressed_jvp_vectors();

        let status = match (guard.fatal(), guard.ceiling_hit()) {
            (Some(fatal), _) => Status::Failed(FailureReason::CallbackFailed {
                callback: fatal.callback,
                t: fatal.t,
                message: fatal.message,
            }),
            (None, Some((ceiling, charged))) => {
                Status::Failed(FailureReason::WorkCeilingReached { ceiling, charged })
            }
            (None, None) if fast.observed.success => Status::Success,
            (None, None) => Status::Failed(workspace_failure_reason(
                partial.as_ref(),
                fast.attempts,
                &adaptive,
            )),
        };

        if status != Status::Success {
            entry
                .client
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .invalidate_factors();
        }

        let stop = partial.as_ref().map(|partial| StopRecord {
            t: partial.t,
            reason: (&partial.reason).into(),
            last_failure: partial.last_failure.as_ref().map(Into::into),
        });
        let (t, y) = match &segments {
            Some(Extension::Fast(segs)) => (
                segs.times().to_vec(),
                (0..=segs.len()).map(|k| segs.state(k).to_vec()).collect(),
            ),
            _ => {
                let (mut t, mut y) = (fast.observed.t, fast.observed.y);
                if let Some(partial) = partial
                    && t.last().is_none_or(|&last| last < partial.t)
                {
                    t.push(partial.t);
                    y.push(partial.y);
                }
                (t, y)
            }
        };

        let mut stats = crate::Rodas5p::empty_stats(&stripped, opts, t_span.0, y0);
        stats.t_span = t_span;
        stats.tier_executed = Tier::Performance;
        stats.route = RouteRecord {
            entry_point,
            driver_id: fast.driver,
            routing: None,
        };
        stats.attempts = fast.attempts;
        stats.accepted_steps = fast.accepted_steps;
        stats.rejected_steps = fast.rejected_steps;
        stats.internal_steps = fast.observed.internal_steps;
        stats.output_clipped_steps = fast.observed.output_clipped_steps;
        stats.counters = (&counters).into();
        stats.driver_counters = (&driver_counters).into();
        stats.driver_work = driver_work;
        stats.finite_difference = fd;
        stats.callbacks = guard.callback_work();
        stats.stop = stop;
        stats.driver_message = fast.observed.message;

        Ok(Solution {
            t,
            y,
            stats,
            status,
            events: Vec::new(),
            splices: Vec::new(),
            extension: segments,
        })
    }
}

fn workspace_failure_reason(
    partial: Option<&DriverPartial>,
    attempts: usize,
    adaptive: &AdaptiveStepConfig,
) -> FailureReason {
    let min_step = adaptive.min_step;
    let budget = FailureReason::MaxStepsReached {
        max_steps: adaptive.max_attempts,
    };
    match partial {
        Some(partial) if partial.reason == DriverStopReason::AttemptBudget => budget,
        Some(partial) => match partial.last_failure {
            Some(AdaptiveFailureKind::LinearSolve) => FailureReason::LinearSolveFailed { min_step },
            Some(AdaptiveFailureKind::NonFinite) => FailureReason::NonFinite { min_step },
            Some(AdaptiveFailureKind::NonlinearSolve) => {
                FailureReason::NonlinearSolveFailed { min_step }
            }
            Some(AdaptiveFailureKind::LocalError) | None => {
                FailureReason::StepSizeTooSmall { min_step }
            }
        },
        None if attempts >= adaptive.max_attempts => budget,
        None => FailureReason::StepSizeTooSmall { min_step },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, Rodas5p, VigilODE};

    #[test]
    fn exhaustive_two_factor_exponents_and_negative_zero() {
        for p in MIN_EXPONENT..=MAX_EXPONENT {
            let x = if p >= -1022 {
                normal_pow2(p)
            } else {
                f64::from_bits(1u64 << (p + 1074))
            };
            assert_eq!(binary_exponent_pos(x), p);
            let plan = RowScalePlan::fixed(&[p]).expect("valid exponent");
            assert_eq!(plan.scale_entry(0, x).unwrap(), 1.0);
            assert_eq!(plan.scale_entry(0, -x).unwrap(), -1.0);
            assert_eq!(plan.unscale_entry(0, 1.0).unwrap().to_bits(), x.to_bits());
            assert_eq!(
                plan.scale_entry(0, -0.0).unwrap().to_bits(),
                (-0.0_f64).to_bits()
            );
        }
        assert!(matches!(
            RowScalePlan::fixed(&[1024]),
            Err(MassScaleError::ExponentOutOfRange { .. })
        ));
        assert!(matches!(
            RowScalePlan::fixed(&[-1075]),
            Err(MassScaleError::ExponentOutOfRange { .. })
        ));
    }

    #[test]
    fn rejects_lossy_and_poisons_buffer() {
        let plan = RowScalePlan::fixed(&[1023]).unwrap();
        let lossy_val = 3.0 * normal_pow2(-52);
        assert!(matches!(
            plan.scale_entry(0, lossy_val),
            Err(MassScaleError::LossyOrIrreversibleTransform { row: 0 })
        ));
        let mut buf = [lossy_val];
        assert!(plan.scale_vector_in_place(&mut buf).is_err());
        assert!(buf[0].is_nan());
    }

    #[test]
    fn algebraic_zero_row_requires_hint_and_preserves_problem_settings() {
        assert!(matches!(
            RowScalePlan::from_mass(1, &[0.0], None),
            Err(MassScaleError::ZeroMassAndHintRow { row: 0 })
        ));
        let p = Problem::new(2, |_t, y, dy| {
            dy[0] = -2.0_f64.powi(1023) * y[0];
            dy[1] = 2.0_f64.powi(-900) * (y[0] - y[1]);
            Ok(())
        })
        .mass(vec![2.0_f64.powi(1023), 0.0, 0.0, 0.0])
        .autonomous()
        .event(|_t, y| y[0] - 0.5, Direction::Down)
        .invariant("sum", |y| y[0] + y[1]);

        let plan = RowScalePlan::from_mass(
            2,
            p.mass_matrix().unwrap(),
            Some(&[None, Some(2.0_f64.powi(-900))]),
        )
        .expect("plan with algebraic hint");
        assert_eq!(plan.exponents(), &[1023, -900]);
        let transformed = plan.transform_problem(&p).expect("transform");
        assert!(transformed.is_autonomous());
        assert_eq!(transformed.events.len(), 1);
        assert_eq!(transformed.invariants().len(), 1);
        assert_eq!(transformed.mass_matrix().unwrap(), &[1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn producer_prescaled_problem_avoids_prior_underflow() {
        // Producer natively scales M = mu, F = mu/4 by 2^{1074} -> M' = 1, F' = 0.25.
        let plan = RowScalePlan::fixed(&[-1074]).unwrap();
        let prescaled = plan
            .build_prescaled_problem(
                vec![1.0],
                Arc::new(|_t, _y, dy| {
                    dy[0] = 0.25;
                    Ok(())
                }),
                Some(Arc::new(|_t, _y, jac| {
                    jac[0] = 0.0;
                    Ok(())
                })),
                None,
                true,
            )
            .expect("prescaled");
        let h = 2.0_f64.powi(-16);
        let opts = Options {
            h0: h,
            rtol: 1e-6,
            atol: Atol::Scalar(1e-12),
            max_steps: 8,
            ..Options::default()
        };
        let sol = Rodas5p::solve(&prescaled, (0.0, h), &[0.0], &opts).unwrap();
        assert!(sol.is_success());
        assert!((sol.final_state().unwrap()[0] - 0.25 * h).abs() < 1e-18);
    }

    #[test]
    fn reusable_workspace_caches_and_recovers_after_failure() {
        let h = 2.0_f64.powi(-16);
        let opts = Options {
            h0: h,
            rtol: 1e-6,
            atol: Atol::Scalar(1e-12),
            max_steps: 8,
            ..Options::default()
        };
        let a = f64::from_bits(2);
        let good = Problem::new(2, move |_t, _y, dy| {
            dy[0] = a;
            dy[1] = a;
            Ok(())
        })
        .autonomous()
        .mass(vec![a, 0.0, 0.0, a])
        .jacobian(Jacobian::dense(|_t, _y, jac| {
            jac.fill(0.0);
            Ok(())
        }));

        let bad_cb = Problem::new(2, |_t, _y, dy| {
            dy[0] = f64::INFINITY;
            dy[1] = 0.0;
            Ok(())
        })
        .autonomous()
        .mass(vec![a, 0.0, 0.0, a])
        .jacobian(Jacobian::dense(|_t, _y, jac| {
            jac.fill(0.0);
            Ok(())
        }));

        let mut ws = RowScaledMassWorkspace::new();
        let s1 = ws
            .solve_mass_fast(&good, (0.0, h), &[0.0, 0.0], &opts, None)
            .unwrap();
        assert!(s1.is_success());
        assert_eq!(ws.cache_misses(), 1);
        assert_eq!(ws.cache_hits(), 0);

        let s_bad = ws
            .solve_mass_fast(&bad_cb, (0.0, h), &[0.0, 0.0], &opts, None)
            .unwrap();
        assert!(!s_bad.is_success());
        assert_eq!(ws.cache_hits(), 1);

        let s2 = ws
            .solve_mass_fast(&good, (0.0, h), &[0.0, 0.0], &opts, None)
            .unwrap();
        assert!(s2.is_success());
        assert_eq!(ws.cache_hits(), 2);
        let s_direct =
            VigilODE::solve_mass_fast_row_scaled(&good, (0.0, h), &[0.0, 0.0], &opts).unwrap();
        assert_eq!(
            s2.final_state().unwrap()[0].to_bits(),
            s_direct.final_state().unwrap()[0].to_bits()
        );
    }
}
