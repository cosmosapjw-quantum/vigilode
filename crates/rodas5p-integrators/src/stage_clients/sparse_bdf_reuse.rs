//! Variable-step, variable-order sparse BDF (orders 1..=5) with CPR-coloured
//! Jacobian reuse and sparse LU reuse across steps and parameter sweeps
//! (RL-N3 opt-in stiff leg; never selected by default).

use rodas5p_core::{CoreError, CoreResult, SparseDirectSolver, SparseLuPath, WorkCounters};
use serde::Serialize;

use super::assembly::{SparsityPattern, colour_columns};

/// Identifier of the opt-in variable-order sparse BDF reuse solver.
pub const SPARSE_BDF_REUSE_ID: &str = "sparse-bdf-reuse-v1";

const MAX_SUPPORTED_ORDER: usize = 5;
const HISTORY_CAP: usize = MAX_SUPPORTED_ORDER + 2; // 7 slots -> up to 6th divided difference
const HARMONIC: [f64; 6] = [0.0, 1.0, 1.5, 11.0 / 6.0, 25.0 / 12.0, 137.0 / 60.0];
const FACTORIAL: [f64; 6] = [1.0, 1.0, 2.0, 6.0, 24.0, 120.0];
const MAX_GROW_BY_ORDER: [f64; 6] = [1.0, 5.0, 4.0, 2.0, 1.8, 1.6];

/// Configuration for [`PreparedSparseBdf`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SparseBdfConfig {
    /// Maximum BDF order (`1..=5`, default `5`).
    pub max_order: usize,
    /// Optional fixed step size (used for order/lagged-Jacobian verification;
    /// `None` enables adaptive step and order control).
    pub fixed_step: Option<f64>,
    /// Maximum accepted steps before refreshing the cached sparse Jacobian
    /// (default `25`).
    pub max_steps_per_jacobian: usize,
    /// Allowed `(min, max)` ratio `gamma / gamma_lu` before refactorizing
    /// `I - gamma J` (default `(0.77, 1.30)`).
    pub gamma_ratio_bounds: (f64, f64),
    /// Maximum modified Newton iterations per step attempt (default `5`).
    pub max_newton_iters: usize,
    /// Sparse LU numeric path selected for `SparseDirectSolver`
    /// (default [`SparseLuPath::FlopThreshold`]).
    pub lu_path: SparseLuPath,
}

impl Default for SparseBdfConfig {
    fn default() -> Self {
        Self {
            max_order: 5,
            fixed_step: None,
            max_steps_per_jacobian: 25,
            gamma_ratio_bounds: (0.77, 1.30),
            max_newton_iters: 5,
            lu_path: SparseLuPath::FlopThreshold,
        }
    }
}

/// Work and reuse counters recorded by a single [`PreparedSparseBdf`] solve.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SparseBdfStats {
    /// Accepted BDF steps.
    pub accepted_steps: usize,
    /// Rejected step attempts (error test or Newton convergence failures).
    pub rejected_steps: usize,
    /// Total right-hand-side evaluations (Newton residuals + FD Jacobian probes).
    pub rhs_evaluations: u64,
    /// Total compressed JVP probes used for sparse Jacobian assembly.
    pub jvp_calls: u64,
    /// Number of sparse Jacobian assemblies performed.
    pub jacobian_builds: u64,
    /// Number of numeric sparse LU factorizations (`I - gamma J`) performed.
    pub factorizations: u64,
    /// Number of sparse triangular back-solves performed.
    pub linear_solves: u64,
    /// Total modified Newton iterations executed.
    pub newton_iterations: u64,
    /// Number of Newton convergence failures that triggered Jacobian refresh or step shrink.
    pub newton_failures: u64,
    /// Highest BDF order actually used during the solve.
    pub max_order_used: usize,
    /// BDF order at the end of the solve.
    pub final_order: usize,
    /// Number of Curtis–Powell–Reid column colour groups in the pattern.
    pub colours: usize,
    /// Number of stored CSC entries in `W = I - gamma J` (pattern plus diagonal).
    pub nnz_w: usize,
}

