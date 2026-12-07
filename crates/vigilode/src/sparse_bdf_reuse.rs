//! Opt-in variable-order sparse BDF solver with Jacobian and sparse LU reuse
//! (RL-N3 reuse-capable stiff leg; never selected by default).

use rodas5p_core::CoreError;
use rodas5p_integrators::stage_clients::assembly::SparsityPattern;
pub use rodas5p_integrators::stage_clients::sparse_bdf_reuse::{
    SPARSE_BDF_REUSE_ID, SparseBdfConfig, SparseBdfSolution, SparseBdfStats,
};
pub use rodas5p_integrators::stage_clients::sparse_lu::SparseLuPath;

use crate::{Atol, CallbackError, Jacobian, Options, Problem, SolveError};

/// Declared row-wise sparsity pattern for [`PreparedSparseBdf`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparseBdfPattern {
    inner: SparsityPattern,
}

impl SparseBdfPattern {
    /// Construct a pattern from strictly increasing column indices per row.
    pub fn from_rows(n: usize, rows: &[Vec<usize>]) -> Result<Self, SolveError> {
        SparsityPattern::from_rows(n, rows)
            .map(|inner| Self { inner })
            .map_err(|e| SolveError::InvalidInput(e.to_string()))
    }

    /// Construct a full `(lower, upper)` banded sparsity pattern.
    pub fn banded(n: usize, lower: usize, upper: usize) -> Result<Self, SolveError> {
        SparsityPattern::banded(n, lower, upper)
            .map(|inner| Self { inner })
            .map_err(|e| SolveError::InvalidInput(e.to_string()))
    }

    /// System dimension `n`.
    pub fn dimension(&self) -> usize {
        self.inner.n()
    }

    /// Declared nonzero count.
    pub fn nnz(&self) -> usize {
        self.inner.nnz()
    }
}

/// Reusable variable-order sparse BDF workspace (symbolic CSC/LU + CPR colouring).
pub struct PreparedSparseBdf {
    inner: rodas5p_integrators::stage_clients::PreparedSparseBdf,
    atol_buf: Vec<f64>,
}

impl PreparedSparseBdf {
    /// Prepare symbolic sparse LU and CPR column colouring for `pattern`.
    pub fn new(pattern: &SparseBdfPattern, config: SparseBdfConfig) -> Result<Self, SolveError> {
        let inner =
            rodas5p_integrators::stage_clients::PreparedSparseBdf::new(&pattern.inner, config)
                .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        Ok(Self {
            inner,
            atol_buf: vec![0.0; pattern.dimension()],
        })
    }

    /// Number of CPR colour groups in the declared pattern.
    pub fn colours(&self) -> usize {
        self.inner.colours()
    }

    /// Number of stored CSC entries in `W = I - gamma J`.
    pub fn nnz_w(&self) -> usize {
        self.inner.nnz_w()
    }

    /// Solve `problem` over `span = (t0, t1)` reusing this workspace's symbolic LU
    /// and scratch buffers.
    pub fn solve(
        &mut self,
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        opts: &Options,
    ) -> Result<SparseBdfSolution, SolveError> {
        let n = problem.dimension();
        if n != self.atol_buf.len() {
            return Err(SolveError::InvalidInput(format!(
                "problem dimension {n} does not match prepared pattern dimension {}",
                self.atol_buf.len()
            )));
        }
        if problem.mass_matrix().is_some() {
            return Err(SolveError::InvalidInput(
                "PreparedSparseBdf currently supports identity mass matrix only".into(),
            ));
        }
        match &opts.atol {
            Atol::Scalar(a) => self.atol_buf.fill(*a),
            Atol::Vector(v) => {
                if v.len() != n {
                    return Err(SolveError::InvalidInput(format!(
                        "vector atol length {} does not match dimension {n}",
                        v.len()
                    )));
                }
                self.atol_buf.copy_from_slice(v);
            }
        }

        let rhs_fn = problem.rhs_fn().clone();
        let rhs_wrapped = move |t: f64, y: &[f64], out: &mut [f64]| -> Result<(), CoreError> {
            rhs_fn(t, y, out).map_err(map_cb_err)
        };

        let jvp_opt = match problem.jacobian_provider() {
            Jacobian::Jvp(j) => Some(j.clone()),
            Jacobian::SparseJvp { jvp, .. } => Some(jvp.clone()),
            _ => None,
        };

        let res = if let Some(jvp_fn) = jvp_opt {
            let jvp_wrapped =
                move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> Result<(), CoreError> {
                    jvp_fn(t, y, v, out).map_err(map_cb_err)
                };
            self.inner.solve_with_jvp(
                span,
                y0,
                opts.rtol,
                &self.atol_buf,
                opts.h0,
                opts.max_steps,
                rhs_wrapped,
                Some(jvp_wrapped),
            )
        } else {
            self.inner
                .solve_with_jvp::<_, fn(f64, &[f64], &[f64], &mut [f64]) -> Result<(), CoreError>>(
                    span,
                    y0,
                    opts.rtol,
                    &self.atol_buf,
                    opts.h0,
                    opts.max_steps,
                    rhs_wrapped,
                    None,
                )
        };

        res.map_err(|e| SolveError::Driver(e.to_string()))
    }
}

/// One-shot convenience wrapper constructing a [`PreparedSparseBdf`] and solving `problem`.
pub fn solve_sparse_bdf_reuse(
    problem: &Problem,
    pattern: &SparseBdfPattern,
    span: (f64, f64),
    y0: &[f64],
    opts: &Options,
    config: &SparseBdfConfig,
) -> Result<SparseBdfSolution, SolveError> {
    let mut ws = PreparedSparseBdf::new(pattern, config.clone())?;
    ws.solve(problem, span, y0, opts)
}

fn map_cb_err(e: CallbackError) -> CoreError {
    match e {
        CallbackError::Recoverable(msg) => CoreError::NonFinite(msg),
        CallbackError::Fatal(msg) => CoreError::InvalidInput(msg),
    }
}
