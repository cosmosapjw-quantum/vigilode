//! Opt-in VIGILODE-EVO-v1.0 wave04 (`W4`) native consumers:
//! - `SOURCE_SPATIAL`: `SP-seed` (`source_lift = "native"`) and `SP-03` (`source_lift = "affine-phi"`)
//!   on zero-allocation `O(n)` 1D Cartesian line solvers (`SourceSpatial1dLinear`),
//! - `SHIFTED_STRUCTURE`: `SS-04` (`kernel = "checked-periodic"`, `rank = 0`, `refresh = "every-change"`)
//!   wrapping exact TwoSum periodic CSC admission (`SeparableImexLinear::from_checked_sparse_periodic_diffusion`),
//! - `CAUSAL_CHART`: `CC-seed` (`chart = "identity"`) and `CC-11` (`chart = "retrospective"`,
//!   degree-3 Lagrange stage-state chart in verified `JetTable(1, 3)` with residual-implicit
//!   `ARK4(3)6L[2]SA` chart solves reusing cached `(I - h gamma L)` and outward `directed::Interval`
//!   physical-coordinate reconstruction rounding bounds),
//! - Multi-geometry spatial-vs-temporal separation verifier across Cartesian 1D/2D/3D and Sphere 2D.

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use rodas5p_core::{
    CoreError, CoreResult, WorkCounters,
    directed::{Interval, add_up, mul_up},
    frg_imex_algebra::ARK4_3_6L2SA_TABLEAU,
    scaled_error_component,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexSplitProblem, ImexStiffLinear, ObservedIntegrationResult,
    OutputSchedule, SparseLinearPart,
    mol::{Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid, SphereLaplacian},
    represented_adaptive_end_step,
    retro_nonlinear::JetTable,
};
use serde::Serialize;

use crate::{SeparableImexLinear, spatial::SpatialRows};

/// Driver identifier for `SOURCE_SPATIAL` seed (`source_lift = "native"`).
pub const EVO_W4_SP_SEED_DRIVER_ID: &str = "evo-w4-source-spatial-1d-native-v1";
/// Driver identifier for `SOURCE_SPATIAL` candidate `#03` (`source_lift = "affine-phi"`).
pub const EVO_W4_SP_03_DRIVER_ID: &str = "evo-w4-source-spatial-1d-affine-phi-v1";
/// Driver identifier for `SHIFTED_STRUCTURE` candidate `#04` (`kernel = "checked-periodic"`).
pub const EVO_W4_SS_04_DRIVER_ID: &str = "evo-w4-shifted-checked-periodic-v1";
/// Driver identifier for `CAUSAL_CHART` seed (`chart = "identity", degree = 3, window = 1`).
pub const EVO_W4_CC_SEED_DRIVER_ID: &str = "evo-w4-causal-chart-identity-deg3-v1";
/// Driver identifier for `CAUSAL_CHART` candidate `#11` (`chart = "retrospective", degree = 3, window = 1`).
pub const EVO_W4_CC_11_DRIVER_ID: &str = "evo-w4-causal-chart-retrospective-deg3-v1";

/// Precomputed exact stage-slope defect `d_i = c_i^2 / 2 - sum_{j < i} a_exp[i][j] * c_j`
/// for `ARK4(3)6L[2]SA`.
const fn compute_d_lift() -> [f64; 6] {
    let tab = &ARK4_3_6L2SA_TABLEAU;
    let mut d = [0.0_f64; 6];
    let mut i = 0;
    while i < 6 {
        let mut s_exp = 0.0;
        let mut j = 0;
        while j < i {
            s_exp += tab.a_exp[i][j] * tab.c[j];
            j += 1;
        }
        d[i] = 0.5 * tab.c[i] * tab.c[i] - s_exp;
        i += 1;
    }
    d
}

const ARK43_D_LIFT: [f64; 6] = compute_d_lift();

/// Distinct Lagrange abscissae `(0, c_2, c_3, 1)` = `(0, 83/250, 31/50, 1)` for `CC-11`.
const CC11_X1: f64 = 83.0 / 250.0;
const CC11_X2: f64 = 31.0 / 50.0;
const CC11_X3: f64 = 1.0;

#[allow(clippy::too_many_arguments)]
#[inline]
fn validate_span_and_y0(
    dimension: usize,
    problem: &ImexSplitProblem,
    linear: &dyn ImexStiffLinear,
    span: (f64, f64),
    y0: &[f64],
    adaptive: &AdaptiveStepConfig,
    requested_times: &[f64],
    out_states: &[Vec<f64>],
) -> CoreResult<()> {
    if dimension == 0 || problem.dimension != dimension || linear.dimension() != dimension {
        return Err(CoreError::Dimension(
            "wave04 workspace/problem/linear dimension mismatch".into(),
        ));
    }
    if !linear.is_time_independent() {
        return Err(CoreError::InvalidInput(
            "wave04 source/chart consumers require a time-independent linear operator".into(),
        ));
    }
    if y0.len() != dimension {
        return Err(CoreError::Dimension("y0 length mismatch".into()));
    }
    if !y0.iter().all(|v| v.is_finite()) {
        return Err(CoreError::NonFinite("y0 contains non-finite value".into()));
    }
    if !span.0.is_finite() || !span.1.is_finite() || span.0 > span.1 {
        return Err(CoreError::InvalidInput(
            "integration span must be finite with t0 <= tf".into(),
        ));
    }
    adaptive.validate()?;
    if requested_times.len() != out_states.len() {
        return Err(CoreError::Dimension(
            "requested_times and out_states length mismatch".into(),
        ));
    }
    for (k, row) in out_states.iter().enumerate() {
        if row.len() != dimension {
            return Err(CoreError::Dimension(format!(
                "out_states[{k}] length mismatch"
            )));
        }
        let tk = requested_times[k];
        if !tk.is_finite() || tk < span.0 || tk > span.1 {
            return Err(CoreError::InvalidInput(
                "requested sample time outside integration span".into(),
            ));
        }
        if k > 0 && tk <= requested_times[k - 1] {
            return Err(CoreError::InvalidInput(
                "requested_times must be strictly increasing".into(),
            ));
        }
    }
    if !requested_times.is_empty() && requested_times.last().copied() != Some(span.1) {
        return Err(CoreError::InvalidInput(
            "non-empty requested_times must terminate at tf".into(),
        ));
    }
    Ok(())
}

#[inline]
fn is_retryable_step_error(err: &CoreError) -> bool {
    matches!(
        err,
        CoreError::NonFinite(_) | CoreError::LinearSolve(_) | CoreError::NonlinearSolve(_)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepFailureKind {
    LocalError,
    NonFinite,
    LinearSolve,
    NonlinearSolve,
}

#[inline]
fn classify_retryable_error(err: &CoreError) -> StepFailureKind {
    match err {
        CoreError::NonFinite(_) => StepFailureKind::NonFinite,
        CoreError::LinearSolve(_) => StepFailureKind::LinearSolve,
        CoreError::NonlinearSolve(_) => StepFailureKind::NonlinearSolve,
        _ => StepFailureKind::LocalError,
    }
}

#[inline]
fn record_step_failure(counters: &mut WorkCounters, kind: StepFailureKind) {
    match kind {
        StepFailureKind::LocalError => {
            counters.local_error_failures = counters.local_error_failures.saturating_add(1);
        }
        StepFailureKind::NonFinite => {
            counters.nonfinite_step_failures = counters.nonfinite_step_failures.saturating_add(1);
        }
        StepFailureKind::LinearSolve => {
            counters.linear_solve_failures = counters.linear_solve_failures.saturating_add(1);
        }
        StepFailureKind::NonlinearSolve => {
            counters.nonlinear_solve_failures = counters.nonlinear_solve_failures.saturating_add(1);
        }
    }
}

#[inline]
fn eval_nonlinear_checked(
    problem: &ImexSplitProblem,
    t: f64,
    y: &[f64],
    out: &mut [f64],
    counters: &mut WorkCounters,
) -> CoreResult<()> {
    counters.rhs_calls = counters.rhs_calls.saturating_add(1);
    (problem.nonlinear)(t, y, out)?;
    if !out.iter().all(|v| v.is_finite()) {
        return Err(CoreError::NonFinite(
            "nonlinear callback produced NaN/Inf".into(),
        ));
    }
    Ok(())
}

#[inline]
fn wrms_error(y_old: &[f64], y_new: &[f64], err: &[f64], rtol: f64, atol: f64) -> CoreResult<f64> {
    let n = y_old.len();
    let mut sum_sq = 0.0_f64;
    for k in 0..n {
        if !y_new[k].is_finite() || !err[k].is_finite() {
            return Err(CoreError::NonFinite(
                "nonfinite state or embedded error".into(),
            ));
        }
        let scale = atol + rtol * y_old[k].abs().max(y_new[k].abs());
        if !scale.is_finite() {
            return Err(CoreError::NonFinite("error scale overflow".into()));
        }
        let r = scaled_error_component(err[k], scale);
        sum_sq += r * r;
    }
    let val = (sum_sq / n as f64).sqrt();
    if !val.is_finite() {
        return Err(CoreError::NonFinite("nonfinite WRMS norm".into()));
    }
    Ok(val)
}

#[inline]
fn propose_next_step(
    h: f64,
    err: f64,
    accepted: bool,
    adaptive: &AdaptiveStepConfig,
    h_min: f64,
    h_max: f64,
) -> f64 {
    // 4th-order main / 3rd-order embedded (exponent 1/4 = 0.25)
    let safety = adaptive.safety;
    let raw = if err == 0.0 {
        adaptive.max_factor
    } else {
        safety * err.powf(-0.25)
    };
    let fac = if accepted {
        raw.clamp(adaptive.min_factor, adaptive.max_factor)
    } else {
        raw.clamp(adaptive.min_factor, adaptive.reject_max_factor)
    };
    (h * fac).clamp(h_min, h_max)
}

// ============================================================================
// 1. SOURCE_SPATIAL (`SP-seed` & `SP-03` affine-phi on 1D Cartesian lines)
// ============================================================================

/// Caller-declared spatial geometry for `SOURCE_SPATIAL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum SourceSpatialGeometry {
    /// Cartesian uniform finite-volume grid (`dimension` in `1..=3`).
    Cartesian,
    /// Two-dimensional spherical surface `S^2` (`dimension == 2` required).
    Spherical,
}

/// Source-lift mode for `SOURCE_SPATIAL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum SourceLiftMode {
    /// Native `ARK4(3)6L[2]SA` explicit nonlinear source evaluation (`SP-seed`).
    Native,
    /// Stage-consistent affine-`phi` source lift `G_n = L u + N_0 + (t - t_n) sigma_1` (`SP-03`).
    AffinePhi,
}

