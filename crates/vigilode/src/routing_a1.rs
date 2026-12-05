//! Opt-in research routing and cost-abstention policy for Track A1.
//!
//! This module provides pre-solve structural feature extraction, an optional
//! single-stage separability probe ([`A1ProbeMode::OneReusableStage`]),
//! phase-calibrated cost intervals ([`A1CostModel`]), and a strict
//! interval-dominance abstention rule ([`A1CostModel::decide`]).
//!
//! Nothing here alters the default routing of [`crate::Rodas5p::solve`],
//! [`crate::VigilODE::solve`], or [`crate::MethodRegistry`].

use std::time::Instant;

use rodas5p_core::{SparseLuPath, SparseSymbolicReport, rodas5p_coefficients, safe_l2};
use rodas5p_integrators::stage_clients::{
    SparseLuStageClient, assembly::SparsityPattern as ClientPattern,
};
use serde::Serialize;

use crate::coloring::{SparsityPattern, column_coloring};
use crate::spatial::SeparablePreconditioner;
use crate::{CallbackError, SolveError};

/// Declared problem geometry for A1 structural feature extraction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum A1Geometry {
    /// Cartesian grid with homogeneous Dirichlet boundary conditions.
    CartesianDirichlet {
        /// Cell counts along each spatial axis (`x`-fastest).
        shape: Vec<usize>,
    },
    /// Cartesian grid with periodic boundary conditions on every axis.
    CartesianPeriodic {
        /// Cell counts along each spatial axis (`x`-fastest).
        shape: Vec<usize>,
    },
    /// Latitude-longitude sphere surface grid.
    Sphere {
        /// Number of latitude rings.
        nt: usize,
        /// Number of longitude cells per ring.
        np: usize,
    },
    /// General unstructured sparse Jacobian pattern without special grid geometry.
    GeneralSparse,
    /// Matrix-free JVP problem without a declared sparsity pattern.
    MatrixFreeOnly,
}

/// Candidate execution arm considered by the A1 router.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum A1Arm {
    /// Protected baseline (`Rodas5p::solve`, banded when banded or Shipped matrix-free).
    Rc2Banded,
    /// Sparse direct LU stage client with CPR-coloured JVP assembly.
    SparseLu,
    /// Matrix-free GMRES with `ColumnTestedDoubling` (`P2`).
    P2,
    /// Preconditioned matrix-free GMRES with `ReuseConfirmed` residual accounting.
    PcReuse,
    /// Preconditioned matrix-free driver with one defect correction (`s04_dc1`).
    S04Dc1,
    /// Structure-exact separable Fourier stage solver.
    SeparableDirect,
    /// Explicit abstention marker (resolves to the baseline arm).
    Abstain,
}

impl A1Arm {
    /// Canonical snake_case identifier for CLI and JSON receipts.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rc2Banded => "rc2_banded",
            Self::SparseLu => "sparse_lu",
            Self::P2 => "p2",
            Self::PcReuse => "pc_reuse",
            Self::S04Dc1 => "s04_dc1",
            Self::SeparableDirect => "separable_direct",
            Self::Abstain => "abstain",
        }
    }
}

/// How fill-in and sparse LU cost features are obtained.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum A1FillFeature {
    /// Planar/geometric separator width and algebraic proxies only (no symbolic LU).
    Separator,
    /// Runs `SparseLuStageClient::with_path(..., FlopThreshold)` and reads `SparseSymbolicReport`.
    ActualSymbolic,
}

/// Runtime probe configuration for measuring separability defect before choosing an arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum A1ProbeMode {
    /// No runtime RHS/PC/JVP probe is executed.
    None,
    /// Executes one reusable stage probe `(1 RHS, 1 PC apply, 1 JVP)` when `norm(b0) > 0`.
    OneReusableStage,
}

/// Policy variant for A1 arm selection.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum A1PolicyKind {
    /// Simple structural heuristic baseline without cost-interval abstention.
    SimpleStructural,
    /// Calibrated cost-interval policy with abstention margin `margin`.
    CostAbstention {
        /// Fill feature extraction mode.
        fill_feature: A1FillFeature,
        /// Separability probe mode.
        probe: A1ProbeMode,
        /// Required relative upper-bound improvement over baseline lower bound (`0.0 <= margin < 1.0`).
        margin: f64,
    },
}

