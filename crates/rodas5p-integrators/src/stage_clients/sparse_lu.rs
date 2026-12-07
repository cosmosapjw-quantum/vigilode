//! Sparse direct stage client (loop node V11, reserved there; implemented by
//! research run `research/unified_combination_referee_20261201`, node UC-C5).
//!
//! [`SparseLuStageClient`] serves the stage systems `W x = b`,
//! `W = I/(h gamma) - J`, of the protected fast RODAS5P driver
//! ([`crate::integrate_rodas5p_fast_client_observed_with_atol`]) from a sparse
//! LU of `W` on a declared [`SparsityPattern`]. It is the direct route for a
//! Jacobian that is neither narrow-banded nor separable, such as a
//! variable-coefficient operator on a grid in two or three dimensions.
//!
//! * **Linearization.** The Jacobian on the pattern is read from products of
//!   the problem's JVP callback, one per Curtis-Powell-Reid group of columns
//!   ([`colour_columns`]): no two columns of a group share a row of the
//!   pattern, so the product by the sum of their unit vectors returns every
//!   one of them. The entries are values of the JVP, not difference
//!   quotients. `colours` products per linearization, whatever the order.
//! * **Factorization.** [`SparseDirectSolver`] (faer's sparse LU with
//!   partial pivoting). The symbolic analysis is done once, in
//!   [`SparseLuStageClient::new`]; every `factor` is a numeric
//!   refactorization on the same pattern. [`SparseLuStageClient::with_path`]
//!   states the numeric path of that LU ([`SparseLuPath`]); on grid operators
//!   below about ten thousand unknowns the library's own selection is the
//!   slower one (finding K2b of the same run).
//! * **A violated pattern fails closed where it can be seen.** A row that no
//!   column of a group declares must come back exactly zero from that
//!   group's product; otherwise the run ends with
//!   [`CoreError::InvalidInput`]. An undeclared entry in a row that another
//!   column of the same group does declare cannot be seen by this check
//!   (the two contributions are added by the product); the declaration is
//!   the caller's statement, as for [`super::assembly`].
//!
//! Counters: `jvp_calls` and `jvp_vectors` once per product, charged before
//! the callback; `direct_factorizations` once per `factor` and
//! `direct_solve_calls` once per solve, charged before the kernel runs, so
//! the work of a failed call stays charged. The driver charges
//! `jacobian_builds` and `linear_solves`.
//!
//! The client retains symbolic data and selected work buffers after construction.
//! Numeric LU refactorization may allocate and free temporary storage even after
//! warmup. No allocation-free attempt or real-time guarantee is made.
//!
//! Nothing here is selected by default.

use std::sync::{Arc, Mutex, PoisonError};

use rodas5p_core::{CoreError, CoreResult, SparseDirectSolver, WorkCounters, safe_l2};
pub use rodas5p_core::{SparseLuPath, SparseSymbolicReport};
use serde::Serialize;

use super::StageMass;
use super::assembly::{SparsityPattern, colour_columns, colouring_is_valid};
use super::mass_dense::MassStore;
use crate::problem::JvpFn;
use crate::{OdeProblem, StageLinearSystem};

/// Identifier of [`SparseLuStageClient`] for run records.
pub const SPARSE_LU_CLIENT_ID: &str = "rodas5p-fast-client-sparse-lu-coloured-jvp-v1";

