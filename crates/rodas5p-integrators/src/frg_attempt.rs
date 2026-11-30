//! V03-N02: one-attempt semantic binding and true-target residual accounting.
//!
//! Metadata identifies a computation; it does not prove callback/matrix equality.
//! Only the existing interval witness can issue a verified correction. Translation
//! of point defect inputs is an estimate, with no enclosing residual asserted.
//! The opt-in native observer copies already computed values and invokes no RHS,
//! derivative, operator or witness provider. Its storage is fixed at setup.
use crate::{OdeProblem, StepContext};
use rodas5p_core::{
    Rodas5pCoefficients, WorkCounters,
    directed::check_binary64_environment,
    residual_gain::{
        FrozenMetric, GainEvidence, LinearTargetId, OperatorKind, ResidualGainWitness,
    },
};

pub const MAX_DIMENSION: usize = 8;
pub const MAX_NATIVE_STAGE_RECORDS: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum ContextError {
    InvalidStep,
    InvalidTime,
    DimensionMismatch,
    NonfiniteInput,
    SourceMismatch,
    AttemptMismatch,
    ModelMismatch,
    MassMismatch,
    SpaceMismatch,
    DomainMismatch,
    StaleEpoch,
    OperatorMismatch,
    MetricMismatch,
    TableauMismatch,
    TargetKindMismatch,
    AssemblyMismatch,
    StructureMismatch,
    ArithmeticMismatch,
    ArithmeticUnverified,
    StateMismatch,
    WrongResidualSign,
    InvalidStage,
    NegativeBound,
    NonfiniteBound,
    DuplicateDefect,
    ResourceExhausted,
}

/// A declaration of arithmetic meaning, not an authority token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum ArithmeticSemantics {
    /// Exact binary64 entries/rhs/candidate interpreted as real data; outward
    /// operations are checked by the existing directed-arithmetic probe.
    RepresentedBinary64,
    /// Callback values have no evaluation-error enclosure.
    PointCallbacks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AttemptIdentity {
    pub source: [u8; 32],
    pub run: u64,
    pub attempt: u64,
    pub model: u64,
    pub mass: u64,
    pub state_space: u64,
    pub equation_space: u64,
    pub callback_domain: u64,
    pub epoch: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum PencilSemantics {
    ShiftedIdentityMass,
    RepresentedMatrix,
}

/// Borrowed immutable binding. The state metric is target.metric(); the equation
/// metric is distinct. General mass is retained as a represented target matrix,
/// never relabelled as the core's I-h*gamma*J target.
#[derive(Debug)]
pub struct AttemptContext<'a> {
    identity: AttemptIdentity,
    target: &'a LinearTargetId,
    tableau: &'a Rodas5pCoefficients,
    equation_metric: &'a FrozenMetric,
    y0: &'a [f64],
    t: f64,
    h: f64,
    arithmetic: ArithmeticSemantics,
}

fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}
fn same_tableau(a: &Rodas5pCoefficients, b: &Rodas5pCoefficients) -> bool {
    a.gamma.to_bits() == b.gamma.to_bits()
        && same_bits(&a.c, &b.c)
        && same_bits(&a.b, &b.b)
        && same_bits(&a.btilde, &b.btilde)
        && same_bits(&a.gamma_rows, &b.gamma_rows)
        && a.stages() == b.stages()
        && (0..a.stages()).all(|i| {
            same_bits(a.alpha.row(i), b.alpha.row(i))
                && same_bits(a.gamma_matrix.row(i), b.gamma_matrix.row(i))
        })
        && a.dense_d.nrows() == b.dense_d.nrows()
        && a.dense_d.ncols() == b.dense_d.ncols()
        && (0..a.dense_d.nrows()).all(|i| same_bits(a.dense_d.row(i), b.dense_d.row(i)))
}

