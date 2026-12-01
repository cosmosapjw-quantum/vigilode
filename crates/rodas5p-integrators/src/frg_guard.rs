//! N04: fixed-attempt endpoint guard and opt-in protected-driver trace.
//! The exact numerical-stage comparison is not an ODE flow/LTE certificate.
use crate::frg_attempt::AttemptContext;
use crate::frg_stage_enclosure::StageEnclosure;
use crate::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveObservedIntegrationResult,
    AdaptiveStepConfig, KrylovState, OdeProblem, OutputSchedule, StepResult,
};
use rodas5p_core::{
    CoreError, CoreResult, LinearSolverConfig, WorkCounters,
    directed::{
        Interval, add_down, add_up, check_binary64_environment, div_down, div_up, mul_down, mul_up,
        sqrt_down, sqrt_up,
    },
    error_scale, error_scale_into, step_error_wrms,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardError {
    Shape,
    InvalidInput,
    Arithmetic,
    Context,
    ReadoutMismatch,
    ReportMismatch,
}
type G<T> = Result<T, GuardError>;
fn ar<T>(x: CoreResult<T>) -> G<T> {
    x.map_err(|_| GuardError::Arithmetic)
}
fn pt(x: f64) -> G<Interval> {
    ar(Interval::point(x))
}
fn finite(x: f64) -> G<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(GuardError::Arithmetic)
    }
}
fn valid(x: Interval) -> bool {
    x.lo.is_finite() && x.hi.is_finite() && x.lo <= x.hi
}
fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}
fn inflate(x: Interval, r: f64) -> G<Interval> {
    ar(x.add(ar(Interval::new(-r, r))?))
}
fn abs_box(x: Interval) -> Interval {
    Interval {
        lo: x.mig(),
        hi: x.mag(),
    }
}

