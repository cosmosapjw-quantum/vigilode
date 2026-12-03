//! H2 opt-in shared-start Richardson additive graph. Identity mass, declared fixed L.
//! Research-only: no default route and no stiff qualification implied.
use crate::{
    AdaptiveControllerState, AdaptiveStepConfig, ImexSplitProblem, ImexStiffLinear,
    adaptive_next_step_after_attempt,
};
use rodas5p_core::frg_imex_algebra::ARK4_3_6L2SA_TABLEAU as TAB;
use rodas5p_core::{CoreError, CoreResult, WorkCounters, safe_l2, scaled_error_component};
use serde::Serialize;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixedReadout {
    Richardson5,
    Fine4,
}
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct MixedStats {
    pub completed_graphs: u64,
    pub shared_start_reuses: u64,
    pub residual_checks: u64,
    pub residual_refusals: u64,
    pub dense_evaluations: u64,
    pub discarded_trials: u64,
    pub max_residual_over_target: f64,
}
#[derive(Debug)]
pub struct MixedResult {
    pub success: bool,
    pub message: String,
    pub times: Vec<f64>,
    pub states: Vec<Vec<f64>>,
    pub final_time: f64,
    pub final_state: Vec<f64>,
    pub attempts: usize,
    pub accepted: usize,
    pub rejected: usize,
    pub counters: WorkCounters,
    pub graph: MixedStats,
}
struct Branch {
    e: [Vec<f64>; 6],
    i: [Vec<f64>; 6],
    end: Vec<f64>,
    dense_endpoint_delta: Vec<f64>,
}
impl Branch {
    fn new(n: usize) -> Self {
        Self {
            e: std::array::from_fn(|_| vec![0.; n]),
            i: std::array::from_fn(|_| vec![0.; n]),
            end: vec![0.; n],
            dense_endpoint_delta: vec![0.; n],
        }
    }
    fn dense(&self, y: &[f64], theta: f64, o: &mut [f64]) {
        if theta == 0. {
            o.copy_from_slice(y);
            return;
        }
        if theta == 1. {
            o.copy_from_slice(&self.end);
            return;
        }
        o.copy_from_slice(y);
        for j in 0..6 {
            let b = theta * (TAB.dense_d1[j] + theta * (TAB.dense_d2[j] + theta * TAB.dense_d3[j]));
            for k in 0..o.len() {
                o[k] += b * (self.e[j][k] + self.i[j][k]);
            }
        }
        for k in 0..o.len() {
            o[k] += theta * self.dense_endpoint_delta[k]
        }
    }
}
struct Scratch {
    rhs: Vec<f64>,
    u: Vec<f64>,
    stage: Vec<f64>,
    action: Vec<f64>,
    resid: Vec<f64>,
}
impl Scratch {
    fn new(n: usize) -> Self {
        Self {
            rhs: vec![0.; n],
            u: vec![0.; n],
            stage: vec![0.; n],
            action: vec![0.; n],
            resid: vec![0.; n],
        }
    }
}
fn invalid(s: &str) -> CoreError {
    CoreError::InvalidInput(s.into())
}
fn finite(x: &[f64]) -> bool {
    x.iter().all(|v| v.is_finite())
}
#[allow(clippy::too_many_arguments)]
fn branch(
    b: &mut Branch,
    w: &mut Scratch,
    p: &ImexSplitProblem,
    l: &mut dyn ImexStiffLinear,
    t: f64,
    y: &[f64],
    h: f64,
    atol: f64,
    rtol: f64,
    e0: &[f64],
    l0: &[f64],
    c: &mut WorkCounters,
    s: &mut MixedStats,
) -> CoreResult<()> {
    let n = y.len();
    let sigma = h * TAB.gamma;
    l.prepare_shifted(t, sigma, c)?;
    for k in 0..n {
        b.e[0][k] = h * e0[k];
        b.i[0][k] = h * l0[k]
    }
    let tol_factor = (0.005 * rtol).clamp(1e-13, 1e-6);
    for i in 1..6 {
        for k in 0..n {
            w.rhs[k] = TAB.gamma * b.i[0][k]
        }
        for j in 0..i {
            let ai = TAB.a_imp[i][j];
            let ae = TAB.a_exp[i][j];
            for k in 0..n {
                w.rhs[k] += ai * b.i[j][k] + ae * b.e[j][k]
            }
        }
        if !finite(&w.rhs) {
            return Err(CoreError::NonFinite("H2 nonfinite stage RHS".into()));
        }
        let tol = tol_factor * safe_l2(&w.rhs).max(atol);
        l.solve_shifted_into(&w.rhs, &mut w.u, tol, c)?;
        if !finite(&w.u) {
            return Err(CoreError::NonFinite("H2 nonfinite solve".into()));
        }
        l.apply_l(t, &w.u, &mut w.action, c)?;
        for k in 0..n {
            w.resid[k] = w.rhs[k] - (w.u[k] - sigma * w.action[k]);
        }
        let rn = safe_l2(&w.resid);
        s.residual_checks += 1;
        if !rn.is_finite() || rn > tol {
            s.residual_refusals += 1;
            return Err(CoreError::LinearSolve(
                "H2 live shifted residual exceeds unchanged target".into(),
            ));
        }
        s.max_residual_over_target =
            s.max_residual_over_target
                .max(if tol > 0. { rn / tol } else { 0. });
        for k in 0..n {
            w.stage[k] = y[k] + w.u[k];
            b.i[i][k] = b.i[0][k] + (w.u[k] - w.rhs[k]) / TAB.gamma
        }
        p.eval_nonlinear_into(t + TAB.c[i] * h, &w.stage, &mut b.e[i], c)?;
        for k in 0..n {
            b.e[i][k] *= h;
        }
    }
    b.end.copy_from_slice(y);
    w.stage.copy_from_slice(y);
    for j in 0..6 {
        let d = TAB.dense_d1[j] + TAB.dense_d2[j] + TAB.dense_d3[j];
        for k in 0..n {
            let v = b.e[j][k] + b.i[j][k];
            b.end[k] += TAB.b[j] * v;
            w.stage[k] += d * v;
        }
    }
    for k in 0..n {
        b.dense_endpoint_delta[k] = b.end[k] - w.stage[k]
    }
    if !finite(&b.end) || !finite(&b.dense_endpoint_delta) {
        return Err(CoreError::NonFinite("H2 branch output nonfinite".into()));
    }
    Ok(())
}
pub struct MixedWorkspace {
    n: usize,
    coarse: Branch,
    half1: Branch,
    half2: Branch,
    scratch: Scratch,
    e0: Vec<f64>,
    l0: Vec<f64>,
    em: Vec<f64>,
    lm: Vec<f64>,
    start: Vec<f64>,
    main: Vec<f64>,
    dense_fine: Vec<f64>,
    dense_coarse: Vec<f64>,
    valid: bool,
    mode: MixedReadout,
    stats: MixedStats,
}
impl MixedWorkspace {
    pub fn new(n: usize, mode: MixedReadout) -> CoreResult<Self> {
        if !(1..=8192).contains(&n) {
            return Err(invalid("H2 needs 1<=n<=8192"));
        }
        Ok(Self {
            n,
            coarse: Branch::new(n),
            half1: Branch::new(n),
            half2: Branch::new(n),
            scratch: Scratch::new(n),
            e0: vec![0.; n],
            l0: vec![0.; n],
            em: vec![0.; n],
            lm: vec![0.; n],
            start: vec![0.; n],
            main: vec![0.; n],
            dense_fine: vec![0.; n],
            dense_coarse: vec![0.; n],
            valid: false,
            mode,
            stats: MixedStats::default(),
        })
    }
    pub fn stats(&self) -> MixedStats {
        self.stats
    }
    pub fn discard(&mut self) {
        self.valid = false;
        self.stats.discarded_trials += 1;
    }
    pub fn candidate(&self) -> CoreResult<&[f64]> {
        if self.valid {
            Ok(&self.main)
        } else {
            Err(invalid("H2 no valid trial"))
        }
    }
    pub fn fine(&self) -> CoreResult<&[f64]> {
        if self.valid {
            Ok(&self.half2.end)
        } else {
            Err(invalid("H2 no valid trial"))
        }
    }
    pub fn coarse(&self) -> CoreResult<&[f64]> {
        if self.valid {
            Ok(&self.coarse.end)
        } else {
            Err(invalid("H2 no valid trial"))
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn attempt(
        &mut self,
        p: &ImexSplitProblem,
        l: &mut dyn ImexStiffLinear,
        t: f64,
        y: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        c: &mut WorkCounters,
    ) -> CoreResult<f64> {
        self.valid = false;
        if p.dimension != self.n
            || l.dimension() != self.n
            || y.len() != self.n
            || !l.is_time_independent()
            || !finite(y)
            || !t.is_finite()
            || !h.is_finite()
            || h <= 0.
            || !(t + h / 2. > t && t + h > t + h / 2. && (t + h).is_finite())
            || !atol.is_finite()
            || atol < 0.
            || !rtol.is_finite()
            || rtol < 0.
            || (atol == 0. && rtol == 0.)
        {
            return Err(invalid("H2 fixed-L trial contract unavailable"));
        }
        self.start.copy_from_slice(y);
        l.apply_l(t, y, &mut self.l0, c)?;
        p.eval_nonlinear_into(t, y, &mut self.e0, c)?;
        branch(
            &mut self.coarse,
            &mut self.scratch,
            p,
            l,
            t,
            y,
            h,
            atol,
            rtol,
            &self.e0,
            &self.l0,
            c,
            &mut self.stats,
        )?;
        self.stats.shared_start_reuses += 1;
        branch(
            &mut self.half1,
            &mut self.scratch,
            p,
            l,
            t,
            y,
            h / 2.,
            atol,
            rtol,
            &self.e0,
            &self.l0,
            c,
            &mut self.stats,
        )?;
        let tm = t + h / 2.;
        let mid = &self.half1.end;
        l.apply_l(tm, mid, &mut self.lm, c)?;
        p.eval_nonlinear_into(tm, mid, &mut self.em, c)?;
        branch(
            &mut self.half2,
            &mut self.scratch,
            p,
            l,
            tm,
            mid,
            h / 2.,
            atol,
            rtol,
            &self.em,
            &self.lm,
            c,
            &mut self.stats,
        )?;
        let mut sum = 0.;
        for k in 0..self.n {
            let defect = (self.half2.end[k] - self.coarse.end[k]) / 15.;
            self.main[k] = self.half2.end[k]
                + if self.mode == MixedReadout::Richardson5 {
                    defect
                } else {
                    0.
                };
            let scale = atol + rtol * y[k].abs().max(self.main[k].abs());
            let z = scaled_error_component(defect, scale);
            sum += z * z;
        }
        if !finite(&self.main) {
            return Err(CoreError::NonFinite("H2 main nonfinite".into()));
        }
        let norm = (sum / self.n as f64).sqrt();
        self.stats.completed_graphs += 1;
        self.valid = true;
        Ok(if norm.is_finite() {
            norm
        } else {
            f64::INFINITY
        })
    }
    pub fn dense_into(&mut self, theta: f64, out: &mut [f64]) -> CoreResult<()> {
        if !self.valid || out.len() != self.n || !theta.is_finite() || !(0.0..=1.0).contains(&theta)
        {
            return Err(invalid("H2 no valid dense trial/coordinate"));
        }
        self.stats.dense_evaluations += 1;
        if theta == 0. {
            out.copy_from_slice(&self.start);
            return Ok(());
        }
        if theta == 1. {
            out.copy_from_slice(&self.main);
            return Ok(());
        }
        if theta <= 0.5 {
            self.half1
                .dense(&self.start, 2. * theta, &mut self.dense_fine)
        } else {
            self.half2
                .dense(&self.half1.end, 2. * theta - 1., &mut self.dense_fine)
        }
        if self.mode == MixedReadout::Richardson5 {
            self.coarse
                .dense(&self.start, theta, &mut self.dense_coarse);
            for k in 0..self.n {
                out[k] = self.dense_fine[k] + (self.dense_fine[k] - self.dense_coarse[k]) / 15.
            }
        } else {
            out.copy_from_slice(&self.dense_fine)
        }
        if !finite(out) {
            return Err(CoreError::NonFinite("H2 dense trial nonfinite".into()));
        }
        Ok(())
    }
    // One source/model per session; no FSAL across attempts. Observations and
    // endpoint are committed as a single transaction. On failed trial retain prefix.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate(
        &mut self,
        p: &ImexSplitProblem,
        l: &mut dyn ImexStiffLinear,
        span: (f64, f64),
        y0: &[f64],
        cfg: &AdaptiveStepConfig,
        times: &[f64],
        fixed: Option<usize>,
    ) -> CoreResult<MixedResult> {
        cfg.validate()?;
        let (mut t, tf) = span;
        if !t.is_finite()
            || !tf.is_finite()
            || tf <= t
            || y0.len() != self.n
            || !finite(y0)
            || p.dimension != self.n
            || l.dimension() != self.n
            || !l.is_time_independent()
            || times.is_empty()
            || times.iter().any(|x| !x.is_finite() || *x < t || *x > tf)
            || times.windows(2).any(|x| x[1] <= x[0])
            || fixed == Some(0)
        {
            return Err(invalid("H2 integration domain unavailable"));
        }
        let mut y = y0.to_vec();
        let mut states: Vec<Vec<f64>> = times.iter().map(|_| vec![0.; self.n]).collect();
        let mut i = 0;
        while i < times.len() && times[i] == t {
            states[i].copy_from_slice(&y);
            i += 1
        }
        let mut counters = WorkCounters::default();
        self.stats = MixedStats::default();
        self.valid = false;
        let mut ctrl = AdaptiveControllerState::default();
        let mut attempts = 0;
        let mut acc = 0;
        let mut rej = 0;
        let mut h = fixed
            .map(|n| (tf - span.0) / n as f64)
            .unwrap_or(cfg.initial_step);
        let mut message = String::new();
        while t < tf && attempts < cfg.max_attempts {
            let requested = h;
            let rem = tf - t;
            let htrial = if let Some(n) = fixed {
                let next = if acc + 1 == n {
                    tf
                } else {
                    span.0 + (tf - span.0) * (acc + 1) as f64 / n as f64
                };
                next - t
            } else {
                let capped = h.min(cfg.max_step).min(rem);
                if rem - capped <= 64. * f64::EPSILON * tf.abs().max(1.) {
                    rem
                } else {
                    capped
                }
            };
            if !htrial.is_finite()
                || htrial <= 0.
                || t + htrial == t
                || t + htrial / 2. == t
                || (htrial < cfg.min_step && htrial < rem)
            {
                message = "step underflow".into();
                break;
            }
            let tn = if htrial == rem { tf } else { t + htrial };
            attempts += 1;
            let res = self.attempt(p, l, t, &y, htrial, cfg.atol, cfg.rtol, &mut counters);
            let mut error = f64::INFINITY;
            let mut accepted = false;
            let mut fatal = false;
            match res {
                Ok(e) => {
                    error = e;
                    accepted = fixed.is_some() || e <= 1.;
                    if !accepted {
                        counters.local_error_failures += 1
                    }
                }
                Err(CoreError::FatalCallback(s)) => {
                    message = s;
                    fatal = true;
                    counters.nonfinite_step_failures += 1
                }
                Err(CoreError::LinearSolve(_)) => counters.linear_solve_failures += 1,
                Err(CoreError::NonFinite(_)) => counters.nonfinite_step_failures += 1,
                Err(CoreError::NonlinearSolve(_)) => counters.nonlinear_solve_failures += 1,
                Err(e) => return Err(e),
            }
            let mut next_i = i;
            if accepted {
                while next_i < times.len() && times[next_i] <= tn {
                    let theta = if times[next_i] == tn {
                        1.
                    } else {
                        ((times[next_i] - t) / htrial).clamp(0., 1.)
                    };
                    if self.dense_into(theta, &mut states[next_i]).is_err() {
                        accepted = false;
                        error = f64::INFINITY;
                        counters.nonfinite_step_failures += 1;
                        break;
                    }
                    next_i += 1;
                }
            }
            if accepted {
                y.copy_from_slice(self.candidate()?);
                t = tn;
                i = next_i;
                acc += 1;
                counters.accepted_steps += 1;
                self.valid = false;
            } else {
                rej += 1;
                counters.rejected_steps += 1;
                self.discard();
            }
            if fatal {
                break;
            }
            if fixed.is_some() {
                if !accepted {
                    message = "fixed-step trial refused".into();
                    break;
                }
                if acc >= fixed.unwrap() {
                    break;
                }
            } else {
                h = adaptive_next_step_after_attempt(
                    &mut ctrl, cfg, requested, htrial, error, 5, accepted, false,
                )?;
            }
        }
        let success = t == tf && i == times.len();
        if message.is_empty() {
            message = if success {
                "success"
            } else {
                "attempt cap or incomplete output"
            }
            .into()
        }
        states.truncate(i);
        Ok(MixedResult {
            success,
            message,
            times: times[..i].to_vec(),
            states,
            final_time: t,
            final_state: y,
            attempts,
            accepted: acc,
            rejected: rej,
            counters,
            graph: self.stats,
        })
    }
}