/// Result of a [`PreparedSparseBdf`] integration.
#[derive(Clone, Debug)]
pub struct SparseBdfSolution {
    /// Whether integration reached `t1`.
    pub success: bool,
    /// Final time reached.
    pub final_time: f64,
    /// State vector at `final_time`.
    pub final_state: Vec<f64>,
    /// Human-readable terminal status message.
    pub message: String,
    /// Work and reuse counters.
    pub stats: SparseBdfStats,
}

/// Reusable symbolic sparse BDF workspace retaining the CSC pattern, CPR column
/// colouring, symbolic sparse LU analysis, and all solver scratch buffers across
/// multiple solves sharing the same sparsity structure.
pub struct PreparedSparseBdf {
    n: usize,
    config: SparseBdfConfig,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    declared: Vec<bool>,
    diagonal: Vec<usize>,
    groups: Vec<Vec<usize>>,
    j_vals: Vec<f64>,
    w_vals: Vec<f64>,
    seed: Vec<f64>,
    product: Vec<f64>,
    fd_base: Vec<f64>,
    fd_y: Vec<f64>,
    fd_delta: Vec<f64>,
    covered: Vec<usize>,
    solver: SparseDirectSolver,
    hist_t: [f64; HISTORY_CAP],
    hist_y: Vec<Vec<f64>>,
    dd_buf: Vec<Vec<f64>>,
    psi: Vec<f64>,
    y_pred: Vec<f64>,
    y_cur: Vec<f64>,
    f_cur: Vec<f64>,
    f_init: Vec<f64>,
    rhs_buf: Vec<f64>,
    scale: Vec<f64>,
}

impl PreparedSparseBdf {
    /// Build a reusable sparse BDF solver for Jacobians inside `pattern`.
    /// Runs Curtis–Powell–Reid column colouring and symbolic sparse LU analysis once.
    pub fn new(pattern: &SparsityPattern, config: SparseBdfConfig) -> CoreResult<Self> {
        let n = pattern.n();
        if n == 0 {
            return Err(CoreError::InvalidInput(
                "sparse BDF requires positive dimension".into(),
            ));
        }
        if config.max_order == 0 || config.max_order > MAX_SUPPORTED_ORDER {
            return Err(CoreError::InvalidInput(format!(
                "max_order must be in 1..={MAX_SUPPORTED_ORDER}, got {}",
                config.max_order
            )));
        }
        if !(config.gamma_ratio_bounds.0 > 0.0
            && config.gamma_ratio_bounds.0 <= 1.0
            && config.gamma_ratio_bounds.1 >= 1.0
            && config.gamma_ratio_bounds.0.is_finite()
            && config.gamma_ratio_bounds.1.is_finite())
        {
            return Err(CoreError::InvalidInput(format!(
                "invalid gamma_ratio_bounds {:?}",
                config.gamma_ratio_bounds
            )));
        }
        if config.max_newton_iters == 0 {
            return Err(CoreError::InvalidInput(
                "max_newton_iters must be positive".into(),
            ));
        }
        if let Some(h) = config.fixed_step
            && (!h.is_finite() || h <= 0.0)
        {
            return Err(CoreError::InvalidInput(format!(
                "fixed_step must be finite and positive, got {h}"
            )));
        }

        // Build CSC of pattern union diagonal (sorted strictly increasing rows per col).
        let mut cols: Vec<Vec<(usize, bool)>> = vec![Vec::new(); n];
        for i in 0..n {
            for &j in pattern.row(i) {
                cols[j].push((i, true));
            }
        }
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(pattern.nnz() + n);
        let mut declared = Vec::with_capacity(pattern.nnz() + n);
        let mut diagonal = vec![0_usize; n];
        col_ptr.push(0);
        for (j, col) in cols.into_iter().enumerate() {
            let mut has_diag = false;
            for (i, is_decl) in col {
                if !has_diag && i > j {
                    diagonal[j] = row_idx.len();
                    row_idx.push(j);
                    declared.push(false);
                    has_diag = true;
                }
                if i == j {
                    diagonal[j] = row_idx.len();
                    has_diag = true;
                }
                row_idx.push(i);
                declared.push(is_decl);
            }
            if !has_diag {
                diagonal[j] = row_idx.len();
                row_idx.push(j);
                declared.push(false);
            }
            col_ptr.push(row_idx.len());
        }

        let (colour, num_colours) = colour_columns(pattern);
        let mut groups = vec![Vec::new(); num_colours];
        for (j, &g) in colour.iter().enumerate() {
            groups[g].push(j);
        }

        let solver =
            SparseDirectSolver::try_new_symbolic_with_path(n, &col_ptr, &row_idx, config.lu_path)?;
        let nnz_w = row_idx.len();

        Ok(Self {
            n,
            config,
            col_ptr,
            row_idx,
            declared,
            diagonal,
            groups,
            j_vals: vec![0.0; nnz_w],
            w_vals: vec![0.0; nnz_w],
            seed: vec![0.0; n],
            product: vec![0.0; n],
            fd_base: vec![0.0; n],
            fd_y: vec![0.0; n],
            fd_delta: vec![0.0; n],
            covered: vec![usize::MAX; n],
            solver,
            hist_t: [0.0; HISTORY_CAP],
            hist_y: (0..HISTORY_CAP).map(|_| vec![0.0; n]).collect(),
            dd_buf: (0..HISTORY_CAP).map(|_| vec![0.0; n]).collect(),
            psi: vec![0.0; n],
            y_pred: vec![0.0; n],
            y_cur: vec![0.0; n],
            f_cur: vec![0.0; n],
            f_init: vec![0.0; n],
            rhs_buf: vec![0.0; n],
            scale: vec![0.0; n],
        })
    }

