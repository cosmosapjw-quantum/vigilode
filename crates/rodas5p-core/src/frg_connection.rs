//! N06: bounded, typed, fixed-shift pencil connection. Exact represented inputs.
//! No DAE trajectory, arbitrary callback equivalence or automatic projection admission.
use crate::{
    CoreResult, DenseMatrix,
    directed::{
        Interval, add_down, add_up, check_binary64_environment, div_down, div_up, mul_down, mul_up,
        sqrt_down, sqrt_up, sub_down,
    },
    inverse,
    residual_gain::{AssemblyUncertainty, FrozenMetric, LinearTargetId, OperatorKind},
};
const N: usize = 8;
const Z: Interval = Interval { lo: 0., hi: 0. };
type V = [Interval; N];
type R<T> = Result<T, ConnectionError>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionError {
    Shape,
    Nonfinite,
    Arithmetic,
    TargetMismatch,
    UncertainTarget,
    SpaceMismatch,
    OutputMismatch,
    EpochMismatch,
    StaleIterate,
    ContextMismatch,
    ShiftMismatch,
    ShiftNotCertified,
    MissingFullInput,
    ResidualMismatch,
    UnsupportedProjection,
}
fn ar<T>(r: CoreResult<T>) -> R<T> {
    r.map_err(|_| ConnectionError::Arithmetic)
}
fn p(x: f64) -> R<Interval> {
    ar(Interval::point(x))
}
fn add(a: Interval, b: Interval) -> R<Interval> {
    ar(a.add(b))
}
fn sub(a: Interval, b: Interval) -> R<Interval> {
    ar(a.sub(b))
}
fn mul(a: Interval, b: Interval) -> R<Interval> {
    ar(a.mul(b))
}
fn fin(x: f64) -> R<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(ConnectionError::Arithmetic)
    }
}
fn up(a: f64, b: f64) -> R<f64> {
    fin(ar(add_up(a, b))?)
}
fn times(a: f64, b: f64) -> R<f64> {
    fin(ar(mul_up(a, b))?)
}
fn div(a: f64, b: f64) -> R<f64> {
    fin(ar(div_up(a, b))?)
}
fn mid(a: Interval) -> R<f64> {
    fin(0.5 * a.lo + 0.5 * a.hi)
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct ConnectionWork {
    pub pencil_entries: u64,
    pub inverse_setups: u64,
    pub inverse_columns: u64,
    pub matrix_product_terms: u64,
    pub matvec_terms: u64,
    pub norm_terms: u64,
    pub full_residual_products: u64,
    pub projection_checks: u64,
}
#[derive(Clone, Debug)]
pub struct MatrixBox {
    rows: usize,
    cols: usize,
    data: [[Interval; N]; N],
}
impl MatrixBox {
    fn zeros(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            data: [[Z; N]; N],
        }
    }
    fn from_dense(a: &DenseMatrix) -> R<Self> {
        let (m, n) = (a.nrows(), a.ncols());
        if m == 0 || m > N || n == 0 || n > N {
            return Err(ConnectionError::Shape);
        }
        let mut o = Self::zeros(m, n);
        for i in 0..m {
            for j in 0..n {
                o.data[i][j] = p(a[(i, j)])?;
            }
        }
        Ok(o)
    }
    fn identity(n: usize) -> Self {
        let mut o = Self::zeros(n, n);
        for i in 0..n {
            o.data[i][i] = Interval { lo: 1., hi: 1. };
        }
        o
    }
    pub fn shape(&self) -> (usize, usize) {
        (self.rows, self.cols)
    }
    pub fn row(&self, i: usize) -> &[Interval] {
        assert!(i < self.rows, "matrix row out of range");
        &self.data[i][..self.cols]
    }
    fn difference(&self, b: &Self) -> R<Self> {
        if self.shape() != b.shape() {
            return Err(ConnectionError::Shape);
        }
        let mut o = Self::zeros(self.rows, self.cols);
        for i in 0..self.rows {
            for j in 0..self.cols {
                o.data[i][j] = sub(self.data[i][j], b.data[i][j])?;
            }
        }
        Ok(o)
    }
    fn scale(&self, a: Interval) -> R<Self> {
        let mut o = Self::zeros(self.rows, self.cols);
        for i in 0..self.rows {
            for j in 0..self.cols {
                o.data[i][j] = mul(self.data[i][j], a)?;
            }
        }
        Ok(o)
    }
    fn product(&self, b: &Self, w: &mut ConnectionWork) -> R<Self> {
        if self.cols != b.rows {
            return Err(ConnectionError::Shape);
        }
        let mut o = Self::zeros(self.rows, b.cols);
        for i in 0..self.rows {
            for j in 0..b.cols {
                for k in 0..self.cols {
                    w.matrix_product_terms += 1;
                    o.data[i][j] = add(o.data[i][j], mul(self.data[i][k], b.data[k][j])?)?;
                }
            }
        }
        Ok(o)
    }
    fn apply(&self, b: &V, w: &mut ConnectionWork) -> R<V> {
        let mut o = [Z; N];
        for (i, out) in o.iter_mut().enumerate().take(self.rows) {
            for (j, &value) in b.iter().enumerate().take(self.cols) {
                w.matvec_terms += 1;
                *out = add(*out, mul(self.data[i][j], value)?)?;
            }
        }
        Ok(o)
    }
    fn norm(&self, input: &FrozenMetric, output: &FrozenMetric, w: &mut ConnectionWork) -> R<f64> {
        if input.len() != self.cols || output.len() != self.rows {
            return Err(ConnectionError::Shape);
        }
        let mut v: f64 = 0.;
        for i in 0..self.rows {
            let mut row = 0.;
            for j in 0..self.cols {
                w.norm_terms += 1;
                row = up(
                    row,
                    div(
                        times(self.data[i][j].mag(), input.scales()[j])?,
                        output.scales()[i],
                    )?,
                )?;
            }
            v = v.max(row);
        }
        Ok(v)
    }
    fn exact_identity(&self) -> bool {
        self.rows == self.cols
            && (0..self.rows).all(|i| {
                (0..self.cols).all(|j| {
                    let a = self.data[i][j];
                    let b = if i == j { 1. } else { 0. };
                    a.lo == b && a.hi == b
                })
            })
    }
    fn same(&self, b: &Self) -> bool {
        self.shape() == b.shape()
            && (0..self.rows).all(|i| (0..self.cols).all(|j| self.data[i][j] == b.data[i][j]))
    }
}
fn vecbox(a: &[f64], n: usize) -> R<V> {
    if a.len() != n {
        return Err(ConnectionError::Shape);
    }
    let mut out = [Z; N];
    for i in 0..n {
        if !a[i].is_finite() {
            return Err(ConnectionError::Nonfinite);
        }
        out[i] = p(a[i])?;
    }
    Ok(out)
}
fn minus(a: &V, b: &V, n: usize) -> R<V> {
    let mut v = [Z; N];
    for i in 0..n {
        v[i] = sub(a[i], b[i])?;
    }
    Ok(v)
}
fn plus(a: &V, b: &V, n: usize) -> R<V> {
    let mut v = [Z; N];
    for i in 0..n {
        v[i] = add(a[i], b[i])?;
    }
    Ok(v)
}
fn norm(a: &V, m: &FrozenMetric, w: &mut ConnectionWork) -> R<f64> {
    let mut v: f64 = 0.;
    for (i, value) in a.iter().enumerate().take(m.len()) {
        w.norm_terms += 1;
        v = v.max(div(value.mag(), m.scales()[i])?);
    }
    Ok(v)
}
/// Labels name declared coordinates and units. They are not a proof of
/// physical equivalence; the client explicitly declares the maps/readouts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub id: u64,
    pub units: u64,
    pub metric: FrozenMetric,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chart {
    pub state: Space,
    pub equation: Space,
    pub model: u64,
    pub domain: u64,
    pub epoch: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub run: u64,
    pub attempt: u64,
    pub stage: u64,
    pub iterate: u64,
    pub epoch: u64,
}
struct Map {
    from: Space,
    to: Space,
    matrix: MatrixBox,
}
impl Map {
    fn new(from: Space, to: Space, a: &DenseMatrix) -> R<Self> {
        let matrix = MatrixBox::from_dense(a)?;
        if matrix.shape() != (to.metric.len(), from.metric.len()) {
            return Err(ConnectionError::Shape);
        }
        Ok(Self { from, to, matrix })
    }
}
pub struct StateMap(Map);
pub struct EquationMap(Map);
pub struct Readout(Map);
impl StateMap {
    pub fn new(from: Space, to: Space, a: &DenseMatrix) -> R<Self> {
        Ok(Self(Map::new(from, to, a)?))
    }
}
impl EquationMap {
    pub fn new(from: Space, to: Space, a: &DenseMatrix) -> R<Self> {
        Ok(Self(Map::new(from, to, a)?))
    }
}
impl Readout {
    pub fn new(from: Space, to: Space, a: &DenseMatrix) -> R<Self> {
        Ok(Self(Map::new(from, to, a)?))
    }
}
/// Actual shifted pencil, not mass inverse. Approximate inverse R from the
/// existing LU routine is admitted only after outward ||I-RD||_X<1.
/// Both scaled spaces are explicit. No inverse estimate from determinant alone.
#[derive(Debug)]
pub struct Pencil<'a> {
    chart: Chart,
    target: &'a LinearTargetId,
    h: f64,
    gamma: f64,
    z: Interval,
    m: MatrixBox,
    l: MatrixBox,
    d: MatrixBox,
    approximate_inverse: MatrixBox,
    inverse_gain: f64,
    contraction: f64,
}
impl<'a> Pencil<'a> {
    pub fn bind(
        chart: Chart,
        target: &'a LinearTargetId,
        m: &DenseMatrix,
        l: &DenseMatrix,
        h: f64,
        gamma: f64,
        w: &mut ConnectionWork,
    ) -> R<Self> {
        ar(check_binary64_environment())?;
        let n = chart.state.metric.len();
        if chart.equation.metric.len() != n
            || target.dim() != n
            || target.metric() != &chart.state.metric
        {
            return Err(ConnectionError::Shape);
        }
        if target.model_epoch() != Some(chart.epoch) {
            return Err(ConnectionError::EpochMismatch);
        }
        if target.assembly_uncertainty() != AssemblyUncertainty::Exact {
            return Err(ConnectionError::UncertainTarget);
        }
        if !h.is_finite() || h < 0. || !gamma.is_finite() {
            return Err(ConnectionError::Nonfinite);
        }
        let m = MatrixBox::from_dense(m)?;
        let l = MatrixBox::from_dense(l)?;
        if m.shape() != (n, n) || l.shape() != (n, n) {
            return Err(ConnectionError::Shape);
        }
        let z = mul(p(h)?, p(gamma)?)?;
        w.pencil_entries += (n * n) as u64;
        let d = m.difference(&l.scale(z)?)?;
        match target.operator_kind() {
            OperatorKind::Represented { matrix } => {
                for (i, row) in matrix.iter().enumerate().take(n) {
                    for (j, &value) in row.iter().enumerate().take(n) {
                        let a = d.data[i][j];
                        if a.lo != value || a.hi != value {
                            return Err(ConnectionError::TargetMismatch);
                        }
                    }
                }
            }
            OperatorKind::Shifted {
                jacobian,
                h: hh,
                gamma: gg,
            } => {
                if !m.exact_identity()
                    || h.to_bits() != hh.to_bits()
                    || gamma.to_bits() != gg.to_bits()
                {
                    return Err(ConnectionError::TargetMismatch);
                }
                for (i, row) in jacobian.iter().enumerate().take(n) {
                    for (j, value) in row.iter().enumerate().take(n) {
                        if l.data[i][j].lo.to_bits() != value.to_bits() {
                            return Err(ConnectionError::TargetMismatch);
                        }
                    }
                }
            }
        }
        let mut data = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                data.push(mid(d.data[i][j])?);
            }
        }
        let a = ar(DenseMatrix::new(n, n, data))?;
        w.inverse_setups += 1;
        w.inverse_columns += n as u64;
        let r = inverse(&a).map_err(|_| ConnectionError::ShiftNotCertified)?;
        if !r.as_slice().iter().all(|x| x.is_finite()) {
            return Err(ConnectionError::ShiftNotCertified);
        }
        let r = MatrixBox::from_dense(&r)?;
        let contraction = MatrixBox::identity(n)
            .difference(&r.product(&d, w)?)?
            .norm(&chart.state.metric, &chart.state.metric, w)?;
        if contraction >= 1. {
            return Err(ConnectionError::ShiftNotCertified);
        }
        let denom = ar(sub_down(1., contraction))?;
        if denom <= 0. {
            return Err(ConnectionError::ShiftNotCertified);
        }
        let inverse_gain = div(
            r.norm(&chart.equation.metric, &chart.state.metric, w)?,
            denom,
        )?;
        if inverse_gain <= 0. {
            return Err(ConnectionError::ShiftNotCertified);
        }
        Ok(Self {
            chart,
            target,
            h,
            gamma,
            z,
            m,
            l,
            d,
            approximate_inverse: r,
            inverse_gain,
            contraction,
        })
    }
    pub fn chart(&self) -> Chart {
        self.chart
    }
    pub fn target(&self) -> &LinearTargetId {
        self.target
    }
    pub fn inverse_gain(&self) -> f64 {
        self.inverse_gain
    }
    pub fn contraction(&self) -> f64 {
        self.contraction
    }
}
#[derive(Debug)]
pub struct Snapshot<'p, 'a, 'v> {
    pencil: &'p Pencil<'a>,
    stamp: Stamp,
    b: &'v [f64],
    x: &'v [f64],
}
impl<'p, 'a, 'v> Snapshot<'p, 'a, 'v> {
    pub fn bind(
        pencil: &'p Pencil<'a>,
        stamp: Stamp,
        b: Option<&'v [f64]>,
        x: &'v [f64],
    ) -> R<Self> {
        if stamp.epoch != pencil.chart.epoch {
            return Err(ConnectionError::EpochMismatch);
        }
        let b = b.ok_or(ConnectionError::MissingFullInput)?;
        let n = pencil.chart.state.metric.len();
        vecbox(b, n)?;
        vecbox(x, n)?;
        Ok(Self {
            pencil,
            stamp,
            b,
            x,
        })
    }
    fn current(&self, now: Stamp) -> R<()> {
        if self.stamp.epoch != now.epoch {
            return Err(ConnectionError::EpochMismatch);
        }
        if self.stamp.iterate != now.iterate {
            return Err(ConnectionError::StaleIterate);
        }
        if self.stamp != now {
            return Err(ConnectionError::ContextMismatch);
        }
        Ok(())
    }
    fn residual(&self, w: &mut ConnectionWork) -> R<V> {
        let n = self.pencil.chart.state.metric.len();
        w.full_residual_products += 1;
        minus(
            &vecbox(self.b, n)?,
            &self.pencil.d.apply(&vecbox(self.x, n)?, w)?,
            n,
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResidualSign {
    RhsMinusLhs,
    LhsMinusRhs,
}
/// Consistency of a declared point residual with recomputed interval. A
/// caller's rounded/point claim is never used instead of the full residual.
pub fn check_residual_claim(
    s: &Snapshot<'_, '_, '_>,
    now: Stamp,
    claim: &[f64],
    sign: ResidualSign,
    w: &mut ConnectionWork,
) -> R<()> {
    ar(check_binary64_environment())?;
    s.current(now)?;
    let n = s.pencil.chart.state.metric.len();
    vecbox(claim, n)?;
    let r = s.residual(w)?;
    for i in 0..n {
        let q = match sign {
            ResidualSign::RhsMinusLhs => claim[i],
            ResidualSign::LhsMinusRhs => -claim[i],
        };
        if !r[i].contains(q) {
            return Err(ConnectionError::ResidualMismatch);
        }
    }
    Ok(())
}
pub struct Maps<'a> {
    pub p: &'a StateMap,
    pub u: &'a EquationMap,
    pub c: &'a Readout,
    pub c_bar: &'a Readout,
}
#[derive(Debug)]
pub struct ConnectionNumbers {
    pub mass_defect: MatrixBox,
    pub linear_defect: MatrixBox,
    pub shifted_defect: MatrixBox,
    pub readout_defect: MatrixBox,
    pub rhs_defect: V,
    pub source_residual: V,
    pub target_residual: V,
    pub forcing: V,
    pub transported_direct: V,
    pub transported_enclosure: V,
    pub inverse_remainder_norm: f64,
    pub readout_mismatch: V,
    pub physical_direct: V,
    pub physical_enclosure: V,
    pub signed_physical_bound: f64,
    pub physical_bound: f64,
    pub direct_physical_bound: f64,
    pub transport_bound: f64,
    pub source_residual_norm: f64,
    pub target_residual_norm: f64,
    pub source_goal_correction_bound: f64,
    pub target_goal_correction_bound: f64,
    pub mass_defect_norm: f64,
    pub linear_defect_norm: f64,
    pub shifted_defect_norm: f64,
}
/// Sealed result owns the numbers and borrows the actual snapshots/maps.
/// Status is verified only for declared represented algebra, not callback identity.
pub struct Connection<'s, 'a, 'b, 'm> {
    source: &'s Snapshot<'s, 'a, 's>,
    target: &'s Snapshot<'s, 'b, 's>,
    maps: Maps<'m>,
    numbers: ConnectionNumbers,
}
impl Connection<'_, '_, '_, '_> {
    pub fn numbers(&self) -> &ConnectionNumbers {
        &self.numbers
    }
    pub fn stamp(&self) -> Stamp {
        self.source.stamp
    }
    pub fn source_target(&self) -> &LinearTargetId {
        self.source.pencil.target
    }
    pub fn target_target(&self) -> &LinearTargetId {
        self.target.pencil.target
    }
    pub fn output_space(&self) -> Space {
        self.maps.c.0.to
    }
}
pub fn connect<'s, 'a, 'b, 'm>(
    source: &'s Snapshot<'s, 'a, 's>,
    target: &'s Snapshot<'s, 'b, 's>,
    now: Stamp,
    maps: Maps<'m>,
    w: &mut ConnectionWork,
) -> R<Connection<'s, 'a, 'b, 'm>> {
    ar(check_binary64_environment())?;
    source.current(now)?;
    target.current(now)?;
    let a = source.pencil;
    let b = target.pencil;
    if a.chart.domain != b.chart.domain {
        return Err(ConnectionError::ContextMismatch);
    }
    if a.h.to_bits() != b.h.to_bits() || a.gamma.to_bits() != b.gamma.to_bits() {
        return Err(ConnectionError::ShiftMismatch);
    }
    let (p, u, c, cb) = (&maps.p.0, &maps.u.0, &maps.c.0, &maps.c_bar.0);
    if p.from != a.chart.state
        || p.to != b.chart.state
        || u.from != a.chart.equation
        || u.to != b.chart.equation
        || c.from != a.chart.state
        || cb.from != b.chart.state
    {
        return Err(ConnectionError::SpaceMismatch);
    }
    if c.to != cb.to {
        return Err(ConnectionError::OutputMismatch);
    }
    let (n, m, q) = (
        a.chart.state.metric.len(),
        b.chart.state.metric.len(),
        c.to.metric.len(),
    );
    let x = vecbox(source.x, n)?;
    let y = vecbox(target.x, m)?;
    let em = u
        .matrix
        .product(&a.m, w)?
        .difference(&b.m.product(&p.matrix, w)?)?;
    let el = u
        .matrix
        .product(&a.l, w)?
        .difference(&b.l.product(&p.matrix, w)?)?;
    let ed = em.difference(&el.scale(a.z)?)?;
    let ec = c.matrix.difference(&cb.matrix.product(&p.matrix, w)?)?;
    let rhs_defect = minus(
        &u.matrix.apply(&vecbox(source.b, n)?, w)?,
        &vecbox(target.b, m)?,
        m,
    )?;
    let rho = source.residual(w)?;
    let rb = target.residual(w)?;
    let forcing = plus(
        &minus(
            &minus(&rhs_defect, &ed.apply(&x, w)?, m)?,
            &u.matrix.apply(&rho, w)?,
            m,
        )?,
        &rb,
        m,
    )?;
    let delta = minus(&p.matrix.apply(&x, w)?, &y, m)?;
    let mismatch = ec.apply(&x, w)?;
    let physical = minus(&c.matrix.apply(&x, w)?, &cb.matrix.apply(&y, w)?, q)?;
    let nr = norm(&rho, &a.chart.equation.metric, w)?;
    let nb = norm(&rb, &b.chart.equation.metric, w)?;
    let cn = c.matrix.norm(&a.chart.state.metric, &c.to.metric, w)?;
    let cbn = cb.matrix.norm(&b.chart.state.metric, &cb.to.metric, w)?;
    let transport_bound = times(b.inverse_gain, norm(&forcing, &b.chart.equation.metric, w)?)?;
    // delta = R F + (I-R Dbar) delta. Retain the signed components
    // of R F and enclose the remaining error using the verified gain.
    let inverse_remainder_norm = times(b.contraction, transport_bound)?;
    let mut transported_enclosure = b.approximate_inverse.apply(&forcing, w)?;
    for (i, value) in transported_enclosure.iter_mut().enumerate().take(m) {
        let r = times(inverse_remainder_norm, b.chart.state.metric.scales()[i])?;
        *value = add(*value, ar(Interval::new(-r, r))?)?;
    }
    let physical_enclosure = plus(&mismatch, &cb.matrix.apply(&transported_enclosure, w)?, q)?;
    let signed_physical_bound = norm(&physical_enclosure, &c.to.metric, w)?;
    let physical_bound = up(
        norm(&mismatch, &c.to.metric, w)?,
        times(cbn, transport_bound)?,
    )?;
    let numbers = ConnectionNumbers {
        mass_defect_norm: em.norm(&a.chart.state.metric, &b.chart.equation.metric, w)?,
        linear_defect_norm: el.norm(&a.chart.state.metric, &b.chart.equation.metric, w)?,
        shifted_defect_norm: ed.norm(&a.chart.state.metric, &b.chart.equation.metric, w)?,
        mass_defect: em,
        linear_defect: el,
        shifted_defect: ed,
        readout_defect: ec,
        rhs_defect,
        source_residual: rho,
        target_residual: rb,
        forcing,
        transported_direct: delta,
        transported_enclosure,
        inverse_remainder_norm,
        readout_mismatch: mismatch,
        physical_direct: physical,
        physical_enclosure,
        signed_physical_bound,
        physical_bound,
        direct_physical_bound: norm(&physical, &c.to.metric, w)?,
        transport_bound,
        source_residual_norm: nr,
        target_residual_norm: nb,
        source_goal_correction_bound: times(cn, times(a.inverse_gain, nr)?)?,
        target_goal_correction_bound: times(cbn, times(b.inverse_gain, nb)?)?,
    };
    Ok(Connection {
        source,
        target,
        maps,
        numbers,
    })
}
#[derive(Debug)]
pub struct ProjectionNumbers {
    pub left_inverse_defect: MatrixBox,
    pub image_defect: MatrixBox,
    pub quotient_defect: MatrixBox,
    pub off_image_rhs: V,
    pub full_residual: V,
    pub projected_full_residual: V,
    pub lifted_candidate_defect: V,
    pub full_residual_norm: f64,
}
/// Special identity-mass chart: explicit V lift and W restriction; W is
/// declared both state/equation map here, not assumed equal in general.
pub fn audit_projection(
    connection: &Connection<'_, '_, '_, '_>,
    lift: &StateMap,
    w: &mut ConnectionWork,
) -> R<ProjectionNumbers> {
    ar(check_binary64_environment())?;
    let a = connection.source.pencil;
    let b = connection.target.pencil;
    let (p, u, v) = (&connection.maps.p.0, &connection.maps.u.0, &lift.0);
    if !a.m.exact_identity()
        || !b.m.exact_identity()
        || !p.matrix.same(&u.matrix)
        || v.from != b.chart.state
        || v.to != a.chart.state
    {
        return Err(ConnectionError::UnsupportedProjection);
    }
    let (n, m) = (a.chart.state.metric.len(), b.chart.state.metric.len());
    w.projection_checks += 1;
    let left = p
        .matrix
        .product(&v.matrix, w)?
        .difference(&MatrixBox::identity(m))?;
    let image =
        a.l.product(&v.matrix, w)?
            .difference(&v.matrix.product(&b.l, w)?)?;
    let quotient = p
        .matrix
        .product(&a.l, w)?
        .difference(&b.l.product(&p.matrix, w)?)?;
    let src = vecbox(connection.source.b, n)?;
    let off = minus(&src, &v.matrix.apply(&u.matrix.apply(&src, w)?, w)?, n)?;
    let full = connection.source.residual(w)?;
    let projected = u.matrix.apply(&full, w)?;
    let lift_defect = minus(
        &vecbox(connection.source.x, n)?,
        &v.matrix.apply(&vecbox(connection.target.x, m)?, w)?,
        n,
    )?;
    Ok(ProjectionNumbers {
        left_inverse_defect: left,
        image_defect: image,
        quotient_defect: quotient,
        off_image_rhs: off,
        full_residual: full,
        projected_full_residual: projected,
        lifted_candidate_defect: lift_defect,
        full_residual_norm: norm(&full, &a.chart.equation.metric, w)?,
    })
}

/// Outwardly enclosed single-vector pencil defect contraction ratio
/// `theta = ||D_0^(-1) (D - D_0) v||_2 / ||v||_2` (FRG Part I Sec. XVI.D, Eqs. 256-259).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct PencilContractionReport {
    pub theta_lo: f64,
    pub theta_hi: f64,
    pub probe_norm_lo: f64,
    pub probe_norm_hi: f64,
    pub defect_norm_lo: f64,
    pub defect_norm_hi: f64,
}

/// Outwardly enclosed Euclidean norm bounds `(lo, hi)` for an arbitrary-dimension slice
/// without heap allocation, scaled by the max magnitude to prevent overflow/underflow.
fn slice_l2_bounds(x: &[f64]) -> R<(f64, f64)> {
    if x.is_empty() {
        return Err(ConnectionError::Shape);
    }
    let mut scale = 0.0_f64;
    for &v in x {
        if !v.is_finite() {
            return Err(ConnectionError::Nonfinite);
        }
        scale = scale.max(v.abs());
    }
    if scale == 0.0 {
        return Ok((0.0, 0.0));
    }
    let mut sum_lo = 0.0_f64;
    let mut sum_hi = 0.0_f64;
    for &v in x {
        let a = v.abs();
        if a == 0.0 {
            continue;
        }
        let s_lo = ar(div_down(a, scale))?.max(0.0);
        let s_hi = ar(div_up(a, scale))?;
        sum_lo = ar(add_down(sum_lo, ar(mul_down(s_lo, s_lo))?.max(0.0)))?.max(0.0);
        sum_hi = ar(add_up(sum_hi, ar(mul_up(s_hi, s_hi))?))?;
    }
    let lo = ar(mul_down(scale, ar(sqrt_down(sum_lo))?))?.max(0.0);
    let hi = fin(ar(mul_up(scale, ar(sqrt_up(sum_hi))?))?)?;
    Ok((lo, hi))
}

/// Compute outward bounds on the operator-pencil defect contraction ratio
/// `theta_split = ||D_0^(-1)(D - D_0) v||_2 / ||v||_2` from an arbitrary-dimension
/// probe vector `probe_v` and solved defect vector `solved_defect_u = D_0^(-1)(D - D_0) v`.
/// Zero heap allocations.
pub fn estimate_pencil_contraction_from_vectors(
    probe_v: &[f64],
    solved_defect_u: &[f64],
) -> R<PencilContractionReport> {
    ar(check_binary64_environment())?;
    if probe_v.is_empty() || probe_v.len() != solved_defect_u.len() {
        return Err(ConnectionError::Shape);
    }
    let (probe_norm_lo, probe_norm_hi) = slice_l2_bounds(probe_v)?;
    if probe_norm_lo == 0.0 {
        return Err(ConnectionError::MissingFullInput);
    }
    let (defect_norm_lo, defect_norm_hi) = slice_l2_bounds(solved_defect_u)?;
    let theta_lo = ar(div_down(defect_norm_lo, probe_norm_hi))?.max(0.0);
    let theta_hi = fin(ar(div_up(defect_norm_hi, probe_norm_lo))?)?;
    Ok(PencilContractionReport {
        theta_lo,
        theta_hi,
        probe_norm_lo,
        probe_norm_hi,
        defect_norm_lo,
        defect_norm_hi,
    })
}

/// Outwardly enclosed range + complement residual norm summary for arbitrary dimension
/// (FRG Part I Eq. 260 & Sec. XVII.A Eq. 274).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct SubspaceComplementResidualReport {
    pub parallel_norm_lo: f64,
    pub parallel_norm_hi: f64,
    pub complement_norm_hi: f64,
    pub rhs_norm_lo: f64,
    pub rhs_norm_hi: f64,
}