/// The sparse Jacobian on a declared pattern, `W` and its sparse LU, owned by
/// a client of the protected fast driver. See the module documentation.
pub struct SparseLuStageClient {
    n: usize,
    /// Compressed columns of `W`: the declared pattern and every diagonal
    /// entry, rows increasing in each column.
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    /// Whether a stored entry belongs to the declared Jacobian pattern (an
    /// added diagonal entry does not, and its Jacobian value stays zero).
    declared: Vec<bool>,
    /// Position of the diagonal entry of every column.
    diagonal: Vec<usize>,
    /// The columns of every colour group.
    groups: Vec<Vec<usize>>,
    /// Jacobian values on the stored entries, at the last linearized state.
    jacobian: Vec<f64>,
    /// Values of `W` handed to the factorization.
    w: Vec<f64>,
    seed: Vec<f64>,
    product: Vec<f64>,
    /// `covered[i] == g` while row `i` is declared by a column of group `g`.
    covered: Vec<usize>,
    solver: SparseDirectSolver,
    factored: bool,
    /// Optional constant mass matrix (`Diagonal` or `SparseCsc` inside the client's CSC pattern).
    mass: Option<MassStore>,
    /// Pre-indexed `(w_slot, m_val)` pairs for `StageMass::SparseCsc`.
    mass_positions: Vec<(usize, f64)>,
}

impl SparseLuStageClient {
    /// A client for Jacobians inside `pattern`. Runs the colouring and the
    /// symbolic analysis of the LU; refuses an order that the solver refuses.
    /// The numeric path of the LU is the library's own selection.
    pub fn new(pattern: &SparsityPattern) -> CoreResult<Self> {
        Self::with_path(pattern, SparseLuPath::LibraryDefault)
    }

    /// As [`Self::new`], with the numeric path of the LU stated by the
    /// caller. [`SparseLuPath::LibraryDefault`] is [`Self::new`], bit for bit.
    /// Another path takes the same steps and charges the same counters; the
    /// states agree up to the rounding of the elimination.
    pub fn with_path(pattern: &SparsityPattern, path: SparseLuPath) -> CoreResult<Self> {
        Self::with_optional_colouring(pattern, path, None)
    }

    /// Explicit compressed-JVP seed plan. Check length, compact group labels
    /// and structural orthogonality against the actual declared pattern.
    /// As with greedy assembly, the caller must provide a true sparsity
    /// declaration and an exact, deterministic linear JVP. Changing groups
    /// can change detection of undeclared dependencies; it does not certify
    /// an invalid sparsity declaration or a nonlinear/stateful JVP.
    pub fn with_colouring(
        pattern: &SparsityPattern,
        path: SparseLuPath,
        colour: &[usize],
    ) -> CoreResult<Self> {
        Self::with_optional_colouring(pattern, path, Some(colour))
    }

    fn with_optional_colouring(
        pattern: &SparsityPattern,
        path: SparseLuPath,
        provided: Option<&[usize]>,
    ) -> CoreResult<Self> {
        let n = pattern.n();
        let explicit_count = if let Some(colour) = provided {
            if colour.len() != n
                || colour.iter().any(|&c| c >= n)
                || !colouring_is_valid(pattern, colour)
            {
                return Err(CoreError::InvalidInput(
                    "invalid compressed JVP colour plan".into(),
                ));
            }
            let count = 1 + *colour.iter().max().expect("nonempty pattern");
            let mut used = vec![false; count];
            for &g in colour {
                used[g] = true;
            }
            if used.iter().any(|&u| !u) {
                return Err(CoreError::InvalidInput(
                    "noncompact compressed JVP colour plan".into(),
                ));
            }
            Some(count)
        } else {
            None
        };
        let mut columns: Vec<Vec<(usize, bool)>> = vec![Vec::new(); n];
        for i in 0..n {
            for &j in pattern.row(i) {
                columns[j].push((i, true));
            }
        }
        for (j, column) in columns.iter_mut().enumerate() {
            // rows were pushed in increasing order
            if let Err(position) = column.binary_search_by_key(&j, |&(row, _)| row) {
                column.insert(position, (j, false));
            }
        }
        let mut col_ptr = Vec::with_capacity(n + 1);
        let stored: usize = columns.iter().map(Vec::len).sum();
        let (mut row_idx, mut declared) = (Vec::with_capacity(stored), Vec::with_capacity(stored));
        let mut diagonal = Vec::with_capacity(n);
        col_ptr.push(0);
        for (j, column) in columns.iter().enumerate() {
            for &(row, is_declared) in column {
                if row == j {
                    diagonal.push(row_idx.len());
                }
                row_idx.push(row);
                declared.push(is_declared);
            }
            col_ptr.push(row_idx.len());
        }
        let generated;
        let (colour, count) = if let Some(provided) = provided {
            (provided, explicit_count.expect("validated explicit plan"))
        } else {
            generated = colour_columns(pattern);
            (generated.0.as_slice(), generated.1)
        };
        let mut groups = vec![Vec::new(); count];
        for (j, &g) in colour.iter().enumerate() {
            groups[g].push(j);
        }
        let solver = SparseDirectSolver::try_new_symbolic_with_path(n, &col_ptr, &row_idx, path)?;
        Ok(Self {
            n,
            jacobian: vec![0.0; stored],
            w: vec![0.0; stored],
            col_ptr,
            row_idx,
            declared,
            diagonal,
            groups,
            seed: vec![0.0; n],
            product: vec![0.0; n],
            covered: vec![usize::MAX; n],
            solver,
            factored: false,
            mass: None,
            mass_positions: Vec::new(),
        })
    }

