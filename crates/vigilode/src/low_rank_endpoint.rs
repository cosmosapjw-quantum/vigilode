//! Source-bound linear phase/matter model and opt-in RODAS5P stage portfolio.
//!
//! The caller declares the original operator, not a fit to an opaque RHS.
//! Direct augmented factors are tried before same-W GMRES; no method, stage
//! tolerance or local-error policy is changed. This is not a global certificate.
use rodas5p_core::{
    CoreError, CoreResult, WorkCounters,
    low_rank_bordered::{LowRankApplyWorkspace, LowRankBorderedPreconditioner},
};
use rodas5p_integrators::{
    AdaptiveStepConfig, DriverPartial, OdeProblem, OutputSchedule, Rodas5pFastResult,
    StageLinearSystem, integrate_rodas5p_fast_client_observed_with_atol,
    stage_clients::krylov::{
        KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, StageStoppingRule,
    },
};
use serde::Serialize;
use std::sync::{Arc, Mutex};

/// Constant real matrix J = [A+UV^T,B; C,D].
/// A is a tridiagonal packed row band. Border and rank are bounded by eight.
/// Every field is immutable after validation.
#[derive(Clone, Debug)]
pub struct LowRankLinearSource {
    n: usize,
    m: usize,
    r: usize,
    a: Vec<f64>,
    b: Vec<f64>,
    c: Vec<f64>,
    d: Vec<f64>,
    u: Vec<f64>,
    v: Vec<f64>,
}
fn invalid(s: &str) -> CoreError {
    CoreError::InvalidInput(s.into())
}
fn numerical(e: &CoreError) -> bool {
    matches!(e, CoreError::LinearSolve(_) | CoreError::NonFinite(_))
}
type Jvp = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
impl LowRankLinearSource {
    /// Construct a checked source. A has 3*n entries (zero outside-boundary padding).
    /// B,C,D,U,V use row-major storage, shapes n*m,m*n,m*m,n*r,n*r.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        n: usize,
        m: usize,
        r: usize,
        a: Vec<f64>,
        b: Vec<f64>,
        c: Vec<f64>,
        d: Vec<f64>,
        u: Vec<f64>,
        v: Vec<f64>,
    ) -> CoreResult<Self> {
        if !(2..=100_000).contains(&n)
            || m > 8
            || r > 8
            || a.len() != 3 * n
            || b.len() != n * m
            || c.len() != m * n
            || d.len() != m * m
            || u.len() != n * r
            || v.len() != n * r
        {
            return Err(invalid("low-rank source shape or capacity"));
        }
        if a[0] != 0.
            || a[3 * n - 1] != 0.
            || a.iter()
                .chain(&b)
                .chain(&c)
                .chain(&d)
                .chain(&u)
                .chain(&v)
                .any(|x| !x.is_finite())
        {
            return Err(invalid(
                "finite coefficients and zero band padding required",
            ));
        }
        Ok(Self {
            n,
            m,
            r,
            a,
            b,
            c,
            d,
            u,
            v,
        })
    }
    /// Original physical dimension.
    pub fn dimension(&self) -> usize {
        self.n + self.m
    }
    /// Phase, matter and rank dimensions.
    pub fn shape(&self) -> (usize, usize, usize) {
        (self.n, self.m, self.r)
    }
    /// Apply the original source operator. No dynamic scratch or callback derivative.
    pub fn apply_into(&self, x: &[f64], out: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.dimension() || out.len() != x.len() {
            return Err(invalid("low-rank vector shape"));
        }
        let (n, m, r) = (self.n, self.m, self.r);
        let mut q = [0.; 8];
        for (i, &value) in x.iter().enumerate().take(n) {
            for (k, qk) in q.iter_mut().enumerate().take(r) {
                *qk += self.v[i * r + k] * value;
            }
        }
        for i in 0..n {
            let mut z = self.a[3 * i + 1] * x[i];
            if i > 0 {
                z += self.a[3 * i] * x[i - 1];
            }
            if i + 1 < n {
                z += self.a[3 * i + 2] * x[i + 1];
            }
            for (k, &qk) in q.iter().enumerate().take(r) {
                z += self.u[i * r + k] * qk;
            }
            for j in 0..m {
                z += self.b[i * m + j] * x[n + j];
            }
            out[i] = z;
        }
        for i in 0..m {
            let mut z = 0.;
            for (j, &value) in x.iter().enumerate().take(n) {
                z += self.c[i * n + j] * value;
            }
            for j in 0..m {
                z += self.d[i * m + j] * x[n + j];
            }
            out[n + i] = z;
        }
        if out.iter().any(|x| !x.is_finite()) {
            return Err(CoreError::NonFinite("source operator overflow".into()));
        }
        Ok(())
    }
    /// Bind source-owned physical RHS and exact operator to a native client.
    /// Use only the returned pair; the client refuses another JVP identity.
    pub fn bind(
        self: &Arc<Self>,
    ) -> CoreResult<(OdeProblem, LowRankStageClient, LowRankTelemetryHandle)> {
        let a = self.clone();
        let b = self.clone();
        let jvp: Jvp = Arc::new(move |_, _, v, z| b.apply_into(v, z));
        let p = OdeProblem::new(
            "source-bound low rank linear",
            self.dimension(),
            Arc::new(move |_, y, z| a.apply_into(y, z)),
            None,
            None,
            Some(jvp.clone()),
            None,
            true,
            None,
            None,
        )?;
        let h = LowRankTelemetryHandle(Arc::new(Mutex::new(LowRankTelemetry::default())));
        let cl = LowRankStageClient::new(self.clone(), jvp, h.clone())?;
        Ok((p, cl, h))
    }
    /// Integrate at the original RODAS5P endpoint/local-error contract.
    pub fn solve(
        self: &Arc<Self>,
        span: (f64, f64),
        y: &[f64],
        cfg: &AdaptiveStepConfig,
        atol: &[f64],
    ) -> CoreResult<LowRankOutcome> {
        if !crate::release_endpoint::valid_span(span)
            || y.len() != self.dimension()
            || y.iter().any(|x| !x.is_finite())
            || atol.len() != y.len()
            || atol.iter().any(|x| !x.is_finite() || *x < 0.)
        {
            return Err(invalid(
                "finite representable forward span and matching finite state/atol required",
            ));
        }
        cfg.validate()?;
        let (p, cl, h) = self.bind()?;
        let grid = OutputSchedule::new(if span.0 == span.1 {
            vec![span.0]
        } else {
            vec![span.0, span.1]
        })?;
        let (integration, partial, _) = integrate_rodas5p_fast_client_observed_with_atol(
            &p,
            Box::new(cl),
            span,
            y,
            cfg,
            &grid,
            atol,
        )?;
        Ok(LowRankOutcome {
            integration,
            partial,
            stages: h.snapshot(),
        })
    }
}
/// Count of composite factor attempts and stage-level choices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct LowRankTelemetry {
    /// Attempts to factor the augmented system, including refused factors.
    pub factor_attempts: u64,
    /// Successful augmented factors.
    pub factor_successes: u64,
    /// Numerical factor refusals.
    pub factor_refusals: u64,
    /// Phase diagonal-dominance screen refusals before the numeric factor call.
    pub screen_refusals: u64,
    /// Actual direct output solve attempts.
    pub direct_attempts: u64,
    /// Actual recomputed original-system residuals.
    pub residual_checks: u64,
    /// Direct solutions admitted by original residual.
    pub direct_passes: u64,
    /// Direct apply or residual refusals.
    pub direct_refusals: u64,
    /// Same-W fallback preparations.
    pub fallback_factors: u64,
    /// Calls to the same-W fallback stage solver.
    pub fallback_solves: u64,
    /// Largest admitted residual/threshold.
    pub max_ratio: f64,
}
/// Reader valid after the native client is moved into the driver.
#[derive(Clone)]
pub struct LowRankTelemetryHandle(Arc<Mutex<LowRankTelemetry>>);
impl LowRankTelemetryHandle {
    /// Snapshot of all actual source client calls.
    pub fn snapshot(&self) -> LowRankTelemetry {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
/// Original native result plus source-specific telemetry.
pub struct LowRankOutcome {
    /// Native protected client driver integration.
    pub integration: Rodas5pFastResult,
    /// Last accepted state on a numerical stop.
    pub partial: Option<DriverPartial>,
    /// Actual stage choices.
    pub stages: LowRankTelemetry,
}
/// Preallocated source-bound client; construction is through LowRankLinearSource::bind.
pub struct LowRankStageClient {
    source: Arc<LowRankLinearSource>,
    jvp: Jvp,
    pc: LowRankBorderedPreconditioner,
    ws: LowRankApplyWorkspace,
    a: Vec<f64>,
    b: Vec<f64>,
    c: Vec<f64>,
    d: Vec<f64>,
    u: Vec<f64>,
    off_upper: Vec<f64>,
    candidate: Vec<f64>,
    jx: Vec<f64>,
    fallback: KrylovStageClient,
    rule: StageStoppingRule,
    shift: f64,
    linearized: bool,
    factored: bool,
    direct: bool,
    telemetry: LowRankTelemetry,
    handle: LowRankTelemetryHandle,
}
impl LowRankStageClient {
    fn new(
        source: Arc<LowRankLinearSource>,
        jvp: Jvp,
        handle: LowRankTelemetryHandle,
    ) -> CoreResult<Self> {
        let (n, m, r) = source.shape();
        let dim = source.dimension();
        let rule = StageStoppingRule::protected_production()?;
        let mut opt = PerStageGmresOptions::baseline();
        opt.recompute_final = true;
        Ok(Self {
            off_upper: (0..n)
                .map(|i| {
                    let mut a = 0.;
                    if i > 0 {
                        a = (a + source.a[3 * i].abs()).next_up();
                    }
                    if i + 1 < n {
                        a = (a + source.a[3 * i + 2].abs()).next_up();
                    }
                    a
                })
                .collect(),
            a: source.a.iter().map(|x| -x).collect(),
            b: source.b.iter().map(|x| -x).collect(),
            c: source.c.iter().map(|x| -x).collect(),
            d: source.d.iter().map(|x| -x).collect(),
            u: source.u.iter().map(|x| -x).collect(),
            source,
            jvp,
            pc: LowRankBorderedPreconditioner::new(n, m, r, 1, 1)?,
            ws: LowRankApplyWorkspace::new(n, m, r)?,
            candidate: vec![0.; dim],
            jx: vec![0.; dim],
            fallback: KrylovStageClient::per_stage(dim, rule, opt, KrylovPreconditioner::None)?,
            rule,
            shift: 0.,
            linearized: false,
            factored: false,
            direct: false,
            telemetry: LowRankTelemetry::default(),
            handle,
        })
    }
    fn publish(&self) {
        *self.handle.0.lock().unwrap_or_else(|e| e.into_inner()) = self.telemetry;
    }
    fn fallback_factor(&mut self, c: &mut WorkCounters) -> CoreResult<()> {
        self.direct = false;
        self.telemetry.fallback_factors += 1;
        self.publish();
        self.fallback.factor(self.shift, c)
    }
}
impl StageLinearSystem for LowRankStageClient {
    fn dimension(&self) -> usize {
        self.source.dimension()
    }
    fn linearize(
        &mut self,
        p: &OdeProblem,
        t: f64,
        y: &[f64],
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.linearized = false;
        self.factored = false;
        self.direct = false;
        if p.dimension != self.dimension()
            || !p.jvp_callback().is_some_and(|j| Arc::ptr_eq(j, &self.jvp))
        {
            return Err(invalid("low-rank source identity mismatch"));
        }
        self.fallback.linearize(p, t, y, c)?;
        self.linearized = true;
        Ok(())
    }
    fn factor(&mut self, z: f64, c: &mut WorkCounters) -> CoreResult<()> {
        self.factored = false;
        self.direct = false;
        if !self.linearized || !z.is_finite() || z <= 0. {
            return Err(invalid("invalid low-rank factor context"));
        }
        self.shift = z;
        let (n, m, r) = self.source.shape();
        for i in 0..n {
            self.a[3 * i + 1] = z - self.source.a[3 * i + 1];
        }
        for i in 0..m {
            self.d[i * m + i] = z - self.source.d[i * m + i];
        }
        if (0..n)
            .any(|i| !self.off_upper[i].is_finite() || self.a[3 * i + 1].abs() <= self.off_upper[i])
        {
            self.telemetry.screen_refusals += 1;
            self.fallback_factor(c)?;
            self.factored = true;
            return Ok(());
        }
        self.telemetry.factor_attempts += 1;
        c.direct_factorizations += 1;
        match self.pc.refactor(
            n,
            m,
            r,
            &self.a,
            &self.b,
            &self.c,
            &self.d,
            &self.u,
            &self.source.v,
        ) {
            Ok(()) => {
                self.telemetry.factor_successes += 1;
                // Composite setup solves one phase system per Schur-border column.
                // Exposed separately through factor_successes and source shape.
                self.direct = true;
                self.publish();
            }
            Err(e) if numerical(&e) => {
                self.telemetry.factor_refusals += 1;
                self.fallback_factor(c)?;
            }
            Err(e) => {
                self.publish();
                return Err(e);
            }
        }
        self.factored = true;
        Ok(())
    }
    fn solve_in_place(&mut self, b: &mut [f64], c: &mut WorkCounters) -> CoreResult<()> {
        if !self.factored || b.len() != self.dimension() {
            return Err(invalid("low-rank stage context"));
        }
        if self.direct {
            self.telemetry.direct_attempts += 1;
            c.direct_solve_calls += 1;
            let trial = self
                .pc
                .apply_with_workspace(b, &mut self.candidate, &mut self.ws);
            match trial {
                Ok(()) => {
                    self.telemetry.residual_checks += 1;
                    c.jacobian_matvecs += 1;
                    c.diagnostic_matvecs += 1;
                    c.linear_matvec_vectors += 1;
                    match self.source.apply_into(&self.candidate, &mut self.jx) {
                        Ok(()) => {
                            let bn = b.iter().fold(0_f64, |a, x| a.hypot(*x));
                            let rn = b
                                .iter()
                                .zip(&self.candidate)
                                .zip(&self.jx)
                                .fold(0_f64, |a, ((&bi, &x), &j)| {
                                    a.hypot(bi - (self.shift * x - j))
                                });
                            let th = self.rule.threshold(self.shift, bn)?;
                            if rn.is_finite() && rn <= th {
                                if th > 0. {
                                    self.telemetry.max_ratio =
                                        self.telemetry.max_ratio.max(rn / th);
                                }
                                self.telemetry.direct_passes += 1;
                                b.copy_from_slice(&self.candidate);
                                self.publish();
                                return Ok(());
                            }
                        }
                        Err(e) if numerical(&e) => {}
                        Err(e) => return Err(e),
                    }
                }
                Err(e) if numerical(&e) => {}
                Err(e) => return Err(e),
            }
            self.telemetry.direct_refusals += 1;
            self.fallback_factor(c)?;
        }
        self.telemetry.fallback_solves += 1;
        self.publish();
        self.fallback.solve_in_place(b, c)
    }
}