/// Certify outward norm bounds on `(rhs, W x_par, b - W x_par)` with zero heap allocations.
pub fn certify_subspace_complement_norms(
    rhs: &[f64],
    parallel_wx: &[f64],
    complement_r: &[f64],
) -> R<SubspaceComplementResidualReport> {
    ar(check_binary64_environment())?;
    if rhs.is_empty() || rhs.len() != parallel_wx.len() || rhs.len() != complement_r.len() {
        return Err(ConnectionError::Shape);
    }
    let (rhs_norm_lo, rhs_norm_hi) = slice_l2_bounds(rhs)?;
    let (parallel_norm_lo, parallel_norm_hi) = slice_l2_bounds(parallel_wx)?;
    let (_comp_lo, complement_norm_hi) = slice_l2_bounds(complement_r)?;
    Ok(SubspaceComplementResidualReport {
        parallel_norm_lo,
        parallel_norm_hi,
        complement_norm_hi,
        rhs_norm_lo,
        rhs_norm_hi,
    })
}

/// Stratified routing chamber decision with Lipschitz boundary margin (FRG Part II Eq. 289).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChamberDecision {
    /// Upper contraction bound lies strictly inside the certified safe interior (`theta_hi <= threshold - margin`).
    CertifiedFast,
    /// Upper contraction bound falls in the boundary uncertainty strip `(threshold - margin, threshold]`; abstain to safe arm.
    BoundaryAbstainToSafe,
    /// Upper contraction bound violates the fast-arm chamber (`theta_hi > threshold`); refuse fast arm.
    RefuseFast,
}