/// Problem declaration handed to A1 pre-solve validation, feature extraction, and routing.
#[derive(Clone, Debug)]
pub struct A1Declaration<'a> {
    /// State-space dimension `n`.
    pub dimension: usize,
    /// True when the mass matrix is the identity (`M = I`).
    pub identity_mass: bool,
    /// True when only endpoint output is requested (`dense_output == false`).
    pub endpoint_only: bool,
    /// True when `atol` is scalar (`Atol::Scalar`).
    pub scalar_atol: bool,
    /// Grid or sparsity geometry.
    pub geometry: A1Geometry,
    /// Optional declared Jacobian sparsity pattern.
    pub pattern: Option<&'a SparsityPattern>,
    /// True when an exact linear JVP callback is provided.
    pub has_jvp: bool,
    /// True when a separable preconditioner matching the problem is provided.
    pub has_separable_pc: bool,
    /// True when a structure-exact separable direct client is provided.
    pub has_separable_direct: bool,
    /// Optional declared diffusion contrast `K >= 1.0`.
    pub declared_contrast: Option<f64>,
    /// Optional declared reaction strength `q_scale >= 0.0`.
    pub declared_q_scale: Option<f64>,
    /// Representative positive step size `h_rep` used for probing and attempt scaling.
    pub representative_h: f64,
    /// Positive integration span length `|t1 - t0|`.
    pub t_span_len: f64,
}

/// Borrowed right-hand side callback accepted by the optional A1 probe.
pub type A1ProbeRhs<'a> = dyn Fn(f64, &[f64], &mut [f64]) -> Result<(), CallbackError> + 'a;
/// Borrowed Jacobian-vector callback accepted by the optional A1 probe.
pub type A1ProbeJvp<'a> = dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> Result<(), CallbackError> + 'a;

/// Optional callbacks and initial state used when [`A1ProbeMode::OneReusableStage`] runs.
pub struct A1ProbeInput<'a> {
    /// Initial time `t0`.
    pub t0: f64,
    /// Initial state `y0` of length `dimension`.
    pub y0: &'a [f64],
    /// Right-hand side callback `f(t, y, out)`.
    pub rhs: &'a A1ProbeRhs<'a>,
    /// Optional JVP callback `J(t, y) v`.
    pub jvp: Option<&'a A1ProbeJvp<'a>>,
    /// Optional separable preconditioner matching the problem dimension.
    pub pc: Option<&'a SeparablePreconditioner>,
}

/// Extracted structural, symbolic, and separability-probe features for A1 routing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct A1StructuralFeatures {
    /// State-space dimension `n`.
    pub dimension: usize,
    /// Declared structural nonzeros (`0` when no pattern is supplied).
    pub nnz: usize,
    /// Lower bandwidth of the sparsity pattern.
    pub lower_bandwidth: usize,
    /// Upper bandwidth of the sparsity pattern.
    pub upper_bandwidth: usize,
    /// True when `pattern.is_banded()` holds.
    pub is_banded: bool,
    /// Curtis-Powell-Reid greedy column colour count (`0` when no pattern is supplied).
    pub cpr_colours: usize,
    /// Banded LU work proxy `n * bw_lo * (bw_lo + bw_hi + 1)`.
    pub banded_lu_work_proxy: u64,
    /// Geometric or bandwidth-derived separator width.
    pub separator_width: usize,
    /// Separator storage proxy `n * separator_width`.
    pub separator_storage_proxy: u64,
    /// Separator LU flops proxy `n * separator_width^2`.
    pub separator_lu_flops_proxy: u64,
    /// Symbolic sparse LU report when [`A1FillFeature::ActualSymbolic`] is used with a pattern.
    pub symbolic_report: Option<SparseSymbolicReport>,
    /// Wall-clock nanoseconds spent in symbolic LU construction (`None` when not executed).
    pub symbolic_setup_ns: Option<u64>,
    /// True when the single-stage probe ran.
    pub probe_executed: bool,
    /// True when `||h_rep * gamma * f(t0, y0)||_2 == 0.0`.
    pub probe_zero_rhs: bool,
    /// Relative stage residual defect `||r0||_2 / ||b0||_2` (`None` when unprobed or zero RHS).
    pub probe_rho_sep: Option<f64>,
    /// Probe RHS wall time in nanoseconds.
    pub probe_rhs_ns: Option<u64>,
    /// Probe preconditioner prepare+apply wall time in nanoseconds.
    pub probe_pc_ns: Option<u64>,
    /// Probe JVP wall time in nanoseconds.
    pub probe_jvp_ns: Option<u64>,
    /// Total wall time spent in the probe in nanoseconds.
    pub probe_total_ns: u64,
    /// Number of RHS calls charged by the probe.
    pub probe_rhs_calls: u64,
    /// Number of JVP calls charged by the probe.
    pub probe_jvp_calls: u64,
    /// Number of preconditioner applications charged by the probe.
    pub probe_pc_apps: u64,
}

