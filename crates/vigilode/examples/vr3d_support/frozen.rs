use rodas5p_core::{
    ClosureOperator, CoreError, CoreResult, LinearOperator, OperatorApplicationWork, WorkCounters,
    next_operator_token, safe_l2, sha256_hex, step_error_wrms,
};
use rodas5p_integrators::{
    OdeProblem, ParallelExecution, RoutingOptions, raw_absolute_residual_budget,
};
use rodas5p_krylov::{GmresConfig, ResidualAccounting, StagedGmresWorkspace};
#[allow(dead_code)]
mod radau {
    include!("../../../../docs/vigilode_vr3d_static_common_w_20261129/RADAU_STATIC.rs");
}
#[allow(dead_code)]
mod gauss {
    include!("../../../../docs/vigilode_vr3d_static_common_w_20261129/GAUSS_STATIC.rs");
}
#[allow(dead_code)]
mod d6 {
    include!("../../../../docs/vigilode_vr3d_static_common_w_20261129/D6_STATIC.rs");
}
#[allow(dead_code)]
mod d6ll {
    include!("../../../../docs/vigilode_vr3d_static_common_w_20261129/D6LL_STATIC.rs");
}
#[derive(Clone, Copy)]
pub struct Table {
    pub stages: usize,
    pub depth: usize,
    pub gamma: f64,
    pub a: &'static [f64],
    pub c: &'static [f64],
    pub b: &'static [f64],
    pub e: &'static [f64],
    pub digest: &'static str,
}
pub fn table(name: &str) -> Table {
    macro_rules! get {
        ($m:ident,$depth:expr) => {
            Table {
                stages: $m::N,
                depth: $depth,
                gamma: $m::SHIFT,
                a: $m::A.as_flattened(),
                c: $m::C.as_flattened(),
                b: &$m::B,
                e: &$m::E,
                digest: $m::BITS_SHA,
            }
        };
    }
    match name {
        "RADAU" => get!(radau, 5),
        "GAUSS" => get!(gauss, 5),
        "D6" => get!(d6, 6),
        "D6LL" => get!(d6ll, 6),
        _ => panic!("unknown table"),
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Audit {
    pub checks: u64,
    pub violations: u64,
    pub max_ratio: f64,
    pub jvp_calls: u64,
}
// An original-W operator with a borrowed, frozen source and no per-attempt allocation.
struct W<'a> {
    p: &'a OdeProblem,
    t: f64,
    y: &'a [f64],
    hg: f64,
    token: u64,
}
impl LinearOperator for W<'_> {
    fn dimension(&self) -> usize {
        self.y.len()
    }
    fn token(&self) -> u64 {
        self.token
    }
    fn application_work(&self) -> OperatorApplicationWork {
        OperatorApplicationWork {
            jvp_calls: 1,
            jvp_vectors: 1,
            ..Default::default()
        }
    }
    fn apply(&self, x: &[f64], o: &mut [f64]) -> CoreResult<()> {
        self.p.jvp_callback().expect("validated JVP")(self.t, self.y, x, o)?;
        for (v, a) in o.iter_mut().zip(x) {
            *v = *a - self.hg * *v;
        }
        if o.iter().all(|x| x.is_finite()) {
            Ok(())
        } else {
            Err(CoreError::NonFinite("W output".into()))
        }
    }
    fn apply_with_work(
        &self,
        x: &[f64],
        o: &mut [f64],
        w: &mut OperatorApplicationWork,
    ) -> CoreResult<()> {
        w.accumulate(self.application_work());
        self.apply(x, o)
    }
}
#[repr(align(64))]
struct Lane {
    solver: StagedGmresWorkspace,
    arg: Vec<f64>,
    rhs: Vec<f64>,
    f: Vec<f64>,
    x: Vec<f64>,
    work: WorkCounters,
    failure: Option<CoreError>,
    ok: bool,
    threshold: f64,
    residual: f64,
}
impl Lane {
    fn new(n: usize, cfg: &GmresConfig) -> CoreResult<Self> {
        let mut lane = Self {
            solver: Default::default(),
            arg: vec![0.; n],
            rhs: vec![0.; n],
            f: vec![0.; n],
            x: vec![0.; n],
            work: Default::default(),
            failure: None,
            ok: false,
            threshold: 0.,
            residual: 0.,
        };
        // Allocate the exact same restart storage at setup, not on the physical hot path.
        let id = ClosureOperator::new(n, |x, y| {
            y.copy_from_slice(x);
            Ok(())
        });
        lane.solver.solve_column_tested_into(
            &id,
            &lane.rhs,
            None,
            cfg,
            cfg.restart,
            ResidualAccounting::RecomputeFinal,
            &mut lane.x,
            &mut lane.work,
            None,
        )?;
        lane.work = WorkCounters::default();
        Ok(lane)
    }
    fn stage(
        &mut self,
        p: &OdeProblem,
        op: &W,
        table: Table,
        i: usize,
        done: &[f64],
        cfg: &GmresConfig,
    ) -> CoreResult<()> {
        self.arg.copy_from_slice(op.y);
        self.rhs.fill(0.);
        let n = op.y.len();
        let s = table.stages;
        for (j, u) in done.chunks_exact(n).enumerate() {
            let a = table.a[i * s + j];
            let c = table.c[i * s + j];
            if a != 0. {
                for (y, v) in self.arg.iter_mut().zip(u) {
                    *y += a * v;
                }
            }
            if c != 0. {
                for (r, v) in self.rhs.iter_mut().zip(u) {
                    *r += c * v;
                }
            }
        }
        p.eval_rhs_into(op.t, &self.arg, &mut self.f, &mut self.work)?;
        for (r, f) in self.rhs.iter_mut().zip(&self.f) {
            *r += op.hg * f;
        }
        let report = self.solver.solve_column_tested_into(
            op,
            &self.rhs,
            None,
            cfg,
            cfg.restart,
            ResidualAccounting::RecomputeFinal,
            &mut self.x,
            &mut self.work,
            None,
        )?;
        self.threshold = report.threshold;
        self.residual = report.residual_norm;
        self.ok = true;
        Ok(())
    }
}
pub struct Workspace {
    pub tab: Table,
    pub y_new: Vec<f64>,
    pub error: Vec<f64>,
    pub audit: Audit,
    pub stage_checks: u64,
    pub kernel_violations: u64,
    pub max_kernel_ratio: f64,
    pub depth_layers: u64,
    pub attempted_stages: u64,
    pub failed_stages: u64,
    exec: ParallelExecution,
    lanes: [Lane; 3],
    u: Vec<f64>,
    scale: Vec<f64>,
    audit_arg: Vec<f64>,
    audit_rhs: Vec<f64>,
    audit_out: Vec<f64>,
    cfg: GmresConfig,
}
impl Workspace {
    pub fn new(p: &OdeProblem, tab: Table, threads: usize) -> CoreResult<Self> {
        if !p.autonomous || p.mass_matrix.is_some() || !p.has_jvp() || p.dimension == 0 {
            return Err(CoreError::InvalidInput(
                "research route requires autonomous identity mass and explicit JVP".into(),
            ));
        }
        let n = p.dimension;
        // Digest validation is setup-only; neither generation nor coefficient transforms occur here.
        let mut bytes =
            Vec::with_capacity(8 * (1 + tab.a.len() + tab.c.len() + tab.b.len() + tab.e.len()));
        for v in std::iter::once(&tab.gamma)
            .chain(tab.a)
            .chain(tab.c)
            .chain(tab.b)
            .chain(tab.e)
        {
            bytes.extend_from_slice(&v.to_bits().to_le_bytes());
        }
        if sha256_hex(&bytes) != tab.digest {
            return Err(CoreError::Coefficients(
                "immutable raw bit digest mismatch".into(),
            ));
        }
        for i in 0..tab.stages {
            let first = if i == 0 { 0 } else { 1 + 3 * ((i - 1) / 3) };
            for j in first..tab.stages {
                if tab.a[i * tab.stages + j] != 0. || tab.c[i * tab.stages + j] != 0. {
                    return Err(CoreError::Coefficients("invalid layer dependency".into()));
                }
            }
        }
        let lin = RoutingOptions::default().matrix_free;
        let cfg = GmresConfig {
            restart: lin.restart,
            max_arnoldi: lin.maxiter.max(lin.restart),
            rtol: lin.rtol,
            atol: raw_absolute_residual_budget(lin.atol, tab.gamma)?,
        };
        let lanes = [
            Lane::new(n, &cfg)?,
            Lane::new(n, &cfg)?,
            Lane::new(n, &cfg)?,
        ];
        Ok(Self {
            tab,
            y_new: vec![0.; n],
            error: vec![0.; n],
            audit: Default::default(),
            stage_checks: 0,
            kernel_violations: 0,
            max_kernel_ratio: 0.,
            depth_layers: 0,
            attempted_stages: 0,
            failed_stages: 0,
            exec: ParallelExecution::rayon(threads)?,
            lanes,
            u: vec![0.; tab.stages * n],
            scale: vec![0.; n],
            audit_arg: vec![0.; n],
            audit_rhs: vec![0.; n],
            audit_out: vec![0.; n],
            cfg,
        })
    }
    pub fn retained_solver_bytes(&self) -> usize {
        self.lanes.iter().map(|l| l.solver.retained_bytes()).sum()
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "preserve flat caller-owned slices in historical zero-alloc benchmark helper"
    )]
    pub fn attempt(
        &mut self,
        p: &OdeProblem,
        t: f64,
        y: &[f64],
        h: f64,
        atol: f64,
        rtol: f64,
        w: &mut WorkCounters,
        audit: bool,
    ) -> CoreResult<f64> {
        if y.len() != self.y_new.len()
            || p.dimension != y.len()
            || !p.autonomous
            || p.mass_matrix.is_some()
            || !p.has_jvp()
            || !h.is_finite()
            || h <= 0.
        {
            return Err(CoreError::InvalidInput(
                "invalid native research attempt".into(),
            ));
        }
        let n = y.len();
        let hg = h * self.tab.gamma;
        if !(hg.is_finite() && hg > 0.) {
            return Err(CoreError::NonFinite("invalid hg".into()));
        }
        let op = W {
            p,
            t,
            y,
            hg,
            token: next_operator_token(),
        };
        let table = self.tab;
        let cfg = &self.cfg;
        w.fast_attempts += 1;
        for level in 0..table.depth {
            let first = if level == 0 { 0 } else { 1 + 3 * (level - 1) };
            let width = if level == 0 { 1 } else { 3 };
            let ids = [first, first + 1, first + 2];
            self.depth_layers += 1;
            self.attempted_stages += width as u64;
            let done = &self.u[..first * n];
            // Always finish all entered lanes; store typed errors and aggregate in fixed order.
            self.exec.try_for_each_ordered_mut(
                &ids[..width],
                &mut self.lanes[..width],
                |&i, l| {
                    l.work = Default::default();
                    l.failure = None;
                    l.ok = false;
                    if let Err(e) = l.stage(p, &op, table, i, done, cfg) {
                        l.failure = Some(e);
                    }
                    Ok(())
                },
            )?;
            let mut failure = None;
            for k in 0..width {
                let l = &mut self.lanes[k];
                let i = first + k;
                w.accumulate(l.work);
                if let Some(e) = l.failure.take() {
                    self.failed_stages += 1;
                    // Fatal callbacks take precedence over recoverable lane failures.
                    if failure.is_none() || matches!(e, CoreError::FatalCallback(_)) {
                        failure = Some(e);
                    }
                } else {
                    assert!(l.ok);
                    self.stage_checks += 1;
                    if !l.residual.is_finite() || l.residual > l.threshold {
                        self.kernel_violations += 1;
                    }
                    if l.threshold > 0. {
                        self.max_kernel_ratio = self.max_kernel_ratio.max(l.residual / l.threshold);
                    }
                    self.u[i * n..(i + 1) * n].copy_from_slice(&l.x);
                }
            }
            if audit {
                // Independent reconstruction of the raw RHS from the actual completed previous layers.
                for k in 0..width {
                    if self.lanes[k].ok {
                        let i = first + k;
                        for (a, &ya) in y.iter().enumerate().take(n) {
                            let mut v = ya;
                            let mut r = 0.;
                            for j in 0..first {
                                v += table.a[i * table.stages + j] * self.u[j * n + a];
                                r += table.c[i * table.stages + j] * self.u[j * n + a];
                            }
                            self.audit_arg[a] = v;
                            self.audit_rhs[a] = r;
                        }
                        let mut extra = WorkCounters::default();
                        p.eval_rhs_into(t, &self.audit_arg, &mut self.audit_out, &mut extra)?;
                        for a in 0..n {
                            self.audit_rhs[a] += hg * self.audit_out[a];
                        }
                        let x = &self.u[i * n..(i + 1) * n];
                        p.jvp_callback().unwrap()(t, y, x, &mut self.audit_out)?;
                        self.audit.jvp_calls += 1;
                        let tau = cfg.atol.max(cfg.rtol * safe_l2(&self.audit_rhs));
                        for (a, &xa) in x.iter().enumerate().take(n) {
                            self.audit_out[a] = self.audit_rhs[a] - (xa - hg * self.audit_out[a]);
                        }
                        let r = safe_l2(&self.audit_out);
                        self.audit.checks += 1;
                        if !r.is_finite() || r > tau {
                            self.audit.violations += 1;
                        }
                        if tau > 0. {
                            self.audit.max_ratio = self.audit.max_ratio.max(r / tau);
                        }
                    }
                }
            }
            if let Some(e) = failure {
                return Err(e);
            }
        }
        // Separate sums of update and embedded difference, no endpoint subtraction.
        self.y_new.copy_from_slice(y);
        self.error.fill(0.);
        for (i, u) in self.u.chunks_exact(n).enumerate() {
            let b = table.b[i];
            let e = table.e[i];
            for (a, &ua) in u.iter().enumerate().take(n) {
                self.y_new[a] += b * ua;
                self.error[a] += e * ua;
            }
        }
        if !self.y_new.iter().chain(&self.error).all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite("endpoint".into()));
        }
        for (i, &yi) in y.iter().enumerate().take(n) {
            self.scale[i] = atol + rtol * yi.abs().max(self.y_new[i].abs());
        }
        step_error_wrms(&self.error, &self.scale)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn problem(fatal: bool) -> OdeProblem {
        OdeProblem::new(
            "scalar",
            1,
            Arc::new(move |_, y, o| {
                if fatal && y[0] != 1. {
                    return Err(CoreError::FatalCallback("stage failure".into()));
                }
                o[0] = -2. * y[0];
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(|_, _, v, o| {
                o[0] = -2. * v[0];
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .unwrap()
    }
    #[test]
    fn actual_frozen_d6_step_matches_exact_scalar_rational() {
        let p = problem(false);
        let mut w = WorkCounters::default();
        let mut a = Workspace::new(&p, table("D6"), 3).unwrap();
        let y = [1.];
        let h = 0.05_f64;
        let z = -2. * h;
        let r = (1. - z + z * z / 6. + 5. * z.powi(3) / 54.
            - z.powi(4) / 72.
            - 23. * z.powi(5) / 3240.)
            / (1. - z / 3.).powi(6);
        a.attempt(&p, 0., &y, h, 1e-8, 1e-5, &mut w, true)
            .expect("native frozen tableau must advance");
        assert!((a.y_new[0] - r).abs() < 2e-12);
        assert_eq!(w.rhs_calls, 16);
        assert_eq!(w.linear_solves, 16);
        assert_eq!(a.audit.checks, 16);
        assert_eq!(a.audit.violations, 0);
    }
    #[test]
    fn failed_layer_charges_all_attempted_callbacks() {
        let p = problem(true);
        let mut w = WorkCounters::default();
        let mut a = Workspace::new(&p, table("RADAU"), 3).unwrap();
        let y = [1.];
        let e = a
            .attempt(&p, 0., &y, 0.05, 1e-8, 1e-5, &mut w, true)
            .unwrap_err();
        assert!(matches!(e, CoreError::FatalCallback(_)));
        assert_eq!(w.rhs_calls, 4);
        assert_eq!(w.linear_solves, 1);
        assert_eq!(a.audit.checks, 1);
        assert_eq!(y, [1.]);
    }
}