// Monotone binary64 operations on a nonnegative box, with the driver's
// actual left-to-right sum and sqrt. An overflow in scale is not an accept.
fn scale_box(y0: f64, y: Interval, a: f64, r: f64, ieee: bool) -> G<Interval> {
    let m = abs_box(y);
    let lo = y0.abs().max(m.lo);
    let hi = y0.abs().max(m.hi);
    if ieee {
        return ar(Interval::new(finite(a + r * lo)?, finite(a + r * hi)?));
    }
    let l = ar(add_down(a, ar(mul_down(r, lo))?))?.max(0.);
    let u = finite(ar(add_up(a, ar(mul_up(r, hi))?))?)?;
    ar(Interval::new(l, u))
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormRange {
    pub lo: f64,
    pub hi: f64,
}
impl NormRange {
    pub fn action(self) -> Option<bool> {
        if self.hi <= 1. {
            Some(true)
        } else if self.lo > 1. {
            Some(false)
        } else {
            None
        }
    }
}
fn ratio(x: f64, s: f64, upper: bool, ieee: bool) -> G<f64> {
    if x == 0. {
        return Ok(0.);
    }
    if s == 0. {
        return Ok(f64::INFINITY);
    }
    if ieee {
        return Ok(x / s);
    }
    if upper {
        Ok(ar(div_up(x, s))?)
    } else {
        Ok(ar(div_down(x, s))?.max(0.))
    }
}
fn square(x: f64, upper: bool, ieee: bool) -> G<f64> {
    if x.is_infinite() {
        return Ok(x);
    }
    if ieee {
        return Ok(x * x);
    }
    if upper {
        Ok(ar(mul_up(x, x))?)
    } else {
        Ok(ar(mul_down(x, x))?.max(0.))
    }
}
fn sum(a: f64, b: f64, upper: bool, ieee: bool) -> G<f64> {
    if a.is_infinite() || b.is_infinite() {
        return Ok(f64::INFINITY);
    }
    if ieee {
        return Ok(a + b);
    }
    if upper {
        Ok(ar(add_up(a, b))?)
    } else {
        Ok(ar(add_down(a, b))?.max(0.))
    }
}
fn root_mean(x: f64, n: usize, upper: bool, ieee: bool) -> G<f64> {
    if x.is_infinite() {
        return Ok(x);
    }
    if ieee {
        return Ok((x / n as f64).sqrt());
    }
    if upper {
        ar(sqrt_up(ar(div_up(x, n as f64))?))
    } else {
        ar(sqrt_down(ar(div_down(x, n as f64))?.max(0.)))
    }
}
fn norm_box(e: &[Interval], s: &[Interval], ieee: bool) -> G<NormRange> {
    let (mut l, mut u) = (0., 0.);
    for (x, y) in e.iter().zip(s) {
        let a = abs_box(*x);
        // All-zero error gives zero even if the scale may be zero.
        // Nonzero error with identically zero scale gives infinity.
        l = sum(
            l,
            square(ratio(a.lo, y.hi, false, ieee)?, false, ieee)?,
            false,
            ieee,
        )?;
        u = sum(
            u,
            square(ratio(a.hi, y.lo, true, ieee)?, true, ieee)?,
            true,
            ieee,
        )?;
    }
    Ok(NormRange {
        lo: root_mean(l, e.len(), false, ieee)?,
        hi: root_mean(u, e.len(), true, ieee)?,
    })
}
/// Exact same-row reference formula around the actual stored scale as a
/// represented number. This is separate from the actual IEEE norm interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositiveBound {
    pub kappa_s: f64,
    pub rho: f64,
    pub center_real: NormRange,
    pub guard_radius: Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    PreservedAccept,
    PreservedReject,
    Overlap,
    Different,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuardResult {
    pub observed_error: f64,
    pub observed_accept: bool,
    pub exact_reference: NormRange,
    pub ieee_replay: NormRange,
    pub positive: Option<PositiveBound>,
    pub verdict: Verdict,
}
/// The selected protected outer driver's actual conjunction. Do not replace it
/// with a certificate verdict; diagnostics never change the numerical action.
pub fn actual_accepts(report_accepted: bool, error: f64, y: &[f64]) -> bool {
    report_accepted && error <= 1. && y.iter().all(|v| v.is_finite())
}
/// Conditional interval evaluator. The caller supplies valid boxes for the
/// exact reference and for possible machine endpoint/error values respectively.
/// This function alone does not certify that any model produced those boxes.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_boxes(
    y0: &[f64],
    observed_y: &[f64],
    observed_e: &[f64],
    report_accepted: bool,
    atol: &[f64],
    rtol: f64,
    exact_y: &[Interval],
    exact_e: &[Interval],
    machine_y: &[Interval],
    machine_e: &[Interval],
) -> G<GuardResult> {
    evaluate_boxes_impl(
        y0,
        observed_y,
        observed_e,
        report_accepted,
        atol,
        rtol,
        exact_y,
        exact_e,
        machine_y,
        machine_e,
        false,
    )
}
fn evaluate_boxes_impl(
    y0: &[f64],
    observed_y: &[f64],
    observed_e: &[f64],
    report_accepted: bool,
    atol: &[f64],
    rtol: f64,
    exact_y: &[Interval],
    exact_e: &[Interval],
    machine_y: &[Interval],
    machine_e: &[Interval],
    reuse_scale: bool,
) -> G<GuardResult> {
    ar(check_binary64_environment())?;
    let n = y0.len();
    if n == 0
        || n > 8
        || [
            observed_y.len(),
            observed_e.len(),
            exact_y.len(),
            exact_e.len(),
            machine_y.len(),
            machine_e.len(),
        ]
        .iter()
        .any(|&m| m != n)
        || !(atol.len() == 1 || atol.len() == n)
    {
        return Err(GuardError::Shape);
    }
    if !exact_y
        .iter()
        .chain(exact_e)
        .chain(machine_y)
        .chain(machine_e)
        .copied()
        .all(valid)
        || !observed_e.iter().all(|v| v.is_finite())
    {
        return Err(GuardError::InvalidInput);
    }
    let mut stack = [0.; 8];
    let owned;
    let sh: &[f64] = if reuse_scale {
        error_scale_into(y0, observed_y, atol, rtol, &mut stack[..n])
            .map_err(|_| GuardError::InvalidInput)?;
        &stack[..n]
    } else {
        owned = error_scale(y0, observed_y, atol, rtol).map_err(|_| GuardError::InvalidInput)?;
        &owned
    };
    let eh = ar(step_error_wrms(observed_e, sh))?;
    let action = actual_accepts(report_accepted, eh, observed_y);
    let mut rs = [Interval { lo: 0., hi: 0. }; 8];
    let mut ms = rs;
    for i in 0..n {
        let a = atol[if atol.len() == 1 { 0 } else { i }];
        rs[i] = scale_box(y0[i], exact_y[i], a, rtol, false)?;
        ms[i] = scale_box(y0[i], machine_y[i], a, rtol, true)?;
    }
    let exact = norm_box(exact_e, &rs[..n], false)?;
    let machine = norm_box(machine_e, &ms[..n], true)?;
    let positive = if sh.iter().all(|&s| s > 0.) {
        let mut k: f64 = 0.;
        let mut rho: f64 = 0.;
        let mut ce = [Interval { lo: 0., hi: 0. }; 8];
        let mut cs = ce;
        for i in 0..n {
            // Include scale construction roundoff in the difference from the
            // actually stored denominator, not merely rtol times main radius.
            let delta = ar(rs[i].sub(pt(sh[i])?))?.mag();
            k = k.max(finite(ar(div_up(delta, sh[i]))?)?);
            let ed = ar(exact_e[i].sub(pt(observed_e[i])?))?.mag();
            rho = rho.max(finite(ar(div_up(ed, sh[i]))?)?);
            ce[i] = pt(observed_e[i])?;
            cs[i] = pt(sh[i])?;
        }
        // rho is an infinity upper bound, hence also a WRMS upper bound.
        let center = norm_box(&ce[..n], &cs[..n], false)?;
        let radius = if k < 1. {
            let num = finite(ar(add_up(rho, finite(ar(mul_up(k, center.hi))?)?))?)?;
            Some(finite(ar(div_up(num, ar(add_down(1., -k))?))?)?)
        } else {
            None
        };
        Some(PositiveBound {
            kappa_s: k,
            rho,
            center_real: center,
            guard_radius: radius,
        })
    } else {
        None
    };
    // For the selected endpoint kernel, report.accepted is the ordinary
    // finite/error predicate, without force-accept. Other kernels require
    // distinct proof obligations and cannot be certified here.
    if report_accepted != (eh.is_finite() && eh <= 1.) {
        return Err(GuardError::ReportMismatch);
    }
    let verdict = if positive.is_some_and(|b| b.guard_radius.is_none()) {
        Verdict::Overlap
    } else {
        match machine.action() {
            Some(a) if a == action => {
                if a {
                    Verdict::PreservedAccept
                } else {
                    Verdict::PreservedReject
                }
            }
            Some(_) => Verdict::Different,
            None => Verdict::Overlap,
        }
    };
    Ok(GuardResult {
        observed_error: eh,
        observed_accept: action,
        exact_reference: exact,
        ieee_replay: machine,
        positive,
        verdict,
    })
}