/// Predicted cost interval `[low_us, high_us]` and legality status for one arm.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct A1CostInterval {
    /// Arm evaluated.
    pub arm: A1Arm,
    /// True if the arm satisfies all structural and option legality preconditions.
    pub legal: bool,
    /// Lower bound of predicted solve cost in microseconds (`INFINITY` when illegal).
    pub low_us: f64,
    /// Upper bound of predicted solve cost in microseconds (`INFINITY` when illegal).
    pub high_us: f64,
    /// Human-readable rationale for legality and cost interval.
    pub reason: String,
}

/// Output of the A1 router decision rule.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct A1Decision {
    /// Final selected execution arm (equal to `baseline_arm` when `abstained == true`).
    pub chosen_arm: A1Arm,
    /// Baseline arm for this declaration.
    pub baseline_arm: A1Arm,
    /// True when no non-baseline arm strictly beat the baseline by `margin`.
    pub abstained: bool,
    /// Evaluated cost intervals across candidate arms.
    pub intervals: Vec<A1CostInterval>,
    /// Abstention margin used (`0.0` for [`A1PolicyKind::SimpleStructural`]).
    pub margin_used: f64,
    /// One-time probe cost in microseconds charged against non-baseline switches.
    pub probe_cost_us: f64,
}

/// Phase-calibrated cost model for A1 routing.
///
/// Default parameters are calibrated against B0 training anatomy (`E2`, `E3`, `W2`, `R3`)
/// in the `measurement` profile on x86_64.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct A1CostModel {
    /// Microseconds per structural nonzero for one RHS evaluation.
    pub rhs_us_per_nnz: f64,
    /// Microseconds per structural nonzero for one JVP evaluation.
    pub jvp_us_per_nnz: f64,
    /// Microseconds per `n * ln(n)` for one separable preconditioner application.
    pub pc_us_per_n_log_n: f64,
    /// Microseconds per unknown for one Krylov vector step (Arnoldi + orthogonalization).
    pub krylov_vec_us_per_n: f64,
    /// Microseconds per banded LU work proxy unit (`n * bw_lo * (bw_lo + bw_hi + 1)`).
    pub banded_lu_us_per_proxy: f64,
    /// Fixed per-unknown banded solve/refactor overhead in microseconds.
    pub banded_us_per_n: f64,
    /// Microseconds per separator LU flops proxy unit (`n * sep_w^2`).
    pub sparse_lu_us_per_proxy: f64,
    /// Fixed per-unknown sparse solve overhead in microseconds.
    pub sparse_us_per_n: f64,
    /// Symbolic sparse LU setup microseconds per nonzero when not directly measured.
    pub sparse_sym_us_per_nnz: f64,
    /// Lower multiplier for `Rc2Banded` when `is_banded == false` (`MatrixFree Shipped` fallback).
    pub shipped_mf_low_mult: f64,
    /// Upper multiplier for `Rc2Banded` when `is_banded == false` (`MatrixFree Shipped` fallback).
    pub shipped_mf_high_mult: f64,
    /// Minimum nominal attempt count assumed for span-based scaling.
    pub min_nominal_attempts: f64,
    /// Maximum nominal attempt count assumed for span-based scaling.
    pub max_nominal_attempts: f64,
}

impl Default for A1CostModel {
    fn default() -> Self {
        Self {
            rhs_us_per_nnz: 0.0006,
            jvp_us_per_nnz: 0.00055,
            pc_us_per_n_log_n: 0.0032,
            krylov_vec_us_per_n: 0.010,
            banded_lu_us_per_proxy: 0.00032,
            banded_us_per_n: 0.45,
            sparse_lu_us_per_proxy: 0.00016,
            sparse_us_per_n: 0.55,
            sparse_sym_us_per_nnz: 0.15,
            shipped_mf_low_mult: 7.5,
            shipped_mf_high_mult: 12.5,
            min_nominal_attempts: 12.0,
            max_nominal_attempts: 60.0,
        }
    }
}

