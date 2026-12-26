//! Audit diagnostic (2026-12-21, scratch only): which safety refusal fires on Robertson in mass
//! form, at which step sizes. A delegating wrapper records `last_defect()` on every `Err`.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::{
    MassArithmeticDefect, MassDenseLuClient, MassSafetyMode, StageMass,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, StageLinearSystem,
    integrate_rodas5p_fast_client_observed_with_atol,
};

#[derive(Clone, Debug)]
struct Rec {
    phase: &'static str,
    t: f64,
    h: f64,
    defect: Option<MassArithmeticDefect>,
}

struct Recorder {
    inner: MassDenseLuClient,
    log: Arc<Mutex<Vec<Rec>>>,
    attempts: Arc<Mutex<Vec<(f64, f64)>>>,
    t: f64,
    h: f64,
}

impl StageLinearSystem for Recorder {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }
    fn linearize(&mut self, p: &OdeProblem, t: f64, y: &[f64], c: &mut WorkCounters) -> CoreResult<()> {
        self.inner.linearize(p, t, y, c)
    }
    fn begin_attempt(&mut self, t: f64, y: &[f64], h: f64) -> CoreResult<()> {
        self.t = t;
        self.h = h;
        self.attempts.lock().unwrap().push((t, h));
        self.inner.begin_attempt(t, y, h)
    }
    fn factor(&mut self, inv: f64, c: &mut WorkCounters) -> CoreResult<()> {
        let r = self.inner.factor(inv, c);
        if r.is_err() {
            self.log.lock().unwrap().push(Rec { phase: "factor", t: self.t, h: self.h, defect: self.inner.last_defect() });
        }
        r
    }
    fn solve_in_place(&mut self, b: &mut [f64], c: &mut WorkCounters) -> CoreResult<()> {
        let r = self.inner.solve_in_place(b, c);
        if r.is_err() {
            self.log.lock().unwrap().push(Rec { phase: "solve", t: self.t, h: self.h, defect: self.inner.last_defect() });
        }
        r
    }
    fn stage_mass(&self) -> Option<StageMass<'_>> {
        self.inner.stage_mass()
    }
    fn configure_step_scales(&mut self, atol: f64, atol_vector: &[f64], rtol: f64, y: &[f64]) {
        self.inner.configure_step_scales(atol, atol_vector, rtol, y)
    }
    fn set_auxiliary_rhs_scale(&mut self, scale: f64) {
        self.inner.set_auxiliary_rhs_scale(scale)
    }
    fn observe_stage_rhs_assembly(&mut self, b: &[f64]) {
        self.inner.observe_stage_rhs_assembly(b)
    }
}

type Rhs = fn(&[f64], &mut [f64]);
type Jac = fn(&[f64]) -> Vec<f64>;