    /// Attach a constant, possibly singular mass matrix `M` (`Diagonal` or `SparseCsc`
    /// whose nonzero entries lie inside the client's stored CSC pattern). Opt-in; leaving
    /// `mass` unset keeps the identity-mass arithmetic bit for bit.
    pub fn with_mass(mut self, mass: StageMass<'_>) -> CoreResult<Self> {
        let store = MassStore::from_report(self.n, mass)?;
        let mut positions = Vec::new();
        match &store {
            MassStore::Diagonal(_) => {}
            MassStore::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                positions.reserve(values.len());
                for j in 0..self.n {
                    let c_start = self.col_ptr[j];
                    let c_end = self.col_ptr[j + 1];
                    let col_rows = &self.row_idx[c_start..c_end];
                    for mpos in col_ptr[j]..col_ptr[j + 1] {
                        let row = row_idx[mpos];
                        let val = values[mpos];
                        match col_rows.binary_search(&row) {
                            Ok(offset) => positions.push((c_start + offset, val)),
                            Err(_) if val == 0.0 => {}
                            Err(_) => {
                                return Err(CoreError::InvalidInput(format!(
                                    "sparse stage mass entry ({row}, {j}) lies outside the client's declared sparsity pattern"
                                )));
                            }
                        }
                    }
                }
            }
            MassStore::Dense(_) | MassStore::Banded { .. } => {
                return Err(CoreError::InvalidInput(
                    "SparseLuStageClient supports StageMass::Diagonal and StageMass::SparseCsc"
                        .into(),
                ));
            }
        }
        self.mass = Some(store);
        self.mass_positions = positions;
        self.factored = false;
        Ok(self)
    }

    /// The numeric path of the LU requested at construction.
    pub fn lu_path(&self) -> SparseLuPath {
        self.solver.path()
    }

    /// Symbolic analysis report from the underlying sparse LU solver.
    pub fn symbolic_report(&self) -> SparseSymbolicReport {
        self.solver.symbolic_report()
    }

    /// JVP products per linearization: the number of colour groups.
    pub fn colours(&self) -> usize {
        self.groups.len()
    }

    /// Stored entries of `W` (the declared pattern and the diagonal).
    pub fn stored_entries(&self) -> usize {
        self.row_idx.len()
    }

    /// Whether a numeric factorization of `W` is currently held.
    pub fn is_factored(&self) -> bool {
        self.factored
    }

    /// Approximate retained heap bytes of symbolic, pattern, and numeric buffers.
    pub fn retained_bytes(&self) -> usize {
        let rep = self.solver.symbolic_report();
        let group_bytes: usize = self
            .groups
            .iter()
            .map(|g| g.capacity() * size_of::<usize>())
            .sum();
        self.col_ptr.capacity() * size_of::<usize>()
            + self.row_idx.capacity() * size_of::<usize>()
            + self.declared.capacity() * size_of::<bool>()
            + self.diagonal.capacity() * size_of::<usize>()
            + self.groups.capacity() * size_of::<Vec<usize>>()
            + group_bytes
            + self.jacobian.capacity() * size_of::<f64>()
            + self.w.capacity() * size_of::<f64>()
            + self.seed.capacity() * size_of::<f64>()
            + self.product.capacity() * size_of::<f64>()
            + self.covered.capacity() * size_of::<usize>()
            + self.mass.as_ref().map_or(0, MassStore::retained_bytes)
            + self.mass_positions.capacity() * size_of::<(usize, f64)>()
            + rep.numeric_scratch_bytes
            + rep.solve_scratch_bytes
    }

    /// Clear all numeric state (`factored`, Jacobian values, `W` values, coverage
    /// scratch) while preserving the fixed symbolic LU analysis and colouring plan,
    /// so a prepared client can be safely reused across integrations with zero
    /// stale numeric factors.
    pub fn reset_numeric_state(&mut self) {
        self.factored = false;
        self.jacobian.fill(0.0);
        self.w.fill(0.0);
        self.covered.fill(usize::MAX);
    }

    /// The Jacobian entry `(row, column)` at the last linearized state, if
    /// the pattern declares it.
    pub fn jacobian_entry(&self, row: usize, column: usize) -> Option<f64> {
        if column >= self.n {
            return None;
        }
        let range = self.col_ptr[column]..self.col_ptr[column + 1];
        let offset = self.row_idx[range.clone()].binary_search(&row).ok()?;
        let position = range.start + offset;
        self.declared[position].then_some(self.jacobian[position])
    }

    pub(crate) fn linearize_with_jvp(
        &mut self,
        t: f64,
        y: &[f64],
        jvp: &JvpFn,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if y.len() != self.n {
            return Err(CoreError::Dimension(
                "sparse stage client state shape mismatch".into(),
            ));
        }
        self.factored = false;
        for (g, columns) in self.groups.iter().enumerate() {
            self.seed.fill(0.0);
            for &j in columns {
                self.seed[j] = 1.0;
            }
            self.product.fill(0.0);
            counters.jvp_calls += 1;
            counters.jvp_vectors += 1;
            jvp(t, y, &self.seed, &mut self.product)?;
            if !self.product.iter().all(|v| v.is_finite()) {
                return Err(CoreError::NonFinite("JVP produced NaN/Inf".into()));
            }
            for &j in columns {
                for position in self.col_ptr[j]..self.col_ptr[j + 1] {
                    let row = self.row_idx[position];
                    if self.declared[position] {
                        self.jacobian[position] = self.product[row];
                        self.covered[row] = g;
                    } else {
                        self.jacobian[position] = 0.0;
                    }
                }
            }
            if let Some(row) = (0..self.n).find(|&i| self.covered[i] != g && self.product[i] != 0.0)
            {
                return Err(CoreError::InvalidInput(format!(
                    "the declared sparsity pattern is violated: row {row} depends on a column of \
                     colour group {g} that the pattern does not declare"
                )));
            }
        }
        self.covered.fill(usize::MAX);
        Ok(())
    }
}

