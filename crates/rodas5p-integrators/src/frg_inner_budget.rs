//! N11 research-only bounded actual stage consumer. No production routing
//! change. Compare same source and outer accuracy; unavailable is not success.
use crate::{
    OdeProblem, StepResult,
    frg_attempt::{ArithmeticSemantics, AttemptContext, AttemptIdentity},
    frg_guard::{self, Verdict},
    frg_stage_dual::{BudgetCandidate, BudgetMode, DualWork, Goal, PreparedBudget, Row},
    frg_stage_enclosure::{
        AffinePrepared, AnalyticProblem, BetaMode, EnclosureWork, FailureReason, StageVector,
    },
    problem::JvpOperator,
    sequential_matrix_free_step_with_inner_forcing,
};
use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, IdentityPreconditioner, LinearMethod, LinearSolverConfig,
    PreconditionerKind, Rodas5pCoefficients, ShiftedOperator, WorkCounters, apply_jvp_counted,
    directed::{Interval, check_binary64_environment, mul_down},
    load_rodas5p_coefficients,
    residual_gain::{
        AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
        ShiftedTargetWorkspace, ShiftedWitnessWorkspace,
    },
    safe_l2, step_error_wrms,
};
use rodas5p_krylov::{
    CapacityGrowth, GmresCapacity, GmresConfig, GmresIntoOptions, GmresWorkspace,
    ResidualAccounting, solve_gmres_into_with_accounting,
};
use std::sync::Arc;
const N: usize = 8;
const S: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Reason {
    Capacity,
    InvalidInput,
    NoPermission,
    MissingModel,
    Context,
    Witness,
    Tube,
    MissingInverseGain,
    NormTransport,
    WitnessDenominator,
    Budget,
    Floor,
    Guard,
    Linear,
    Arithmetic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum FrgMode {
    Off,
    Observational { replay_permission: bool },
    Certified { signed: bool },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Status {
    Native,
    Observed,
    CertifiedForward,
    CertifiedSigned,
    Fallback(Reason),
    Unavailable(Reason),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    Retryable,
    Fatal,
}
#[derive(Clone, Copy, Debug)]
struct Model {
    n: usize,
    a: [[f64; N]; N],
    b: [f64; N],
    initial: [f64; N],
    quadratic: bool,
}
impl Model {
    fn rhs(&self, y: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut s = 0.;
            for j in 0..self.n {
                s += self.a[i][j] * y[j];
            }
            out[i] = s + self.b[i];
            if self.quadratic {
                out[i] += y[i] * y[i];
            }
        }
    }
    fn jac(&self, y: &[f64]) -> [[f64; N]; N] {
        let mut a = self.a;
        if self.quadratic {
            for i in 0..self.n {
                a[i][i] += 2. * y[i];
            }
        }
        a
    }
    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        let a = self.jac(y);
        for i in 0..self.n {
            let mut s = 0.;
            for j in 0..self.n {
                s += a[i][j] * v[j];
            }
            out[i] = s;
        }
    }
}
/// Registered source is immutable, including the actual callback closures.
/// Arbitrary user callbacks cannot produce a Certified receipt via this pilot.
pub struct Pilot {
    index: usize,
    model: Model,
    problem: OdeProblem,
    fault: Fault,
}
impl Pilot {
    pub fn new(index: usize) -> CoreResult<Self> {
        Self::with_fault(index, Fault::None)
    }
    pub fn with_fault(index: usize, fault: Fault) -> CoreResult<Self> {
        if !(1..=12).contains(&index) {
            return Err(CoreError::InvalidInput("pilot id".into()));
        }
        let (n, k) = match index {
            1 | 9 => (1, 0.),
            2 | 10 => (2, 0.),
            3 | 11 => (4, 0.),
            4 | 12 => (8, 0.),
            5 => (2, 4.),
            6 => (2, 16.),
            7 => (4, 4.),
            8 => (8, 2.),
            _ => unreachable!(),
        };
        let mut m = Model {
            n,
            a: [[0.; N]; N],
            b: [0.; N],
            initial: [0.; N],
            quadratic: index >= 9,
        };
        if (5..=8).contains(&index) {
            for i in 0..n {
                m.a[i][i] = -1.;
                if i + 1 < n {
                    m.a[i][i + 1] = k;
                }
            }
            m.initial[n - 1] = 1.;
        } else {
            for i in 0..n {
                let l = [1., 10., 100., 1000.][i % 4];
                m.a[i][i] = -l;
                if m.quadratic {
                    m.initial[i] = 1. / (4. * (i + 1) as f64);
                } else {
                    m.b[i] = l / ((i + 2) as f64);
                    m.initial[i] = 1. / ((i + 1) as f64);
                }
            }
        }
        let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            match fault {
                Fault::None => {}
                Fault::Retryable => {
                    return Err(CoreError::LinearSolve("N11 injected retryable RHS".into()));
                }
                Fault::Fatal => {
                    return Err(CoreError::FatalCallback("N11 injected fatal RHS".into()));
                }
            }
            m.rhs(y, out);
            Ok(())
        });
        let jvp = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            m.jvp(y, v, out);
            Ok(())
        });
        let problem = OdeProblem::new(
            format!("FRG-P{index:02}"),
            n,
            rhs,
            None,
            None,
            Some(jvp),
            None,
            true,
            None,
            None,
        )?;
        Ok(Self {
            index,
            model: m,
            problem,
            fault,
        })
    }
    pub fn dimension(&self) -> usize {
        self.model.n
    }
    pub fn initial(&self) -> &[f64] {
        &self.model.initial[..self.model.n]
    }
    pub fn matrix(&self) -> &[[f64; N]; N] {
        &self.model.a
    }
    pub fn offset(&self) -> &[f64] {
        &self.model.b[..self.model.n]
    }
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn baseline(
        &self,
        t: f64,
        y: &[f64],
        h: f64,
        tol: f64,
        w: &mut WorkCounters,
    ) -> CoreResult<StepResult> {
        Ok(sequential_matrix_free_step_with_inner_forcing(
            &self.problem,
            t,
            y,
            h,
            &linear(self.model.n),
            None,
            tol * 1e-3,
            tol,
            false,
            w,
        )?
        .step)
    }
}
fn linear(n: usize) -> LinearSolverConfig {
    LinearSolverConfig {
        method: LinearMethod::Gmres,
        restart: n,
        maxiter: (2 * n).max(8),
        preconditioner: PreconditionerKind::None,
        ..Default::default()
    }
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct BudgetWork {
    pub plans: u64,
    pub enclosures: u64,
    pub interval_rhs: u64,
    pub interval_derivative: u64,
    pub witness_calls: u64,
    pub witness_flops: u64,
    pub beta_blocks: u64,
    pub bound_ops: u64,
    pub dual_setups: u64,
    pub dual_solves: u64,
    pub dual_products: u64,
    pub budget_edges: u64,
    pub guard_checks: u64,
    pub candidate_attempts: u64,
    pub fallback_attempts: u64,
    pub native_attempts: u64,
    pub ls_solves: u64,
    pub workspace_growth: u64,
    pub target_setups: u64,
    pub target_setup_flops: u64,
    pub shifted_gain_calls: u64,
    pub shifted_gain_operations: u64,
    pub discarded_candidates: u64,
    pub ls_workspace_growth: u64,
    #[serde(skip_serializing_if = "zero_count")]
    pub prepared_plans: u64,
    #[serde(skip_serializing_if = "zero_count")]
    pub prepared_interval_ops: u64,
    #[serde(skip_serializing_if = "zero_count")]
    pub prepared_point_ops: u64,
    #[serde(skip_serializing_if = "zero_count")]
    pub prepared_budget_checks: u64,
}
fn zero_count(x: &u64) -> bool {
    *x == 0
}
impl BudgetWork {
    fn enclosure(&mut self, w: EnclosureWork) {
        self.enclosures += 1;
        self.interval_rhs += w.rhs_interval_evaluations;
        self.interval_derivative += w.derivative_interval_evaluations;
        self.witness_calls += w.target_witness_calls;
        self.witness_flops += w.witness_verification_flops;
        self.shifted_gain_calls += w.shifted_gain_calls;
        self.shifted_gain_operations += w.shifted_gain_operations;
        self.beta_blocks += w.beta_blocks;
        self.bound_ops += w.nonnegative_bound_operations;
        self.prepared_interval_ops += w.prepared_interval_operations;
    }
    fn prepared_setup(&mut self, w: EnclosureWork) {
        self.interval_rhs += w.rhs_interval_evaluations;
        self.interval_derivative += w.derivative_interval_evaluations;
        self.shifted_gain_calls += w.shifted_gain_calls;
        self.beta_blocks += w.beta_blocks;
        self.bound_ops += w.nonnegative_bound_operations;
        self.prepared_interval_ops += w.prepared_interval_operations;
    }
    fn dual(&mut self, w: DualWork) {
        self.dual_setups += w.factorization_setups;
        self.dual_solves += w.transpose_solves;
        self.dual_products += w.transpose_block_products + w.residual_block_products;
        self.budget_edges += w.budget_edges;
    }
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct AttemptReceipt {
    pub status: Status,
    pub accepted: bool,
    pub error: f64,
    pub next: [f64; N],
    pub caps: [f64; S],
    pub residuals: [f64; S],
    pub main_bound: Option<f64>,
    pub embedded_bound: Option<f64>,
    pub guard: Option<&'static str>,
    pub budget: [f64; 2],
    pub actual_majorants: Option<[f64; 2]>,
    pub cap_majorants: Option<[f64; 2]>,
}
fn row(coeff: &[f64], stages: &[Vec<f64>], out: &mut [f64]) {
    out.fill(0.);
    for (&a, s) in coeff.iter().zip(stages) {
        for (r, x) in out.iter_mut().zip(s) {
            *r += a * x;
        }
    }
}
fn valid_input(n: usize, y: &[f64], t: f64, h: f64, tol: f64) -> bool {
    y.len() == n
        && y.iter().all(|x| x.is_finite())
        && t.is_finite()
        && h.is_finite()
        && h > 0.
        && (t + h).is_finite()
        && tol.is_finite()
        && tol > 0.
}
/// Translate an unscaled infinity residual cap to an actual GMRES L2
/// absolute target. L2>=Linf; use rtol=0 to prevent a relative floor from
/// widening the cap. Machine/true residual still independently rechecked.
pub fn absolute_target(cap: f64, rhs_l2: f64) -> Result<f64, Reason> {
    if !cap.is_finite() || cap < 0. || !rhs_l2.is_finite() || rhs_l2 < 0. {
        return Err(Reason::InvalidInput);
    }
    if rhs_l2 == 0. {
        return Ok(cap);
    }
    let floor = 64. * f64::EPSILON * rhs_l2;
    if cap < floor {
        return Err(Reason::Floor);
    }
    Ok(cap)
}
enum KernelFailure {
    Core(CoreError),
    Policy(Reason),
}
impl From<CoreError> for KernelFailure {
    fn from(e: CoreError) -> Self {
        Self::Core(e)
    }
}
impl KernelFailure {
    fn reason(self) -> Reason {
        match self {
            Self::Policy(r) => r,
            Self::Core(e) => {
                drop(e);
                Reason::Linear
            }
        }
    }
}
struct ReusableTargets {
    dense: ShiftedWitnessWorkspace,
    diagonal: ShiftedWitnessWorkspace,
    matrix: DenseMatrix,
}
struct PreparedTargets {
    target: ShiftedTargetWorkspace,
    matrix: DenseMatrix,
    direct: bool,
}
pub struct BudgetWorkspace {
    n: usize,
    c: Rodas5pCoefficients,
    gm: GmresWorkspace,
    jvp: Option<Arc<JvpOperator>>,
    report: StepResult,
    reuse: Option<ReusableTargets>,
    prepared: Option<PreparedTargets>,
}
impl BudgetWorkspace {
    /// R2-N03 opt-in. Direct=false keeps existing GMRES; direct=true uses
    /// exact structured target with a point back-substitution proposal.
    pub fn new_affine_economy(n: usize, direct: bool) -> CoreResult<Self> {
        let mut w = Self::new_reusing(n)?;
        w.prepared = Some(PreparedTargets {
            target: ShiftedTargetWorkspace::new(n)
                .map_err(|_| CoreError::InvalidInput("affine target setup".into()))?,
            matrix: DenseMatrix::zeros(n, n),
            direct,
        });
        Ok(w)
    }
    /// R2-N02 opt-in, fixed dimension. Preallocate both structural slots so
    /// the same workspace may switch between admitted models of equal dimension.
    pub fn new_reusing(n: usize) -> CoreResult<Self> {
        let mut w = Self::new(n)?;
        let make = |isolated| {
            ShiftedWitnessWorkspace::new(n, isolated)
                .map_err(|_| CoreError::InvalidInput("FRG reusable target setup".into()))
        };
        w.reuse = Some(ReusableTargets {
            dense: make(false)?,
            diagonal: make(true)?,
            matrix: DenseMatrix::zeros(n, n),
        });
        Ok(w)
    }
    pub fn new(n: usize) -> CoreResult<Self> {
        if n == 0 || n > N {
            return Err(CoreError::Dimension("FRG capacity".into()));
        }
        let c = load_rodas5p_coefficients()?;
        if c.stages() != S {
            return Err(CoreError::Dimension("FRG stage capacity".into()));
        }
        let mut gm = GmresWorkspace::with_ls_workspace();
        gm.reserve(n, n)?;
        let report = StepResult {
            t_old: 0.,
            t_new: 0.,
            y_old: vec![0.; n],
            y_new: vec![0.; n],
            h: 0.,
            stages: vec![vec![0.; n]; S],
            error_vector: vec![0.; n],
            error_norm: 0.,
            accepted: false,
            method: "FRG-bounded-GMRES-into".into(),
            used_fallback: false,
            certificate: None,
            counters: WorkCounters::default(),
        };
        Ok(Self {
            n,
            c,
            gm,
            jvp: None,
            report,
            reuse: None,
            prepared: None,
        })
    }
    pub fn retained_krylov_bytes(&self) -> usize {
        self.gm.retained_bytes()
    }
    /// Actual preallocated numerical stage loop; no certificate is implied.
    /// The complete Certified wrapper also includes target and proof setup.
    fn kernel(
        c: &Rodas5pCoefficients,
        n: usize,
        gm: &mut GmresWorkspace,
        jvp: &mut Option<Arc<JvpOperator>>,
        report: &mut StepResult,
        p: &Pilot,
        t: f64,
        y: &[f64],
        h: f64,
        tol: f64,
        caps: &[f64; S],
        w: &mut WorkCounters,
        bw: &mut BudgetWork,
    ) -> Result<(), KernelFailure> {
        let before = *w;
        let mut f0 = [0.; N];
        let mut ft = [0.; N];
        p.problem.eval_rhs_into(t, y, &mut f0[..n], w)?;
        p.problem.eval_partial_t_into(t, y, &mut ft[..n], w)?;
        let j = p.problem.linearize_matrix_free_into(t, y, jvp)?;
        let op = ShiftedOperator::new_counted_jvp(None, j.clone(), h, c.gamma)?;
        let pc = IdentityPreconditioner::new(n);
        for i in 0..S {
            let mut state = [0.; N];
            row(&c.alpha.row(i)[..i], &report.stages[..i], &mut state[..n]);
            for q in 0..n {
                state[q] = y[q] + state[q];
            }
            let mut fi = f0;
            if i > 0 {
                fi.fill(0.);
                p.problem
                    .eval_rhs_into(t + c.c[i] * h, &state[..n], &mut fi[..n], w)?;
            }
            let mut mix = [0.; N];
            row(
                &c.gamma_matrix.row(i)[..i],
                &report.stages[..i],
                &mut mix[..n],
            );
            let mut jg = [0.; N];
            if mix[..n].iter().any(|x| *x != 0.) {
                apply_jvp_counted(j.as_ref(), &mix[..n], &mut jg[..n], w)?;
            }
            let mut rhs = [0.; N];
            for q in 0..n {
                rhs[q] = h * fi[q] + h * jg[q] + h * h * c.gamma_rows[i] * ft[q];
            }
            let cap =
                absolute_target(caps[i], safe_l2(&rhs[..n])).map_err(KernelFailure::Policy)?;
            let cfg = GmresConfig {
                restart: n,
                max_arnoldi: (2 * n).max(8),
                rtol: 0.,
                atol: cap,
            };
            let ls_before = gm.ls_workspace().map_or(0, |x| x.growth_events());
            let solve = solve_gmres_into_with_accounting(
                &op,
                &pc,
                &rhs[..n],
                None,
                &cfg,
                None,
                &mut report.stages[i],
                gm,
                GmresCapacity {
                    max_dimension: n,
                    max_columns: n,
                    growth: CapacityGrowth::Refuse,
                },
                GmresIntoOptions::default(),
                ResidualAccounting::ReuseConfirmed,
                w,
            );
            bw.ls_workspace_growth +=
                gm.ls_workspace().map_or(0, |x| x.growth_events()) - ls_before;
            let a = solve?;
            bw.ls_solves += a.least_squares_solves;
            bw.workspace_growth += u64::from(a.workspace_grew);
        }
        report.t_old = t;
        report.t_new = t + h;
        report.h = h;
        report.y_old.copy_from_slice(y);
        row(&c.b, &report.stages, &mut report.y_new);
        for q in 0..n {
            report.y_new[q] = y[q] + report.y_new[q];
        }
        row(&c.btilde, &report.stages, &mut report.error_vector);
        let mut scale = [0.; N];
        for q in 0..n {
            scale[q] = tol * 1e-3 + tol * y[q].abs().max(report.y_new[q].abs());
        }
        let err = step_error_wrms(&report.error_vector, &scale[..n])?;
        report.error_norm = err;
        report.accepted =
            err.is_finite() && err <= 1. && report.y_new.iter().all(|v| v.is_finite());
        report.counters = w.delta(before);
        Ok(())
    }
    /// Measure complete borrowed numerical attempt (no N03/N04 certification).
    /// Explicitly returns only a diagnostic receipt. No accepted-state mutation.
    pub fn raw_attempt(
        &mut self,
        p: &Pilot,
        t: f64,
        y: &[f64],
        h: f64,
        tol: f64,
        caps: [f64; S],
        w: &mut WorkCounters,
        bw: &mut BudgetWork,
    ) -> Result<AttemptReceipt, Reason> {
        if p.dimension() != self.n {
            return Err(Reason::Capacity);
        }
        if !valid_input(self.n, y, t, h, tol) {
            return Err(Reason::InvalidInput);
        }
        Self::kernel(
            &self.c,
            self.n,
            &mut self.gm,
            &mut self.jvp,
            &mut self.report,
            p,
            t,
            y,
            h,
            tol,
            &caps,
            w,
            bw,
        )
        .map_err(KernelFailure::reason)?;
        if self.report.accepted {
            w.accepted_steps += 1;
        } else {
            w.rejected_steps += 1;
        }
        Ok(receipt(&self.report, Status::Native))
    }
    pub fn attempt(
        &mut self,
        p: &Pilot,
        t: f64,
        y: &[f64],
        h: f64,
        tol: f64,
        mode: FrgMode,
        attempt: u64,
        w: &mut WorkCounters,
        bw: &mut BudgetWork,
    ) -> CoreResult<AttemptReceipt> {
        if p.dimension() != self.n || !valid_input(self.n, y, t, h, tol) {
            return Err(CoreError::InvalidInput("FRG capacity/input".into()));
        }
        match mode {
            FrgMode::Off => {
                bw.native_attempts += 1;
                return Ok(receipt(&p.baseline(t, y, h, tol, w)?, Status::Native));
            }
            FrgMode::Observational {
                replay_permission: false,
            } => {
                bw.native_attempts += 1;
                return Ok(receipt(
                    &p.baseline(t, y, h, tol, w)?,
                    Status::Unavailable(Reason::NoPermission),
                ));
            }
            FrgMode::Observational {
                replay_permission: true,
            } => {
                bw.native_attempts += 1;
                let step = p.baseline(t, y, h, tol, w)?;
                // No callback replay: immutable analytic witness only.
                return Ok(
                    match audit_native(p, &self.c, t, y, h, tol, attempt, &step, bw) {
                        Ok(r) => r,
                        Err(e) => receipt(&step, Status::Unavailable(e)),
                    },
                );
            }
            FrgMode::Certified { signed } => {
                // Fault injection is not a sealed mathematical provider; let the actual
                // protected callback fail once, never replay a fatal callback.
                if p.fault != Fault::None {
                    bw.native_attempts += 1;
                    return Ok(receipt(
                        &p.baseline(t, y, h, tol, w)?,
                        Status::Unavailable(Reason::MissingModel),
                    ));
                }
                let first = self.certified_candidate(p, t, y, h, tol, attempt, false, w, bw);
                let result = match first {
                    Ok(r) => return Ok(r),
                    Err(e)
                        if signed
                            && self.n == 1
                            && matches!(e, Reason::Budget | Reason::Floor | Reason::Guard) =>
                    {
                        self.certified_candidate(p, t, y, h, tol, attempt, true, w, bw)
                    }
                    Err(e) => Err(e),
                };
                match result {
                    Ok(r) => Ok(r),
                    Err(e) => {
                        bw.fallback_attempts += 1;

                        bw.native_attempts += 1;
                        Ok(receipt(&p.baseline(t, y, h, tol, w)?, Status::Fallback(e)))
                    }
                }
            }
        }
    }
    fn prepared_candidate(
        &mut self,
        p: &Pilot,
        t: f64,
        y: &[f64],
        h: f64,
        tol: f64,
        attempt: u64,
        w: &mut WorkCounters,
        bw: &mut BudgetWork,
    ) -> Result<AttemptReceipt, Reason> {
        check_binary64_environment().map_err(|_| Reason::Arithmetic)?;
        let c = &self.c;
        let n = self.n;
        let j = p.model.jac(y);
        let metric = FrozenMetric::new(&[1.; N][..n]).map_err(|_| Reason::Witness)?;
        let storage = self.prepared.as_mut().ok_or(Reason::MissingModel)?;
        let direct = storage.direct;
        bw.target_setups += 1;
        let target = storage
            .target
            .refresh(&j[..n], h, c.gamma, metric, None)
            .map_err(witness_reason)?;
        for i in 0..n {
            storage.matrix.as_mut_slice()[i * n..(i + 1) * n].copy_from_slice(&j[i][..n]);
        }
        let ctx = bind(p, c, target, &metric, t, y, h, attempt)?;
        let problem = analytic(p, &ctx, &storage.matrix, j[0][0])?;
        let mut sw = EnclosureWork::default();
        bw.prepared_plans += 1;
        let prep = AffinePrepared::new(&problem, &ctx, &mut sw);
        bw.prepared_setup(sw);
        let prep = prep.map_err(prepared_reason)?;
        let budgets = budgets(h, tol)?;
        let mut ell = [0.; N];
        ell[0] = 1.;
        let goals = [
            Goal {
                row: Row::Main,
                covector: ell,
                tolerance: budgets[0],
            },
            Goal {
                row: Row::Embedded,
                covector: ell,
                tolerance: budgets[1],
            },
        ];
        bw.plans += 1;
        let plan = PreparedBudget::propose(&prep, goals).map_err(|_| Reason::Budget)?;
        for q in plan.planning_work {
            bw.dual(q);
        }
        let mut caps = [0.; S];
        caps.copy_from_slice(plan.targets());
        if caps.iter().any(|x| !x.is_finite() || *x <= 0.) {
            return Err(Reason::Budget);
        }
        bw.candidate_attempts += 1;
        let result = (|| {
            if direct {
                let before = *w;
                for i in 0..S {
                    let (prev, rest) = self.report.stages.split_at_mut(i);
                    w.linear_solves += 1;
                    w.direct_solve_calls += 1;
                    prep.solve_point(i, prev, &mut rest[0], &mut bw.prepared_point_ops)
                        .map_err(prepared_reason)?;
                }
                self.report.t_old = t;
                self.report.t_new = t + h;
                self.report.h = h;
                self.report.y_old.copy_from_slice(y);
                row(&c.b, &self.report.stages, &mut self.report.y_new);
                for q in 0..n {
                    self.report.y_new[q] = y[q] + self.report.y_new[q];
                }
                row(
                    &c.btilde,
                    &self.report.stages,
                    &mut self.report.error_vector,
                );
                let mut scale = [0.; N];
                for q in 0..n {
                    scale[q] = tol * 1e-3 + tol * y[q].abs().max(self.report.y_new[q].abs());
                }
                self.report.error_norm = step_error_wrms(&self.report.error_vector, &scale[..n])
                    .map_err(|_| Reason::Guard)?;
                self.report.accepted = self.report.error_norm.is_finite()
                    && self.report.error_norm <= 1.
                    && self.report.y_new.iter().all(|v| v.is_finite());
                self.report.counters = w.delta(before);
            } else {
                Self::kernel(
                    c,
                    n,
                    &mut self.gm,
                    &mut self.jvp,
                    &mut self.report,
                    p,
                    t,
                    y,
                    h,
                    tol,
                    &caps,
                    w,
                    bw,
                )
                .map_err(KernelFailure::reason)?;
            }
            let actual = stage_array(&self.report, n);
            let mut ew = EnclosureWork::default();
            let enclosed = prep.enclose(&ctx, &actual, &mut ew);
            bw.enclosure(ew);
            let e = enclosed.map_err(prepared_reason)?;
            bw.prepared_budget_checks += 1;
            let check = plan.recheck(&e).map_err(|_| Reason::Budget)?;
            if !check.admitted {
                return Err(Reason::Budget);
            }
            bw.guard_checks += 1;
            let g = frg_guard::certify_reusing_scale(&e, &ctx, &self.report, tol * 1e-3, tol)
                .map_err(|_| Reason::Guard)?;
            if !matches!(
                g.verdict,
                Verdict::PreservedAccept | Verdict::PreservedReject
            ) {
                return Err(Reason::Guard);
            }
            let mut r = receipt(&self.report, Status::CertifiedForward);
            r.caps = caps;
            r.residuals.copy_from_slice(e.residual_norms());
            r.main_bound = Some(e.main(&ctx).map_err(|_| Reason::Witness)?.bound());
            r.embedded_bound = Some(e.embedded(&ctx).map_err(|_| Reason::Witness)?.bound());
            r.guard = Some(if self.report.accepted {
                "PreservedAccept"
            } else {
                "PreservedReject"
            });
            r.budget = budgets;
            r.actual_majorants = Some(check.actual_majorants);
            r.cap_majorants = Some(check.target_majorants);
            if self.report.accepted {
                w.accepted_steps += 1;
            } else {
                w.rejected_steps += 1;
            }
            Ok(r)
        })();
        if result.is_err() {
            bw.discarded_candidates += 1;
        }
        result
    }

    fn certified_candidate(
        &mut self,
        p: &Pilot,
        t: f64,
        y: &[f64],
        h: f64,
        tol: f64,
        attempt: u64,
        signed: bool,
        w: &mut WorkCounters,
        bw: &mut BudgetWork,
    ) -> Result<AttemptReceipt, Reason> {
        if !p.model.quadratic && !signed && self.prepared.is_some() {
            return self.prepared_candidate(p, t, y, h, tol, attempt, w, bw);
        }
        if p.model.quadratic && self.n > 1 {
            return Err(Reason::MissingModel);
        }

        check_binary64_environment().map_err(|_| Reason::Arithmetic)?;
        // Setup is per actual shift/iterate; never reuse old gain. Borrow
        // immutable coefficient tableau separately from mutable workspace.
        let c = &self.c;
        let j = p.model.jac(y);
        let n = self.n;
        let metric = FrozenMetric::new(&[1.; N][..n]).map_err(|_| Reason::Witness)?;
        let reuse = self.reuse.is_some();
        let dense_route = (5..=8).contains(&p.index);
        bw.target_setups += 1;
        let old_witness;
        let old_dense;
        let (witness, dense) = if let Some(storage) = self.reuse.as_mut() {
            let slot = if dense_route {
                &mut storage.dense
            } else {
                &mut storage.diagonal
            };
            let witness = slot
                .refresh(&j[..n], h, c.gamma, metric, None)
                .map_err(witness_reason)?;
            for i in 0..n {
                storage.matrix.as_mut_slice()[i * n..(i + 1) * n].copy_from_slice(&j[i][..n]);
            }
            (witness, &storage.matrix)
        } else {
            let rows = (0..n).map(|i| j[i][..n].to_vec()).collect::<Vec<_>>();
            let structure = if dense_route {
                DeclaredStructure::Dense
            } else {
                DeclaredStructure::IsolatedBlocks((0..n).map(|i| (i, i + 1)).collect())
            };
            let target = LinearTargetId::shifted(
                &rows,
                h,
                c.gamma,
                metric,
                None,
                AssemblyUncertainty::Exact,
                structure,
            )
            .map_err(|_| Reason::Witness)?;
            old_witness = ResidualGainWitness::new(target).map_err(witness_reason)?;
            old_dense = DenseMatrix::new(n, n, rows.iter().flatten().copied().collect())
                .map_err(|_| Reason::Witness)?;
            (&old_witness, &old_dense)
        };
        bw.target_setup_flops += witness.setup_flops();
        let ctx = bind(p, c, witness.target(), &metric, t, y, h, attempt)?;
        let problem = analytic(p, &ctx, dense, j[0][0])?;
        let zero = [[0.; N]; S];

        let pred = enclose(&problem, &ctx, &zero, witness, bw)?;
        // Full-state forward weights are equal to unit covector forward weights
        // in the unit infinity metric. Signed weights allowed only in scalar case.

        let budgets = budgets(h, tol)?;
        let mut ell = [0.; N];
        ell[0] = 1.;
        let goals = [
            Goal {
                row: Row::Main,
                covector: ell,
                tolerance: budgets[0],
            },
            Goal {
                row: Row::Embedded,
                covector: ell,
                tolerance: budgets[1],
            },
        ];
        let mode = if signed {
            BudgetMode::Signed { diagonal_shift: 0. }
        } else {
            BudgetMode::Forward
        };
        bw.plans += 1;
        let plan = BudgetCandidate::propose(&pred, &goals, mode).map_err(|_| Reason::Budget)?;
        for q in plan.planning_work {
            bw.dual(q);
        }
        let mut caps = [0.; S];
        caps.copy_from_slice(plan.targets());
        if caps.iter().any(|x| !x.is_finite() || *x <= 0.) {
            return Err(Reason::Budget);
        }
        bw.candidate_attempts += 1;
        let result = (|| {
            Self::kernel(
                &self.c,
                self.n,
                &mut self.gm,
                &mut self.jvp,
                &mut self.report,
                p,
                t,
                y,
                h,
                tol,
                &caps,
                w,
                bw,
            )
            .map_err(KernelFailure::reason)?;

            let actual = stage_array(&self.report, n);
            let e = enclose(&problem, &ctx, &actual, witness, bw)?;

            let check = plan.recheck(&e).map_err(|_| Reason::Budget)?;
            for q in check.work {
                bw.dual(q);
            }
            if !check.admitted {
                return Err(Reason::Budget);
            }

            bw.guard_checks += 1;
            let g = if reuse {
                frg_guard::certify_reusing_scale(&e, &ctx, &self.report, tol * 1e-3, tol)
            } else {
                frg_guard::certify(&e, &ctx, &self.report, tol * 1e-3, tol)
            }
            .map_err(|_| Reason::Guard)?;
            if !matches!(
                g.verdict,
                Verdict::PreservedAccept | Verdict::PreservedReject
            ) {
                return Err(Reason::Guard);
            }

            let main = e.main(&ctx).map_err(|_| Reason::Witness)?.bound();
            let embedded = e.embedded(&ctx).map_err(|_| Reason::Witness)?.bound();
            // For signed scalar budgets, actual nonnegative majorant passed; guard
            // independently uses forward stage box. Report forward bound honestly.
            let mut r = receipt(
                &self.report,
                if signed {
                    Status::CertifiedSigned
                } else {
                    Status::CertifiedForward
                },
            );
            r.caps = caps;
            r.residuals.copy_from_slice(e.residual_norms());
            r.main_bound = Some(main);
            r.embedded_bound = Some(embedded);
            r.guard = Some(if self.report.accepted {
                "PreservedAccept"
            } else {
                "PreservedReject"
            });
            r.budget = budgets;
            r.actual_majorants = Some(check.actual_majorants);
            r.cap_majorants = Some(check.target_majorants);
            if self.report.accepted {
                w.accepted_steps += 1;
            } else {
                w.rejected_steps += 1;
            }
            Ok(r)
        })();
        if result.is_err() {
            bw.discarded_candidates += 1;
        }
        result
    }
}
fn prepared_reason(e: FailureReason) -> Reason {
    match e {
        FailureReason::Context(_) => Reason::Context,
        FailureReason::NormTransportUnavailable => Reason::NormTransport,
        FailureReason::MissingInverseGain => Reason::MissingInverseGain,
        FailureReason::TargetCouplingMismatch | FailureReason::UncertainTarget => {
            Reason::MissingModel
        }
        _ => Reason::Arithmetic,
    }
}

fn budgets(h: f64, tol: f64) -> Result<[f64; 2], Reason> {
    let a = mul_down(mul_down(tol, h).map_err(|_| Reason::Arithmetic)?, 0.05)
        .map_err(|_| Reason::Arithmetic)?;
    let b = mul_down(mul_down(tol, 1e-3).map_err(|_| Reason::Arithmetic)?, 0.05)
        .map_err(|_| Reason::Arithmetic)?;
    if !a.is_finite() || !b.is_finite() || a <= 0. || b <= 0. {
        return Err(Reason::Budget);
    }
    Ok([a, b])
}
fn bind<'a>(
    p: &Pilot,
    c: &'a Rodas5pCoefficients,
    target: &'a LinearTargetId,
    metric: &'a FrozenMetric,
    t: f64,
    y: &'a [f64],
    h: f64,
    attempt: u64,
) -> Result<AttemptContext<'a>, Reason> {
    let id = AttemptIdentity {
        source: [11; 32],
        run: p.index as u64,
        attempt,
        model: p.index as u64,
        mass: 1,
        state_space: 1,
        equation_space: 1,
        callback_domain: 1,
        epoch: None,
    };
    AttemptContext::bind(
        id,
        target,
        c,
        metric,
        t,
        h,
        y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .map_err(|_| Reason::Context)
}
fn analytic<'a, 'b>(
    p: &Pilot,
    ctx: &'a AttemptContext<'b>,
    dense: &DenseMatrix,
    l: f64,
) -> Result<AnalyticProblem<'a, 'b>, Reason> {
    if p.model.quadratic {
        if p.dimension() != 1 {
            return Err(Reason::MissingModel);
        }
        AnalyticProblem::quadratic(
            ctx,
            1.,
            p.model.a[0][0],
            0.,
            l,
            Some(Interval::new(-2., 2.).unwrap()),
        )
        .map_err(|_| Reason::Tube)
    } else {
        AnalyticProblem::affine(ctx, dense, dense, p.offset()).map_err(|_| Reason::Witness)
    }
}
fn enclose<'p, 'a, 'b>(
    m: &'p AnalyticProblem<'a, 'b>,
    ctx: &AttemptContext<'_>,
    k: &'p [StageVector],
    w: &ResidualGainWitness,
    bw: &mut BudgetWork,
) -> Result<crate::frg_stage_enclosure::StageEnclosure<'p, 'a, 'b>, Reason> {
    match m.enclose_with_shifted_gain(ctx, k, w, BetaMode::DirectBlock) {
        Ok(e) => {
            bw.enclosure(e.work());
            Ok(e)
        }
        Err(e) => {
            bw.enclosure(e.work);
            Err(match e.reason {
                crate::frg_stage_enclosure::FailureReason::MissingInverseGain => {
                    Reason::MissingInverseGain
                }
                crate::frg_stage_enclosure::FailureReason::NormTransportUnavailable => {
                    Reason::NormTransport
                }
                crate::frg_stage_enclosure::FailureReason::WitnessUnavailable => Reason::Witness,
                crate::frg_stage_enclosure::FailureReason::TubeOutsideDomain
                | crate::frg_stage_enclosure::FailureReason::MissingTube => Reason::Tube,
                crate::frg_stage_enclosure::FailureReason::Context(_) => Reason::Context,
                _ => Reason::Arithmetic,
            })
        }
    }
}
fn stage_array(r: &StepResult, n: usize) -> [StageVector; S] {
    let mut out = [[0.; N]; S];
    for i in 0..S {
        out[i][..n].copy_from_slice(&r.stages[i]);
    }
    out
}
fn receipt(s: &StepResult, status: Status) -> AttemptReceipt {
    let mut next = [0.; N];
    next[..s.y_new.len()].copy_from_slice(&s.y_new);
    AttemptReceipt {
        status,
        accepted: s.accepted,
        error: s.error_norm,
        next,
        caps: [0.; S],
        residuals: [0.; S],
        main_bound: None,
        embedded_bound: None,
        guard: None,
        budget: [0.; 2],
        actual_majorants: None,
        cap_majorants: None,
    }
}
fn audit_native(
    p: &Pilot,
    c: &Rodas5pCoefficients,
    t: f64,
    y: &[f64],
    h: f64,
    tol: f64,
    attempt: u64,
    s: &StepResult,
    bw: &mut BudgetWork,
) -> Result<AttemptReceipt, Reason> {
    let n = p.dimension();
    if p.model.quadratic && n > 1 {
        return Err(Reason::MissingModel);
    }
    let j = p.model.jac(y);
    let rows = (0..n).map(|i| j[i][..n].to_vec()).collect::<Vec<_>>();
    let metric = FrozenMetric::new(&[1.; N][..n]).map_err(|_| Reason::Witness)?;
    let structure = if (5..=8).contains(&p.index) {
        DeclaredStructure::Dense
    } else {
        DeclaredStructure::IsolatedBlocks((0..n).map(|i| (i, i + 1)).collect())
    };
    bw.target_setups += 1;
    let target = LinearTargetId::shifted(
        &rows,
        h,
        c.gamma,
        metric,
        None,
        AssemblyUncertainty::Exact,
        structure,
    )
    .map_err(|_| Reason::Witness)?;
    let witness = ResidualGainWitness::new(target.clone()).map_err(witness_reason)?;
    bw.target_setup_flops += witness.setup_flops();
    let ctx = bind(p, c, &target, &metric, t, y, h, attempt)?;
    let dense = DenseMatrix::new(n, n, rows.iter().flatten().copied().collect())
        .map_err(|_| Reason::Witness)?;
    let m = analytic(p, &ctx, &dense, j[0][0])?;
    let k = stage_array(s, n);
    let e = enclose(&m, &ctx, &k, &witness, bw)?;
    bw.guard_checks += 1;
    let g = frg_guard::certify(&e, &ctx, s, tol * 1e-3, tol).map_err(|_| Reason::Guard)?;
    let mut r = receipt(s, Status::Observed);
    r.residuals.copy_from_slice(e.residual_norms());
    r.main_bound = Some(e.main(&ctx).map_err(|_| Reason::Witness)?.bound());
    r.embedded_bound = Some(e.embedded(&ctx).map_err(|_| Reason::Witness)?.bound());
    r.guard = Some(match g.verdict {
        Verdict::PreservedAccept => "PreservedAccept",
        Verdict::PreservedReject => "PreservedReject",
        Verdict::Overlap => "Overlap",
        Verdict::Different => "Different",
    });
    Ok(r)
}

fn witness_reason(e: rodas5p_core::residual_gain::WitnessRejection) -> Reason {
    use rodas5p_core::residual_gain::WitnessRejection::*;
    match e {
        NonpositiveDenominator | DeterminantContainsZero => Reason::WitnessDenominator,
        _ => Reason::Witness,
    }
}
