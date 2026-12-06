//! Reusable allocation-free `W`-weighted (preconditioned) conjugate gradient workspace for
//! shifted `W`-self-adjoint negative-semidefinite MOL operators `(shift I - L) x = b`.
//!
//! Because fourth-order Dirichlet SBP operators have non-uniform quadrature weights
//! (`25/24`, `23/24` on boundary cells), `shift I - L` is symmetric positive definite in the
//! weighted inner product `<u, v>_W = sum_i w_i u_i v_i` rather than the unweighted Euclidean
//! inner product. [`WeightedCgWorkspace`] performs exact `W`-weighted CG (with an optional
//! `W`-SPD preconditioner such as [`super::LineLowOrderSpdPreconditioner`] or
//! [`super::LinePentadiagonalPreconditioner`]), verifies the true post-solve `W`-norm residual,
//! guards against breakdowns (`p^T W A p <= 0` or `r^T W z <= 0`), and performs zero heap
//! allocations inside [`WeightedCgWorkspace::solve`].

use rodas5p_core::{CoreError, CoreResult, Preconditioner};

use crate::mol::{MolOperator, check_len, invalid};

/// Stopping tolerance and iteration budget for [`WeightedCgWorkspace::solve`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightedCgOptions {
    /// Target relative `W`-norm residual tolerance `||b - A x||_W / ||b||_W <= tol`.
    pub tol: f64,
    /// Maximum number of conjugate-gradient iterations.
    pub max_iter: usize,
}

impl WeightedCgOptions {
    /// Constructs options with tolerance `tol` and iteration limit `max_iter`.
    pub const fn new(tol: f64, max_iter: usize) -> Self {
        Self { tol, max_iter }
    }
}

/// Outcome and work counters of [`WeightedCgWorkspace::solve`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightedCgReport {
    /// Whether the true `W`-norm relative residual met the requested tolerance.
    pub converged: bool,
    /// Number of conjugate-gradient iterations executed.
    pub iterations: usize,
    /// Total number of operator applications (`apply_into`) performed, including true residual
    /// verification.
    pub matvecs: usize,
    /// Total number of preconditioner applications performed.
    pub preconditioner_apps: usize,
    /// True `W`-weighted relative residual `||b - (shift I - L) x||_W / ||b||_W`.
    pub true_relative_residual: f64,
    /// Weighted norm `||b||_W` of the right-hand side.
    pub rhs_w_norm: f64,
}

/// Reusable preallocated workspace for `W`-weighted conjugate gradient solves of
/// `(shift I - L) x = b` with `shift > 0`.
#[derive(Clone, Debug)]
pub struct WeightedCgWorkspace {
    weights: Vec<f64>,
    r: Vec<f64>,
    z: Vec<f64>,
    p: Vec<f64>,
    ap: Vec<f64>,
}

#[inline]
fn w_dot_slices(weights: &[f64], a: &[f64], b: &[f64]) -> f64 {
    weights
        .iter()
        .zip(a)
        .zip(b)
        .map(|((&wi, &ai), &bi)| wi * ai * bi)
        .sum()
}

impl WeightedCgWorkspace {
    /// Allocates all CG work buffers for positive quadrature `weights`. No heap allocations
    /// occur inside [`Self::solve`].
    pub fn new(weights: &[f64]) -> CoreResult<Self> {
        let n = weights.len();
        if n == 0 || !weights.iter().all(|w| w.is_finite() && *w > 0.0) {
            return Err(invalid(
                "weighted CG requires non-empty finite positive quadrature weights",
            ));
        }
        Ok(Self {
            weights: weights.to_vec(),
            r: vec![0.0; n],
            z: vec![0.0; n],
            p: vec![0.0; n],
            ap: vec![0.0; n],
        })
    }

    /// Allocates a workspace using the declared quadrature weights of `op`.
    pub fn for_operator(op: &dyn MolOperator) -> CoreResult<Self> {
        Self::new(op.structure().weights())
    }

    /// State dimension of the workspace.
    pub fn dimension(&self) -> usize {
        self.weights.len()
    }

