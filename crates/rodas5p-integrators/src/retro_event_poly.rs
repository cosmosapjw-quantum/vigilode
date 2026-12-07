//! Exact real roots of the represented accepted dense polynomial. This is
//! not a bound on the physical IVP, nor a generic opaque callback solver.
//! All inferences use exact binary64 inputs converted to rational numbers.
//! Numerical screening or companion eigenvalues never authorize a root.
use crate::{
    FastDenseSegments,
    affine_event_certificate::{RepresentedAffineSegment, bernstein},
    conditioned_polynomial::eval_poly_interval,
    retro_portfolio::{Portfolio, Route, Selection},
};
use num_rational::BigRational as Q;
use num_traits::{One, Signed, ToPrimitive, Zero};
use rodas5p_core::{
    CoreError, CoreResult,
    directed::{Interval, check_binary64_environment, sub_up},
    retro_dictionary::Dictionary,
};
use serde::Serialize;
type P = Vec<Q>;
const MAX_DEG: usize = 16;
const MAX_BITS: u64 = 32768;
const MAX_NODES: usize = 16384;
const MAX_DEPTH: usize = 256;
fn bad(s: &str) -> CoreError {
    CoreError::InvalidInput(format!("represented polynomial event: {s}"))
}
fn q(x: f64) -> CoreResult<Q> {
    Q::from_float(x).ok_or_else(|| bad("nonfinite coefficient"))
}
fn int(n: usize) -> Q {
    Q::from_integer(n.into())
}
fn zero() -> Q {
    Q::zero()
}
fn sign(x: &Q) -> i8 {
    if x.is_positive() {
        1
    } else if x.is_negative() {
        -1
    } else {
        0
    }
}
fn trim(mut p: P) -> P {
    while p.last().is_some_and(Zero::is_zero) {
        p.pop();
    }
    p
}
fn checked(p: P) -> CoreResult<P> {
    let p = trim(p);
    if p.len() > MAX_DEG + 1
        || p.iter()
            .any(|x| x.numer().bits() > MAX_BITS || x.denom().bits() > MAX_BITS)
    {
        return Err(bad("degree or rational size cap"));
    }
    Ok(p)
}
fn add(a: &[Q], b: &[Q]) -> CoreResult<P> {
    let mut v = vec![zero(); a.len().max(b.len())];
    for (i, x) in a.iter().enumerate() {
        v[i] += x;
    }
    for (i, x) in b.iter().enumerate() {
        v[i] += x;
    }
    checked(v)
}
fn scale(a: &[Q], b: &Q) -> CoreResult<P> {
    checked(a.iter().map(|x| x * b).collect())
}
fn mul(a: &[Q], b: &[Q]) -> CoreResult<P> {
    if a.is_empty() || b.is_empty() {
        return Ok(vec![]);
    }
    if a.len() + b.len() - 2 > MAX_DEG {
        return Err(bad("composed degree cap"));
    }
    let mut v = vec![zero(); a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            v[i + j] += x * y;
        }
    }
    checked(v)
}
fn eval(p: &[Q], x: &Q) -> Q {
    p.iter().rev().fold(zero(), |a, b| a * x + b)
}
fn derivative(p: &[Q]) -> P {
    p.iter()
        .enumerate()
        .skip(1)
        .map(|(i, x)| x * int(i))
        .collect()
}
fn normalized(p: P) -> CoreResult<P> {
    if let Some(a) = p.last() {
        scale(&p, &a.abs().recip())
    } else {
        Ok(p)
    }
}
fn divide(a: &[Q], b: &[Q]) -> CoreResult<(P, P)> {
    if b.is_empty() {
        return Err(bad("division by zero polynomial"));
    }
    let mut r = a.to_vec();
    let mut out = vec![zero(); a.len().saturating_sub(b.len()) + 1];
    while r.len() >= b.len() {
        let k = r.len() - b.len();
        let s = r.last().unwrap() / b.last().unwrap();
        out[k] = s.clone();
        for (i, x) in b.iter().enumerate() {
            r[k + i] -= &s * x;
        }
        r = checked(r)?;
    }
    Ok((checked(out)?, r))
}
fn gcd(mut a: P, mut b: P) -> CoreResult<P> {
    while !b.is_empty() {
        let r = normalized(divide(&a, &b)?.1)?;
        a = b;
        b = r;
    }
    normalized(a)
}
fn squarefree(p: &[Q]) -> CoreResult<(P, P)> {
    let g = gcd(p.to_vec(), derivative(p))?;
    let (a, r) = divide(p, &g)?;
    if !r.is_empty() {
        return Err(bad("nonzero exact quotient remainder"));
    }
    Ok((normalized(a)?, g))
}
fn sturm(p: P) -> CoreResult<Vec<P>> {
    if p.len() < 2 {
        return Ok(vec![p]);
    }
    let mut s = vec![normalized(p)?];
    s.push(normalized(derivative(&s[0]))?);
    loop {
        let n = s.len();
        let r = divide(&s[n - 2], &s[n - 1])?.1;
        if r.is_empty() {
            break;
        }
        s.push(normalized(scale(&r, &-Q::one())?)?);
    }
    Ok(s)
}
fn variations(s: &[P], x: &Q, w: &mut RootWork) -> usize {
    w.variation_calls += 1;
    let mut last = 0;
    let mut n = 0;
    for p in s {
        let t = sign(&eval(p, x));
        if t == 0 {
            continue;
        }
        if last != 0 && last != t {
            n += 1;
        }
        last = t;
    }
    n
}
fn count(s: &[P], a: &Q, b: &Q, w: &mut RootWork) -> CoreResult<usize> {
    variations(s, a, w)
        .checked_sub(variations(s, b, w))
        .ok_or_else(|| bad("Sturm count invariant"))
}
/// Outward binary64 enclosure of a rational. Exact comparisons check the
/// conversion, including subnormal and endpoint rounding.
fn iv(x: &Q) -> CoreResult<Interval> {
    let v = x
        .to_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| bad("rational projection overflow"))?;
    let mut lo = v;
    let mut hi = v;
    for _ in 0..4 {
        if q(lo)? <= *x && q(hi)? >= *x {
            return Interval::new(lo, hi);
        }
        if q(lo)? > *x {
            lo = lo.next_down();
        }
        if q(hi)? < *x {
            hi = hi.next_up();
        }
    }
    Err(bad("rational projection enclosure"))
}
/// An immutable source-declared affine function of physical time and state.
#[derive(Clone, Debug, Serialize)]
pub struct AffineFactor {
    pub constant: f64,
    pub time: f64,
    pub state: Vec<(usize, f64)>,
}
impl AffineFactor {
    pub fn clock(root: f64) -> Self {
        Self {
            constant: -root,
            time: 1.,
            state: vec![],
        }
    }
    pub fn component(index: usize, root: f64) -> Self {
        Self {
            constant: -root,
            time: 0.,
            state: vec![(index, 1.)],
        }
    }
}
/// One term c * product(affine factors). Empty factors denote a constant.
#[derive(Clone, Debug, Serialize)]
pub struct EventTerm {
    pub coefficient: f64,
    pub factors: Vec<AffineFactor>,
}
/// No opaque callbacks. Repeated factors retain exact source multiplicity.
#[derive(Clone, Debug, Serialize)]
pub struct DeclaredPolynomial {
    terms: Vec<EventTerm>,
}
impl DeclaredPolynomial {
    pub fn new(terms: Vec<EventTerm>) -> CoreResult<Self> {
        let s = Self { terms };
        s.validate(usize::MAX)?;
        Ok(s)
    }
    pub fn terms(&self) -> &[EventTerm] {
        &self.terms
    }
    pub fn validate(&self, n: usize) -> CoreResult<()> {
        if self.terms.is_empty()
            || self.terms.len() > 16
            || self.terms.iter().any(|t| {
                !t.coefficient.is_finite()
                    || t.factors.len() > 4
                    || t.factors.iter().any(|f| {
                        !f.constant.is_finite()
                            || !f.time.is_finite()
                            || f.state.len() > 16
                            || f.state.iter().any(|&(i, w)| i >= n || !w.is_finite())
                    })
            })
        {
            return Err(bad("source declaration cap/shape"));
        }
        Ok(())
    }
}
/// The exact-real normalized polynomial before rounded dense evaluation.
#[derive(Clone, Debug)]
pub struct RepresentedPolynomial {
    p: P,
    t0: Q,
    h: Q,
}
fn component_interval(packet: &RepresentedAffineSegment) -> CoreResult<[Interval; 5]> {
    let (h, u) = packet.exact_inputs();
    let mut d = [Interval::point(0.)?; 3];
    for i in 0..3 {
        for j in 0..8 {
            d[i] = d[i].add(Interval::point(h[i][j])?.mul(Interval::point(u[j])?)?)?;
        }
    }
    let [a, b] = packet.states();
    let a = Interval::point(a)?;
    let b = Interval::point(b)?;
    Ok([
        a,
        b.sub(a)?.add(d[0])?,
        d[1].sub(d[0])?,
        d[2].sub(d[1])?,
        Interval::new(-d[2].hi, -d[2].lo)?,
    ])
}
fn iv_trim(mut p: Vec<Interval>) -> Vec<Interval> {
    while p.len() > 1 && p.last().is_some_and(|x| x.lo == 0. && x.hi == 0.) {
        p.pop();
    }
    p
}
fn iv_add(a: &[Interval], b: &[Interval]) -> CoreResult<Vec<Interval>> {
    let n = a.len().max(b.len());
    let mut v = vec![Interval::point(0.)?; n];
    for (i, &x) in a.iter().enumerate() {
        v[i] = v[i].add(x)?;
    }
    for (i, &x) in b.iter().enumerate() {
        v[i] = v[i].add(x)?;
    }
    Ok(iv_trim(v))
}
fn iv_scale(a: &[Interval], s: Interval) -> CoreResult<Vec<Interval>> {
    let mut v = Vec::with_capacity(a.len());
    for &x in a {
        v.push(x.mul(s)?);
    }
    Ok(iv_trim(v))
}
fn iv_mul(a: &[Interval], b: &[Interval]) -> CoreResult<Vec<Interval>> {
    if a.is_empty() || b.is_empty() {
        return Ok(vec![Interval::point(0.)?]);
    }
    if a.len() + b.len() - 2 > MAX_DEG {
        return Err(bad("interval composed degree cap"));
    }
    let mut v = vec![Interval::point(0.)?; a.len() + b.len() - 1];
    for (i, &x) in a.iter().enumerate() {
        for (j, &y) in b.iter().enumerate() {
            v[i + j] = v[i + j].add(x.mul(y)?)?;
        }
    }
    Ok(iv_trim(v))
}
fn iv_power_to_bernstein(p: &[Interval]) -> CoreResult<Vec<Interval>> {
    if p.is_empty() {
        return Ok(vec![Interval::point(0.)?]);
    }
    let n = p.len() - 1;
    if n == 0 {
        return Ok(vec![p[0]]);
    }
    if n <= 4 {
        let mut c = [Interval::point(0.)?; 5];
        for (i, &v) in p.iter().enumerate() {
            c[i] = v;
        }
        return Ok(bernstein(&c)?.to_vec());
    }
    let mut out = vec![Interval::point(0.)?; n + 1];
    for (i, slot) in out.iter_mut().enumerate() {
        let mut acc = Interval::point(0.)?;
        for (j, &pj) in p.iter().enumerate().take(i + 1) {
            let ratio =
                Interval::point(binom(i, j) as f64)?.div(Interval::point(binom(n, j) as f64)?)?;
            acc = acc.add(pj.mul(ratio)?)?;
        }
        *slot = acc;
    }
    Ok(out)
}
fn strict_outside_band(b: &[Interval], half_width: f64) -> bool {
    b.iter().all(|x| x.lo > half_width) || b.iter().all(|x| x.hi < -half_width)
}
fn bernstein_excludes_band(b: &[Interval], half_width: f64, depth: usize) -> bool {
    if strict_outside_band(b, half_width) {
        return true;
    }
    if depth == 0 {
        return false;
    }
    let Ok((l, r)) = half(b) else {
        return false;
    };
    bernstein_excludes_band(&l, half_width, depth - 1)
        && bernstein_excludes_band(&r, half_width, depth - 1)
}
/// Fast outward binary64 interval Bernstein exclusion test directly on the
/// accepted dense segment without constructing `BigRational` polynomials.
/// Returns `Ok(true)` only when every exact value of the represented event
/// polynomial on `theta in [0, 1]` is provably strictly outside
/// `[-half_width, +half_width]`. Any nonfinite/overflow condition falls back
/// conservatively to `Ok(false)`.
pub fn fast_interval_excludes_band(
    s: &FastDenseSegments,
    k: usize,
    spec: &DeclaredPolynomial,
    half_width: f64,
) -> CoreResult<bool> {
    check_binary64_environment()?;
    spec.validate(s.dimension())?;
    if k >= s.len() {
        return Err(bad("segment index"));
    }
    if !half_width.is_finite() || half_width < 0.0 {
        return Err(bad("interval exclusion half-width"));
    }
    let Ok(t0) = Interval::point(s.t_old(k)) else {
        return Ok(false);
    };
    let Ok(t1) = Interval::point(s.t_new(k)) else {
        return Ok(false);
    };
    let Ok(h) = t1.sub(t0) else {
        return Ok(false);
    };
    if h.lo <= 0.0 {
        return Ok(false);
    }
    let clock = [t0, h];
    let mut cache: Vec<(usize, [Interval; 5])> = Vec::new();
    let mut p = vec![Interval::point(0.)?];
    for term in &spec.terms {
        let Ok(c) = Interval::point(term.coefficient) else {
            return Ok(false);
        };
        let mut v = vec![c];
        for f in &term.factors {
            let Ok(fc) = Interval::point(f.constant) else {
                return Ok(false);
            };
            let Ok(ft) = Interval::point(f.time) else {
                return Ok(false);
            };
            let Ok(tpart) = iv_scale(&clock, ft) else {
                return Ok(false);
            };
            let Ok(mut a) = iv_add(&[fc], &tpart) else {
                return Ok(false);
            };
            for &(i, w) in &f.state {
                if w != 0.0 {
                    let comp = if let Some((_, existing)) = cache.iter().find(|&&(idx, _)| idx == i)
                    {
                        *existing
                    } else {
                        let pkt = s.represented_component(k, i)?;
                        let Ok(ci) = component_interval(&pkt) else {
                            return Ok(false);
                        };
                        cache.push((i, ci));
                        ci
                    };
                    let Ok(ws) = Interval::point(w) else {
                        return Ok(false);
                    };
                    let Ok(scaled) = iv_scale(&comp, ws) else {
                        return Ok(false);
                    };
                    let Ok(sum) = iv_add(&a, &scaled) else {
                        return Ok(false);
                    };
                    a = sum;
                }
            }
            let Ok(prod) = iv_mul(&v, &a) else {
                return Ok(false);
            };
            v = prod;
        }
        let Ok(sum) = iv_add(&p, &v) else {
            return Ok(false);
        };
        p = sum;
    }
    let Ok(b) = iv_power_to_bernstein(&p) else {
        return Ok(false);
    };
    Ok(bernstein_excludes_band(&b, half_width, 2))
}
fn component(packet: &RepresentedAffineSegment) -> CoreResult<P> {
    let (h, u) = packet.exact_inputs();
    let mut d = [zero(), zero(), zero()];
    for i in 0..3 {
        for j in 0..8 {
            d[i] += q(h[i][j])? * q(u[j])?;
        }
    }
    let [a, b] = packet.states();
    let a = q(a)?;
    let b = q(b)?;
    checked(vec![
        a.clone(),
        b - &a + &d[0],
        &d[1] - &d[0],
        &d[2] - &d[1],
        -&d[2],
    ])
}
impl RepresentedPolynomial {
    /// Explicit polynomial fixture in normalized theta (binary64 exact).
    pub fn from_power(c: &[f64]) -> CoreResult<Self> {
        if c.len() > MAX_DEG + 1 {
            return Err(bad("input degree cap"));
        }
        Ok(Self {
            p: checked(c.iter().map(|&v| q(v)).collect::<CoreResult<P>>()?)?,
            t0: zero(),
            h: Q::one(),
        })
    }
    /// Compose source on a synthetic normalized time interval; useful for
    /// testing exact factored clock roots without a numerical integrator.
    pub fn clock_only(spec: &DeclaredPolynomial, t0: f64, t1: f64) -> CoreResult<Self> {
        spec.validate(0)?;
        Self::compose_inner(spec, t0, t1, |_| Err(bad("clock-only state")))
    }
    /// Freeze the physical time and differential state exactly, and vary
    /// the last (scalar algebraic) state on the supplied branch interval.
    /// The report's time coordinate is the algebraic coordinate here.
    pub fn frozen_scalar(
        spec: &DeclaredPolynomial,
        t: f64,
        x: &[f64],
        branch: [f64; 2],
    ) -> CoreResult<Self> {
        spec.validate(x.len() + 1)?;
        let t = q(t)?;
        let x = x.iter().map(|&v| q(v)).collect::<CoreResult<Vec<_>>>()?;
        let a = q(branch[0])?;
        let h = q(branch[1])? - &a;
        if !h.is_positive() {
            return Err(bad("scalar branch width"));
        }
        let mut p = vec![];
        for term in &spec.terms {
            let mut v = vec![q(term.coefficient)?];
            for f in &term.factors {
                let mut b = vec![q(f.constant)? + &t * q(f.time)?];
                for &(i, w) in &f.state {
                    let c = if i == x.len() {
                        vec![a.clone(), h.clone()]
                    } else {
                        vec![x[i].clone()]
                    };
                    b = add(&b, &scale(&c, &q(w)?)?)?;
                }
                v = mul(&v, &b)?;
            }
            p = add(&p, &v)?;
        }
        Ok(Self { p, t0: a, h })
    }
    /// Compose the actual accepted native packet, not a fitted polynomial.
    pub fn from_segment(
        s: &FastDenseSegments,
        k: usize,
        spec: &DeclaredPolynomial,
    ) -> CoreResult<Self> {
        spec.validate(s.dimension())?;
        if k >= s.len() {
            return Err(bad("segment index"));
        }
        let mut cache = std::collections::BTreeMap::new();
        Self::compose_inner(spec, s.t_old(k), s.t_new(k), |i| {
            if let Some(p) = cache.get(&i) {
                return Ok(P::clone(p));
            }
            let p = component(&s.represented_component(k, i)?)?;
            cache.insert(i, p.clone());
            Ok(p)
        })
    }
    fn compose_inner(
        spec: &DeclaredPolynomial,
        t0: f64,
        t1: f64,
        mut state: impl FnMut(usize) -> CoreResult<P>,
    ) -> CoreResult<Self> {
        let t0 = q(t0)?;
        let h = q(t1)? - &t0;
        if !h.is_positive() {
            return Err(bad("clock width"));
        }
        let clock = vec![t0.clone(), h.clone()];
        let mut p = vec![];
        for term in &spec.terms {
            let mut v = vec![q(term.coefficient)?];
            for f in &term.factors {
                let mut a = add(&[q(f.constant)?], &scale(&clock, &q(f.time)?)?)?;
                for &(i, w) in &f.state {
                    if w != 0. {
                        a = add(&a, &scale(&state(i)?, &q(w)?)?)?;
                    }
                }
                v = mul(&v, &a)?;
            }
            p = add(&p, &v)?;
        }
        Ok(Self { p, t0, h })
    }
    pub fn exact_coefficients(&self) -> Vec<String> {
        self.p.iter().map(ToString::to_string).collect()
    }
    pub fn exact_clock(&self) -> [String; 2] {
        [self.t0.to_string(), self.h.to_string()]
    }
    pub fn degree(&self) -> Option<usize> {
        self.p.len().checked_sub(1)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum RootRoute {
    Sturm,
    NativeBernstein,
    DictionaryBernstein,
    Companion,
    DictionaryCompanion,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum RootKind {
    Up,
    Down,
    Touch,
}
#[derive(Clone, Debug, Serialize)]
pub struct RootInterval {
    /// Exact half-open isolation interval (lo,hi], or exact singleton.
    pub exact_theta: [String; 2],
    /// Outward binary64 intervals for normalized coordinate and real clock.
    pub theta: [f64; 2],
    pub time: [f64; 2],
    pub multiplicity: usize,
    pub kind: RootKind,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct RootWork {
    pub variation_calls: u64,
    pub isolation_nodes: usize,
    pub sturm_chains: usize,
    pub screen_attempts: usize,
    pub screened_intervals: usize,
    pub dictionary_uses: usize,
    pub native_bernstein_uses: usize,
    pub conditioned_horner_uses: usize,
    pub companion_attempts: usize,
    pub companion_hints: usize,
}
#[derive(Clone, Debug, Serialize)]
pub struct RootReport {
    pub route: RootRoute,
    pub roots: Vec<RootInterval>,
    pub max_theta_width: f64,
    pub work: RootWork,
}
fn binom(n: usize, k: usize) -> usize {
    if k > n {
        0
    } else {
        (0..k).fold(1, |a, i| a * (n - i) / (i + 1))
    }
}
fn interval_horner(p: &[Q], x: Interval, w: &mut RootWork) -> CoreResult<Interval> {
    let coeff = p.iter().map(iv).collect::<CoreResult<Vec<_>>>()?;
    if coeff.iter().all(|v| v.lo == v.hi) {
        w.conditioned_horner_uses += 1;
        return eval_poly_interval(&coeff.iter().map(|v| v.lo).collect::<Vec<_>>(), x)
            .map_err(|_| bad("conditioned Horner"));
    }
    coeff
        .iter()
        .rev()
        .try_fold(Interval::point(0.)?, |a, &b| a.mul(x)?.add(b))
}
fn bernstein_coeffs(p: &[Q], dictionary: bool, w: &mut RootWork) -> CoreResult<Vec<Interval>> {
    let n = p.len() - 1;
    if dictionary && n <= 6 {
        let d = Dictionary::get()?;
        let m = if n <= 2 {
            3
        } else if n <= 4 {
            5
        } else {
            7
        };
        let b = d.basis(m)?;
        w.dictionary_uses += 1;
        let y = b
            .nodes
            .iter()
            .map(|v| interval_horner(p, v.enclosure, w))
            .collect::<CoreResult<Vec<_>>>()?;
        let mut out = vec![Interval::point(0.)?; m];
        for (j, v) in y.iter().enumerate() {
            for (i, x) in out.iter_mut().enumerate() {
                *x = x.add(v.mul(b.bernstein[j][i].enclosure)?)?;
            }
        }
        return Ok(out);
    }
    if n <= 4 {
        w.native_bernstein_uses += 1;
        let mut c = [Interval::point(0.)?; 5];
        for (i, v) in p.iter().enumerate() {
            c[i] = iv(v)?;
        }
        return Ok(bernstein(&c)?.to_vec());
    }
    (0..=n)
        .map(|i| {
            iv(&(0..=i).fold(zero(), |a, j| {
                a + &p[j] * int(binom(i, j)) / int(binom(n, j))
            }))
        })
        .collect()
}
fn strict_sign(b: &[Interval]) -> bool {
    b.iter().all(|x| x.lo > 0.) || b.iter().all(|x| x.hi < 0.)
}
fn half(b: &[Interval]) -> CoreResult<(Vec<Interval>, Vec<Interval>)> {
    let mut a = b.to_vec();
    let mut l = vec![a[0]];
    let mut r = vec![*a.last().unwrap()];
    while a.len() > 1 {
        a = a
            .windows(2)
            .map(|v| v[0].scale(0.5)?.add(v[1].scale(0.5)?))
            .collect::<CoreResult<Vec<_>>>()?;
        l.push(a[0]);
        r.push(*a.last().unwrap());
    }
    r.reverse();
    Ok((l, r))
}
/// Optional outward sign screens; failures of optional arithmetic are
/// conservatively discarded, never interpreted as no root.
fn screened_partitions(p: &[Q], dict: bool, w: &mut RootWork) -> Vec<(Q, Q)> {
    w.screen_attempts += 1;
    let all = vec![(zero(), Q::one())];
    let Some(m) = p.iter().map(Signed::abs).max() else {
        return all;
    };
    let Ok(c) = scale(p, &m.recip()) else {
        return all;
    };
    let Ok(b) = bernstein_coeffs(&c, dict, w) else {
        return all;
    };
    if strict_sign(&b) {
        w.screened_intervals += 1;
        return vec![];
    }
    let Ok((l, r)) = half(&b) else {
        return all;
    };
    let mid = Q::one() / int(2);
    let mut out = vec![];
    for (a, z, v) in [(zero(), mid.clone(), l), (mid, Q::one(), r)] {
        if strict_sign(&v) {
            w.screened_intervals += 1;
        } else {
            out.push((a, z));
        }
    }
    out
}
fn companion_hints(p: &[Q], tol: f64, w: &mut RootWork) -> Vec<Q> {
    let n = p.len() - 1;
    if n < 2 {
        return vec![];
    }
    w.companion_attempts += 1;
    let Some(c) = p[..n]
        .iter()
        .map(|v| {
            (v / &p[n])
                .to_f64()
                .filter(|x| x.is_finite() && x.abs() < 1e100)
        })
        .collect::<Option<Vec<_>>>()
    else {
        return vec![];
    };
    let a = faer::Mat::<f64>::from_fn(n, n, |i, j| {
        if j + 1 == n {
            -c[i]
        } else if i == j + 1 {
            1.
        } else {
            0.
        }
    });
    let Ok(e) = a.eigenvalues() else {
        return vec![];
    };
    let mut x = Vec::new();
    for v in e {
        // Even a bad eigenvalue may only propose a split; never omit a root.
        if v.re.is_finite() && v.re > 0. && v.re < 1. {
            for f in [v.re - tol * 0.125, v.re + tol * 0.125] {
                if f > 0.
                    && f < 1.
                    && let Ok(r) = q(f)
                {
                    x.push(r);
                }
            }
        }
    }
    x.sort();
    x.dedup();
    w.companion_hints += x.len();
    x
}
fn positive_after(p: &[Q], b: &Q) -> CoreResult<bool> {
    let mut r = p.to_vec();
    while !r.is_empty() {
        let v = eval(&r, b);
        if !v.is_zero() {
            return Ok(v.is_positive());
        }
        r = derivative(&r);
    }
    Err(bad("zero event polynomial"))
}
// At the admitted minimum tolerance 2^-50, the generic isolation
// target is at least 2^-51. Every old linear split is dyadic, starting
// at 0, 1/2 or 1, so every visited endpoint lies on this exact lattice.
// Compute the exact root's lattice position ONCE with rational arithmetic.
const LINEAR_GRID: u64 = 1u64 << 51;
struct LinearPosition {
    floor: i64,
    exact: bool,
}
impl LinearPosition {
    fn new(root: &Q) -> CoreResult<Self> {
        if root.is_negative() {
            return Ok(Self {
                floor: -1,
                exact: false,
            });
        }
        if root > &Q::one() {
            return Ok(Self {
                floor: LINEAR_GRID as i64 + 1,
                exact: false,
            });
        }
        let scaled = root * Q::from_integer(LINEAR_GRID.into());
        let floor = scaled
            .to_integer()
            .to_i64()
            .ok_or_else(|| bad("linear lattice position"))?;
        Ok(Self {
            floor,
            exact: scaled.is_integer(),
        })
    }
    // For the degree-one Sturm chain [slope*(x-r), slope], the
    // sign-change count is 1 iff x<r (zero is skipped at equality).
    fn variations(&self, k: u64, w: &mut RootWork) -> usize {
        w.variation_calls += 1;
        usize::from((k as i64) < self.floor || ((k as i64) == self.floor && !self.exact))
    }
    fn at_root(&self, k: u64) -> bool {
        self.exact && k as i64 == self.floor
    }
    fn count(&self, a: u64, b: u64, w: &mut RootWork) -> CoreResult<usize> {
        self.variations(a, w)
            .checked_sub(self.variations(b, w))
            .ok_or_else(|| bad("linear Sturm count invariant"))
    }
}
fn lattice_endpoint(x: &Q) -> Option<u64> {
    let v = x * Q::from_integer(LINEAR_GRID.into());
    if !v.is_integer() {
        return None;
    }
    v.to_integer().to_u64().filter(|&k| k <= LINEAR_GRID)
}
fn lattice_value(k: u64) -> f64 {
    k as f64 / LINEAR_GRID as f64
}
impl RepresentedPolynomial {
    // The generic screens and actual chain construction have already
    // executed. Preserve the exact same isolation intervals and work
    // events, only change the implementation of each linear variation
    // and dyadic midpoint. No synthetic accounting of skipped work.
    fn isolate_linear_lattice(
        &self,
        route: RootRoute,
        tol: f64,
        parts: &[(Q, Q)],
        mut w: RootWork,
    ) -> CoreResult<Option<RootReport>> {
        let root = -&self.p[0] / &self.p[1];
        let pos = LinearPosition::new(&root)?;
        let mut lattice = Vec::with_capacity(parts.len());
        for (a, b) in parts {
            let (Some(a), Some(b)) = (lattice_endpoint(a), lattice_endpoint(b)) else {
                return Ok(None);
            };
            // The screens/hints currently produce only these dyadic
            // partitions for linear polynomials. Fail back to generic
            // isolation if their future contract changes.
            if !(a == 0 || a == LINEAR_GRID / 2)
                || !(b == LINEAR_GRID / 2 || b == LINEAR_GRID)
                || a >= b
            {
                return Ok(None);
            }
            lattice.push((a, b));
        }
        let target = tol * 0.5;
        let mut roots = vec![];
        let mut max_width = 0_f64;
        for (mut a, mut b) in lattice.into_iter().rev() {
            if pos.count(a, b, &mut w)? == 0 {
                continue;
            }
            let mut depth = 0;
            loop {
                w.isolation_nodes += 1;
                if depth > MAX_DEPTH || w.isolation_nodes > MAX_NODES {
                    return Err(bad("isolation resource cap"));
                }
                if pos.at_root(b) || lattice_value(b - a) <= target {
                    let l = if pos.at_root(b) { b } else { a };
                    let (l, b) = (q(lattice_value(l))?, q(lattice_value(b))?);
                    let time_l = &self.t0 + &self.h * &l;
                    let time_b = &self.t0 + &self.h * &b;
                    let theta = [iv(&l)?.lo, iv(&b)?.hi];
                    let time = [iv(&time_l)?.lo, iv(&time_b)?.hi];
                    let width = sub_up(theta[1], theta[0])?;
                    if width > tol {
                        return Err(bad("binary64 bracket width"));
                    }
                    max_width = max_width.max(width);
                    roots.push(RootInterval {
                        exact_theta: [l.to_string(), b.to_string()],
                        theta,
                        time,
                        multiplicity: 1,
                        kind: if self.p[1].is_positive() {
                            RootKind::Up
                        } else {
                            RootKind::Down
                        },
                    });
                    break;
                }
                if (b - a) % 2 != 0 {
                    return Ok(None);
                }
                let mid = a + (b - a) / 2;
                if pos.count(a, mid, &mut w)? > 0 {
                    b = mid;
                } else {
                    a = mid;
                }
                depth += 1;
            }
        }
        // At most one distinct root in all disjoint half-open parts.
        Ok(Some(RootReport {
            route,
            roots,
            max_theta_width: max_width,
            work: w,
        }))
    }

    /// Exact affine root diagnostic. This is a different certificate
    /// representation from the legacy dyadic bracket, not a substitute
    /// for the source-bound initialization report. No screen or Sturm
    /// counters are claimed. Only exactly degree-one polynomials admitted.
    pub fn isolate_affine_exact(&self, tol: f64) -> CoreResult<Option<RootInterval>> {
        check_binary64_environment()?;
        if !tol.is_finite() || !(2f64.powi(-50)..=1e-3).contains(&tol) {
            return Err(bad("theta tolerance"));
        }
        if self.p.len() != 2 {
            return Err(bad("affine diagnostic requires degree one"));
        }
        let r = -&self.p[0] / &self.p[1];
        if r <= zero() || r > Q::one() {
            return Ok(None);
        }
        let x = iv(&r)?;
        let t = iv(&(&self.t0 + &self.h * &r))?;
        if sub_up(x.hi, x.lo)? > tol {
            return Err(bad("binary64 bracket width"));
        }
        Ok(Some(RootInterval {
            exact_theta: [r.to_string(), r.to_string()],
            theta: x.as_pair(),
            time: t.as_pair(),
            multiplicity: 1,
            kind: if self.p[1].is_positive() {
                RootKind::Up
            } else {
                RootKind::Down
            },
        }))
    }
}
fn eval_f64(c: &[f64], x: f64) -> f64 {
    c.iter().rev().fold(0.0, |a, &b| a.mul_add(x, b))
}
fn normalized_f64_coeffs(p: &[Q]) -> Option<Vec<f64>> {
    let max_abs = p.iter().map(Signed::abs).max()?;
    if max_abs.is_zero() {
        return None;
    }
    p.iter()
        .map(|v| (v / &max_abs).to_f64().filter(|x| x.is_finite()))
        .collect()
}
/// Fast `f64` secant/bisection bracket snapped to a dyadic lattice `[k/2^shift, (k+1)/2^shift]`,
/// verified by exact rational sign evaluation on `p`. Returns `None` conservatively if `f64`
/// rounding fails to bracket the root (caller falls back to exact Sturm bisection).
fn dyadic_bracket_unique_simple(p: &[Q], a: &Q, b: &Q, tol: f64) -> CoreResult<Option<(Q, Q)>> {
    let Some(c) = normalized_f64_coeffs(p) else {
        return Ok(None);
    };
    let (Some(mut lo), Some(mut hi)) = (a.to_f64(), b.to_f64()) else {
        return Ok(None);
    };
    if !(lo.is_finite() && hi.is_finite() && lo < hi) {
        return Ok(None);
    }
    let s_a = sign(&eval(p, a));
    let s_b = sign(&eval(p, b));
    if s_b == 0 {
        return Ok(Some((b.clone(), b.clone())));
    }
    if s_a == 0 || s_a == s_b {
        return Ok(None);
    }
    let mut flo = eval_f64(&c, lo);
    let fhi = eval_f64(&c, hi);
    if !flo.is_finite() || !fhi.is_finite() || flo * fhi > 0.0 {
        return Ok(None);
    }
    let target = (tol * 0.5).max(2f64.powi(-51));
    for _ in 0..80 {
        if hi - lo <= target * 0.5 {
            break;
        }
        let mid = 0.5 * (lo + hi);
        if !(mid > lo && mid < hi) {
            break;
        }
        let fmid = eval_f64(&c, mid);
        if !fmid.is_finite() {
            return Ok(None);
        }
        if fmid == 0.0 {
            lo = (mid - 0.25 * target).max(lo);
            hi = (mid + 0.25 * target).min(hi);
            break;
        }
        if (flo < 0.0 && fmid < 0.0) || (flo > 0.0 && fmid > 0.0) {
            lo = mid;
            flo = fmid;
        } else {
            hi = mid;
        }
    }
    let shift = ((-target.log2()).ceil().clamp(1.0, 51.0)) as u32;
    let denom = 1u64 << shift;
    let scale_f = denom as f64;
    let x_mid = 0.5 * (lo + hi);
    let k = (x_mid * scale_f).floor().clamp(0.0, (denom - 1) as f64) as u64;
    let lo_f = (k as f64) / scale_f;
    let hi_f = ((k + 1) as f64) / scale_f;
    let lo_q = q(lo_f)?;
    let hi_q = q(hi_f)?;
    if lo_q < *a || hi_q > *b {
        return Ok(None);
    }
    let s_hi = sign(&eval(p, &hi_q));
    if s_hi == 0 {
        return Ok(Some((hi_q.clone(), hi_q)));
    }
    let s_lo = sign(&eval(p, &lo_q));
    if s_lo == 0 && lo_q > *a {
        return Ok(Some((lo_q.clone(), lo_q)));
    }
    if s_lo != 0 && s_lo != s_hi {
        return Ok(Some((lo_q, hi_q)));
    }
    // Widen by one dyadic cell on either side if f64 midpoint landed on a cell boundary.
    if k > 0 {
        let lo2_q = q(((k - 1) as f64) / scale_f)?;
        if lo2_q >= *a && sign(&eval(p, &lo2_q)) == s_a && s_lo == s_b {
            return Ok(Some((lo2_q, lo_q)));
        }
    }
    if k + 2 <= denom {
        let hi2_q = q(((k + 2) as f64) / scale_f)?;
        if hi2_q <= *b {
            let s_hi2 = sign(&eval(p, &hi2_q));
            if s_hi2 == 0 {
                return Ok(Some((hi2_q.clone(), hi2_q)));
            }
            if s_hi == s_a && s_hi2 == s_b {
                return Ok(Some((hi_q, hi2_q)));
            }
        }
    }
    Ok(None)
}
/// Check if the derivative polynomial has provably strict constant sign on `[0, 1]`
/// using outward Bernstein coefficients. Returns `Some(1)` for strictly increasing,
/// `Some(-1)` for strictly decreasing, or `None` conservatively.
fn monotone_sign_on_unit(p: &[Q]) -> Option<i8> {
    if p.len() < 2 {
        return None;
    }
    let dp = checked(derivative(p)).ok()?;
    let max_abs = dp.iter().map(Signed::abs).max()?;
    if max_abs.is_zero() {
        return None;
    }
    let scaled = scale(&dp, &max_abs.recip()).ok()?;
    let mut w = RootWork::default();
    let b = bernstein_coeffs(&scaled, false, &mut w).ok()?;
    if b.iter().all(|x| x.lo > 0.0) {
        Some(1)
    } else if b.iter().all(|x| x.hi < 0.0) {
        Some(-1)
    } else {
        None
    }
}
impl RepresentedPolynomial {
    /// Complete exact distinct-root isolation in (0,1]. A zero polynomial,
    /// resource cap or unrepresentable output is a refusal, not an empty set.
    pub fn isolate(&self, route: RootRoute, tol: f64) -> CoreResult<RootReport> {
        self.isolate_impl(route, tol, true, false)
    }
    /// Exact isolation using outward monotone fast-path and dyadic exact-verified
    /// refinement (with automatic fallback to exact Sturm bisection) plus opt-in
    /// certified near-tangency detection.
    pub fn isolate_fast_dyadic(
        &self,
        route: RootRoute,
        tol: f64,
        touch_tol: Option<f64>,
    ) -> CoreResult<RootReport> {
        let mut report = self.isolate_impl(route, tol, true, true)?;
        if let Some(band) = touch_tol {
            self.append_certified_touches(&mut report, tol, band, true)?;
        }
        Ok(report)
    }
    /// Exact isolation with opt-in certified near-tangency detection. When
    /// `touch_tol` is `None`, delegates identically to [`Self::isolate`].
    /// When `Some(band)` is supplied, interior stationary points of `P'` that
    /// do not overlap an exact root and satisfy an outward-rounded grazing
    /// envelope `|P([theta_lo, theta_hi])| <= band` (approaching zero without
    /// crossing) are certified as `RootKind::Touch`.
    pub fn isolate_with_touch(
        &self,
        route: RootRoute,
        tol: f64,
        touch_tol: Option<f64>,
    ) -> CoreResult<RootReport> {
        let mut report = self.isolate(route, tol)?;
        if let Some(band) = touch_tol {
            self.append_certified_touches(&mut report, tol, band, false)?;
        }
        Ok(report)
    }
    /// Existing RETRO portfolio isolation with opt-in certified near-tangency.
    /// When `touch_tol` is `None`, delegates identically to [`Self::adaptive_isolate`].
    pub fn adaptive_isolate_with_touch(
        &self,
        portfolio: &mut Portfolio,
        tol: f64,
        touch_tol: Option<f64>,
    ) -> CoreResult<Selection<RootReport>> {
        let mut sel = self.adaptive_isolate(portfolio, tol)?;
        if let (Some(band), Some(report)) = (touch_tol, sel.value.as_mut()) {
            self.append_certified_touches(report, tol, band, false)?;
        }
        Ok(sel)
    }
    fn append_certified_touches(
        &self,
        report: &mut RootReport,
        tol: f64,
        band: f64,
        fast_dyadic: bool,
    ) -> CoreResult<()> {
        if !band.is_finite() || band <= 0.0 {
            return Err(bad("touch tolerance"));
        }
        if self.p.len() < 3 {
            return Ok(());
        }
        let dp = checked(derivative(&self.p))?;
        if dp.len() < 2 {
            return Ok(());
        }
        let deriv_poly = Self {
            p: dp,
            t0: self.t0.clone(),
            h: self.h.clone(),
        };
        let drep = if fast_dyadic {
            deriv_poly.isolate_impl(RootRoute::NativeBernstein, tol, true, true)?
        } else {
            deriv_poly.isolate(RootRoute::NativeBernstein, tol)?
        };
        let mut added = false;
        for sr in drep.roots {
            let near_exact = report.roots.iter().any(|er| {
                (er.time[1] >= sr.time[0] && sr.time[1] >= er.time[0])
                    || (er.theta[0] - sr.theta[1]).max(sr.theta[0] - er.theta[1]) <= 4.0 * tol
            });
            if near_exact {
                continue;
            }
            let theta_mid = q(0.5 * (sr.theta[0] + sr.theta[1]))?;
            let exact_val = eval(&self.p, &theta_mid);
            let val_iv = interval_horner(
                &self.p,
                Interval::new(sr.theta[0], sr.theta[1])?,
                &mut report.work,
            )?;
            let grazing = match sr.kind {
                RootKind::Up => !exact_val.is_negative() && val_iv.mag() <= band,
                RootKind::Down => !exact_val.is_positive() && val_iv.mag() <= band,
                RootKind::Touch => false,
            };
            if grazing {
                let width = sub_up(sr.theta[1], sr.theta[0])?;
                report.max_theta_width = report.max_theta_width.max(width);
                report.roots.push(RootInterval {
                    exact_theta: sr.exact_theta,
                    theta: sr.theta,
                    time: sr.time,
                    multiplicity: 2,
                    kind: RootKind::Touch,
                });
                added = true;
            }
        }
        if added {
            report
                .roots
                .sort_by(|a, b| a.theta[0].total_cmp(&b.theta[0]));
        }
        Ok(())
    }
    fn isolate_impl(
        &self,
        route: RootRoute,
        tol: f64,
        linear_lattice: bool,
        fast_dyadic: bool,
    ) -> CoreResult<RootReport> {
        check_binary64_environment()?;
        if !tol.is_finite() || !(2f64.powi(-50)..=1e-3).contains(&tol) {
            return Err(bad("theta tolerance"));
        }
        if self.p.is_empty() {
            return Err(bad("identically zero event (nonisolated roots)"));
        }
        let mut w = RootWork::default();
        let mut roots = vec![];
        let mut parts = match route {
            RootRoute::NativeBernstein => screened_partitions(&self.p, false, &mut w),
            RootRoute::DictionaryBernstein | RootRoute::DictionaryCompanion => {
                screened_partitions(&self.p, true, &mut w)
            }
            _ => vec![(zero(), Q::one())],
        };
        if self.p.len() == 1 || parts.is_empty() {
            return Ok(RootReport {
                route,
                roots,
                max_theta_width: 0.,
                work: w,
            });
        }
        if fast_dyadic && let Some(mono) = monotone_sign_on_unit(&self.p) {
            let s0 = sign(&eval(&self.p, &zero()));
            let s1 = sign(&eval(&self.p, &Q::one()));
            if s1 == 0 {
                let time_1 = &self.t0 + &self.h;
                let t1 = iv(&time_1)?;
                let width = 0.0;
                roots.push(RootInterval {
                    exact_theta: [Q::one().to_string(), Q::one().to_string()],
                    theta: [1.0, 1.0],
                    time: [t1.lo, t1.hi],
                    multiplicity: 1,
                    kind: if mono > 0 {
                        RootKind::Up
                    } else {
                        RootKind::Down
                    },
                });
                return Ok(RootReport {
                    route,
                    roots,
                    max_theta_width: width,
                    work: w,
                });
            }
            if s0 == 0 || s0 == s1 {
                return Ok(RootReport {
                    route,
                    roots,
                    max_theta_width: 0.0,
                    work: w,
                });
            }
            if let Some((lo_q, hi_q)) =
                dyadic_bracket_unique_simple(&self.p, &zero(), &Q::one(), tol)?
            {
                let time_l = &self.t0 + &self.h * &lo_q;
                let time_b = &self.t0 + &self.h * &hi_q;
                let theta = [iv(&lo_q)?.lo, iv(&hi_q)?.hi];
                let time = [iv(&time_l)?.lo, iv(&time_b)?.hi];
                let width = sub_up(theta[1], theta[0])?;
                if width <= tol {
                    roots.push(RootInterval {
                        exact_theta: [lo_q.to_string(), hi_q.to_string()],
                        theta,
                        time,
                        multiplicity: 1,
                        kind: if mono > 0 {
                            RootKind::Up
                        } else {
                            RootKind::Down
                        },
                    });
                    return Ok(RootReport {
                        route,
                        roots,
                        max_theta_width: width,
                        work: w,
                    });
                }
            }
        }
        let (sf, mut g) = squarefree(&self.p)?;
        let s = sturm(sf.clone())?;
        w.sturm_chains += 1;
        let mut layers = Vec::new();
        while g.len() > 1 {
            let (f, ng) = squarefree(&g)?;
            layers.push(sturm(f)?);
            w.sturm_chains += 1;
            g = ng;
        }
        if matches!(route, RootRoute::Companion | RootRoute::DictionaryCompanion) {
            let hints = companion_hints(&sf, tol, &mut w);
            let mut split = vec![];
            for (a, b) in parts {
                let mut l = a;
                for x in &hints {
                    if *x > l && *x < b {
                        split.push((l, x.clone()));
                        l = x.clone();
                    }
                }
                split.push((l, b));
            }
            parts = split;
        }
        if linear_lattice && self.p.len() == 2 {
            if let Some(r) = self.isolate_linear_lattice(route, tol, &parts, w.clone())? {
                return Ok(r);
            }
        }
        let target = q(tol * 0.5)?;
        let mut stack = Vec::new();
        for (a, b) in parts.into_iter().rev() {
            let n = count(&s, &a, &b, &mut w)?;
            if n > 0 {
                stack.push((a, b, n, 0));
            }
        }
        let mut max_width = 0.0_f64;
        while let Some((a, b, n, depth)) = stack.pop() {
            w.isolation_nodes += 1;
            if depth > MAX_DEPTH || w.isolation_nodes > MAX_NODES {
                return Err(bad("isolation resource cap"));
            }
            if fast_dyadic
                && n == 1
                && &b - &a > target
                && let Some((lo_q, hi_q)) = dyadic_bracket_unique_simple(&sf, &a, &b, tol)?
            {
                let mut multiplicity = 1;
                for l in &layers {
                    multiplicity += count(l, &a, &b, &mut w)?;
                }
                let kind = if multiplicity % 2 == 0 {
                    RootKind::Touch
                } else if positive_after(&self.p, &hi_q)? {
                    RootKind::Up
                } else {
                    RootKind::Down
                };
                let time_l = &self.t0 + &self.h * &lo_q;
                let time_b = &self.t0 + &self.h * &hi_q;
                let theta = [iv(&lo_q)?.lo, iv(&hi_q)?.hi];
                let time = [iv(&time_l)?.lo, iv(&time_b)?.hi];
                let width = sub_up(theta[1], theta[0])?;
                if width <= tol {
                    max_width = max_width.max(width);
                    roots.push(RootInterval {
                        exact_theta: [lo_q.to_string(), hi_q.to_string()],
                        theta,
                        time,
                        multiplicity,
                        kind,
                    });
                    continue;
                }
            }
            if n == 1 && (eval(&sf, &b).is_zero() || &b - &a <= target) {
                let mut multiplicity = 1;
                for l in &layers {
                    multiplicity += count(l, &a, &b, &mut w)?;
                }
                let kind = if multiplicity % 2 == 0 {
                    RootKind::Touch
                } else if positive_after(&self.p, &b)? {
                    RootKind::Up
                } else {
                    RootKind::Down
                };
                let l = if eval(&sf, &b).is_zero() {
                    b.clone()
                } else {
                    a
                };
                let time_l = &self.t0 + &self.h * &l;
                let time_b = &self.t0 + &self.h * &b;
                let theta = [iv(&l)?.lo, iv(&b)?.hi];
                let time = [iv(&time_l)?.lo, iv(&time_b)?.hi];
                let width = sub_up(theta[1], theta[0])?;
                if width > tol {
                    return Err(bad("binary64 bracket width"));
                }
                max_width = max_width.max(width);
                roots.push(RootInterval {
                    exact_theta: [l.to_string(), b.to_string()],
                    theta,
                    time,
                    multiplicity,
                    kind,
                });
                continue;
            }
            let mid = (&a + &b) / int(2);
            let left = count(&s, &a, &mid, &mut w)?;
            let right = n
                .checked_sub(left)
                .ok_or_else(|| bad("split count invariant"))?;
            if right > 0 {
                stack.push((mid.clone(), b, right, depth + 1));
            }
            if left > 0 {
                stack.push((a, mid, left, depth + 1));
            }
        }
        Ok(RootReport {
            route,
            roots,
            max_theta_width: max_width,
            work: w,
        })
    }
    /// Existing RETRO portfolio ranks actual certified routes; every call
    /// recomputes the complete certificate for this represented polynomial.
    pub fn adaptive_isolate(
        &self,
        portfolio: &mut Portfolio,
        tol: f64,
    ) -> CoreResult<Selection<RootReport>> {
        let routes = if self.p.len() <= 7 {
            [
                Route::EventDictionary,
                Route::EventBernstein,
                Route::EventSturm,
                Route::EventDictionaryCompanion,
                Route::EventCompanion,
            ]
        } else {
            [
                Route::EventBernstein,
                Route::EventSturm,
                Route::EventCompanion,
                Route::EventDictionaryCompanion,
                Route::EventDictionary,
            ]
        };
        portfolio.choose(
            "represented-event",
            &[self.p.len() as u64],
            &routes,
            tol,
            |r| {
                let mode = match r {
                    Route::EventSturm => RootRoute::Sturm,
                    Route::EventBernstein => RootRoute::NativeBernstein,
                    Route::EventDictionary => RootRoute::DictionaryBernstein,
                    Route::EventCompanion => RootRoute::Companion,
                    Route::EventDictionaryCompanion => RootRoute::DictionaryCompanion,
                    _ => return Err(bad("route")),
                };
                let v = self.isolate(mode, tol)?;
                let e = v.max_theta_width;
                Ok((v, e))
            },
        )
    }
}

#[cfg(test)]
mod affine_lattice_tests {
    use super::*;
    const ROUTES: [RootRoute; 5] = [
        RootRoute::Sturm,
        RootRoute::NativeBernstein,
        RootRoute::DictionaryBernstein,
        RootRoute::Companion,
        RootRoute::DictionaryCompanion,
    ];
    fn compare(p: &RepresentedPolynomial, tol: f64) -> usize {
        for route in ROUTES {
            let old = p.isolate_impl(route, tol, false, false);
            let new = p.isolate(route, tol);
            match (old, new) {
                (Ok(a), Ok(b)) => assert_eq!(
                    serde_json::to_string(&a).unwrap(),
                    serde_json::to_string(&b).unwrap(),
                    "{:?} {:?} {tol}",
                    p.exact_coefficients(),
                    route
                ),
                (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string()),
                (a, b) => panic!("root outcome mismatch {a:?} {b:?}"),
            }
        }
        ROUTES.len()
    }
    #[test]
    fn identical_exact_root_reports() {
        let mut n = 0;
        for a in [
            vec![-1., 3.],
            vec![0., 1.],
            vec![-1., 1.],
            vec![-1., 2.],
            vec![1., -2.],
            vec![1., 1.],
            vec![-2., 1.],
            vec![0., 0.],
            vec![3.],
            vec![-f64::from_bits(1), 1.],
            vec![f64::from_bits(1), -1.],
            vec![-1e300, 3e300],
            vec![-1., f64::MAX],
            vec![0.25, -1., 1.],
            vec![0.125, -0.75, 1.],
            vec![0., -1., 1.],
            vec![-0.125, 0.75, -1.5, 1.],
        ] {
            let p = RepresentedPolynomial::from_power(&a).unwrap();
            for t in [2f64.powi(-50), 2f64.powi(-48), 1e-6, 0.001] {
                n += compare(&p, t);
            }
        }
        // Genuine exact frozen source, including non-dyadic normalized root.
        let g = DeclaredPolynomial::new(vec![
            EventTerm {
                coefficient: 1.,
                factors: vec![AffineFactor::component(0, 0.)],
            },
            EventTerm {
                coefficient: 1.,
                factors: vec![AffineFactor::component(1, 0.)],
            },
            EventTerm {
                coefficient: 1.,
                factors: vec![AffineFactor::component(2, 0.)],
            },
            EventTerm {
                coefficient: -1.,
                factors: vec![],
            },
        ])
        .unwrap();
        for k in 0..32 {
            let x = [
                0.9998658289383162 - (k as f64) * 2f64.powi(-48),
                6.457305003072096e-5 + (k as f64) * 2f64.powi(-54),
            ];
            let p = RepresentedPolynomial::frozen_scalar(&g, 0.0005, &x, [-0.25, 1.25]).unwrap();
            for t in [2f64.powi(-50), 2f64.powi(-48)] {
                n += compare(&p, t);
            }
        }
        // Nonautonomous affine source with repeated state indices,
        // and exact branch endpoint roots. Exact degree after freezing,
        // not a rounded degree or a source-name heuristic, is authority.
        let a = AffineFactor {
            constant: 0.25,
            time: 0.5,
            state: vec![(0, 0.125), (1, 1.), (1, 0.5)],
        };
        let g = DeclaredPolynomial::new(vec![
            EventTerm {
                coefficient: 1.,
                factors: vec![a],
            },
            EventTerm {
                coefficient: -0.5,
                factors: vec![],
            },
        ])
        .unwrap();
        for t in [0., 0.125, 0.25, 0.5] {
            for x in [0., 0.125, 0.5] {
                let p = RepresentedPolynomial::frozen_scalar(&g, t, &[x], [0., 1.]).unwrap();
                n += compare(&p, 2f64.powi(-48));
            }
        }
        println!("EXACT_ROOT_REPORT_COMPARISONS {n}");
    }
}
