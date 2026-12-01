//! V03-N03: finite analytic stage enclosures in frozen infinity norms.
//!
//! The sealed producers describe an autonomous represented analytic problem.
//! They do not certify an arbitrary external callback. A represented target D
//! is authoritative; with the supplied frozen L, M := D + h*gamma*L. A shifted
//! target requires L to equal its stored Jacobian, so M=I exactly.
//!
//! Bounds concern exact same-row C(k-khat), not floating endpoint/readout
//! assembly or local truncation error. K has state units: no extra h at output.
use crate::frg_attempt::{ArithmeticSemantics, AttemptContext, ContextError, MissingWitness};
use rodas5p_core::{
    CoreError, DenseMatrix,
    directed::{Interval, add_up, check_binary64_environment, div_up, mul_up},
    residual_gain::{AssemblyUncertainty, GainEvidence, OperatorKind, ResidualGainWitness},
};

pub const MAX_STAGES: usize = 8;
pub const MAX_DIMENSION: usize = 8;
pub type StageVector = [f64; MAX_DIMENSION];
type Matrix = [[f64; MAX_DIMENSION]; MAX_DIMENSION];
const ZERO: Interval = Interval { lo: 0.0, hi: 0.0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureReason {
    Context(ContextError),
    DimensionMismatch,
    NonfiniteInput,
    ArithmeticEnvironment,
    ArithmeticOverflow,
    UncertainTarget,
    TargetCouplingMismatch,
    MissingTube,
    TubeOutsideDomain,
    MissingInverseGain,
    NormTransportUnavailable,
    WitnessUnavailable,
    InvalidThetaDomain,
    ThetaDomainMismatch,
    ReadoutRowMismatch,
    DenseRowsUnavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct EnclosureWork {
    pub rhs_interval_evaluations: u64,
    pub derivative_interval_evaluations: u64,
    pub l_applications: u64,
    pub target_witness_calls: u64,
    pub scalar_inverse_setups: u64,
    pub beta_blocks: u64,
    pub nonnegative_bound_operations: u64,
    pub witness_verification_flops: u64,
    pub shifted_gain_calls: u64,
    pub shifted_gain_operations: u64,
    #[serde(skip_serializing_if = "zero_count")]
    pub prepared_interval_operations: u64,
}
fn zero_count(x: &u64) -> bool {
    *x == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnclosureFailure {
    pub stage: Option<usize>,
    pub reason: FailureReason,
    pub work: EnclosureWork,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BetaMode {
    /// Enclose h*(alpha*J + Gamma*L) before taking its induced norm.
    DirectBlock,
    /// h*(|alpha|*||J|| + |Gamma|*||L||).
    Triangle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GainOrigin {
    ExistingWitness,
    /// Scalar reciprocal derived outward from the bound target interval.
    ScalarTargetInverse,
    ShiftedNormTransport,
    /// Exact current upper-bidiagonal comparison bound, not VerifiedCorrection.
    PreparedBidiagonal,
}

#[derive(Clone, Copy, Debug)]
enum Field {
    Affine {
        jacobian: Matrix,
        offset: StageVector,
    },
    Quadratic {
        a: f64,
        b: f64,
        c: f64,
        domain: Option<Interval>,
    },
}

/// Concrete autonomous problem; there is no public arbitrary derivative/gain
/// bound constructor. Affine data and quadratic coefficients are exact binary64
/// real inputs, with interval evaluation and derivative construction.
#[derive(Debug)]
pub struct AnalyticProblem<'a, 'b> {
    context: &'a AttemptContext<'b>,
    field: Field,
    frozen_l: Matrix,
}

fn arithmetic<T>(r: Result<T, CoreError>) -> Result<T, FailureReason> {
    r.map_err(|_| FailureReason::ArithmeticOverflow)
}
// A directed scalar primitive can step from finite MAX to infinity after its
// initial overflow check. Successful evidence must retain finite bounds.
fn finite_nonnegative(r: Result<f64, CoreError>) -> Result<f64, FailureReason> {
    let value = arithmetic(r)?;
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(FailureReason::ArithmeticOverflow)
    }
}
fn point(x: f64) -> Result<Interval, FailureReason> {
    if !x.is_finite() {
        return Err(FailureReason::NonfiniteInput);
    }
    arithmetic(Interval::point(x))
}
fn plus(a: Interval, b: Interval) -> Result<Interval, FailureReason> {
    arithmetic(a.add(b))
}
fn minus(a: Interval, b: Interval) -> Result<Interval, FailureReason> {
    arithmetic(a.sub(b))
}
fn times(a: Interval, b: Interval) -> Result<Interval, FailureReason> {
    arithmetic(a.mul(b))
}
fn scale(a: Interval, x: f64) -> Result<Interval, FailureReason> {
    times(a, point(x)?)
}
fn upper_add(a: f64, b: f64, work: &mut EnclosureWork) -> Result<f64, FailureReason> {
    work.nonnegative_bound_operations += 1;
    finite_nonnegative(add_up(a, b))
}
fn upper_mul(a: f64, b: f64, work: &mut EnclosureWork) -> Result<f64, FailureReason> {
    work.nonnegative_bound_operations += 1;
    finite_nonnegative(mul_up(a, b))
}
fn fail(reason: FailureReason, stage: Option<usize>, work: EnclosureWork) -> EnclosureFailure {
    EnclosureFailure {
        stage,
        reason,
        work,
    }
}
fn copy_matrix(matrix: &DenseMatrix, n: usize) -> Result<Matrix, FailureReason> {
    if matrix.nrows() != n || matrix.ncols() != n {
        return Err(FailureReason::DimensionMismatch);
    }
    let mut out = [[0.0; MAX_DIMENSION]; MAX_DIMENSION];
    for i in 0..n {
        for j in 0..n {
            let v = matrix[(i, j)];
            if !v.is_finite() {
                return Err(FailureReason::NonfiniteInput);
            }
            out[i][j] = v;
        }
    }
    Ok(out)
}

impl<'a, 'b> AnalyticProblem<'a, 'b> {
    pub fn affine(
        context: &'a AttemptContext<'b>,
        jacobian: &DenseMatrix,
        frozen_l: &DenseMatrix,
        offset: &[f64],
    ) -> Result<Self, FailureReason> {
        let n = context.dimension();
        let jacobian = copy_matrix(jacobian, n)?;
        let frozen_l = copy_matrix(frozen_l, n)?;
        if offset.len() != n {
            return Err(FailureReason::DimensionMismatch);
        }
        let mut c = [0.0; MAX_DIMENSION];
        for i in 0..n {
            if !offset[i].is_finite() {
                return Err(FailureReason::NonfiniteInput);
            }
            c[i] = offset[i];
        }
        let out = Self {
            context,
            field: Field::Affine {
                jacobian,
                offset: c,
            },
            frozen_l,
        };
        out.check_binding()?;
        Ok(out)
    }

    /// Scalar polynomial a*y^2+b*y+c on a declared finite interval. None means
    /// the required tube domain was not supplied; the first required stage
    /// returns MissingTube, not a point-Jacobian substitute.
    pub fn quadratic(
        context: &'a AttemptContext<'b>,
        a: f64,
        b: f64,
        c: f64,
        frozen_l: f64,
        domain: Option<Interval>,
    ) -> Result<Self, FailureReason> {
        if context.dimension() != 1 {
            return Err(FailureReason::DimensionMismatch);
        }
        if [a, b, c, frozen_l].iter().any(|x| !x.is_finite()) {
            return Err(FailureReason::NonfiniteInput);
        }
        if let Some(d) = domain {
            if !d.lo.is_finite() || !d.hi.is_finite() || d.lo > d.hi {
                return Err(FailureReason::NonfiniteInput);
            }
        }
        let mut l = [[0.0; MAX_DIMENSION]; MAX_DIMENSION];
        l[0][0] = frozen_l;
        let out = Self {
            context,
            field: Field::Quadratic { a, b, c, domain },
            frozen_l: l,
        };
        out.check_binding()?;
        Ok(out)
    }

    pub fn context(&self) -> &'a AttemptContext<'b> {
        self.context
    }

    fn check_binding(&self) -> Result<(), FailureReason> {
        let c = self.context;
        if c.arithmetic() != ArithmeticSemantics::RepresentedBinary64 {
            return Err(FailureReason::Context(ContextError::ArithmeticUnverified));
        }
        if c.target().assembly_uncertainty() != AssemblyUncertainty::Exact {
            return Err(FailureReason::UncertainTarget);
        }
        if let OperatorKind::Shifted { jacobian, .. } = c.target().operator_kind() {
            for i in 0..c.dimension() {
                for j in 0..c.dimension() {
                    if jacobian[i][j].to_bits() != self.frozen_l[i][j].to_bits() {
                        return Err(FailureReason::TargetCouplingMismatch);
                    }
                }
            }
        }
        Ok(())
    }

    fn evaluate(
        &self,
        y: &[Interval; MAX_DIMENSION],
    ) -> Result<[Interval; MAX_DIMENSION], FailureReason> {
        let mut f = [ZERO; MAX_DIMENSION];
        match self.field {
            Field::Affine { jacobian, offset } => {
                for i in 0..self.context.dimension() {
                    f[i] = point(offset[i])?;
                    for j in 0..self.context.dimension() {
                        f[i] = plus(f[i], scale(y[j], jacobian[i][j])?)?;
                    }
                }
            }
            Field::Quadratic { a, b, c, .. } => {
                f[0] = plus(
                    plus(scale(times(y[0], y[0])?, a)?, scale(y[0], b)?)?,
                    point(c)?,
                )?;
            }
        }
        Ok(f)
    }

    fn derivative(
        &self,
        tube: &[Interval; MAX_DIMENSION],
    ) -> Result<[[Interval; MAX_DIMENSION]; MAX_DIMENSION], FailureReason> {
        let mut j = [[ZERO; MAX_DIMENSION]; MAX_DIMENSION];
        match self.field {
            Field::Affine { jacobian, .. } => {
                for r in 0..self.context.dimension() {
                    for q in 0..self.context.dimension() {
                        j[r][q] = point(jacobian[r][q])?;
                    }
                }
            }
            Field::Quadratic { a, b, domain, .. } => {
                let d = domain.ok_or(FailureReason::MissingTube)?;
                if tube[0].lo < d.lo || tube[0].hi > d.hi {
                    return Err(FailureReason::TubeOutsideDomain);
                }
                j[0][0] = plus(scale(scale(tube[0], a)?, 2.0)?, point(b)?)?;
            }
        }
        Ok(j)
    }

    /// Current-input producer -> N02 witness -> outward sequential composer.
    /// The witness's point RHS is a recorded lower endpoint of the enclosing
    /// analytic RHS. Its original evidence is retained, and RHS interval minus
    /// that point is added to its residual enclosure before taking eta.
    pub fn enclose<'p>(
        &'p self,
        current: &AttemptContext<'_>,
        candidates: &'p [StageVector],
        witness: &ResidualGainWitness,
        mode: BetaMode,
    ) -> Result<StageEnclosure<'p, 'a, 'b>, EnclosureFailure> {
        self.enclose_impl(current, candidates, witness, mode, false)
    }
    /// Explicit N11 route; existing default N03 semantics unchanged.
    pub fn enclose_with_shifted_gain<'p>(
        &'p self,
        current: &AttemptContext<'_>,
        candidates: &'p [StageVector],
        witness: &ResidualGainWitness,
        mode: BetaMode,
    ) -> Result<StageEnclosure<'p, 'a, 'b>, EnclosureFailure> {
        self.enclose_impl(current, candidates, witness, mode, true)
    }
    fn enclose_impl<'p>(
        &'p self,
        current: &AttemptContext<'_>,
        candidates: &'p [StageVector],
        witness: &ResidualGainWitness,
        mode: BetaMode,
        allow_shifted_gain: bool,
    ) -> Result<StageEnclosure<'p, 'a, 'b>, EnclosureFailure> {
        let mut work = EnclosureWork::default();
        let context = self.context;
        context
            .validate_current(current)
            .map_err(|e| fail(FailureReason::Context(e), None, work))?;
        check_binary64_environment()
            .map_err(|_| fail(FailureReason::ArithmeticEnvironment, None, work))?;
        if context.state_metric() != context.equation_metric() {
            return Err(fail(FailureReason::NormTransportUnavailable, None, work));
        }
        let n = context.dimension();
        let s = context.tableau().stages();
        if n > MAX_DIMENSION || s > MAX_STAGES || candidates.len() != s {
            return Err(fail(FailureReason::DimensionMismatch, None, work));
        }
        if candidates
            .iter()
            .any(|v| v[..n].iter().any(|x| !x.is_finite()))
        {
            return Err(fail(FailureReason::NonfiniteInput, None, work));
        }
        let mut out = StageEnclosure {
            problem: self,
            candidates,
            mode,
            stages: s,
            arguments: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            tubes: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            rhs: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            witness_rhs: [[0.0; MAX_DIMENSION]; MAX_STAGES],
            residuals: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            residual_norms: [0.0; MAX_STAGES],
            argument_radii: [0.0; MAX_STAGES],
            radii: [0.0; MAX_STAGES],
            beta: [[0.0; MAX_STAGES]; MAX_STAGES],
            gains: [0.0; MAX_STAGES],
            gain_origins: [GainOrigin::ExistingWitness; MAX_STAGES],
            original_evidence: std::array::from_fn(|_| None),
            work,
        };
        let mut lk = [[ZERO; MAX_DIMENSION]; MAX_STAGES];
        for j in 0..s.saturating_sub(1) {
            work.l_applications += 1;
            for q in 0..n {
                for k in 0..n {
                    lk[j][q] = plus(
                        lk[j][q],
                        scale(
                            point(candidates[j][k]).map_err(|e| fail(e, Some(j), work))?,
                            self.frozen_l[q][k],
                        )
                        .map_err(|e| fail(e, Some(j), work))?,
                    )
                    .map_err(|e| fail(e, Some(j), work))?;
                }
            }
        }
        let mut transported_gain = None;
        let scales = context.state_metric().scales();
        let tableau = context.tableau();
        for i in 0..s {
            let step = (|| -> Result<(), FailureReason> {
                let mut radius = 0.0;
                for j in 0..i {
                    let term = upper_mul(tableau.alpha[(i, j)].abs(), out.radii[j], &mut work)?;
                    radius = upper_add(radius, term, &mut work)?;
                }
                out.argument_radii[i] = radius;
                for q in 0..n {
                    let mut y = point(context.y0()[q])?;
                    for j in 0..i {
                        y = plus(
                            y,
                            times(point(tableau.alpha[(i, j)])?, point(candidates[j][q])?)?,
                        )?;
                    }
                    out.arguments[i][q] = y;
                    let coordinate_radius = upper_mul(radius, scales[q], &mut work)?;
                    out.tubes[i][q] = plus(
                        y,
                        Interval {
                            lo: -coordinate_radius,
                            hi: coordinate_radius,
                        },
                    )?;
                }
                work.derivative_interval_evaluations += 1;
                let derivative = self.derivative(&out.tubes[i])?;
                work.rhs_interval_evaluations += 1;
                let f = self.evaluate(&out.arguments[i])?;
                for q in 0..n {
                    let mut rhs = scale(f[q], context.h())?;
                    for j in 0..i {
                        rhs = plus(
                            rhs,
                            scale(scale(lk[j][q], tableau.gamma_matrix[(i, j)])?, context.h())?,
                        )?;
                    }
                    // The admitted fields are autonomous, so the time derivative is exactly zero.
                    out.rhs[i][q] = rhs;
                    out.witness_rhs[i][q] = rhs.lo;
                }
                work.target_witness_calls += 1;
                let stage = context
                    .certify_stage(
                        current,
                        i,
                        witness,
                        &out.witness_rhs[i][..n],
                        &candidates[i][..n],
                    )
                    .map_err(FailureReason::Context)?;
                let verified = stage
                    .evidence()
                    .as_verified()
                    .ok_or(FailureReason::WitnessUnavailable)?;
                work.witness_verification_flops += verified.verification_flops();
                let (gain, origin) = match stage.inverse_gain_inf() {
                    Ok(g) => (finite_nonnegative(Ok(g))?, GainOrigin::ExistingWitness),
                    Err(MissingWitness::NormTransportUnavailable) => {
                        return Err(FailureReason::NormTransportUnavailable);
                    }
                    Err(_) if n == 1 => {
                        work.scalar_inverse_setups += 1;
                        let d = scalar_target(context)?;
                        if d.contains_zero() {
                            return Err(FailureReason::MissingInverseGain);
                        }
                        (
                            finite_nonnegative(div_up(1.0, d.mig()))?,
                            GainOrigin::ScalarTargetInverse,
                        )
                    }
                    Err(_) if allow_shifted_gain => {
                        // Context/target/metric and correction checked above.
                        // Compute once for this immutable target, not a per-stage
                        // inferred bound from correction/residual division.
                        let g = if let Some(g) = transported_gain {
                            g
                        } else {
                            work.shifted_gain_calls += 1;
                            let (g, ops) = witness
                                .shifted_infinity_gain_upper()
                                .map_err(|_| FailureReason::MissingInverseGain)?;
                            work.shifted_gain_operations += ops;
                            let g = finite_nonnegative(Ok(g))?;
                            transported_gain = Some(g);
                            g
                        };
                        (g, GainOrigin::ShiftedNormTransport)
                    }
                    Err(_) => return Err(FailureReason::MissingInverseGain),
                };
                out.gains[i] = gain;
                out.gain_origins[i] = origin;
                let mut eta: f64 = 0.0;
                for q in 0..n {
                    let rhs_delta = minus(out.rhs[i][q], point(out.witness_rhs[i][q])?)?;
                    let residual = plus(verified.residual_intervals()[q], rhs_delta)?;
                    out.residuals[i][q] = residual;
                    eta = eta.max(finite_nonnegative(div_up(residual.mag(), scales[q]))?);
                }
                out.residual_norms[i] = eta;
                out.original_evidence[i] = Some(stage.evidence().clone());
                let mut total = eta;
                for j in 0..i {
                    work.beta_blocks += 1;
                    let beta = self.beta_bound(
                        &derivative,
                        tableau.alpha[(i, j)],
                        tableau.gamma_matrix[(i, j)],
                        mode,
                        &mut work,
                    )?;
                    out.beta[i][j] = beta;
                    let contribution = upper_mul(beta, out.radii[j], &mut work)?;
                    total = upper_add(total, contribution, &mut work)?;
                }
                out.radii[i] = upper_mul(gain, total, &mut work)?;
                Ok(())
            })();
            if let Err(e) = step {
                return Err(fail(e, Some(i), work));
            }
        }
        out.work = work;
        Ok(out)
    }

    fn beta_bound(
        &self,
        derivative: &[[Interval; MAX_DIMENSION]; MAX_DIMENSION],
        alpha: f64,
        gamma: f64,
        mode: BetaMode,
        work: &mut EnclosureWork,
    ) -> Result<f64, FailureReason> {
        let scales = self.context.state_metric().scales();
        let n = self.context.dimension();
        let h = self.context.h();
        let mut direct: f64 = 0.0;
        let mut j_norm: f64 = 0.0;
        let mut l_norm: f64 = 0.0;
        for q in 0..n {
            let mut row = 0.0;
            let mut jr = 0.0;
            let mut lr = 0.0;
            for k in 0..n {
                let ratio = arithmetic(
                    Interval::point(scales[k]).and_then(|v| v.div(Interval::point(scales[q])?)),
                )?;
                match mode {
                    BetaMode::DirectBlock => {
                        let combined = plus(
                            scale(derivative[q][k], alpha)?,
                            point(gamma)?
                                .mul(point(self.frozen_l[q][k])?)
                                .map_err(|_| FailureReason::ArithmeticOverflow)?,
                        )?;
                        let entry = times(scale(combined, h)?, ratio)?.mag();
                        row = upper_add(row, entry, work)?;
                    }
                    BetaMode::Triangle => {
                        jr = upper_add(jr, times(derivative[q][k], ratio)?.mag(), work)?;
                        lr = upper_add(lr, times(point(self.frozen_l[q][k])?, ratio)?.mag(), work)?;
                    }
                }
            }
            direct = direct.max(row);
            j_norm = j_norm.max(jr);
            l_norm = l_norm.max(lr);
        }
        match mode {
            BetaMode::DirectBlock => Ok(direct),
            BetaMode::Triangle => {
                let j = upper_mul(alpha.abs(), j_norm, work)?;
                let l = upper_mul(gamma.abs(), l_norm, work)?;
                let sum = upper_add(j, l, work)?;
                upper_mul(h, sum, work)
            }
        }
    }
}