/// Configuration for `SOURCE_SPATIAL` consumers (`SP-seed` and `SP-03`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SourceSpatialConfig {
    /// Spatial geometry declaration (`Cartesian` or `Spherical`).
    pub geometry: SourceSpatialGeometry,
    /// Intrinsic spatial dimension (`1` for 1D Cartesian line consumer; `1` on `Spherical` is refused).
    pub dimension: usize,
    /// Source-lift strategy (`Native` or `AffinePhi`).
    pub source_lift: SourceLiftMode,
}

impl SourceSpatialConfig {
    /// Official `SOURCE_SPATIAL` seed configuration (`geometry=cartesian, dimension=1, source_lift=native`).
    pub const fn seed_1d_native() -> Self {
        Self {
            geometry: SourceSpatialGeometry::Cartesian,
            dimension: 1,
            source_lift: SourceLiftMode::Native,
        }
    }

    /// Official `SOURCE_SPATIAL` candidate `#03` (`geometry=cartesian, dimension=1, source_lift=affine-phi`).
    pub const fn candidate_03_1d_affine_phi() -> Self {
        Self {
            geometry: SourceSpatialGeometry::Cartesian,
            dimension: 1,
            source_lift: SourceLiftMode::AffinePhi,
        }
    }

    /// Validate domain legality; refuses `(Spherical, dimension != 2)` including `#09` (`dimension=1`).
    pub fn validate(&self) -> CoreResult<()> {
        match self.geometry {
            SourceSpatialGeometry::Cartesian => {
                if self.dimension != 1 {
                    return Err(CoreError::InvalidInput(format!(
                        "SOURCE_SPATIAL 1D line consumer requires Cartesian dimension == 1, got {}",
                        self.dimension
                    )));
                }
                Ok(())
            }
            SourceSpatialGeometry::Spherical => {
                if self.dimension != 2 {
                    return Err(CoreError::InvalidInput(format!(
                        "SPHERE_DOMAIN_REFUSED: S^2 has intrinsic dimension 2 (colatitude, longitude); dimension={} is invalid",
                        self.dimension
                    )));
                }
                Err(CoreError::InvalidInput(
                    "SPHERE_DOMAIN_REFUSED: SourceSpatial1dWorkspace does not accept spherical operators".into(),
                ))
            }
        }
    }
}

/// Diagnostic statistics recorded by [`SourceSpatial1dWorkspace`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct SourceSpatialStats {
    /// Number of cold or post-rejection steady-consistent `phi_1`-resolvent probes executed.
    pub affine_phi_probes: u64,
    /// Number of zero-extra-eval causal continuation step-secant slopes reused.
    pub causal_secant_reuses: u64,
    /// Maximum finite infinity norm of the applied affine slope `h^2 * sigma_1`.
    pub max_affine_slope_step_norm: f64,
}

/// Result of a sampled `SOURCE_SPATIAL` 1D integration.
#[derive(Clone, Debug)]
pub struct SourceSpatialResult {
    /// Observed requested-time trajectory and exact [`WorkCounters`].
    pub observed: ObservedIntegrationResult,
    /// Total step attempts (accepted + rejected).
    pub attempts: usize,
    /// Number of accepted steps.
    pub accepted_steps: usize,
    /// Number of rejected steps.
    pub rejected_steps: usize,
    /// Driver identifier string.
    pub driver: &'static str,
    /// Source-lift telemetry.
    pub stats: SourceSpatialStats,
}

/// Zero-allocation `O(n)` 1D Cartesian line shifted solver (open tridiagonal Thomas or periodic cyclic Sherman–Morrison).
pub struct SourceSpatial1dLinear {
    dimension: usize,
    periodic: bool,
    diag: Vec<f64>,
    sub: Vec<f64>, // sub[i] = L_{i, i-1} for i in 1..n
    sup: Vec<f64>, // sup[i] = L_{i, i+1} for i in 0..n-1
    corner_top_right: f64,
    corner_bot_left: f64,
    // Preallocated Thomas / cyclic Sherman-Morrison workspace
    prepared_shift_bits: Option<u64>,
    zero_shift: bool,
    a_work: Vec<f64>,
    c_prime: Vec<f64>,
    inv_denom: Vec<f64>,
    sm_gamma: f64,
    sm_beta_over_gamma: f64,
    sm_denom: f64,
    sm_z: Vec<f64>,
}

impl SourceSpatial1dLinear {
    /// Inspect and admit a 1D tridiagonal or periodic-tridiagonal [`SparseLinearPart`]; refuses 2D/3D/spherical/non-1D CSCs.
    pub fn from_checked_1d_csc(lp: &SparseLinearPart) -> CoreResult<Self> {
        lp.validate()?;
        if lp.nrows != lp.ncols || lp.nrows < 2 {
            return Err(CoreError::InvalidInput(
                "SourceSpatial1dLinear requires a square CSC matrix of dimension >= 2".into(),
            ));
        }
        let n = lp.nrows;
        let mut diag = vec![0.0_f64; n];
        let mut sub = vec![0.0_f64; n];
        let mut sup = vec![0.0_f64; n];
        let mut corner_top_right = 0.0_f64;
        let mut corner_bot_left = 0.0_f64;

        for col in 0..n {
            for k in lp.col_ptr[col]..lp.col_ptr[col + 1] {
                let row = lp.row_idx[k];
                let val = lp.values[k];
                if !val.is_finite() {
                    return Err(CoreError::NonFinite(
                        "nonfinite CSC coefficient in SourceSpatial1dLinear".into(),
                    ));
                }
                if val == 0.0 {
                    continue;
                }
                if row == col {
                    diag[row] = val;
                } else if row == col + 1 {
                    sub[row] = val;
                } else if col == row + 1 {
                    sup[row] = val;
                } else if n >= 3 && row == 0 && col == n - 1 {
                    corner_top_right = val;
                } else if n >= 3 && row == n - 1 && col == 0 {
                    corner_bot_left = val;
                } else {
                    return Err(CoreError::InvalidInput(format!(
                        "SOURCE_SPATIAL_1D_REFUSED: entry ({row}, {col}) lies outside 1D tridiagonal/periodic line stencil for n={n}"
                    )));
                }
            }
        }
        let periodic = n >= 3 && (corner_top_right != 0.0 || corner_bot_left != 0.0);
        Ok(Self {
            dimension: n,
            periodic,
            diag,
            sub,
            sup,
            corner_top_right,
            corner_bot_left,
            prepared_shift_bits: None,
            zero_shift: false,
            a_work: vec![0.0; n],
            c_prime: vec![0.0; n],
            inv_denom: vec![0.0; n],
            sm_gamma: 0.0,
            sm_beta_over_gamma: 0.0,
            sm_denom: 1.0,
            sm_z: vec![0.0; n],
        })
    }

    /// Returns whether the admitted 1D stencil carries periodic wrap-around corners `(0, n-1)` or `(n-1, 0)`.
    pub fn is_periodic(&self) -> bool {
        self.periodic
    }

    /// Reset cached shift state for reuse benchmarking without freeing buffers.
    pub fn reset_numeric_state(&mut self) {
        self.prepared_shift_bits = None;
        self.zero_shift = false;
    }

    #[inline]
    fn thomas_solve_in_place(&self, x: &mut [f64]) -> CoreResult<()> {
        let n = self.dimension;
        x[0] *= self.inv_denom[0];
        for i in 1..n {
            x[i] = (x[i] - self.a_work[i] * x[i - 1]) * self.inv_denom[i];
        }
        for i in (0..n - 1).rev() {
            x[i] -= self.c_prime[i] * x[i + 1];
        }
        if !x.iter().all(|v| v.is_finite()) {
            return Err(CoreError::LinearSolve(
                "SourceSpatial1dLinear Thomas backsolve produced nonfinite output".into(),
            ));
        }
        Ok(())
    }

    fn try_factor_shifted(&mut self, shift: f64, sm_gamma_opt: Option<f64>) -> CoreResult<f64> {
        let n = self.dimension;
        let mut b0 = 1.0 - shift * self.diag[0];
        let mut b_last = 1.0 - shift * self.diag[n - 1];
        let alpha = -shift * self.corner_bot_left;
        let beta = -shift * self.corner_top_right;

        if let Some(sm_gamma) = sm_gamma_opt {
            if !sm_gamma.is_finite() || sm_gamma.abs() <= 1e-15 {
                return Err(CoreError::LinearSolve(
                    "SourceSpatial1dLinear invalid cyclic Sherman-Morrison gamma".into(),
                ));
            }
            let beta_over_gamma = beta / sm_gamma;
            if !beta_over_gamma.is_finite() {
                return Err(CoreError::LinearSolve(
                    "SourceSpatial1dLinear nonfinite beta/gamma".into(),
                ));
            }
            b0 -= sm_gamma;
            b_last -= alpha * beta_over_gamma;
            self.sm_gamma = sm_gamma;
            self.sm_beta_over_gamma = beta_over_gamma;
        }

        // Factor pure tridiagonal matrix M'
        self.a_work[0] = 0.0;
        if !b0.is_finite() || b0.abs() <= 1e-15 {
            return Err(CoreError::LinearSolve(
                "SourceSpatial1dLinear singular pivot at row 0".into(),
            ));
        }
        self.inv_denom[0] = 1.0 / b0;
        self.c_prime[0] = (-shift * self.sup[0]) * self.inv_denom[0];
        if !self.inv_denom[0].is_finite() || !self.c_prime[0].is_finite() {
            return Err(CoreError::LinearSolve(
                "SourceSpatial1dLinear nonfinite factor at row 0".into(),
            ));
        }
        for i in 1..n {
            let ai = -shift * self.sub[i];
            self.a_work[i] = ai;
            let bi = if i == n - 1 {
                b_last
            } else {
                1.0 - shift * self.diag[i]
            };
            let denom = bi - ai * self.c_prime[i - 1];
            if !denom.is_finite() || denom.abs() <= 1e-15 {
                return Err(CoreError::LinearSolve(format!(
                    "SourceSpatial1dLinear singular pivot at row {i}"
                )));
            }
            self.inv_denom[i] = 1.0 / denom;
            self.c_prime[i] = if i + 1 < n {
                (-shift * self.sup[i]) * self.inv_denom[i]
            } else {
                0.0
            };
            if !self.inv_denom[i].is_finite() || !self.c_prime[i].is_finite() {
                return Err(CoreError::LinearSolve(format!(
                    "SourceSpatial1dLinear nonfinite factor at row {i}"
                )));
            }
        }

        if sm_gamma_opt.is_some() {
            self.sm_z.fill(0.0);
            self.sm_z[0] = self.sm_gamma;
            self.sm_z[n - 1] = alpha;
            // Solve M' z = u_sm into sm_z with full finiteness check
            self.sm_z[0] *= self.inv_denom[0];
            for i in 1..n {
                self.sm_z[i] =
                    (self.sm_z[i] - self.a_work[i] * self.sm_z[i - 1]) * self.inv_denom[i];
            }
            for i in (0..n - 1).rev() {
                self.sm_z[i] -= self.c_prime[i] * self.sm_z[i + 1];
            }
            if !self.sm_z.iter().all(|v| v.is_finite()) {
                return Err(CoreError::LinearSolve(
                    "SourceSpatial1dLinear cyclic Sherman-Morrison z vector nonfinite".into(),
                ));
            }
            let sm_denom = 1.0 + self.sm_z[0] + self.sm_beta_over_gamma * self.sm_z[n - 1];
            if !sm_denom.is_finite() || sm_denom.abs() <= 1e-15 {
                return Err(CoreError::LinearSolve(
                    "SourceSpatial1dLinear singular cyclic Sherman-Morrison denominator".into(),
                ));
            }
            self.sm_denom = sm_denom;
            Ok(sm_denom)
        } else {
            Ok(1.0)
        }
    }
}

