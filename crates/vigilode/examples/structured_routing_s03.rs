//! S03: frozen S02 predictor versus an actual simple routing policy.
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::SeparablePreconditioner;
use vigilode::{
    Atol, CallbackError, Jacobian, MfStageSolvePolicy, Options, Problem, SparseLuPath, VigilODE,
};

const DECAY: f64 = 0.5;
const POLICY: &str = include_str!("../../../research/structured_routing/S02/POLICY.json");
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
// Graph separator proxy, not actual faer symbolic fill.
fn sep(shape: &[usize]) -> u64 {
    let n = shape.iter().product::<usize>();
    if n == 0 {
        return 0;
    }
    if n <= 16 {
        return (n as u64).pow(3);
    }
    let axis = (0..shape.len()).max_by_key(|&a| shape[a]).unwrap();
    let s = (n / shape[axis]) as u64;
    let mut l = shape.to_vec();
    let mut r = shape.to_vec();
    l[axis] = shape[axis] / 2;
    r[axis] = shape[axis] - l[axis] - 1;
    s.pow(3) + sep(&l) + sep(&r)
}
fn dot(c: &Value, key: &str, x: &[f64]) -> f64 {
    let a = c[key].as_array().unwrap();
    assert_eq!(a.len(), x.len());
    a.iter().zip(x).map(|(a, b)| a.as_f64().unwrap() * b).sum()
}
fn phi(k: f64, kind: &str) -> f64 {
    if kind == "sqrt" {
        k.sqrt() - 1.
    } else {
        assert_eq!(kind, "log");
        k.ln()
    }
}
fn predict(g: &Grid) -> (&'static str, Value) {
    let p: Value = serde_json::from_str(POLICY).unwrap();
    let (vbar, d) = g.potential();
    let alpha = 1. / (p["hbar"].as_f64().unwrap() * p["gamma"].as_f64().unwrap()) + DECAY + vbar;
    let m = 2. / (g.k + 1.);
    let big = 2. * g.k / (g.k + 1.);
    let (mut l0, mut l1, mut ell) = (0., 0., 0.);
    for &s in &g.shape {
        let h = s as f64 + 1.;
        let a = std::f64::consts::PI / (2. * h);
        l0 += 4. * g.diff * h * h * a.sin().powi(2);
        l1 += 4. * g.diff * h * h * a.cos().powi(2);
        ell += (2. * h).log2() / 10.;
    }
    let beta = l1 / (alpha + l1);
    let delta = d / (alpha + l0);
    let lo = 1. - (1. - m) * beta - delta;
    let hi = 1. + (big - 1.) * beta + delta;
    let lw = alpha + m * l0 - d;
    let uw = alpha + big * l1 + d;
    assert!(alpha > 0. && lw > 0. && lo > 0.);
    let kp = uw / lw;
    let kc = hi / lo;
    let graph = sep(&g.shape);
    let xp = phi(kp, p["p_phi"].as_str().unwrap());
    let xc = phi(kc, p["c_phi"].as_str().unwrap());
    let c = &p["coef"];
    let s = dot(c, "sparse", &[1., graph as f64 / g.n as f64 / 1000.]);
    let (b, z, qp, qc, ap) = if p["mode"] == "direct" {
        (
            dot(c, "p2", &[1., xp]),
            dot(c, "pc", &[1., ell, ell * xc]),
            None,
            None,
            None,
        )
    } else {
        assert_eq!(p["mode"], "factorized");
        let qp = dot(c, "q_p2", &[1., xp]);
        let qc = dot(c, "q_pc", &[1., xc]);
        let ap = dot(c, "app_pc", &[1., xc]);
        (
            dot(c, "p2", &[1., qp]),
            dot(c, "pc", &[1., qc, ell * ap]),
            Some(qp),
            Some(qc),
            Some(ap),
        )
    };
    let costs = [s.max(1e-12), b.max(1e-12), z.max(1e-12)];
    let names = ["sparse", "p2", "pc"];
    let mut best = 0;
    for i in 1..3 {
        if costs[i] < costs[best] {
            best = i;
        }
    }
    (
        names[best],
        json!({"alpha":alpha,"vbar":vbar,"d":d,"G":graph,"ell":ell,"lambda_min_K0":l0,"lambda_max_K0":l1,"kappa_p2":kp,"kappa_pc":kc,"pc_bounds":[lo,hi],"predicted_q_p2":qp,"predicted_q_pc":qc,"predicted_apps_pc":ap,"cost":{"sparse":costs[0],"p2":costs[1],"pc":costs[2]}}),
    )
}
fn simple(g: &Grid) -> &'static str {
    if g.k == 1. {
        "pc"
    } else if g.shape.len() == 2 {
        "sparse"
    } else {
        "p2"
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
    if arm == "predict" {
        let start = Instant::now();
        let (name, f) = predict(&g);
        let ns = start.elapsed().as_nanos();
        println!(
            "{}",
            json!({"shape":g.shape,"K":k,"law":law,"D":diff,"T":duration,"q_scale":q_scale,"choice":name,"simple":simple(&g),"features":f,"selector_ns":ns})
        );
        return;
    }
    assert!(
        ["sparse", "p2", "pc", "auto", "simple"].contains(&arm)
            && [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7].contains(&tol)
    );
    let start = Instant::now();
    let (name, selection, selector_ns) = if arm == "auto" {
        let t = Instant::now();
        let (s, f) = predict(&g);
        let ns = t.elapsed().as_nanos();
        (s, Some(f), ns)
    } else if arm == "simple" {
        let t = Instant::now();
        let name = simple(&g);
        let ns = t.elapsed().as_nanos();
        (name, None, ns)
    } else {
        (arm, None, 0)
    };
    let r = g.clone();
    let j = g.clone();
    let p = Problem::new(n, move |_, y, o| {
        r.rhs(y, o);
        Ok::<(), CallbackError>(())
    })
    .autonomous();
    let v = move |_: f64, y: &[f64], x: &[f64], o: &mut [f64]| {
        j.jvp(y, x, o);
        Ok::<(), CallbackError>(())
    };
    let opts = Options {
        rtol: tol,
        atol: Atol::Scalar(0.001 * tol),
        h0: 1e-6,
        max_steps: 10000,
        ..Default::default()
    };
    let sol = match name {
        "sparse" => VigilODE::solve_sparse(
            &p.jacobian(Jacobian::sparse_jvp(g.pattern(), v)),
            (0., duration),
            &g.y0,
            &opts,
            SparseLuPath::FlopThreshold,
        ),
        "p2" => VigilODE::solve_matrix_free(
            &p.jacobian(Jacobian::jvp(v)),
            (0., duration),
            &g.y0,
            &opts,
            MfStageSolvePolicy::ColumnTestedDoubling,
        ),
        "pc" => VigilODE::solve_matrix_free_preconditioned(
            &p.jacobian(Jacobian::jvp(v)),
            (0., duration),
            &g.y0,
            &opts,
            MfStageSolvePolicy::ColumnTestedDoubling,
            &g.preconditioner(),
        ),
        _ => unreachable!(),
    };
    let wall = start.elapsed().as_nanos();
    let result = match sol {
        Ok(s) => {
            json!({"success":s.is_success(),"end_t":s.t.last(),"endpoint":s.final_state(),"accepted":s.stats.accepted_steps,"rejected":s.stats.rejected_steps,"attempts":s.stats.attempts,"work":s.stats.counters,"driver":s.stats.driver_work})
        }
        Err(e) => json!({"success":false,"error":e.to_string()}),
    };
    println!(
        "{}",
        json!({"shape":g.shape,"K":k,"law":law,"D":diff,"T":duration,"q_scale":q_scale,"n":n,"arm":arm,"executed":name,"rtol":tol,"native_wall_ns":wall,"selector_ns":selector_ns,"selection":selection,"result":result})
    );
}