// R2-N03: fixed affine current-target proof, exact-real represented entries.
// No old candidate, witness, or zero-stage surrogate is accepted as evidence.
#[derive(Debug)]
pub struct AffinePrepared<'p, 'a, 'b> {
    problem: &'p AnalyticProblem<'a, 'b>,
    hj_diag: [Interval; MAX_DIMENSION],
    hj_upper: [Interval; MAX_DIMENSION],
    d_diag: [Interval; MAX_DIMENSION],
    d_upper: [Interval; MAX_DIMENSION],
    base: [Interval; MAX_DIMENSION],
    mix: [[Interval; MAX_STAGES]; MAX_STAGES],
    beta: [[f64; MAX_STAGES]; MAX_STAGES],
    gains: [f64; MAX_STAGES],
}
fn checked_interval(r: Result<Interval, CoreError>) -> Result<Interval, FailureReason> {
    let v = arithmetic(r)?;
    if v.lo.is_finite() && v.hi.is_finite() && v.lo <= v.hi {
        Ok(v)
    } else {
        Err(FailureReason::ArithmeticOverflow)
    }
}
fn pa(a: Interval, b: Interval, w: &mut EnclosureWork) -> Result<Interval, FailureReason> {
    w.prepared_interval_operations += 1;
    checked_interval(a.add(b))
}
fn ps(a: Interval, b: Interval, w: &mut EnclosureWork) -> Result<Interval, FailureReason> {
    w.prepared_interval_operations += 1;
    checked_interval(a.sub(b))
}
fn pm(a: Interval, b: Interval, w: &mut EnclosureWork) -> Result<Interval, FailureReason> {
    w.prepared_interval_operations += 1;
    checked_interval(a.mul(b))
}
fn midpoint(x: Interval, ops: &mut u64) -> f64 {
    *ops += 3;
    0.5 * x.lo + 0.5 * x.hi
}
fn nonzero(x: Interval) -> bool {
    x.lo != 0. || x.hi != 0.
}
impl<'p, 'a, 'b> AffinePrepared<'p, 'a, 'b> {
    pub fn new(
        problem: &'p AnalyticProblem<'a, 'b>,
        current: &AttemptContext<'_>,
        work: &mut EnclosureWork,
    ) -> Result<Self, FailureReason> {
        let ctx = problem.context;
        ctx.validate_current(current)
            .map_err(FailureReason::Context)?;
        check_binary64_environment().map_err(|_| FailureReason::ArithmeticEnvironment)?;
        problem.check_binding()?;
        if ctx.state_metric() != ctx.equation_metric() {
            return Err(FailureReason::NormTransportUnavailable);
        }
        let Field::Affine {
            jacobian: j,
            offset: c,
        } = problem.field
        else {
            return Err(FailureReason::TargetCouplingMismatch);
        };
        let OperatorKind::Shifted {
            jacobian: stored, ..
        } = ctx.target().operator_kind()
        else {
            return Err(FailureReason::TargetCouplingMismatch);
        };
        // Exact structural gate: no approximate sparsity, no L!=J, no other mass.
        let n = ctx.dimension();
        let s = ctx.tableau().stages();
        if !matches!(
            ctx.target().declared_structure(),
            rodas5p_core::residual_gain::DeclaredStructure::Dense
        ) {
            return Err(FailureReason::TargetCouplingMismatch);
        }
        for i in 0..n {
            for k in 0..n {
                if j[i][k].to_bits() != stored[i][k].to_bits()
                    || (k != i && k != i + 1 && j[i][k] != 0.)
                {
                    return Err(FailureReason::TargetCouplingMismatch);
                }
            }
        }
        let mut p = Self {
            problem,
            hj_diag: [ZERO; MAX_DIMENSION],
            hj_upper: [ZERO; MAX_DIMENSION],
            d_diag: [ZERO; MAX_DIMENSION],
            d_upper: [ZERO; MAX_DIMENSION],
            base: [ZERO; MAX_DIMENSION],
            mix: [[ZERO; MAX_STAGES]; MAX_STAGES],
            beta: [[0.; MAX_STAGES]; MAX_STAGES],
            gains: [0.; MAX_STAGES],
        };
        let h = point(ctx.h())?;
        let gamma = point(ctx.tableau().gamma)?;
        let scales = ctx.state_metric().scales();
        let mut norm = 0.0_f64;
        for i in 0..n {
            p.hj_diag[i] = pm(h, point(j[i][i])?, work)?;
            p.d_diag[i] = ps(point(1.)?, pm(gamma, p.hj_diag[i], work)?, work)?;
            if p.d_diag[i].contains_zero() {
                return Err(FailureReason::MissingInverseGain);
            }
            let mut base = pa(
                point(c[i])?,
                pm(point(j[i][i])?, point(ctx.y0()[i])?, work)?,
                work,
            )?;
            let mut row = p.hj_diag[i].mag();
            if i + 1 < n && j[i][i + 1] != 0. {
                p.hj_upper[i] = pm(h, point(j[i][i + 1])?, work)?;
                p.d_upper[i] = -pm(gamma, p.hj_upper[i], work)?;
                base = pa(
                    base,
                    pm(point(j[i][i + 1])?, point(ctx.y0()[i + 1])?, work)?,
                    work,
                )?;
                let z = upper_mul(p.hj_upper[i].mag(), scales[i + 1], work)?;
                row = upper_add(row, finite_nonnegative(div_up(z, scales[i]))?, work)?;
            }
            p.base[i] = pm(h, base, work)?;
            norm = norm.max(row);
        }
        // |D^{-1}|s comparison recurrence for upper bidiagonal D.
        let mut v = 0.;
        let mut gain = 0.0_f64;
        for i in (0..n).rev() {
            let term = upper_mul(p.d_upper[i].mag(), v, work)?;
            let top = upper_add(scales[i], term, work)?;
            work.nonnegative_bound_operations += 2;
            v = finite_nonnegative(div_up(top, p.d_diag[i].mig()))?;
            gain = gain.max(finite_nonnegative(div_up(v, scales[i]))?);
        }
        p.gains[..s].fill(gain);
        work.derivative_interval_evaluations += 1; // one constant affine derivative
        work.shifted_gain_calls += 1;
        for i in 0..s {
            for k in 0..i {
                p.mix[i][k] = pa(
                    point(ctx.tableau().alpha[(i, k)])?,
                    point(ctx.tableau().gamma_matrix[(i, k)])?,
                    work,
                )?;
                work.beta_blocks += 1;
                p.beta[i][k] = upper_mul(p.mix[i][k].mag(), norm, work)?;
            }
        }
        Ok(p)
    }
    pub fn context(&self) -> &AttemptContext<'b> {
        self.problem.context
    }
    pub fn gains(&self) -> &[f64] {
        &self.gains[..self.context().tableau().stages()]
    }
    pub fn beta(&self, i: usize) -> Option<&[f64]> {
        (i < self.gains().len()).then(|| &self.beta[i][..i])
    }
    /// Direct point proposal; independent interval residual is always required.
    /// Previous increments are read, never silently taken from a stale stage.
    pub fn solve_point(
        &self,
        i: usize,
        previous: &[Vec<f64>],
        out: &mut [f64],
        ops: &mut u64,
    ) -> Result<(), FailureReason> {
        let n = self.context().dimension();
        if i >= self.gains().len()
            || previous.len() != i
            || out.len() != n
            || previous
                .iter()
                .any(|r| r.len() != n || r.iter().any(|x| !x.is_finite()))
        {
            return Err(FailureReason::DimensionMismatch);
        }
        let mut q = [0.; MAX_DIMENSION];
        for k in 0..i {
            if nonzero(self.mix[i][k]) {
                let a = midpoint(self.mix[i][k], ops);
                for r in 0..n {
                    q[r] += a * previous[k][r];
                    *ops += 2;
                }
            }
        }
        for r in (0..n).rev() {
            let mut b = midpoint(self.base[r], ops) + midpoint(self.hj_diag[r], ops) * q[r];
            *ops += 2;
            if r + 1 < n && nonzero(self.hj_upper[r]) {
                b += midpoint(self.hj_upper[r], ops) * q[r + 1];
                *ops += 2;
                b -= midpoint(self.d_upper[r], ops) * out[r + 1];
                *ops += 2;
            }
            let d = midpoint(self.d_diag[r], ops);
            out[r] = b / d;
            *ops += 1;
            if !out[r].is_finite() {
                return Err(FailureReason::ArithmeticOverflow);
            }
        }
        Ok(())
    }
    pub(crate) fn matches_enclosure(&self, e: &StageEnclosure<'_, '_, '_>) -> bool {
        std::ptr::eq(self.problem, e.problem)
            && e.gain_origins()
                .iter()
                .all(|x| *x == GainOrigin::PreparedBidiagonal)
            && e.gains() == self.gains()
            && (0..e.stages).all(|i| e.beta(i) == self.beta(i))
    }
    /// Actual true residual for the fused affine block equation. The old
    /// witness_rhs field records the lower RHS endpoint for diagnostics only;
    /// original_evidence is deliberately None. GainOrigin identifies the new
    /// direct proof, not an invented core VerifiedCorrection.
    pub fn enclose<'k>(
        &'k self,
        current: &AttemptContext<'_>,
        candidates: &'k [StageVector],
        work: &mut EnclosureWork,
    ) -> Result<StageEnclosure<'k, 'a, 'b>, FailureReason> {
        let ctx = self.context();
        ctx.validate_current(current)
            .map_err(FailureReason::Context)?;
        check_binary64_environment().map_err(|_| FailureReason::ArithmeticEnvironment)?;
        let n = ctx.dimension();
        let s = self.gains().len();
        if candidates.len() != s
            || candidates
                .iter()
                .any(|r| r[..n].iter().any(|x| !x.is_finite()))
        {
            return Err(FailureReason::DimensionMismatch);
        }
        let mut out = StageEnclosure {
            problem: self.problem,
            candidates,
            mode: BetaMode::DirectBlock,
            stages: s,
            arguments: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            tubes: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            rhs: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            witness_rhs: [[0.; MAX_DIMENSION]; MAX_STAGES],
            residuals: [[ZERO; MAX_DIMENSION]; MAX_STAGES],
            residual_norms: [0.; MAX_STAGES],
            argument_radii: [0.; MAX_STAGES],
            radii: [0.; MAX_STAGES],
            beta: self.beta,
            gains: self.gains,
            gain_origins: [GainOrigin::PreparedBidiagonal; MAX_STAGES],
            original_evidence: std::array::from_fn(|_| None),
            work: EnclosureWork::default(),
        };
        let scales = ctx.state_metric().scales();
        let tableau = ctx.tableau();
        for i in 0..s {
            let mut q = [ZERO; MAX_DIMENSION];
            let mut rad = 0.;
            for k in 0..i {
                rad = upper_add(
                    rad,
                    upper_mul(tableau.alpha[(i, k)].abs(), out.radii[k], work)?,
                    work,
                )?;
                if nonzero(self.mix[i][k]) {
                    for r in 0..n {
                        q[r] = pa(
                            q[r],
                            pm(self.mix[i][k], point(candidates[k][r])?, work)?,
                            work,
                        )?;
                    }
                }
            }
            out.argument_radii[i] = rad;
            work.rhs_interval_evaluations += 1;
            for r in 0..n {
                let mut a = point(ctx.y0()[r])?;
                for k in 0..i {
                    if tableau.alpha[(i, k)] != 0. {
                        a = pa(
                            a,
                            pm(
                                point(tableau.alpha[(i, k)])?,
                                point(candidates[k][r])?,
                                work,
                            )?,
                            work,
                        )?;
                    }
                }
                out.arguments[i][r] = a;
                let u = upper_mul(rad, scales[r], work)?;
                out.tubes[i][r] = pa(a, Interval { lo: -u, hi: u }, work)?;
                let mut rhs = pa(self.base[r], pm(self.hj_diag[r], q[r], work)?, work)?;
                if r + 1 < n && nonzero(self.hj_upper[r]) {
                    rhs = pa(rhs, pm(self.hj_upper[r], q[r + 1], work)?, work)?;
                }
                out.rhs[i][r] = rhs;
                out.witness_rhs[i][r] = rhs.lo;
                let mut z = ps(
                    rhs,
                    pm(self.d_diag[r], point(candidates[i][r])?, work)?,
                    work,
                )?;
                if r + 1 < n && nonzero(self.d_upper[r]) {
                    z = ps(
                        z,
                        pm(self.d_upper[r], point(candidates[i][r + 1])?, work)?,
                        work,
                    )?;
                }
                out.residuals[i][r] = z;
                out.residual_norms[i] =
                    out.residual_norms[i].max(finite_nonnegative(div_up(z.mag(), scales[r]))?);
            }
            let mut total = out.residual_norms[i];
            for k in 0..i {
                total = upper_add(total, upper_mul(self.beta[i][k], out.radii[k], work)?, work)?;
            }
            out.radii[i] = upper_mul(self.gains[i], total, work)?;
        }
        out.work = *work;
        Ok(out)
    }
}