impl ImexStiffLinear for SourceSpatial1dLinear {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() {
            return Err(CoreError::NonFinite("apply_l time must be finite".into()));
        }
        let n = self.dimension;
        if y.len() != n || out.len() != n {
            return Err(CoreError::Dimension(
                "SourceSpatial1dLinear::apply_l dimension mismatch".into(),
            ));
        }
        for i in 0..n {
            let mut acc = self.diag[i] * y[i];
            if i > 0 {
                acc += self.sub[i] * y[i - 1];
            }
            if i + 1 < n {
                acc += self.sup[i] * y[i + 1];
            }
            out[i] = acc;
        }
        if self.periodic {
            out[0] += self.corner_top_right * y[n - 1];
            out[n - 1] += self.corner_bot_left * y[0];
        }
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SourceSpatial1dLinear::apply_l produced nonfinite output".into(),
            ));
        }
        counters.linear_matvecs = counters.linear_matvecs.saturating_add(1);
        counters.linear_matvec_vectors = counters.linear_matvec_vectors.saturating_add(1);
        Ok(())
    }

    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() || !shift.is_finite() || shift < 0.0 {
            return Err(CoreError::InvalidInput(
                "SourceSpatial1dLinear::prepare_shifted requires finite t and shift >= 0".into(),
            ));
        }
        let bits = shift.to_bits();
        if self.prepared_shift_bits == Some(bits) {
            return Ok(());
        }
        self.prepared_shift_bits = None;
        if shift == 0.0 {
            self.zero_shift = true;
            self.prepared_shift_bits = Some(bits);
            counters.direct_factorizations = counters.direct_factorizations.saturating_add(1);
            return Ok(());
        }
        self.zero_shift = false;
        let n = self.dimension;
        if !self.periodic {
            self.try_factor_shifted(shift, None)?;
        } else {
            let b0_raw = 1.0 - shift * self.diag[0];
            let b_last_raw = 1.0 - shift * self.diag[n - 1];
            let alpha = -shift * self.corner_bot_left;
            let beta = -shift * self.corner_top_right;
            let g_std = if b0_raw.abs() > 1e-12 { -b0_raw } else { -1.0 };
            if alpha * beta < 0.0 {
                // Opposite-sign corners (e.g., skew-periodic advection): avoid b_last' = b_last - |a*b|/b0 zero pivot
                let g_skew = if b0_raw.abs() > 1e-12 {
                    0.5 * b0_raw
                } else {
                    1.0
                };
                if self.try_factor_shifted(shift, Some(g_skew)).is_err() {
                    self.try_factor_shifted(shift, Some(g_std))?;
                }
            } else {
                let first = self.try_factor_shifted(shift, Some(g_std));
                let need_neumann = match &first {
                    Ok(sm_denom) => sm_denom.abs() <= 1e-10,
                    Err(_) => true,
                };
                if need_neumann
                    && alpha * beta > 0.0
                    && b0_raw > alpha.abs()
                    && b_last_raw > beta.abs()
                {
                    let g_neumann = -alpha;
                    if self.try_factor_shifted(shift, Some(g_neumann)).is_err() {
                        if first.is_ok() {
                            self.try_factor_shifted(shift, Some(g_std))?;
                        } else {
                            first?;
                        }
                    }
                } else {
                    first?;
                }
            }
        }

        self.prepared_shift_bits = Some(bits);
        counters.direct_factorizations = counters.direct_factorizations.saturating_add(1);
        Ok(())
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if self.prepared_shift_bits.is_none() {
            return Err(CoreError::LinearSolve(
                "SourceSpatial1dLinear::solve_shifted_into called before prepare_shifted".into(),
            ));
        }
        let n = self.dimension;
        if rhs.len() != n || u.len() != n {
            return Err(CoreError::Dimension(
                "SourceSpatial1dLinear::solve_shifted_into dimension mismatch".into(),
            ));
        }
        if !tol.is_finite() || tol < 0.0 {
            return Err(CoreError::InvalidInput(
                "solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "SourceSpatial1dLinear RHS contains NaN/Inf".into(),
            ));
        }
        u.copy_from_slice(rhs);
        if !self.zero_shift {
            self.thomas_solve_in_place(u)?;
            if self.periodic {
                let fac = (u[0] + self.sm_beta_over_gamma * u[n - 1]) / self.sm_denom;
                if !fac.is_finite() {
                    return Err(CoreError::LinearSolve(
                        "SourceSpatial1dLinear cyclic correction nonfinite".into(),
                    ));
                }
                for (ui, &zi) in u.iter_mut().zip(&self.sm_z) {
                    *ui -= fac * zi;
                }
                if !u.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::LinearSolve(
                        "SourceSpatial1dLinear cyclic output nonfinite".into(),
                    ));
                }
            }
        }
        counters.linear_solves = counters.linear_solves.saturating_add(1);
        counters.direct_solve_calls = counters.direct_solve_calls.saturating_add(1);
        Ok(())
    }
}

/// Reusable zero-hot-loop-allocation workspace for `SOURCE_SPATIAL` 1D integration (`SP-seed` & `SP-03`).
pub struct SourceSpatial1dWorkspace {
    dimension: usize,
    y: Vec<f64>,
    y_next: Vec<f64>,
    y_err: Vec<f64>,
    u_stage: [Vec<f64>; 6],
    lu_stage: [Vec<f64>; 6],
    nu_stage: [Vec<f64>; 6],
    rhs: Vec<f64>,
    u_probe: Vec<f64>,
    n_probe: Vec<f64>,
    sigma1: Vec<f64>,
    prev_n: Vec<f64>,
    prev_h: f64,
    has_prev: bool,
    d1: Vec<f64>,
    d2: Vec<f64>,
    d3: Vec<f64>,
    stats: SourceSpatialStats,
}