    /// Number of CPR colour groups in the declared sparsity pattern.
    pub fn colours(&self) -> usize {
        self.groups.len()
    }

    /// Number of stored CSC entries in `W = I - gamma J`.
    pub fn nnz_w(&self) -> usize {
        self.row_idx.len()
    }

    /// Integrate `y' = rhs(t, y)` over `span = (t0, t1)` (`t1 > t0`), reusing
    /// symbolic CSC/LU storage and buffers.
    ///
    /// When `jvp` is `Some`, sparse Jacobians are assembled via CPR-coloured JVP
    /// probes (failing closed on any uncovered nonzero row); otherwise CPR-coloured
    /// forward finite differences of `rhs` are used.
    #[allow(clippy::too_many_arguments)]
    pub fn solve_with_jvp<F, J>(
        &mut self,
        span: (f64, f64),
        y0: &[f64],
        rtol: f64,
        atol: &[f64],
        h0_hint: f64,
        max_steps: usize,
        mut rhs: F,
        mut jvp: Option<J>,
    ) -> CoreResult<SparseBdfSolution>
    where
        F: FnMut(f64, &[f64], &mut [f64]) -> CoreResult<()>,
        J: FnMut(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()>,
    {
        let (t0, t1) = span;
        let n = self.n;
        if y0.len() != n {
            return Err(CoreError::Dimension(format!(
                "y0 length {} does not match pattern dimension {n}",
                y0.len()
            )));
        }
        if atol.len() != n || !atol.iter().all(|&a| a.is_finite() && a >= 0.0) {
            return Err(CoreError::InvalidInput(
                "atol must have length n with finite non-negative entries".into(),
            ));
        }
        if !rtol.is_finite() || rtol <= 0.0 {
            return Err(CoreError::InvalidInput(format!(
                "rtol must be finite and positive, got {rtol}"
            )));
        }
        if !t0.is_finite() || !t1.is_finite() || t1 < t0 {
            return Err(CoreError::InvalidInput(format!(
                "span must be finite with t1 >= t0, got ({t0}, {t1})"
            )));
        }
        if !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite("y0 contains non-finite value".into()));
        }

        let mut stats = SparseBdfStats {
            colours: self.groups.len(),
            nnz_w: self.row_idx.len(),
            ..SparseBdfStats::default()
        };
        if (t1 - t0) == 0.0 {
            return Ok(SparseBdfSolution {
                success: true,
                final_time: t0,
                final_state: y0.to_vec(),
                message: "zero-length span".into(),
                stats,
            });
        }

        let span_len = t1 - t0;
        let t_eps = 1.0e-14 * span_len.max(t1.abs()).max(1.0);
        let mut counters = WorkCounters::default();