impl StageLinearSystem for SparseLuStageClient {
    fn dimension(&self) -> usize {
        self.n
    }

    /// The Jacobian on the pattern at `(t, y)` from one JVP per colour
    /// group. A missing JVP callback and a product that contradicts the
    /// declared pattern are [`CoreError::InvalidInput`] (the run ends); a
    /// non-finite product is [`CoreError::NonFinite`], as the driver's own
    /// evaluations report it.
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if problem.dimension != self.n || y.len() != self.n {
            return Err(CoreError::Dimension(
                "sparse stage client state shape mismatch".into(),
            ));
        }
        let jvp = problem.jvp_callback().ok_or_else(|| {
            CoreError::InvalidInput(
                "the sparse stage client reads the Jacobian from the problem's JVP callback".into(),
            )
        })?;
        self.linearize_with_jvp(t, y, jvp, counters)
    }

    /// `W = M/(h gamma) - J` on the stored entries and its numeric LU.
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.factored = false;
        for (w, j) in self.w.iter_mut().zip(&self.jacobian) {
            *w = -j;
        }
        match &self.mass {
            None => {
                for &position in &self.diagonal {
                    self.w[position] += inv_h_gamma;
                }
            }
            Some(MassStore::Diagonal(diag)) => {
                for (&position, &m) in self.diagonal.iter().zip(diag) {
                    self.w[position] += m * inv_h_gamma;
                }
            }
            Some(MassStore::SparseCsc { .. }) => {
                for &(position, m) in &self.mass_positions {
                    self.w[position] += m * inv_h_gamma;
                }
            }
            Some(MassStore::Dense(_) | MassStore::Banded { .. }) => {
                unreachable!("SparseLuStageClient::with_mass validates mass kind");
            }
        }
        counters.direct_factorizations += 1;
        // the solver charges after a success; the client has charged the attempt
        self.solver.refactorize(
            &self.col_ptr,
            &self.row_idx,
            &self.w,
            &mut WorkCounters::default(),
        )?;
        self.factored = true;
        Ok(())
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        if !self.factored {
            return Err(CoreError::LinearSolve(
                "sparse stage client: no current factorization".into(),
            ));
        }
        counters.direct_solve_calls += 1;
        self.solver
            .solve_in_place(b, &mut WorkCounters::default())
            .map_err(|error| match error {
                // a non-finite right-hand side or solution rejects the attempt
                CoreError::NonFinite(message) => CoreError::LinearSolve(message),
                other => other,
            })
    }

    fn stage_mass(&self) -> Option<StageMass<'_>> {
        self.mass.as_ref().map(MassStore::report)
    }
}