// Enclose the actual floating readout loop for all rounded stages inside
// the stage boxes. Also independently enclose exact arithmetic on the
// computed candidate; the difference to the stored value is a direct
// assembly defect, not another copy of the stage defect.
fn rn_mul(a: f64, x: Interval) -> G<Interval> {
    let p = finite(a * x.lo)?;
    let q = finite(a * x.hi)?;
    ar(Interval::new(p.min(q), p.max(q)))
}
fn rn_add(a: Interval, b: Interval) -> G<Interval> {
    ar(Interval::new(finite(a.lo + b.lo)?, finite(a.hi + b.hi)?))
}
/// An enclosure-derived guard, distinct from a caller-supplied diagnostic box.
#[derive(Debug)]
pub struct BoundGuard<'g, 'p, 'a, 'b> {
    enclosure: &'g StageEnclosure<'p, 'a, 'b>,
    report: &'g StepResult,
    atol: f64,
    rtol: f64,
    result: GuardResult,
}
impl<'g, 'p, 'a, 'b> BoundGuard<'g, 'p, 'a, 'b> {
    pub fn result(&self) -> &GuardResult {
        &self.result
    }
    pub fn enclosure(&self) -> &'g StageEnclosure<'p, 'a, 'b> {
        self.enclosure
    }
    pub fn report(&self) -> &'g StepResult {
        self.report
    }
}
impl std::ops::Deref for BoundGuard<'_, '_, '_, '_> {
    type Target = GuardResult;
    fn deref(&self) -> &GuardResult {
        &self.result
    }
}