/// Validates an [`A1Declaration`] before any user callback is invoked.
pub fn validate_declaration(decl: &A1Declaration<'_>) -> Result<(), SolveError> {
    if decl.dimension == 0 {
        return Err(SolveError::InvalidInput(
            "A1 declaration requires dimension > 0".into(),
        ));
    }
    if !decl.identity_mass {
        return Err(SolveError::InvalidInput(
            "A1 routing scope requires identity_mass == true".into(),
        ));
    }
    if let Some(pat) = decl.pattern
        && pat.n() != decl.dimension
    {
        return Err(SolveError::InvalidInput(format!(
            "sparsity pattern dimension {} does not match declaration dimension {}",
            pat.n(),
            decl.dimension
        )));
    }
    if let Some(k) = decl.declared_contrast
        && (!k.is_finite() || k < 1.0)
    {
        return Err(SolveError::InvalidInput(format!(
            "declared_contrast must be finite and >= 1.0, got {k}"
        )));
    }
    if let Some(q) = decl.declared_q_scale
        && (!q.is_finite() || q < 0.0)
    {
        return Err(SolveError::InvalidInput(format!(
            "declared_q_scale must be finite and >= 0.0, got {q}"
        )));
    }
    if !decl.representative_h.is_finite() || decl.representative_h <= 0.0 {
        return Err(SolveError::InvalidInput(format!(
            "representative_h must be finite and > 0.0, got {}",
            decl.representative_h
        )));
    }
    if !decl.t_span_len.is_finite() || decl.t_span_len <= 0.0 {
        return Err(SolveError::InvalidInput(format!(
            "t_span_len must be finite and > 0.0, got {}",
            decl.t_span_len
        )));
    }
    match &decl.geometry {
        A1Geometry::CartesianDirichlet { shape } | A1Geometry::CartesianPeriodic { shape } => {
            if shape.is_empty()
                || shape.contains(&0)
                || shape.iter().try_fold(1usize, |acc, &m| acc.checked_mul(m))
                    != Some(decl.dimension)
            {
                return Err(SolveError::InvalidInput(format!(
                    "Cartesian shape {shape:?} does not multiply to dimension {}",
                    decl.dimension
                )));
            }
        }
        A1Geometry::Sphere { nt, np } => {
            if *nt == 0 || *np == 0 || nt.checked_mul(*np) != Some(decl.dimension) {
                return Err(SolveError::InvalidInput(format!(
                    "Sphere ({nt}, {np}) does not multiply to dimension {}",
                    decl.dimension
                )));
            }
        }
        A1Geometry::GeneralSparse | A1Geometry::MatrixFreeOnly => {}
    }
    Ok(())
}

fn min_cross_section(shape: &[usize], total: usize) -> usize {
    shape.iter().map(|&m| total / m).min().unwrap_or(1).max(1)
}