impl SourceSpatial1dWorkspace {
    /// Allocate reusable buffers for state dimension `dimension`.
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::InvalidInput(
                "SourceSpatial1dWorkspace requires positive dimension".into(),
            ));
        }
        Ok(Self {
            dimension,
            y: vec![0.0; dimension],
            y_next: vec![0.0; dimension],
            y_err: vec![0.0; dimension],
            u_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            lu_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            nu_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            rhs: vec![0.0; dimension],
            u_probe: vec![0.0; dimension],
            n_probe: vec![0.0; dimension],
            sigma1: vec![0.0; dimension],
            prev_n: vec![0.0; dimension],
            prev_h: 0.0,
            has_prev: false,
            d1: vec![0.0; dimension],
            d2: vec![0.0; dimension],
            d3: vec![0.0; dimension],
            stats: SourceSpatialStats::default(),
        })
    }

    /// State dimension of this workspace.
    pub fn dimension(&self) -> usize {
        self.dimension
    }

    /// Reset per-run counters and causal step history while retaining preallocated buffers.
    pub fn reset_stats(&mut self) {
        self.has_prev = false;
        self.prev_h = 0.0;
        self.stats = SourceSpatialStats::default();
    }

    /// Execute adaptive `ARK4(3)6L[2]SA` integration into preallocated output slices.
    /// Requires a time-independent `linear`; a declared `L(t)` is refused before callbacks
    /// or output mutation. Requested binary64 times and `adaptive.max_step_policy` are exact.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_into_preallocated(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &SourceSpatialConfig,
        requested_times: &[f64],
        out_states: &mut [Vec<f64>],
        counters: &mut WorkCounters,
    ) -> CoreResult<(usize, usize, usize, usize, SourceSpatialStats)> {
        config.validate()?;
        validate_span_and_y0(
            self.dimension,
            problem,
            linear,
            span,
            y0,
            adaptive,
            requested_times,
            out_states,
        )?;
        self.reset_stats();
        let n = self.dimension;
        let (t0, tf) = span;
        self.y.copy_from_slice(y0);
        let mut next_sample = 0usize;
        if let Some(&first_t) = requested_times.first()
            && first_t == t0
        {
            out_states[0].copy_from_slice(y0);
            next_sample = 1;
        }
        if t0 == tf {
            return Ok((0, 0, 0, next_sample, self.stats));
        }

        let tab = &ARK4_3_6L2SA_TABLEAU;
        let mut t = t0;
        let span_len = tf - t0;
        let h_max = adaptive.max_step.min(span_len);
        let h_min = adaptive.min_step.min(h_max);
        let mut h = adaptive.initial_step.min(span_len).clamp(h_min, h_max);
        let mut last_rejected_step = None;
        let mut attempts = 0usize;
        let mut accepted = 0usize;
        let mut rejected = 0usize;

        while t < tf && attempts < adaptive.max_attempts {
            let step_h = match represented_adaptive_end_step(t, h, tf, adaptive, last_rejected_step)
            {
                Ok(Some(step)) => step,
                Err(CoreError::InvalidInput(_)) if attempts > 0 => break,
                Ok(None) => break,
                Err(error) => return Err(error),
            };
            let t_next = t + step_h;
            // A failed attempt must not retry the same represented interval.
            last_rejected_step = Some(step_h);
            attempts += 1;
            let shift = step_h * tab.gamma;

            // Stage 0
            self.u_stage[0].copy_from_slice(&self.y);
            let mut stage_ok = true;
            let mut fail_kind = StepFailureKind::LocalError;
            if let Err(e) = linear.apply_l(t, &self.u_stage[0], &mut self.lu_stage[0], counters) {
                if !is_retryable_step_error(&e) {
                    return Err(e);
                }
                fail_kind = classify_retryable_error(&e);
                stage_ok = false;
            }
            if stage_ok
                && let Err(e) = eval_nonlinear_checked(
                    problem,
                    t,
                    &self.u_stage[0],
                    &mut self.nu_stage[0],
                    counters,
                )
            {
                if !is_retryable_step_error(&e) {
                    return Err(e);
                }
                fail_kind = classify_retryable_error(&e);
                stage_ok = false;
            }
            if stage_ok && let Err(e) = linear.prepare_shifted(t, shift, counters) {
                if !is_retryable_step_error(&e) {
                    return Err(e);
                }
                fail_kind = classify_retryable_error(&e);
                stage_ok = false;
            }

            // Compute causal affine step increment h^2 * sigma1 for SP-03 (subnormal-safe, zero extra factorizations)
            if stage_ok && config.source_lift == SourceLiftMode::AffinePhi {
                if self.has_prev && self.prev_h > 0.0 {
                    let ratio = step_h / self.prev_h;
                    let mut max_step_norm = 0.0_f64;
                    for k in 0..n {
                        let h2s = ratio * step_h * (self.nu_stage[0][k] - self.prev_n[k]);
                        if !h2s.is_finite() {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                        self.sigma1[k] = h2s;
                        max_step_norm = max_step_norm.max(h2s.abs());
                    }
                    if stage_ok {
                        self.stats.causal_secant_reuses =
                            self.stats.causal_secant_reuses.saturating_add(1);
                        self.stats.max_affine_slope_step_norm =
                            self.stats.max_affine_slope_step_norm.max(max_step_norm);
                    }
                } else {
                    for k in 0..n {
                        let v = self.y[k] + shift * self.nu_stage[0][k];
                        if !v.is_finite() {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                        self.rhs[k] = v;
                    }
                    if stage_ok
                        && let Err(e) =
                            linear.solve_shifted_into(&self.rhs, &mut self.u_probe, 0.0, counters)
                    {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                    }
                    if stage_ok
                        && let Err(e) = eval_nonlinear_checked(
                            problem,
                            t + shift,
                            &self.u_probe,
                            &mut self.n_probe,
                            counters,
                        )
                    {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                    }
                    if stage_ok {
                        let h_over_gamma = step_h / tab.gamma;
                        let mut max_step_norm = 0.0_f64;
                        for k in 0..n {
                            let h2s = h_over_gamma * (self.n_probe[k] - self.nu_stage[0][k]);
                            if !h2s.is_finite() {
                                stage_ok = false;
                                fail_kind = StepFailureKind::NonFinite;
                                break;
                            }
                            self.sigma1[k] = h2s;
                            max_step_norm = max_step_norm.max(h2s.abs());
                        }
                        if stage_ok {
                            self.stats.affine_phi_probes =
                                self.stats.affine_phi_probes.saturating_add(1);
                            self.stats.max_affine_slope_step_norm =
                                self.stats.max_affine_slope_step_norm.max(max_step_norm);
                        }
                    }
                }
            } else {
                self.sigma1.fill(0.0);
            }

            // Stages 1..6
            if stage_ok {
                for (i, &d_lift_i) in ARK43_D_LIFT.iter().enumerate().skip(1) {
                    let lift_coef = if config.source_lift == SourceLiftMode::AffinePhi {
                        d_lift_i
                    } else {
                        0.0
                    };
                    for k in 0..n {
                        let mut acc = self.y[k] + lift_coef * self.sigma1[k];
                        for j in 0..i {
                            acc += step_h
                                * (tab.a_imp[i][j] * self.lu_stage[j][k]
                                    + tab.a_exp[i][j] * self.nu_stage[j][k]);
                        }
                        if !acc.is_finite() {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                        self.rhs[k] = acc;
                    }
                    if !stage_ok {
                        break;
                    }
                    if let Err(e) =
                        linear.solve_shifted_into(&self.rhs, &mut self.u_stage[i], 0.0, counters)
                    {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                        break;
                    }
                    let ti = t + tab.c[i] * step_h;
                    if let Err(e) =
                        linear.apply_l(ti, &self.u_stage[i], &mut self.lu_stage[i], counters)
                    {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                        break;
                    }
                    if let Err(e) = eval_nonlinear_checked(
                        problem,
                        ti,
                        &self.u_stage[i],
                        &mut self.nu_stage[i],
                        counters,
                    ) {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                        break;
                    }
                }
            }

            let err_norm = if stage_ok {
                for k in 0..n {
                    let mut sum_b = 0.0;
                    let mut sum_err = 0.0;
                    for i in 0..6 {
                        let f_i = self.lu_stage[i][k] + self.nu_stage[i][k];
                        sum_b += tab.b[i] * f_i;
                        sum_err += (tab.b[i] - tab.b_hat[i]) * f_i;
                    }
                    self.y_next[k] = self.y[k] + step_h * sum_b;
                    self.y_err[k] = step_h * sum_err;
                }
                match wrms_error(
                    &self.y,
                    &self.y_next,
                    &self.y_err,
                    adaptive.rtol,
                    adaptive.atol,
                ) {
                    Ok(v) => v,
                    Err(_) => {
                        stage_ok = false;
                        fail_kind = StepFailureKind::NonFinite;
                        f64::INFINITY
                    }
                }
            } else {
                f64::INFINITY
            };

            // Stage dense samples and verify finiteness atomically before committing step
            let mut staged_next_sample = next_sample;
            if stage_ok && err_norm <= 1.0 {
                let has_interior = requested_times
                    .get(next_sample)
                    .is_some_and(|&req| req < t_next);
                if has_interior {
                    for k in 0..n {
                        let mut c1 = 0.0;
                        let mut c2 = 0.0;
                        let mut c3 = 0.0;
                        for i in 0..6 {
                            let f_i = self.lu_stage[i][k] + self.nu_stage[i][k];
                            c1 += tab.dense_d1[i] * f_i;
                            c2 += tab.dense_d2[i] * f_i;
                            c3 += tab.dense_d3[i] * f_i;
                        }
                        let d1k = step_h * c1;
                        let d2k = step_h * c2;
                        let d3k = step_h * c3;
                        if !d1k.is_finite() || !d2k.is_finite() || !d3k.is_finite() {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                        self.d1[k] = d1k;
                        self.d2[k] = d2k;
                        self.d3[k] = d3k;
                    }
                }
                if stage_ok {
                    while let Some(&req) = requested_times.get(staged_next_sample) {
                        if req > t_next {
                            break;
                        }
                        if req == t_next {
                            out_states[staged_next_sample].copy_from_slice(&self.y_next);
                        } else {
                            let th = (req - t) / step_h;
                            let dst = &mut out_states[staged_next_sample];
                            for (k, d) in dst.iter_mut().enumerate().take(n) {
                                let v = self.y[k]
                                    + th * (self.d1[k] + th * (self.d2[k] + th * self.d3[k]));
                                if !v.is_finite() {
                                    stage_ok = false;
                                    fail_kind = StepFailureKind::NonFinite;
                                    break;
                                }
                                *d = v;
                            }
                            if !stage_ok {
                                break;
                            }
                        }
                        staged_next_sample += 1;
                    }
                }
            }

            if stage_ok && err_norm <= 1.0 {
                // Commit accepted step atomically
                next_sample = staged_next_sample;
                self.prev_n.copy_from_slice(&self.nu_stage[0]);
                self.prev_h = step_h;
                self.has_prev = true;
                self.y.copy_from_slice(&self.y_next);
                t = t_next;
                last_rejected_step = None;
                accepted += 1;
                counters.accepted_steps = counters.accepted_steps.saturating_add(1);
                if t >= tf {
                    break;
                }
                h = propose_next_step(step_h, err_norm, true, adaptive, h_min, h_max);
            } else {
                // Transactional rollback: accepted t, y, prev_n, prev_h, next_sample unchanged!
                rejected += 1;
                counters.rejected_steps = counters.rejected_steps.saturating_add(1);
                record_step_failure(counters, fail_kind);
                self.has_prev = false;
                if step_h <= h_min {
                    break;
                }
                h = if stage_ok {
                    propose_next_step(step_h, err_norm, false, adaptive, h_min, h_max)
                } else {
                    (0.5 * step_h).max(h_min)
                };
            }
        }
        Ok((accepted, rejected, attempts, next_sample, self.stats))
    }

    /// Adaptive `SOURCE_SPATIAL` 1D integration sampled at [`OutputSchedule`] times.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &SourceSpatialConfig,
        schedule: &OutputSchedule,
    ) -> CoreResult<SourceSpatialResult> {
        schedule.validate_span(span.0, span.1)?;
        let req = schedule.times();
        let mut out_states: Vec<Vec<f64>> =
            (0..req.len()).map(|_| vec![0.0; self.dimension]).collect();
        let mut counters = WorkCounters::default();
        let (accepted, rejected, attempts, emitted, stats) = self.integrate_into_preallocated(
            problem,
            linear,
            span,
            y0,
            adaptive,
            config,
            req,
            &mut out_states,
            &mut counters,
        )?;
        let success = emitted == req.len();
        out_states.truncate(emitted);
        let out_t = req[..emitted].to_vec();
        let driver = match config.source_lift {
            SourceLiftMode::Native => EVO_W4_SP_SEED_DRIVER_ID,
            SourceLiftMode::AffinePhi => EVO_W4_SP_03_DRIVER_ID,
        };
        Ok(SourceSpatialResult {
            observed: ObservedIntegrationResult {
                t: out_t,
                y: out_states,
                success,
                message: if success {
                    "ok".into()
                } else {
                    "step limit or minimum step reached".into()
                },
                counters,
                internal_steps: accepted,
                output_clipped_steps: 0,
            },
            attempts,
            accepted_steps: accepted,
            rejected_steps: rejected,
            driver,
            stats,
        })
    }
}

// ============================================================================
// 2. SHIFTED_STRUCTURE (`SS-04`: checked-periodic, rank=0, refresh=every-change)
// ============================================================================

/// Caller-supplied periodic grid declaration for `SHIFTED_STRUCTURE` `#04` (`SS-04`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CheckedPeriodicDeclaration {
    /// Number of cells along each Cartesian axis (`1..=3` axes, axis 0 fastest).
    pub cells: Vec<usize>,
    /// Discretized diffusion rates `D_a / h_a^2` along each axis.
    pub rates: Vec<f64>,
}

/// Zero-allocation `SHIFTED_STRUCTURE` `#04` (`checked-periodic`, `rank=0`, `refresh=every-change`) linear backend.
pub struct ShiftedStructureCheckedPeriodicLinear {
    inner: SeparableImexLinear,
    prepared: bool,
}

impl ShiftedStructureCheckedPeriodicLinear {
    /// Validate a canonical CSC [`SparseLinearPart`] against an explicit periodic grid declaration via exact TwoSum balance.
    pub fn new(lp: &SparseLinearPart, decl: &CheckedPeriodicDeclaration) -> CoreResult<Self> {
        let inner = SeparableImexLinear::from_checked_sparse_periodic_diffusion(
            lp,
            &decl.cells,
            &decl.rates,
            SpatialRows::Serial,
        )
        .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
        Ok(Self {
            inner,
            prepared: false,
        })
    }

    /// Reset cached shift state for reuse benchmarking without reallocating FFT plans.
    pub fn reset_numeric_state(&mut self) {
        self.prepared = false;
        let mut dummy = WorkCounters::default();
        let _ = self.inner.prepare_shifted(0.0, 0.0, &mut dummy);
    }
}

impl ImexStiffLinear for ShiftedStructureCheckedPeriodicLinear {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }

    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner.apply_l(t, y, out, counters)
    }

    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let was_prepared = self.prepared;
        self.prepared = false;
        let before_facts = counters.direct_factorizations;
        self.inner.prepare_shifted(t, shift, counters)?;
        if !was_prepared && counters.direct_factorizations == before_facts {
            counters.direct_factorizations = counters.direct_factorizations.saturating_add(1);
        }
        self.prepared = true;
        Ok(())
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !self.prepared {
            return Err(CoreError::LinearSolve(
                "ShiftedStructureCheckedPeriodicLinear::solve_shifted_into called before prepare_shifted"
                    .into(),
            ));
        }
        self.inner.solve_shifted_into(rhs, u, tol, counters)
    }
}

