//! Constructive low-depth exact-J Rosenbrock-Wanner (ROW) drivers (Dual-Track G2).
//!
//! Opt-in JVP-only driver executing topologically batched stages over explicit
//! critical-depth level batches (`level_batches`) in the raw `U` formulation:
//!
//! ```text
//! (I - h gamma J) U_i = h gamma f(t + c_i h, y + sum_j A_ij U_j)
//!                       + gamma sum_j C_ij U_j + h^2 gamma gamma_i f_t,
//! y_new = y + sum_j b_main_j U_j,
//! y_emb = y + sum_j b_embedded_j U_j.
//! ```
//!
//! Two constructive tableaus from `research/vigilode_dual/nodes/G2/raw/algebraic_g2_proofs.json`
//! are provided:
//! * [`LowDepthRowKind::Row54S6D5`]: 6-stage, critical-depth-5 `[1, 1, 1, 2, 1]` exact-J ROW5(4)
//!   with L-stable main method (`R(inf) = 0`) and A-stable embedded method (`R_hat(inf) = -0.25`).
//! * [`LowDepthRowKind::Row43S5D4Pr3`]: explicitly scoped sub-order 5-stage, critical-depth-4
//!   `[1, 1, 2, 1]` exact-J ROW4(3) with Prothero-Robinson stiff order 3 (`PR_q=1,2,3 == 0`),
//!   L-stable main method (`R(inf) = 0`), and A-stable embedded method (`R_hat(inf) = -0.15`).
//!
//! Supports optional G1 physical-coordinate right-preconditioned GMRES with exact
//! separable 0-Arnoldi fast exit when a [`StagePreconditioner`] and [`PhysicalKrylovConfig`]
//! are attached.

use std::mem::size_of;
use std::sync::Mutex;

use serde::Serialize;

use rodas5p_core::{
    ApplyCategory, CoreError, CoreResult, LinearMethod, LinearOperator, LinearSolverConfig,
    OperatorApplicationWork, PreconditionerKind, ShiftedOperator, WorkCounters, apply_counted,
    safe_l2, scaled_error_component,
};
use rodas5p_krylov::{
    GmresCapacity, GmresConfig, GmresIntoOptions, GmresWorkspace, PhysicalPreconditioner,
    ResidualAccounting, StagedGmresWorkspace, solve_gmres_into_with_accounting,
};

use crate::output::OutputCollector;
use crate::problem::{JvpOperator, MatrixFreeCallbackIdentity};
use crate::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, DriverPartial,
    DriverStopReason, MfStageSolvePolicy, ObservedIntegrationResult, OdeProblem, OutputSchedule,
    PhysicalKrylovConfig, RoutingOptions, StagePreconditioner, StagePreconditionerWork,
    adaptive_next_step_after_attempt, raw_absolute_residual_budget,
};

/// Selector for constructive low-depth exact-J ROW tableaus (Dual-Track G2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LowDepthRowKind {
    /// 6-stage critical-depth-5 `[1, 1, 1, 2, 1]` exact-J ROW5(4), L-stable main, A-stable embedded.
    Row54S6D5,
    /// Explicitly scoped sub-order 5-stage critical-depth-4 `[1, 1, 2, 1]` exact-J ROW4(3)+PR3.
    Row43S5D4Pr3,
}

impl LowDepthRowKind {
    /// Static tableau metadata and binary64-exact coefficients for this method.
    pub fn tableau(self) -> &'static LowDepthRowTableau {
        match self {
            Self::Row54S6D5 => &ROW54_S6_D5_TABLEAU,
            Self::Row43S5D4Pr3 => &ROW43_S5_D4_PR3_TABLEAU,
        }
    }

    /// Stable tableau identifier.
    pub fn id(self) -> &'static str {
        self.tableau().id
    }
}

/// Static tableau specification for a topologically batched raw-U ROW method.
#[derive(Clone, Copy, Debug)]
pub struct LowDepthRowTableau {
    pub id: &'static str,
    pub order_main: usize,
    pub order_embedded: usize,
    pub is_scoped_suborder: bool,
    pub stages: usize,
    pub critical_depth: usize,
    pub stage_levels: &'static [usize],
    pub level_batches: &'static [&'static [usize]],
    pub gamma: f64,
    pub a: &'static [&'static [f64]],
    pub c_matrix: &'static [&'static [f64]],
    pub c_nodes: &'static [f64],
    pub gamma_rows: &'static [f64],
    pub b_main: &'static [f64],
    pub b_embedded: &'static [f64],
}

const fn fb(bits: u64) -> f64 {
    f64::from_bits(bits)
}

static ROW54_S6_D5_A_ROWS: [&[f64]; 6] = [
    &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    &[fb(0x3ffed2bee4d132ab), 0.0, 0.0, 0.0, 0.0, 0.0],
    &[
        fb(0x3fc77ce7c47dfb55),
        fb(0xbfae68686358436d),
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0x40009596cd66d7bc),
        fb(0x3fd6f91cadb16ef3),
        fb(0xbfcf7ab9d9b6d834),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0x3ffe42e462f37127),
        fb(0x3ff850b66ca3510e),
        fb(0xbfdd0f6dd5244c11),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0x3fed3d3b37fc438a),
        fb(0x3ff694fce273d975),
        fb(0x3fdd2b0b4b731277),
        fb(0xbffbd3ed9c737a55),
        fb(0xbfc9be20c5af58f4),
        0.0,
    ],
];

static ROW54_S6_D5_C_ROWS: [&[f64]; 6] = [
    &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    &[fb(0x4006ff97fa9927d4), 0.0, 0.0, 0.0, 0.0, 0.0],
    &[
        fb(0x3feabb250fdcbc0a),
        fb(0x40039caf6724fa43),
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0xbff31a2d9d4e24ea),
        fb(0xbff93c3e7bd02834),
        fb(0x3ff40dd48c0997f0),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0x3ff09f313cba5c25),
        fb(0xbff71acae5d6c40c),
        fb(0xbfff33d7cc4f5344),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0xbfd2f14e35212eba),
        fb(0x3ff45b4381a3272b),
        fb(0xbfe0b97c438d79a6),
        fb(0xbfe61e206ad18917),
        fb(0x40021908db366e0a),
        0.0,
    ],
];