/// Extracts structural, symbolic, and optional single-stage probe features for A1 routing.
///
/// Validates declaration and probe input dimensions before invoking any user callback.
/// When `probe == A1ProbeMode::OneReusableStage` and `decl.has_separable_pc && !decl.has_jvp`
/// (or callbacks are absent), the probe is gracefully skipped without panicking.
pub fn extract_features(
    decl: &A1Declaration<'_>,
    fill_feature: A1FillFeature,
    probe: A1ProbeMode,
    probe_input: Option<A1ProbeInput<'_>>,
) -> Result<A1StructuralFeatures, SolveError> {
    validate_declaration(decl)?;
    if let Some(ref pi) = probe_input {
        if pi.y0.len() != decl.dimension {
            return Err(SolveError::InvalidInput(format!(
                "probe state length {} does not match declaration dimension {}",
                pi.y0.len(),
                decl.dimension
            )));
        }
        if let Some(pc) = pi.pc
            && pc.dimension() != decl.dimension
        {
            return Err(SolveError::InvalidInput(format!(
                "separable preconditioner dimension {} does not match declaration dimension {}",
                pc.dimension(),
                decl.dimension
            )));
        }
    }

    let n = decl.dimension;
    let (
        nnz,
        lower_bandwidth,
        upper_bandwidth,
        is_banded,
        cpr_colours,
        symbolic_report,
        symbolic_setup_ns,
    ) = if let Some(pat) = decl.pattern {
        let (bw_lo, bw_hi) = pat.bandwidth();
        let banded = pat.is_banded();
        match fill_feature {
            A1FillFeature::Separator => {
                let (_, colours) = column_coloring(pat);
                (pat.nnz(), bw_lo, bw_hi, banded, colours, None, None)
            }
            A1FillFeature::ActualSymbolic => {
                let sym_t0 = Instant::now();
                let rows: Vec<Vec<usize>> = (0..n).map(|i| pat.row(i).to_vec()).collect();
                let client_pat = ClientPattern::from_rows(n, &rows)
                    .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
                let client =
                    SparseLuStageClient::with_path(&client_pat, SparseLuPath::FlopThreshold)
                        .map_err(|e| SolveError::Driver(e.to_string()))?;
                let sym_ns = sym_t0.elapsed().as_nanos() as u64;
                let report = client.symbolic_report();
                let colours = client.colours();
                (
                    pat.nnz(),
                    bw_lo,
                    bw_hi,
                    banded,
                    colours,
                    Some(report),
                    Some(sym_ns),
                )
            }
        }
    } else {
        (0, 0, 0, false, 0, None, None)
    };

    let separator_width = match &decl.geometry {
        A1Geometry::CartesianDirichlet { shape } => min_cross_section(shape, n),
        A1Geometry::CartesianPeriodic { shape } => 2 * min_cross_section(shape, n),
        A1Geometry::Sphere { nt, np } => (*np).min(2 * (*nt)),
        A1Geometry::GeneralSparse => lower_bandwidth.max(upper_bandwidth).max(1),
        A1Geometry::MatrixFreeOnly => 0,
    };

    let banded_lu_work_proxy = (n as u64)
        .saturating_mul(lower_bandwidth as u64)
        .saturating_mul((lower_bandwidth + upper_bandwidth + 1) as u64);
    let separator_storage_proxy = (n as u64).saturating_mul(separator_width as u64);
    let separator_lu_flops_proxy = separator_storage_proxy.saturating_mul(separator_width as u64);

    let mut feat = A1StructuralFeatures {
        dimension: n,
        nnz,
        lower_bandwidth,
        upper_bandwidth,
        is_banded,
        cpr_colours,
        banded_lu_work_proxy,
        separator_width,
        separator_storage_proxy,
        separator_lu_flops_proxy,
        symbolic_report,
        symbolic_setup_ns,
        probe_executed: false,
        probe_zero_rhs: false,
        probe_rho_sep: None,
        probe_rhs_ns: None,
        probe_pc_ns: None,
        probe_jvp_ns: None,
        probe_total_ns: 0,
        probe_rhs_calls: 0,
        probe_jvp_calls: 0,
        probe_pc_apps: 0,
    };

    let can_probe = probe == A1ProbeMode::OneReusableStage
        && decl.has_separable_pc
        && decl.has_jvp
        && probe_input
            .as_ref()
            .is_some_and(|pi| pi.jvp.is_some() && pi.pc.is_some());

    if can_probe {
        let pi = probe_input.expect("checked Some");
        let jvp = pi.jvp.expect("checked Some");
        let pc = pi.pc.expect("checked Some");
        let gamma = rodas5p_coefficients().map(|c| c.gamma).unwrap_or(0.25);
        let h_gamma = decl.representative_h * gamma;
        let shift = 1.0 / h_gamma;
        if !h_gamma.is_finite() || h_gamma <= 0.0 || !shift.is_finite() || shift <= 0.0 {
            return Err(SolveError::InvalidInput(
                "representative_h * gamma is outside positive finite binary64 range".into(),
            ));
        }

        let total_t0 = Instant::now();
        let mut f0 = vec![0.0; n];
        let rhs_t0 = Instant::now();
        (pi.rhs)(pi.t0, pi.y0, &mut f0).map_err(|e| SolveError::Driver(e.to_string()))?;
        let rhs_ns = rhs_t0.elapsed().as_nanos() as u64;
        feat.probe_rhs_calls = 1;
        feat.probe_rhs_ns = Some(rhs_ns);

        if !f0.iter().all(|v| v.is_finite()) {
            return Err(SolveError::Driver(
                "probe RHS produced non-finite values".into(),
            ));
        }

        let mut b0 = vec![0.0; n];
        for (dst, &fv) in b0.iter_mut().zip(&f0) {
            *dst = h_gamma * fv;
        }
        let norm_b0 = safe_l2(&b0);
        if !norm_b0.is_finite() {
            return Err(SolveError::Driver("probe b0 norm is non-finite".into()));
        }

        if norm_b0 == 0.0 {
            feat.probe_executed = true;
            feat.probe_zero_rhs = true;
            feat.probe_rho_sep = None;
            feat.probe_pc_ns = Some(0);
            feat.probe_jvp_ns = Some(0);
            feat.probe_total_ns = total_t0.elapsed().as_nanos() as u64;
        } else {
            let mut pc_op = pc.operator();
            let mut u0 = b0.clone();
            let pc_t0 = Instant::now();
            pc_op
                .prepare(shift)
                .map_err(|e| SolveError::Driver(e.to_string()))?;
            pc_op
                .apply(&mut u0)
                .map_err(|e| SolveError::Driver(e.to_string()))?;
            for val in &mut u0 {
                *val *= shift;
            }
            let pc_ns = pc_t0.elapsed().as_nanos() as u64;
            feat.probe_pc_apps = 1;
            feat.probe_pc_ns = Some(pc_ns);

            if !u0.iter().all(|v| v.is_finite()) {
                return Err(SolveError::Driver(
                    "probe PC produced non-finite values".into(),
                ));
            }

            let mut jv = vec![0.0; n];
            let jvp_t0 = Instant::now();
            jvp(pi.t0, pi.y0, &u0, &mut jv).map_err(|e| SolveError::Driver(e.to_string()))?;
            let jvp_ns = jvp_t0.elapsed().as_nanos() as u64;
            feat.probe_jvp_calls = 1;
            feat.probe_jvp_ns = Some(jvp_ns);

            if !jv.iter().all(|v| v.is_finite()) {
                return Err(SolveError::Driver(
                    "probe JVP produced non-finite values".into(),
                ));
            }

            let mut r0 = vec![0.0; n];
            for i in 0..n {
                r0[i] = b0[i] - (u0[i] - h_gamma * jv[i]);
            }
            let norm_r0 = safe_l2(&r0);
            let rho = if norm_r0.is_finite() {
                norm_r0 / norm_b0
            } else {
                f64::INFINITY
            };
            feat.probe_executed = true;
            feat.probe_rho_sep = Some(rho);
            feat.probe_total_ns = total_t0.elapsed().as_nanos() as u64;
        }
    }

    Ok(feat)
}

