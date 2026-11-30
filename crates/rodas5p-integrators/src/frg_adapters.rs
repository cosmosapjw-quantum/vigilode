//! N10 opt-in scalar prototypes. A nonlinear chart defect is not a
//! physical event, and a first-order event derivative is not an error bound.
//! Exact represented inputs, fixed charts, no production driver mutation.
use rodas5p_core::{
    CoreResult,
    directed::{Interval, add_up, check_binary64_environment, exp_interval, mul_up},
    frg_connection::{Space, Stamp},
    nonnormal_observers::interval_sqrt,
};
type G<T> = Result<T, Failure>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Unsupported,
    WrongCategory,
    StaleContext,
    SpaceMismatch,
    Domain,
    Nonfinite,
    Arithmetic,
    MissingCurvature,
    Shift,
    Transversality,
    SameEvent,
    MissingRemainder,
    InexactStart,
}
fn ar<T>(x: CoreResult<T>) -> G<T> {
    x.map_err(|_| Failure::Arithmetic)
}
fn finite(x: f64) -> G<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(Failure::Nonfinite)
    }
}
fn valid(x: Interval) -> G<Interval> {
    if x.lo.is_finite() && x.hi.is_finite() && x.lo <= x.hi {
        Ok(x)
    } else {
        Err(Failure::Arithmetic)
    }
}
fn p(x: f64) -> G<Interval> {
    finite(x)?;
    ar(Interval::point(x))
}
fn add(a: Interval, b: Interval) -> G<Interval> {
    valid(ar(a.add(b))?)
}
fn sub(a: Interval, b: Interval) -> G<Interval> {
    valid(ar(a.sub(b))?)
}
fn mul(a: Interval, b: Interval) -> G<Interval> {
    valid(ar(a.mul(b))?)
}
fn div(a: Interval, b: Interval) -> G<Interval> {
    valid(ar(a.div(b))?)
}
fn sq(a: Interval) -> G<Interval> {
    mul(a, a)
}
fn contains(a: Interval, b: Interval) -> bool {
    a.lo <= b.lo && b.hi <= a.hi
}
fn current(stored: Stamp, now: Stamp) -> G<()> {
    if stored != now {
        Err(Failure::StaleContext)
    } else {
        ar(check_binary64_environment())
    }
}
fn expbox(x: Interval) -> G<Interval> {
    if x.mag() > 16. {
        return Err(Failure::Domain);
    }
    valid(ar(Interval::new(
        ar(exp_interval(x.lo))?.lo,
        ar(exp_interval(x.hi))?.hi,
    ))?)
}
/// Two sealed fields, not arbitrary callbacks. The coordinate map is q(y)=y^2
/// on the positive branch and the transformed field is derived, not supplied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Decay { lambda: f64 },
    Translation,
}
#[derive(Clone, Copy, Debug)]
pub struct SquareChart {
    source: Space,
    target: Space,
    domain: Interval,
    stamp: Stamp,
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct CoordinateWork {
    pub source_rhs: u64,
    pub target_rhs: u64,
    pub source_jacobian: u64,
    pub curvature_terms: u64,
    pub shifted_scalar_solves: u64,
    pub analytic_flow_witnesses: u64,
}
#[derive(Clone, Copy, Debug)]
pub struct CoordinateResult {
    /// Exact-real same-start, exact-J Rosenbrock-Euler numerical maps.
    pub defect: Interval,
    pub source_step: Interval,
    pub target_step: Interval,
    pub source_readout: Interval,
    pub exact_flow_source: Interval,
    pub exact_flow_readout: Interval,
    pub similarity: Interval,
    pub curvature: Interval,
    pub transformed_jacobian: Interval,
    pub source_denominator: Interval,
    pub target_denominator: Interval,
    /// Actual rounded scalar prototype maps, not RODAS5P.
    pub stored_source: f64,
    pub stored_target: f64,
    pub stored_defect: f64,
    pub stored_vector_readout_defect: Interval,
    pub evaluation_defect: Interval,
    pub reference_step_discrepancy: Interval,
    pub source_flow_defect: Interval,
    pub target_flow_defect: Interval,
    pub readout_lipschitz_upper: f64,
    pub connection_majorant: f64,
    pub work: CoordinateWork,
    chart: SquareChart,
}
impl CoordinateResult {
    pub fn output_space(&self) -> Space {
        self.chart.target
    }
    pub fn source_space(&self) -> Space {
        self.chart.source
    }
    pub fn stamp(&self) -> Stamp {
        self.chart.stamp
    }
}
impl SquareChart {
    pub fn new(source: Space, target: Space, domain: Interval, stamp: Stamp) -> G<Self> {
        ar(check_binary64_environment())?;
        if source.metric.len() != 1 || target.metric.len() != 1 || source.id == target.id {
            return Err(Failure::SpaceMismatch);
        }
        valid(domain)?;
        if domain.lo <= 0. || domain.lo >= domain.hi {
            return Err(Failure::Domain);
        }
        Ok(Self {
            source,
            target,
            domain,
            stamp,
        })
    }
    pub fn compare(
        &self,
        now: Stamp,
        field: Field,
        y: f64,
        h: f64,
        curvature: bool,
    ) -> G<CoordinateResult> {
        current(self.stamp, now)?;
        if !curvature {
            return Err(Failure::MissingCurvature);
        }
        let y0 = p(y)?;
        let hh = p(h)?;
        if h < 0. || !contains(self.domain, y0) {
            return Err(Failure::Domain);
        }
        // A represented same-start contract. Never silently round q(y) and
        // call a different transformed initial value an identical input.
        let z = sq(y0)?;
        let z0 = finite(y * y)?;
        if z.lo != z0 || z.hi != z0 {
            return Err(Failure::InexactStart);
        }
        let one = p(1.)?;
        let two = p(2.)?;
        let (fy, jy, jc, flow, fy_point, jy_point, jc_point) = match field {
            Field::Decay { lambda } => {
                let ll = p(lambda)?;
                if lambda > 0. {
                    return Err(Failure::Unsupported);
                }
                let fy = mul(ll, y0)?;
                (
                    fy,
                    ll,
                    ll,
                    mul(y0, expbox(mul(hh, ll)?)?)?,
                    finite(lambda * y)?,
                    lambda,
                    lambda,
                )
            }
            Field::Translation => (
                one,
                p(0.)?,
                div(one, y0)?,
                add(y0, hh)?,
                1.,
                0.,
                finite(1. / y)?,
            ),
        };
        // Dq f; Dg = (Dq Df + D²q[f,.]) / Dq.
        // For decay, curvature=lambda; translation, curvature=1/y.
        let gz = mul(mul(two, y0)?, fy)?;
        let jz = add(jy, jc)?;
        let ds = sub(one, mul(hh, jy)?)?;
        let dt = sub(one, mul(hh, jz)?)?;
        if ds.lo <= 0. || dt.lo <= 0. {
            return Err(Failure::Shift);
        }
        let source = add(y0, div(mul(hh, fy)?, ds)?)?;
        let target = add(z, div(mul(hh, gz)?, dt)?)?;
        if source.lo <= 0. || target.lo <= 0. || flow.lo <= 0. {
            return Err(Failure::Domain);
        }
        // Both numerical endpoints and continuous monotone flow lie in the
        // declared positive chart; transformed chart is its square image.
        let tz = valid(ar(interval_sqrt(target))?)?;
        if !contains(self.domain, source)
            || !contains(self.domain, tz)
            || !contains(self.domain, flow)
        {
            return Err(Failure::Domain);
        }
        let source_readout = sq(source)?;
        let defect = sub(source_readout, target)?;
        let fs = finite(y + h * fy_point / (1. - h * jy_point))?;
        let gt = finite(2. * y * fy_point)?;
        let ft = finite(z0 + h * gt / (1. - h * (jy_point + jc_point)))?;
        if fs <= 0.
            || ft <= 0.
            || !contains(self.domain, p(fs)?)
            || !contains(self.domain, valid(ar(interval_sqrt(p(ft)?))?)?)
        {
            return Err(Failure::Domain);
        }
        let stored = finite(fs * fs - ft)?;
        let stored_vector_readout_defect = sub(sq(p(fs)?)?, p(ft)?)?;
        let evaluation_defect = sub(stored_vector_readout_defect, p(stored)?)?;
        let reference_step_discrepancy = sub(defect, stored_vector_readout_defect)?;
        let exact_flow_readout = sq(flow)?;
        let source_flow_defect = sub(source, flow)?;
        let target_flow_defect = sub(target, exact_flow_readout)?;
        let readout_lipschitz_upper = finite(ar(mul_up(2., source.hi.max(flow.hi)))?)?;
        let connection_majorant = finite(ar(add_up(
            finite(ar(mul_up(
                readout_lipschitz_upper,
                source_flow_defect.mag(),
            ))?)?,
            target_flow_defect.mag(),
        ))?)?;

        Ok(CoordinateResult {
            defect,
            source_step: source,
            target_step: target,
            source_readout,
            exact_flow_source: flow,
            exact_flow_readout,
            similarity: jy,
            curvature: jc,
            transformed_jacobian: jz,
            source_denominator: ds,
            target_denominator: dt,
            stored_source: fs,
            stored_target: ft,
            stored_defect: stored,
            stored_vector_readout_defect,
            evaluation_defect,
            reference_step_discrepancy,
            source_flow_defect,
            target_flow_defect,
            readout_lipschitz_upper,
            connection_majorant,
            work: CoordinateWork {
                source_rhs: 1,
                target_rhs: 1,
                source_jacobian: 1,
                curvature_terms: 1,
                shifted_scalar_solves: 2,
                analytic_flow_witnesses: 1,
            },
            chart: *self,
        })
    }
}
/// Explicit category boundary. No algorithmic guard can mint a physical
/// event derivative through this API.
#[derive(Clone, Copy, Debug)]
pub enum Transition<'a> {
    AlgorithmicTransition,
    PhysicalEvent(&'a Crossing),
}
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    space: Space,
    stamp: Stamp,
    a: f64,
    b: f64,
    t: f64,
    neighborhood: Interval,
    margin: f64,
    event_time: Interval,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum DerivativeStatus {
    DerivativeOnly,
}
#[derive(Clone, Copy, Debug)]
pub struct EventDerivative {
    status: DerivativeStatus,
    stamp: Stamp,
    space: Space,
    denominator: Interval,
    margin: f64,
    event_time: Interval,
    reset_jacobian: Interval,
    time_sensitivity: Interval,
    saltation: Interval,
    dual_minus: Interval,
    crossing: Crossing,
    dual_plus: f64,
}
impl EventDerivative {
    pub fn status(&self) -> DerivativeStatus {
        self.status
    }
    pub fn stamp(&self) -> Stamp {
        self.stamp
    }
    pub fn space(&self) -> Space {
        self.space
    }
    pub fn denominator(&self) -> Interval {
        self.denominator
    }
    pub fn margin(&self) -> f64 {
        self.margin
    }
    pub fn event_time(&self) -> Interval {
        self.event_time
    }
    pub fn reset_jacobian(&self) -> Interval {
        self.reset_jacobian
    }
    pub fn time_sensitivity(&self) -> Interval {
        self.time_sensitivity
    }
    pub fn saltation(&self) -> Interval {
        self.saltation
    }
    pub fn dual_minus(&self) -> Interval {
        self.dual_minus
    }
    /// A derivative receipt alone cannot be consumed as a finite-error bound.
    pub fn require_finite_error(&self) -> G<()> {
        Err(Failure::MissingRemainder)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum FiniteStatus {
    ExactAffineSameEventNeighborhood,
}
/// Distinct producer/type; explicit verified zero remainder for this affine
/// endpoint map only. No public constructor from a derivative receipt.
#[derive(Clone, Copy, Debug)]
pub struct FiniteEvent {
    status: FiniteStatus,
    stamp: Stamp,
    base: Interval,
    perturbed: Interval,
    time_difference: Interval,
    endpoint_difference: Interval,
    linear_transport: Interval,
    remainder: Interval,
    goal_difference: Interval,
    crossing: Crossing,
    initial: f64,
    perturbation: f64,
    dual_plus: f64,
}
impl FiniteEvent {
    pub fn status(&self) -> FiniteStatus {
        self.status
    }
    pub fn stamp(&self) -> Stamp {
        self.stamp
    }
    pub fn base_endpoint(&self) -> Interval {
        self.base
    }
    pub fn perturbed_endpoint(&self) -> Interval {
        self.perturbed
    }
    pub fn time_difference(&self) -> Interval {
        self.time_difference
    }
    pub fn endpoint_difference(&self) -> Interval {
        self.endpoint_difference
    }
    pub fn linear_transport(&self) -> Interval {
        self.linear_transport
    }
    pub fn remainder(&self) -> Interval {
        self.remainder
    }
    pub fn goal_difference(&self) -> Interval {
        self.goal_difference
    }
}
impl Crossing {
    /// x'=a before x=0, x'=b after, identity reset, one event.
    /// Every x0 in the declared closed neighborhood must hit strictly
    /// between t=0 and T, with positive velocities on both sides.
    pub fn bind(
        space: Space,
        stamp: Stamp,
        a: f64,
        b: f64,
        t: f64,
        neighborhood: Interval,
        margin: f64,
    ) -> G<Self> {
        ar(check_binary64_environment())?;
        if space.metric.len() != 1 {
            return Err(Failure::SpaceMismatch);
        }
        let aa = p(a)?;
        p(b)?;
        p(t)?;
        p(margin)?;
        valid(neighborhood)?;
        if margin <= 0. || a < margin || a <= 0. {
            return Err(Failure::Transversality);
        }
        if b <= 0. || t <= 0. || neighborhood.lo >= neighborhood.hi || neighborhood.hi >= 0. {
            return Err(Failure::SameEvent);
        }
        let event_time = div(-neighborhood, aa)?;
        if event_time.lo <= 0. || event_time.hi >= t {
            return Err(Failure::SameEvent);
        }
        Ok(Self {
            space,
            stamp,
            a,
            b,
            t,
            neighborhood,
            margin,
            event_time,
        })
    }
    fn endpoint(&self, x: Interval) -> G<Interval> {
        if !contains(self.neighborhood, x) {
            return Err(Failure::SameEvent);
        }
        mul(p(self.b)?, add(p(self.t)?, div(x, p(self.a)?)?)?)
    }
    pub fn neighborhood(&self) -> Interval {
        self.neighborhood
    }
    pub fn finite_transport(
        &self,
        now: Stamp,
        x0: f64,
        delta: f64,
        dual_plus: f64,
    ) -> G<FiniteEvent> {
        current(self.stamp, now)?;
        let x = p(x0)?;
        let perturbation = delta;
        let delta = p(delta)?;
        let pert = add(x, delta)?;
        let base = self.endpoint(x)?;
        let perturbed = self.endpoint(pert)?;
        let xi = div(p(self.b)?, p(self.a)?)?;
        let linear = mul(xi, delta)?;
        // Independent endpoint difference and exact affine transport are
        // both enclosures; intersect without silently replacing empty.
        let direct = sub(perturbed, base)?;
        let lo = direct.lo.max(linear.lo);
        let hi = direct.hi.min(linear.hi);
        if lo > hi {
            return Err(Failure::Arithmetic);
        }
        let endpoint_difference = valid(ar(Interval::new(lo, hi))?)?;
        Ok(FiniteEvent {
            status: FiniteStatus::ExactAffineSameEventNeighborhood,
            stamp: self.stamp,
            base,
            perturbed,
            time_difference: div(-delta, p(self.a)?)?,
            endpoint_difference,
            linear_transport: linear,
            remainder: p(0.)?,
            goal_difference: mul(p(dual_plus)?, endpoint_difference)?,
            crossing: *self,
            initial: x0,
            perturbation,
            dual_plus,
        })
    }
}
pub fn event_derivative(
    now: Stamp,
    transition: Transition<'_>,
    dual_plus: f64,
) -> G<EventDerivative> {
    let c = match transition {
        Transition::AlgorithmicTransition => return Err(Failure::WrongCategory),
        Transition::PhysicalEvent(c) => c,
    };
    current(c.stamp, now)?;
    let one = p(1.)?;
    let a = p(c.a)?;
    let b = p(c.b)?;
    // g_t=0, g_x=1, R_x=1, R_t=0. Positive orientation g=x.
    let d = a;
    let xi = add(one, div(sub(b, a)?, d)?)?;
    let direct = div(b, a)?;
    let lo = xi.lo.max(direct.lo);
    let hi = xi.hi.min(direct.hi);
    if lo > hi {
        return Err(Failure::Arithmetic);
    }
    let saltation = valid(ar(Interval::new(lo, hi))?)?;
    Ok(EventDerivative {
        status: DerivativeStatus::DerivativeOnly,
        stamp: c.stamp,
        space: c.space,
        denominator: d,
        margin: c.margin,
        event_time: c.event_time,
        reset_jacobian: one,
        time_sensitivity: div(-one, d)?,
        saltation,
        dual_minus: mul(saltation, p(dual_plus)?)?,
        crossing: *c,
        dual_plus,
    })
}

fn bounds(x: Interval) -> [f64; 2] {
    [x.lo, x.hi]
}
#[derive(serde::Serialize)]
struct CrossingRecord {
    stamp: [u64; 5],
    space_id: u64,
    unit_id: u64,
    metric_scale: f64,
    a: f64,
    b: f64,
    terminal_time: f64,
    neighborhood: [f64; 2],
    margin: f64,
    event_time: [f64; 2],
    guard: &'static str,
    reset: &'static str,
    event_count: u64,
}
impl From<Crossing> for CrossingRecord {
    fn from(c: Crossing) -> Self {
        let s = c.stamp;
        Self {
            stamp: [s.run, s.attempt, s.stage, s.iterate, s.epoch],
            space_id: c.space.id,
            unit_id: c.space.units,
            metric_scale: c.space.metric.scales()[0],
            a: c.a,
            b: c.b,
            terminal_time: c.t,
            neighborhood: bounds(c.neighborhood),
            margin: c.margin,
            event_time: bounds(c.event_time),
            guard: "x=0; increasing crossing",
            reset: "identity; one mode switch",
            event_count: 1,
        }
    }
}
/// Only Serialize is implemented. There is no deserialization path that can
/// manufacture a finite-event certificate from a point derivative.
#[derive(serde::Serialize)]
pub struct DerivativeRecord {
    status: DerivativeStatus,
    finite_error_certificate: bool,
    crossing: CrossingRecord,
    denominator: [f64; 2],
    reset_jacobian: [f64; 2],
    time_sensitivity: [f64; 2],
    saltation: [f64; 2],
    dual_plus: f64,
    dual_minus: [f64; 2],
}
impl EventDerivative {
    pub fn receipt(&self) -> DerivativeRecord {
        DerivativeRecord {
            status: self.status,
            finite_error_certificate: false,
            crossing: self.crossing.into(),
            denominator: bounds(self.denominator),
            reset_jacobian: bounds(self.reset_jacobian),
            time_sensitivity: bounds(self.time_sensitivity),
            saltation: bounds(self.saltation),
            dual_plus: self.dual_plus,
            dual_minus: bounds(self.dual_minus),
        }
    }
}
#[derive(serde::Serialize)]
pub struct FiniteRecord {
    status: FiniteStatus,
    finite_error_certificate: bool,
    crossing: CrossingRecord,
    initial: f64,
    perturbation: f64,
    dual_plus: f64,
    base: [f64; 2],
    perturbed: [f64; 2],
    time_difference: [f64; 2],
    endpoint_difference: [f64; 2],
    linear_transport: [f64; 2],
    remainder: [f64; 2],
    goal_difference: [f64; 2],
    remainder_proof: &'static str,
}
impl FiniteEvent {
    pub fn receipt(&self) -> FiniteRecord {
        FiniteRecord {
            status: self.status,
            finite_error_certificate: true,
            crossing: self.crossing.into(),
            initial: self.initial,
            perturbation: self.perturbation,
            dual_plus: self.dual_plus,
            base: bounds(self.base),
            perturbed: bounds(self.perturbed),
            time_difference: bounds(self.time_difference),
            endpoint_difference: bounds(self.endpoint_difference),
            linear_transport: bounds(self.linear_transport),
            remainder: bounds(self.remainder),
            goal_difference: bounds(self.goal_difference),
            remainder_proof: "Exact affine endpoint b(T+x0/a) on the analytically isolated same-event neighborhood; Hessian zero.",
        }
    }
}
