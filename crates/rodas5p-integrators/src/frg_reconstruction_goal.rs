//! N09: complete continuous residual path for bounded analytic scalar/2x2
//! systems. No stage/LTE addend, arbitrary interval provider or event reset.
use crate::{
    DenseSegmentWork, Rodas5pQuarticSegment, scalar_linear_problem,
    sequential_matrix_free_step_with_inner_forcing,
};
use rodas5p_core::{
    CoreResult, LinearSolverConfig, WorkCounters,
    directed::{
        Interval, add_up, check_binary64_environment, div_up, exp_interval, mul_up, sqrt_up,
    },
    nonnormal_observers::{
        ValidatedSlabEnclosureObserver, enclose_jump_factor_2x2, enclose_slab_mu_2x2,
    },
};
const Z: Interval = Interval { lo: 0., hi: 0. };
type V = [Interval; 2];
type M = [[Interval; 2]; 2];
type R<T> = Result<T, Failure>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Shape,
    Arithmetic,
    Nonfinite,
    SampleOnly,
    DuplicateStagePath,
    MetricPath,
    MissingJump,
    MissingMetricJump,
    Grid,
    TubeOutsideDomain,
    TubeNotStrict,
    NativeStep,
    DenseBinding,
    ResourceCap,
}
fn ar<T>(x: CoreResult<T>) -> R<T> {
    x.map_err(|_| Failure::Arithmetic)
}
fn valid(x: Interval) -> R<Interval> {
    if x.lo.is_finite() && x.hi.is_finite() && x.lo <= x.hi {
        Ok(x)
    } else {
        Err(Failure::Arithmetic)
    }
}
fn f(x: f64) -> R<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(Failure::Nonfinite)
    }
}
fn p(x: f64) -> R<Interval> {
    ar(Interval::point(x))
}
fn iv(a: f64, b: f64) -> R<Interval> {
    ar(Interval::new(a, b))
}
fn add(a: Interval, b: Interval) -> R<Interval> {
    valid(ar(a.add(b))?)
}
fn sub(a: Interval, b: Interval) -> R<Interval> {
    valid(ar(a.sub(b))?)
}
fn mul(a: Interval, b: Interval) -> R<Interval> {
    valid(ar(a.mul(b))?)
}
fn div(a: Interval, b: Interval) -> R<Interval> {
    valid(ar(a.div(b))?)
}
fn sc(a: Interval, b: f64) -> R<Interval> {
    mul(a, p(b)?)
}
fn up(a: f64, b: f64) -> R<f64> {
    f(ar(add_up(a, b))?)
}
fn times(a: f64, b: f64) -> R<f64> {
    f(ar(mul_up(a, b))?)
}
fn quo(a: f64, b: f64) -> R<f64> {
    f(ar(div_up(a, b))?)
}
fn sqrt(x: f64) -> R<f64> {
    f(ar(sqrt_up(x))?)
}
fn exp(x: f64) -> R<Interval> {
    if !x.is_finite() || x.abs() > 16. {
        return Err(Failure::Arithmetic);
    }
    valid(ar(exp_interval(x))?)
}
fn exp_box(x: Interval) -> R<Interval> {
    iv(exp(x.lo)?.lo, exp(x.hi)?.hi)
}
fn norm(x: V) -> R<f64> {
    sqrt(up(
        times(x[0].mag(), x[0].mag())?,
        times(x[1].mag(), x[1].mag())?,
    )?)
}
fn point(x: [f64; 2]) -> R<V> {
    Ok([p(x[0])?, p(x[1])?])
}
fn diff(a: V, b: V) -> R<V> {
    Ok([sub(a[0], b[0])?, sub(a[1], b[1])?])
}
fn dot(a: V, b: V) -> R<Interval> {
    add(mul(a[0], b[0])?, mul(a[1], b[1])?)
}
fn mid(x: Interval) -> R<f64> {
    f(x.lo * 0.5 + x.hi * 0.5)
}
fn sym(a: f64) -> R<Interval> {
    iv(-a, a)
}
fn diag(x: Interval) -> M {
    [[x, Z], [Z, x]]
}
fn horner(q: &[Interval], x: Interval) -> R<Interval> {
    let mut v = Z;
    for c in q.iter().rev() {
        v = add(mul(v, x)?, *c)?;
    }
    Ok(v)
}
/// Sealed polynomial vector field f(x)=Ax+b+(a*x_0^2,0). The scalar
/// case is embedded in an invariant 2D subspace with an unforced spectator.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub matrix: [[f64; 2]; 2],
    pub offset: [f64; 2],
    pub quadratic: f64,
}
impl Model {
    fn check(self) -> R<()> {
        for x in self
            .matrix
            .iter()
            .flatten()
            .chain(&self.offset)
            .chain([&self.quadratic])
        {
            f(*x)?;
        }
        Ok(())
    }
    fn jac(self, x: Interval) -> R<M> {
        let a = self.matrix;
        Ok([
            [
                add(p(a[0][0])?, sc(sc(x, self.quadratic)?, 2.)?)?,
                p(a[0][1])?,
            ],
            [p(a[1][0])?, p(a[1][1])?],
        ])
    }
}
/// H(t)=scale^2 exp(2 rate t) I in one dimensionless physical chart.
/// Derivative is constructed from the same path; no caller-supplied Hdot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metric {
    pub scale: f64,
    pub rate: f64,
}
impl Metric {
    pub const IDENTITY: Self = Self {
        scale: 1.,
        rate: 0.,
    };
    fn weight(self, t: Interval) -> R<Interval> {
        if !self.scale.is_finite() || self.scale <= 0. || !self.rate.is_finite() {
            return Err(Failure::MetricPath);
        }
        let w = sc(exp_box(sc(t, self.rate)?)?, self.scale)?;
        if w.lo <= 0. {
            return Err(Failure::MetricPath);
        }
        Ok(w)
    }
    fn boxes(self, t: Interval) -> R<(Interval, M, M)> {
        let w = self.weight(t)?;
        let h = mul(w, w)?;
        Ok((w, diag(h), diag(sc(sc(h, self.rate)?, 2.)?)))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    WholeSlab,
    SampleOnly,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorPath {
    ReconstructionOnly,
    AddStageOrDiscrete,
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub coverage: Coverage,
    pub path: ErrorPath,
    pub domain: [Interval; 2],
    pub candidate_radius: f64,
    pub depth: u8,
}
#[derive(Clone, Copy, Debug)]
pub struct Boundary {
    pub state_jump: bool,
    pub metric_jump: bool,
}
/// U in normalized theta on a represented interval. Public declaration
/// takes exact point coefficients, not caller-authored enclosures. Native
/// construction below uses the existing immutable quartic and its endpoints.
#[derive(Clone, Debug)]
pub struct Slab {
    t0: f64,
    t1: f64,
    h: f64,
    q: [[Interval; 5]; 2],
    start: [f64; 2],
    end: [f64; 2],
    metric: Metric,
}
fn duration(t0: f64, t1: f64) -> R<f64> {
    let h = sub(p(t1)?, p(t0)?)?;
    if h.lo != h.hi || !h.lo.is_normal() || h.lo <= 0. {
        return Err(Failure::Grid);
    }
    Ok(h.lo)
}
impl Slab {
    pub fn declared(t0: f64, t1: f64, coeff: [[f64; 5]; 2], metric: Metric) -> R<Self> {
        ar(check_binary64_environment())?;
        let h = duration(t0, t1)?;
        let mut q = [[Z; 5]; 2];
        let mut start = [0.; 2];
        let mut end = [0.; 2];
        for i in 0..2 {
            for j in 0..5 {
                q[i][j] = p(coeff[i][j])?;
            }
            start[i] = coeff[i][0];
            let e = horner(&q[i], p(1.)?)?;
            if e.lo != e.hi {
                return Err(Failure::DenseBinding);
            }
            end[i] = e.lo;
        }
        metric.weight(iv(t0, t1)?)?;
        Ok(Self {
            t0,
            t1,
            h,
            q,
            start,
            end,
            metric,
        })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Goal {
    pub linear: [f64; 2],
    pub quadratic: f64,
}
impl Goal {
    fn exact_value(self, x: V) -> R<Interval> {
        add(
            dot(point(self.linear)?, x)?,
            sc(mul(x[0], x[0])?, self.quadratic)?,
        )
    }
    fn grad(self, x: [f64; 2]) -> R<V> {
        Ok([
            add(p(self.linear[0])?, sc(sc(p(x[0])?, self.quadratic)?, 2.)?)?,
            p(self.linear[1])?,
        ])
    }
    fn stored(self, x: [f64; 2]) -> R<f64> {
        f(self.linear[0] * x[0] + self.linear[1] * x[1] + self.quadratic * x[0] * x[0])
    }
}
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Work {
    pub native: WorkCounters,
    pub dense: DenseSegmentWork,
    pub native_steps: u64,
    pub polynomial_slabs: u64,
    pub residual_convolution_terms: u64,
    pub residual_linear_terms: u64,
    pub residual_derivative_terms: u64,
    pub signed_integral_terms: u64,
    pub interval_boxes: u64,
    pub curve_horner_terms: u64,
    pub residual_horner_terms: u64,
    pub observer_slabs: u64,
    pub observer_eigen_solves: u64,
    pub conformal_mu_checks: u64,
    pub metric_endpoint_checks: u64,
    pub jump_factor_checks: u64,
    pub state_jumps: u64,
    pub metric_jumps: u64,
    pub first_exit_checks: u64,
    pub dual_residual_boxes: u64,
}
#[derive(Clone, Debug)]
pub struct CellReceipt {
    pub slab: usize,
    pub theta: Interval,
    pub time: Interval,
    pub curve: V,
    pub residual: V,
    pub jacobian_tube: M,
    pub metric: M,
    pub metric_dot: M,
    pub weight: Interval,
    pub observer_mu: f64,
    pub mu: f64,
    pub rho: f64,
    pub before: f64,
    pub after: f64,
    pub whole_radius: f64,
    pub euclidean_radius: f64,
    pub dual_residual: V,
    pub nonlinear_radius: f64,
    pub dual_radius: f64,
}
#[derive(Clone, Debug)]
pub struct JumpReceipt {
    pub boundary: usize,
    pub time: f64,
    pub jump: V,
    pub weight_plus: Interval,
    pub observer_factor: f64,
    pub factor: f64,
    pub before: f64,
    pub after: f64,
    pub pairing: Interval,
}
#[derive(Clone, Debug)]
pub struct SlabReceipt {
    pub t0: f64,
    pub t1: f64,
    pub h: f64,
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub power: [[Interval; 5]; 2],
    pub residual_power: [[Interval; 9]; 2],
    pub dual_start: [f64; 2],
    pub dual_end: [f64; 2],
    pub signed_integral: Interval,
    pub metric: Metric,
}
#[derive(Clone, Debug)]
pub struct ResultNumbers {
    pub center: f64,
    pub radius: f64,
    pub interval: Interval,
    pub ideal_interval: Interval,
    pub initial_pairing: Interval,
    pub residual_pairing: Interval,
    pub jump_pairing: Interval,
    pub terminal_evaluation: Interval,
    pub pairing_radius: f64,
    pub nonlinear_radius: f64,
    pub dual_radius: f64,
    pub terminal_dual_radius: f64,
    pub terminal_remainder: f64,
    pub terminal_weighted_radius: f64,
    pub terminal_euclidean_radius: f64,
    pub forward_goal_bound: f64,
    pub computed_goal: f64,
    pub cells: Vec<CellReceipt>,
    pub jumps: Vec<JumpReceipt>,
    pub slabs: Vec<SlabReceipt>,
    pub work: Work,
}
fn residual_coeff(model: Model, s: &Slab, w: &mut Work) -> R<[[Interval; 9]; 2]> {
    let mut r = [[Z; 9]; 2];
    w.polynomial_slabs += 1;
    for i in 0..2 {
        r[i][0] = p(model.offset[i])?;
        for j in 0..2 {
            for k in 0..5 {
                r[i][k] = add(r[i][k], sc(s.q[j][k], model.matrix[i][j])?)?;
                w.residual_linear_terms += 1;
            }
        }
        for k in 0..4 {
            let d = div(sc(s.q[i][k + 1], (k + 1) as f64)?, p(s.h)?)?;
            r[i][k] = sub(r[i][k], d)?;
            w.residual_derivative_terms += 1;
        }
    }
    if model.quadratic != 0. {
        for i in 0..5 {
            for j in 0..5 {
                r[0][i + j] = add(
                    r[0][i + j],
                    sc(mul(s.q[0][i], s.q[0][j])?, model.quadratic)?,
                )?;
                w.residual_convolution_terms += 1;
            }
        }
    }
    Ok(r)
}
// Exact coefficient antiderivative, with outward arithmetic. No sampled
// quadrature: psi is affine in theta, r is polynomial of degree at most 8.
fn signed_integral(r: &[[Interval; 9]; 2], a: V, d: V, h: f64, w: &mut Work) -> R<Interval> {
    let mut z = Z;
    for i in 0..2 {
        for k in 0..9 {
            z = add(z, div(mul(a[i], r[i][k])?, p((k + 1) as f64)?)?)?;
            z = add(z, div(mul(d[i], r[i][k])?, p((k + 2) as f64)?)?)?;
            w.signed_integral_terms += 2;
        }
    }
    sc(z, h)
}
fn dual_box(a: V, d: V, t: Interval) -> R<V> {
    Ok([add(a[0], mul(d[0], t)?)?, add(a[1], mul(d[1], t)?)?])
}
fn dual_residual(model: Model, u: V, psi: V, deriv: V) -> R<V> {
    let j = model.jac(u[0])?;
    Ok([
        sub(
            -deriv[0],
            add(mul(j[0][0], psi[0])?, mul(j[1][0], psi[1])?)?,
        )?,
        sub(
            -deriv[1],
            add(mul(j[0][1], psi[0])?, mul(j[1][1], psi[1])?)?,
        )?,
    ])
}
fn check_options(o: Options, n: usize) -> R<usize> {
    ar(check_binary64_environment())?;
    if o.coverage != Coverage::WholeSlab {
        return Err(Failure::SampleOnly);
    }
    if o.path != ErrorPath::ReconstructionOnly {
        return Err(Failure::DuplicateStagePath);
    }
    if n == 0 || n > 32 || o.depth > 8 || n * (1usize << o.depth) > 256 {
        return Err(Failure::ResourceCap);
    }
    if !o.candidate_radius.is_finite() || o.candidate_radius <= 0. {
        return Err(Failure::TubeNotStrict);
    }
    for d in o.domain {
        valid(d)?;
    }
    Ok(1usize << o.depth)
}
/// Complete residual representation. Fixed physical chart, continuous exact
/// reference ODE, continuous piecewise affine dual (shared nodal values).
/// Missing state or metric switches fail closed.
pub fn enclose(
    model: Model,
    slabs: &[Slab],
    boundaries: &[Boundary],
    initial: [f64; 2],
    dual: &[[f64; 2]],
    goal: Goal,
    o: Options,
) -> R<ResultNumbers> {
    compose(
        model,
        slabs,
        boundaries,
        initial,
        dual,
        goal,
        o,
        Work::default(),
    )
}
fn compose(
    model: Model,
    slabs: &[Slab],
    boundaries: &[Boundary],
    initial: [f64; 2],
    dual: &[[f64; 2]],
    goal: Goal,
    o: Options,
    mut work: Work,
) -> R<ResultNumbers> {
    let cells_per = check_options(o, slabs.len())?;
    model.check()?;
    if boundaries.len() + 1 != slabs.len() {
        return Err(Failure::MissingJump);
    }
    if dual.len() != slabs.len() + 1 {
        return Err(Failure::Shape);
    }
    for a in dual {
        point(*a)?;
    }
    point(goal.linear)?;
    f(goal.quadratic)?;
    // Preflight all boundary declarations; exact solution is continuous.
    for i in 1..slabs.len() {
        let a = &slabs[i - 1];
        let b = &slabs[i];
        let j = boundaries[i - 1];
        if a.t1 != b.t0 {
            return Err(Failure::Grid);
        }
        if !j.state_jump && a.end != b.start {
            return Err(Failure::MissingJump);
        }
        if !j.metric_jump && a.metric != b.metric {
            return Err(Failure::MissingMetricJump);
        }
    }
    let e0 = diff(point(initial)?, point(slabs[0].start)?)?;
    let w0 = slabs[0].metric.weight(p(slabs[0].t0)?)?;
    work.metric_endpoint_checks += 1;
    let mut radius = times(w0.hi, norm(e0)?)?;
    if radius >= o.candidate_radius {
        return Err(Failure::TubeNotStrict);
    }
    let initial_pairing = dot(point(dual[0])?, e0)?;
    let mut rp = Z;
    let mut jp = Z;
    let (mut nr, mut dr) = (0., 0.);
    let mut cells = Vec::with_capacity(slabs.len() * cells_per);
    let mut jumps = Vec::with_capacity(boundaries.len());
    let mut sr = Vec::with_capacity(slabs.len());
    for (i, s) in slabs.iter().enumerate() {
        if i > 0 {
            let prev = &slabs[i - 1];
            let b = boundaries[i - 1];
            let (wm, hm, _) = prev.metric.boxes(p(s.t0)?)?;
            let (wp, hp, _) = s.metric.boxes(p(s.t0)?)?;
            work.metric_endpoint_checks += 2;
            let jump = diff(point(prev.end)?, point(s.start)?)?;
            let before = radius;
            let mut theta = 1.;
            let mut raw = 1.;
            if b.metric_jump {
                raw = f(ar(enclose_jump_factor_2x2(&hm, &hp))?)?;
                work.jump_factor_checks += 1;
                work.metric_jumps += 1;
                // Same physical coordinates, conformal H: exact ratio if rate unchanged.
                let conformal = if prev.metric.rate == s.metric.rate {
                    quo(s.metric.scale, prev.metric.scale)?
                } else {
                    quo(wp.hi, wm.lo)?
                };
                theta = raw.min(conformal);
            }
            if b.state_jump {
                work.state_jumps += 1;
            }
            radius = up(times(theta, radius)?, times(wp.hi, norm(jump)?)?)?;
            if radius >= o.candidate_radius {
                return Err(Failure::TubeNotStrict);
            }
            let pairing = dot(point(dual[i])?, jump)?;
            jp = add(jp, pairing)?;
            jumps.push(JumpReceipt {
                boundary: i,
                time: s.t0,
                jump,
                weight_plus: wp,
                observer_factor: raw,
                factor: theta,
                before,
                after: radius,
                pairing,
            });
        }
        let r = residual_coeff(model, s, &mut work)?;
        let pa = point(dual[i])?;
        let pd = diff(point(dual[i + 1])?, pa)?;
        let dp = [div(pd[0], p(s.h)?)?, div(pd[1], p(s.h)?)?];
        let integral = signed_integral(&r, pa, pd, s.h, &mut work)?;
        rp = add(rp, integral)?;
        let dti = div(p(s.h)?, p(cells_per as f64)?)?;
        if dti.lo != dti.hi || !dti.lo.is_normal() {
            return Err(Failure::Grid);
        }
        let dt = dti.lo;
        let (_, h0, _) = s.metric.boxes(p(s.t0)?)?;
        let mut observer = ar(ValidatedSlabEnclosureObserver::new_2x2(h0))?;
        for k in 0..cells_per {
            let theta = iv(
                k as f64 / cells_per as f64,
                (k + 1) as f64 / cells_per as f64,
            )?;
            let time = add(p(s.t0)?, sc(theta, s.h)?)?;
            let (weight, h, hdot) = s.metric.boxes(time)?;
            let u = [horner(&s.q[0], theta)?, horner(&s.q[1], theta)?];
            let rr = [horner(&r[0], theta)?, horner(&r[1], theta)?];
            work.interval_boxes += 1;
            work.curve_horner_terms += 10;
            work.residual_horner_terms += 18;
            // Preselected radius in H-norm gives a Euclidean candidate tube.
            // The full Jacobian on that tube encloses every mean Jacobian.
            let cap_e = quo(o.candidate_radius, weight.lo)?;
            let tube = [add(u[0], sym(cap_e)?)?, add(u[1], sym(cap_e)?)?];
            for j in 0..2 {
                if tube[j].lo <= o.domain[j].lo || tube[j].hi >= o.domain[j].hi {
                    return Err(Failure::TubeOutsideDomain);
                }
            }
            let j = model.jac(tube[0])?;
            // Use existing observer's per-slab mu, NOT its cumulative factor
            // as an inhomogeneous error bound. Conformal identity gives a second
            // independent upper bound, allowing correlation of H and Hdot.
            let obs = f(ar(observer.step_slab_2x2(dt, &j, &h, &hdot))?)?;
            work.observer_slabs += 1;
            work.observer_eigen_solves += 1;
            let eu = f(ar(enclose_slab_mu_2x2(&j, &diag(p(1.)?), &diag(Z)))?)?;
            work.conformal_mu_checks += 1;
            let mu = obs.min(up(eu, s.metric.rate)?);
            let rho = times(weight.hi, norm(rr)?)?;
            let g = exp(times(mu, dt)?)?.hi;
            let gm = exp(times(mu.max(0.), dt)?)?.hi;
            // Every intermediate time, not just the endpoint, is covered.
            let whole = times(gm, up(radius, times(dt, rho)?)?)?;
            work.first_exit_checks += 1;
            if whole >= o.candidate_radius {
                return Err(Failure::TubeNotStrict);
            }
            let after = up(times(g, radius)?, times(times(gm, dt)?, rho)?)?;
            if after >= o.candidate_radius {
                return Err(Failure::TubeNotStrict);
            }
            let e = quo(whole, weight.lo)?;
            let psi = dual_box(pa, pd, theta)?;
            let sdual = dual_residual(model, u, psi, dp)?;
            work.dual_residual_boxes += 1;
            let nl = times(
                dt,
                times(norm(psi)?, times(model.quadratic.abs(), times(e, e)?)?)?,
            )?;
            let dd = times(dt, times(norm(sdual)?, e)?)?;
            nr = up(nr, nl)?;
            dr = up(dr, dd)?;
            cells.push(CellReceipt {
                slab: i,
                theta,
                time,
                curve: u,
                residual: rr,
                jacobian_tube: j,
                metric: h,
                metric_dot: hdot,
                weight,
                observer_mu: obs,
                mu,
                rho,
                before: radius,
                after,
                whole_radius: whole,
                euclidean_radius: e,
                dual_residual: sdual,
                nonlinear_radius: nl,
                dual_radius: dd,
            });
            radius = after;
        }
        sr.push(SlabReceipt {
            t0: s.t0,
            t1: s.t1,
            h: s.h,
            start: s.start,
            end: s.end,
            power: s.q,
            residual_power: r,
            dual_start: dual[i],
            dual_end: dual[i + 1],
            signed_integral: integral,
            metric: s.metric,
        });
    }
    let last = slabs.last().ok_or(Failure::Shape)?;
    let endweight = last.metric.weight(p(last.t1)?)?;
    work.metric_endpoint_checks += 1;
    let e = quo(radius, endweight.lo)?;
    let grad = goal.grad(last.end)?;
    let terminal_dual = times(
        norm(diff(grad, point(*dual.last().ok_or(Failure::Shape)?)?)?)?,
        e,
    )?;
    let terminal_rem = times(goal.quadratic.abs(), times(e, e)?)?;
    let computed_goal = goal.stored(last.end)?;
    let evaluation = sub(goal.exact_value(point(last.end)?)?, p(computed_goal)?)?;
    let pairing = add(add(initial_pairing, rp)?, jp)?;
    let nonpair = up(up(nr, dr)?, up(terminal_dual, terminal_rem)?)?;
    let ideal = add(pairing, sym(nonpair)?)?;
    let evaluated = add(pairing, evaluation)?;
    let center = mid(evaluated)?;
    let pairing_radius = sub(evaluated, p(center)?)?.mag();
    let total = up(nonpair, pairing_radius)?;
    let interval = add(p(center)?, sym(total)?)?;
    let forward = up(up(times(norm(grad)?, e)?, terminal_rem)?, evaluation.mag())?;
    Ok(ResultNumbers {
        center,
        radius: total,
        interval,
        ideal_interval: ideal,
        initial_pairing,
        residual_pairing: rp,
        jump_pairing: jp,
        terminal_evaluation: evaluation,
        pairing_radius,
        nonlinear_radius: nr,
        dual_radius: dr,
        terminal_dual_radius: terminal_dual,
        terminal_remainder: terminal_rem,
        terminal_weighted_radius: radius,
        terminal_euclidean_radius: e,
        forward_goal_bound: forward,
        computed_goal,
        cells,
        jumps,
        slabs: sr,
        work,
    })
}
#[derive(Clone, Debug)]
pub struct NativeRecord {
    pub t0: f64,
    pub t1: f64,
    pub y0: f64,
    pub y1: f64,
    pub stages: [f64; 8],
    pub error_norm: f64,
}
#[derive(Clone, Debug)]
pub struct NativeResult {
    pub numbers: ResultNumbers,
    pub records: Vec<NativeRecord>,
}
/// Actual native fixed grid, same immutable scalar decay as N08; reconstruct
/// the *stored* quartic via Rodas5pQuarticSegment, not exact stage readout.
/// The second coordinate is an invariant zero spectator with same decay.
pub fn native_decay(
    a: f64,
    h: f64,
    n: usize,
    initial_reference: f64,
    initial_computed: f64,
    goal: Goal,
    o: Options,
    lin: &LinearSolverConfig,
) -> R<NativeResult> {
    check_options(o, n)?;
    if !a.is_finite() || a >= 0. || !h.is_finite() || h <= 0. || goal.linear[1] != 0. {
        return Err(Failure::Shape);
    }
    let (problem, mut y) = scalar_linear_problem(a, initial_computed);
    let mut work = Work::default();
    let mut slabs = Vec::with_capacity(n);
    let mut records = Vec::with_capacity(n);
    let mut t = 0.;
    for _ in 0..n {
        let tn = add(p(t)?, p(h)?)?;
        if tn.lo != tn.hi {
            return Err(Failure::Grid);
        }
        let step = sequential_matrix_free_step_with_inner_forcing(
            &problem,
            t,
            &y,
            h,
            lin,
            None,
            1e-6,
            1e-3,
            false,
            &mut work.native,
        )
        .map_err(|_| Failure::NativeStep)?
        .step;
        work.native_steps += 1;
        if !step.accepted
            || step.used_fallback
            || step.certificate.is_some()
            || step.t_old != t
            || step.t_new != tn.lo
            || step.h != h
            || step.y_old != y
            || step.y_new.len() != 1
            || step.stages.len() != 8
            || step.stages.iter().any(|v| v.len() != 1)
        {
            return Err(Failure::NativeStep);
        }
        let curve = Rodas5pQuarticSegment::from_step(&step, &mut work.dense)
            .map_err(|_| Failure::DenseBinding)?;
        let (t0, t1, dt, q) = curve
            .scalar_span_and_power(&mut work.dense)
            .map_err(|_| Failure::DenseBinding)?;
        let stages = std::array::from_fn(|i| step.stages[i][0]);
        records.push(NativeRecord {
            t0,
            t1,
            y0: y[0],
            y1: step.y_new[0],
            stages,
            error_norm: step.error_norm,
        });
        slabs.push(Slab {
            t0,
            t1,
            h: dt,
            q: [q, [Z; 5]],
            start: [y[0], 0.],
            end: [step.y_new[0], 0.],
            metric: Metric::IDENTITY,
        });
        y[0] = step.y_new[0];
        t = t1;
    }
    // Point proposal only. Actual affine-in-time dual residual recomputed.
    let ell = f(goal.linear[0] + 2. * goal.quadratic * y[0])?;
    let mut dual = Vec::with_capacity(n + 1);
    for s in &slabs {
        dual.push([f(ell * (a * (t - s.t0)).exp())?, 0.]);
    }
    dual.push([ell, 0.]);
    let b = vec![
        Boundary {
            state_jump: false,
            metric_jump: false
        };
        n - 1
    ];
    let model = Model {
        matrix: [[a, 0.], [0., a]],
        offset: [0.; 2],
        quadratic: 0.,
    };
    let numbers = compose(
        model,
        &slabs,
        &b,
        [initial_reference, 0.],
        &dual,
        goal,
        o,
        work,
    )?;
    Ok(NativeResult { numbers, records })
}