/// Check the complete authority target, including assembly and structure omitted
/// by older core comparison logic. Run before invoking the existing witness.
fn same_target(a: &LinearTargetId, b: &LinearTargetId) -> Result<(), ContextError> {
    if a.model_epoch() != b.model_epoch() {
        return Err(ContextError::StaleEpoch);
    }
    if std::mem::discriminant(a.operator_kind()) != std::mem::discriminant(b.operator_kind()) {
        return Err(ContextError::TargetKindMismatch);
    }
    if a.operator_digest() != b.operator_digest() {
        return Err(ContextError::OperatorMismatch);
    }
    if a.metric() != b.metric() {
        return Err(ContextError::MetricMismatch);
    }
    if a.assembly_uncertainty() != b.assembly_uncertainty() {
        return Err(ContextError::AssemblyMismatch);
    }
    if a.declared_structure() != b.declared_structure() {
        return Err(ContextError::StructureMismatch);
    }
    if a != b {
        return Err(ContextError::OperatorMismatch);
    }
    Ok(())
}

impl<'a> AttemptContext<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn bind(
        identity: AttemptIdentity,
        target: &'a LinearTargetId,
        tableau: &'a Rodas5pCoefficients,
        equation_metric: &'a FrozenMetric,
        t: f64,
        h: f64,
        y0: &'a [f64],
        arithmetic: ArithmeticSemantics,
    ) -> Result<Self, ContextError> {
        if !h.is_finite() || h <= 0.0 {
            return Err(ContextError::InvalidStep);
        }
        if !t.is_finite() || !(t + h).is_finite() {
            return Err(ContextError::InvalidTime);
        }
        if y0.is_empty()
            || y0.len() > MAX_DIMENSION
            || y0.len() != target.dim()
            || y0.len() != equation_metric.len()
        {
            return Err(ContextError::DimensionMismatch);
        }
        if y0.iter().any(|x| !x.is_finite()) {
            return Err(ContextError::NonfiniteInput);
        }
        if identity.epoch != target.model_epoch() {
            return Err(ContextError::StaleEpoch);
        }
        let s = tableau.stages();
        if s == 0
            || s > 8
            || !tableau.gamma.is_finite()
            || tableau.gamma_matrix.nrows() != s
            || tableau.gamma_matrix.ncols() != s
            || tableau.alpha.nrows() != s
            || tableau.alpha.ncols() != s
            || tableau.b.len() != s
            || tableau.btilde.len() != s
            || tableau.gamma_rows.len() != s
            || tableau.dense_d.ncols() != s
            || [&tableau.c, &tableau.b, &tableau.btilde, &tableau.gamma_rows]
                .iter()
                .any(|v| v.iter().any(|x| !x.is_finite()))
            || (0..s).any(|i| {
                tableau
                    .gamma_matrix
                    .row(i)
                    .iter()
                    .chain(tableau.alpha.row(i))
                    .any(|x| !x.is_finite())
            })
            || (0..tableau.dense_d.nrows())
                .any(|i| tableau.dense_d.row(i).iter().any(|x| !x.is_finite()))
        {
            return Err(ContextError::TableauMismatch);
        }
        if let OperatorKind::Shifted { h: th, gamma, .. } = target.operator_kind()
            && (th.to_bits() != h.to_bits() || gamma.to_bits() != tableau.gamma.to_bits())
        {
            return Err(ContextError::OperatorMismatch);
        }
        Ok(Self {
            identity,
            target,
            tableau,
            equation_metric,
            y0,
            t,
            h,
            arithmetic,
        })
    }
    /// Read-only data for downstream stage enclosure.
    pub fn tableau(&self) -> &Rodas5pCoefficients {
        self.tableau
    }
    pub fn t(&self) -> f64 {
        self.t
    }
    pub fn h(&self) -> f64 {
        self.h
    }
    pub fn y0(&self) -> &[f64] {
        self.y0
    }
    pub fn arithmetic(&self) -> ArithmeticSemantics {
        self.arithmetic
    }
    pub fn identity(&self) -> AttemptIdentity {
        self.identity
    }
    pub fn target(&self) -> &LinearTargetId {
        self.target
    }
    pub fn equation_metric(&self) -> &FrozenMetric {
        self.equation_metric
    }
    pub fn state_metric(&self) -> &FrozenMetric {
        self.target.metric()
    }
    pub fn dimension(&self) -> usize {
        self.y0.len()
    }
    pub fn pencil_semantics(&self) -> PencilSemantics {
        match self.target.operator_kind() {
            OperatorKind::Shifted { .. } => PencilSemantics::ShiftedIdentityMass,
            OperatorKind::Represented { .. } => PencilSemantics::RepresentedMatrix,
        }
    }
    pub fn validate_current(&self, now: &Self) -> Result<(), ContextError> {
        let (a, b) = (self.identity, now.identity);
        if a.epoch != b.epoch {
            return Err(ContextError::StaleEpoch);
        }
        if a.source != b.source {
            return Err(ContextError::SourceMismatch);
        }
        if a.run != b.run || a.attempt != b.attempt {
            return Err(ContextError::AttemptMismatch);
        }
        if a.model != b.model {
            return Err(ContextError::ModelMismatch);
        }
        if a.mass != b.mass {
            return Err(ContextError::MassMismatch);
        }
        if a.state_space != b.state_space || a.equation_space != b.equation_space {
            return Err(ContextError::SpaceMismatch);
        }
        if a.callback_domain != b.callback_domain {
            return Err(ContextError::DomainMismatch);
        }
        if self.t.to_bits() != now.t.to_bits()
            || self.h.to_bits() != now.h.to_bits()
            || !same_bits(self.y0, now.y0)
        {
            return Err(ContextError::StateMismatch);
        }
        if !same_tableau(self.tableau, now.tableau) {
            return Err(ContextError::TableauMismatch);
        }
        if self.equation_metric != now.equation_metric {
            return Err(ContextError::MetricMismatch);
        }
        if self.arithmetic != now.arithmetic {
            return Err(ContextError::ArithmeticMismatch);
        }
        same_target(self.target, now.target)
    }

    /// Recompute evidence for the CURRENT rhs/candidate. No API accepts a
    /// precomputed GainEvidence as a substitute for this evaluation.
    pub fn certify_stage<'c>(
        &'c self,
        now: &Self,
        stage: usize,
        witness: &ResidualGainWitness,
        rhs: &'c [f64],
        candidate: &'c [f64],
    ) -> Result<StageWitness<'c, 'a>, ContextError> {
        self.validate_current(now)?;
        if stage >= self.tableau.stages() {
            return Err(ContextError::InvalidStage);
        }
        same_target(self.target, witness.target())?;
        if self.arithmetic != ArithmeticSemantics::RepresentedBinary64 {
            return Err(ContextError::ArithmeticUnverified);
        }
        check_binary64_environment().map_err(|_| ContextError::ArithmeticUnverified)?;
        let evidence = witness.certify(self.target, rhs, candidate);
        match &evidence {
            GainEvidence::Verified(v) => {
                validate_bound(v.wrms_upper())?;
                if let Some(g) = v.scaled_residual_gain_inf_upper() {
                    validate_bound(g)?;
                }
            }
            GainEvidence::Estimated(e) => validate_bound(e.estimate)?,
            GainEvidence::Unavailable(_) => {}
        }
        Ok(StageWitness {
            stage,
            evidence,
            context: self,
            rhs,
            candidate,
        })
    }
}

