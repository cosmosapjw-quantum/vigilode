//! N08: bounded scalar discrete terminal-goal enclosure.
//! Sealed producers: declared quadratic maps, actual fixed-grid native
//! homogeneous affine RODAS5P and independently enclosed scalar decay flow.
//! No generic callback/DAE/adaptive-trace certificate.
use crate::{
    frg_attempt::{ArithmeticSemantics, AttemptContext, AttemptIdentity},
    frg_stage_dual::{DualSystem, DualWork, Goal, Row},
    frg_stage_enclosure::{AnalyticProblem, BetaMode, EnclosureWork, StageVector},
    scalar_linear_problem, sequential_matrix_free_step_with_inner_forcing,
};
use rodas5p_core::{
    CoreResult, DenseMatrix, LinearSolverConfig, Rodas5pCoefficients, WorkCounters,
    directed::{Interval, add_up, check_binary64_environment, mul_up},
    load_rodas5p_coefficients,
    residual_gain::{
        AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
    },
};
const ZERO: Interval = Interval { lo: 0., hi: 0. };
type G<T> = Result<T, GoalError>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalError {
    Shape,
    Nonfinite,
    Arithmetic,
    MissingTau,
    WrongReference,
    UnresolvedTrace,
    MissingOperatorDerivative,
    MissingConnection,
    StaleTangent,
    DuplicatePort,
    MissingPort,
    TubeOutsideDomain,
    NativeStep,
    StageWitness,
    ReadoutMismatch,
    Grid,
}
fn ar<T>(x: CoreResult<T>) -> G<T> {
    x.map_err(|_| GoalError::Arithmetic)
}
fn valid(v: Interval) -> G<Interval> {
    if v.lo.is_finite() && v.hi.is_finite() && v.lo <= v.hi {
        Ok(v)
    } else {
        Err(GoalError::Arithmetic)
    }
}
fn p(x: f64) -> G<Interval> {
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
fn scale(a: Interval, b: f64) -> G<Interval> {
    mul(a, p(b)?)
}
fn finite(a: f64) -> G<f64> {
    if a.is_finite() {
        Ok(a)
    } else {
        Err(GoalError::Arithmetic)
    }
}
fn up(a: f64, b: f64) -> G<f64> {
    finite(ar(add_up(a, b))?)
}
fn times(a: f64, b: f64) -> G<f64> {
    finite(ar(mul_up(a, b))?)
}
fn sym(a: f64) -> G<Interval> {
    ar(Interval::new(-a, a))
}
fn mid(a: Interval) -> G<f64> {
    finite(a.lo * 0.5 + a.hi * 0.5)
}
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    DeclaredDiscreteMap,
    ExactStageMethod,
    ExactOde,
    AdmittedFullState,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorPolicy {
    FixedIdentityMass,
    StateDependentUnbound,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    Identity,
    UnboundConnection,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalMode {
    Forward,
    Signed,
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub reference: Reference,
    pub operator: OperatorPolicy,
    pub boundary: Boundary,
    pub domain: Interval,
    pub tangent_shift: f64,
    pub dual_perturbation: f64,
    pub local_mode: LocalMode,
}
impl Options {
    fn check(self) -> G<()> {
        ar(check_binary64_environment())?;
        valid(self.domain)?;
        finite(self.tangent_shift)?;
        finite(self.dual_perturbation)?;
        if self.reference == Reference::AdmittedFullState {
            return Err(GoalError::UnresolvedTrace);
        }
        if self.operator != OperatorPolicy::FixedIdentityMass {
            return Err(GoalError::MissingOperatorDerivative);
        }
        if self.boundary != Boundary::Identity {
            return Err(GoalError::MissingConnection);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quadratic {
    pub a: f64,
    pub b: f64,
    pub c: f64,
}
impl Quadratic {
    fn value(self, x: Interval) -> G<Interval> {
        add(mul(add(scale(x, self.a)?, p(self.b)?)?, x)?, p(self.c)?)
    }
    fn derivative(self, x: f64) -> G<Interval> {
        add(scale(scale(p(x)?, self.a)?, 2.)?, p(self.b)?)
    }
    fn eval_point(self, x: f64) -> G<f64> {
        finite((self.a * x + self.b) * x + self.c)
    }
}
/// Optional point tangent proposal on the declared quadratic map. All
/// derivative discrepancy is still recomputed; stale context is refused.
#[derive(Clone, Copy, Debug)]
pub struct TangentProposal {
    pub step: usize,
    pub at: f64,
    pub map: Quadratic,
    pub value: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum PortKind {
    Initial,
    Stage,
    Assembly,
    Truncation,
    DeclaredMap,
    Connection,
    TerminalEvaluation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct PortId {
    pub step: usize,
    pub kind: PortKind,
}
/// Diagnostic validator; no caller-supplied port list creates a certificate.
pub fn validate_unique_ports(ids: &[PortId]) -> G<()> {
    for (i, id) in ids.iter().enumerate() {
        if ids[..i].contains(id) {
            return Err(GoalError::DuplicatePort);
        }
    }
    Ok(())
}
#[derive(Clone, Copy, Debug)]
pub struct Defect {
    pub id: PortId,
    pub interval: Interval,
}
#[derive(Clone, Debug)]
struct Local {
    at: f64,
    next: f64,
    tangent: Interval,
    proposal: f64,
    half_hessian: f64,
    ports: Vec<Defect>,
}
fn def(step: usize, kind: PortKind, interval: Interval) -> Defect {
    Defect {
        id: PortId { step, kind },
        interval,
    }
}
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct GlobalWork {
    pub native: WorkCounters,
    pub native_steps: u64,
    pub stage_rhs_intervals: u64,
    pub stage_derivative_intervals: u64,
    pub stage_target_witnesses: u64,
    pub stage_beta_blocks: u64,
    pub stage_bound_ops: u64,
    pub stage_witness_flops: u64,
    pub stage_readout_ops: u64,
    pub local_dual_setups: u64,
    pub local_dual_solves: u64,
    pub local_dual_products: u64,
    pub local_dual_residual_products: u64,
    pub local_dual_pairing_terms: u64,
    pub local_dual_norm_terms: u64,
    pub local_dual_budget_edges: u64,
    pub method_multiplier_stages: u64,
    pub exp_series_terms: u64,
    pub endpoint_assembly_terms: u64,
    pub global_forward_steps: u64,
    pub global_backward_steps: u64,
    pub global_pairing_terms: u64,
    pub global_dual_residual_terms: u64,
}
fn stage_work(w: &mut GlobalWork, s: EnclosureWork) {
    w.stage_rhs_intervals += s.rhs_interval_evaluations;
    w.stage_derivative_intervals += s.derivative_interval_evaluations;
    w.stage_target_witnesses += s.target_witness_calls;
    w.stage_beta_blocks += s.beta_blocks;
    w.stage_bound_ops += s.nonnegative_bound_operations;
    w.stage_witness_flops += s.witness_verification_flops;
}
fn dual_work(w: &mut GlobalWork, s: DualWork) {
    w.local_dual_setups += s.factorization_setups;
    w.local_dual_solves += s.transpose_solves;
    w.local_dual_products += s.transpose_block_products;
    w.local_dual_residual_products += s.residual_block_products;
    w.local_dual_pairing_terms += s.pairing_terms;
    w.local_dual_norm_terms += s.norm_terms;
    w.local_dual_budget_edges += s.budget_edges;
}
#[derive(Clone, Debug)]
pub struct StepReceipt {
    pub at: f64,
    pub next: f64,
    pub tangent: Interval,
    pub proposal: f64,
    pub derivative_defect: f64,
    pub half_hessian: f64,
    pub before_radius: f64,
    pub after_radius: f64,
    pub remainder_radius: f64,
    pub global_dual_residual: Interval,
    pub ports: Vec<Defect>,
}
#[derive(Clone, Debug)]
pub struct GoalNumbers {
    pub reference: Reference,
    pub computed_terminal: f64,
    pub computed_goal: f64,
    pub center: f64,
    pub radius: f64,
    pub interval: Interval,
    pub ideal_goal_difference: Interval,
    pub signed_pairing: Interval,
    pub pairing_radius: f64,
    pub map_remainder_radius: f64,
    pub global_dual_radius: f64,
    pub terminal_dual_radius: f64,
    pub terminal_remainder_radius: f64,
    pub forward_bound: f64,
    pub state_radii: Vec<f64>,
    pub dual: Vec<f64>,
    pub initial: Defect,
    pub terminal_evaluation: Defect,
    pub steps: Vec<StepReceipt>,
    pub work: GlobalWork,
}
/// The numbers are only produced by the sealed construction paths below;
/// there is no API to promote arbitrary supplied defect/tube intervals.
fn compose(
    o: Options,
    initial_reference: f64,
    initial_computed: f64,
    steps: Vec<Local>,
    goal: Quadratic,
    mut work: GlobalWork,
) -> G<GoalNumbers> {
    o.check()?;
    if steps.is_empty() || steps.len() > 63 {
        return Err(GoalError::Shape);
    }
    let n = steps.len();
    let e0 = sub(p(initial_reference)?, p(initial_computed)?)?;
    let initial = def(0, PortKind::Initial, e0);
    let mut radii = Vec::with_capacity(n + 1);
    radii.push(e0.mag());
    let mut receipts = Vec::with_capacity(n);
    let mut ids = vec![initial.id];
    let mut previous = initial_computed;
    for (i, s) in steps.iter().enumerate() {
        if !same(s.at, previous) {
            return Err(GoalError::Grid);
        }
        previous = s.next;
        let e = radii[i];
        let tube = add(p(s.at)?, sym(e)?)?;
        if tube.lo < o.domain.lo || tube.hi > o.domain.hi {
            return Err(GoalError::TubeOutsideDomain);
        }
        let eps = sub(s.tangent, p(s.proposal)?)?.mag();
        let rem = up(times(eps, e)?, times(times(s.half_hessian, e)?, e)?)?;
        let mut total = ZERO;
        for d in &s.ports {
            if d.id.step != i {
                return Err(GoalError::MissingPort);
            }
            ids.push(d.id);
            total = add(total, d.interval)?;
        }
        // Use independent exact-derivative enclosure for forward radius, not a
        // deliberately inaccurate tangent + discrepancy twice.
        let next = up(
            up(
                times(s.tangent.mag(), e)?,
                times(times(s.half_hessian, e)?, e)?,
            )?,
            total.mag(),
        )?;
        radii.push(next);
        work.global_forward_steps += 1;
        receipts.push(StepReceipt {
            at: s.at,
            next: s.next,
            tangent: s.tangent,
            proposal: s.proposal,
            derivative_defect: eps,
            half_hessian: s.half_hessian,
            before_radius: e,
            after_radius: next,
            remainder_radius: rem,
            global_dual_residual: ZERO,
            ports: s.ports.clone(),
        });
    }
    let yn = previous;
    let terminal_tube = add(p(yn)?, sym(radii[n])?)?;
    if terminal_tube.lo < o.domain.lo || terminal_tube.hi > o.domain.hi {
        return Err(GoalError::TubeOutsideDomain);
    }
    let c = goal.derivative(yn)?;
    let jhat = goal.eval_point(yn)?;
    let eval = sub(goal.value(p(yn)?)?, p(jhat)?)?;
    let terminal_evaluation = def(n, PortKind::TerminalEvaluation, eval);
    ids.push(terminal_evaluation.id);
    validate_unique_ports(&ids)?;
    let mut dual = vec![0.; n + 1];
    dual[n] = mid(c)?;
    for i in (0..n).rev() {
        dual[i] = finite(receipts[i].proposal * dual[i + 1])?;
        work.global_backward_steps += 1;
    }
    for (i, q) in dual.iter_mut().enumerate() {
        *q = finite(
            *q + if i % 2 == 0 {
                o.dual_perturbation
            } else {
                -o.dual_perturbation
            } / (i + 11) as f64,
        )?;
    }
    let mut pairing = scale(e0, dual[0])?;
    work.global_pairing_terms += 1;
    let (mut mr, mut dr) = (0., 0.);
    for i in 0..n {
        for d in &receipts[i].ports {
            pairing = add(pairing, scale(d.interval, dual[i + 1])?)?;
            work.global_pairing_terms += 1;
        }
        let s = sub(mul(p(receipts[i].proposal)?, p(dual[i + 1])?)?, p(dual[i])?)?;
        receipts[i].global_dual_residual = s;
        work.global_dual_residual_terms += 1;
        mr = up(mr, times(dual[i + 1].abs(), receipts[i].remainder_radius)?)?;
        dr = up(dr, times(s.mag(), radii[i])?)?;
    }
    let td = times(sub(c, p(dual[n])?)?.mag(), radii[n])?;
    let tr = times(times(goal.a.abs(), radii[n])?, radii[n])?;
    let nonpair = up(up(mr, dr)?, up(td, tr)?)?;
    let ideal = add(pairing, sym(nonpair)?)?;
    let pairing = add(pairing, eval)?;
    work.global_pairing_terms += 1;
    let center = mid(pairing)?;
    let pr = sub(pairing, p(center)?)?.mag();
    let radius = up(nonpair, pr)?;
    let interval = add(p(center)?, sym(radius)?)?;
    let forward = up(up(times(c.mag(), radii[n])?, tr)?, eval.mag())?;
    Ok(GoalNumbers {
        reference: o.reference,
        computed_terminal: yn,
        computed_goal: jhat,
        center,
        radius,
        interval,
        ideal_goal_difference: ideal,
        signed_pairing: pairing,
        pairing_radius: pr,
        map_remainder_radius: mr,
        global_dual_radius: dr,
        terminal_dual_radius: td,
        terminal_remainder_radius: tr,
        forward_bound: forward,
        state_radii: radii,
        dual,
        initial,
        terminal_evaluation,
        steps: receipts,
        work,
    })
}
/// Direct declared discrete maps; local defect is F_n(computed)-next.
/// This route cannot be relabeled exact-stage or exact-ODE.
pub fn quadratic_maps(
    o: Options,
    maps: &[Quadratic],
    computed: &[f64],
    initial_reference: f64,
    goal: Quadratic,
    proposals: Option<&[TangentProposal]>,
) -> G<GoalNumbers> {
    o.check()?;
    if o.reference == Reference::ExactOde {
        return Err(GoalError::MissingTau);
    }
    if o.reference != Reference::DeclaredDiscreteMap {
        return Err(GoalError::WrongReference);
    }
    if maps.is_empty()
        || maps.len() > 63
        || computed.len() != maps.len() + 1
        || proposals.is_some_and(|a| a.len() != maps.len())
    {
        return Err(GoalError::Shape);
    }
    let mut steps = Vec::with_capacity(maps.len());
    for (i, &m) in maps.iter().enumerate() {
        let y = computed[i];
        let next = computed[i + 1];
        let t = m.derivative(y)?;
        let b = if let Some(ps) = proposals {
            let q = ps[i];
            if q.step != i || !same(q.at, y) || q.map != m {
                return Err(GoalError::StaleTangent);
            }
            finite(q.value)?
        } else {
            finite(mid(t)? + o.tangent_shift)?
        };
        steps.push(Local {
            at: y,
            next,
            tangent: t,
            proposal: b,
            half_hessian: m.a.abs(),
            ports: vec![
                def(i, PortKind::DeclaredMap, sub(m.value(p(y)?)?, p(next)?)?),
                def(i, PortKind::Connection, ZERO),
            ],
        });
    }
    compose(
        o,
        initial_reference,
        computed[0],
        steps,
        goal,
        GlobalWork::default(),
    )
}
/// Exact represented scalar method multiplier via a second implementation of
/// the strict-lower K tableau, not a finite difference of rounded solver output.
fn method_multiplier(a: f64, h: f64, c: &Rodas5pCoefficients, w: &mut GlobalWork) -> G<Interval> {
    let s = c.stages();
    if s == 0 || s > 8 {
        return Err(GoalError::Shape);
    }
    let ha = mul(p(h)?, p(a)?)?;
    let d = sub(p(1.)?, scale(ha, c.gamma)?)?;
    if d.contains_zero() {
        return Err(GoalError::StageWitness);
    }
    let mut k = [ZERO; 8];
    let mut sum = ZERO;
    for i in 0..s {
        let mut arg = p(1.)?;
        let mut g = ZERO;
        for j in 0..i {
            arg = add(arg, scale(k[j], c.alpha[(i, j)])?)?;
            g = add(g, scale(k[j], c.gamma_matrix[(i, j)])?)?;
        }
        k[i] = div(mul(ha, add(arg, g)?)?, d)?;
        sum = add(sum, scale(k[i], c.b[i])?)?;
        w.method_multiplier_stages += 1;
    }
    add(p(1.)?, sum)
}
/// Alternating Taylor bounds for exp(-x), 0<=x<=1, exact-real
/// represented input. The 19th and 18th partial sums bracket the flow.
fn decay_multiplier(a: f64, h: f64, w: &mut GlobalWork) -> G<Interval> {
    let x = mul(p(-a)?, p(h)?)?;
    if x.lo < 0. || x.hi > 1. {
        return Err(GoalError::MissingTau);
    }
    let mut term = p(1.)?;
    let mut s = p(1.)?;
    let mut upper = 0.;
    for i in 1..=19 {
        term = div(mul(term, x)?, p(i as f64)?)?;
        s = if i % 2 == 0 {
            add(s, term)?
        } else {
            sub(s, term)?
        };
        w.exp_series_terms += 1;
        if i == 18 {
            upper = s.hi;
        }
    }
    ar(Interval::new(s.lo, upper))
}
#[derive(Clone, Debug)]
pub struct NativeRecord {
    pub index: usize,
    pub t: f64,
    pub h: f64,
    pub y: f64,
    pub next: f64,
    pub stages: [f64; 8],
    pub stage_defect: Interval,
    pub assembly_defect: Interval,
    pub tau: Interval,
    pub method_multiplier: Interval,
    pub native_error_norm: f64,
    pub accepted: bool,
}
#[derive(Clone, Debug)]
pub struct NativeGoal {
    pub goal: GoalNumbers,
    pub records: Vec<NativeRecord>,
}
/// Native solver calls are actually executed here. Constant linear model
/// constructed internally; fixed grid and identity mass/connection.
pub fn native_decay(
    o: Options,
    a: f64,
    h: f64,
    n: usize,
    initial_reference: f64,
    initial_computed: f64,
    goal: Quadratic,
    linear: &LinearSolverConfig,
) -> G<NativeGoal> {
    o.check()?;
    if !matches!(
        o.reference,
        Reference::ExactStageMethod | Reference::ExactOde
    ) {
        return Err(GoalError::WrongReference);
    }
    if n == 0 || n > 63 || !a.is_finite() || a >= 0. || !h.is_finite() || h <= 0. {
        return Err(GoalError::Shape);
    }
    let c = load_rodas5p_coefficients().map_err(|_| GoalError::NativeStep)?;
    let (problem, mut y) = scalar_linear_problem(a, initial_computed);
    let metric = FrozenMetric::new(&[1.]).map_err(|_| GoalError::StageWitness)?;
    let target = LinearTargetId::shifted(
        &[vec![a]],
        h,
        c.gamma,
        metric,
        None,
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)]),
    )
    .map_err(|_| GoalError::StageWitness)?;
    let witness = ResidualGainWitness::new(target.clone()).map_err(|_| GoalError::StageWitness)?;
    let j = DenseMatrix::new(1, 1, vec![a]).map_err(|_| GoalError::StageWitness)?;
    let mut work = GlobalWork::default();
    let method = method_multiplier(a, h, &c, &mut work)?;
    let tangent = if o.reference == Reference::ExactOde {
        decay_multiplier(a, h, &mut work)?
    } else {
        method
    };
    let mut steps = Vec::with_capacity(n);
    let mut records = Vec::with_capacity(n);
    let mut t = 0.;
    for i in 0..n {
        let time = add(p(t)?, p(h)?)?;
        if time.lo != time.hi {
            return Err(GoalError::Grid);
        }
        let report = sequential_matrix_free_step_with_inner_forcing(
            &problem,
            t,
            &y,
            h,
            linear,
            None,
            1e-6,
            1e-3,
            false,
            &mut work.native,
        )
        .map_err(|_| GoalError::NativeStep)?
        .step;
        work.native_steps += 1;
        if !report.accepted
            || report.used_fallback
            || report.certificate.is_some()
            || !same(report.t_old, t)
            || !same(report.t_new, time.lo)
            || !same(report.h, h)
            || report.y_old.len() != 1
            || !same(report.y_old[0], y[0])
            || report.y_new.len() != 1
            || report.stages.len() != 8
        {
            return Err(GoalError::NativeStep);
        }
        let mut stages = [[0.; 8]; 8];
        let mut stage_points = [0.; 8];
        for (j, k) in report.stages.iter().enumerate() {
            if k.len() != 1 {
                return Err(GoalError::Shape);
            }
            stages[j][0] = k[0];
            stage_points[j] = k[0];
        }
        let id = AttemptIdentity {
            source: [8; 32],
            run: 1,
            attempt: i as u64,
            model: 1,
            mass: 1,
            state_space: 1,
            equation_space: 1,
            callback_domain: 1,
            epoch: None,
        };
        let ctx = AttemptContext::bind(
            id,
            &target,
            &c,
            &metric,
            t,
            h,
            &y,
            ArithmeticSemantics::RepresentedBinary64,
        )
        .map_err(|_| GoalError::StageWitness)?;
        let m =
            AnalyticProblem::affine(&ctx, &j, &j, &[0.]).map_err(|_| GoalError::StageWitness)?;
        let e = m
            .enclose(&ctx, &stages, &witness, BetaMode::DirectBlock)
            .map_err(|_| GoalError::StageWitness)?;
        stage_work(&mut work, e.work());
        let local = match o.local_mode {
            LocalMode::Forward => {
                let b = e.main(&ctx).map_err(|_| GoalError::StageWitness)?;
                work.stage_readout_ops += b.nonnegative_bound_operations();
                sym(b.bound())?
            }
            LocalMode::Signed => {
                let mut ell: StageVector = [0.; 8];
                ell[0] = 1.;
                let g = Goal {
                    row: Row::Main,
                    covector: ell,
                    tolerance: 0.,
                };
                let signed = DualSystem::new(&e, &ctx, 0.)
                    .and_then(|d| d.solve(&g))
                    .map_err(|_| GoalError::StageWitness)?;
                dual_work(&mut work, signed.work);
                valid(signed.interval)?
            }
        };
        let mut candidate = ZERO;
        let mut stored = 0.;
        for (b, k) in c.b.iter().zip(stage_points) {
            candidate = add(candidate, mul(p(*b)?, p(k)?)?)?;
            stored += b * k;
            work.endpoint_assembly_terms += 1;
        }
        let next = report.y_new[0];
        if !same(y[0] + stored, next) {
            return Err(GoalError::ReadoutMismatch);
        }
        let assembly = sub(add(p(y[0])?, candidate)?, p(next)?)?;
        let tau = if o.reference == Reference::ExactOde {
            mul(sub(tangent, method)?, p(y[0])?)?
        } else {
            ZERO
        };
        let b = finite(mid(tangent)? + o.tangent_shift)?;
        // No extra stage residual port: N05 signed readout already contains
        // the local dual/Taylor/pairing correction, N03 is its fallback.
        steps.push(Local {
            at: y[0],
            next,
            tangent,
            proposal: b,
            half_hessian: 0.,
            ports: vec![
                def(i, PortKind::Stage, local),
                def(i, PortKind::Assembly, assembly),
                def(i, PortKind::Truncation, tau),
                def(i, PortKind::Connection, ZERO),
            ],
        });
        records.push(NativeRecord {
            index: i,
            t,
            h,
            y: y[0],
            next,
            stages: stage_points,
            stage_defect: local,
            assembly_defect: assembly,
            tau,
            method_multiplier: method,
            native_error_norm: report.error_norm,
            accepted: report.accepted,
        });
        t = time.lo;
        y[0] = next;
    }
    let goal = compose(o, initial_reference, initial_computed, steps, goal, work)?;
    Ok(NativeGoal { goal, records })
}