/// Stratified chamber-wall safety margin certificate (FRG Part II Thm. VI.1 & Eq. 289).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct ChamberMarginCertificate {
    pub theta_hi: f64,
    pub threshold: f64,
    pub lipschitz_margin: f64,
    pub margin_signed: f64,
    pub decision: ChamberDecision,
}

impl ChamberMarginCertificate {
    /// Classify a pencil contraction upper bound `theta_hi` against `threshold` with safety
    /// margin `lipschitz_margin >= 0.0`.
    pub fn classify(theta_hi: f64, threshold: f64, lipschitz_margin: f64) -> R<Self> {
        ar(check_binary64_environment())?;
        if !theta_hi.is_finite()
            || !threshold.is_finite()
            || !lipschitz_margin.is_finite()
            || theta_hi < 0.0
            || threshold <= 0.0
            || lipschitz_margin < 0.0
            || lipschitz_margin >= threshold
        {
            return Err(ConnectionError::Nonfinite);
        }
        let safe_limit = ar(sub_down(threshold, lipschitz_margin))?;
        let margin_signed = threshold - theta_hi;
        let decision = if theta_hi <= safe_limit {
            ChamberDecision::CertifiedFast
        } else if theta_hi <= threshold {
            ChamberDecision::BoundaryAbstainToSafe
        } else {
            ChamberDecision::RefuseFast
        };
        Ok(Self {
            theta_hi,
            threshold,
            lipschitz_margin,
            margin_signed,
            decision,
        })
    }
}

/// Guarded mode-junction history witness (FRG Part II Sec. III, Def. III.10) preventing
/// mode chattering across accepted steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct GuardedModeWitness {
    pub t_bits: u64,
    pub mode_id: u32,
    pub theta_hi: f64,
    pub consecutive_accepts: u32,
}

impl GuardedModeWitness {
    /// Record an accepted step under `mode_id` at clock `t` and contraction certificate `theta_hi`.
    pub fn record_accept(&mut self, t: f64, mode_id: u32, theta_hi: f64) {
        if self.mode_id == mode_id && self.consecutive_accepts > 0 {
            self.consecutive_accepts = self.consecutive_accepts.saturating_add(1);
        } else {
            self.mode_id = mode_id;
            self.consecutive_accepts = 1;
        }
        self.t_bits = t.to_bits();
        self.theta_hi = theta_hi;
    }

    /// True if mode switching should be suppressed to prevent hysteresis chattering.
    pub fn should_hysteresis_hold(&self, min_dwell_accepts: u32) -> bool {
        self.consecutive_accepts > 0 && self.consecutive_accepts < min_dwell_accepts
    }
}