/// Statistics recorded by [`VerifiedCurrentSparseClient`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct VerifiedCurrentSparseStats {
    /// Number of full CPR-coloured JVP linearizations performed.
    pub linearize_calls: u64,
    /// Number of numeric sparse LU factorizations performed.
    pub factor_calls: u64,
    /// Number of same-`(t, y, epoch, shift)` numeric factor reuses confirmed by live JVP residual.
    pub verified_reuses: u64,
    /// Number of times cached state `(t, y, epoch)` did not match on `linearize`.
    pub state_invalidations: u64,
    /// Number of times cached shift `1/(h gamma)` did not match on `factor`.
    pub shift_invalidations: u64,
    /// Number of candidate factor reuses rejected by live JVP residual and refactored.
    pub residual_rejections: u64,
    /// Number of live JVP evaluations performed for residual verification.
    pub verification_jvps: u64,
}

/// Opt-in sparse LU stage client that only skips linearization/factorization when
/// `(t, y, model_epoch, 1/(h gamma))` matches bit-for-bit AND verifies any reused
/// numeric factor against a live JVP residual on `solve_in_place`.
///
/// Nothing selects this client by default.
pub struct VerifiedCurrentSparseClient {
    inner: SparseLuStageClient,
    last_t_bits: Option<u64>,
    last_y: Vec<f64>,
    last_inv_h_gamma_bits: Option<u64>,
    last_inv_h_gamma: f64,
    last_epoch: Option<u64>,
    last_jvp: Option<JvpFn>,
    residual_rtol: f64,
    residual_atol: f64,
    verify_buf: Vec<f64>,
    mass_buf: Vec<f64>,
    orig_b: Vec<f64>,
    pending_verify: bool,
    state_clean_for_factor: bool,
    stats: Arc<Mutex<VerifiedCurrentSparseStats>>,
}

impl VerifiedCurrentSparseClient {
    /// Wrap `inner` with live-JVP residual tolerances `(residual_rtol, residual_atol)`.
    pub fn new(
        inner: SparseLuStageClient,
        residual_rtol: f64,
        residual_atol: f64,
    ) -> CoreResult<Self> {
        Self::with_shared_stats(
            inner,
            residual_rtol,
            residual_atol,
            Arc::new(Mutex::new(VerifiedCurrentSparseStats::default())),
        )
    }

