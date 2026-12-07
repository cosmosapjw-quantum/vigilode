//! Preallocated zero-allocation `W`-weighted conjugate-gradient (CG / PCG) solver.
//!
//! For an operator `L` that is self-adjoint and negative semidefinite in the diagonal
//! quadrature inner product `<u, v>_W = sum_i w_i u_i v_i` (such as [`super::CartesianLaplacian4Sbp`]
//! with `DirichletZero` SBP boundary weights or [`super::SphereLaplacian4Fv`] with exact ring
//! areas), the shifted operator `A = s I - L` (`s > 0`) is strictly `W`-SPD even when `A` is
//! not symmetric in the unweighted Euclidean inner product. This solver operates strictly in
//! `<., .>_W` and verifies `<z, r>_W > 0` and `<p, A p>_W > 0` on every iteration.

use rodas5p_core::{CoreError, CoreResult, Preconditioner};

use crate::mol::{MolOperator, check_len, invalid};

/// Configuration for [`WeightedCgWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightedCgConfig {
    /// Target relative `W`-norm residual `||b - A x||_W / ||b||_W`.
    pub rtol: f64,
    /// Target absolute `W`-norm residual `||b - A x||_W`.
    pub atol: f64,
    /// Maximum number of CG iterations.
    pub max_iterations: usize,
    /// When `true`, start from the caller-supplied contents of `x`; when `false`, zero `x` first.
    pub use_initial_guess: bool,
}

impl Default for WeightedCgConfig {
    fn default() -> Self {
        Self {
            rtol: 1e-13,
            atol: 0.0,
            max_iterations: 200_000,
            use_initial_guess: false,
        }
    }
}

/// Convergence and residual report returned by [`WeightedCgWorkspace`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightedCgReport {
    /// Number of CG iterations performed.
    pub iterations: usize,
    /// True relative `W`-norm residual `||b - A x||_W / ||b||_W` recomputed after termination.
    pub true_w_rel_residual: f64,
    /// Whether the true `W`-norm residual satisfied `<= atol.max(rtol * ||b||_W)` without breakdown.
    pub converged: bool,
    /// Whether a non-positive `<z, r>_W`, non-positive `<p, A p>_W`, or non-finite value
    /// terminated the solve early.
    pub breakdown: bool,
}

/// Preallocated workspace for zero-allocation `W`-weighted CG / PCG solves.
#[derive(Clone, Debug)]
pub struct WeightedCgWorkspace {
    dimension: usize,
    r: Vec<f64>,
    z: Vec<f64>,
    p: Vec<f64>,
    ap: Vec<f64>,
}

#[inline]
fn w_dot(weights: &[f64], a: &[f64], b: &[f64]) -> f64 {
    let mut acc = 0.0;
    for ((&wi, &ai), &bi) in weights.iter().zip(a).zip(b) {
        acc += wi * ai * bi;
    }
    acc
}