static ROW54_S6_D5_BATCHES: [&[usize]; 5] = [&[0], &[1], &[2], &[3, 4], &[5]];

static ROW54_S6_D5_TABLEAU: LowDepthRowTableau = LowDepthRowTableau {
    id: "g2-row54s6-d5-exactj-v1",
    order_main: 5,
    order_embedded: 4,
    is_scoped_suborder: false,
    stages: 6,
    critical_depth: 5,
    stage_levels: &[0, 1, 2, 3, 3, 4],
    level_batches: &ROW54_S6_D5_BATCHES,
    gamma: fb(0x3fd1cba2568d53d7),
    a: &ROW54_S6_D5_A_ROWS,
    c_matrix: &ROW54_S6_D5_C_ROWS,
    c_nodes: &[
        fb(0x0000000000000000),
        fb(0x3fe1241ab2cf9ac9),
        fb(0x3f95d1f675ad696e),
        fb(0x3fe2cfd28c5f8830),
        fb(0x3fef39aa3dc1ebe1),
        fb(0x3feeaea333b992c9),
    ],
    gamma_rows: &[
        fb(0x3fd1cba2568d53d7),
        fb(0x3fe00296db861874),
        fb(0x3fe5e0b1b20877f5),
        fb(0x3fca306ae2423106),
        fb(0xbfcb4b67327b5a08),
        fb(0x3fc465ced64ef048),
    ],
    b_main: &[
        fb(0x3ffab9e65d2e8910),
        fb(0x3ff22366b7112cbc),
        fb(0x3fc740eb19e0cffb),
        fb(0x4006dff02b597166),
        fb(0x400406a95cbe9360),
        fb(0xbff4ca9dbc194e51),
    ],
    b_embedded: &[
        fb(0x3ff69b12ad2a51a9),
        fb(0x3ff0a69b287c9c9e),
        fb(0x3fdf3fc4bb40f110),
        fb(0x4007c6fda4f44689),
        fb(0x4006e9d88d795fc2),
        fb(0xbff8916d89a71647),
    ],
};

static ROW43_S5_D4_PR3_A_ROWS: [&[f64]; 5] = [
    &[0.0, 0.0, 0.0, 0.0, 0.0],
    &[fb(0x3fe5b6ea40b64f55), 0.0, 0.0, 0.0, 0.0],
    &[
        fb(0xbfdae1bce9aae0f5),
        fb(0x3fee560126e1b9e8),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0x3fdee63d5d8dab7f),
        fb(0x3feb13c3cb564000),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0x3ff0c0a9f138b27c),
        fb(0x3feaf5fe692f278c),
        fb(0x3ff0505e80231850),
        fb(0xbfe48be88c5a9618),
        0.0,
    ],
];

static ROW43_S5_D4_PR3_C_ROWS: [&[f64]; 5] = [
    &[0.0, 0.0, 0.0, 0.0, 0.0],
    &[fb(0x3fdba9cf56d942ef), 0.0, 0.0, 0.0, 0.0],
    &[
        fb(0xbfecca64a28b7b79),
        fb(0xbfd2a03dc2a2af0f),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0x3fd967b89b791b25),
        fb(0xbfd4324c3c84bbd0),
        0.0,
        0.0,
        0.0,
    ],
    &[
        fb(0xbfd4cdc8dabbbabe),
        fb(0xbfda8ce8e852d7bb),
        fb(0x3febd39dac9efce5),
        fb(0xbfe2bc02215c5ac1),
        0.0,
    ],
];

static ROW43_S5_D4_PR3_BATCHES: [&[usize]; 4] = [&[0], &[1], &[2, 3], &[4]];

static ROW43_S5_D4_PR3_TABLEAU: LowDepthRowTableau = LowDepthRowTableau {
    id: "g2-row43s5-d4-pr3-scoped-v1",
    order_main: 4,
    order_embedded: 3,
    is_scoped_suborder: true,
    stages: 5,
    critical_depth: 4,
    stage_levels: &[0, 1, 2, 2, 3],
    level_batches: &ROW43_S5_D4_PR3_BATCHES,
    gamma: fb(0x3fe2548259df7f13),
    a: &ROW43_S5_D4_PR3_A_ROWS,
    c_matrix: &ROW43_S5_D4_PR3_C_ROWS,
    c_nodes: &[
        fb(0x0000000000000000),
        fb(0x3fd8e078bec8ed07),
        fb(0x3fdbf5d9dfa85db3),
        fb(0x3fec3348c6a43c68),
        fb(0x3fefd6c586923f66),
    ],
    gamma_rows: &[
        fb(0x3fe2548259df7f13),
        fb(0x3fe6de583dc06a44),
        fb(0x3fc448c1e36b5a4c),
        fb(0x3fe25d40804b0684),
        fb(0x3fc766875ef99b37),
    ],
    b_main: &[
        fb(0x3fea49c8938355c0),
        fb(0x3feb06983f049702),
        fb(0x3ff6798d1a006409),
        fb(0xbfebe75d50a91970),
        fb(0x3ff1d3cf0513bd62),
    ],
    b_embedded: &[
        fb(0x3ffde8d644cae305),
        fb(0xbfd445965161e191),
        fb(0x3fda6ee9fd7f9a20),
        fb(0xbfb9ff115b8e02de),
        fb(0x3fe9f998c8c930f0),
    ],
};

/// Configuration for [`LowDepthRowFastWorkspace`] and [`integrate_low_depth_row_mf_observed`].
#[derive(Clone, Debug)]
pub struct LowDepthRowConfig {
    /// Linear solver settings (must specify `LinearMethod::Gmres` and `PreconditionerKind::None`).
    pub linear: LinearSolverConfig,
    /// Stage GMRES restart/column-testing policy (`ColumnTestedDoubling` by default).
    pub stage_policy: MfStageSolvePolicy,
    /// GMRES residual accounting policy (`ReuseConfirmed` by default).
    pub residual_accounting: ResidualAccounting,
    /// Optional G1 physical-coordinate right-preconditioned GMRES + exact-exit configuration.
    pub physical_krylov: Option<PhysicalKrylovConfig>,
}

