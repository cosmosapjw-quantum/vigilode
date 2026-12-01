//! S04 actual native correction/GMRES comparison.
use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace,
    RoutingOptions,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::SeparablePreconditioner;

const DECAY: f64 = 0.5;
struct Grid {
    shape: Vec<usize>,
    n: usize,
    k: f64,
    diff: f64,
    duration: f64,
    q_scale: f64,
    law: String,
    rows: Vec<Vec<(usize, f64)>>,
    diag: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
}
impl Grid {
    fn new(shape: Vec<usize>, k: f64, diff: f64, duration: f64, q_scale: f64) -> Self {
        let law = if q_scale == 0. { "linear" } else { "logistic" };
        assert!(matches!(shape.len(), 2 | 3) && shape.iter().all(|m| *m >= 4 && m % 2 == 0));
        assert!(
            k >= 1.
                && k <= 7.
                && diff > 0.
                && diff <= 0.06
                && duration > 0.
                && duration <= 0.4
                && q_scale >= 0.
                && q_scale <= 64.
        );
        let n = shape.iter().product::<usize>();
        let d = shape.len();
        let stride = (0..d)
            .map(|a| shape[..a].iter().product::<usize>())
            .collect::<Vec<_>>();
        let coord = |i: usize, a: usize| (i / stride[a]) % shape[a];
        let coeff = |i: usize| {
            if (0..d).filter(|&a| coord(i, a) >= shape[a] / 2).count() % 2 == 0 {
                2. / (k + 1.)
            } else {
                2. * k / (k + 1.)
            }
        };
        let mut rows = Vec::with_capacity(n);
        let mut diag = Vec::with_capacity(n);
        let mut y0 = Vec::with_capacity(n);
        let mut q = Vec::with_capacity(n);
        for i in 0..n {
            let mut row = Vec::new();
            let mut total = DECAY;
            let mut bump = 1.;
            let mut parity = 0;
            for a in 0..d {
                let j = coord(i, a);
                let h = 1. / (shape[a] + 1) as f64;
                let rate = diff / h / h;
                bump *= (std::f64::consts::PI * (j + 1) as f64 * h).sin();
                parity += j;
                for side in [-1i32, 1] {
                    if (side < 0 && j == 0) || (side > 0 && j + 1 == shape[a]) {
                        total += rate * coeff(i);
                    } else {
                        let o = if side < 0 {
                            i - stride[a]
                        } else {
                            i + stride[a]
                        };
                        let f = rate * (coeff(i) + coeff(o)) / 2.;
                        total += f;
                        row.push((o, f));
                    }
                }
            }
            row.sort_by_key(|x| x.0);
            rows.push(row);
            diag.push(-total);
            y0.push(0.1 + bump + if parity % 2 == 0 { 0.03 } else { -0.03 });
            q.push(
                q_scale
                    * if law == "linear" {
                        0.
                    } else if coord(i, 0) < shape[0] / 2 {
                        1.125
                    } else {
                        1.875
                    },
            );
        }
        Self {
            shape,
            n,
            k,
            diff,
            duration,
            q_scale,
            law: law.to_string(),
            rows,
            diag,
            q,
            y0,
        }
    }
    fn action(&self, x: &[f64], o: &mut [f64]) {
        for i in 0..self.n {
            let mut v = self.diag[i] * x[i];
            for &(j, a) in &self.rows[i] {
                v += a * x[j];
            }
            o[i] = v;
        }
    }
    fn rhs(&self, y: &[f64], o: &mut [f64]) {
        self.action(y, o);
        for i in 0..self.n {
            o[i] += self.q[i] * y[i] * (1. - y[i]);
        }
    }
    fn jvp(&self, y: &[f64], v: &[f64], o: &mut [f64]) {
        self.action(v, o);
        for i in 0..self.n {
            o[i] += self.q[i] * (1. - 2. * y[i]) * v[i];
        }
    }
    fn pattern(&self) -> SparsityPattern {
        let rows = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut a = row.iter().map(|v| v.0).collect::<Vec<_>>();
                a.push(i);
                a.sort_unstable();
                a
            })
            .collect::<Vec<_>>();
        SparsityPattern::from_rows(self.n, &rows).unwrap()
    }
    fn potential(&self) -> (f64, f64) {
        let v = |i: usize| -self.q[i] * (1. - 2. * self.y0[i]);
        let mean = (0..self.n).map(v).sum::<f64>() / self.n as f64;
        let d = (0..self.n).map(|i| (v(i) - mean).abs()).fold(0., f64::max);
        (mean, d)
    }
    fn preconditioner(&self) -> SeparablePreconditioner {
        let h = self
            .shape
            .iter()
            .map(|&m| 1. / (m + 1) as f64)
            .collect::<Vec<_>>();
        let rate = -DECAY - self.potential().0;
        if self.shape.len() == 2 {
            SeparablePreconditioner::dirichlet_box::<2>(
                self.shape.clone().try_into().unwrap(),
                h.try_into().unwrap(),
                [self.diff; 2],
                rate,
            )
            .unwrap()
        } else {
            SeparablePreconditioner::dirichlet_box::<3>(
                self.shape.clone().try_into().unwrap(),
                h.try_into().unwrap(),
                [self.diff; 3],
                rate,
            )
            .unwrap()
        }
    }
}
fn main() {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    assert_eq!(a.len(), 7);
    let shape = a[0]
        .split('x')
        .map(|s| s.parse().unwrap())
        .collect::<Vec<usize>>();
    let k = a[1].parse::<f64>().unwrap();
    let diff = a[2].parse::<f64>().unwrap();
    let duration = a[3].parse::<f64>().unwrap();
    let q_scale = a[4].parse::<f64>().unwrap();
    let arm = a[5].as_str();
    let tol = a[6].parse::<f64>().unwrap();
    let g = Arc::new(Grid::new(shape, k, diff, duration, q_scale));
    let law = &g.law;
    let n = g.n;
    if arm == "source" {
        let states = [g.y0.clone(), g.y0.iter().map(|x| 0.8 * x).collect()];
        let v = (0..n)
            .map(|i| ((i % 17) as f64 - 8.) / 16.)
            .collect::<Vec<_>>();
        let dirs = [vec![1.; n], v];
        let mut probes = Vec::new();
        for y in &states {
            let mut rhs = vec![0.; n];
            g.rhs(y, &mut rhs);
            let mut jvps = Vec::new();
            for d in &dirs {
                let mut o = vec![0.; n];
                g.jvp(y, d, &mut o);
                jvps.push(o);
            }
            probes.push(json!({"y":y,"rhs":rhs,"jvps":jvps}));
        }
        println!(
            "{}",
            json!({"shape":g.shape,"K":k,"law":g.law,"D":g.diff,"T":g.duration,"q_scale":g.q_scale,"n":n,"y0":g.y0,"directions":dirs,"probes":probes,"nnz":g.pattern().nnz()})
        );
        return;
    }

    let (name, stage_h) = match arm.split_once('@') {
        Some((a, h)) => (a, Some(h.parse::<f64>().unwrap())),
        None => (arm, None),
    };
    assert!(["p2", "pc", "pc_reuse", "dc1", "dc2"].contains(&name));
    assert!([1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7].contains(&tol));
    let start = Instant::now();
    let rc = Arc::new(AtomicU64::new(0));
    let jc = Arc::new(AtomicU64::new(0));
    let r = g.clone();
    let j = g.clone();
    let rr = rc.clone();
    let jj = jc.clone();
    let p = OdeProblem::new(
        "s04-dirichlet-logistic",
        n,
        Arc::new(
            move |_: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                rr.fetch_add(1, Ordering::Relaxed);
                r.rhs(y, out);
                Ok(())
            },
        ),
        None,
        None,
        Some(Arc::new(
            move |_: f64, y: &[f64], x: &[f64], out: &mut [f64]| -> CoreResult<()> {
                jj.fetch_add(1, Ordering::Relaxed);
                j.jvp(y, x, out);
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut ws = Rodas5pMfFastWorkspace::new(&p, &RoutingOptions::default().matrix_free).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    if name != "p2" {
        ws.set_stage_preconditioner(Some(g.preconditioner().operator()))
            .unwrap();
    }
    if ["pc_reuse", "dc1", "dc2"].contains(&name) {
        ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    }
    ws.set_defect_corrections(match name {
        "dc1" => 1,
        "dc2" => 2,
        _ => 0,
    })
    .unwrap();
    let result = if let Some(h) = stage_h {
        ws.set_stage_solve_records(true);
        let mut counters = WorkCounters::default();
        let status = ws.attempt(
            &p,
            0.,
            &g.y0,
            h,
            true,
            None,
            0.001 * tol,
            tol,
            &mut counters,
        );
        let records = ws
            .stage_solve_records()
            .unwrap()
            .iter()
            .map(|r| {
                json!({
                    "stage":r.stage,"right_norm":r.right_norm,"threshold":r.threshold,
                    "residual_norm":r.residual_norm,"columns":r.columns,"cycles":r.cycles
                })
            })
            .collect::<Vec<_>>();
        let error = status.as_ref().ok().filter(|e| e.is_finite()).copied();
        json!({"success":status.is_ok(),"failure":status.err().map(|e|e.to_string()),"error_norm":error,
        "stages":(0..8).map(|i|ws.stage(i).to_vec()).collect::<Vec<_>>(),
        "stage_records":records,"work":counters})
    } else {
        let a = AdaptiveStepConfig {
            atol: 0.001 * tol,
            rtol: tol,
            initial_step: 1e-6,
            max_attempts: 10000,
            ..Default::default()
        };
        let out = OutputSchedule::new(vec![0., duration]).unwrap();
        match ws.integrate_observed(&p, (0., duration), &g.y0, &a, &out) {
            Ok(s) => json!({"success":s.observed.success,"end_t":s.observed.t.last(),
                "endpoint":s.observed.y.last(),"accepted":s.accepted_steps,"rejected":s.rejected_steps,
                "attempts":s.attempts,"work":s.observed.counters,"driver":s.driver}),
            Err(e) => json!({"success":false,"error":e.to_string()}),
        }
    };
    let wall = start.elapsed().as_nanos();
    println!(
        "{}",
        json!({"shape":g.shape,"K":k,"D":diff,"T":duration,"q_scale":q_scale,
        "n":n,"arm":name,"h":stage_h,"rtol":tol,"native_wall_ns":wall,"result":result,
        "defect":ws.defect_correction_statistics(),"pc_work":ws.stage_preconditioner_work(),
        "stage_solves":ws.stage_solve_policy_statistics(),
        "actual_rhs":rc.load(Ordering::Relaxed),"actual_jvp":jc.load(Ordering::Relaxed)})
    );
}
