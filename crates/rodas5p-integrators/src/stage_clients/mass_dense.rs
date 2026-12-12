//! Dense mass-matrix stage client (referee loop 2026-12-07, node RL-C2).
//!
//! [`MassDenseLuClient`] runs the protected fast RODAS5P client driver on
//! `M y' = f(t, y)` with a constant, possibly singular mass matrix `M`. The
//! client owns `J`, the stage matrix `W = M/(h gamma) - J` and its LU, and it
//! reports `M` to the driver through [`StageLinearSystem::stage_mass`]. With
//! that report the driver forms the mass-form stage right-hand side
//!
//! ```text
//! W u_i = f(t + c_i h, y + sum_j a_ij u_j) + M sum_j (c_ij / h) u_j + h gamma_i f_t
//! ```
//!
//! (Hairer and Wanner, *Solving ODEs II*, IV.7, eq. (7.25) in the
//! transformed variables of the fast driver) and the W-filtered interior
//! estimate with the defect `(h/2) (M P'(t_m) - f(P(t_m)))`. The stage
//! equations, the embedded estimate and the interior estimate are those of
//! the sequential mass route (`sequential.rs`, `dense_output_v2.rs`); only
//! the driver, its storage and its order of floating-point operations
//! differ, so the two routes agree to rounding per step, not bit for bit.
//!
//! The problem passed to the driver keeps `mass_matrix = None`: the driver's
//! own run validation refuses a problem-level mass, and this client is the
//! single owner of `M`. A client that returns `None` from `stage_mass`
//! (every other client) keeps the identity-mass arithmetic bit for bit.
//!
//! A diagonal `M` is stored as its diagonal and applied entry by entry in the
//! driver's own summation order; with the identity diagonal the run is bit
//! for bit the run of [`crate::stage_clients::DenseLuStageClient`] in
//! [`crate::stage_clients::DenseLuMode::InPlace`].
//!
//! Scope: a dense Jacobian provider ([`OdeProblem::dense_jacobian_into`]),
//! index at most one (the pencil `M/(h gamma) - J` must be nonsingular for the
//! steps taken), consistent initial values. Allocation: every buffer —
//! including the `faer` LU matrix, permutation vectors, aligned RHS buffer,
//! and factorization/solve scratch for orders above
//! [`RODAS5P_FAST_SMALL_LU_MAX`] — is allocated in [`MassDenseLuClient::new`],
//! so [`StageLinearSystem::factor`] and [`StageLinearSystem::solve_in_place`]
//! perform zero heap allocations for every order `n`.

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::lu::partial_pivoting::{factor as faer_lu_factor, solve as faer_lu_solve};
use faer::perm::PermRef;
use faer::{Conj, Mat, Par};
use rodas5p_core::{CoreError, CoreResult, DenseMatrix, WorkCounters};

use crate::{OdeProblem, RODAS5P_FAST_SMALL_LU_MAX, StageLinearSystem, lu_research};

/// Identifier of the mass-form dense stage client in run records.
pub const MASS_DENSE_LU_CLIENT_ID: &str = "mass-dense-lu-v1";

/// The constant mass matrix of a client's stage operator `M/(h gamma) - J`,
/// as the fast driver reads it once when the client workspace is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StageMass<'a> {
    /// `M = diag(d)`: `d` has one entry per component.
    Diagonal(&'a [f64]),
    /// Row-major dense `M` with `dimension * dimension` entries.
    Dense(&'a [f64]),
    /// Row-major banded `M` with `dimension * (lower + upper + 1)` entries:
    /// row `i`, column `j` (`i - lower <= j <= i + upper`) sits at
    /// `i * (lower + upper + 1) + (j + lower - i)`. Out-of-matrix padding entries
    /// must be finite and are ignored in matrix-vector products.
    Banded {
        /// Lower half-bandwidth of `M`.
        lower: usize,
        /// Upper half-bandwidth of `M`.
        upper: usize,
        /// Row-major band storage (`dimension * (lower + upper + 1)` entries).
        values: &'a [f64],
    },
    /// Compressed sparse column (CSC) `M` of order `dimension`, with strictly
    /// increasing row indices per column (`0 <= row < dimension`) and
    /// `col_ptr.len() == dimension + 1`.
    SparseCsc {
        /// Column pointers (`dimension + 1` entries, `col_ptr[0] == 0`).
        col_ptr: &'a [usize],
        /// Row indices (`col_ptr[dimension]` entries).
        row_idx: &'a [usize],
        /// Nonzero values aligned with `row_idx`.
        values: &'a [f64],
    },
}

/// Owned storage of a validated mass matrix.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MassStore {
    Diagonal(Vec<f64>),
    Dense(Vec<f64>),
    Banded {
        lower: usize,
        upper: usize,
        values: Vec<f64>,
    },
    SparseCsc {
        col_ptr: Vec<usize>,
        row_idx: Vec<usize>,
        values: Vec<f64>,
    },
}