// ============================================================================
// 3. CAUSAL_CHART (`CC-seed` identity & `CC-11` retrospective degree-3 chart)
// ============================================================================

/// Coordinate chart mode for `CAUSAL_CHART`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum CausalChartMode {
    /// Identity physical chart `P(t) = I, c(t) = 0` (`CC-seed`).
    Identity,
    /// Single-step residual-implicit retrospective degree-3 stage-Lagrange chart (`CC-11`).
    Retrospective,
}

/// Configuration for `CAUSAL_CHART` (`CC-seed` and `CC-11`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CausalChartConfig {
    /// Chart mode (`Identity` or `Retrospective`).
    pub chart: CausalChartMode,
    /// Polynomial chart degree (`3` for `JetTable(1, 3)`).
    pub degree: usize,
    /// Causal window size (`1` step).
    pub window: usize,
}

impl CausalChartConfig {
    /// Official `CAUSAL_CHART` seed (`chart=identity, degree=3, window=1`).
    pub const fn seed_identity_deg3() -> Self {
        Self {
            chart: CausalChartMode::Identity,
            degree: 3,
            window: 1,
        }
    }

    /// Official `CAUSAL_CHART` candidate `#11` (`chart=retrospective, degree=3, window=1`).
    pub const fn candidate_11_retrospective_deg3() -> Self {
        Self {
            chart: CausalChartMode::Retrospective,
            degree: 3,
            window: 1,
        }
    }

    /// Validate chart configuration (`degree == 3`, `window == 1`).
    pub fn validate(&self) -> CoreResult<()> {
        if self.degree != 3 {
            return Err(CoreError::InvalidInput(format!(
                "CAUSAL_CHART wave04 requires degree == 3, got {}",
                self.degree
            )));
        }
        if self.window != 1 {
            return Err(CoreError::InvalidInput(format!(
                "CAUSAL_CHART wave04 requires window == 1, got {}",
                self.window
            )));
        }
        Ok(())
    }
}

/// Diagnostic statistics for [`CausalChartWorkspace`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct CausalChartStats {
    /// Number of retrospective degree-3 chart correction passes executed.
    pub retrospective_passes: u64,
    /// Number of Pass-1 chart rollbacks triggered by error/nonfinite/solve failure.
    pub chart_rollbacks: u64,
    /// Number of `JetTable(1, 3)` verified basis channels (`4`).
    pub jet_channels: usize,
    /// Maximum outward `directed::Interval` physical reconstruction rounding bound across sampled outputs.
    pub max_physical_reconstruction_roundoff_bound: f64,
    /// Maximum infinity norm of the chart correction `||z||_inf` on accepted steps.
    pub max_chart_correction_norm: f64,
}

/// Result of a sampled `CAUSAL_CHART` integration.
#[derive(Clone, Debug)]
pub struct CausalChartResult {
    /// Observed requested-time trajectory and exact [`WorkCounters`].
    pub observed: ObservedIntegrationResult,
    /// Total step attempts (accepted + rejected).
    pub attempts: usize,
    /// Number of accepted steps.
    pub accepted_steps: usize,
    /// Number of rejected steps.
    pub rejected_steps: usize,
    /// Driver identifier string.
    pub driver: &'static str,
    /// Chart transformation and outward bound telemetry.
    pub stats: CausalChartStats,
}

/// Reusable zero-hot-loop-allocation workspace for `CAUSAL_CHART` (`CC-seed` and `CC-11`).
pub struct CausalChartWorkspace {
    dimension: usize,
    jet_channels: usize,
    y: Vec<f64>,
    y_next: Vec<f64>,
    y_err: Vec<f64>,
    // Pass 0 buffers
    u_stage: [Vec<f64>; 6],
    lu_stage: [Vec<f64>; 6],
    nu_stage: [Vec<f64>; 6],
    yn0: Vec<f64>,
    // Degree-3 stage-Lagrange chart coefficients C0..C3 (basis of JetTable(1, 3))
    c0: Vec<f64>,
    c1: Vec<f64>,
    c2: Vec<f64>,
    c3: Vec<f64>,
    // Pass 1 residual-implicit chart buffers
    n_cn: [Vec<f64>; 6],
    r_imp: [Vec<f64>; 6],
    z_stage: [Vec<f64>; 6],
    gz_stage: [Vec<f64>; 6],
    fz_stage: [Vec<f64>; 6],
    cn_tmp: Vec<f64>,
    lcn_tmp: Vec<f64>,
    rhs: Vec<f64>,
    // Dense cubic coefficients
    d1: Vec<f64>,
    d2: Vec<f64>,
    d3: Vec<f64>,
    stats: CausalChartStats,
}