    /// As [`Self::new`], sharing `stats` so callers can inspect counters after moving
    /// the boxed client into the driver.
    pub fn with_shared_stats(
        inner: SparseLuStageClient,
        residual_rtol: f64,
        residual_atol: f64,
        stats: Arc<Mutex<VerifiedCurrentSparseStats>>,
    ) -> CoreResult<Self> {
        if !(residual_rtol.is_finite()
            && residual_rtol >= 0.0
            && residual_atol.is_finite()
            && residual_atol >= 0.0)
        {
            return Err(CoreError::InvalidInput(
                "verified-current sparse tolerances must be finite and nonnegative".into(),
            ));
        }
        let n = inner.dimension();
        let has_mass = inner.mass.is_some();
        Ok(Self {
            inner,
            last_t_bits: None,
            last_y: vec![0.0; n],
            last_inv_h_gamma_bits: None,
            last_inv_h_gamma: 0.0,
            last_epoch: None,
            last_jvp: None,
            residual_rtol,
            residual_atol,
            verify_buf: vec![0.0; n],
            mass_buf: if has_mass { vec![0.0; n] } else { Vec::new() },
            orig_b: vec![0.0; n],
            pending_verify: false,
            state_clean_for_factor: false,
            stats,
        })
    }

    /// Snapshot of the current verification and invalidation statistics.
    pub fn stats(&self) -> VerifiedCurrentSparseStats {
        *self.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Handle to the shared statistics cell.
    pub fn stats_handle(&self) -> Arc<Mutex<VerifiedCurrentSparseStats>> {
        Arc::clone(&self.stats)
    }

    /// Borrow the underlying [`SparseLuStageClient`].
    pub fn inner(&self) -> &SparseLuStageClient {
        &self.inner
    }

    /// Unwrap and return the underlying [`SparseLuStageClient`].
    pub fn into_inner(self) -> SparseLuStageClient {
        self.inner
    }

    /// Clear all cached `(t, y, epoch, shift)` flags and numeric factor state while
    /// preserving the symbolic LU analysis.
    pub fn reset_numeric_state(&mut self) {
        self.inner.reset_numeric_state();
        self.last_t_bits = None;
        self.last_y.fill(0.0);
        self.last_inv_h_gamma_bits = None;
        self.last_inv_h_gamma = 0.0;
        self.last_epoch = None;
        self.last_jvp = None;
        self.pending_verify = false;
        self.state_clean_for_factor = false;
    }

    fn update_stats(&self, f: impl FnOnce(&mut VerifiedCurrentSparseStats)) {
        let mut s = self.stats.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut s);
    }
}