impl MassStore {
    /// Copy and validate a client's mass report for order `n`.
    pub(crate) fn from_report(n: usize, report: StageMass<'_>) -> CoreResult<Self> {
        match report {
            StageMass::Diagonal(d) => {
                if d.len() != n {
                    return Err(CoreError::Dimension(format!(
                        "the diagonal stage mass has {} entries for order {n}",
                        d.len()
                    )));
                }
                if !d.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                Ok(Self::Diagonal(d.to_vec()))
            }
            StageMass::Dense(m) => {
                if n.checked_mul(n) != Some(m.len()) {
                    return Err(CoreError::Dimension(format!(
                        "the dense stage mass has {} entries for order {n}",
                        m.len()
                    )));
                }
                if !m.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                Ok(Self::Dense(m.to_vec()))
            }
            StageMass::Banded {
                lower,
                upper,
                values,
            } => {
                if n == 0 || lower >= n || upper >= n {
                    return Err(CoreError::InvalidInput(format!(
                        "the banded stage mass ({lower}, {upper}) does not lie inside order {n}"
                    )));
                }
                let expected = lower
                    .checked_add(upper)
                    .and_then(|w| w.checked_add(1))
                    .and_then(|w| n.checked_mul(w));
                if expected != Some(values.len()) {
                    return Err(CoreError::Dimension(format!(
                        "the banded stage mass has {} entries for order {n} with band ({lower}, {upper})",
                        values.len()
                    )));
                }
                if !values.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                let width = lower + upper + 1;
                let mut owned = values.to_vec();
                // Zero out-of-matrix padding so callers can accumulate whole band rows safely.
                for i in 0..n {
                    let row = &mut owned[i * width..(i + 1) * width];
                    if i < lower {
                        row[..lower - i].fill(0.0);
                    }
                    if i + upper >= n {
                        let valid_end = lower + (n - 1 - i) + 1;
                        row[valid_end..].fill(0.0);
                    }
                }
                Ok(Self::Banded {
                    lower,
                    upper,
                    values: owned,
                })
            }
            StageMass::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                if n == 0 || col_ptr.len() != n + 1 {
                    return Err(CoreError::Dimension(format!(
                        "the sparse CSC stage mass has {} col_ptr entries for order {n}",
                        col_ptr.len()
                    )));
                }
                if col_ptr[0] != 0 || col_ptr[n] != row_idx.len() || row_idx.len() != values.len() {
                    return Err(CoreError::Dimension(
                        "the sparse CSC stage mass col_ptr/row_idx/values lengths do not match"
                            .into(),
                    ));
                }
                for j in 0..n {
                    let start = col_ptr[j];
                    let end = col_ptr[j + 1];
                    if start > end || end > row_idx.len() {
                        return Err(CoreError::InvalidInput(
                            "the sparse CSC stage mass has non-monotone col_ptr".into(),
                        ));
                    }
                    let mut prev_row: Option<usize> = None;
                    for &row in &row_idx[start..end] {
                        if row >= n {
                            return Err(CoreError::Dimension(format!(
                                "the sparse CSC stage mass row index {row} is out of bounds for order {n}"
                            )));
                        }
                        if prev_row.is_some_and(|prev| row <= prev) {
                            return Err(CoreError::InvalidInput(
                                "the sparse CSC stage mass rows must be strictly increasing per column"
                                    .into(),
                            ));
                        }
                        prev_row = Some(row);
                    }
                }
                if !values.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                Ok(Self::SparseCsc {
                    col_ptr: col_ptr.to_vec(),
                    row_idx: row_idx.to_vec(),
                    values: values.to_vec(),
                })
            }
        }
    }

    /// `out = M x` (zero heap allocations).
    pub(crate) fn product_into(&self, x: &[f64], out: &mut [f64]) {
        match self {
            Self::Diagonal(d) => {
                for ((o, m), v) in out.iter_mut().zip(d).zip(x) {
                    *o = m * v;
                }
            }
            Self::Dense(m) => {
                let n = x.len();
                for (o, row) in out.iter_mut().zip(m.chunks_exact(n)) {
                    *o = row.iter().zip(x).map(|(a, b)| a * b).sum();
                }
            }
            Self::Banded {
                lower,
                upper,
                values,
            } => {
                let n = x.len();
                let width = *lower + *upper + 1;
                for (i, (o, row)) in out.iter_mut().zip(values.chunks_exact(width)).enumerate() {
                    let j_start = i.saturating_sub(*lower);
                    let j_end = (i + *upper).min(n - 1);
                    let mut sum = 0.0;
                    for j in j_start..=j_end {
                        sum += row[j + *lower - i] * x[j];
                    }
                    *o = sum;
                }
            }
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                out.fill(0.0);
                for (j, &xj) in x.iter().enumerate() {
                    for pos in col_ptr[j]..col_ptr[j + 1] {
                        out[row_idx[pos]] += values[pos] * xj;
                    }
                }
            }
        }
    }

    /// `out += M x` (zero heap allocations).
    pub(crate) fn add_product_into(&self, x: &[f64], out: &mut [f64]) {
        match self {
            Self::Diagonal(d) => {
                for ((o, m), v) in out.iter_mut().zip(d).zip(x) {
                    *o += m * v;
                }
            }
            Self::Dense(m) => {
                let n = x.len();
                for (o, row) in out.iter_mut().zip(m.chunks_exact(n)) {
                    *o += row.iter().zip(x).map(|(a, b)| a * b).sum::<f64>();
                }
            }
            Self::Banded {
                lower,
                upper,
                values,
            } => {
                let n = x.len();
                let width = *lower + *upper + 1;
                for (i, (o, row)) in out.iter_mut().zip(values.chunks_exact(width)).enumerate() {
                    let j_start = i.saturating_sub(*lower);
                    let j_end = (i + *upper).min(n - 1);
                    let mut sum = 0.0;
                    for j in j_start..=j_end {
                        sum += row[j + *lower - i] * x[j];
                    }
                    *o += sum;
                }
            }
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                for (j, &xj) in x.iter().enumerate() {
                    for pos in col_ptr[j]..col_ptr[j + 1] {
                        out[row_idx[pos]] += values[pos] * xj;
                    }
                }
            }
        }
    }

    pub(crate) fn report(&self) -> StageMass<'_> {
        match self {
            Self::Diagonal(d) => StageMass::Diagonal(d),
            Self::Dense(m) => StageMass::Dense(m),
            Self::Banded {
                lower,
                upper,
                values,
            } => StageMass::Banded {
                lower: *lower,
                upper: *upper,
                values,
            },
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => StageMass::SparseCsc {
                col_ptr,
                row_idx,
                values,
            },
        }
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        match self {
            Self::Diagonal(d) => d.capacity() * std::mem::size_of::<f64>(),
            Self::Dense(m) => m.capacity() * std::mem::size_of::<f64>(),
            Self::Banded { values, .. } => values.capacity() * std::mem::size_of::<f64>(),
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                col_ptr.capacity() * std::mem::size_of::<usize>()
                    + row_idx.capacity() * std::mem::size_of::<usize>()
                    + values.capacity() * std::mem::size_of::<f64>()
            }
        }
    }
}

