//! N05: signed fixed-attempt scalar readout, with an explicitly inexact dual.
//! All certified leaves come from the sealed N03 analytic model and current
//! residual enclosure. This is not a continuous adjoint or an LTE certificate.
use crate::frg_attempt::AttemptContext;
use crate::frg_stage_enclosure::{
    AffinePrepared, MAX_DIMENSION as N, MAX_STAGES as S, StageEnclosure, StageVector,
};
use rodas5p_core::{
    CoreResult, DenseMatrix, LuFactorization, LuSolveWorkspace,
    directed::{Interval, add_up, check_binary64_environment, div_down, mul_up, sub_down},
    residual_gain::OperatorKind,
};

type IMat = [[Interval; N]; N];
type G<T> = Result<T, DualError>;
const Z: Interval = Interval { lo: 0., hi: 0. };
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DualError {
    Context,
    Shape,
    MissingLeaf,
    Nonfinite,
    Arithmetic,
    Solve,
    InvalidBudget,
}
fn ar<T>(v: CoreResult<T>) -> G<T> {
    v.map_err(|_| DualError::Arithmetic)
}
fn finite(v: f64) -> G<f64> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(DualError::Arithmetic)
    }
}
fn p(v: f64) -> G<Interval> {
    ar(Interval::point(v))
}
fn add(a: Interval, b: Interval) -> G<Interval> {
    ar(a.add(b))
}
fn sub(a: Interval, b: Interval) -> G<Interval> {
    ar(a.sub(b))
}
fn mul(a: Interval, b: Interval) -> G<Interval> {
    ar(a.mul(b))
}
fn scale(a: Interval, b: f64) -> G<Interval> {
    ar(a.scale(b))
}
fn up(a: f64, b: f64) -> G<f64> {
    finite(ar(add_up(a, b))?)
}
fn times(a: f64, b: f64) -> G<f64> {
    finite(ar(mul_up(a, b))?)
}
fn mid(a: Interval) -> G<f64> {
    finite(a.lo * 0.5 + a.hi * 0.5)
}
fn dot_dual_norm(x: &[Interval], scale: &[f64]) -> G<f64> {
    let mut v = 0.;
    for (x, s) in x.iter().zip(scale) {
        v = up(v, times(x.mag(), *s)?)?;
    }
    Ok(v)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Main,
    Embedded,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub row: Row,
    pub covector: StageVector,
    pub tolerance: f64,
}
impl Goal {
    fn row<'a>(&self, c: &'a AttemptContext<'_>) -> &'a [f64] {
        match self.row {
            Row::Main => &c.tableau().b,
            Row::Embedded => &c.tableau().btilde,
        }
    }
    fn check(&self, n: usize) -> G<()> {
        if !self.tolerance.is_finite()
            || self.tolerance < 0.
            || !self.covector.iter().all(|v| v.is_finite())
            || self.covector[n..].iter().any(|v| *v != 0.)
        {
            return Err(DualError::InvalidBudget);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct DualWork {
    pub derivative_leaves: u64,
    pub target_entries: u64,
    pub coupling_entries: u64,
    pub factorization_setups: u64,
    pub workspace_setups: u64,
    pub transpose_block_products: u64,
    pub transpose_solves: u64,
    pub residual_block_products: u64,
    pub pairing_terms: u64,
    pub norm_terms: u64,
    pub radius_terms: u64,
    pub budget_edges: u64,
    pub jvp_calls: u64,
    pub iterative_dual_iterations: u64,
    pub solver_attempt_rejections: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DualOrigin {
    BackwardDense,
    SuppliedPoint,
}
/// A point dual may be arbitrarily inaccurate: its residual is recomputed.
#[derive(Clone, Debug)]
pub struct SignedNumbers {
    pub pairing: Interval,
    pub center: f64,
    pub pairing_radius: f64,
    pub nonlinear_radius: f64,
    pub dual_radius: f64,
    pub radius: f64,
    pub interval: Interval,
    pub absolute_bound: f64,
    pub forward_bound: f64,
    pub zeta: [f64; S],
    pub jacobian_defect: [f64; S],
    pub hessian: [f64; S],
    pub dual_norm: [f64; S],
    pub dual_residual_norm: [f64; S],
    pub psi: [StageVector; S],
    pub residual_weights: [f64; S],
    pub weighted_majorant: f64,
    pub work: DualWork,
    pub origin: DualOrigin,
}
/// Evidence borrows the actual N03 stage enclosure and retains the selected
/// scalar goal. Numeric fields may be copied as diagnostics, not as evidence.
#[derive(Debug)]
pub struct SignedReadout<'g, 'p, 'a, 'b> {
    enclosure: &'g StageEnclosure<'p, 'a, 'b>,
    goal: Goal,
    numbers: SignedNumbers,
}
impl<'g, 'p, 'a, 'b> SignedReadout<'g, 'p, 'a, 'b> {
    pub fn enclosure(&self) -> &'g StageEnclosure<'p, 'a, 'b> {
        self.enclosure
    }
    pub fn goal(&self) -> Goal {
        self.goal
    }
    pub fn numbers(&self) -> &SignedNumbers {
        &self.numbers
    }
}
impl std::ops::Deref for SignedReadout<'_, '_, '_, '_> {
    type Target = SignedNumbers;
    fn deref(&self) -> &Self::Target {
        &self.numbers
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    ForwardOnly,
    SignedRefinement,
    Unresolved,
}
/// Both compare the same scalar absolute-error target on the same candidate.
/// A signed result need not be constructed if the forward bound suffices.
#[derive(Debug)]
pub struct PolicyResult<'g, 'p, 'a, 'b> {
    pub policy: Policy,
    pub forward: f64,
    pub signed: Option<SignedReadout<'g, 'p, 'a, 'b>>,
    pub unavailable: Option<DualError>,
}
/// Evaluate the same goal and candidate. If forward suffices, do no dual work.
/// A missing optional leaf never suppresses the already valid forward bound.
pub fn select_policy<'g, 'p, 'a, 'b>(
    e: &'g StageEnclosure<'p, 'a, 'b>,
    current: &AttemptContext<'_>,
    g: &Goal,
    shift: Option<f64>,
) -> G<PolicyResult<'g, 'p, 'a, 'b>> {
    let forward = forward_bound(e, current, g)?;
    if forward <= g.tolerance {
        return Ok(PolicyResult {
            policy: Policy::ForwardOnly,
            forward,
            signed: None,
            unavailable: None,
        });
    }
    let Some(shift) = shift else {
        return Ok(PolicyResult {
            policy: Policy::Unresolved,
            forward,
            signed: None,
            unavailable: Some(DualError::MissingLeaf),
        });
    };
    match DualSystem::new(e, current, shift).and_then(|d| d.solve(g)) {
        Ok(signed) => {
            let policy = if signed.absolute_bound <= g.tolerance {
                Policy::SignedRefinement
            } else {
                Policy::Unresolved
            };
            Ok(PolicyResult {
                policy,
                forward,
                signed: Some(signed),
                unavailable: None,
            })
        }
        Err(reason) => Ok(PolicyResult {
            policy: Policy::Unresolved,
            forward,
            signed: None,
            unavailable: Some(reason),
        }),
    }
}

fn goal_norm(e: &StageEnclosure<'_, '_, '_>, g: &Goal) -> G<f64> {
    let c = e.context();
    g.check(c.dimension())?;
    let mut v = 0.;
    for i in 0..c.dimension() {
        v = up(v, times(g.covector[i].abs(), c.state_metric().scales()[i])?)?;
    }
    Ok(v)
}
pub fn forward_bound(
    e: &StageEnclosure<'_, '_, '_>,
    current: &AttemptContext<'_>,
    g: &Goal,
) -> G<f64> {
    ar(check_binary64_environment())?;
    e.context()
        .validate_current(current)
        .map_err(|_| DualError::Context)?;
    let r = match g.row {
        Row::Main => e.main(current),
        Row::Embedded => e.embedded(current),
    }
    .map_err(|_| DualError::MissingLeaf)?;
    times(r.bound(), goal_norm(e, g)?)
}
// For a_i = k_i(eta_i+sum_j beta_ij a_j), c^T a <= w^T eta.
// w_i=k_i(c_i+sum_{j>i} beta_ji w_j).
fn propagate(e: &StageEnclosure<'_, '_, '_>, c: [f64; S], work: &mut DualWork) -> G<[f64; S]> {
    propagate_from(e.gains(), |j, i| e.beta(j).map(|r| r[i]), c, work)
}
fn propagate_from(
    gains: &[f64],
    beta: impl Fn(usize, usize) -> Option<f64>,
    c: [f64; S],
    work: &mut DualWork,
) -> G<[f64; S]> {
    let s = gains.len();
    let mut w = [0.; S];
    for i in (0..s).rev() {
        let mut v = c[i];
        for j in i + 1..s {
            work.budget_edges += 1;
            v = up(v, times(beta(j, i).ok_or(DualError::MissingLeaf)?, w[j])?)?;
        }
        w[i] = times(gains[i], v)?;
    }
    Ok(w)
}

fn weighted_sum(w: &[f64], eta: &[f64]) -> G<f64> {
    if w.len() != eta.len() {
        return Err(DualError::Shape);
    }
    w.iter()
        .zip(eta)
        .try_fold(0., |t, (&a, &b)| up(t, times(a, b)?))
}
fn forward_weights(e: &StageEnclosure<'_, '_, '_>, g: &Goal, work: &mut DualWork) -> G<[f64; S]> {
    let mut c = [0.; S];
    let gn = goal_norm(e, g)?;
    for (i, &v) in g.row(e.context()).iter().enumerate() {
        c[i] = times(v.abs(), gn)?;
    }
    propagate(e, c, work)
}
/// Fixed stack storage of interval blocks. The point transpose solve is only
/// a proposal; the interval block residual, not its convergence flag, certifies.
pub struct DualSystem<'g, 'p, 'a, 'b> {
    enclosure: &'g StageEnclosure<'p, 'a, 'b>,
    d: IMat,
    blocks: [[IMat; S]; S],
    jacobian_defect: [f64; S],
    hessian: [f64; S],
    zeta: [f64; S],
    remainder_slope: [f64; S],
    work: DualWork,
}
impl<'g, 'p, 'a, 'b> DualSystem<'g, 'p, 'a, 'b> {
    /// Use midpoint of the exact represented center derivative plus an
    /// optional diagonal shift. The shift is a deliberate Japp defect fixture.
    pub fn new(
        e: &'g StageEnclosure<'p, 'a, 'b>,
        current: &AttemptContext<'_>,
        diagonal_shift: f64,
    ) -> G<Self> {
        e.context()
            .validate_current(current)
            .map_err(|_| DualError::Context)?;
        ar(check_binary64_environment())?;
        let c = e.context();
        let n = c.dimension();
        let s = c.tableau().stages();
        if n == 0 || n > N || s == 0 || s > S || !diagonal_shift.is_finite() {
            return Err(DualError::Shape);
        }
        let mut out = Self {
            enclosure: e,
            d: [[Z; N]; N],
            blocks: [[[[Z; N]; N]; S]; S],
            jacobian_defect: [0.; S],
            hessian: [0.; S],
            zeta: [0.; S],
            remainder_slope: [0.; S],
            work: DualWork::default(),
        };
        for i in 0..n {
            for j in 0..n {
                out.work.target_entries += 1;
                out.d[i][j] = match c.target().operator_kind() {
                    OperatorKind::Represented { matrix } => p(matrix[i][j])?,
                    OperatorKind::Shifted { jacobian, h, gamma } => sub(
                        p(if i == j { 1. } else { 0. })?,
                        mul(mul(p(*h)?, p(*gamma)?)?, p(jacobian[i][j])?)?,
                    )?,
                };
            }
        }
        let sx = c.state_metric().scales();
        let se = c.equation_metric().scales();
        let l = e.dual_frozen_l();
        for i in 0..s {
            out.work.derivative_leaves += 1;
            let (j, hess) = e
                .dual_linearization(i)
                .map_err(|_| DualError::MissingLeaf)?;
            let mut ja = [[0.; N]; N];
            let mut defect: f64 = 0.;
            for r in 0..n {
                let mut row = 0.;
                for q in 0..n {
                    ja[r][q] = finite(mid(j[r][q])? + if r == q { diagonal_shift } else { 0. })?;
                    let delta = sub(j[r][q], p(ja[r][q])?)?;
                    let ratio = ar(p(sx[q])?.div(p(se[r])?))?;
                    row = up(row, mul(delta, ratio)?.mag())?;
                }
                defect = defect.max(row);
            }
            out.jacobian_defect[i] = defect;
            out.hessian[i] = hess;
            let ri = e.argument_radii()[i];
            // zeta = h (eps R + H R^2/2). Factor out R for the
            // same-candidate nonnegative residual weights.
            let slope = times(c.h(), up(defect, times(times(hess, 0.5)?, ri)?)?)?;
            out.remainder_slope[i] = slope;
            out.zeta[i] = times(slope, ri)?;
            for j in 0..i {
                for r in 0..n {
                    for q in 0..n {
                        out.work.coupling_entries += 1;
                        out.blocks[i][j][r][q] = scale(
                            add(
                                scale(p(ja[r][q])?, c.tableau().alpha[(i, j)])?,
                                scale(p(l[r][q])?, c.tableau().gamma_matrix[(i, j)])?,
                            )?,
                            -c.h(),
                        )?;
                    }
                }
            }
        }
        Ok(out)
    }
    fn block(&self, j: usize, i: usize) -> &IMat {
        if i == j { &self.d } else { &self.blocks[j][i] }
    }
    /// Reuse one existing core LU factor of the approximate D^T, and one
    /// scratch workspace, across the backward triangular stage solves.
    pub fn solve(&self, g: &Goal) -> G<SignedReadout<'g, 'p, 'a, 'b>> {
        ar(check_binary64_environment())?;
        let c = self.enclosure.context();
        let n = c.dimension();
        let s = c.tableau().stages();
        g.check(n)?;
        let mut data = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                data.push(mid(self.d[j][i])?);
            }
        }
        let matrix = ar(DenseMatrix::new(n, n, data))?;
        let factor = LuFactorization::new(&matrix).map_err(|_| DualError::Solve)?;
        let mut ws = LuSolveWorkspace::new(n);
        let mut work = self.work;
        work.factorization_setups += 1;
        work.workspace_setups += 1;
        let mut psi = [[0.; N]; S];
        for i in (0..s).rev() {
            for q in 0..n {
                psi[i][q] = finite(g.row(c)[i] * g.covector[q])?;
            }
            for j in i + 1..s {
                work.transpose_block_products += 1;
                for q in 0..n {
                    for r in 0..n {
                        psi[i][q] = finite(psi[i][q] - mid(self.blocks[j][i][r][q])? * psi[j][r])?;
                    }
                }
            }
            work.transpose_solves += 1;
            factor
                .solve_in_place_with_workspace(&mut psi[i][..n], &mut ws)
                .map_err(|_| DualError::Solve)?;
        }
        self.evaluate_impl(g, &psi[..s], work, DualOrigin::BackwardDense)
    }
    /// Caller-supplied approximate dual; all local residual verification is
    /// counted, but its external generation cost is not claimed here.
    pub fn evaluate(&self, g: &Goal, psi: &[StageVector]) -> G<SignedReadout<'g, 'p, 'a, 'b>> {
        self.evaluate_impl(g, psi, self.work, DualOrigin::SuppliedPoint)
    }
    fn evaluate_impl(
        &self,
        g: &Goal,
        psi: &[StageVector],
        mut work: DualWork,
        origin: DualOrigin,
    ) -> G<SignedReadout<'g, 'p, 'a, 'b>> {
        ar(check_binary64_environment())?;
        let e = self.enclosure;
        let c = e.context();
        let n = c.dimension();
        let s = c.tableau().stages();
        g.check(n)?;
        if psi.len() != s
            || psi
                .iter()
                .any(|x| x.iter().any(|v| !v.is_finite()) || x[n..].iter().any(|v| *v != 0.))
        {
            return Err(DualError::Nonfinite);
        }
        let mut pair = Z;
        let mut pn = [0.; S];
        let mut sn = [0.; S];
        let mut nr = 0.;
        let mut dr = 0.;
        for i in 0..s {
            let mut pp = [Z; N];
            let mut sr = [Z; N];
            for q in 0..n {
                pp[q] = p(psi[i][q])?;
                sr[q] = mul(p(g.row(c)[i])?, p(g.covector[q])?)?;
                pair = add(
                    pair,
                    mul(pp[q], e.residual(i).ok_or(DualError::MissingLeaf)?[q])?,
                )?;
                work.pairing_terms += 1;
            }
            for j in i..s {
                let block = self.block(j, i);
                work.residual_block_products += 1;
                for q in 0..n {
                    for r in 0..n {
                        sr[q] = sub(sr[q], scale(block[r][q], psi[j][r])?)?;
                    }
                }
            }
            pn[i] = dot_dual_norm(&pp[..n], c.equation_metric().scales())?;
            sn[i] = dot_dual_norm(&sr[..n], c.state_metric().scales())?;
            work.norm_terms += 2 * n as u64;
            nr = up(nr, times(pn[i], self.zeta[i])?)?;
            dr = up(dr, times(sn[i], e.stage_radii()[i])?)?;
            work.radius_terms += 2;
        }
        let center = mid(pair)?;
        let pr = sub(pair, p(center)?)?.mag();
        let radius = up(up(nr, dr)?, pr)?;
        let interval = ar(Interval::new(
            ar(sub_down(center, radius))?,
            ar(add_up(center, radius))?,
        ))?;
        // A conservative residual-only majorant for budget allocation. Freeze
        // the actual candidate's dual and Taylor slope; recheck after changing k.
        let mut coeff = sn;
        for j in 0..s {
            for i in j + 1..s {
                coeff[j] = up(
                    coeff[j],
                    times(
                        times(pn[i], self.remainder_slope[i])?,
                        c.tableau().alpha[(i, j)].abs(),
                    )?,
                )?;
            }
        }
        let mut weights = propagate(e, coeff, &mut work)?;
        for i in 0..s {
            weights[i] = up(weights[i], pn[i])?;
        }
        let majorant = weighted_sum(&weights[..s], e.residual_norms())?;
        let mut copy = [[0.; N]; S];
        copy[..s].copy_from_slice(psi);
        Ok(SignedReadout {
            enclosure: e,
            goal: *g,
            numbers: SignedNumbers {
                pairing: pair,
                center,
                pairing_radius: pr,
                nonlinear_radius: nr,
                dual_radius: dr,
                radius,
                interval,
                absolute_bound: interval.mag(),
                forward_bound: forward_bound(e, c, g)?,
                zeta: self.zeta,
                jacobian_defect: self.jacobian_defect,
                hessian: self.hessian,
                dual_norm: pn,
                dual_residual_norm: sn,
                psi: copy,
                residual_weights: weights,
                weighted_majorant: majorant,
                work,
                origin,
            },
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BudgetMode {
    Forward,
    Signed { diagonal_shift: f64 },
}
#[derive(Clone, Debug)]
pub struct BudgetCheck {
    pub actual_majorants: [f64; 2],
    pub target_majorants: [f64; 2],
    pub targets_met: bool,
    pub budgets_met: bool,
    pub admitted: bool,
    pub work: [DualWork; 2],
}
/// No arbitrary user-authored weights are accepted. Goal identity, source
/// model and fixed attempt context are retained; changed candidates must
/// recompute all weights and test both the actual and proposed residuals.
pub struct BudgetCandidate<'g, 'p, 'a, 'b> {
    source: &'g StageEnclosure<'p, 'a, 'b>,
    goals: [Option<Goal>; 2],
    mode: BudgetMode,
    targets: [f64; S],
    pub planning_work: [DualWork; 2],
}
fn get_weights(
    e: &StageEnclosure<'_, '_, '_>,
    g: &Goal,
    mode: BudgetMode,
) -> G<([f64; S], DualWork)> {
    match mode {
        BudgetMode::Forward => {
            let mut work = DualWork::default();
            let w = forward_weights(e, g, &mut work)?;
            Ok((w, work))
        }
        BudgetMode::Signed { diagonal_shift } => {
            let x = DualSystem::new(e, e.context(), diagonal_shift)?.solve(g)?;
            Ok((x.residual_weights, x.work))
        }
    }
}
impl<'g, 'p, 'a, 'b> BudgetCandidate<'g, 'p, 'a, 'b> {
    pub fn propose(e: &'g StageEnclosure<'p, 'a, 'b>, goals: &[Goal], mode: BudgetMode) -> G<Self> {
        ar(check_binary64_environment())?;
        if goals.is_empty() || goals.len() > 2 {
            return Err(DualError::Shape);
        }
        let s = e.stage_radii().len();
        let mut targets = [0.; S];
        let mut cap = f64::MAX;
        let mut retained = [None; 2];
        let mut work = [DualWork::default(); 2];
        for (i, g) in goals.iter().enumerate() {
            g.check(e.context().dimension())?;
            let (w, cost) = get_weights(e, g, mode)?;
            work[i] = cost;
            retained[i] = Some(*g);
            let sum = w[..s].iter().try_fold(0., |t, &v| up(t, v))?;
            if sum > 0. {
                cap = cap.min(finite(ar(div_down(g.tolerance, sum))?)?.max(0.));
            }
        }
        if cap == f64::MAX {
            cap = 0.;
        }
        targets[..s].fill(finite(ar(div_down(cap, 2.0))?)?.max(0.0));
        Ok(Self {
            source: e,
            goals: retained,
            mode,
            targets,
            planning_work: work,
        })
    }
    pub fn targets(&self) -> &[f64] {
        &self.targets[..self.source.stage_radii().len()]
    }
    pub fn recheck(&self, e: &StageEnclosure<'_, '_, '_>) -> G<BudgetCheck> {
        ar(check_binary64_environment())?;
        self.source
            .context()
            .validate_current(e.context())
            .map_err(|_| DualError::Context)?;
        if !std::ptr::eq(self.source.dual_model(), e.dual_model()) {
            return Err(DualError::Context);
        }
        let s = e.stage_radii().len();
        let mut actual = [0.; 2];
        let mut target = [0.; 2];
        let mut budgets = true;
        let mut work = [DualWork::default(); 2];
        for (i, g) in self.goals.iter().flatten().enumerate() {
            let (w, cost) = get_weights(e, g, self.mode)?;
            work[i] = cost;
            actual[i] = weighted_sum(&w[..s], e.residual_norms())?;
            target[i] = weighted_sum(&w[..s], self.targets())?;
            budgets &= actual[i] <= g.tolerance && target[i] <= g.tolerance;
        }
        let met = e
            .residual_norms()
            .iter()
            .zip(self.targets())
            .all(|(&x, &t)| x <= t);
        Ok(BudgetCheck {
            actual_majorants: actual,
            target_majorants: target,
            targets_met: met,
            budgets_met: budgets,
            admitted: met && budgets,
            work,
        })
    }
}

/// Forward budget bound to one immutable prepared affine problem. The
/// backward weights are candidate-independent; actual residuals and both
/// majorants are still checked. No signed or nonlinear extension.
pub struct PreparedBudget<'g, 'p, 'a, 'b> {
    source: &'g AffinePrepared<'p, 'a, 'b>,
    goals: [Goal; 2],
    weights: [[f64; S]; 2],
    targets: [f64; S],
    pub planning_work: [DualWork; 2],
}
impl<'g, 'p, 'a, 'b> PreparedBudget<'g, 'p, 'a, 'b> {
    pub fn propose(source: &'g AffinePrepared<'p, 'a, 'b>, goals: [Goal; 2]) -> G<Self> {
        ar(check_binary64_environment())?;
        let ctx = source.context();
        let s = source.gains().len();
        let mut cap = f64::MAX;
        let mut weights = [[0.; S]; 2];
        let mut planning_work = [DualWork::default(); 2];
        for (i, g) in goals.iter().enumerate() {
            g.check(ctx.dimension())?;
            let mut gn = 0.;
            for j in 0..ctx.dimension() {
                gn = up(
                    gn,
                    times(g.covector[j].abs(), ctx.state_metric().scales()[j])?,
                )?;
            }
            let mut c = [0.; S];
            for (j, &v) in g.row(ctx).iter().enumerate() {
                c[j] = times(v.abs(), gn)?;
            }
            weights[i] = propagate_from(
                source.gains(),
                |j, k| source.beta(j).map(|r| r[k]),
                c,
                &mut planning_work[i],
            )?;
            let sum = weights[i][..s].iter().try_fold(0., |t, &v| up(t, v))?;
            if sum > 0. {
                cap = cap.min(finite(ar(div_down(g.tolerance, sum))?)?.max(0.));
            }
        }
        if cap == f64::MAX {
            cap = 0.;
        }
        let mut targets = [0.; S];
        targets[..s].fill(finite(ar(div_down(cap, 2.))?)?.max(0.));
        Ok(Self {
            source,
            goals,
            weights,
            targets,
            planning_work,
        })
    }
    pub fn targets(&self) -> &[f64] {
        &self.targets[..self.source.gains().len()]
    }
    pub fn recheck(&self, e: &StageEnclosure<'_, '_, '_>) -> G<BudgetCheck> {
        ar(check_binary64_environment())?;
        self.source
            .context()
            .validate_current(e.context())
            .map_err(|_| DualError::Context)?;
        if !self.source.matches_enclosure(e) {
            return Err(DualError::Context);
        }
        let s = self.source.gains().len();
        let mut actual = [0.; 2];
        let mut target = [0.; 2];
        let mut budgets = true;
        for i in 0..2 {
            actual[i] = weighted_sum(&self.weights[i][..s], e.residual_norms())?;
            target[i] = weighted_sum(&self.weights[i][..s], self.targets())?;
            budgets &= actual[i] <= self.goals[i].tolerance && target[i] <= self.goals[i].tolerance;
        }
        let met = e
            .residual_norms()
            .iter()
            .zip(self.targets())
            .all(|(&x, &t)| x <= t);
        Ok(BudgetCheck {
            actual_majorants: actual,
            target_majorants: target,
            targets_met: met,
            budgets_met: budgets,
            admitted: met && budgets,
            work: [DualWork::default(); 2],
        })
    }
}