fn scalar_target(context: &AttemptContext<'_>) -> Result<Interval, FailureReason> {
    match context.target().operator_kind() {
        OperatorKind::Represented { matrix } => point(matrix[0][0]),
        OperatorKind::Shifted { jacobian, h, gamma } => minus(
            point(1.0)?,
            times(times(point(*h)?, point(*gamma)?)?, point(jacobian[0][0])?)?,
        ),
    }
}

/// Certified same-attempt stage radii for the represented analytic problem.
/// Private fields prevent caller-authored radii or statuses from becoming evidence.
#[derive(Debug)]
pub struct StageEnclosure<'p, 'a, 'b> {
    problem: &'p AnalyticProblem<'a, 'b>,
    candidates: &'p [StageVector],
    mode: BetaMode,
    stages: usize,
    arguments: [[Interval; MAX_DIMENSION]; MAX_STAGES],
    tubes: [[Interval; MAX_DIMENSION]; MAX_STAGES],
    rhs: [[Interval; MAX_DIMENSION]; MAX_STAGES],
    witness_rhs: [[f64; MAX_DIMENSION]; MAX_STAGES],
    residuals: [[Interval; MAX_DIMENSION]; MAX_STAGES],
    residual_norms: [f64; MAX_STAGES],
    argument_radii: [f64; MAX_STAGES],
    radii: [f64; MAX_STAGES],
    beta: [[f64; MAX_STAGES]; MAX_STAGES],
    gains: [f64; MAX_STAGES],
    gain_origins: [GainOrigin; MAX_STAGES],
    original_evidence: [Option<GainEvidence>; MAX_STAGES],
    work: EnclosureWork,
}