impl Default for LowDepthRowConfig {
    fn default() -> Self {
        Self {
            linear: RoutingOptions::default().matrix_free,
            stage_policy: MfStageSolvePolicy::ColumnTestedDoubling,
            residual_accounting: ResidualAccounting::ReuseConfirmed,
            physical_krylov: None,
        }
    }
}

/// Depth and Krylov execution telemetry for a low-depth ROW integration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LowDepthRowDepthStats {
    pub theoretical_critical_depth: usize,
    pub stages_per_attempt: usize,
    pub attempts_executed: u64,
    pub total_executed_levels: u64,
    pub max_executed_depth_per_attempt: usize,
    pub fallback_attempts: u64,
    pub exact_exit_stages: u64,
    pub krylov_columns_total: u64,
}

/// Result of an adaptive low-depth ROW integration.
#[derive(Clone, Debug)]
pub struct LowDepthRowResult {
    pub observed: ObservedIntegrationResult,
    pub attempts: usize,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub state_reuses: usize,
    pub driver: &'static str,
    pub partial: Option<DriverPartial>,
    pub depth_stats: LowDepthRowDepthStats,
    pub pc_work: StagePreconditionerWork,
    pub workspace_bytes: usize,
}

struct LowDepthPhysicalAdapter<'a> {
    preconditioner: &'a mut dyn StagePreconditioner,
    shift: f64,
    work: &'a mut StagePreconditionerWork,
}

impl PhysicalPreconditioner for LowDepthPhysicalAdapter<'_> {
    fn apply_physical(
        &mut self,
        q: &[f64],
        z: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        z.copy_from_slice(q);
        self.work.applications += 1;
        counters.preconditioner_apps += 1;
        counters.preconditioner_vectors += 1;
        self.preconditioner.apply(z)?;
        for value in z.iter_mut() {
            *value *= self.shift;
        }
        if !z.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "physical preconditioner inverse action produced NaN/Inf".into(),
            ));
        }
        Ok(())
    }
}

struct LowDepthRightPcOperator<'a> {
    inner: &'a dyn LinearOperator,
    shift: f64,
    state: Mutex<LowDepthRightPcState<'a>>,
}

struct LowDepthRightPcState<'a> {
    preconditioner: &'a mut dyn StagePreconditioner,
    scratch: &'a mut Vec<f64>,
    applications: u64,
}

impl LowDepthRightPcState<'_> {
    fn apply_in_place(&mut self, shift: f64, x: &mut [f64]) -> CoreResult<()> {
        self.applications += 1;
        self.preconditioner.apply(x)?;
        for value in x.iter_mut() {
            *value *= shift;
        }
        Ok(())
    }
}

impl LinearOperator for LowDepthRightPcOperator<'_> {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        let mut state = self.state.lock().map_err(|_| {
            CoreError::InvalidInput("preconditioned operator state poisoned".into())
        })?;
        let mut scratch = std::mem::take(state.scratch);
        scratch.clear();
        scratch.extend_from_slice(x);
        let outcome = state
            .apply_in_place(self.shift, &mut scratch)
            .and_then(|()| self.inner.apply(&scratch, y));
        *state.scratch = scratch;
        outcome
    }

    fn application_work(&self) -> OperatorApplicationWork {
        self.inner.application_work()
    }

    fn exact_identity(&self) -> Option<rodas5p_core::ExactOperatorIdentity> {
        None
    }

    fn token(&self) -> u64 {
        self.inner.token() ^ 0x9c0d_1710_0000_0000
    }
}

fn validate_strict_problem_and_config(
    problem: &OdeProblem,
    config: &LowDepthRowConfig,
) -> CoreResult<()> {
    config.linear.validate().map_err(CoreError::InvalidInput)?;
    if problem.jvp_callback().is_none() {
        return Err(CoreError::InvalidInput(
            "low-depth ROW driver requires a user JVP callback".into(),
        ));
    }
    if problem.mass_matrix.is_some() {
        return Err(CoreError::InvalidInput(
            "low-depth ROW driver supports the identity mass matrix only".into(),
        ));
    }
    if config.linear.method != LinearMethod::Gmres {
        return Err(CoreError::InvalidInput(
            "low-depth ROW driver requires LinearMethod::Gmres".into(),
        ));
    }
    if config.linear.preconditioner != PreconditionerKind::None {
        return Err(CoreError::InvalidInput(
            "low-depth ROW driver requires PreconditionerKind::None in LinearSolverConfig".into(),
        ));
    }
    if config
        .physical_krylov
        .is_some_and(|c| c.restart_cap == Some(0))
    {
        return Err(CoreError::InvalidInput(
            "physical Krylov restart_cap must be positive".into(),
        ));
    }
    Ok(())
}