pub fn validate_bound(value: f64) -> Result<(), ContextError> {
    if !value.is_finite() {
        Err(ContextError::NonfiniteBound)
    } else if value < 0.0 {
        Err(ContextError::NegativeBound)
    } else {
        Ok(())
    }
}

/// Existing evidence is retained intact; the stage wrapper cannot create Verified.
#[derive(Debug)]
pub struct StageWitness<'a, 'b> {
    stage: usize,
    evidence: GainEvidence,
    context: &'a AttemptContext<'b>,
    rhs: &'a [f64],
    candidate: &'a [f64],
}
impl<'a, 'b> StageWitness<'a, 'b> {
    pub fn context(&self) -> &'a AttemptContext<'b> {
        self.context
    }
    pub fn rhs(&self) -> &[f64] {
        self.rhs
    }
    pub fn candidate(&self) -> &[f64] {
        self.candidate
    }
    pub fn stage(&self) -> usize {
        self.stage
    }
    pub fn evidence(&self) -> &GainEvidence {
        &self.evidence
    }
    /// The existing infinity-norm gain is usable only in its original metric.
    /// Distinct equation/state scales require a separately proved transport.
    pub fn inverse_gain_inf(&self) -> Result<f64, MissingWitness> {
        let Some(v) = self.evidence.as_verified() else {
            return Err(MissingWitness::GainUnavailable);
        };
        if v.target_id().metric() != self.context.equation_metric {
            return Err(MissingWitness::NormTransportUnavailable);
        }
        v.scaled_residual_gain_inf_upper()
            .ok_or(MissingWitness::GainUnavailable)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum ResidualSign {
    RhsMinusLhs,
    LhsMinusRhs,
}

/// Explicit adapter: sign conversion never occurs implicitly in discrepancy
/// accounting. No coordinate lift or h*gamma normalization is asserted here.
pub fn canonicalize_residual_into(
    input: &[f64],
    sign: ResidualSign,
    output: &mut [f64],
) -> Result<(), ContextError> {
    if input.len() != output.len() {
        return Err(ContextError::DimensionMismatch);
    }
    if input.iter().any(|x| !x.is_finite()) {
        return Err(ContextError::NonfiniteInput);
    }
    for (dst, src) in output.iter_mut().zip(input) {
        *dst = if sign == ResidualSign::RhsMinusLhs {
            *src
        } else {
            -*src
        };
    }
    Ok(())
}

pub struct PointDefects<'a> {
    pub delta_f: &'a [f64],
    pub delta_ft: &'a [f64],
    /// delta L acting on every fixed candidate k_j, including j=i.
    pub delta_l_actions: &'a [&'a [f64]],
    pub delta_m_action: &'a [f64],
}