impl<'p, 'a, 'b> StageEnclosure<'p, 'a, 'b> {
    pub fn context(&self) -> &AttemptContext<'b> {
        self.problem.context
    }
    // N05 consumes the sealed model, never caller-authored Hessian evidence.
    pub(crate) fn dual_model(&self) -> &AnalyticProblem<'a, 'b> {
        self.problem
    }

    pub(crate) fn dual_linearization(
        &self,
        i: usize,
    ) -> Result<([[Interval; MAX_DIMENSION]; MAX_DIMENSION], f64), FailureReason> {
        if i >= self.stages {
            return Err(FailureReason::DimensionMismatch);
        }
        // The exact represented center is itself an interval. The existing
        // tube proof provides the domain; derivative at the center is not a tube witness.
        let j = self.problem.derivative(&self.arguments[i])?;
        let hessian = match self.problem.field {
            Field::Affine { .. } => 0.0,
            Field::Quadratic { a, .. } => {
                let sx = self.context().state_metric().scales()[0];
                let se = self.context().equation_metric().scales()[0];
                let h = scale(scale(scale(point(a.abs())?, 2.0)?, sx)?, sx)?;
                arithmetic(h.div(point(se)?))?.hi
            }
        };
        Ok((j, hessian))
    }

    pub(crate) fn dual_frozen_l(&self) -> &[[f64; MAX_DIMENSION]; MAX_DIMENSION] {
        &self.problem.frozen_l
    }

    pub fn mode(&self) -> BetaMode {
        self.mode
    }
    pub fn candidates(&self) -> &[StageVector] {
        self.candidates
    }
    pub fn stage_radii(&self) -> &[f64] {
        &self.radii[..self.stages]
    }
    pub fn argument_radii(&self) -> &[f64] {
        &self.argument_radii[..self.stages]
    }
    pub fn residual_norms(&self) -> &[f64] {
        &self.residual_norms[..self.stages]
    }
    pub fn gains(&self) -> &[f64] {
        &self.gains[..self.stages]
    }
    pub fn gain_origins(&self) -> &[GainOrigin] {
        &self.gain_origins[..self.stages]
    }
    pub fn beta(&self, stage: usize) -> Option<&[f64]> {
        (stage < self.stages).then(|| &self.beta[stage][..stage])
    }
    pub fn argument(&self, stage: usize) -> Option<&[Interval]> {
        (stage < self.stages).then(|| &self.arguments[stage][..self.context().dimension()])
    }
    pub fn tube(&self, stage: usize) -> Option<&[Interval]> {
        (stage < self.stages).then(|| &self.tubes[stage][..self.context().dimension()])
    }
    pub fn residual(&self, stage: usize) -> Option<&[Interval]> {
        (stage < self.stages).then(|| &self.residuals[stage][..self.context().dimension()])
    }
    pub fn rhs_interval(&self, stage: usize) -> Option<&[Interval]> {
        (stage < self.stages).then(|| &self.rhs[stage][..self.context().dimension()])
    }
    pub fn witness_rhs(&self, stage: usize) -> Option<&[f64]> {
        (stage < self.stages).then(|| &self.witness_rhs[stage][..self.context().dimension()])
    }
    pub fn original_evidence(&self, stage: usize) -> Option<&GainEvidence> {
        self.original_evidence.get(stage).and_then(Option::as_ref)
    }
    pub fn work(&self) -> EnclosureWork {
        self.work
    }

    /// Rejects an externally selected main/embedded row that is not the exact
    /// row bound by the attempt. A caller cannot insert an extra h or redifference
    /// btilde through this interface.
    pub fn check_row(
        &self,
        current: &AttemptContext<'_>,
        kind: OutputKind,
        row: &[f64],
    ) -> Result<(), FailureReason> {
        self.context()
            .validate_current(current)
            .map_err(FailureReason::Context)?;
        let actual = match kind {
            OutputKind::Main => &self.context().tableau().b,
            OutputKind::Embedded => &self.context().tableau().btilde,
            OutputKind::Dense => return Err(FailureReason::ReadoutRowMismatch),
        };
        if row.len() != actual.len()
            || row
                .iter()
                .zip(actual)
                .any(|(a, b)| a.to_bits() != b.to_bits())
        {
            return Err(FailureReason::ReadoutRowMismatch);
        }
        Ok(())
    }

    pub fn main(
        &self,
        current: &AttemptContext<'_>,
    ) -> Result<OutputContamination<'p, 'a, 'b>, FailureReason> {
        self.output(current, OutputKind::Main, None)
    }
    pub fn embedded(
        &self,
        current: &AttemptContext<'_>,
    ) -> Result<OutputContamination<'p, 'a, 'b>, FailureReason> {
        self.output(current, OutputKind::Embedded, None)
    }
    pub fn dense(
        &self,
        current: &AttemptContext<'_>,
        theta: ThetaDomain,
    ) -> Result<OutputContamination<'p, 'a, 'b>, FailureReason> {
        self.output(current, OutputKind::Dense, Some(theta))
    }

    fn output(
        &self,
        current: &AttemptContext<'_>,
        kind: OutputKind,
        theta: Option<ThetaDomain>,
    ) -> Result<OutputContamination<'p, 'a, 'b>, FailureReason> {
        self.context()
            .validate_current(current)
            .map_err(FailureReason::Context)?;
        let c = self.context().tableau();
        let mut coefficients = [ZERO; MAX_STAGES];
        let mut bound = 0.0;
        let mut operations = 0_u64;
        for i in 0..self.stages {
            let row = match kind {
                OutputKind::Main => point(c.b[i])?,
                OutputKind::Embedded => point(c.btilde[i])?,
                OutputKind::Dense => {
                    if c.dense_d.nrows() != 3 || c.dense_d.ncols() != self.stages {
                        return Err(FailureReason::DenseRowsUnavailable);
                    }
                    let t = theta.ok_or(FailureReason::InvalidThetaDomain)?.interval();
                    // theta*b + theta*(1-theta)*(d0+theta*(d1+theta*d2)).
                    let inner = plus(
                        point(c.dense_d[(1, i)])?,
                        times(t, point(c.dense_d[(2, i)])?)?,
                    )?;
                    let poly = plus(point(c.dense_d[(0, i)])?, times(t, inner)?)?;
                    let blend = times(t, minus(point(1.0)?, t)?)?;
                    plus(times(t, point(c.b[i])?)?, times(blend, poly)?)?
                }
            };
            coefficients[i] = row;
            let contribution = finite_nonnegative(mul_up(row.mag(), self.radii[i]))?;
            bound = finite_nonnegative(add_up(bound, contribution))?;
            operations += 2;
        }
        Ok(OutputContamination {
            problem: self.problem,
            candidates: self.candidates,
            kind,
            theta,
            coefficients,
            stages: self.stages,
            bound,
            nonnegative_bound_operations: operations,
            dense_coefficient_interval_operations: if kind == OutputKind::Dense {
                9 * self.stages as u64
            } else {
                0
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    Main,
    Embedded,
    Dense,
}

/// A validated closed theta interval, always a subset of [0,1].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThetaDomain {
    lo: f64,
    hi: f64,
}
impl ThetaDomain {
    pub fn new(lo: f64, hi: f64) -> Result<Self, FailureReason> {
        if !lo.is_finite() || !hi.is_finite() || lo < 0.0 || hi > 1.0 || lo > hi {
            return Err(FailureReason::InvalidThetaDomain);
        }
        Ok(Self { lo, hi })
    }
    pub fn interval(self) -> Interval {
        Interval {
            lo: self.lo,
            hi: self.hi,
        }
    }
}

/// Bound on exact same-row C(k-khat) only. Actual rounded output evaluation
/// requires its own assembly defect; this type does not issue that certificate.
#[derive(Clone, Copy, Debug)]
pub struct OutputContamination<'p, 'a, 'b> {
    problem: &'p AnalyticProblem<'a, 'b>,
    candidates: &'p [StageVector],
    kind: OutputKind,
    theta: Option<ThetaDomain>,
    coefficients: [Interval; MAX_STAGES],
    stages: usize,
    bound: f64,
    nonnegative_bound_operations: u64,
    dense_coefficient_interval_operations: u64,
}
impl<'p, 'a, 'b> OutputContamination<'p, 'a, 'b> {
    pub fn context(&self) -> &AttemptContext<'b> {
        self.problem.context
    }
    pub fn problem(&self) -> &'p AnalyticProblem<'a, 'b> {
        self.problem
    }
    pub fn candidates(&self) -> &'p [StageVector] {
        self.candidates
    }
    pub fn dense_coefficient_interval_operations(&self) -> u64 {
        self.dense_coefficient_interval_operations
    }
    pub fn kind(&self) -> OutputKind {
        self.kind
    }
    pub fn theta_domain(&self) -> Option<ThetaDomain> {
        self.theta
    }
    pub fn coefficients(&self) -> &[Interval] {
        &self.coefficients[..self.stages]
    }
    pub fn bound(&self) -> f64 {
        self.bound
    }
    pub fn nonnegative_bound_operations(&self) -> u64 {
        self.nonnegative_bound_operations
    }
    pub fn covers(&self, requested: ThetaDomain) -> Result<(), FailureReason> {
        let domain = self.theta.ok_or(FailureReason::ThetaDomainMismatch)?;
        if requested.lo < domain.lo || requested.hi > domain.hi {
            Err(FailureReason::ThetaDomainMismatch)
        } else {
            Ok(())
        }
    }
}