/// Preallocated in-place partial-pivoting LU storage for `n > RODAS5P_FAST_SMALL_LU_MAX`.
/// Uses the same faer algorithm and parameters as `LuFactorization::new` /
/// `LuFactorization::solve_in_place_with_workspace` with explicit `Par::Seq`
/// (matching `DenseLuReuseStageClient` and `SparseLuStageClient`, per owner decision
/// `OQ-7(a)`), preventing `spindle::with_lock` heap allocations when downstream crates
/// enable `faer/rayon` via Cargo feature unification while staying bit-identical in the
/// `vigilode` workspace and under single-threaded execution.
struct FaerInPlaceLu {
    par: Par,
    lu: Mat<f64>,
    perm_forward: Vec<usize>,
    perm_inverse: Vec<usize>,
    factor_scratch: MemBuffer,
    rhs: Mat<f64>,
    solve_scratch: MemBuffer,
    factored: bool,
}

impl FaerInPlaceLu {
    fn new(n: usize) -> Self {
        let par = Par::Seq;
        let factor_req =
            faer_lu_factor::lu_in_place_scratch::<usize, f64>(n, n, par, Default::default());
        let solve_req = faer_lu_solve::solve_in_place_scratch::<usize, f64>(n, 1, par);
        Self {
            par,
            lu: Mat::zeros(n, n),
            perm_forward: vec![0; n],
            perm_inverse: vec![0; n],
            factor_scratch: MemBuffer::new(factor_req),
            rhs: Mat::zeros(n, 1),
            solve_scratch: MemBuffer::new(solve_req),
            factored: false,
        }
    }