fn validate_tableau(t: &LowDepthRowTableau) -> CoreResult<()> {
    let s = t.stages;
    if s == 0 || t.critical_depth == 0 || t.critical_depth != t.level_batches.len() {
        return Err(CoreError::Coefficients(
            "low-depth ROW tableau must have positive stages and matching critical depth".into(),
        ));
    }
    if !(t.gamma.is_finite() && t.gamma > 0.0) {
        return Err(CoreError::Coefficients(
            "low-depth ROW tableau gamma must be finite and positive".into(),
        ));
    }
    if t.stage_levels.len() != s
        || t.a.len() != s
        || t.c_matrix.len() != s
        || t.c_nodes.len() != s
        || t.gamma_rows.len() != s
        || t.b_main.len() != s
        || t.b_embedded.len() != s
    {
        return Err(CoreError::Coefficients(
            "low-depth ROW tableau row/vector length mismatch".into(),
        ));
    }
    if t.c_nodes[0] != 0.0 {
        return Err(CoreError::Coefficients(
            "low-depth ROW tableau requires c_nodes[0] == 0.0".into(),
        ));
    }
    let mut seen = vec![false; s];
    for (level, &batch) in t.level_batches.iter().enumerate() {
        if batch.is_empty() {
            return Err(CoreError::Coefficients(
                "low-depth ROW tableau level batch cannot be empty".into(),
            ));
        }
        for &idx in batch {
            if idx >= s || seen[idx] || t.stage_levels[idx] != level {
                return Err(CoreError::Coefficients(
                    "low-depth ROW tableau level_batches must cleanly partition stage_levels"
                        .into(),
                ));
            }
            seen[idx] = true;
        }
    }
    if !seen.into_iter().all(|v| v) {
        return Err(CoreError::Coefficients(
            "low-depth ROW tableau level_batches omitted a stage".into(),
        ));
    }
    for i in 0..s {
        if t.a[i].len() != s || t.c_matrix[i].len() != s {
            return Err(CoreError::Coefficients(
                "low-depth ROW tableau matrix row length mismatch".into(),
            ));
        }
        for j in 0..s {
            let aij = t.a[i][j];
            let cij = t.c_matrix[i][j];
            if !aij.is_finite() || !cij.is_finite() {
                return Err(CoreError::Coefficients(
                    "low-depth ROW tableau has non-finite entry".into(),
                ));
            }
            if j >= i && (aij != 0.0 || cij != 0.0) {
                return Err(CoreError::Coefficients(
                    "low-depth ROW tableau is not strictly lower triangular".into(),
                ));
            }
            if (aij != 0.0 || cij != 0.0) && t.stage_levels[j] >= t.stage_levels[i] {
                return Err(CoreError::Coefficients(
                    "low-depth ROW tableau violates topological level ordering".into(),
                ));
            }
        }
        if !t.c_nodes[i].is_finite()
            || !t.gamma_rows[i].is_finite()
            || !t.b_main[i].is_finite()
            || !t.b_embedded[i].is_finite()
        {
            return Err(CoreError::Coefficients(
                "low-depth ROW tableau node/weight is non-finite".into(),
            ));
        }
    }
    Ok(())
}

fn failure_kind(error: &CoreError) -> Option<AdaptiveFailureKind> {
    match error {
        CoreError::LinearSolve(_) => Some(AdaptiveFailureKind::LinearSolve),
        CoreError::NonlinearSolve(_) => Some(AdaptiveFailureKind::NonlinearSolve),
        CoreError::NonFinite(_) => Some(AdaptiveFailureKind::NonFinite),
        _ => None,
    }
}

/// Pre-allocated workspace for zero-allocation low-depth exact-J ROW integration.
pub struct LowDepthRowFastWorkspace {
    n: usize,
    tableau: &'static LowDepthRowTableau,
    config: LowDepthRowConfig,
    a_nonzero: Vec<Vec<(usize, f64)>>,
    c_nonzero: Vec<Vec<(usize, f64)>>,
    b_main_nonzero: Vec<(usize, f64)>,
    b_emb_nonzero: Vec<(usize, f64)>,
    u: Vec<f64>,
    stage_state: Vec<f64>,
    stage_rhs: Vec<f64>,
    y_new: Vec<f64>,
    y_emb: Vec<f64>,
    f0: Vec<f64>,
    ft: Vec<f64>,
    phys_u0: Vec<f64>,
    phys_r0: Vec<f64>,
    pc_scratch: Vec<f64>,
    cached_y: Vec<f64>,
    cached_t_bits: u64,
    cached_epoch: Option<u64>,
    cached_callbacks: Option<MatrixFreeCallbackIdentity>,
    jvp: Option<std::sync::Arc<dyn LinearOperator>>,
    jvp_operator: Option<std::sync::Arc<JvpOperator>>,
    staged: StagedGmresWorkspace,
    gmres: GmresWorkspace,
    stage_preconditioner: Option<Box<dyn StagePreconditioner>>,
    pc_work: StagePreconditionerWork,
    depth_stats: LowDepthRowDepthStats,
}

impl LowDepthRowFastWorkspace {
    /// Construct and pre-allocate a low-depth ROW workspace for `problem` and `kind`.
    pub fn new(
        problem: &OdeProblem,
        kind: LowDepthRowKind,
        config: &LowDepthRowConfig,
    ) -> CoreResult<Self> {
        validate_strict_problem_and_config(problem, config)?;
        let tableau = kind.tableau();
        validate_tableau(tableau)?;
        let n = problem.dimension;
        let s = tableau.stages;
        let nonzero_row = |rows: &[&[f64]], i: usize| -> Vec<(usize, f64)> {
            (0..i)
                .filter(|&j| rows[i][j] != 0.0)
                .map(|j| (j, rows[i][j]))
                .collect()
        };
        let nonzero_vec = |v: &[f64]| -> Vec<(usize, f64)> {
            v.iter()
                .enumerate()
                .filter(|(_, val)| **val != 0.0)
                .map(|(j, val)| (j, *val))
                .collect()
        };
        Ok(Self {
            n,
            tableau,
            config: config.clone(),
            a_nonzero: (0..s).map(|i| nonzero_row(tableau.a, i)).collect(),
            c_nonzero: (0..s).map(|i| nonzero_row(tableau.c_matrix, i)).collect(),
            b_main_nonzero: nonzero_vec(tableau.b_main),
            b_emb_nonzero: nonzero_vec(tableau.b_embedded),
            u: vec![0.0; s * n],
            stage_state: vec![0.0; n],
            stage_rhs: vec![0.0; n],
            y_new: vec![0.0; n],
            y_emb: vec![0.0; n],
            f0: vec![0.0; n],
            ft: vec![0.0; n],
            phys_u0: vec![0.0; n],
            phys_r0: vec![0.0; n],
            pc_scratch: vec![0.0; n],
            cached_y: vec![0.0; n],
            cached_t_bits: 0,
            cached_epoch: None,
            cached_callbacks: None,
            jvp: None,
            jvp_operator: None,
            staged: StagedGmresWorkspace::default(),
            gmres: GmresWorkspace::default(),
            stage_preconditioner: None,
            pc_work: StagePreconditionerWork::default(),
            depth_stats: Self::fresh_depth_stats(tableau),
        })
    }