impl WeightedCgWorkspace {
    /// Allocates all four length-`dimension` working vectors. Subsequent solves allocate nothing.
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(invalid("WeightedCgWorkspace dimension must be positive"));
        }
        Ok(Self {
            dimension,
            r: vec![0.0; dimension],
            z: vec![0.0; dimension],
            p: vec![0.0; dimension],
            ap: vec![0.0; dimension],
        })
    }

    /// Vector dimension of this workspace.
    pub fn dimension(&self) -> usize {
        self.dimension
    }

    /// Solves `(shift * I - L) x = rhs` in the operator's declared quadrature inner product
    /// `W = diag(op.structure().weights())` using zero heap allocations.
    ///
    /// Requires `op.structure().is_linear()` and `shift > 0.0`. For nonlinear operators linearized
    /// at `(t, u)`, use [`Self::solve_custom_into`] with `op.jvp_into`.
    pub fn solve_shifted_into(
        &mut self,
        op: &dyn MolOperator,
        shift: f64,
        rhs: &[f64],
        x: &mut [f64],
        pc: Option<&dyn Preconditioner>,
        config: &WeightedCgConfig,
    ) -> CoreResult<WeightedCgReport> {
        if !op.structure().is_linear() {
            return Err(invalid(
                "solve_shifted_into requires a linear MolOperator; use solve_custom_into for JVP solves",
            ));
        }
        if !shift.is_finite() || shift <= 0.0 {
            return Err(invalid("weighted CG shift must be finite and positive"));
        }
        let weights = op.structure().weights();
        self.solve_custom_into(
            weights,
            |v, out| {
                op.apply_into(0.0, v, out)?;
                for (dst, &vi) in out.iter_mut().zip(v) {
                    *dst = shift * vi - *dst;
                }
                Ok(())
            },
            rhs,
            x,
            pc,
            config,
        )
    }

    /// Solves `A x = rhs` for any `W`-SPD linear action `apply_a(v, out)` using `W`-weighted
    /// CG / PCG with optional `W`-SPD preconditioner `pc`. Zero heap allocations.
    pub fn solve_custom_into(
        &mut self,
        weights: &[f64],
        mut apply_a: impl FnMut(&[f64], &mut [f64]) -> CoreResult<()>,
        rhs: &[f64],
        x: &mut [f64],
        pc: Option<&dyn Preconditioner>,
        config: &WeightedCgConfig,
    ) -> CoreResult<WeightedCgReport> {
        let n = self.dimension;
        check_len(n, weights.len(), "weighted CG weights")?;
        check_len(n, rhs.len(), "weighted CG rhs")?;
        check_len(n, x.len(), "weighted CG solution")?;
        if !weights.iter().all(|w| w.is_finite() && *w > 0.0) {
            return Err(invalid("weighted CG weights must be finite and positive"));
        }
        if let Some(pre) = pc {
            check_len(n, pre.dimension(), "weighted CG preconditioner")?;
        }
        if !config.rtol.is_finite()
            || config.rtol < 0.0
            || !config.atol.is_finite()
            || config.atol < 0.0
        {
            return Err(invalid(
                "weighted CG tolerances must be finite and nonnegative",
            ));
        }

        let b_norm_sq = w_dot(weights, rhs, rhs);
        if !b_norm_sq.is_finite() {
            return Err(CoreError::NonFinite(
                "weighted CG rhs norm is non-finite".into(),
            ));
        }
        let b_norm = b_norm_sq.sqrt();
        if b_norm == 0.0 {
            x.fill(0.0);
            return Ok(WeightedCgReport {
                iterations: 0,
                true_w_rel_residual: 0.0,
                converged: true,
                breakdown: false,
            });
        }
        let tol = config.atol.max(config.rtol * b_norm);

        if config.use_initial_guess {
            apply_a(x, &mut self.ap)?;
            for ((ri, &bi), &api) in self.r.iter_mut().zip(rhs).zip(&self.ap) {
                *ri = bi - api;
            }
        } else {
            x.fill(0.0);
            self.r.copy_from_slice(rhs);
        }

        let init_norm = w_dot(weights, &self.r, &self.r).sqrt();
        if !init_norm.is_finite() {
            return Err(CoreError::NonFinite(
                "weighted CG initial residual is non-finite".into(),
            ));
        }
        if init_norm <= tol {
            return Ok(WeightedCgReport {
                iterations: 0,
                true_w_rel_residual: init_norm / b_norm,
                converged: true,
                breakdown: false,
            });
        }

        let mut iterations = 0usize;
        let mut refreshes = 0usize;

        'outer: loop {
            if let Some(pre) = pc {
                pre.apply(&self.r, &mut self.z)?;
            } else {
                self.z.copy_from_slice(&self.r);
            }
            let mut rz = w_dot(weights, &self.r, &self.z);
            if !rz.is_finite() || rz <= 0.0 {
                break;
            }
            self.p.copy_from_slice(&self.z);

            while iterations < config.max_iterations {
                apply_a(&self.p, &mut self.ap)?;
                let pap = w_dot(weights, &self.p, &self.ap);
                if !pap.is_finite() || pap <= 0.0 {
                    break 'outer;
                }
                let alpha = rz / pap;
                if !alpha.is_finite() {
                    break 'outer;
                }
                for ((xi, ri), (&pi, &api)) in x
                    .iter_mut()
                    .zip(self.r.iter_mut())
                    .zip(self.p.iter().zip(&self.ap))
                {
                    *xi += alpha * pi;
                    *ri -= alpha * api;
                }
                iterations += 1;

                let r_norm_sq = w_dot(weights, &self.r, &self.r);
                if !r_norm_sq.is_finite() {
                    break 'outer;
                }
                if r_norm_sq.sqrt() <= tol {
                    break;
                }

                if let Some(pre) = pc {
                    pre.apply(&self.r, &mut self.z)?;
                } else {
                    self.z.copy_from_slice(&self.r);
                }
                let rz_next = w_dot(weights, &self.r, &self.z);
                if !rz_next.is_finite() || rz_next <= 0.0 {
                    break 'outer;
                }
                let beta = rz_next / rz;
                if !beta.is_finite() {
                    break 'outer;
                }
                rz = rz_next;
                for (pi, &zi) in self.p.iter_mut().zip(&self.z) {
                    *pi = zi + beta * *pi;
                }
            }

            // Verify true residual; if recursive drift left it slightly above `tol`, allow up to
            // two residual-refresh restarts before terminating.
            apply_a(x, &mut self.ap)?;
            for ((ri, &bi), &api) in self.r.iter_mut().zip(rhs).zip(&self.ap) {
                *ri = bi - api;
            }
            let true_norm = w_dot(weights, &self.r, &self.r).sqrt();
            if !true_norm.is_finite()
                || true_norm <= tol
                || iterations >= config.max_iterations
                || refreshes >= 2
            {
                return Ok(WeightedCgReport {
                    iterations,
                    true_w_rel_residual: true_norm / b_norm,
                    converged: true_norm.is_finite() && true_norm <= tol,
                    breakdown: false,
                });
            }
            refreshes += 1;
        }

        // Breakdown exit path: still report exact true W-norm residual.
        apply_a(x, &mut self.ap)?;
        for ((ri, &bi), &api) in self.r.iter_mut().zip(rhs).zip(&self.ap) {
            *ri = bi - api;
        }
        let true_norm = w_dot(weights, &self.r, &self.r).sqrt();
        Ok(WeightedCgReport {
            iterations,
            true_w_rel_residual: true_norm / b_norm,
            converged: false,
            breakdown: true,
        })
    }
}