impl A1CostModel {
    /// Returns the explicit baseline arm for `decl`: [`A1Arm::Rc2Banded`] when
    /// `pattern.is_some() && has_jvp`, otherwise [`A1Arm::P2`].
    pub fn baseline_arm(&self, decl: &A1Declaration<'_>) -> A1Arm {
        if decl.pattern.is_some() && decl.has_jvp {
            A1Arm::Rc2Banded
        } else {
            A1Arm::P2
        }
    }

    /// Evaluates legality and `[low_us, high_us]` cost intervals for every candidate arm.
    pub fn evaluate(
        &self,
        decl: &A1Declaration<'_>,
        feat: &A1StructuralFeatures,
    ) -> Vec<A1CostInterval> {
        let n = decl.dimension as f64;
        let nnz_est = if feat.nnz > 0 {
            feat.nnz as f64
        } else {
            5.0 * n
        };
        let attempts = (decl.t_span_len / decl.representative_h)
            .clamp(self.min_nominal_attempts, self.max_nominal_attempts);

        let c_rhs = self.rhs_us_per_nnz * nnz_est;
        let c_jvp = self.jvp_us_per_nnz * nnz_est;
        let c_pc = self.pc_us_per_n_log_n * n * n.max(2.0).ln();
        let c_vec = self.krylov_vec_us_per_n * n;

        // P2 baseline/unpreconditioned matrix-free cost (used both for P2 and Shipped fallback)
        let p2_legal = decl.has_jvp && decl.identity_mass && decl.endpoint_only && decl.scalar_atol;
        let k_mf = 8.0 + 0.08 * n.sqrt();
        let p2_attempt_us = 8.0 * c_rhs + 8.0 * k_mf * (c_jvp + c_vec);
        let p2_total_us = attempts * p2_attempt_us;

        let rc2_legal = decl.pattern.is_some() && decl.has_jvp;
        let rc2_interval = if !rc2_legal {
            A1CostInterval {
                arm: A1Arm::Rc2Banded,
                legal: false,
                low_us: f64::INFINITY,
                high_us: f64::INFINITY,
                reason: "requires declared sparsity pattern and JVP".into(),
            }
        } else if feat.is_banded {
            let per_att = 8.0 * c_rhs
                + (feat.cpr_colours as f64) * c_jvp
                + self.banded_lu_us_per_proxy * (feat.banded_lu_work_proxy as f64)
                + self.banded_us_per_n * n;
            let total = attempts * per_att;
            A1CostInterval {
                arm: A1Arm::Rc2Banded,
                legal: true,
                low_us: 0.80 * total,
                high_us: 1.25 * total,
                reason: format!(
                    "banded fast route (bw=({},{}), proxy={})",
                    feat.lower_bandwidth, feat.upper_bandwidth, feat.banded_lu_work_proxy
                ),
            }
        } else {
            A1CostInterval {
                arm: A1Arm::Rc2Banded,
                legal: true,
                low_us: self.shipped_mf_low_mult * p2_total_us,
                high_us: self.shipped_mf_high_mult * p2_total_us,
                reason: "non-banded pattern lowers Rodas5p::solve to MatrixFree Shipped".into(),
            }
        };

        let sparse_legal =
            decl.pattern.is_some() && decl.has_jvp && decl.identity_mass && decl.endpoint_only;
        let sparse_interval = if !sparse_legal {
            A1CostInterval {
                arm: A1Arm::SparseLu,
                legal: false,
                low_us: f64::INFINITY,
                high_us: f64::INFINITY,
                reason: "requires declared sparsity pattern, JVP, identity mass, endpoint output"
                    .into(),
            }
        } else {
            let sym_us = feat
                .symbolic_setup_ns
                .map_or(self.sparse_sym_us_per_nnz * nnz_est, |ns| ns as f64 * 1e-3);
            let sym_mult = match feat.symbolic_report {
                Some(rep) if rep.selected_supernodal && feat.separator_width >= 24 => 0.88,
                Some(rep) if !rep.selected_supernodal && feat.separator_width <= 16 => 0.90,
                Some(_) => 1.0,
                None => 1.0,
            };
            let per_att = 8.0 * c_rhs
                + (feat.cpr_colours as f64) * c_jvp
                + sym_mult
                    * (self.sparse_us_per_n * n
                        + self.sparse_lu_us_per_proxy * (feat.separator_lu_flops_proxy as f64));
            let total = sym_us + attempts * per_att;
            A1CostInterval {
                arm: A1Arm::SparseLu,
                legal: true,
                low_us: 0.78 * total,
                high_us: 1.30 * total,
                reason: format!(
                    "sparse LU (sep_w={}, colours={}, symbolic={})",
                    feat.separator_width,
                    feat.cpr_colours,
                    feat.symbolic_report.is_some()
                ),
            }
        };

        let p2_interval = if !p2_legal {
            A1CostInterval {
                arm: A1Arm::P2,
                legal: false,
                low_us: f64::INFINITY,
                high_us: f64::INFINITY,
                reason: "requires JVP, identity mass, endpoint output, scalar atol".into(),
            }
        } else {
            A1CostInterval {
                arm: A1Arm::P2,
                legal: true,
                low_us: 0.75 * p2_total_us,
                high_us: 1.35 * p2_total_us,
                reason: format!("matrix-free ColumnTestedDoubling (k_mf={k_mf:.1})"),
            }
        };

        let pc_legal = decl.has_jvp
            && decl.has_separable_pc
            && decl.identity_mass
            && decl.endpoint_only
            && decl.scalar_atol;

        let exact_declared =
            decl.declared_contrast == Some(1.0) && decl.declared_q_scale == Some(0.0);

        let (pc_reuse_interval, s04_dc1_interval) = if !pc_legal {
            (
                A1CostInterval {
                    arm: A1Arm::PcReuse,
                    legal: false,
                    low_us: f64::INFINITY,
                    high_us: f64::INFINITY,
                    reason: "requires JVP, separable PC, identity mass, endpoint, scalar atol"
                        .into(),
                },
                A1CostInterval {
                    arm: A1Arm::S04Dc1,
                    legal: false,
                    low_us: f64::INFINITY,
                    high_us: f64::INFINITY,
                    reason: "requires JVP, separable PC, identity mass, endpoint, scalar atol"
                        .into(),
                },
            )
        } else {
            let fast_exit_att = 8.0 * (c_rhs + c_jvp + c_pc + 0.5 * c_vec);
            let fast_exit_total = attempts * fast_exit_att;

            let (dc1_low, dc1_high, dc1_reason) = if let Some(rho) = feat.probe_rho_sep {
                if rho <= 1.0e-10 {
                    (
                        0.82 * fast_exit_total,
                        1.20 * fast_exit_total,
                        format!("probe rho_sep={rho:.2e} <= 1e-10 (exact 1-step DC exit)"),
                    )
                } else {
                    let iters = (4.5 + 18.0 * rho.min(1.5)).clamp(4.5, 24.0);
                    let krylov_att = 8.0 * c_rhs + 8.0 * iters * (c_jvp + c_pc + c_vec);
                    let total = attempts * krylov_att;
                    let high_mult = 1.60 + 2.0 * rho.min(1.0);
                    (
                        0.95 * total,
                        high_mult * total,
                        format!("probe rho_sep={rho:.2e} > 1e-10 (DC1 fallback/rejection risk)"),
                    )
                }
            } else if exact_declared {
                (
                    0.82 * fast_exit_total,
                    1.20 * fast_exit_total,
                    "declared exact separable (K=1.0, q_scale=0.0)".into(),
                )
            } else {
                let fallback_att = 8.0 * c_rhs + 8.0 * 10.0 * (c_jvp + c_pc + c_vec);
                (
                    0.85 * fast_exit_total,
                    2.5 * attempts * fallback_att,
                    "no probe defect available; conservative DC1 uncertainty".into(),
                )
            };

            let (pcr_low, pcr_high, pcr_reason) = if let Some(rho) = feat.probe_rho_sep {
                let iters = if rho <= 1.0e-10 {
                    2.0
                } else {
                    (2.5 + 14.0 * rho).clamp(2.5, 18.0)
                };
                let att = 8.0 * c_rhs + 8.0 * iters * (c_jvp + c_pc + c_vec);
                let total = attempts * att;
                (
                    0.80 * total,
                    1.35 * total,
                    format!("probe rho_sep={rho:.2e} -> ~{iters:.1} PC-GMRES iters/stage"),
                )
            } else if exact_declared {
                let att = 8.0 * c_rhs + 8.0 * 2.0 * (c_jvp + c_pc + c_vec);
                let total = attempts * att;
                (
                    0.80 * total,
                    1.30 * total,
                    "declared exact separable -> ~2 PC-GMRES iters/stage".into(),
                )
            } else {
                let low_att = 8.0 * c_rhs + 8.0 * 3.0 * (c_jvp + c_pc + c_vec);
                let high_att = 8.0 * c_rhs + 8.0 * 12.0 * (c_jvp + c_pc + c_vec);
                (
                    0.80 * attempts * low_att,
                    1.50 * attempts * high_att,
                    "no probe defect available; conservative PC-reuse interval".into(),
                )
            };

            (
                A1CostInterval {
                    arm: A1Arm::PcReuse,
                    legal: true,
                    low_us: pcr_low,
                    high_us: pcr_high,
                    reason: pcr_reason,
                },
                A1CostInterval {
                    arm: A1Arm::S04Dc1,
                    legal: true,
                    low_us: dc1_low,
                    high_us: dc1_high,
                    reason: dc1_reason,
                },
            )
        };

        let sep_direct_legal = decl.has_separable_direct
            && decl.has_jvp
            && decl.identity_mass
            && decl.endpoint_only
            && decl.scalar_atol;
        let sep_direct_interval = if !sep_direct_legal {
            A1CostInterval {
                arm: A1Arm::SeparableDirect,
                legal: false,
                low_us: f64::INFINITY,
                high_us: f64::INFINITY,
                reason:
                    "requires separable direct stages, JVP, identity mass, endpoint, scalar atol"
                        .into(),
            }
        } else {
            let total = attempts * 8.0 * (c_rhs + c_jvp + c_pc);
            A1CostInterval {
                arm: A1Arm::SeparableDirect,
                legal: true,
                low_us: 0.80 * total,
                high_us: 1.25 * total,
                reason: "separable direct stage client".into(),
            }
        };

        vec![
            rc2_interval,
            sparse_interval,
            p2_interval,
            pc_reuse_interval,
            s04_dc1_interval,
            sep_direct_interval,
        ]
    }