    fn assemble_and_factor(
        &mut self,
        n: usize,
        mass: &MassStore,
        jacobian: &DenseMatrix,
        inv_h_gamma: f64,
    ) -> CoreResult<()> {
        self.factored = false;
        let jac = jacobian.as_slice();
        match mass {
            MassStore::Diagonal(d) => {
                for (j, &diag_m) in d.iter().enumerate() {
                    let col = self.lu.col_as_slice_mut(j);
                    for (i, w_ij) in col.iter_mut().enumerate() {
                        *w_ij = -jac[i * n + j];
                    }
                    col[j] += diag_m * inv_h_gamma;
                }
            }
            MassStore::Dense(m) => {
                for j in 0..n {
                    let col = self.lu.col_as_slice_mut(j);
                    for (i, w_ij) in col.iter_mut().enumerate() {
                        let idx = i * n + j;
                        *w_ij = m[idx] * inv_h_gamma - jac[idx];
                    }
                }
            }
            MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
            }
        }
        // A finite right hand side divided by an infinite pivot can yield
        // a finite zero. Reject before calling LU on unrepresentable W.
        for j in 0..n {
            if !self.lu.col_as_slice(j).iter().all(|x| x.is_finite()) {
                return Err(CoreError::LinearSolve(
                    "mass W overflow during assembly".into(),
                ));
            }
        }
        faer_lu_factor::lu_in_place(
            self.lu.as_mut(),
            &mut self.perm_forward,
            &mut self.perm_inverse,
            self.par,
            MemStack::new(&mut self.factor_scratch),
            Default::default(),
        );
        // Elimination growth can overflow even when every input was finite.
        // Keep the factor invalid on every error, including a failed refactor.
        for j in 0..n {
            let col = self.lu.col_as_slice(j);
            if col[j] == 0.0 || !col.iter().all(|x| x.is_finite()) {
                return Err(CoreError::LinearSolve(
                    "invalid mass LU factor or zero pivot".into(),
                ));
            }
        }
        self.factored = true;
        Ok(())
    }

    fn solve_in_place(&mut self, n: usize, b: &mut [f64]) -> CoreResult<()> {
        if !self.factored {
            return Err(not_factored());
        }
        if !b.iter().all(|x| x.is_finite()) {
            return Err(CoreError::NonFinite("LU RHS contains NaN/Inf".into()));
        }
        self.rhs.col_as_slice_mut(0).copy_from_slice(b);
        let perm = PermRef::new_checked(&self.perm_forward, &self.perm_inverse, n);
        faer_lu_solve::solve_in_place_with_conj(
            self.lu.as_ref(),
            self.lu.as_ref(),
            perm,
            Conj::No,
            self.rhs.as_mut(),
            self.par,
            MemStack::new(&mut self.solve_scratch),
        );
        b.copy_from_slice(self.rhs.col_as_slice(0));
        if b.iter().all(|v| v.is_finite()) {
            Ok(())
        } else {
            Err(CoreError::LinearSolve("LU produced NaN/Inf".into()))
        }
    }

    fn factor_bits(&self, n: usize) -> Option<(Vec<u64>, Vec<usize>, Vec<usize>)> {
        if !self.factored {
            return None;
        }
        let mut bits = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                bits.push(self.lu[(i, j)].to_bits());
            }
        }
        Some((bits, self.perm_forward.clone(), self.perm_inverse.clone()))
    }
}