/// Bind the two actual N03 rows and supplied candidate bits to a StepResult.
/// The returned proof concerns the declared analytic problem, not equality
/// of an arbitrary native callback to that model. No history/grid claim.
pub fn certify<'g, 'p, 'a, 'b>(
    enclosure: &'g StageEnclosure<'p, 'a, 'b>,
    current: &AttemptContext<'_>,
    report: &'g StepResult,
    atol: f64,
    rtol: f64,
) -> G<BoundGuard<'g, 'p, 'a, 'b>> {
    certify_impl(enclosure, current, report, atol, rtol, false)
}
/// Same N04 proof with fixed-capacity scale scratch.
pub fn certify_reusing_scale<'g, 'p, 'a, 'b>(
    enclosure: &'g StageEnclosure<'p, 'a, 'b>,
    current: &AttemptContext<'_>,
    report: &'g StepResult,
    atol: f64,
    rtol: f64,
) -> G<BoundGuard<'g, 'p, 'a, 'b>> {
    certify_impl(enclosure, current, report, atol, rtol, true)
}
fn certify_impl<'g, 'p, 'a, 'b>(
    enclosure: &'g StageEnclosure<'p, 'a, 'b>,
    current: &AttemptContext<'_>,
    report: &'g StepResult,
    atol: f64,
    rtol: f64,
    reuse_scale: bool,
) -> G<BoundGuard<'g, 'p, 'a, 'b>> {
    ar(check_binary64_environment())?;
    if atol == 0. && rtol == 0. {
        return Err(GuardError::InvalidInput);
    }
    let ctx = enclosure.context();
    ctx.validate_current(current)
        .map_err(|_| GuardError::Context)?;
    let n = ctx.dimension();
    let s = ctx.tableau().stages();
    if report.t_old.to_bits() != ctx.t().to_bits()
        || report.h.to_bits() != ctx.h().to_bits()
        || report.t_new.to_bits() != (ctx.t() + ctx.h()).to_bits()
        || !same(&report.y_old, ctx.y0())
        || report.stages.len() != s
        || report.y_new.len() != n
        || report.error_vector.len() != n
        || report.certificate.is_some()
        || report.used_fallback
    {
        return Err(GuardError::ReportMismatch);
    }
    let candidates = enclosure.candidates();
    for j in 0..s {
        if !same(&report.stages[j], &candidates[j][..n]) {
            return Err(GuardError::ReadoutMismatch);
        }
    }
    let main = enclosure.main(current).map_err(|_| GuardError::Context)?;
    let embedded = enclosure
        .embedded(current)
        .map_err(|_| GuardError::Context)?;
    let mut ey = [Interval { lo: 0., hi: 0. }; 8];
    let mut ee = ey;
    let mut my = ey;
    let mut me = ey;
    for q in 0..n {
        let scale = ctx.state_metric().scales()[q];
        for (kind, coeff, bound, observed) in [
            (0, &ctx.tableau().b, main.bound(), report.y_new[q]),
            (
                1,
                &ctx.tableau().btilde,
                embedded.bound(),
                report.error_vector[q],
            ),
        ] {
            let mut exact = pt(0.)?;
            let mut machine = pt(0.)?;
            let mut stored = 0.;
            for j in 0..s {
                let k = candidates[j][q];
                let w = coeff[j];
                exact = ar(exact.add(ar(pt(k)?.scale(w))?))?;
                stored += w * k;
                let rad = finite(ar(mul_up(scale, enclosure.stage_radii()[j]))?)?;
                machine = rn_add(machine, rn_mul(w, inflate(pt(k)?, rad)?)?)?;
            }
            if kind == 0 {
                exact = ar(exact.add(pt(ctx.y0()[q])?))?;
                machine = rn_add(pt(ctx.y0()[q])?, machine)?;
                stored = ctx.y0()[q] + stored;
            }
            if stored.to_bits() != observed.to_bits() {
                return Err(GuardError::ReadoutMismatch);
            }
            let ref_box = inflate(exact, finite(ar(mul_up(scale, bound))?)?)?;
            if kind == 0 {
                ey[q] = ref_box;
                my[q] = machine;
            } else {
                ee[q] = ref_box;
                me[q] = machine;
            }
        }
    }
    let out = evaluate_boxes_impl(
        ctx.y0(),
        &report.y_new,
        &report.error_vector,
        report.accepted,
        &[atol],
        rtol,
        &ey[..n],
        &ee[..n],
        &my[..n],
        &me[..n],
        reuse_scale,
    )?;
    if out.observed_error.to_bits() != report.error_norm.to_bits() {
        return Err(GuardError::ReportMismatch);
    }
    Ok(BoundGuard {
        enclosure,
        report,
        atol,
        rtol,
        result: out,
    })
}

