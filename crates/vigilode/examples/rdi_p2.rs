//! P2 research-only attempt-local budget consumer; actual native ARK43 driver.
#[path = "imex_adversarial_bench/cases.rs"]
mod cases;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
use rodas5p_core::frg_imex_algebra::{
    ARK4_3_6L2SA_TABLEAU as TAB, allocate_transpose_stage_tolerances,
};
use rodas5p_core::residual_gain::{
    AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
};
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreError, CoreResult, WorkCounters, safe_l2};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, MatrixFreeKrylovImexLinear, OutputSchedule, SparseDirectImexLinear,
    SparseLinearPart,
};
use rodas5p_krylov::GmresConfig;
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Baseline,
    Uniform,
    Weighted,
    Direct,
}
impl Mode {
    fn from(s: &str) -> R<Self> {
        Ok(match s {
            "baseline" => Self::Baseline,
            "uniform" => Self::Uniform,
            "weighted" => Self::Weighted,
            "direct" => Self::Direct,
            _ => return Err("unknown arm".into()),
        })
    }
    fn candidate(self) -> bool {
        matches!(self, Self::Uniform | Self::Weighted)
    }
}
#[derive(Clone, Debug)]
struct Decl {
    a: f64,
    l: f64,
    nonnormal: Option<Vec<Vec<f64>>>,
}
#[derive(Clone, Debug)]
struct Budget {
    omega: [f64; 5],
    caps: [f64; 5],
    total: f64,
    setup_flops: u64,
    kappa: f64,
}
fn caps(omega: [f64; 5], total: f64, weighted: bool) -> Option<[f64; 5]> {
    if !total.is_finite() || total <= 0. || omega.iter().any(|x| !x.is_finite() || *x < 0.) {
        return None;
    }
    let sum: f64 = omega.iter().sum();
    let m = omega.iter().filter(|&&x| x > 0.).count();
    if m == 0 || !sum.is_finite() {
        return None;
    }
    let mut out = [f64::MAX; 5];
    for i in 0..5 {
        if omega[i] > 0. {
            out[i] = if weighted {
                0.99 * total / (m as f64 * omega[i])
            } else {
                0.99 * total / sum
            };
        }
    }
    if out.iter().any(|x| !x.is_finite() || *x <= 0.)
        || omega.iter().zip(out).map(|(w, c)| w * c).sum::<f64>() > total
    {
        return None;
    }
    Some(out)
}
fn budget(d: &Decl, n: usize, h: f64, atol: f64, mode: Mode, epoch: u64) -> Option<Budget> {
    if n == 0
        || !h.is_finite()
        || h <= 0.
        || !atol.is_finite()
        || atol <= 0.
        || !d.a.is_finite()
        || d.a < 0.
        || !d.l.is_finite()
        || d.l < 0.
    {
        return None;
    }
    let mut setup_flops = 0;
    let k = if let Some(j) = &d.nonnormal {
        let metric = FrozenMetric::new(&vec![1.; n]).ok()?;
        let target = LinearTargetId::shifted(
            j,
            h,
            TAB.gamma,
            metric,
            Some(epoch),
            AssemblyUncertainty::Exact,
            DeclaredStructure::Dense,
        )
        .ok()?;
        let w = ResidualGainWitness::new(target).ok()?;
        let (g, f) = w.shifted_infinity_gain_upper().ok()?;
        setup_flops = w.setup_flops() + f;
        ((n as f64).sqrt() * g * (1. + 1e-12)).max(1.)
    } else {
        1.
    };
    let dmax = if d.nonnormal.is_some() {
        (k + 1.).min(h * TAB.gamma * d.l * k)
    } else {
        1.0_f64.min(h * TAB.gamma * d.l)
    };
    let coupling = (dmax / TAB.gamma + h * d.a * k) * (1. + 1e-12);
    let g = k * (1. / TAB.gamma + h * d.a) * (1. + 1e-12);
    let mut beta = [[0.; 5]; 5];
    for (i, row) in beta.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate().take(i) {
            *cell = coupling
                * TAB.a_imp[i + 1][j + 1]
                    .abs()
                    .max(TAB.a_exp[i + 1][j + 1].abs());
        }
    }
    let b = std::array::from_fn(|i| TAB.b[i + 1]);
    let low = std::array::from_fn(|i| TAB.b_hat[i + 1]);
    let err = std::array::from_fn(|i| TAB.b[i + 1] - TAB.b_hat[i + 1]);
    let dense = std::array::from_fn(|i| {
        TAB.dense_d1[i + 1].abs() + TAB.dense_d2[i + 1].abs() + TAB.dense_d3[i + 1].abs()
    });
    let x = allocate_transpose_stage_tolerances(&beta, &b, &err, 1., &[1.; 5], 1., 1e-300, 1e300)
        .ok()?;
    let z =
        allocate_transpose_stage_tolerances(&beta, &low, &dense, 1., &[1.; 5], 1., 1e-300, 1e300)
            .ok()?;
    let omega = std::array::from_fn(|i| {
        g * x.q_main[i].max(x.q_err[i]).max(z.q_main[i]).max(z.q_err[i]) * (1. + 1e-12)
    });
    let total = 0.05 * (n as f64).sqrt() * atol;
    Some(Budget {
        omega,
        caps: caps(omega, total, mode == Mode::Weighted)?,
        total,
        setup_flops,
        kappa: k,
    })
}
struct BudgetLinear {
    inner: Box<dyn ImexStiffLinear>,
    decl: Option<Decl>,
    mode: Mode,
    atol: f64,
    pending: Option<u64>,
    prepared: Option<(f64, f64)>,
    stage: usize,
    epoch: u64,
    current: Option<Budget>,
    applied: u64,
    fallback: u64,
    tightened: u64,
    checks: u64,
    rejected: u64,
    setup_flops: u64,
    sum_bound: f64,
    worst_ratio: f64,
    max_resid: f64,
    tol_ratio_min: f64,
    trace: bool,
    injection: f64,
    records: Vec<Value>,
    scratch: Vec<f64>,
    res: Vec<f64>,
}
impl BudgetLinear {
    fn new(inner: Box<dyn ImexStiffLinear>, decl: Option<Decl>, mode: Mode, atol: f64) -> Self {
        let n = inner.dimension();
        Self {
            inner,
            decl,
            mode,
            atol,
            pending: None,
            prepared: None,
            stage: 0,
            epoch: 0,
            current: None,
            applied: 0,
            fallback: 0,
            tightened: 0,
            checks: 0,
            rejected: 0,
            setup_flops: 0,
            sum_bound: 0.,
            worst_ratio: 0.,
            max_resid: 0.,
            tol_ratio_min: 1.,
            trace: false,
            injection: 0.,
            records: Vec::new(),
            scratch: vec![0.; n],
            res: vec![0.; n],
        }
    }
    fn stats(&self) -> Value {
        json!({"budget_attempts":self.applied,"fallback_attempts":self.fallback,"tightened_stages":self.tightened,"true_residual_checks":self.checks,"residual_rejections":self.rejected,"witness_setup_flops":self.setup_flops,"max_partial_budget_ratio":self.worst_ratio,"max_true_residual":self.max_resid,"min_tol_ratio":self.tol_ratio_min,"epochs":self.epoch})
    }
}
impl ImexStiffLinear for BudgetLinear {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }
    fn is_time_independent(&self) -> bool {
        self.inner.is_time_independent()
    }
    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        o: &mut [f64],
        w: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.prepared = None;
        self.pending = None;
        self.current = None;
        self.inner.apply_l(t, y, o, w)?;
        self.pending = Some(t.to_bits());
        Ok(())
    }
    fn prepare_shifted(&mut self, t: f64, shift: f64, w: &mut WorkCounters) -> CoreResult<()> {
        self.prepared = None;
        self.current = None;
        if self.pending.take() != Some(t.to_bits())
            || !shift.is_finite()
            || shift <= 0.
            || !self.inner.is_time_independent()
        {
            return Err(CoreError::InvalidInput(
                "P2 attempt stamp/shift invalid".into(),
            ));
        }
        self.inner.prepare_shifted(t, shift, w)?;
        self.epoch += 1;
        self.stage = 0;
        self.sum_bound = 0.;
        if self.mode.candidate() {
            self.current = self.decl.as_ref().and_then(|d| {
                budget(
                    d,
                    self.dimension(),
                    shift / TAB.gamma,
                    self.atol,
                    self.mode,
                    self.epoch,
                )
            });
            if let Some(b) = &self.current {
                self.applied += 1;
                self.setup_flops += b.setup_flops
            } else {
                self.fallback += 1
            }
        }
        self.prepared = Some((t, shift));
        Ok(())
    }
    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        w: &mut WorkCounters,
    ) -> CoreResult<()> {
        let (t, shift) = self
            .prepared
            .ok_or_else(|| CoreError::InvalidInput("P2 no current shift".into()))?;
        if self.stage >= 5
            || !tol.is_finite()
            || tol < 0.
            || rhs.len() != self.dimension()
            || u.len() != self.dimension()
        {
            return Err(CoreError::InvalidInput("P2 invalid solve request".into()));
        }
        let i = self.stage;
        self.stage += 1;
        let use_tol = self
            .current
            .as_ref()
            .map(|b| tol.min(b.caps[i]))
            .unwrap_or(tol);
        if use_tol < tol {
            self.tightened += 1;
            self.tol_ratio_min = self.tol_ratio_min.min(use_tol / tol)
        }
        self.inner.solve_shifted_into(rhs, u, use_tol, w)?;
        if self.trace && self.injection != 0. {
            for (j, x) in u.iter_mut().enumerate() {
                *x += self.injection * (i + 1) as f64 * if j % 2 == 0 { 1. } else { -0.5 };
            }
        }
        if self.current.is_some() || self.trace {
            // Not wrapper apply_l: it would invalidate the stamp. Current L action is charged.
            self.inner.apply_l(t, u, &mut self.scratch, w)?;
            for j in 0..rhs.len() {
                self.res[j] = rhs[j] - u[j] + shift * self.scratch[j]
            }
            let rn = safe_l2(&self.res);
            self.checks += 1;
            self.max_resid = self.max_resid.max(rn);
            if self.trace {
                self.records.push(json!({"stage":i+1,"rhs":rhs,"u":u,"r":self.res,"requested":tol,"chosen":use_tol,"residual_l2":rn}));
            }
            if let Some(b) = &self.current {
                self.sum_bound += b.omega[i] * rn;
                self.worst_ratio = self.worst_ratio.max(self.sum_bound / b.total);
                if !rn.is_finite()
                    || rn > use_tol
                    || !self.sum_bound.is_finite()
                    || self.sum_bound > b.total
                {
                    self.rejected += 1;
                    self.prepared = None;
                    return Err(CoreError::LinearSolve(
                        "P2 current residual or output budget exceeded".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}
fn lapply(lp: &SparseLinearPart, x: &[f64], o: &mut [f64]) {
    o.fill(0.);
    for (j, &xj) in x.iter().enumerate() {
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            o[lp.row_idx[k]] += lp.values[k] * xj;
        }
    }
}
fn g(t: f64, n: usize, deriv: bool) -> Vec<f64> {
    (0..n)
        .map(|i| {
            if deriv {
                0.2 * (2. * t + 0.1 * i as f64).cos() * 2.
            } else {
                1. + 0.2 * (2. * t + 0.1 * i as f64).sin()
            }
        })
        .collect()
}
fn diag(i: usize) -> f64 {
    -1. - 0.25 * (i % 5) as f64
}
fn gmres() -> GmresConfig {
    GmresConfig {
        restart: 40,
        max_arnoldi: 400,
        rtol: 1e-8,
        atol: 1e-12,
    }
}
struct Model {
    tf: f64,
    y: Vec<f64>,
    p: ImexSplitProblem,
    lin: Box<dyn ImexStiffLinear>,
    decl: Option<Decl>,
    refs: Vec<Vec<f64>>,
    proxy: f64,
    decl_matrix: Option<Vec<Vec<f64>>>,
}
fn synthetic(name: &str, direct: bool) -> R<Model> {
    let n = match name {
        "affine2" | "nonnormal2" => 2,
        "diffusion64" => 64,
        "diffusion256" => 256,
        _ => return Err("unknown synthetic".into()),
    };
    let mut cp = vec![0];
    let mut ri = vec![];
    let mut va = vec![];
    let mat = if name == "affine2" {
        Some(vec![vec![-8., 2.], vec![2., -4.]])
    } else if name == "nonnormal2" {
        Some(vec![vec![-20., 200.], vec![0., -20.]])
    } else {
        None
    };
    let rate = (n * n) as f64 / 64.;
    for j in 0..n {
        for i in 0..n {
            let x = if let Some(m) = &mat {
                m[i][j]
            } else if i == j {
                -2. * rate
            } else if i == (j + 1) % n || i == (j + n - 1) % n {
                rate
            } else {
                0.
            };
            if x != 0. || i == j {
                ri.push(i);
                va.push(x)
            }
        }
        cp.push(ri.len());
    }
    let lp = SparseLinearPart::new(n, n, cp, ri, va)?;
    let l = lp.clone();
    let lin: Box<dyn ImexStiffLinear> = if direct {
        Box::new(SparseDirectImexLinear::new(
            &lp,
            SparseLuPath::FlopThreshold,
        )?)
    } else {
        Box::new(MatrixFreeKrylovImexLinear::new(
            n,
            true,
            Arc::new(move |_, v, o| {
                lapply(&l, v, o);
                Ok(())
            }),
            gmres(),
        )?)
    };
    let f: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        let gy = g(t, n, false);
        let gd = g(t, n, true);
        lapply(&lp, &gy, o);
        for i in 0..n {
            o[i] = gd[i] - o[i] + diag(i) * (y[i] - gy[i]);
        }
        Ok(())
    });
    let j: cases::ImexJvpFn = Arc::new(move |_, _, v, o| {
        for i in 0..n {
            o[i] = diag(i) * v[i];
        }
        Ok(())
    });
    let tf = 0.5;
    let decl = Decl {
        a: 2.,
        l: if name == "affine2" {
            10.
        } else if name == "nonnormal2" {
            220.
        } else {
            4. * rate
        },
        nonnormal: if name == "nonnormal2" {
            mat.clone()
        } else {
            None
        },
    };
    Ok(Model {
        tf,
        y: g(0., n, false),
        p: ImexSplitProblem::new(name, n, false, f)?.with_nonlinear_jvp(j),
        lin,
        decl: Some(decl),
        refs: (0..=10).map(|k| g(tf * k as f64 / 10., n, false)).collect(),
        proxy: 0.,
        decl_matrix: mat,
    })
}
const REF: &str = include_str!("../../../research/vigilode_rdi/H0/REFERENCES.json");
fn model(name: &str, direct: bool) -> R<Model> {
    if !name.starts_with("IMEX-") {
        return synthetic(name, direct);
    }
    let c = cases::build_all_cases()
        .into_iter()
        .find(|c| c.id == name)
        .ok_or("unknown case")?;
    let guard = cases::WallCapGuard::new(105.);
    let p = c.build_imex_problem(&guard);
    let lin = if direct {
        c.build_linear()
    } else {
        c.build_krylov_linear(true, gmres())
            .ok_or("missing Krylov route")?
    };
    let refj: Value = serde_json::from_str(REF)?;
    let v = &refj["cases"][name];
    let refs: Vec<Vec<f64>> = serde_json::from_value(v["reference"].clone())?;
    if refs.len() != 11 || rel(&refs[0], &c.y0) > 2e-15 {
        return Err("historical IC mismatch".into());
    }
    Ok(Model {
        tf: c.tf,
        y: c.y0,
        p,
        lin,
        decl: None,
        refs,
        proxy: v["proxy"].as_f64().ok_or("missing proxy")?,
        decl_matrix: None,
    })
}
fn rel(x: &[f64], y: &[f64]) -> f64 {
    safe_l2(&x.iter().zip(y).map(|(a, b)| a - b).collect::<Vec<_>>()) / safe_l2(y).max(1e-30)
}
fn run(name: &str, arm: &str, rtol: f64) -> R<Value> {
    let mode = Mode::from(arm)?;
    let atol = 0.01 * rtol;
    let start = Instant::now();
    let m = model(name, mode == Mode::Direct)?;
    let n = m.y.len();
    let mut ws = ImexRosenbrockWorkspace::new(n)?;
    let adaptive = AdaptiveStepConfig {
        atol,
        rtol,
        initial_step: 1e-4,
        max_attempts: 10000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0., m.tf])?;
    let mut lin = BudgetLinear::new(m.lin, m.decl, mode, atol);
    // Candidate fallback on unsupported models runs exactly original backend.
    let supported = lin.decl.is_some() && mode.candidate();
    let linear: &mut dyn ImexStiffLinear = if supported {
        &mut lin
    } else {
        lin.inner.as_mut()
    };
    let result = ws.integrate_dense_observed(
        &m.p,
        linear,
        (0., m.tf),
        &m.y,
        &adaptive,
        &sched,
        &ImexRosenbrockConfig::default(),
    );
    let mut row = match result {
        Err(e) => json!({"status":"typed_failure","message":e.to_string()}),
        Ok((r, segments)) => {
            let mut x = json!({"status":if r.observed.success{"success"}else{"incomplete"},"message":r.observed.message,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,"work":r.observed.counters});
            if r.observed.success {
                let mut obs = Vec::new();
                let mut max = 0.0_f64;
                let mut ep = 0.;
                for k in 0..=10 {
                    let mut y = vec![0.; n];
                    segments.evaluate_into(m.tf * k as f64 / 10., &mut y)?;
                    let e = rel(&y, &m.refs[k]);
                    if !e.is_finite() {
                        return Err("nonfinite metric".into());
                    }
                    max = max.max(e);
                    ep = e;
                    obs.push(y);
                }
                x["error"] = json!(max);
                x["endpoint"] = json!(ep);
                x["observations"] = json!(obs);
            }
            x
        }
    };
    row["case"] = json!(name);
    row["arm"] = json!(arm);
    row["rtol"] = json!(rtol);
    row["n"] = json!(n);
    row["reference_proxy"] = json!(m.proxy);
    row["supported"] = json!(supported);
    row["budget"] = lin.stats();
    row["fallback_original"] = json!(mode.candidate() && !supported);
    row["wall_seconds"] = json!(start.elapsed().as_secs_f64());
    Ok(row)
}
fn diagnostic(name: &str) -> R<Value> {
    let m = synthetic(name, true)?;
    let n = m.y.len();
    if n != 2 {
        return Err("diagnostic requires two-dimensional affine case".into());
    }
    let h = 0.04;
    let t = 0.;
    let mut ws = ImexRosenbrockWorkspace::new(n)?;
    let mut lin = BudgetLinear::new(m.lin, m.decl.clone(), Mode::Baseline, 1e-8);
    lin.trace = true;
    let mut all = Vec::new();
    for amplitude in [0., 1e-7] {
        lin.injection = amplitude;
        lin.records.clear();
        let mut w = WorkCounters::default();
        let wrms = ws.attempt(
            &m.p,
            &mut lin,
            t,
            &m.y,
            h,
            1e-8,
            1e-6,
            &ImexRosenbrockConfig::default(),
            &mut w,
        )?;
        let mut dense = Vec::new();
        for theta in [0.25, 0.5, 0.75, 1.0] {
            let mut v = vec![0.; n];
            ws.eval_dense_into(&m.y, theta, h, &mut v)?;
            dense.push(v);
        }
        all.push(json!({"amplitude":amplitude,"stages":lin.records,"high":ws.y_new(),"dense":dense,"wrms":wrms,"work":w}));
    }
    let b = budget(m.decl.as_ref().unwrap(), n, h, 1e-8, Mode::Weighted, 0).unwrap();
    Ok(
        json!({"case":name,"h":h,"t":t,"y":m.y,"L":m.decl_matrix,"A":[[diag(0),0.],[0.,diag(1)]],"forcing_at_stage":TAB.c.map(|c|{let tt=t+c*h;let gg=g(tt,n,false);let gd=g(tt,n,true);let l=m.decl_matrix.as_ref().unwrap();(0..n).map(|i|gd[i]-l[i].iter().zip(&gg).map(|(a,b)|a*b).sum::<f64>()-diag(i)*gg[i]).collect::<Vec<_>>()}),"tableau":{"ai":TAB.a_imp,"ae":TAB.a_exp,"b":TAB.b,"low":TAB.b_hat,"d1":TAB.dense_d1,"d2":TAB.dense_d2,"d3":TAB.dense_d3,"gamma":TAB.gamma},"budget":{"omega":b.omega,"kappa":b.kappa,"total":b.total,"caps":b.caps},"runs":all}),
    )
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let row = if a.len() == 3 && a[1] == "--diagnostic" {
        diagnostic(&a[2])?
    } else if a.len() == 4 {
        run(&a[1], &a[2], a[3].parse()?)?
    } else {
        return Err("usage: rdi_p2 CASE ARM RTOL | --diagnostic CASE".into());
    };
    println!("{}", serde_json::to_string(&row)?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_and_invalid_budget() {
        assert!(caps([0.; 5], 1., true).is_none());
        assert!(caps([1.; 5], -1., false).is_none());
        assert!(caps([f64::NAN; 5], 1., true).is_none());
        let c = caps([0., 1., 2., 4., 8.], 1., true).unwrap();
        assert_eq!(c[0], f64::MAX);
        assert!((c[1] / c[4] - 8.).abs() < 1e-13);
    }
    #[test]
    fn budget_dense_and_caps() {
        let d = Decl {
            a: 2.,
            l: 8.,
            nonnormal: None,
        };
        for m in [Mode::Uniform, Mode::Weighted] {
            let b = budget(&d, 2, 0.1, 1e-8, m, 0).unwrap();
            assert!(b.omega.iter().zip(b.caps).map(|(a, b)| a * b).sum::<f64>() <= b.total);
            assert!(b.omega.iter().all(|&x| x > 0.));
        }
    }
    #[test]
    fn stale_and_invalid_requests() {
        let m = synthetic("affine2", true).unwrap();
        let mut l = BudgetLinear::new(m.lin, m.decl, Mode::Weighted, 1e-8);
        let mut w = WorkCounters::default();
        let mut v = [0.; 2];
        assert!(l.prepare_shifted(0., 0.01, &mut w).is_err());
        l.apply_l(0., &[1., 2.], &mut v, &mut w).unwrap();
        assert!(l.prepare_shifted(0.1, 0.01, &mut w).is_err());
        l.apply_l(0., &[1., 2.], &mut v, &mut w).unwrap();
        l.prepare_shifted(0., 0.01, &mut w).unwrap();
        assert!(
            l.solve_shifted_into(&[1., 2.], &mut v, f64::NAN, &mut w)
                .is_err()
        );
        l.apply_l(0.1, &[1., 2.], &mut v, &mut w).unwrap();
        assert!(
            l.solve_shifted_into(&[1., 2.], &mut v, 1e-9, &mut w)
                .is_err()
        );
    }
    #[test]
    fn rejection_is_atomic() {
        let m = synthetic("affine2", true).unwrap();
        let mut l = BudgetLinear::new(m.lin, m.decl, Mode::Weighted, 1e-8);
        l.trace = true;
        l.injection = 0.01;
        let mut w = WorkCounters::default();
        let mut ws = ImexRosenbrockWorkspace::new(2).unwrap();
        let old = m.y.clone();
        assert!(
            ws.attempt(
                &m.p,
                &mut l,
                0.,
                &m.y,
                0.05,
                1e-8,
                1e-6,
                &Default::default(),
                &mut w
            )
            .is_err()
        );
        assert_eq!(m.y, old);
        assert_eq!(l.rejected, 1);
        l.injection = 0.;
        let z = ws.attempt(
            &m.p,
            &mut l,
            0.,
            &m.y,
            0.05,
            1e-8,
            1e-6,
            &Default::default(),
            &mut w,
        );
        assert!(z.is_ok());
    }
    #[test]
    fn witness_stale_epoch() {
        let j = vec![vec![-20., 200.], vec![0., -20.]];
        let mk = |ep| {
            LinearTargetId::shifted(
                &j,
                0.04,
                0.25,
                FrozenMetric::new(&[1., 1.]).unwrap(),
                Some(ep),
                AssemblyUncertainty::Exact,
                DeclaredStructure::Dense,
            )
            .unwrap()
        };
        let a = mk(1);
        let w = ResidualGainWitness::new(a).unwrap();
        assert!(w.certify(&mk(2), &[1., 1.], &[0., 0.]).is_unavailable());
        assert!(w.shifted_infinity_gain_upper().unwrap().0 >= 1.);
    }
    #[test]
    fn fallback_missing_bound() {
        let m = synthetic("affine2", true).unwrap();
        let mut l = BudgetLinear::new(m.lin, None, Mode::Weighted, 1e-8);
        let mut w = WorkCounters::default();
        let mut v = [0.; 2];
        l.apply_l(0., &[1., 2.], &mut v, &mut w).unwrap();
        l.prepare_shifted(0., 0.01, &mut w).unwrap();
        assert_eq!(l.fallback, 1);
        l.solve_shifted_into(&[1., 2.], &mut v, 1e-9, &mut w)
            .unwrap();
        assert_eq!(l.checks, 0);
        assert_eq!(l.tightened, 0);
    }
}