/// A caller-owned token permits one injection of each of the five discrepancy
/// ports. The caller registers one token per (run, attempt, stage, target);
/// this local token is not a global deduplication registry or proof authority.
pub struct DefectOwner<'a, 'b> {
    context: &'a AttemptContext<'b>,
    stage: usize,
    consumed: bool,
}
impl<'a, 'b> DefectOwner<'a, 'b> {
    pub fn new(context: &'a AttemptContext<'b>, stage: usize) -> Result<Self, ContextError> {
        if stage >= context.tableau.stages() {
            return Err(ContextError::InvalidStage);
        }
        Ok(Self {
            context,
            stage,
            consumed: false,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum MissingWitness {
    PointDefectEnclosure,
    NativeTargetUnbound,
    NativeResidualVectorUnavailable,
    GainUnavailable,
    NormTransportUnavailable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum DefectPort {
    Model,
    TimeDerivative,
    PriorOperator,
    DiagonalOperator,
    Mass,
}

/// Point diagnostic in equation units. The five term arrays have the same
/// dimensions and one owner. No rigorous enclosure follows from point inputs.
#[derive(Clone, Debug)]
pub struct TargetResidualEstimate<'a, 'b> {
    context: &'a AttemptContext<'b>,
    stage: usize,
    values: [f64; 8],
    terms: [[f64; 8]; 5],
    len: usize,
}
impl<'a, 'b> TargetResidualEstimate<'a, 'b> {
    pub fn context(&self) -> &'a AttemptContext<'b> {
        self.context
    }
    pub fn stage(&self) -> usize {
        self.stage
    }
    pub fn values(&self) -> &[f64] {
        &self.values[..self.len]
    }
    pub fn term(&self, port: DefectPort) -> &[f64] {
        &self.terms[port as usize][..self.len]
    }
    pub fn enclosure_unavailable(&self) -> MissingWitness {
        MissingWitness::PointDefectEnclosure
    }
}

/// r_target = r_used + h df + h^2 g_i dft
///            + h sum_{j<i} Gamma_ij dL k_j + h gamma dL k_i - dM k_i.
/// Uses the native sequential effective Gamma: stored strict-lower entries,
/// scalar gamma on the diagonal, zero above it. Stored gamma_rows are used for
/// g_i independently. The rounded full-block Gamma matrix is a different target.
/// The supplied candidates, t, tableau and h must be the same on both sides.
/// Operator actions are supplied; this function performs no hidden evaluations.
pub fn target_residual_from_point_defects<'a, 'b>(
    context: &'a AttemptContext<'b>,
    stage: usize,
    used: &[f64],
    sign: ResidualSign,
    defects: PointDefects<'_>,
    owner: &mut DefectOwner<'_, '_>,
) -> Result<TargetResidualEstimate<'a, 'b>, ContextError> {
    context.validate_current(owner.context)?;
    if stage != owner.stage || stage >= context.tableau.stages() {
        return Err(ContextError::InvalidStage);
    }
    if owner.consumed {
        return Err(ContextError::DuplicateDefect);
    }
    if sign != ResidualSign::RhsMinusLhs {
        return Err(ContextError::WrongResidualSign);
    }
    let n = context.dimension();
    if defects.delta_l_actions.len() != stage + 1 {
        return Err(ContextError::DimensionMismatch);
    }
    for values in [
        used,
        defects.delta_f,
        defects.delta_ft,
        defects.delta_m_action,
    ]
    .into_iter()
    .chain(defects.delta_l_actions.iter().copied())
    {
        if values.len() != n {
            return Err(ContextError::DimensionMismatch);
        }
        if values.iter().any(|x| !x.is_finite()) {
            return Err(ContextError::NonfiniteInput);
        }
    }
    let mut result = TargetResidualEstimate {
        context,
        stage,
        values: [0.0; 8],
        terms: [[0.0; 8]; 5],
        len: n,
    };
    for q in 0..n {
        result.terms[0][q] = context.h * defects.delta_f[q];
        result.terms[1][q] =
            context.h * context.h * context.tableau.gamma_rows[stage] * defects.delta_ft[q];
        for j in 0..stage {
            result.terms[2][q] += context.h
                * context.tableau.gamma_matrix[(stage, j)]
                * defects.delta_l_actions[j][q];
        }
        result.terms[3][q] = context.h * context.tableau.gamma * defects.delta_l_actions[stage][q];
        result.terms[4][q] = -defects.delta_m_action[q];
        result.values[q] = used[q];
        for term in &result.terms {
            result.values[q] += term[q];
        }
    }
    if result.values[..n]
        .iter()
        .chain(result.terms.iter().flat_map(|v| &v[..n]))
        .any(|x| !x.is_finite())
    {
        return Err(ContextError::NonfiniteBound);
    }
    owner.consumed = true;
    Ok(result)
}

#[derive(Clone, Copy, Debug)]
pub struct NativeStageRecord {
    pub stage: usize,
    pub refinement_pass: usize,
    pub rhs: [f64; 8],
    pub candidate: [f64; 8],
    pub iteration_scales: [f64; 8],
    pub dimension: usize,
    /// Existing report norm, with its actual per-stage scales, not a new bound.
    pub reported_residual_wrms: f64,
    pub target_witness: MissingWitness,
}
const EMPTY_NATIVE_RECORD: NativeStageRecord = NativeStageRecord {
    stage: 0,
    refinement_pass: 0,
    rhs: [0.0; 8],
    candidate: [0.0; 8],
    iteration_scales: [0.0; 8],
    dimension: 0,
    reported_residual_wrms: 0.0,
    target_witness: MissingWitness::NativeTargetUnbound,
};

/// Caller-owned observation survives finish_step and exposes partial observations
/// and actual work even when the base numerical attempt fails. It never changes
/// acceptance or solver selection. The generic callback-to-target relation and
/// a full residual enclosure remain explicitly unavailable.
pub struct NativeAttemptObserver<'a, 'b> {
    context: &'a AttemptContext<'b>,
    problem: &'a OdeProblem,
    rows: [NativeStageRecord; MAX_NATIVE_STAGE_RECORDS],
    len: usize,
    error: Option<ContextError>,
    work: WorkCounters,
    completed: bool,
    accepted: bool,
    epoch_reads: u64,
    finished: bool,
}
impl<'a, 'b> NativeAttemptObserver<'a, 'b> {
    pub fn new(context: &'a AttemptContext<'b>, problem: &'a OdeProblem) -> Self {
        Self {
            context,
            problem,
            rows: [EMPTY_NATIVE_RECORD; MAX_NATIVE_STAGE_RECORDS],
            len: 0,
            error: None,
            work: WorkCounters::default(),
            completed: false,
            accepted: false,
            epoch_reads: 0,
            finished: false,
        }
    }
    pub fn context(&self) -> &'a AttemptContext<'b> {
        self.context
    }
    pub fn records(&self) -> &[NativeStageRecord] {
        &self.rows[..self.len]
    }
    pub fn error(&self) -> Option<ContextError> {
        self.error
    }
    pub fn work(&self) -> WorkCounters {
        self.work
    }
    pub fn completed(&self) -> bool {
        self.completed
    }
    pub fn accepted(&self) -> bool {
        self.accepted
    }
    pub fn epoch_reads(&self) -> u64 {
        self.epoch_reads
    }
    pub fn residual_enclosure_unavailable(&self) -> MissingWitness {
        MissingWitness::NativeResidualVectorUnavailable
    }
    fn read_epoch(&mut self) -> Result<(), ContextError> {
        self.epoch_reads += 1;
        if self.problem.model_epoch() != self.context.identity.epoch {
            Err(ContextError::StaleEpoch)
        } else {
            Ok(())
        }
    }
    pub(crate) fn begin(&mut self, live: &StepContext<'_>) {
        if self.finished || self.len != 0 {
            self.error = Some(ContextError::AttemptMismatch);
            return;
        }
        let check = (|| {
            if !std::ptr::eq(self.problem, live.problem) {
                return Err(ContextError::ModelMismatch);
            }
            self.read_epoch()?;
            if live.t.to_bits() != self.context.t.to_bits()
                || live.h.to_bits() != self.context.h.to_bits()
                || !same_bits(&live.y, self.context.y0)
            {
                return Err(ContextError::StateMismatch);
            }
            if !same_tableau(&live.coeffs, self.context.tableau) {
                return Err(ContextError::TableauMismatch);
            }
            if live.problem.dimension != self.context.dimension() {
                return Err(ContextError::DimensionMismatch);
            }
            if self.context.pencil_semantics() == PencilSemantics::ShiftedIdentityMass
                && live.problem.mass_matrix.as_ref().is_some_and(|m| {
                    (0..m.nrows()).any(|i| {
                        (0..m.ncols()).any(|j| m[(i, j)] != if i == j { 1.0 } else { 0.0 })
                    })
                })
            {
                return Err(ContextError::TargetKindMismatch);
            }
            Ok(())
        })();
        if let Err(e) = check {
            self.error = Some(e);
        }
    }
    pub(crate) fn observe(
        &mut self,
        stage: usize,
        pass: usize,
        rhs: &[f64],
        candidate: &[f64],
        residual: f64,
        scale: Option<&[f64]>,
    ) {
        if self.error.is_some() {
            return;
        }
        if let Err(e) = self.read_epoch() {
            self.error = Some(e);
            return;
        }
        if self.len == MAX_NATIVE_STAGE_RECORDS {
            self.error = Some(ContextError::ResourceExhausted);
            return;
        }
        let n = self.context.dimension();
        let Some(scale) = scale else {
            self.error = Some(ContextError::MetricMismatch);
            return;
        };
        if rhs.len() != n || candidate.len() != n || scale.len() != n {
            self.error = Some(ContextError::DimensionMismatch);
            return;
        }
        if rhs
            .iter()
            .chain(candidate)
            .chain(scale)
            .any(|x| !x.is_finite())
        {
            self.error = Some(ContextError::NonfiniteInput);
            return;
        }
        if let Err(e) = validate_bound(residual) {
            self.error = Some(e);
            return;
        }
        let mut row = EMPTY_NATIVE_RECORD;
        row.stage = stage;
        row.refinement_pass = pass;
        row.dimension = n;
        row.rhs[..n].copy_from_slice(rhs);
        row.candidate[..n].copy_from_slice(candidate);
        row.iteration_scales[..n].copy_from_slice(scale);
        row.reported_residual_wrms = residual;
        self.rows[self.len] = row;
        self.len += 1;
    }
    pub(crate) fn finish(&mut self, work: WorkCounters, completed: bool, accepted: bool) {
        if self.error.is_none()
            && let Err(e) = self.read_epoch()
        {
            self.error = Some(e);
        }
        self.work = work;
        self.completed = completed;
        self.accepted = accepted;
        self.finished = true;
    }
}