/// Full selected controller state (including fields skipped by serde), actual
/// recycle value, physical state, output cursor and charged work. No additional
/// epoch callback is invoked; external model epoch is not certified by this trace.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceState {
    pub t: f64,
    pub y: Vec<f64>,
    pub h: f64,
    pub controller: AdaptiveControllerState,
    pub recycle: Option<KrylovState>,
    pub output_cursor: usize,
    pub output_clipped: usize,
    pub work: WorkCounters,
    pub internal_steps: usize,
    pub attempts: usize,
}
#[derive(Clone, Debug)]
pub struct AttemptTransition {
    pub before: TraceState,
    pub requested_h: f64,
    pub trial_h: f64,
    pub clipped: bool,
    pub report: Option<StepResult>,
    pub accepted: Option<bool>,
    pub failure: Option<AdaptiveFailureKind>,
    pub terminal: bool,
    pub after: Option<TraceState>,
}
#[derive(Debug)]
pub struct TraceRun {
    pub name: String,
    pub span: (f64, f64),
    pub initial_state: Vec<f64>,
    pub linear: LinearSolverConfig,
    pub adaptive: AdaptiveStepConfig,
    pub output_times: Vec<f64>,
    pub epoch_declared: bool,
}
#[derive(Debug)]
pub struct AttemptTrace {
    run: Option<TraceRun>,
    termination: Option<String>,
    records: Vec<AttemptTransition>,
    limit: usize,
    omitted: usize,
}
impl AttemptTrace {
    pub fn new(limit: usize) -> CoreResult<Self> {
        if limit == 0 || limit > 32 {
            return Err(CoreError::InvalidInput("N04 trace capacity 1..32".into()));
        }
        Ok(Self {
            run: None,
            termination: None,
            records: Vec::with_capacity(limit),
            limit,
            omitted: 0,
        })
    }
    pub fn run(&self) -> Option<&TraceRun> {
        self.run.as_ref()
    }
    pub fn termination(&self) -> Option<&str> {
        self.termination.as_deref()
    }
    pub fn records(&self) -> &[AttemptTransition] {
        &self.records
    }
    pub fn omitted(&self) -> usize {
        self.omitted
    }
    pub(crate) fn begin(
        &mut self,
        before: impl FnOnce() -> TraceState,
        requested_h: f64,
        trial_h: f64,
        clipped: bool,
    ) -> Option<usize> {
        if self.records.len() == self.limit {
            self.omitted += 1;
            return None;
        }
        let i = self.records.len();
        self.records.push(AttemptTransition {
            before: before(),
            requested_h,
            trial_h,
            clipped,
            report: None,
            accepted: None,
            failure: None,
            terminal: false,
            after: None,
        });
        Some(i)
    }
    pub(crate) fn report(
        &mut self,
        i: Option<usize>,
        report: Option<&StepResult>,
        accepted: Option<bool>,
        failure: Option<AdaptiveFailureKind>,
    ) {
        if let Some(i) = i {
            let r = &mut self.records[i];
            r.report = report.cloned();
            r.accepted = accepted;
            r.failure = failure;
        }
    }
    pub(crate) fn finish(&mut self, i: Option<usize>, after: TraceState, terminal: bool) {
        if let Some(i) = i {
            let r = &mut self.records[i];
            r.after = Some(after);
            r.terminal = terminal;
        }
    }
}
/// Same protected driver with a bounded, caller-owned observational trace.
/// The ordinary entrypoints do not allocate or execute this capture.
pub fn integrate_traced(
    problem: &OdeProblem,
    t_span: (f64, f64),
    y0: &[f64],
    linear: &LinearSolverConfig,
    adaptive: &AdaptiveStepConfig,
    output: &OutputSchedule,
    trace: &mut AttemptTrace,
) -> CoreResult<AdaptiveObservedIntegrationResult> {
    if trace.run.is_some() || problem.dimension > 8 || adaptive.max_attempts > 32 {
        return Err(CoreError::InvalidInput(
            "N04 trace is single-use; dimension <=8 and max_attempts <=32".into(),
        ));
    }
    trace.run = Some(TraceRun {
        name: problem.name.clone(),
        span: t_span,
        initial_state: y0.to_vec(),
        linear: linear.clone(),
        adaptive: adaptive.clone(),
        output_times: output.times().to_vec(),
        epoch_declared: problem.frg_has_model_epoch(),
    });
    let result = crate::integrate::sequential_matrix_free_adaptive_inner(
        problem,
        t_span,
        y0,
        linear,
        adaptive,
        output,
        rodas5p_krylov::ResidualAccounting::DEFAULT,
        None,
        Some(trace),
    );
    trace.termination = Some(match &result {
        Ok(r) => r.observed.message.clone(),
        Err(e) => e.to_string(),
    });
    result
}
/// Selected post-attempt control actions, not all internal powf/clamp paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedAction {
    AcceptUnclipped,
    AcceptSliver,
    AcceptInformativeLower,
    AcceptInformativeRestore,
    RejectFinite,
    RejectNonfinite,
}
pub fn conditional_action_range(
    accepted: bool,
    clipped: bool,
    requested: f64,
    trial: f64,
    err: NormRange,
) -> Option<SelectedAction> {
    use SelectedAction::*;
    if err.lo.is_nan()
        || err.hi.is_nan()
        || err.lo < 0.
        || err.hi < err.lo
        || !requested.is_finite()
        || !trial.is_finite()
        || requested <= 0.
        || trial <= 0.
    {
        return None;
    }
    if !accepted {
        return if err.hi.is_finite() {
            Some(RejectFinite)
        } else if err.lo == f64::INFINITY {
            Some(RejectNonfinite)
        } else {
            None
        };
    }
    if !err.hi.is_finite() || err.lo < 0. || err.hi > 1. {
        return None;
    }
    if !clipped {
        return Some(AcceptUnclipped);
    }
    let ratio = trial / requested;
    if !ratio.is_finite() || ratio <= 0. {
        return None;
    }
    if ratio < crate::CLIPPED_SAMPLE_INFORMATIVE_RATIO {
        return Some(AcceptSliver);
    }
    let multiplier = ratio.powf(-(crate::RODAS5P_ESTIMATOR_ORDER as f64));
    if !multiplier.is_finite() {
        return None;
    }
    // ratio is the same fixed represented value used by the actual driver.
    // The product is monotone in the nonnegative binary64 error.
    let (lo, hi) = (err.lo * multiplier, err.hi * multiplier);
    if lo > 1. {
        Some(AcceptInformativeLower)
    } else if hi <= 1. {
        Some(AcceptInformativeRestore)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectedActionEvidence {
    pub observed: SelectedAction,
    pub enclosed: Option<SelectedAction>,
    pub preserved: bool,
    /// Present only after a singleton error with identical bits and an actual
    /// deterministic controller replay (same inputs/history/configuration).
    /// Does not prove future solver/model/grid equivalence.
    pub next_h_if_same_inputs: Option<f64>,
}
/// Bind the enclosure-derived evidence to an actually recorded report and
/// configured driver. Rejected solve failures have no such stage evidence.
pub fn selected_action(
    bound: &BoundGuard<'_, '_, '_, '_>,
    trace: &AttemptTrace,
    index: usize,
) -> G<SelectedActionEvidence> {
    let run = trace.run().ok_or(GuardError::Context)?;
    let row = trace.records().get(index).ok_or(GuardError::Context)?;
    let after = row.after.as_ref().ok_or(GuardError::Context)?;
    let report = row.report.as_ref().ok_or(GuardError::Context)?;
    if row.terminal
        || !std::ptr::eq(report, bound.report)
        || run.adaptive.atol.to_bits() != bound.atol.to_bits()
        || run.adaptive.rtol.to_bits() != bound.rtol.to_bits()
        || row.trial_h.to_bits() != report.h.to_bits()
        || row.before.t.to_bits() != report.t_old.to_bits()
        || !same(&row.before.y, &report.y_old)
        || row.accepted != Some(bound.observed_accept)
    {
        return Err(GuardError::ReportMismatch);
    }
    let observed = conditional_action_range(
        bound.observed_accept,
        row.clipped,
        row.requested_h,
        row.trial_h,
        NormRange {
            lo: bound.observed_error,
            hi: bound.observed_error,
        },
    )
    .ok_or(GuardError::ReportMismatch)?;
    let enclosed = match bound.verdict {
        Verdict::PreservedAccept => conditional_action_range(
            true,
            row.clipped,
            row.requested_h,
            row.trial_h,
            bound.ieee_replay,
        ),
        Verdict::PreservedReject => conditional_action_range(
            false,
            row.clipped,
            row.requested_h,
            row.trial_h,
            bound.ieee_replay,
        ),
        _ => None,
    };
    let preserved = enclosed == Some(observed);
    let next_h_if_same_inputs = if preserved
        && bound.ieee_replay.lo.to_bits() == bound.observed_error.to_bits()
        && bound.ieee_replay.hi.to_bits() == bound.observed_error.to_bits()
    {
        let mut replay = row.before.controller.clone();
        let next = crate::rodas_next_step_after_attempt(
            &mut replay,
            &run.adaptive,
            row.requested_h,
            row.trial_h,
            bound.observed_error,
            bound.observed_accept,
            row.clipped,
        )
        .map_err(|_| GuardError::ReportMismatch)?;
        if replay != after.controller || next.to_bits() != after.h.to_bits() {
            return Err(GuardError::ReportMismatch);
        }
        Some(next)
    } else {
        None
    };
    Ok(SelectedActionEvidence {
        observed,
        enclosed,
        preserved,
        next_h_if_same_inputs,
    })
}