    /// Quadrature weights defining `<u, v>_W = sum_i w_i u_i v_i`.
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }

    /// Weighted inner product `<a, b>_W = sum_i w_i a_i b_i`.
    pub fn w_dot(&self, a: &[f64], b: &[f64]) -> f64 {
        w_dot_slices(&self.weights, a, b)
    }

    /// Weighted norm `sqrt(<a, a>_W)`.
    pub fn w_norm(&self, a: &[f64]) -> f64 {
        w_dot_slices(&self.weights, a, a).sqrt()
    }

    /// Solves `(shift I - L) x = rhs` starting from `x = 0` in the `W`-weighted inner product.
    ///
    /// Overwrites `x` with the computed iterate, verifies the true `W`-norm relative residual
    /// `||rhs - (shift I - L) x||_W / ||rhs||_W`, and returns [`WeightedCgReport`]. Performs
    /// zero heap allocations on the hot path.
    pub fn solve(
        &mut self,
        op: &dyn MolOperator,
        shift: f64,
        rhs: &[f64],
        x: &mut [f64],
        options: WeightedCgOptions,
        preconditioner: Option<&dyn Preconditioner>,
    ) -> CoreResult<WeightedCgReport> {
        let WeightedCgOptions { tol, max_iter } = options;
        let n = self.weights.len();
        check_len(n, op.dimension(), "weighted CG operator")?;
        check_len(n, rhs.len(), "weighted CG right-hand side")?;
        check_len(n, x.len(), "weighted CG solution")?;
        if let Some(pc) = preconditioner {
            check_len(n, pc.dimension(), "weighted CG preconditioner")?;
        }
        if !shift.is_finite() || shift <= 0.0 {
            return Err(invalid("weighted CG shift must be finite and positive"));
        }
        if !tol.is_finite() || tol < 0.0 {
            return Err(invalid(
                "weighted CG tolerance must be finite and nonnegative",
            ));
        }

        x.fill(0.0);
        let rhs_w_norm_sq = w_dot_slices(&self.weights, rhs, rhs);
        if !rhs_w_norm_sq.is_finite() {
            return Err(CoreError::NonFinite(
                "weighted CG right-hand side has non-finite W-norm".into(),
            ));
        }
        let rhs_w_norm = rhs_w_norm_sq.sqrt();
        if rhs_w_norm == 0.0 {
            return Ok(WeightedCgReport {
                converged: true,
                iterations: 0,
                matvecs: 0,
                preconditioner_apps: 0,
                true_relative_residual: 0.0,
                rhs_w_norm: 0.0,
            });
        }

        self.r.copy_from_slice(rhs);
        let mut matvecs = 0usize;
        let mut preconditioner_apps = 0usize;
        let mut iterations = 0usize;

        if let Some(pc) = preconditioner {
            pc.apply(&self.r, &mut self.z)?;
            preconditioner_apps += 1;
        } else {
            self.z.copy_from_slice(&self.r);
        }
        self.p.copy_from_slice(&self.z);
        let mut rz = w_dot_slices(&self.weights, &self.r, &self.z);
        if !rz.is_finite() || rz <= 0.0 {
            return Err(CoreError::LinearSolve(
                "weighted CG breakdown: initial r^T W z is non-positive or non-finite".into(),
            ));
        }

        let target = tol * rhs_w_norm;
        let mut restarts = 0usize;
        let mut best_true_rel = f64::INFINITY;

        for iter in 1..=max_iter {
            iterations = iter;
            op.apply_into(0.0, &self.p, &mut self.ap)?;
            matvecs += 1;
            for (ap_i, &p_i) in self.ap.iter_mut().zip(&self.p) {
                *ap_i = shift * p_i - *ap_i;
            }
            let pap = w_dot_slices(&self.weights, &self.p, &self.ap);
            if !pap.is_finite() || pap <= 0.0 {
                return Err(CoreError::LinearSolve(
                    "weighted CG breakdown: p^T W A p is non-positive or non-finite".into(),
                ));
            }
            let alpha = rz / pap;
            if !alpha.is_finite() {
                return Err(CoreError::NonFinite(
                    "weighted CG step length alpha is non-finite".into(),
                ));
            }
            for ((x_i, r_i), (&p_i, &ap_i)) in x
                .iter_mut()
                .zip(self.r.iter_mut())
                .zip(self.p.iter().zip(&self.ap))
            {
                *x_i += alpha * p_i;
                *r_i -= alpha * ap_i;
            }

            let r_norm_sq = w_dot_slices(&self.weights, &self.r, &self.r);
            if !r_norm_sq.is_finite() || r_norm_sq < 0.0 {
                return Err(CoreError::NonFinite(
                    "weighted CG residual norm is non-finite".into(),
                ));
            }
            if r_norm_sq.sqrt() <= target {
                // Verify true W-norm residual before declaring convergence.
                op.apply_into(0.0, x, &mut self.ap)?;
                matvecs += 1;
                let mut true_sq = 0.0;
                for (((&w_i, &rhs_i), &x_i), (&lx_i, r_i)) in self
                    .weights
                    .iter()
                    .zip(rhs)
                    .zip(x.iter())
                    .zip(self.ap.iter().zip(self.r.iter_mut()))
                {
                    let res = rhs_i - (shift * x_i - lx_i);
                    *r_i = res;
                    true_sq += w_i * res * res;
                }
                if !true_sq.is_finite() {
                    return Err(CoreError::NonFinite(
                        "weighted CG true residual is non-finite".into(),
                    ));
                }
                let true_rel = true_sq.sqrt() / rhs_w_norm;
                if true_rel <= tol {
                    return Ok(WeightedCgReport {
                        converged: true,
                        iterations,
                        matvecs,
                        preconditioner_apps,
                        true_relative_residual: true_rel,
                        rhs_w_norm,
                    });
                }
                // Stop if max_iter reached or if a previous true-residual restart already hit
                // the floating-point evaluation floor (no further reduction in true residual).
                if iter == max_iter || restarts >= 2 || true_rel >= 0.9 * best_true_rel {
                    return Ok(WeightedCgReport {
                        converged: false,
                        iterations,
                        matvecs,
                        preconditioner_apps,
                        true_relative_residual: true_rel,
                        rhs_w_norm,
                    });
                }
                best_true_rel = best_true_rel.min(true_rel);
                restarts += 1;
                // Residual drifted slightly above tol: restart search direction from refreshed r.
                if let Some(pc) = preconditioner {
                    pc.apply(&self.r, &mut self.z)?;
                    preconditioner_apps += 1;
                } else {
                    self.z.copy_from_slice(&self.r);
                }
                self.p.copy_from_slice(&self.z);
                rz = w_dot_slices(&self.weights, &self.r, &self.z);
                if !rz.is_finite() || rz <= 0.0 {
                    return Err(CoreError::LinearSolve(
                        "weighted CG breakdown: refreshed r^T W z is non-positive or non-finite"
                            .into(),
                    ));
                }
                continue;
            }

            if let Some(pc) = preconditioner {
                pc.apply(&self.r, &mut self.z)?;
                preconditioner_apps += 1;
            } else {
                self.z.copy_from_slice(&self.r);
            }
            let rz_next = w_dot_slices(&self.weights, &self.r, &self.z);
            if !rz_next.is_finite() || rz_next <= 0.0 {
                return Err(CoreError::LinearSolve(
                    "weighted CG breakdown: r^T W z is non-positive or non-finite".into(),
                ));
            }
            let beta = rz_next / rz;
            rz = rz_next;
            for (p_i, &z_i) in self.p.iter_mut().zip(&self.z) {
                *p_i = z_i + beta * *p_i;
            }
        }

        // Loop reached max_iter: compute exact post-solve true W-norm residual.
        op.apply_into(0.0, x, &mut self.ap)?;
        matvecs += 1;
        let mut true_sq = 0.0;
        for (((&w_i, &rhs_i), &x_i), &lx_i) in
            self.weights.iter().zip(rhs).zip(x.iter()).zip(&self.ap)
        {
            let res = rhs_i - (shift * x_i - lx_i);
            true_sq += w_i * res * res;
        }
        if !true_sq.is_finite() {
            return Err(CoreError::NonFinite(
                "weighted CG post-solve true residual is non-finite".into(),
            ));
        }
        let true_relative_residual = true_sq.sqrt() / rhs_w_norm;
        Ok(WeightedCgReport {
            converged: true_relative_residual <= tol,
            iterations,
            matvecs,
            preconditioner_apps,
            true_relative_residual,
            rhs_w_norm,
        })
    }
}