/// The dense Jacobian, `W = M/(h gamma) - J` and its LU for a constant mass
/// matrix. See the module documentation.
pub struct MassDenseLuClient {
    n: usize,
    mass: MassStore,
    /// The Jacobian at the last linearized state.
    jacobian: DenseMatrix,
    /// Row-major `W` and in-place factors for small orders (`n <= RODAS5P_FAST_SMALL_LU_MAX`).
    w: DenseMatrix,
    pivots: Vec<usize>,
    row_end: Vec<usize>,
    l_start: Vec<usize>,
    in_place: bool,
    in_place_factored: bool,
    faer_in_place: Option<FaerInPlaceLu>,
}

impl MassDenseLuClient {
    /// A client of order `n` for the row-major mass matrix `mass`
    /// (`n * n` finite entries; it may be singular). A matrix whose
    /// off-diagonal entries are all exactly zero is stored as its diagonal.
    pub fn new(n: usize, mass: &[f64]) -> CoreResult<Self> {
        let addressable = n
            .checked_mul(n)
            .filter(|len| *len <= isize::MAX as usize / std::mem::size_of::<f64>());
        let Some(entries) = addressable.filter(|_| n > 0) else {
            return Err(CoreError::InvalidInput(format!(
                "the mass stage client needs a positive addressable order, got {n}"
            )));
        };
        if mass.len() != entries {
            return Err(CoreError::Dimension(format!(
                "the mass matrix has {} entries for order {n}",
                mass.len()
            )));
        }
        let diagonal = mass
            .iter()
            .enumerate()
            .all(|(k, v)| k / n == k % n || *v == 0.0);
        let store = if diagonal {
            MassStore::from_report(
                n,
                StageMass::Diagonal(&(0..n).map(|i| mass[i * n + i]).collect::<Vec<_>>()),
            )?
        } else {
            MassStore::from_report(n, StageMass::Dense(mass))?
        };
        let in_place = n <= RODAS5P_FAST_SMALL_LU_MAX;
        let extents = if in_place { n } else { 0 };
        Ok(Self {
            n,
            mass: store,
            jacobian: DenseMatrix::zeros(n, n),
            w: DenseMatrix::zeros(extents, extents),
            pivots: vec![0; extents],
            row_end: vec![0; extents],
            l_start: vec![n; extents],
            in_place,
            in_place_factored: false,
            faer_in_place: (!in_place).then(|| FaerInPlaceLu::new(n)),
        })
    }

    /// Whether the mass matrix is stored as a diagonal.
    pub fn mass_is_diagonal(&self) -> bool {
        matches!(self.mass, MassStore::Diagonal(_))
    }

    /// The Jacobian at the last linearized state (zero before the first).
    pub fn jacobian(&self) -> &DenseMatrix {
        &self.jacobian
    }

    /// Read-only snapshot of the faer `L\U` factor bits (row-major `u64` IEEE-754
    /// representation) and row permutations for `n > RODAS5P_FAST_SMALL_LU_MAX`.
    /// Returns `None` for small in-place orders or before the first factorization.
    pub fn faer_factor_bits(&self) -> Option<(Vec<u64>, Vec<usize>, Vec<usize>)> {
        if self.in_place {
            return None;
        }
        self.faer_in_place
            .as_ref()
            .and_then(|lu| lu.factor_bits(self.n))
    }
}

impl StageLinearSystem for MassDenseLuClient {
    fn dimension(&self) -> usize {
        self.n
    }