        // Initialize history with (t0, y0) and f0 = f(t0, y0).
        self.hist_t[0] = t0;
        self.hist_y[0].copy_from_slice(y0);
        let mut hist_len: usize = 1;
        rhs(t0, &self.hist_y[0], &mut self.f_init)?;
        stats.rhs_evaluations += 1;
        if !self.f_init.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "initial RHS contains non-finite value".into(),
            ));
        }

        // Initial step size h.
        fill_scale(&mut self.scale, y0, y0, rtol, atol);
        let d1 = wrms_norm(&self.f_init, &self.scale);
        let fixed_step = self.config.fixed_step;
        let mut h = if let Some(hf) = fixed_step {
            hf.min(span_len)
        } else {
            let h_cap = if h0_hint.is_finite() && h0_hint > 0.0 {
                h0_hint.min(0.05 * span_len)
            } else {
                (0.01 * span_len).min(1.0e-3)
            };
            let h_auto = if d1 > 0.0 {
                (1.0 / d1.sqrt()).min(h_cap)
            } else {
                h_cap
            };
            h_auto.clamp(1.0e-8 * span_len, span_len)
        };
        let h_min = 1.0e-14 * span_len.max(1.0);
        let h_max = span_len;

        let mut order: usize = 1;
        let max_order = self.config.max_order;
        let mut steps_since_order_change: usize = 0;
        let mut consec_rejects: usize = 0;

        let mut jac_valid = false;
        let mut lu_valid = false;
        let mut gamma_lu = 0.0_f64;
        let mut steps_since_jac: usize = 0;
        let mut prev_crate = 0.1_f64;

        let max_attempts = max_steps.max(1);
        let mut total_attempts: usize = 0;
        let newton_tol = if fixed_step.is_some() { 1.0e-3 } else { 0.05 };

        while t1 - self.hist_t[0] > t_eps {
            if total_attempts >= max_attempts {
                stats.final_order = order;
                return Ok(SparseBdfSolution {
                    success: false,
                    final_time: self.hist_t[0],
                    final_state: self.hist_y[0].clone(),
                    message: format!("attempt budget {max_attempts} exhausted"),
                    stats,
                });
            }
            total_attempts += 1;

            let rem = t1 - self.hist_t[0];
            let (h_step, t_new, is_final_clipped) = if let Some(hf) = fixed_step {
                if rem <= hf * (1.0 + 1.0e-12) {
                    (rem, t1, true)
                } else {
                    (hf, self.hist_t[0] + hf, false)
                }
            } else if rem <= h * (1.0 + 1.0e-12) {
                (rem, t1, true)
            } else {
                (h, self.hist_t[0] + h, false)
            };

            if h_step < h_min {
                stats.final_order = order;
                return Ok(SparseBdfSolution {
                    success: false,
                    final_time: self.hist_t[0],
                    final_state: self.hist_y[0].clone(),
                    message: format!("step size {h_step:e} below h_min {h_min:e}"),
                    stats,
                });
            }

            // Active order k <= hist_len.min(max_order).
            let k = order.min(hist_len).min(max_order);
            stats.max_order_used = stats.max_order_used.max(k);

            // Compute exact variable-step BDF-k weights: y_new - psi - gamma * f(t_new, y_new) = 0.
            let mut tau = [0.0_f64; HISTORY_CAP];
            for (tau_m, &ht) in tau[..hist_len].iter_mut().zip(&self.hist_t[..hist_len]) {
                *tau_m = t_new - ht;
            }
            let mut alpha0 = 0.0_f64;
            for &tau_m in &tau[..k] {
                alpha0 += 1.0 / tau_m;
            }
            let gamma = 1.0 / alpha0;

            self.psi.fill(0.0);
            for j in 0..k {
                let mut prod = 1.0;
                for m in 0..k {
                    if m != j {
                        prod *= tau[m] / (tau[m] - tau[j]);
                    }
                }
                let wj = (gamma / tau[j]) * prod;
                let hj = &self.hist_y[j];
                for (psi_i, &h_i) in self.psi.iter_mut().zip(&hj[..n]) {
                    *psi_i += wj * h_i;
                }
            }

            // Build predictor y_pred.
            let pred_points = if hist_len > k {
                k + 1
            } else if hist_len >= 2 {
                hist_len
            } else {
                1
            };
            if pred_points == 1 {
                self.y_pred.copy_from_slice(&self.hist_y[0]);
            } else {
                self.y_pred.fill(0.0);
                for j in 0..pred_points {
                    let mut wj = 1.0;
                    for m in 0..pred_points {
                        if m != j {
                            wj *= tau[m] / (tau[m] - tau[j]);
                        }
                    }
                    let hj = &self.hist_y[j];
                    for (yp_i, &h_i) in self.y_pred.iter_mut().zip(&hj[..n]) {
                        *yp_i += wj * h_i;
                    }
                }
            }

            // Weight scale for Newton and error test.
            fill_scale(&mut self.scale, &self.hist_y[0], &self.y_pred, rtol, atol);

            // Decide whether to reuse LU, refactor from cached J, or rebuild J + refactor.
            let mut jac_fresh_this_attempt = false;
            let gamma_ok = lu_valid
                && gamma_lu > 0.0
                && (gamma / gamma_lu) >= self.config.gamma_ratio_bounds.0
                && (gamma / gamma_lu) <= self.config.gamma_ratio_bounds.1;
            let jac_age_exceeded = self.config.max_steps_per_jacobian > 0
                && steps_since_jac >= self.config.max_steps_per_jacobian;

            if !jac_valid
                || (fixed_step.is_some() && jac_age_exceeded)
                || (!gamma_ok && jac_age_exceeded)
            {
                self.build_jacobian(t_new, &mut rhs, &mut jvp, &mut stats)?;
                jac_valid = true;
                jac_fresh_this_attempt = true;
                steps_since_jac = 0;
                self.factor_w(gamma, &mut counters, &mut stats)?;
                lu_valid = true;
                gamma_lu = gamma;
                prev_crate = 0.05;
            } else if !gamma_ok {
                self.factor_w(gamma, &mut counters, &mut stats)?;
                lu_valid = true;
                gamma_lu = gamma;
                prev_crate = 0.05;
            }

            // Modified Newton loop (with one automatic Jacobian refresh if stale).
            let mut converged = false;
            for _refresh_pass in 0..2 {
                self.y_cur.copy_from_slice(&self.y_pred);
                let c_ratio = gamma / gamma_lu;
                let omega = 2.0 / (1.0 + c_ratio);
                let mut prev_dnorm = 0.0_f64;
                let mut crate_est = (0.2 * prev_crate).max(0.01);
                let mut pass_ok = false;

                for iter in 0..self.config.max_newton_iters {
                    stats.newton_iterations += 1;
                    if rhs(t_new, &self.y_cur, &mut self.f_cur).is_err()
                        || !self.f_cur.iter().all(|v| v.is_finite())
                    {
                        stats.rhs_evaluations += 1;
                        break;
                    }
                    stats.rhs_evaluations += 1;

                    for i in 0..n {
                        self.rhs_buf[i] = self.psi[i] + gamma * self.f_cur[i] - self.y_cur[i];
                    }
                    if self
                        .solver
                        .solve_in_place(&mut self.rhs_buf, &mut counters)
                        .is_err()
                    {
                        break;
                    }
                    stats.linear_solves += 1;

                    for i in 0..n {
                        let d = omega * self.rhs_buf[i];
                        self.rhs_buf[i] = d;
                        self.y_cur[i] += d;
                    }
                    if !self.y_cur.iter().all(|v| v.is_finite()) {
                        break;
                    }

                    let dnorm = wrms_norm(&self.rhs_buf, &self.scale);
                    if !dnorm.is_finite() {
                        break;
                    }
                    if dnorm <= 1.0e-14 {
                        pass_ok = true;
                        prev_crate = 0.01;
                        break;
                    }
                    if iter > 0 {
                        let theta = dnorm / prev_dnorm.max(1.0e-300);
                        crate_est = (0.2 * crate_est).max(theta);
                        if theta >= 0.95 && dnorm > newton_tol {
                            break;
                        }
                        if crate_est < 1.0 && (crate_est / (1.0 - crate_est)) * dnorm <= newton_tol
                        {
                            pass_ok = true;
                            prev_crate = crate_est.clamp(0.01, 0.8);
                            break;
                        }
                    } else if crate_est < 0.5
                        && (crate_est.max(0.05) / (1.0 - crate_est.max(0.05))) * dnorm <= newton_tol
                        && dnorm <= newton_tol
                    {
                        pass_ok = true;
                        prev_crate = crate_est.clamp(0.01, 0.8);
                        break;
                    }
                    prev_dnorm = dnorm;
                }

                if pass_ok {
                    converged = true;
                    break;
                }

                stats.newton_failures += 1;
                if !jac_fresh_this_attempt {
                    // Refresh Jacobian at current prediction and refactorize at current gamma.
                    self.build_jacobian(t_new, &mut rhs, &mut jvp, &mut stats)?;
                    jac_valid = true;
                    jac_fresh_this_attempt = true;
                    steps_since_jac = 0;
                    self.factor_w(gamma, &mut counters, &mut stats)?;
                    lu_valid = true;
                    gamma_lu = gamma;
                    prev_crate = 0.05;
                } else {
                    break;
                }
            }

            if !converged {
                stats.rejected_steps += 1;
                if fixed_step.is_some() {
                    stats.final_order = order;
                    return Ok(SparseBdfSolution {
                        success: false,
                        final_time: self.hist_t[0],
                        final_state: self.hist_y[0].clone(),
                        message: "fixed-step Newton failed to converge".into(),
                        stats,
                    });
                }
                consec_rejects += 1;
                steps_since_order_change = 0;
                h *= 0.25;
                if consec_rejects >= 2 && order > 1 {
                    order -= 1;
                }
                continue;
            }

            // Compute local truncation error estimate.
            fill_scale(&mut self.scale, &self.hist_y[0], &self.y_cur, rtol, atol);
            let err_norm = if fixed_step.is_some() {
                0.0
            } else if hist_len > k {
                let lte_coeff = gamma / tau[k];
                let mut sum_sq = 0.0_f64;
                for i in 0..n {
                    let s = self.scale[i];
                    let diff = (self.y_cur[i] - self.y_pred[i]) * lte_coeff;
                    let r = if s > 0.0 {
                        diff / s
                    } else if diff == 0.0 {
                        0.0
                    } else {
                        f64::INFINITY
                    };
                    sum_sq += r * r;
                }
                (sum_sq / (n as f64)).sqrt()
            } else {
                // Step 1 (hist_len == 1, k == 1): 0.5 * ||y_1 - y_0 - h * f_0||_wrms.
                let mut sum_sq = 0.0_f64;
                for i in 0..n {
                    let s = self.scale[i];
                    let diff = 0.5 * (self.y_cur[i] - self.hist_y[0][i] - h_step * self.f_init[i]);
                    let r = if s > 0.0 {
                        diff / s
                    } else if diff == 0.0 {
                        0.0
                    } else {
                        f64::INFINITY
                    };
                    sum_sq += r * r;
                }
                (sum_sq / (n as f64)).sqrt()
            };

            if fixed_step.is_none() && (!err_norm.is_finite() || err_norm > 1.0) {
                stats.rejected_steps += 1;
                consec_rejects += 1;
                steps_since_order_change = 0;
                let shrink = if err_norm.is_finite() && err_norm > 0.0 {
                    (0.9 / (1.2 * err_norm).powf(1.0 / ((k + 1) as f64))).clamp(0.1, 0.5)
                } else {
                    0.25
                };
                h *= shrink;
                if consec_rejects >= 2 && order > 1 {
                    order -= 1;
                }
                continue;
            }

            // Accept step: rotate history right in O(1) and write new (t_new, y_cur) at index 0.
            consec_rejects = 0;
            stats.accepted_steps += 1;
            steps_since_jac += 1;
            steps_since_order_change += 1;

            for idx in (1..HISTORY_CAP).rev() {
                self.hist_t[idx] = self.hist_t[idx - 1];
            }
            self.hist_t[0] = t_new;
            self.hist_y.rotate_right(1);
            self.hist_y[0].copy_from_slice(&self.y_cur);
            hist_len = (hist_len + 1).min(HISTORY_CAP);

            if is_final_clipped || (t1 - self.hist_t[0]) <= t_eps {
                break;
            }

            if fixed_step.is_some() {
                // Ramp order up to max_order cleanly during startup.
                if order < max_order && hist_len > order {
                    order += 1;
                }
                continue;
            }

            // Adaptive step-size and order selection (CVODE/FBDF hold-h hysteresis).
            let fac_k = if err_norm <= 1.0e-16 {
                MAX_GROW_BY_ORDER[k]
            } else {
                0.9 / (1.2 * err_norm).powf(1.0 / ((k + 1) as f64))
            };
            let mut best_order = k;
            let mut best_fac = fac_k.clamp(0.2, MAX_GROW_BY_ORDER[k]);

            if steps_since_order_change > k && hist_len >= 3 {
                // Compute divided differences D_1 .. D_{m-1} in dd_buf.
                let m = hist_len.min(HISTORY_CAP);
                for j in 0..m {
                    self.dd_buf[j].copy_from_slice(&self.hist_y[j]);
                }
                let mut dd_norms = [0.0_f64; HISTORY_CAP];
                for (r, dd_slot) in dd_norms.iter_mut().enumerate().take(m).skip(1) {
                    for j in 0..(m - r) {
                        let inv_dt = 1.0 / (self.hist_t[j] - self.hist_t[j + r]);
                        let (left, right) = self.dd_buf.split_at_mut(j + 1);
                        let dst = &mut left[j];
                        let src = &right[0];
                        for i in 0..n {
                            dst[i] = (dst[i] - src[i]) * inv_dt;
                        }
                    }
                    *dd_slot = wrms_norm(&self.dd_buf[0], &self.scale);
                }

                // Candidate order k - 1 (needs D_k, i.e. m >= k + 1).
                if k > 1 && m > k {
                    let q = k - 1;
                    let err_qm = (FACTORIAL[q] / HARMONIC[q])
                        * h_step.powi((q + 1) as i32)
                        * dd_norms[q + 1];
                    let fac_qm = if err_qm <= 1.0e-16 {
                        MAX_GROW_BY_ORDER[q]
                    } else {
                        (0.9 / (1.3 * err_qm).powf(1.0 / ((q + 1) as f64)))
                            .clamp(0.2, MAX_GROW_BY_ORDER[q])
                    };
                    if fac_qm > 1.1 * best_fac {
                        best_order = q;
                        best_fac = fac_qm;
                    }
                }

                // Candidate order k + 1 (needs D_{k+2}, i.e. m >= k + 3).
                if k < max_order && m >= k + 3 {
                    let q = k + 1;
                    let err_qp = (FACTORIAL[q] / HARMONIC[q])
                        * h_step.powi((q + 1) as i32)
                        * dd_norms[q + 1];
                    let fac_qp = if err_qp <= 1.0e-16 {
                        MAX_GROW_BY_ORDER[q]
                    } else {
                        (0.9 / (1.4 * err_qp).powf(1.0 / ((q + 1) as f64)))
                            .clamp(0.2, MAX_GROW_BY_ORDER[q])
                    };
                    if fac_qp > 1.1 * best_fac {
                        best_order = q;
                        best_fac = fac_qp;
                    }
                }
            }

            if best_order != order {
                order = best_order;
                steps_since_order_change = 0;
            }

            // Hold h constant when fac is in [0.85, 1.45) to preserve gamma == gamma_lu
            // (eliminating unnecessary sparse LU refactorizations and preserving BDF zero-stability).
            if !(0.85..1.45).contains(&best_fac) {
                let capped = best_fac.clamp(0.2, MAX_GROW_BY_ORDER[order]);
                h = (h_step * capped).clamp(h_min, h_max);
            } else {
                h = h_step;
            }
        }

        stats.final_order = order;
        Ok(SparseBdfSolution {
            success: true,
            final_time: self.hist_t[0],
            final_state: self.hist_y[0].clone(),
            message: "completed".into(),
            stats,
        })
    }

    fn build_jacobian<F, J>(
        &mut self,
        t: f64,
        rhs: &mut F,
        jvp: &mut Option<J>,
        stats: &mut SparseBdfStats,
    ) -> CoreResult<()>
    where
        F: FnMut(f64, &[f64], &mut [f64]) -> CoreResult<()>,
        J: FnMut(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()>,
    {
        let n = self.n;
        self.j_vals.fill(0.0);
        stats.jacobian_builds += 1;

        if let Some(jvp_fn) = jvp.as_mut() {
            for g in 0..self.groups.len() {
                self.seed.fill(0.0);
                for &col in &self.groups[g] {
                    self.seed[col] = 1.0;
                    let start = self.col_ptr[col];
                    let end = self.col_ptr[col + 1];
                    for slot in start..end {
                        if self.declared[slot] {
                            self.covered[self.row_idx[slot]] = g;
                        }
                    }
                }
                stats.jvp_calls += 1;
                jvp_fn(t, &self.y_pred, &self.seed, &mut self.product)?;
                if !self.product.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::NonFinite(
                        "compressed JVP probe produced non-finite value".into(),
                    ));
                }
                for (row, &val) in self.product.iter().enumerate() {
                    if self.covered[row] != g && val != 0.0 {
                        return Err(CoreError::InvalidInput(format!(
                            "sparsity pattern violated: undeclared nonzero ({val:e}) at row {row} in colour group {g}"
                        )));
                    }
                }
                for &col in &self.groups[g] {
                    let start = self.col_ptr[col];
                    let end = self.col_ptr[col + 1];
                    for slot in start..end {
                        if self.declared[slot] {
                            self.j_vals[slot] = self.product[self.row_idx[slot]];
                        }
                    }
                }
            }
            self.covered.fill(usize::MAX);
        } else {
            // CPR-coloured forward finite-difference Jacobian assembly.
            let sqrt_eps = f64::EPSILON.sqrt();
            stats.rhs_evaluations += 1;
            rhs(t, &self.y_pred, &mut self.fd_base)?;
            for g in 0..self.groups.len() {
                self.fd_y.copy_from_slice(&self.y_pred);
                for &col in &self.groups[g] {
                    let yj = self.y_pred[col];
                    let step = sqrt_eps * yj.abs().max(1.0);
                    let shifted = if (yj + step).is_finite() {
                        yj + step
                    } else {
                        yj - step
                    };
                    let delta = shifted - yj;
                    self.fd_y[col] = shifted;
                    self.fd_delta[col] = delta;
                }
                stats.rhs_evaluations += 1;
                rhs(t, &self.fd_y, &mut self.product)?;
                if !self.product.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::NonFinite(
                        "coloured FD probe produced non-finite value".into(),
                    ));
                }
                for &col in &self.groups[g] {
                    let inv_d = 1.0 / self.fd_delta[col];
                    let start = self.col_ptr[col];
                    let end = self.col_ptr[col + 1];
                    for slot in start..end {
                        if self.declared[slot] {
                            let r = self.row_idx[slot];
                            self.j_vals[slot] = (self.product[r] - self.fd_base[r]) * inv_d;
                        }
                    }
                }
            }
            let _ = n;
        }
        Ok(())
    }

    fn factor_w(
        &mut self,
        gamma: f64,
        counters: &mut WorkCounters,
        stats: &mut SparseBdfStats,
    ) -> CoreResult<()> {
        for (dst, &j_val) in self.w_vals.iter_mut().zip(self.j_vals.iter()) {
            *dst = -gamma * j_val;
        }
        for &d in &self.diagonal {
            self.w_vals[d] += 1.0;
        }
        self.solver
            .refactorize(&self.col_ptr, &self.row_idx, &self.w_vals, counters)?;
        stats.factorizations += 1;
        Ok(())
    }
}

fn fill_scale(scale: &mut [f64], y_a: &[f64], y_b: &[f64], rtol: f64, atol: &[f64]) {
    for i in 0..scale.len() {
        scale[i] = atol[i] + rtol * y_a[i].abs().max(y_b[i].abs());
    }
}

fn wrms_norm(v: &[f64], scale: &[f64]) -> f64 {
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    let mut sum_sq = 0.0_f64;
    for i in 0..n {
        let s = scale[i];
        let x = v[i];
        let r = if s > 0.0 {
            x / s
        } else if x == 0.0 {
            0.0
        } else {
            return f64::INFINITY;
        };
        sum_sq += r * r;
    }
    (sum_sq / (n as f64)).sqrt()
}