    /// Selects an execution arm under `policy` given `decl` and extracted `feat`.
    pub fn decide(
        &self,
        policy: A1PolicyKind,
        decl: &A1Declaration<'_>,
        feat: &A1StructuralFeatures,
    ) -> A1Decision {
        let intervals = self.evaluate(decl, feat);
        let probe_cost_us = feat.probe_total_ns as f64 * 1e-3;
        let is_legal = |arm: A1Arm| intervals.iter().any(|iv| iv.arm == arm && iv.legal);

        let nominal_baseline = self.baseline_arm(decl);
        let baseline_arm = if is_legal(nominal_baseline) {
            nominal_baseline
        } else {
            A1Arm::Abstain
        };

        match policy {
            A1PolicyKind::SimpleStructural => {
                let exact_declared =
                    decl.declared_contrast == Some(1.0) && decl.declared_q_scale == Some(0.0);
                let chosen = if decl.has_separable_pc && exact_declared && is_legal(A1Arm::S04Dc1) {
                    A1Arm::S04Dc1
                } else if decl.pattern.is_some()
                    && feat.separator_width <= 48
                    && is_legal(A1Arm::SparseLu)
                {
                    A1Arm::SparseLu
                } else if is_legal(A1Arm::P2) {
                    A1Arm::P2
                } else {
                    baseline_arm
                };
                A1Decision {
                    chosen_arm: chosen,
                    baseline_arm,
                    abstained: chosen == baseline_arm,
                    intervals,
                    margin_used: 0.0,
                    probe_cost_us,
                }
            }
            A1PolicyKind::CostAbstention { margin, .. } => {
                if !margin.is_finite() || !(0.0..1.0).contains(&margin) {
                    return A1Decision {
                        chosen_arm: baseline_arm,
                        baseline_arm,
                        abstained: true,
                        intervals,
                        margin_used: margin,
                        probe_cost_us,
                    };
                }
                let baseline_low = intervals
                    .iter()
                    .find(|iv| iv.arm == baseline_arm && iv.legal)
                    .map_or(f64::INFINITY, |iv| iv.low_us);
                let threshold = (1.0 - margin) * baseline_low;

                let mut best: Option<&A1CostInterval> = None;
                for iv in &intervals {
                    if !iv.legal || iv.arm == baseline_arm {
                        continue;
                    }
                    if iv.high_us + probe_cost_us < threshold {
                        let better = match best {
                            None => true,
                            Some(cur) => iv.high_us < cur.high_us,
                        };
                        if better {
                            best = Some(iv);
                        }
                    }
                }

                match best {
                    Some(winner) => A1Decision {
                        chosen_arm: winner.arm,
                        baseline_arm,
                        abstained: false,
                        intervals,
                        margin_used: margin,
                        probe_cost_us,
                    },
                    None => A1Decision {
                        chosen_arm: baseline_arm,
                        baseline_arm,
                        abstained: true,
                        intervals,
                        margin_used: margin,
                        probe_cost_us,
                    },
                }
            }
        }
    }
}