    /// The dense Jacobian at `(t, y)`; the driver has charged the build, so
    /// the count is put back to the driver's, as in the dense reference
    /// client.
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let charged_by_driver = counters.jacobian_builds;
        let built = problem.dense_jacobian_into(t, y, &mut self.jacobian, counters);
        counters.jacobian_builds = charged_by_driver;
        built
    }

    /// `W = M/(h gamma) - J` and its LU. With a diagonal mass the assembly is
    /// "negate `J`, add `m_i / (h gamma)` to the diagonal", the dense
    /// reference client's order of operations.
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        let n = self.n;
        self.in_place_factored = false;
        counters.direct_factorizations += 1;
        if self.in_place {
            let target = self.w.as_mut_slice();
            match &self.mass {
                MassStore::Diagonal(d) => {
                    for (w, j) in target.iter_mut().zip(self.jacobian.as_slice()) {
                        *w = -j;
                    }
                    for (i, m) in d.iter().enumerate() {
                        target[i * n + i] += m * inv_h_gamma;
                    }
                }
                MassStore::Dense(m) => {
                    for ((w, j), mass) in target.iter_mut().zip(self.jacobian.as_slice()).zip(m) {
                        *w = mass * inv_h_gamma - j;
                    }
                }
                MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                    unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
                }
            }
            for (i, row) in target.chunks_exact(n).enumerate() {
                let last = row.iter().rposition(|v| *v != 0.0).unwrap_or(0);
                self.row_end[i] = last.max(i);
                self.l_start[i] = n;
            }
            lu_research::zero_skipping(
                target,
                n,
                &mut self.pivots,
                &mut self.row_end,
                &mut self.l_start,
            )?;
            self.in_place_factored = true;
        } else if let Some(faer) = self.faer_in_place.as_mut() {
            faer.assemble_and_factor(n, &self.mass, &self.jacobian, inv_h_gamma)?;
        }
        Ok(())
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        if b.len() != self.n {
            return Err(CoreError::Dimension(
                "mass stage solve shape mismatch".into(),
            ));
        }
        counters.direct_solve_calls += 1;
        if self.in_place {
            if !self.in_place_factored {
                return Err(not_factored());
            }
            lu_research::solve(
                self.w.as_slice(),
                self.n,
                &self.pivots,
                &self.row_end,
                &self.l_start,
                b,
            );
            Ok(())
        } else {
            let Some(faer) = self.faer_in_place.as_mut() else {
                return Err(not_factored());
            };
            faer.solve_in_place(self.n, b)
        }
    }

    fn stage_mass(&self) -> Option<StageMass<'_>> {
        Some(self.mass.report())
    }
}

fn not_factored() -> CoreError {
    CoreError::LinearSolve("the mass stage client has no factors of W".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_detection_and_products() {
        let diag = MassDenseLuClient::new(3, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
            .expect("diagonal mass");
        assert!(diag.mass_is_diagonal());
        assert_eq!(
            diag.stage_mass(),
            Some(StageMass::Diagonal(&[1.0, 1.0, 0.0]))
        );
        let dense = MassDenseLuClient::new(2, &[2.0, 1.0, 0.0, 3.0]).expect("dense mass");
        assert!(!dense.mass_is_diagonal());
        let mut out = [0.0; 2];
        dense.mass.product_into(&[1.0, -1.0], &mut out);
        assert_eq!(out, [1.0, -3.0]);
    }

    #[test]
    fn refuses_bad_shapes_and_values() {
        assert!(MassDenseLuClient::new(0, &[]).is_err());
        assert!(MassDenseLuClient::new(2, &[1.0, 0.0, 0.0]).is_err());
        assert!(MassDenseLuClient::new(1, &[f64::NAN]).is_err());
        assert!(MassStore::from_report(2, StageMass::Diagonal(&[1.0])).is_err());
        assert!(MassStore::from_report(2, StageMass::Dense(&[1.0, 2.0])).is_err());
    }

    #[test]
    fn factor_and_solve_the_pencil() {
        // M = [[2, 1], [0, 0]] (singular), J = [[-1, 0], [1, -1]], 1/(h gamma) = 4:
        // W = [[9, 4], [-1, 1]], W x = [13, 0] has x = [1, 1].
        let mut client = MassDenseLuClient::new(2, &[2.0, 1.0, 0.0, 0.0]).expect("mass");
        client
            .jacobian
            .as_mut_slice()
            .copy_from_slice(&[-1.0, 0.0, 1.0, -1.0]);
        let mut counters = WorkCounters::default();
        client.factor(4.0, &mut counters).expect("factor");
        let mut b = [13.0, 0.0];
        client.solve_in_place(&mut b, &mut counters).expect("solve");
        assert!((b[0] - 1.0).abs() < 1e-14 && (b[1] - 1.0).abs() < 1e-14);
        assert_eq!(counters.direct_factorizations, 1);
        assert_eq!(counters.direct_solve_calls, 1);
    }
}