fn rob_f(y: &[f64], f: &mut [f64]) {
    f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
    f[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
    f[2] = 3.0e7 * y[1] * y[1];
}
fn rob_j(y: &[f64]) -> Vec<f64> {
    vec![-0.04, 1.0e4 * y[2], 1.0e4 * y[1], 0.04, -1.0e4 * y[2] - 6.0e7 * y[1], -1.0e4 * y[1], 0.0, 6.0e7 * y[1], 0.0]
}
fn vdp_f(y: &[f64], f: &mut [f64]) {
    f[0] = y[1];
    f[1] = ((1.0 - y[0] * y[0]) * y[1] - y[0]) / 1.0e-6;
}
fn vdp_j(y: &[f64]) -> Vec<f64> {
    vec![0.0, 1.0, (-2.0 * y[0] * y[1] - 1.0) / 1.0e-6, (1.0 - y[0] * y[0]) / 1.0e-6]
}
fn ore_f(y: &[f64], f: &mut [f64]) {
    f[0] = 77.27 * (y[1] + y[0] * (1.0 - 8.375e-6 * y[0] - y[1]));
    f[1] = (y[2] - (1.0 + y[0]) * y[1]) / 77.27;
    f[2] = 0.161 * (y[0] - y[2]);
}
fn ore_j(y: &[f64]) -> Vec<f64> {
    vec![77.27 * (1.0 - 2.0 * 8.375e-6 * y[0] - y[1]), 77.27 * (1.0 - y[0]), 0.0, -y[1] / 77.27, -(1.0 + y[0]) / 77.27, 1.0 / 77.27, 0.161, 0.0, -0.161]
}

fn mass_problem(n: usize, f: Rhs, j: Jac, m: Vec<f64>) -> OdeProblem {
    let (m1, m2) = (m.clone(), m);
    OdeProblem::new(
        "mass-form",
        n,
        Arc::new(move |_, y: &[f64], out: &mut [f64]| {
            let mut tmp = vec![0.0; n];
            f(y, &mut tmp);
            for i in 0..n {
                out[i] = (0..n).map(|k| m1[i * n + k] * tmp[k]).sum();
            }
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, y: &[f64]| {
            let jj = j(y);
            let mut d = DenseMatrix::zeros(n, n);
            for i in 0..n {
                for k in 0..n {
                    d.as_mut_slice()[i * n + k] = (0..n).map(|l| m2[i * n + l] * jj[l * n + k]).sum();
                }
            }
            Ok(d)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("problem")
}

fn diag(d: &[f64]) -> Vec<f64> {
    let n = d.len();
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = d[i];
    }
    m
}

#[test]
fn audit_mass_defect_kinds() {
    let cases: Vec<(&str, usize, Rhs, Jac, Vec<f64>, f64, Vec<(&str, Vec<f64>)>)> = vec![
        ("robertson", 3, rob_f, rob_j, vec![1.0, 0.0, 0.0], 40.0, vec![("diag(2,0.5,4)", diag(&[2.0, 0.5, 4.0])), ("diag(3,0.7,5)", diag(&[3.0, 0.7, 5.0])), ("identity", diag(&[1.0, 1.0, 1.0]))]),
        ("vanderpol_eps1e-6", 2, vdp_f, vdp_j, vec![2.0, 0.0], 2.0, vec![("identity", diag(&[1.0, 1.0])), ("diag(2,0.5)", diag(&[2.0, 0.5]))]),
        ("oregonator", 3, ore_f, ore_j, vec![1.0, 2.0, 3.0], 360.0, vec![("identity", diag(&[1.0, 1.0, 1.0])), ("diag(2,0.5,4)", diag(&[2.0, 0.5, 4.0]))]),
    ];
    for (cname, n, f, j, y0, t1, masses) in cases {
        for (name, mass) in masses {
            for rtol in [1.0e-6, 1.0e-8] {
                let log = Arc::new(Mutex::new(Vec::new()));
                let attempts = Arc::new(Mutex::new(Vec::new()));
                let client = Recorder {
                    inner: MassDenseLuClient::with_safety_mode(n, &mass, MassSafetyMode::SafeDefault).expect("mass"),
                    log: log.clone(),
                    attempts: attempts.clone(),
                    t: 0.0,
                    h: 0.0,
                };
                let adaptive = AdaptiveStepConfig { rtol, atol: rtol * 1.0e-2, initial_step: 1.0e-4, max_attempts: 100_000, ..AdaptiveStepConfig::default() };
                let schedule = OutputSchedule::new(vec![0.0, t1]).expect("schedule");
                let atol = vec![adaptive.atol; n];
                let p = mass_problem(n, f, j, mass.clone());
                let run = integrate_rodas5p_fast_client_observed_with_atol(&p, Box::new(client), (0.0, t1), &y0, &adaptive, &schedule, &atol);
                let recs = log.lock().unwrap().clone();
                let att = attempts.lock().unwrap().clone();
                let mut by_kind: BTreeMap<String, (usize, f64, f64, f64, f64, f64)> = BTreeMap::new();
                for r in &recs {
                    let (key, metric, thr) = match &r.defect {
                        Some(d) => (format!("{}:{:?}", r.phase, d.kind), d.metric, d.threshold),
                        None => (format!("{}:<none>", r.phase), f64::NAN, f64::NAN),
                    };
                    let e = by_kind.entry(key).or_insert((0, f64::INFINITY, 0.0, f64::INFINITY, 0.0, thr));
                    e.0 += 1;
                    e.1 = e.1.min(r.h);
                    e.2 = e.2.max(r.h);
                    e.3 = e.3.min(metric);
                    e.4 = e.4.max(metric);
                }
                let status = match &run {
                    Ok((result, _, _)) => format!("success={} acc={} rej={}", result.observed.success, result.accepted_steps, result.rejected_steps),
                    Err(e) => format!("driver_error={}", format!("{e:?}").chars().take(90).collect::<String>()),
                };
                println!("AUDITK case={cname} mass={name} rtol={rtol:e} {status} refusals={} attempts_seen={}", recs.len(), att.len());
                for (k, v) in &by_kind {
                    println!("AUDITK    {k} count={} h_range=[{:e}, {:e}] metric_range=[{:e}, {:e}] threshold={:e}", v.0, v.1, v.2, v.3, v.4, v.5);
                }
            }
        }
    }
}