    fn fresh_depth_stats(tableau: &LowDepthRowTableau) -> LowDepthRowDepthStats {
        LowDepthRowDepthStats {
            theoretical_critical_depth: tableau.critical_depth,
            stages_per_attempt: tableau.stages,
            ..LowDepthRowDepthStats::default()
        }
    }

    /// Attach or clear an optional right preconditioner for the stage solves.
    pub fn set_stage_preconditioner(
        &mut self,
        pc: Option<Box<dyn StagePreconditioner>>,
    ) -> CoreResult<()> {
        if let Some(p) = pc.as_ref()
            && p.dimension() != self.n
        {
            return Err(CoreError::Dimension(
                "stage preconditioner dimension differs from the problem's".into(),
            ));
        }
        self.stage_preconditioner = pc;
        Ok(())
    }

    /// Static tableau used by this workspace.
    pub fn tableau(&self) -> &'static LowDepthRowTableau {
        self.tableau
    }

    /// Main accepted-order state from the last attempt.
    pub fn y_new(&self) -> &[f64] {
        &self.y_new
    }

    /// Embedded-order state from the last attempt.
    pub fn y_embedded(&self) -> &[f64] {
        &self.y_emb
    }

    /// Cumulative depth and Krylov statistics.
    pub fn depth_stats(&self) -> LowDepthRowDepthStats {
        self.depth_stats
    }

    /// Cumulative stage preconditioner work.
    pub fn pc_work(&self) -> StagePreconditionerWork {
        self.pc_work
    }

    /// Retained heap bytes of this workspace.
    pub fn workspace_bytes(&self) -> usize {
        let sparse_bytes = self
            .a_nonzero
            .iter()
            .chain(self.c_nonzero.iter())
            .map(|row| row.capacity() * size_of::<(usize, f64)>())
            .sum::<usize>()
            + (self.a_nonzero.capacity() + self.c_nonzero.capacity())
                * size_of::<Vec<(usize, f64)>>()
            + (self.b_main_nonzero.capacity() + self.b_emb_nonzero.capacity())
                * size_of::<(usize, f64)>();
        let vec_bytes = (self.u.capacity()
            + self.stage_state.capacity()
            + self.stage_rhs.capacity()
            + self.y_new.capacity()
            + self.y_emb.capacity()
            + self.f0.capacity()
            + self.ft.capacity()
            + self.phys_u0.capacity()
            + self.phys_r0.capacity()
            + self.pc_scratch.capacity()
            + self.cached_y.capacity())
            * size_of::<f64>();
        sparse_bytes + vec_bytes + self.staged.retained_bytes() + self.gmres.retained_bytes()
    }

    /// Execute one trial step `(t, y) -> (y_new, y_embedded)` and return the WRMS error ratio.
    #[allow(clippy::too_many_arguments)]
    pub fn attempt(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        h: f64,
        fresh: bool,
        atol: f64,
        rtol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        validate_strict_problem_and_config(problem, &self.config)?;
        if problem.dimension != self.n {
            return Err(CoreError::Dimension(
                "low-depth ROW workspace/problem dimensions differ".into(),
            ));
        }
        if !(t.is_finite() && atol.is_finite() && atol >= 0.0 && rtol.is_finite() && rtol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "time must be finite and output tolerances finite and nonnegative".into(),
            ));
        }
        if !(h.is_finite() && h != 0.0) {
            return Err(CoreError::InvalidInput(
                "step size must be finite and nonzero".into(),
            ));
        }
        if y.len() != self.n || !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::InvalidInput("invalid initial state".into()));
        }
        if self.config.physical_krylov.is_some() && self.stage_preconditioner.is_none() {
            return Err(CoreError::InvalidInput(
                "physical-coordinate Krylov requires an attached StagePreconditioner".into(),
            ));
        }

        let n = self.n;
        let gamma = self.tableau.gamma;
        let epoch = problem.model_epoch();
        let same_state = self.cached_t_bits == t.to_bits()
            && self.cached_epoch == epoch
            && self
                .cached_y
                .iter()
                .zip(y)
                .all(|(a, b)| a.to_bits() == b.to_bits())
            && self
                .cached_callbacks
                .as_ref()
                .is_some_and(|id| id.matches(problem));
        if fresh || self.jvp.is_none() || !same_state {
            // Invalidate before fallible callbacks so a failed evaluation never pairs with stale state.
            self.jvp = None;
            self.cached_callbacks = None;
            problem.eval_rhs_into(t, y, &mut self.f0, counters)?;
            if problem.autonomous {
                self.ft.fill(0.0);
            } else {
                problem.eval_partial_t_into_with_scratch(
                    t,
                    y,
                    &mut self.ft,
                    &mut self.stage_state,
                    &mut self.stage_rhs,
                    counters,
                )?;
            }
            let jvp = problem.linearize_matrix_free_into(t, y, &mut self.jvp_operator)?;
            self.cached_y.copy_from_slice(y);
            self.cached_t_bits = t.to_bits();
            self.cached_epoch = epoch;
            self.cached_callbacks = Some(problem.matrix_free_callback_identity());
            self.jvp = Some(jvp);
        }

        let jvp = self.jvp.clone().expect("linearized above");
        let shifted = ShiftedOperator::new_counted_jvp(None, jvp, h, gamma)?;
        let linear_atol = if self.config.linear.atol == 0.0 {
            0.0
        } else {
            raw_absolute_residual_budget(self.config.linear.atol, gamma)?
        };
        let gmres_config = GmresConfig {
            rtol: self.config.linear.rtol,
            atol: linear_atol,
            restart: self.config.linear.restart,
            max_arnoldi: self.config.linear.maxiter,
        };
        let hg = h * gamma;
        let pc_shift = 1.0 / hg;
        if let Some(pc) = self.stage_preconditioner.as_mut() {
            self.pc_work.preparations += 1;
            pc.prepare(pc_shift)?;
        }

        let first_cycle = match self.config.stage_policy {
            MfStageSolvePolicy::Shipped => None,
            MfStageSolvePolicy::ColumnTested => Some(gmres_config.restart),
            MfStageSolvePolicy::ColumnTestedDoubling => {
                Some(MfStageSolvePolicy::DOUBLING_FIRST_CYCLE.min(gmres_config.restart))
            }
        };

        let mut executed_levels: usize = 0;
        let level_outcome: CoreResult<()> = (|| {
            for &batch in self.tableau.level_batches {
                executed_levels += 1;
                for &i in batch {
                    if i == 0 {
                        self.stage_rhs.copy_from_slice(&self.f0);
                    } else {
                        self.stage_state.copy_from_slice(y);
                        for &(j, aij) in &self.a_nonzero[i] {
                            let uj = &self.u[j * n..(j + 1) * n];
                            for (x, v) in self.stage_state.iter_mut().zip(uj) {
                                *x += aij * v;
                            }
                        }
                        problem.eval_rhs_into(
                            t + self.tableau.c_nodes[i] * h,
                            &self.stage_state,
                            &mut self.stage_rhs,
                            counters,
                        )?;
                    }
                    for x in self.stage_rhs.iter_mut() {
                        *x *= hg;
                    }
                    for &(j, cij) in &self.c_nonzero[i] {
                        let weight = gamma * cij;
                        let uj = &self.u[j * n..(j + 1) * n];
                        for (x, v) in self.stage_rhs.iter_mut().zip(uj) {
                            *x += weight * v;
                        }
                    }
                    if !problem.autonomous {
                        let g = hg * h * self.tableau.gamma_rows[i];
                        for (x, v) in self.stage_rhs.iter_mut().zip(&self.ft) {
                            *x += g * v;
                        }
                    }

                    let stage = &mut self.u[i * n..(i + 1) * n];
                    if let Some(phys_cfg) = self.config.physical_krylov {
                        let preconditioner = self
                            .stage_preconditioner
                            .as_mut()
                            .expect("validated stage_preconditioner");
                        let eff_restart = phys_cfg
                            .restart_cap
                            .map_or(gmres_config.restart, |r| r.min(gmres_config.restart));
                        let eff_cfg = GmresConfig {
                            restart: eff_restart,
                            ..gmres_config
                        };
                        let eff_first_cycle = match self.config.stage_policy {
                            MfStageSolvePolicy::Shipped | MfStageSolvePolicy::ColumnTested => {
                                eff_cfg.restart
                            }
                            MfStageSolvePolicy::ColumnTestedDoubling => {
                                MfStageSolvePolicy::DOUBLING_FIRST_CYCLE.min(eff_cfg.restart)
                            }
                        };
                        let right_norm = safe_l2(&self.stage_rhs);
                        if !right_norm.is_finite() {
                            return Err(CoreError::NonFinite(
                                "Krylov input contains NaN/Inf".into(),
                            ));
                        }
                        let threshold = eff_cfg.atol.max(eff_cfg.rtol * right_norm);
                        if !threshold.is_finite() {
                            return Err(CoreError::InvalidInput(
                                "GMRES residual threshold is not finite".into(),
                            ));
                        }
                        let mut phys_pc = LowDepthPhysicalAdapter {
                            preconditioner: preconditioner.as_mut(),
                            shift: pc_shift,
                            work: &mut self.pc_work,
                        };
                        let mut exact_exited = false;
                        let mut initial_physical = None;
                        if phys_cfg.exact_exit && right_norm > 0.0 {
                            self.phys_u0.resize(n, 0.0);
                            self.phys_r0.resize(n, 0.0);
                            phys_pc.apply_physical(&self.stage_rhs, &mut self.phys_u0, counters)?;
                            apply_counted(
                                &shifted,
                                &self.phys_u0,
                                &mut self.phys_r0,
                                counters,
                                ApplyCategory::Krylov,
                            )?;
                            for (r, b) in self.phys_r0.iter_mut().zip(&self.stage_rhs) {
                                *r = *b - *r;
                            }
                            let r0_norm = safe_l2(&self.phys_r0);
                            if r0_norm.is_finite() && r0_norm <= threshold {
                                self.depth_stats.exact_exit_stages += 1;
                                counters.linear_solves += 1;
                                stage.copy_from_slice(&self.phys_u0);
                                exact_exited = true;
                            } else if r0_norm.is_finite() && r0_norm < right_norm {
                                initial_physical =
                                    Some((&self.phys_u0[..], &self.phys_r0[..], r0_norm));
                            }
                        }
                        if !exact_exited {
                            let solved = self.staged.solve_column_tested_physical_into(
                                &shifted,
                                &mut phys_pc,
                                &self.stage_rhs,
                                initial_physical,
                                &eff_cfg,
                                eff_first_cycle,
                                self.config.residual_accounting,
                                stage,
                                counters,
                            )?;
                            self.depth_stats.krylov_columns_total += solved.columns;
                        }
                    } else if let Some(first_col) = first_cycle {
                        match self.stage_preconditioner.as_mut() {
                            None => {
                                let solved = self.staged.solve_column_tested_into(
                                    &shifted,
                                    &self.stage_rhs,
                                    None,
                                    &gmres_config,
                                    first_col,
                                    self.config.residual_accounting,
                                    stage,
                                    counters,
                                    None,
                                )?;
                                self.depth_stats.krylov_columns_total += solved.columns;
                            }
                            Some(preconditioner) => {
                                let operator = LowDepthRightPcOperator {
                                    inner: &shifted,
                                    shift: pc_shift,
                                    state: Mutex::new(LowDepthRightPcState {
                                        preconditioner: preconditioner.as_mut(),
                                        scratch: &mut self.pc_scratch,
                                        applications: 0,
                                    }),
                                };
                                let outcome = self.staged.solve_column_tested_into(
                                    &operator,
                                    &self.stage_rhs,
                                    None,
                                    &gmres_config,
                                    first_col,
                                    self.config.residual_accounting,
                                    stage,
                                    counters,
                                    None,
                                );
                                let mut state = operator
                                    .state
                                    .into_inner()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                let outcome = outcome.and_then(|solved| {
                                    state.apply_in_place(pc_shift, stage)?;
                                    Ok(solved)
                                });
                                let applications = state.applications;
                                self.pc_work.applications += applications;
                                counters.preconditioner_apps += applications;
                                counters.preconditioner_vectors += applications;
                                let solved = outcome?;
                                self.depth_stats.krylov_columns_total += solved.columns;
                            }
                        }
                    } else {
                        match self.stage_preconditioner.as_mut() {
                            None => {
                                let id_pc = rodas5p_core::IdentityPreconditioner::new(n);
                                let report = solve_gmres_into_with_accounting(
                                    &shifted,
                                    &id_pc,
                                    &self.stage_rhs,
                                    None,
                                    &gmres_config,
                                    None,
                                    stage,
                                    &mut self.gmres,
                                    GmresCapacity::unbounded(),
                                    GmresIntoOptions::default(),
                                    self.config.residual_accounting,
                                    counters,
                                )?;
                                self.depth_stats.krylov_columns_total += report.iterations;
                            }
                            Some(preconditioner) => {
                                let operator = LowDepthRightPcOperator {
                                    inner: &shifted,
                                    shift: pc_shift,
                                    state: Mutex::new(LowDepthRightPcState {
                                        preconditioner: preconditioner.as_mut(),
                                        scratch: &mut self.pc_scratch,
                                        applications: 0,
                                    }),
                                };
                                let id_pc = rodas5p_core::IdentityPreconditioner::new(n);
                                let outcome = solve_gmres_into_with_accounting(
                                    &operator,
                                    &id_pc,
                                    &self.stage_rhs,
                                    None,
                                    &gmres_config,
                                    None,
                                    stage,
                                    &mut self.gmres,
                                    GmresCapacity::unbounded(),
                                    GmresIntoOptions::default(),
                                    self.config.residual_accounting,
                                    counters,
                                );
                                let mut state = operator
                                    .state
                                    .into_inner()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                let outcome = outcome.and_then(|report| {
                                    state.apply_in_place(pc_shift, stage)?;
                                    Ok(report)
                                });
                                let applications = state.applications;
                                self.pc_work.applications += applications;
                                counters.preconditioner_apps += applications;
                                counters.preconditioner_vectors += applications;
                                let report = outcome?;
                                self.depth_stats.krylov_columns_total += report.iterations;
                            }
                        }
                    }

                    if !stage.iter().all(|v| v.is_finite()) {
                        return Err(CoreError::NonFinite(
                            "low-depth ROW stage solve produced NaN/Inf".into(),
                        ));
                    }
                }
            }
            Ok(())
        })();

        self.depth_stats.attempts_executed += 1;
        self.depth_stats.total_executed_levels += executed_levels as u64;
        self.depth_stats.max_executed_depth_per_attempt = self
            .depth_stats
            .max_executed_depth_per_attempt
            .max(executed_levels);
        level_outcome?;

        self.y_new.copy_from_slice(y);
        for &(j, bj) in &self.b_main_nonzero {
            let uj = &self.u[j * n..(j + 1) * n];
            for (x, v) in self.y_new.iter_mut().zip(uj) {
                *x += bj * v;
            }
        }
        self.y_emb.copy_from_slice(y);
        for &(j, bj) in &self.b_emb_nonzero {
            let uj = &self.u[j * n..(j + 1) * n];
            for (x, v) in self.y_emb.iter_mut().zip(uj) {
                *x += bj * v;
            }
        }
        if !self.y_new.iter().all(|v| v.is_finite()) || !self.y_emb.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "low-depth ROW step produced NaN/Inf".into(),
            ));
        }

        let mut sum = 0.0;
        for ((&y_new_k, &y_emb_k), &y_k) in self.y_new.iter().zip(&self.y_emb).zip(y) {
            let scale = atol + rtol * y_k.abs().max(y_new_k.abs());
            if !(scale.is_finite() && scale >= 0.0) {
                return Err(CoreError::InvalidInput(
                    "every output error scale must be finite and nonnegative".into(),
                ));
            }
            let z = scaled_error_component(y_new_k - y_emb_k, scale);
            sum += z * z;
        }
        let norm = (sum / n as f64).sqrt();
        Ok(if norm.is_finite() {
            norm
        } else {
            f64::INFINITY
        })
    }

    /// Take one fixed step `(t, y) -> y + h * ...` in place without allocating.
    pub fn step_fixed(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &mut [f64],
        h: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let _ = self.attempt(problem, t, y, h, true, 1e-12, 1e-12, counters)?;
        y.copy_from_slice(&self.y_new);
        counters.accepted_steps += 1;
        Ok(())
    }

    /// Integrate `n_steps` uniform fixed steps across `t_span`, returning `(y_main, y_emb, work, depth_stats)`.
    pub fn integrate_fixed_steps(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
    ) -> CoreResult<(Vec<f64>, Vec<f64>, WorkCounters, LowDepthRowDepthStats)> {
        let (t0, tf) = t_span;
        if n_steps == 0 || !t0.is_finite() || !tf.is_finite() || tf <= t0 {
            return Err(CoreError::InvalidInput(
                "fixed-step integration requires positive n_steps and finite tf > t0".into(),
            ));
        }
        if y0.len() != self.n || !y0.iter().all(|v| v.is_finite()) {
            return Err(CoreError::Dimension(
                "fixed-step initial state length/finiteness mismatch".into(),
            ));
        }
        self.jvp = None;
        self.cached_callbacks = None;
        self.cached_t_bits = 0;
        self.cached_epoch = None;
        self.pc_work = StagePreconditionerWork::default();
        self.depth_stats = Self::fresh_depth_stats(self.tableau);

        let h = (tf - t0) / (n_steps as f64);
        let mut y = y0.to_vec();
        let mut counters = WorkCounters::default();
        for step in 0..n_steps {
            let t = t0 + (step as f64) * h;
            let step_h = if step + 1 == n_steps { tf - t } else { h };
            self.step_fixed(problem, t, &mut y, step_h, &mut counters)?;
        }
        Ok((y, self.y_emb.clone(), counters, self.depth_stats))
    }

    /// Adaptive integration over `t_span` with `OutputSchedule` observation.
    pub fn integrate_observed(
        &mut self,
        problem: &OdeProblem,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        output: &OutputSchedule,
    ) -> CoreResult<LowDepthRowResult> {
        adaptive.validate()?;
        let (mut t, tf) = t_span;
        if tf < t || y0.len() != problem.dimension {
            return Err(CoreError::InvalidInput(
                "invalid low-depth ROW integration input".into(),
            ));
        }
        self.jvp = None;
        self.cached_callbacks = None;
        self.cached_t_bits = 0;
        self.cached_epoch = None;
        self.pc_work = StagePreconditionerWork::default();
        self.depth_stats = Self::fresh_depth_stats(self.tableau);

        let mut y = y0.to_vec();
        let mut h = adaptive.initial_step.min(crate::output::step_to(t, tf)?);
        let mut controller = AdaptiveControllerState::default();
        let mut counters = WorkCounters::default();
        let mut collector =
            OutputCollector::new(output, t_span, y0)?.with_max_step(adaptive.step_cap());
        let (mut attempts, mut accepted_steps, mut rejected_steps, mut reuses) = (0, 0, 0, 0);
        let mut internal_steps = 0_usize;
        let mut fresh_state = false;
        let mut last_failure = None;
        let mut fatal_callback = false;
        let estimator_order = self.tableau.order_embedded + 1;

        while t < tf && attempts < adaptive.max_attempts {
            let Some(next_h) =
                crate::output::adaptive_end_step(t, h, tf, adaptive.step_cap(), &controller)?
            else {
                break;
            };
            h = next_h;
            if (crate::output::below_min_step(t, h, adaptive.min_step) && t + h < tf) || t + h == t
            {
                break;
            }
            let (trial_h, clipped) = collector.limit_step(t, h, tf)?;
            attempts += 1;
            if fresh_state {
                reuses += 1;
            }
            let outcome = self.attempt(
                problem,
                t,
                &y,
                trial_h,
                !fresh_state,
                adaptive.atol,
                adaptive.rtol,
                &mut counters,
            );
            fresh_state = self.jvp.is_some();
            let (error, failure) = match outcome {
                Ok(error) if error <= 1.0 => (error, None),
                Ok(error) => (error, Some(AdaptiveFailureKind::LocalError)),
                Err(CoreError::FatalCallback(_)) => {
                    fatal_callback = true;
                    (f64::INFINITY, Some(AdaptiveFailureKind::NonFinite))
                }
                Err(error) => match failure_kind(&error) {
                    Some(kind) => (f64::INFINITY, Some(kind)),
                    None => return Err(error),
                },
            };
            match failure {
                None => {
                    counters.accepted_steps += 1;
                    accepted_steps += 1;
                    t += trial_h;
                    y.copy_from_slice(&self.y_new);
                    collector.accept(t, &y, clipped)?;
                    internal_steps += 1;
                    fresh_state = false;
                    last_failure = None;
                }
                Some(kind) => {
                    last_failure = Some(kind);
                    counters.rejected_steps += 1;
                    rejected_steps += 1;
                    match kind {
                        AdaptiveFailureKind::LocalError => counters.local_error_failures += 1,
                        AdaptiveFailureKind::LinearSolve => counters.linear_solve_failures += 1,
                        AdaptiveFailureKind::NonlinearSolve => {
                            counters.nonlinear_solve_failures += 1
                        }
                        AdaptiveFailureKind::NonFinite => counters.nonfinite_step_failures += 1,
                    }
                }
            }
            if fatal_callback {
                break;
            }
            h = adaptive_next_step_after_attempt(
                &mut controller,
                adaptive,
                h,
                trial_h,
                error,
                estimator_order,
                failure.is_none(),
                clipped,
            )?;
        }

        let success = t >= tf;
        let mut partial =
            DriverPartial::after_loop(t, tf, &y, attempts, adaptive.max_attempts, last_failure);
        if fatal_callback {
            partial
                .as_mut()
                .expect("fatal trial leaves an accepted prefix")
                .reason = DriverStopReason::FatalCallback;
        }
        let (times, states, output_clipped_steps) = if success {
            collector.finish()?
        } else {
            collector.finish_partial()
        };

        Ok(LowDepthRowResult {
            observed: ObservedIntegrationResult {
                t: times,
                y: states,
                success,
                message: if success {
                    "success".into()
                } else if fatal_callback {
                    "fatal callback; accepted prefix retained".into()
                } else {
                    "maximum step count or minimum step reached".into()
                },
                counters,
                internal_steps,
                output_clipped_steps,
            },
            attempts,
            accepted_steps,
            rejected_steps,
            state_reuses: reuses,
            driver: self.tableau.id,
            partial,
            depth_stats: self.depth_stats,
            pc_work: self.pc_work,
            workspace_bytes: self.workspace_bytes(),
        })
    }
}

/// Convenience entry point for adaptive low-depth exact-J ROW integration.
#[allow(clippy::too_many_arguments)]
pub fn integrate_low_depth_row_mf_observed(
    problem: &OdeProblem,
    kind: LowDepthRowKind,
    t_span: (f64, f64),
    y0: &[f64],
    config: &LowDepthRowConfig,
    preconditioner: Option<Box<dyn StagePreconditioner>>,
    adaptive: &AdaptiveStepConfig,
    output: &OutputSchedule,
) -> CoreResult<LowDepthRowResult> {
    let mut ws = LowDepthRowFastWorkspace::new(problem, kind, config)?;
    if preconditioner.is_some() {
        ws.set_stage_preconditioner(preconditioner)?;
    }
    ws.integrate_observed(problem, t_span, y0, adaptive, output)
}