impl CausalChartWorkspace {
    /// Allocate workspace and verify `rodas5p_integrators::retro_nonlinear::JetTable::new(1, 3)`.
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::InvalidInput(
                "CausalChartWorkspace requires positive dimension".into(),
            ));
        }
        let jet = JetTable::new(1, 3)?;
        let jet_channels = jet.channels();
        if jet_channels != 4 {
            return Err(CoreError::InvalidInput(
                "JetTable(1, 3) expected 4 basis channels".into(),
            ));
        }
        Ok(Self {
            dimension,
            jet_channels,
            y: vec![0.0; dimension],
            y_next: vec![0.0; dimension],
            y_err: vec![0.0; dimension],
            u_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            lu_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            nu_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            yn0: vec![0.0; dimension],
            c0: vec![0.0; dimension],
            c1: vec![0.0; dimension],
            c2: vec![0.0; dimension],
            c3: vec![0.0; dimension],
            n_cn: std::array::from_fn(|_| vec![0.0; dimension]),
            r_imp: std::array::from_fn(|_| vec![0.0; dimension]),
            z_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            gz_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            fz_stage: std::array::from_fn(|_| vec![0.0; dimension]),
            cn_tmp: vec![0.0; dimension],
            lcn_tmp: vec![0.0; dimension],
            rhs: vec![0.0; dimension],
            d1: vec![0.0; dimension],
            d2: vec![0.0; dimension],
            d3: vec![0.0; dimension],
            stats: CausalChartStats {
                jet_channels,
                ..Default::default()
            },
        })
    }

    /// State dimension of this workspace.
    pub fn dimension(&self) -> usize {
        self.dimension
    }

    /// Reset per-run telemetry without freeing preallocated stage/chart buffers.
    pub fn reset_stats(&mut self) {
        self.stats = CausalChartStats {
            jet_channels: self.jet_channels,
            ..Default::default()
        };
    }

    #[inline]
    fn build_stage_lagrange_chart(&mut self) -> bool {
        let n = self.dimension;
        let inv_x1 = 1.0 / CC11_X1;
        let inv_x2_x1 = 1.0 / (CC11_X2 - CC11_X1);
        let inv_x3_x2 = 1.0 / (CC11_X3 - CC11_X2);
        let inv_x2 = 1.0 / CC11_X2;
        let inv_x3_x1 = 1.0 / (CC11_X3 - CC11_X1);
        let inv_x3 = 1.0 / CC11_X3;
        for k in 0..n {
            let f0 = self.y[k];
            let f1 = self.u_stage[2][k];
            let f2 = self.u_stage[3][k];
            let f3 = self.yn0[k];
            let f01 = (f1 - f0) * inv_x1;
            let f12 = (f2 - f1) * inv_x2_x1;
            let f23 = (f3 - f2) * inv_x3_x2;
            let f012 = (f12 - f01) * inv_x2;
            let f123 = (f23 - f12) * inv_x3_x1;
            let f0123 = (f123 - f012) * inv_x3;
            let c0k = f0;
            let c1k = f01 - f012 * CC11_X1 + f0123 * (CC11_X1 * CC11_X2);
            let c2k = f012 - f0123 * (CC11_X1 + CC11_X2);
            let c3k = f0123;
            if !c0k.is_finite() || !c1k.is_finite() || !c2k.is_finite() || !c3k.is_finite() {
                return false;
            }
            self.c0[k] = c0k;
            self.c1[k] = c1k;
            self.c2[k] = c2k;
            self.c3[k] = c3k;
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn outward_horner_reconstruction_bound(
        c0: f64,
        c1: f64,
        c2: f64,
        c3: f64,
        th: f64,
        d1: f64,
        d2: f64,
        d3: f64,
        is_endpoint: bool,
        zn1: f64,
        y_phys: f64,
    ) -> CoreResult<f64> {
        let cn_iv = if is_endpoint {
            Interval::point(c0)?
                .add(Interval::point(c1)?)?
                .add(Interval::point(c2)?)?
                .add(Interval::point(c3)?)?
        } else {
            let th_iv = Interval::point(th)?;
            let p = Interval::point(c2)?.add(th_iv.mul(Interval::point(c3)?)?)?;
            let p = Interval::point(c1)?.add(th_iv.mul(p)?)?;
            Interval::point(c0)?.add(th_iv.mul(p)?)?
        };
        let z_iv = if is_endpoint {
            Interval::point(zn1)?
        } else {
            let th_iv = Interval::point(th)?;
            let q = Interval::point(d2)?.add(th_iv.mul(Interval::point(d3)?)?)?;
            let q = Interval::point(d1)?.add(th_iv.mul(q)?)?;
            th_iv.mul(q)?
        };
        let iv_sum = cn_iv.add(z_iv)?;
        let diff_mag = iv_sum.sub(Interval::point(y_phys)?)?.mag();
        let ulp_floor = mul_up(f64::EPSILON * 0.5, add_up(cn_iv.mag(), z_iv.mag())?)?;
        Ok(diff_mag.max(ulp_floor))
    }

    /// Execute one adaptive `CAUSAL_CHART` integration into caller-owned preallocated output buffers (zero hot-loop heap allocs).
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_into_preallocated(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &CausalChartConfig,
        requested_times: &[f64],
        out_states: &mut [Vec<f64>],
        counters: &mut WorkCounters,
    ) -> CoreResult<(usize, usize, usize, usize, CausalChartStats)> {
        config.validate()?;
        validate_span_and_y0(
            self.dimension,
            problem,
            linear,
            span,
            y0,
            adaptive,
            requested_times,
            out_states,
        )?;
        self.reset_stats();
        let n = self.dimension;
        let (t0, tf) = span;
        self.y.copy_from_slice(y0);
        let mut next_sample = 0usize;
        if let Some(&first_t) = requested_times.first()
            && first_t == t0
        {
            out_states[0].copy_from_slice(y0);
            next_sample = 1;
        }
        if t0 == tf {
            return Ok((0, 0, 0, next_sample, self.stats));
        }

        let tab = &ARK4_3_6L2SA_TABLEAU;
        let mut t = t0;
        let span_len = tf - t0;
        let h_max = adaptive.max_step.min(span_len);
        let h_min = adaptive.min_step.min(h_max);
        let mut h = adaptive.initial_step.min(span_len).clamp(h_min, h_max);
        let mut last_rejected_step = None;
        let mut attempts = 0usize;
        let mut accepted = 0usize;
        let mut rejected = 0usize;

        while t < tf && attempts < adaptive.max_attempts {
            let step_h = match represented_adaptive_end_step(t, h, tf, adaptive, last_rejected_step)
            {
                Ok(Some(step)) => step,
                Err(CoreError::InvalidInput(_)) if attempts > 0 => break,
                Ok(None) => break,
                Err(error) => return Err(error),
            };
            let t_next = t + step_h;
            // A failed attempt must not retry the same represented interval.
            last_rejected_step = Some(step_h);
            attempts += 1;
            let shift = step_h * tab.gamma;

            // Pass 0: standard ARK4(3)6L[2]SA preparing (I - h * gamma * L) ONCE
            self.u_stage[0].copy_from_slice(&self.y);
            let mut stage_ok = true;
            let mut fail_kind = StepFailureKind::LocalError;
            if let Err(e) = linear.apply_l(t, &self.u_stage[0], &mut self.lu_stage[0], counters) {
                if !is_retryable_step_error(&e) {
                    return Err(e);
                }
                fail_kind = classify_retryable_error(&e);
                stage_ok = false;
            }
            if stage_ok
                && let Err(e) = eval_nonlinear_checked(
                    problem,
                    t,
                    &self.u_stage[0],
                    &mut self.nu_stage[0],
                    counters,
                )
            {
                if !is_retryable_step_error(&e) {
                    return Err(e);
                }
                fail_kind = classify_retryable_error(&e);
                stage_ok = false;
            }
            if stage_ok && let Err(e) = linear.prepare_shifted(t, shift, counters) {
                if !is_retryable_step_error(&e) {
                    return Err(e);
                }
                fail_kind = classify_retryable_error(&e);
                stage_ok = false;
            }
            if stage_ok {
                for i in 1..6 {
                    for k in 0..n {
                        let mut acc = self.y[k];
                        for j in 0..i {
                            acc += step_h
                                * (tab.a_imp[i][j] * self.lu_stage[j][k]
                                    + tab.a_exp[i][j] * self.nu_stage[j][k]);
                        }
                        if !acc.is_finite() {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                        self.rhs[k] = acc;
                    }
                    if !stage_ok {
                        break;
                    }
                    if let Err(e) =
                        linear.solve_shifted_into(&self.rhs, &mut self.u_stage[i], 0.0, counters)
                    {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                        break;
                    }
                    let ti = t + tab.c[i] * step_h;
                    if let Err(e) =
                        linear.apply_l(ti, &self.u_stage[i], &mut self.lu_stage[i], counters)
                    {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                        break;
                    }
                    if let Err(e) = eval_nonlinear_checked(
                        problem,
                        ti,
                        &self.u_stage[i],
                        &mut self.nu_stage[i],
                        counters,
                    ) {
                        if !is_retryable_step_error(&e) {
                            return Err(e);
                        }
                        fail_kind = classify_retryable_error(&e);
                        stage_ok = false;
                        break;
                    }
                }
            }

            let mut pass1_ran = false;
            let mut step_z_norm = 0.0_f64;
            let mut step_bound = 0.0_f64;

            let err_norm = if !stage_ok {
                f64::INFINITY
            } else if config.chart == CausalChartMode::Identity {
                for k in 0..n {
                    let mut sum_b = 0.0;
                    let mut sum_err = 0.0;
                    for i in 0..6 {
                        let f_i = self.lu_stage[i][k] + self.nu_stage[i][k];
                        sum_b += tab.b[i] * f_i;
                        sum_err += (tab.b[i] - tab.b_hat[i]) * f_i;
                    }
                    self.y_next[k] = self.y[k] + step_h * sum_b;
                    self.y_err[k] = step_h * sum_err;
                }
                match wrms_error(
                    &self.y,
                    &self.y_next,
                    &self.y_err,
                    adaptive.rtol,
                    adaptive.atol,
                ) {
                    Ok(v) => v,
                    Err(_) => {
                        stage_ok = false;
                        fail_kind = StepFailureKind::NonFinite;
                        f64::INFINITY
                    }
                }
            } else {
                // Pass 1 (CC-11): degree-3 stage-Lagrange chart + residual-implicit ARK43 (reusing cached factor!)
                pass1_ran = true;
                self.stats.retrospective_passes = self.stats.retrospective_passes.saturating_add(1);
                for k in 0..n {
                    let mut sum_b = 0.0;
                    for i in 0..6 {
                        sum_b += tab.b[i] * (self.lu_stage[i][k] + self.nu_stage[i][k]);
                    }
                    let y0k = self.y[k] + step_h * sum_b;
                    if !y0k.is_finite() {
                        stage_ok = false;
                        fail_kind = StepFailureKind::NonFinite;
                        break;
                    }
                    self.yn0[k] = y0k;
                }
                if stage_ok && !self.build_stage_lagrange_chart() {
                    stage_ok = false;
                    fail_kind = StepFailureKind::NonFinite;
                }

                // Evaluate known chart source r_imp[i] = L c_n(c_i) + N(t_i, c_n(c_i)) - c_n'(c_i)
                // For i == 0: c_n(0) == y, so L c_n(0) == lu_stage[0], N(t, c_n(0)) == nu_stage[0]!
                if stage_ok {
                    self.n_cn[0].copy_from_slice(&self.nu_stage[0]);
                    for k in 0..n {
                        let r0 = self.lu_stage[0][k] + self.nu_stage[0][k] - self.c1[k] / step_h;
                        if !r0.is_finite() {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                        self.r_imp[0][k] = r0;
                    }
                }
                if stage_ok {
                    for i in 1..6 {
                        let th = tab.c[i];
                        let ti = t + th * step_h;
                        for k in 0..n {
                            let cnv = self.c0[k]
                                + th * (self.c1[k] + th * (self.c2[k] + th * self.c3[k]));
                            if !cnv.is_finite() {
                                stage_ok = false;
                                fail_kind = StepFailureKind::NonFinite;
                                break;
                            }
                            self.cn_tmp[k] = cnv;
                        }
                        if !stage_ok {
                            break;
                        }
                        if let Err(e) =
                            linear.apply_l(ti, &self.cn_tmp, &mut self.lcn_tmp, counters)
                        {
                            if !is_retryable_step_error(&e) {
                                return Err(e);
                            }
                            fail_kind = classify_retryable_error(&e);
                            stage_ok = false;
                            break;
                        }
                        if let Err(e) = eval_nonlinear_checked(
                            problem,
                            ti,
                            &self.cn_tmp,
                            &mut self.n_cn[i],
                            counters,
                        ) {
                            if !is_retryable_step_error(&e) {
                                return Err(e);
                            }
                            fail_kind = classify_retryable_error(&e);
                            stage_ok = false;
                            break;
                        }
                        for k in 0..n {
                            let cnp = (self.c1[k]
                                + th * (2.0 * self.c2[k] + 3.0 * th * self.c3[k]))
                                / step_h;
                            let rik = self.lcn_tmp[k] + self.n_cn[i][k] - cnp;
                            if !rik.is_finite() {
                                stage_ok = false;
                                fail_kind = StepFailureKind::NonFinite;
                                break;
                            }
                            self.r_imp[i][k] = rik;
                        }
                        if !stage_ok {
                            break;
                        }
                    }
                }

                if stage_ok {
                    self.z_stage[0].fill(0.0);
                    self.gz_stage[0].copy_from_slice(&self.r_imp[0]);
                    self.fz_stage[0].fill(0.0);
                    for i in 1..6 {
                        for k in 0..n {
                            let mut acc = shift * self.r_imp[i][k];
                            for j in 0..i {
                                acc += step_h
                                    * (tab.a_imp[i][j] * self.gz_stage[j][k]
                                        + tab.a_exp[i][j] * self.fz_stage[j][k]);
                            }
                            if !acc.is_finite() {
                                stage_ok = false;
                                fail_kind = StepFailureKind::NonFinite;
                                break;
                            }
                            self.rhs[k] = acc;
                        }
                        if !stage_ok {
                            break;
                        }
                        if let Err(e) = linear.solve_shifted_into(
                            &self.rhs,
                            &mut self.z_stage[i],
                            0.0,
                            counters,
                        ) {
                            if !is_retryable_step_error(&e) {
                                return Err(e);
                            }
                            fail_kind = classify_retryable_error(&e);
                            stage_ok = false;
                            break;
                        }
                        let th = tab.c[i];
                        let ti = t + th * step_h;
                        if let Err(e) =
                            linear.apply_l(ti, &self.z_stage[i], &mut self.lcn_tmp, counters)
                        {
                            if !is_retryable_step_error(&e) {
                                return Err(e);
                            }
                            fail_kind = classify_retryable_error(&e);
                            stage_ok = false;
                            break;
                        }
                        for k in 0..n {
                            let gzk = self.lcn_tmp[k] + self.r_imp[i][k];
                            let cn_val = self.c0[k]
                                + th * (self.c1[k] + th * (self.c2[k] + th * self.c3[k]));
                            let y_stage = cn_val + self.z_stage[i][k];
                            if !gzk.is_finite() || !y_stage.is_finite() {
                                stage_ok = false;
                                fail_kind = StepFailureKind::NonFinite;
                                break;
                            }
                            self.gz_stage[i][k] = gzk;
                            self.cn_tmp[k] = y_stage;
                        }
                        if !stage_ok {
                            break;
                        }
                        if let Err(e) = eval_nonlinear_checked(
                            problem,
                            ti,
                            &self.cn_tmp,
                            &mut self.fz_stage[i],
                            counters,
                        ) {
                            if !is_retryable_step_error(&e) {
                                return Err(e);
                            }
                            fail_kind = classify_retryable_error(&e);
                            stage_ok = false;
                            break;
                        }
                        for k in 0..n {
                            let fzk = self.fz_stage[i][k] - self.n_cn[i][k];
                            if !fzk.is_finite() {
                                stage_ok = false;
                                fail_kind = StepFailureKind::NonFinite;
                                break;
                            }
                            self.fz_stage[i][k] = fzk;
                        }
                        if !stage_ok {
                            break;
                        }
                    }
                }

                if stage_ok {
                    for k in 0..n {
                        let mut sum_b = 0.0;
                        let mut sum_err = 0.0;
                        for i in 0..6 {
                            let f_i = self.gz_stage[i][k] + self.fz_stage[i][k];
                            sum_b += tab.b[i] * f_i;
                            sum_err += (tab.b[i] - tab.b_hat[i]) * f_i;
                        }
                        let zn1 = step_h * sum_b;
                        let cn1 = self.c0[k] + self.c1[k] + self.c2[k] + self.c3[k];
                        let y_phys = cn1 + zn1;
                        self.y_next[k] = y_phys;
                        self.y_err[k] = step_h * sum_err;
                        step_z_norm = step_z_norm.max(zn1.abs());
                        if let Ok(bnd) = Self::outward_horner_reconstruction_bound(
                            self.c0[k], self.c1[k], self.c2[k], self.c3[k], 1.0, 0.0, 0.0, 0.0,
                            true, zn1, y_phys,
                        ) {
                            step_bound = step_bound.max(bnd);
                        } else {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                    }
                }

                if stage_ok {
                    match wrms_error(
                        &self.y,
                        &self.y_next,
                        &self.y_err,
                        adaptive.rtol,
                        adaptive.atol,
                    ) {
                        Ok(v) => v,
                        Err(_) => {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            f64::INFINITY
                        }
                    }
                } else {
                    f64::INFINITY
                }
            };

            // Stage dense samples and outward Horner bounds atomically before committing step
            let mut staged_next_sample = next_sample;
            if stage_ok && err_norm <= 1.0 {
                let has_interior = requested_times
                    .get(next_sample)
                    .is_some_and(|&req| req < t_next);
                if has_interior {
                    for k in 0..n {
                        let mut c1 = 0.0;
                        let mut c2 = 0.0;
                        let mut c3 = 0.0;
                        for i in 0..6 {
                            let f_i = if config.chart == CausalChartMode::Identity {
                                self.lu_stage[i][k] + self.nu_stage[i][k]
                            } else {
                                self.gz_stage[i][k] + self.fz_stage[i][k]
                            };
                            c1 += tab.dense_d1[i] * f_i;
                            c2 += tab.dense_d2[i] * f_i;
                            c3 += tab.dense_d3[i] * f_i;
                        }
                        let d1k = step_h * c1;
                        let d2k = step_h * c2;
                        let d3k = step_h * c3;
                        if !d1k.is_finite() || !d2k.is_finite() || !d3k.is_finite() {
                            stage_ok = false;
                            fail_kind = StepFailureKind::NonFinite;
                            break;
                        }
                        self.d1[k] = d1k;
                        self.d2[k] = d2k;
                        self.d3[k] = d3k;
                    }
                }
                if stage_ok {
                    while let Some(&req) = requested_times.get(staged_next_sample) {
                        if req > t_next {
                            break;
                        }
                        if req == t_next {
                            out_states[staged_next_sample].copy_from_slice(&self.y_next);
                        } else {
                            let th = (req - t) / step_h;
                            let dst = &mut out_states[staged_next_sample];
                            if config.chart == CausalChartMode::Identity {
                                for (k, d) in dst.iter_mut().enumerate().take(n) {
                                    let v = self.y[k]
                                        + th * (self.d1[k] + th * (self.d2[k] + th * self.d3[k]));
                                    if !v.is_finite() {
                                        stage_ok = false;
                                        fail_kind = StepFailureKind::NonFinite;
                                        break;
                                    }
                                    *d = v;
                                }
                            } else {
                                for (k, d) in dst.iter_mut().enumerate().take(n) {
                                    let cn_v = self.c0[k]
                                        + th * (self.c1[k] + th * (self.c2[k] + th * self.c3[k]));
                                    let z_v =
                                        th * (self.d1[k] + th * (self.d2[k] + th * self.d3[k]));
                                    let y_v = cn_v + z_v;
                                    if !y_v.is_finite() {
                                        stage_ok = false;
                                        fail_kind = StepFailureKind::NonFinite;
                                        break;
                                    }
                                    match Self::outward_horner_reconstruction_bound(
                                        self.c0[k], self.c1[k], self.c2[k], self.c3[k], th,
                                        self.d1[k], self.d2[k], self.d3[k], false, 0.0, y_v,
                                    ) {
                                        Ok(bnd) => {
                                            step_bound = step_bound.max(bnd);
                                            *d = y_v;
                                        }
                                        Err(_) => {
                                            stage_ok = false;
                                            fail_kind = StepFailureKind::NonFinite;
                                            break;
                                        }
                                    }
                                }
                            }
                            if !stage_ok {
                                break;
                            }
                        }
                        staged_next_sample += 1;
                    }
                }
            }

            if stage_ok && err_norm <= 1.0 {
                next_sample = staged_next_sample;
                if config.chart == CausalChartMode::Retrospective {
                    self.stats.max_chart_correction_norm =
                        self.stats.max_chart_correction_norm.max(step_z_norm);
                    self.stats.max_physical_reconstruction_roundoff_bound = self
                        .stats
                        .max_physical_reconstruction_roundoff_bound
                        .max(step_bound);
                }
                self.y.copy_from_slice(&self.y_next);
                t = t_next;
                last_rejected_step = None;
                accepted += 1;
                counters.accepted_steps = counters.accepted_steps.saturating_add(1);
                if t >= tf {
                    break;
                }
                h = propose_next_step(step_h, err_norm, true, adaptive, h_min, h_max);
            } else {
                rejected += 1;
                counters.rejected_steps = counters.rejected_steps.saturating_add(1);
                record_step_failure(counters, fail_kind);
                if pass1_ran {
                    self.stats.chart_rollbacks = self.stats.chart_rollbacks.saturating_add(1);
                }
                if step_h <= h_min {
                    break;
                }
                h = if stage_ok {
                    propose_next_step(step_h, err_norm, false, adaptive, h_min, h_max)
                } else {
                    (0.5 * step_h).max(h_min)
                };
            }
        }
        Ok((accepted, rejected, attempts, next_sample, self.stats))
    }

    /// Adaptive `CAUSAL_CHART` integration sampled at [`OutputSchedule`] times.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_sampled_observed(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        config: &CausalChartConfig,
        schedule: &OutputSchedule,
    ) -> CoreResult<CausalChartResult> {
        schedule.validate_span(span.0, span.1)?;
        let req = schedule.times();
        let mut out_states: Vec<Vec<f64>> =
            (0..req.len()).map(|_| vec![0.0; self.dimension]).collect();
        let mut counters = WorkCounters::default();
        let (accepted, rejected, attempts, emitted, stats) = self.integrate_into_preallocated(
            problem,
            linear,
            span,
            y0,
            adaptive,
            config,
            req,
            &mut out_states,
            &mut counters,
        )?;
        let success = emitted == req.len();
        out_states.truncate(emitted);
        let out_t = req[..emitted].to_vec();
        let driver = match config.chart {
            CausalChartMode::Identity => EVO_W4_CC_SEED_DRIVER_ID,
            CausalChartMode::Retrospective => EVO_W4_CC_11_DRIVER_ID,
        };
        Ok(CausalChartResult {
            observed: ObservedIntegrationResult {
                t: out_t,
                y: out_states,
                success,
                message: if success {
                    "ok".into()
                } else {
                    "step limit or minimum step reached".into()
                },
                counters,
                internal_steps: accepted,
                output_clipped_steps: 0,
            },
            attempts,
            accepted_steps: accepted,
            rejected_steps: rejected,
            driver,
            stats,
        })
    }
}

// ============================================================================
// 4. Multi-Geometry Spatial-vs-Temporal Separation Audit (Cartesian 1D/2D/3D + Sphere 2D)
// ============================================================================

/// Measured multi-geometry spatial-vs-temporal separation report across Cartesian 1D/2D/3D and Sphere 2D.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpatialTemporalSeparationReport {
    /// Observed Cartesian 1D periodic spatial convergence order (`~2.0`).
    pub cartesian_1d_periodic_spatial_order: f64,
    /// Observed Cartesian 1D NeumannZero spatial convergence order (`~2.0`).
    pub cartesian_1d_neumann_spatial_order: f64,
    /// Observed Cartesian 1D DirichletZero spatial convergence order (`~2.0`).
    pub cartesian_1d_dirichlet_spatial_order: f64,
    /// Observed Cartesian 2D periodic spatial convergence order (`~2.0`).
    pub cartesian_2d_spatial_order: f64,
    /// Observed Cartesian 3D periodic spatial convergence order (`~2.0`).
    pub cartesian_3d_spatial_order: f64,
    /// Observed fixed-grid temporal convergence order on 1D Cartesian (`~4.0`).
    pub cartesian_1d_fixed_grid_temporal_order: f64,
    /// Observed `SphereLaplacian` nonzonal `Y_1^1` polar cap ring order (`~1.0`).
    pub sphere_y11_pole_ring_order: f64,
    /// Observed `SphereLaplacian` nonzonal `Y_1^1` interior band order (`~2.0`).
    pub sphere_y11_interior_band_order: f64,
    /// Maximum discrete mass conservation drift across conservative 1D Periodic, 1D NeumannZero, and Sphere 2D.
    pub max_conservation_drift: f64,
}

fn csc_of_mol(op: &dyn MolOperator) -> CoreResult<SparseLinearPart> {
    let pat = op.structure().pattern();
    let n = pat.dimension();
    let u = vec![0.0; n];
    let mut vals = vec![0.0; pat.nnz()];
    op.jacobian_values_into(0.0, &u, &mut vals)?;
    SparseLinearPart::new(n, n, pat.col_ptr().to_vec(), pat.row_idx().to_vec(), vals)
}

fn cartesian_1d_spatial_order(bc: Boundary) -> CoreResult<(f64, f64)> {
    let mut errs = [0.0_f64; 2];
    let mut max_drift = 0.0_f64;
    for (idx, &n) in [16usize, 32usize].iter().enumerate() {
        let grid = CartesianGrid::new(&[n], &[1.0], &[bc])?;
        let lap = CartesianLaplacian::new(grid.clone(), &[1.0])?;
        let mut u = vec![0.0; n];
        let mut lu = vec![0.0; n];
        let exact_lam = match bc {
            Boundary::Periodic => -(TAU * TAU),
            Boundary::NeumannZero | Boundary::DirichletZero => -(PI * PI),
        };
        for (i, ui) in u.iter_mut().enumerate() {
            let x = grid.centre(i)[0];
            *ui = match bc {
                Boundary::Periodic => (TAU * x).cos(),
                Boundary::NeumannZero => (PI * x).cos(),
                Boundary::DirichletZero => (PI * x).sin(),
            };
        }
        lap.apply_into(0.0, &u, &mut lu)?;
        let u_max = u.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let err = (0..n)
            .map(|i| (lu[i] - exact_lam * u[i]).abs())
            .fold(0.0_f64, f64::max)
            / u_max;
        errs[idx] = err;
        if bc != Boundary::DirichletZero {
            let w = lap.structure().weights();
            let sum_w: f64 = w.iter().zip(&lu).map(|(wi, li)| wi * li).sum();
            max_drift = max_drift.max(sum_w.abs());
        }
    }
    Ok(((errs[0] / errs[1]).log2(), max_drift))
}

fn cartesian_nd_periodic_spatial_order(dim: usize) -> CoreResult<f64> {
    let mut errs = [0.0_f64; 2];
    let ns = if dim == 3 {
        [8usize, 16usize]
    } else {
        [16usize, 32usize]
    };
    let exact_lam = -(dim as f64) * TAU * TAU;
    for (idx, &n) in ns.iter().enumerate() {
        let lap = if dim == 2 {
            CartesianLaplacian::rectangle(
                [n, n],
                [1.0, 1.0],
                [1.0, 1.0],
                [Boundary::Periodic, Boundary::Periodic],
            )?
        } else {
            CartesianLaplacian::cuboid(
                [n, n, n],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [Boundary::Periodic, Boundary::Periodic, Boundary::Periodic],
            )?
        };
        let grid = lap.grid();
        let total = grid.count();
        let mut u = vec![0.0; total];
        let mut lu = vec![0.0; total];
        for (cell, ui) in u.iter_mut().enumerate() {
            let c = grid.centre(cell);
            let mut val = (TAU * c[0]).cos() * (TAU * c[1]).cos();
            if dim == 3 {
                val *= (TAU * c[2]).cos();
            }
            *ui = val;
        }
        lap.apply_into(0.0, &u, &mut lu)?;
        let u_max = u.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        errs[idx] = (0..total)
            .map(|i| (lu[i] - exact_lam * u[i]).abs())
            .fold(0.0_f64, f64::max)
            / u_max;
    }
    Ok((errs[0] / errs[1]).log2())
}

/// Run the multi-geometry spatial-vs-temporal separation and conservation verification audit.
pub fn verify_spatial_temporal_separation() -> CoreResult<SpatialTemporalSeparationReport> {
    let (ord_1d_per, drift_per) = cartesian_1d_spatial_order(Boundary::Periodic)?;
    let (ord_1d_neu, drift_neu) = cartesian_1d_spatial_order(Boundary::NeumannZero)?;
    let (ord_1d_dir, _) = cartesian_1d_spatial_order(Boundary::DirichletZero)?;
    let ord_2d = cartesian_nd_periodic_spatial_order(2)?;
    let ord_3d = cartesian_nd_periodic_spatial_order(3)?;

    // Fixed-grid temporal convergence on 1D periodic Cartesian (n=16, exact semi-discrete mode)
    let n1 = 16usize;
    let diff = 0.05;
    let lap1 = CartesianLaplacian::line(n1, 1.0, diff, Boundary::Periodic)?;
    let lp1 = csc_of_mol(&lap1)?;
    let grid1 = lap1.grid().clone();
    let lam_disc = -4.0 * diff * (n1 * n1) as f64 * (PI / n1 as f64).sin().powi(2);
    let y0: Vec<f64> = (0..n1).map(|i| (TAU * grid1.centre(i)[0]).cos()).collect();
    let tf = 0.2;
    let exact_end: Vec<f64> = y0.iter().map(|&v| v * (lam_disc * tf).exp()).collect();
    let zero_nl = ImexSplitProblem::new(
        "pure-heat-1d",
        n1,
        true,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
    )?;
    let sched = OutputSchedule::new(vec![0.0, tf])?;
    let mut t_errs = [0.0_f64; 2];
    for (idx, &m) in [16usize, 32usize].iter().enumerate() {
        let h = tf / m as f64;
        let adaptive = AdaptiveStepConfig {
            rtol: 1.0,
            atol: 1.0,
            initial_step: h,
            min_step: h,
            max_step: h,
            max_attempts: 512,
            ..Default::default()
        };
        let mut lin = SourceSpatial1dLinear::from_checked_1d_csc(&lp1)?;
        let mut ws = SourceSpatial1dWorkspace::new(n1)?;
        let res = ws.integrate_sampled_observed(
            &zero_nl,
            &mut lin,
            (0.0, tf),
            &y0,
            &adaptive,
            &SourceSpatialConfig::candidate_03_1d_affine_phi(),
            &sched,
        )?;
        let yf = res.observed.y.last().ok_or_else(|| {
            CoreError::InvalidInput("missing final state in temporal separation check".into())
        })?;
        t_errs[idx] = yf
            .iter()
            .zip(&exact_end)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
    }
    let ord_temporal_1d = (t_errs[0] / t_errs[1]).log2();

    // Sphere 2D nonzonal Y_1^1 = sin(theta) cos(phi): pole rings 1st order vs interior band 2nd order + area conservation
    let mut pole_errs = [0.0_f64; 2];
    let mut int_errs = [0.0_f64; 2];
    let mut sphere_drift = 0.0_f64;
    for (idx, &(nt, np)) in [(16usize, 32usize), (32usize, 64usize)].iter().enumerate() {
        let sgrid = SphereGrid::new(nt, np, 1.0)?;
        let slap = SphereLaplacian::new(sgrid.clone(), 1.0)?;
        let total = sgrid.count();
        let mut u = vec![0.0; total];
        let mut lu = vec![0.0; total];
        for (cell, ui) in u.iter_mut().enumerate() {
            let (theta, phi) = sgrid.centre(cell);
            *ui = theta.sin() * phi.cos();
        }
        slap.apply_into(0.0, &u, &mut lu)?;
        let weights = slap.structure().weights();
        let weighted_sum: f64 = weights.iter().zip(&lu).map(|(w, v)| w * v).sum();
        sphere_drift = sphere_drift.max(weighted_sum.abs());
        let mut p_max = 0.0_f64;
        let mut i_max = 0.0_f64;
        for cell in 0..total {
            let ring = cell / np;
            let (theta, _) = sgrid.centre(cell);
            let e = (lu[cell] - (-2.0 * u[cell])).abs();
            if ring == 0 || ring + 1 == nt {
                p_max = p_max.max(e);
            } else if (PI / 6.0..=5.0 * PI / 6.0).contains(&theta) {
                i_max = i_max.max(e);
            }
        }
        pole_errs[idx] = p_max;
        int_errs[idx] = i_max;
    }

    Ok(SpatialTemporalSeparationReport {
        cartesian_1d_periodic_spatial_order: ord_1d_per,
        cartesian_1d_neumann_spatial_order: ord_1d_neu,
        cartesian_1d_dirichlet_spatial_order: ord_1d_dir,
        cartesian_2d_spatial_order: ord_2d,
        cartesian_3d_spatial_order: ord_3d,
        cartesian_1d_fixed_grid_temporal_order: ord_temporal_1d,
        sphere_y11_pole_ring_order: (pole_errs[0] / pole_errs[1]).log2(),
        sphere_y11_interior_band_order: (int_errs[0] / int_errs[1]).log2(),
        max_conservation_drift: drift_per.max(drift_neu).max(sphere_drift),
    })
}