impl StageLinearSystem for VerifiedCurrentSparseClient {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }

    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if problem.dimension != self.inner.n || y.len() != self.inner.n {
            return Err(CoreError::Dimension(
                "verified-current sparse stage client state shape mismatch".into(),
            ));
        }
        let jvp = problem.jvp_callback().ok_or_else(|| {
            CoreError::InvalidInput(
                "the verified-current sparse client requires the problem's JVP callback".into(),
            )
        })?;
        let t_bits = t.to_bits();
        let epoch = problem.model_epoch();
        let state_matches = self.state_clean_for_factor
            && self.last_t_bits == Some(t_bits)
            && self.last_epoch == epoch
            && self.last_y.len() == y.len()
            && self
                .last_y
                .iter()
                .zip(y)
                .all(|(a, b)| a.to_bits() == b.to_bits());
        if state_matches {
            self.last_jvp = Some(jvp.clone());
            return Ok(());
        }
        let had_prior = self.last_t_bits.is_some();
        self.last_t_bits = None;
        self.last_epoch = None;
        self.last_jvp = None;
        self.state_clean_for_factor = false;
        self.pending_verify = false;
        self.update_stats(|s| {
            if had_prior {
                s.state_invalidations += 1;
            }
            s.linearize_calls += 1;
        });
        self.inner.linearize(problem, t, y, counters)?;
        self.last_t_bits = Some(t_bits);
        self.last_y.copy_from_slice(y);
        self.last_epoch = epoch;
        self.last_jvp = Some(jvp.clone());
        self.state_clean_for_factor = true;
        Ok(())
    }

    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        let shift_bits = inv_h_gamma.to_bits();
        if self.state_clean_for_factor
            && self.inner.is_factored()
            && self.last_inv_h_gamma_bits == Some(shift_bits)
        {
            self.pending_verify = true;
            return Ok(());
        }
        let had_mismatch = self
            .last_inv_h_gamma_bits
            .is_some_and(|prev| prev != shift_bits);
        self.last_inv_h_gamma_bits = None;
        self.pending_verify = false;
        self.update_stats(|s| {
            if had_mismatch {
                s.shift_invalidations += 1;
            }
            s.factor_calls += 1;
        });
        self.inner.factor(inv_h_gamma, counters)?;
        self.last_inv_h_gamma_bits = Some(shift_bits);
        self.last_inv_h_gamma = inv_h_gamma;
        Ok(())
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        if !self.pending_verify {
            return self.inner.solve_in_place(b, counters);
        }
        self.pending_verify = false;
        if b.len() != self.inner.n {
            return Err(CoreError::Dimension(
                "verified-current sparse stage solve length mismatch".into(),
            ));
        }
        self.orig_b.copy_from_slice(b);
        self.inner.solve_in_place(b, counters)?;
        let jvp = self.last_jvp.as_ref().ok_or_else(|| {
            CoreError::InvalidInput(
                "verified-current sparse client missing JVP for verification".into(),
            )
        })?;
        let t = self.last_t_bits.map(f64::from_bits).ok_or_else(|| {
            CoreError::LinearSolve("verified-current sparse client missing linearized state".into())
        })?;
        self.verify_buf.fill(0.0);
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        self.update_stats(|s| {
            s.verification_jvps += 1;
        });
        jvp(t, &self.last_y, b, &mut self.verify_buf)?;
        if !self.verify_buf.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "verified-current sparse JVP verification produced NaN/Inf".into(),
            ));
        }
        let inv_h_gamma = self.last_inv_h_gamma;
        if let Some(mass) = &self.inner.mass {
            mass.product_into(b, &mut self.mass_buf);
            for ((r_i, &b_i), &mx_i) in self
                .verify_buf
                .iter_mut()
                .zip(&self.orig_b)
                .zip(&self.mass_buf)
            {
                *r_i = b_i - (inv_h_gamma * mx_i - *r_i);
            }
        } else {
            for ((r_i, &b_i), &x_i) in self.verify_buf.iter_mut().zip(&self.orig_b).zip(b.iter()) {
                *r_i = b_i - (inv_h_gamma * x_i - *r_i);
            }
        }
        let r_norm = safe_l2(&self.verify_buf);
        let b_norm = safe_l2(&self.orig_b);
        let tol = self.residual_atol + self.residual_rtol * b_norm;
        if r_norm.is_finite() && r_norm <= tol {
            self.update_stats(|s| {
                s.verified_reuses += 1;
            });
            Ok(())
        } else {
            let jvp_cb = Arc::clone(jvp);
            self.state_clean_for_factor = false;
            self.last_inv_h_gamma_bits = None;
            self.update_stats(|s| {
                s.residual_rejections += 1;
                s.linearize_calls += 1;
                s.factor_calls += 1;
            });
            self.inner
                .linearize_with_jvp(t, &self.last_y, &jvp_cb, counters)?;
            self.inner.factor(inv_h_gamma, counters)?;
            self.state_clean_for_factor = true;
            self.last_inv_h_gamma_bits = Some(inv_h_gamma.to_bits());
            b.copy_from_slice(&self.orig_b);
            self.inner.solve_in_place(b, counters)
        }
    }

    fn stage_mass(&self) -> Option<StageMass<'_>> {
        self.inner.stage_mass()
    }
}
