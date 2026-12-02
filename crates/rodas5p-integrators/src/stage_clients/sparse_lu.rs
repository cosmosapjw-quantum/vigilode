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

use rodas5p_core::{CoreError, CoreResult, SparseDirectSolver, WorkCounters};
pub use rodas5p_core::{SparseLuPath, SparseSymbolicReport};

use super::assembly::{SparsityPattern, colour_columns, colouring_is_valid};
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
        })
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

    /// `W = I/(h gamma) - J` on the stored entries and its numeric LU.
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.factored = false;
        for (w, j) in self.w.iter_mut().zip(&self.jacobian) {
            *w = -j;
        }
        for &position in &self.diagonal {
            self.w[position] += inv_h_gamma;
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
}
