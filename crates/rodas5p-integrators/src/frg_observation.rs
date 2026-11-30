//! N07: fixed finite represented linear family; exact relation admission,
//! conditional legacy polynomial kernel, independent full-space residual.
//! This is not a generic adaptive-state quotient or DAE reduction.
use crate::polynomial_resolvent::{
    DeclaredPolynomialResolvent, PolynomialResolventError, PolynomialResolventWorkspace,
};
use rodas5p_core::{
    CoreResult, DenseMatrix,
    directed::{Interval, add_up, check_binary64_environment, div_down, mul_up},
    frg_connection::{Chart, ConnectionWork, Pencil, Space},
    residual_gain::{AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId},
};
const N: usize = 8;
const Z: Interval = Interval { lo: 0., hi: 0. };
type G<T> = Result<T, ClosureError>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosureError {
    Shape,
    Nonfinite,
    Arithmetic,
    ChangedFamily,
    MissingRow,
    MissingPort,
    Relation,
    FullDimension,
    GuardUnproved,
    DenominatorMargin,
    GainUnavailable,
    GainLimit,
    Polynomial,
    FullResidual,
    InvalidTolerance,
}
fn ar<T>(x: CoreResult<T>) -> G<T> {
    x.map_err(|_| ClosureError::Arithmetic)
}
fn finite(x: f64) -> G<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(ClosureError::Arithmetic)
    }
}
fn pt(x: f64) -> G<Interval> {
    ar(Interval::point(x))
}
fn valid(x: Interval) -> G<Interval> {
    if x.lo.is_finite() && x.hi.is_finite() && x.lo <= x.hi {
        Ok(x)
    } else {
        Err(ClosureError::Arithmetic)
    }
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
fn up(a: f64, b: f64) -> G<f64> {
    finite(ar(add_up(a, b))?)
}
fn times(a: f64, b: f64) -> G<f64> {
    finite(ar(mul_up(a, b))?)
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct ClosureWork {
    pub relation_matrix_terms: u64,
    pub setup_attempts: u64,
    pub shift_setups: u64,
    pub full_gain_work: ConnectionWork,
    pub reduced_gain_work: ConnectionWork,
    pub polynomial_setups: u64,
    pub applications: u64,
    pub refused: u64,
    pub restriction_terms: u64,
    pub lift_terms: u64,
    pub full_operator_actions: u64,
    pub full_matvec_terms: u64,
    pub reduced_operator_actions: u64,
    pub reduced_matvec_terms: u64,
    pub full_residual_terms: u64,
    pub physical_readout_terms: u64,
    /// Subset of relation_matrix_terms (not an additional charge).
    pub port_terms: u64,
}
#[derive(Clone)]
struct BoxMat {
    m: usize,
    n: usize,
    a: [[Interval; N]; N],
}
impl BoxMat {
    fn zero(m: usize, n: usize) -> Self {
        Self {
            m,
            n,
            a: [[Z; N]; N],
        }
    }
    fn dense(a: &DenseMatrix) -> G<Self> {
        if a.nrows() == 0 || a.ncols() == 0 || a.nrows() > N || a.ncols() > N {
            return Err(ClosureError::Shape);
        }
        let mut m = Self::zero(a.nrows(), a.ncols());
        for i in 0..m.m {
            for j in 0..m.n {
                m.a[i][j] = pt(a[(i, j)])?;
            }
        }
        Ok(m)
    }
    fn eye(n: usize) -> Self {
        let mut a = Self::zero(n, n);
        for i in 0..n {
            a.a[i][i] = Interval { lo: 1., hi: 1. };
        }
        a
    }
    fn product(&self, b: &Self, w: &mut ClosureWork) -> G<Self> {
        if self.n != b.m {
            return Err(ClosureError::Shape);
        }
        let mut o = Self::zero(self.m, b.n);
        for i in 0..self.m {
            for j in 0..b.n {
                for k in 0..self.n {
                    w.relation_matrix_terms += 1;
                    o.a[i][j] = add(o.a[i][j], mul(self.a[i][k], b.a[k][j])?)?;
                }
            }
        }
        Ok(o)
    }
    fn scale(&self, z: Interval) -> G<Self> {
        let mut o = self.clone();
        for i in 0..o.m {
            for j in 0..o.n {
                o.a[i][j] = mul(o.a[i][j], z)?;
            }
        }
        Ok(o)
    }
    fn eq_exact(&self, b: &Self) -> bool {
        self.m == b.m
            && self.n == b.n
            && (0..self.m).all(|i| {
                (0..self.n).all(|j| {
                    let a = self.a[i][j];
                    let b = b.a[i][j];
                    a.lo == a.hi && b.lo == b.hi && a.lo == b.lo
                })
            })
    }
    fn norm(&self) -> G<f64> {
        let mut x: f64 = 0.;
        for i in 0..self.m {
            let mut r = 0.;
            for j in 0..self.n {
                r = up(r, self.a[i][j].mag())?;
            }
            x = x.max(r);
        }
        Ok(x)
    }
}
fn shape(a: &DenseMatrix, m: usize, n: usize) -> G<()> {
    if a.nrows() != m || a.ncols() != n || a.as_slice().iter().any(|v| !v.is_finite()) {
        Err(ClosureError::Shape)
    } else {
        Ok(())
    }
}
/// Immutable family owns all declared rows (including guard/residual rows if
/// desired) and independent injection columns. Labels are explicit premises.
pub struct Family {
    modes: Vec<DenseMatrix>,
    rows: DenseMatrix,
    ports: DenseMatrix,
    port_ids: Vec<u64>,
    epoch: u64,
}
impl Family {
    pub fn new(
        modes: Vec<DenseMatrix>,
        rows: DenseMatrix,
        ports: DenseMatrix,
        port_ids: Vec<u64>,
        epoch: u64,
    ) -> G<Self> {
        let n = rows.ncols();
        if n == 0
            || n > N
            || rows.nrows() == 0
            || rows.nrows() > N
            || modes.is_empty()
            || modes.len() > 3
            || ports.ncols() == 0
            || ports.ncols() > N
            || port_ids.len() != ports.ncols()
        {
            return Err(ClosureError::Shape);
        }
        for b in &modes {
            shape(b, n, n)?;
        }
        shape(&rows, rows.nrows(), n)?;
        shape(&ports, n, ports.ncols())?;
        for (i, p) in port_ids.iter().enumerate() {
            if port_ids[..i].contains(p) {
                return Err(ClosureError::MissingPort);
            }
        }
        Ok(Self {
            modes,
            rows,
            ports,
            port_ids,
            epoch,
        })
    }
    pub fn dimension(&self) -> usize {
        self.rows.ncols()
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}
fn annihilator(b: &BoxMat, q: &[f64], w: &mut ClosureWork) -> G<BoxMat> {
    if q.len() < 2 || q.len() > N + 1 || q.last() != Some(&1.) || q.iter().any(|x| !x.is_finite()) {
        return Err(ClosureError::Shape);
    }
    let mut a = BoxMat::eye(b.n).scale(pt(*q.last().unwrap())?)?;
    for &c in q[..q.len() - 1].iter().rev() {
        a = a.product(b, w)?;
        for i in 0..b.n {
            a.a[i][i] = add(a.a[i][i], pt(c)?)?;
        }
    }
    Ok(a)
}
/// Runtime admits exact singleton equality for supplied binary64 relation
/// data. Exact rational constructor is separate; no floating rank inference.
pub struct Closure<'a> {
    family: &'a Family,
    q: DenseMatrix,
    lift: DenseMatrix,
    reduced: Vec<DenseMatrix>,
    reduced_ports: BoxMat,
    full_polys: Vec<Vec<f64>>,
    reduced_polys: Vec<Vec<f64>>,
}
impl<'a> Closure<'a> {
    pub fn bind(
        family: &'a Family,
        q: DenseMatrix,
        lift: DenseMatrix,
        reduced: Vec<DenseMatrix>,
        full_polys: Vec<Vec<f64>>,
        reduced_polys: Vec<Vec<f64>>,
        w: &mut ClosureWork,
    ) -> G<Self> {
        ar(check_binary64_environment())?;
        w.setup_attempts += 1;
        let n = family.dimension();
        let r = q.nrows();
        if r == 0
            || r > n
            || reduced.len() != family.modes.len()
            || full_polys.len() != reduced.len()
            || reduced_polys.len() != reduced.len()
        {
            return Err(ClosureError::Shape);
        }
        shape(&q, r, n)?;
        shape(&lift, n, r)?;
        let qi = BoxMat::dense(&q)?;
        let vi = BoxMat::dense(&lift)?;
        if !qi.product(&vi, w)?.eq_exact(&BoxMat::eye(r)) {
            return Err(ClosureError::Relation);
        }
        let c = BoxMat::dense(&family.rows)?;
        if !c.product(&vi, w)?.product(&qi, w)?.eq_exact(&c) {
            return Err(ClosureError::MissingRow);
        }
        for (i, b) in family.modes.iter().enumerate() {
            shape(&reduced[i], r, r)?;
            let bi = BoxMat::dense(b)?;
            let rb = BoxMat::dense(&reduced[i])?;
            if !qi.product(&bi, w)?.eq_exact(&rb.product(&qi, w)?) {
                return Err(ClosureError::Relation);
            }
            if !annihilator(&bi, &full_polys[i], w)?.eq_exact(&BoxMat::zero(n, n))
                || !annihilator(&rb, &reduced_polys[i], w)?.eq_exact(&BoxMat::zero(r, r))
            {
                return Err(ClosureError::Relation);
            }
        }
        let before_ports = w.relation_matrix_terms;
        let reduced_ports = qi.product(&BoxMat::dense(&family.ports)?, w)?;
        w.port_terms += w.relation_matrix_terms - before_ports;
        Ok(Self {
            family,
            q,
            lift,
            reduced,
            reduced_ports,
            full_polys,
            reduced_polys,
        })
    }
    pub fn rank(&self) -> usize {
        self.q.nrows()
    }
    pub fn dimension(&self) -> usize {
        self.family.dimension()
    }
    pub fn port(&self, live: &Family, id: u64) -> G<[Interval; N]> {
        self.current(live)?;
        let j = self
            .family
            .port_ids
            .iter()
            .position(|&p| p == id)
            .ok_or(ClosureError::MissingPort)?;
        let mut x = [Z; N];
        for i in 0..self.rank() {
            x[i] = self.reduced_ports.a[i][j];
        }
        Ok(x)
    }
    fn current(&self, live: &Family) -> G<()> {
        if !std::ptr::eq(self.family, live) {
            Err(ClosureError::ChangedFamily)
        } else {
            Ok(())
        }
    }
    /// Adaptive factorization is not established by row closure. Refuse it.
    pub fn prepare<'p>(
        &'p self,
        live: &Family,
        mode: usize,
        z: f64,
        margin: f64,
        max_gain: f64,
        adaptive: bool,
        w: &mut ClosureWork,
    ) -> G<Prepared<'p, 'a>> {
        ar(check_binary64_environment())?;
        self.current(live)?;
        if adaptive {
            return Err(ClosureError::GuardUnproved);
        }
        if self.rank() == self.dimension() {
            return Err(ClosureError::FullDimension);
        }
        if mode >= self.reduced.len()
            || !z.is_finite()
            || !margin.is_finite()
            || margin <= 0.
            || margin >= 1.
            || !max_gain.is_finite()
            || max_gain <= 0.
        {
            return Err(ClosureError::InvalidTolerance);
        }
        w.shift_setups += 1;
        // Original full denominator must also be admitted (hidden-mode pole).
        let b = &self.family.modes[mode];
        let rb = &self.reduced[mode];
        let (full_q, full_margin) = scaled_poly(&self.full_polys[mode], z, margin)?;
        let (red_q, red_margin) = scaled_poly(&self.reduced_polys[mode], z, margin)?;
        let full_box = BoxMat::dense(b)?.scale(pt(z)?)?;
        let reduced_box = BoxMat::dense(rb)?.scale(pt(z)?)?;
        // q_z uses represented coefficients; bound its actual defect on exact z B.
        // Legacy kernel still has conditional f64 arithmetic, regardless of leaves.
        let full_defect = annihilator(&full_box, &full_q, w)?.norm()?;
        let red_defect = annihilator(&reduced_box, &red_q, w)?.norm()?;
        w.polynomial_setups += 1;
        let full = DeclaredPolynomialResolvent::new(&full_q, full_defect, full_box.norm()?, margin)
            .map_err(map_poly)?;
        w.polynomial_setups += 1;
        let poly =
            DeclaredPolynomialResolvent::new(&red_q, red_defect, reduced_box.norm()?, margin)
                .map_err(map_poly)?;
        let gain = actual_gain(b, z, self.family.epoch, &mut w.full_gain_work)?;
        let red_gain = actual_gain(rb, z, self.family.epoch, &mut w.reduced_gain_work)?;
        if gain > max_gain || red_gain > max_gain {
            return Err(ClosureError::GainLimit);
        }
        Ok(Prepared {
            closure: self,
            mode,
            z,
            poly,
            full,
            gain,
            red_gain,
            full_margin,
            red_margin,
        })
    }
}
fn map_poly(e: PolynomialResolventError) -> ClosureError {
    match e {
        PolynomialResolventError::DenominatorMargin => ClosureError::DenominatorMargin,
        _ => ClosureError::Polynomial,
    }
}
fn scaled_poly(q: &[f64], z: f64, margin: f64) -> G<(Vec<f64>, f64)> {
    let m = q.len() - 1;
    let mut out = vec![0.; m + 1];
    let mut pow = pt(1.)?;
    let mut sum = Z;
    let mut abs_sum = 0.;
    for k in (0..=m).rev() {
        let a = mul(pt(q[k])?, pow)?;
        sum = add(sum, a)?;
        abs_sum = up(abs_sum, a.mag())?;
        out[k] = finite(a.lo * 0.5 + a.hi * 0.5)?;
        if k > 0 {
            pow = mul(pow, pt(z)?)?;
        }
    }
    if sum.contains_zero() || abs_sum == 0. {
        return Err(ClosureError::DenominatorMargin);
    }
    let d = ar(div_down(sum.mig(), abs_sum))?;
    if d <= margin.max(64. * q.len() as f64 * f64::EPSILON) {
        return Err(ClosureError::DenominatorMargin);
    }
    Ok((out, d))
}
fn actual_gain(b: &DenseMatrix, z: f64, epoch: u64, w: &mut ConnectionWork) -> G<f64> {
    let n = b.nrows();
    let metric = FrozenMetric::new(&[1.; N][..n]).map_err(|_| ClosureError::GainUnavailable)?;
    let h = z.abs();
    let gamma = if z < 0. { -1. } else { 1. };
    let rows = (0..n).map(|i| b.row(i).to_vec()).collect::<Vec<_>>();
    let id = LinearTargetId::shifted(
        &rows,
        h,
        gamma,
        metric,
        Some(epoch),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .map_err(|_| ClosureError::GainUnavailable)?;
    let chart = Chart {
        state: Space {
            id: 1,
            units: 1,
            metric,
        },
        equation: Space {
            id: 2,
            units: 1,
            metric,
        },
        model: 1,
        domain: 1,
        epoch,
    };
    let p = Pencil::bind(chart, &id, &DenseMatrix::identity(n), b, h, gamma, w)
        .map_err(|_| ClosureError::GainUnavailable)?;
    Ok(p.inverse_gain())
}
pub struct Prepared<'p, 'a> {
    closure: &'p Closure<'a>,
    mode: usize,
    z: f64,
    poly: DeclaredPolynomialResolvent,
    full: DeclaredPolynomialResolvent,
    gain: f64,
    red_gain: f64,
    full_margin: f64,
    red_margin: f64,
}
pub struct ClosureWorkspace {
    reduced: PolynomialResolventWorkspace,
    full: PolynomialResolventWorkspace,
}
impl ClosureWorkspace {
    pub fn new(n: usize, r: usize) -> Self {
        Self {
            reduced: PolynomialResolventWorkspace::new(r),
            full: PolynomialResolventWorkspace::new(n),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstimateStatus {
    ConditionalF64,
}
#[derive(Debug)]
pub struct ActionReport {
    pub legacy_status: EstimateStatus,
    /// Diagnostic only; true means reduced-coordinate estimate, false full.
    pub legacy_reduced_coordinates: bool,
    pub legacy_conditional_error_estimate: f64,
    pub full_residual_upper: f64,
    pub independent_full_error_upper: f64,
    pub physical_output_intervals: [Interval; N],
    pub physical_output_count: usize,
    pub full_gain: f64,
    pub reduced_gain: f64,
    pub full_denominator_margin: f64,
    pub reduced_denominator_margin: f64,
}
fn dot(a: &[f64], b: &[f64]) -> G<Interval> {
    let mut t = Z;
    for (&x, &y) in a.iter().zip(b) {
        t = add(t, mul(pt(x)?, pt(y)?)?)?;
    }
    Ok(t)
}
impl Prepared<'_, '_> {
    pub fn gains(&self) -> (f64, f64) {
        (self.gain, self.red_gain)
    }
    /// Existing full polynomial baseline, with same original residual check.
    /// No result is committed on rejection.
    pub fn apply_full(
        &self,
        live: &Family,
        rhs: &[f64],
        out: &mut [f64],
        ws: &mut ClosureWorkspace,
        residual_tol: f64,
        error_tol: f64,
        w: &mut ClosureWork,
    ) -> G<ActionReport> {
        self.run(live, rhs, out, ws, residual_tol, error_tol, false, w)
    }
    pub fn apply_reduced(
        &self,
        live: &Family,
        rhs: &[f64],
        out: &mut [f64],
        ws: &mut ClosureWorkspace,
        residual_tol: f64,
        error_tol: f64,
        w: &mut ClosureWork,
    ) -> G<ActionReport> {
        self.run(live, rhs, out, ws, residual_tol, error_tol, true, w)
    }
    fn run(
        &self,
        live: &Family,
        rhs: &[f64],
        out: &mut [f64],
        ws: &mut ClosureWorkspace,
        residual_tol: f64,
        error_tol: f64,
        reduce: bool,
        w: &mut ClosureWork,
    ) -> G<ActionReport> {
        w.applications += 1;
        let result = (|| {
            ar(check_binary64_environment())?;
            self.closure.current(live)?;
            let n = self.closure.dimension();
            let r = self.closure.rank();
            if rhs.len() != n
                || out.len() != n
                || rhs.iter().any(|x| !x.is_finite())
                || !residual_tol.is_finite()
                || residual_tol < 0.
                || !error_tol.is_finite()
                || error_tol < 0.
            {
                return Err(ClosureError::InvalidTolerance);
            }
            let mut candidate = [0.; N];
            let (legacy, ab) = if reduce {
                let mut projected = [0.; N];
                let mut reduced = [0.; N];
                w.restriction_terms += (n * r) as u64;
                ar(self.closure.q.matvec_into(rhs, &mut projected[..r]))?;
                let rb = &self.closure.reduced[self.mode];
                let report = self
                    .poly
                    .apply_checked(
                        &projected[..r],
                        &mut reduced[..r],
                        &mut ws.reduced,
                        residual_tol,
                        0.,
                        |x, y| {
                            w.reduced_operator_actions += 1;
                            w.reduced_matvec_terms += (r * r) as u64;
                            rb.matvec_into(x, y)
                                .map_err(|_| PolynomialResolventError::OperatorFailure)?;
                            for a in y {
                                *a *= self.z;
                            }
                            Ok(())
                        },
                    )
                    .map_err(map_poly)?;
                if !report.residual_accepted {
                    return Err(ClosureError::Polynomial);
                }
                w.lift_terms += (n * r) as u64;
                ar(self
                    .closure
                    .lift
                    .matvec_into(&reduced[..r], &mut candidate[..n]))?;
                (report.conditional_error_estimate, &live.modes[self.mode])
            } else {
                let b = &live.modes[self.mode];
                let report = self
                    .full
                    .apply_checked(
                        rhs,
                        &mut candidate[..n],
                        &mut ws.full,
                        residual_tol,
                        0.,
                        |x, y| {
                            w.full_operator_actions += 1;
                            w.full_matvec_terms += (n * n) as u64;
                            b.matvec_into(x, y)
                                .map_err(|_| PolynomialResolventError::OperatorFailure)?;
                            for a in y {
                                *a *= self.z;
                            }
                            Ok(())
                        },
                    )
                    .map_err(map_poly)?;
                if !report.residual_accepted {
                    return Err(ClosureError::Polynomial);
                }
                (report.conditional_error_estimate, b)
            };
            let mut res: f64 = 0.;
            for i in 0..n {
                w.full_residual_terms += n as u64;
                let bx = dot(ab.row(i), &candidate[..n])?;
                let rr = add(sub(pt(rhs[i])?, pt(candidate[i])?)?, mul(pt(self.z)?, bx)?)?;
                res = res.max(rr.mag());
            }
            let err = times(self.gain, res)?;
            if res > residual_tol || err > error_tol {
                return Err(ClosureError::FullResidual);
            }
            let mut outputs = [Z; N];
            for i in 0..live.rows.nrows() {
                w.physical_readout_terms += n as u64;
                let row = live.rows.row(i);
                let rn = row.iter().try_fold(0., |t, x| up(t, x.abs()))?;
                let b = times(rn, err)?;
                outputs[i] = add(dot(row, &candidate[..n])?, ar(Interval::new(-b, b))?)?;
            }
            out.copy_from_slice(&candidate[..n]);
            Ok(ActionReport {
                legacy_status: EstimateStatus::ConditionalF64,
                legacy_reduced_coordinates: reduce,
                legacy_conditional_error_estimate: legacy,
                full_residual_upper: res,
                independent_full_error_upper: err,
                physical_output_intervals: outputs,
                physical_output_count: live.rows.nrows(),
                full_gain: self.gain,
                reduced_gain: self.red_gain,
                full_denominator_margin: self.full_margin,
                reduced_denominator_margin: self.red_margin,
            })
        })();
        if result.is_err() {
            w.refused += 1;
        }
        result
    }
}
