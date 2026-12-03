//! T2 training diagnostic. Uses the published T1 branch algebra and existing sparse backends.
#[path = "imex_adversarial_bench/cases.rs"]
mod cases;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
use rodas5p_core::WorkCounters;
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_integrators::{
    ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear,
    OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Instant;
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::{Atol, Jacobian, Options, Problem};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TF: f64 = 0.5;
const RECIPES: &str = include_str!("../../../research/vigilode_rdi/T2/RECIPES.json");
const REF: &str = include_str!("../../../research/vigilode_rdi/H0/REFERENCES.json");
fn val(x: &Value) -> Result<f64> {
    let s = x.as_str().ok_or("expected rational string")?;
    let v = match s.split_once('/') {
        Some((a, b)) => a.parse::<f64>()? / b.parse::<f64>()?,
        None => s.parse()?,
    };
    if !v.is_finite() {
        return Err("nonfinite coefficient".into());
    }
    Ok(v)
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 4e-15 * (1. + a.abs().max(b.abs()))
}
#[derive(Clone, Debug)]
struct Recipe {
    a: f64,
    w: [f64; 4],
    low: [f64; 4],
}
fn parse_recipe(src: &Value) -> Result<Recipe> {
    let a = val(&src["a"])?;
    if !(a == 0.5 || a == 1.)
        || src["branch_counts"] != json!([1, 2, 3, 4])
        || src["clock_color"] != "F"
        || !src["dense"].is_null()
    {
        return Err("unsupported recipe".into());
    }
    let mut w = [0.; 4];
    let mut low = [0.; 4];
    let rows = src["color_stages"].as_array().ok_or("missing rows")?;
    if rows.len() != 20 {
        return Err("wrong row count".into());
    }
    let mut start = 0;
    for m in 1..=4 {
        w[m - 1] = val(&src["high_weights"][m.to_string()])?;
        low[m - 1] = if m == 4 {
            0.
        } else {
            val(&src["low_weights"][m.to_string()])?
        };
        let hi = [-1. / 6., 4., -13.5, 32. / 3.];
        let lo = [0.5, -4., 4.5, 0.];
        if !near(w[m - 1], hi[m - 1]) || !near(low[m - 1], lo[m - 1]) {
            return Err("wrong extrapolation weights".into());
        }
        for i in start..start + 2 * m {
            let r = &rows[i];
            let explicit = (i - start) % 2 == 0;
            if r["color"] != if explicit { "F" } else { "G" } {
                return Err("wrong color".into());
            }
            if !near(val(&r["b"])?, w[m - 1] / m as f64)
                || !near(val(&r["low"])?, low[m - 1] / m as f64)
            {
                return Err("wrong output row".into());
            }
            let ar = r["a"].as_object().ok_or("missing A")?;
            let gr = r["gamma"].as_object().ok_or("missing gamma")?;
            if ar.len() != i - start || gr.len() != if explicit { 0 } else { 1 } {
                return Err("invalid graph shape".into());
            }
            for j in start..i {
                let expected = if !explicit && j + 1 == i {
                    a / m as f64
                } else {
                    1. / m as f64
                };
                if !near(val(&r["a"][j.to_string()])?, expected) {
                    return Err("wrong graph edge".into());
                }
            }
            if !explicit && !near(val(&r["gamma"][i.to_string()])?, 1. / m as f64) {
                return Err("wrong shift".into());
            }
        }
        start += 2 * m;
    }
    Ok(Recipe { a, w, low })
}
fn recipes() -> Result<Vec<Recipe>> {
    serde_json::from_str::<Vec<Value>>(RECIPES)?
        .iter()
        .map(parse_recipe)
        .collect()
}
fn apply(l: &SparseLinearPart, x: &[f64], out: &mut [f64]) {
    out.fill(0.);
    for (j, &xj) in x.iter().enumerate() {
        for k in l.col_ptr[j]..l.col_ptr[j + 1] {
            out[l.row_idx[k]] += l.values[k] * xj
        }
    }
}
fn linpart(n: usize, entry: impl Fn(usize, usize) -> f64) -> Result<SparseLinearPart> {
    let mut cp = vec![0];
    let mut ri = Vec::new();
    let mut va = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = entry(i, j);
            if a != 0. || i == j {
                ri.push(i);
                va.push(a)
            }
        }
        cp.push(ri.len());
    }
    Ok(SparseLinearPart::new(n, n, cp, ri, va)?)
}
fn reference(kind: &str, t: f64, n: usize, deriv: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            if kind.starts_with("constant") {
                if deriv == 0 { 1. } else { 0. }
            } else if kind.starts_with("boundary") {
                let x = (i + 1) as f64 / (n + 1) as f64;
                t.exp() * (1. + x + x * x)
            } else if kind == "matrix" && i == 1 {
                match deriv {
                    0 => 2. + t.cos(),
                    1 => -t.sin(),
                    _ => -t.cos(),
                }
            } else {
                match deriv {
                    0 => 1. + t.sin(),
                    1 => t.cos(),
                    _ => -t.sin(),
                }
            }
        })
        .collect()
}
fn times() -> Vec<f64> {
    (0..=10).map(|j| TF * j as f64 / 10.).collect()
}
struct Model {
    lp: SparseLinearPart,
    imex: ImexSplitProblem,
    y0: Vec<f64>,
    refs: Vec<Vec<f64>>,
    proxy: f64,
    full: Problem,
    pat: SparsityPattern,
}
fn synthetic(kind: &str, nstep: usize) -> Result<Model> {
    let n = match kind {
        "matrix" => 2,
        "boundary31" => 31,
        "boundary127" => 127,
        "constant_fixed_lambda" | "constant_fixed_z" | "smooth_fixed_lambda" | "smooth_fixed_z" => {
            1
        }
        _ => return Err("unknown synthetic".into()),
    };
    let lambda = if kind.ends_with("fixed_z") {
        -10. * nstep as f64 / TF
    } else {
        -100.
    };
    let dx2 = ((n + 1) * (n + 1)) as f64;
    let l = linpart(n, |i, j| {
        if kind.starts_with("boundary") {
            if i == j {
                -2. * dx2
            } else if i.abs_diff(j) == 1 {
                dx2
            } else {
                0.
            }
        } else if i == j {
            lambda
        } else if kind == "matrix" && i == 0 && j == 1 {
            350.
        } else {
            0.
        }
    })?;
    let b = linpart(n, |i, j| {
        if kind == "matrix" && i == 0 && j == 1 {
            2.
        } else if kind == "matrix" && i == 1 && j == 0 {
            -1.
        } else {
            0.
        }
    })?;
    let label = kind.to_owned();
    let (lc, bc, kc) = (l.clone(), b.clone(), label.clone());
    let f: cases::ImexRhsFn = Arc::new(move |t, y, out| {
        let g = reference(&kc, t, n, 0);
        let gd = reference(&kc, t, n, 1);
        let mut tmp = vec![0.; n];
        let diff: Vec<_> = y.iter().zip(&g).map(|(x, z)| x - z).collect();
        apply(&lc, &g, out);
        apply(&bc, &diff, &mut tmp);
        for i in 0..n {
            out[i] = gd[i] - out[i] + tmp[i]
        }
        Ok(())
    });
    // Full RHS uses independently assembled (L+B)(y-g)+g', avoiding split cancellation.
    let (lf, bf, kf) = (l.clone(), b.clone(), label.clone());
    let full = Problem::new(n, move |t, y, out| {
        let g = reference(&kf, t, n, 0);
        let gd = reference(&kf, t, n, 1);
        let diff: Vec<_> = y.iter().zip(&g).map(|(x, z)| x - z).collect();
        let mut tmp = vec![0.; n];
        apply(&lf, &diff, out);
        apply(&bf, &diff, &mut tmp);
        for i in 0..n {
            out[i] += tmp[i] + gd[i]
        }
        Ok(())
    });
    let (lj, bj) = (l.clone(), b.clone());
    let pat = SparsityPattern::from_rows(
        n,
        &(0..n)
            .map(|i| {
                (0..n)
                    .filter(|&j| {
                        i == j
                            || (kind == "matrix")
                            || (kind.starts_with("boundary") && i.abs_diff(j) == 1)
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>(),
    )?;
    let full = full.jacobian(Jacobian::sparse_jvp(pat.clone(), move |_t, _y, v, out| {
        let mut tmp = vec![0.; n];
        apply(&lj, v, out);
        apply(&bj, v, &mut tmp);
        for i in 0..n {
            out[i] += tmp[i]
        }
        Ok(())
    }));
    let (lt, bt, kt) = (l.clone(), b.clone(), label.clone());
    let full = full.time_derivative(move |t, _y, out| {
        let gd = reference(&kt, t, n, 1);
        let gdd = reference(&kt, t, n, 2);
        let mut tmp = vec![0.; n];
        apply(&lt, &gd, out);
        apply(&bt, &gd, &mut tmp);
        for i in 0..n {
            out[i] = gdd[i] - out[i] - tmp[i]
        }
        Ok(())
    });
    let refs = times()
        .iter()
        .map(|&t| reference(kind, t, n, 0))
        .collect::<Vec<_>>();
    Ok(Model {
        lp: l,
        imex: ImexSplitProblem::new(kind, n, false, f)?,
        y0: refs[0].clone(),
        refs,
        proxy: 0.,
        full,
        pat,
    })
}
fn model(kind: &str, nstep: usize) -> Result<Model> {
    if kind != "IMEX-6" {
        return synthetic(kind, nstep);
    }
    let c = cases::build_all_cases()
        .into_iter()
        .find(|x| x.id == "IMEX-6")
        .ok_or("no IMEX6")?;
    let guard = cases::WallCapGuard::new(90.);
    let lp = match &c.linear_kind {
        cases::ImexLinearKind::Sparse(x) => x.clone(),
        _ => return Err("wrong IMEX6 type".into()),
    };
    let refj: Value = serde_json::from_str(REF)?;
    let r = &refj["cases"]["IMEX-6"];
    let refs: Vec<Vec<f64>> = serde_json::from_value(r["reference"].clone())?;
    if refs.len() != 11 || refs[0] != c.y0 {
        // permit independent assembly roundoff only
        let e = rel(&refs[0], &c.y0)?;
        if refs.len() != 11 || e > 2e-15 {
            return Err("reference IC mismatch".into());
        }
    }
    Ok(Model {
        lp,
        imex: c.build_imex_problem(&guard),
        full: c.build_vigilode_problem(&guard),
        pat: c.pattern.clone(),
        y0: c.y0,
        refs,
        proxy: r["proxy"].as_f64().ok_or("no proxy")?,
    })
}
fn linear(lp: &SparseLinearPart) -> Result<SparseDirectImexLinear> {
    Ok(SparseDirectImexLinear::new(
        lp,
        SparseLuPath::FlopThreshold,
    )?)
}
struct BranchWork {
    lin: Vec<SparseDirectImexLinear>,
    v: Vec<f64>,
    e: Vec<f64>,
    state: Vec<f64>,
    rhs: Vec<f64>,
    k: Vec<f64>,
    lk: Vec<f64>,
}
impl BranchWork {
    fn new(lp: &SparseLinearPart) -> Result<Self> {
        let n = lp.nrows;
        Ok(Self {
            lin: (0..4).map(|_| linear(lp)).collect::<Result<_>>()?,
            v: vec![0.; n],
            e: vec![0.; n],
            state: vec![0.; n],
            rhs: vec![0.; n],
            k: vec![0.; n],
            lk: vec![0.; n],
        })
    }
    fn step(
        &mut self,
        r: &Recipe,
        p: &ImexSplitProblem,
        y: &[f64],
        t: f64,
        h: f64,
        work: &mut WorkCounters,
    ) -> Result<(Vec<f64>, Vec<f64>, f64)> {
        if !h.is_finite()
            || h <= 0.
            || !t.is_finite()
            || y.len() != self.v.len()
            || !y.iter().all(|x| x.is_finite())
        {
            return Err("invalid input".into());
        }
        let mut hi = y.to_vec();
        let mut lo = y.to_vec();
        let mut residual = 0.0_f64;
        for m in 1..=4 {
            let d = h / m as f64;
            let lin = &mut self.lin[m - 1];
            lin.prepare_shifted(t, d, work)?;
            self.v.copy_from_slice(y);
            for j in 0..m {
                let ti = t + j as f64 * d;
                p.eval_nonlinear_into(ti, &self.v, &mut self.e, work)?;
                for i in 0..y.len() {
                    self.e[i] *= d;
                    self.state[i] = self.v[i] + r.a * self.e[i]
                }
                lin.apply_l(ti, &self.state, &mut self.rhs, work)?;
                for x in &mut self.rhs {
                    *x *= d
                }
                lin.solve_shifted_into(&self.rhs, &mut self.k, 1e-13, work)?;
                // Independent current shifted residual. Count the additional operator action.
                lin.apply_l(ti, &self.k, &mut self.lk, work)?;
                for i in 0..y.len() {
                    let rr = self.rhs[i] - self.k[i] + d * self.lk[i];
                    let den = 1. + self.rhs[i].abs() + self.k[i].abs() + (d * self.lk[i]).abs();
                    if !rr.is_finite() || !den.is_finite() || rr.abs() / den > 1e-9 {
                        return Err("shift residual rejected".into());
                    }
                    residual = residual.max(rr.abs() / den);
                    self.v[i] += self.e[i] + self.k[i];
                }
                if !self.v.iter().all(|x| x.is_finite()) {
                    return Err("nonfinite substep".into());
                }
            }
            for i in 0..y.len() {
                let delta = self.v[i] - y[i];
                hi[i] += r.w[m - 1] * delta;
                lo[i] += r.low[m - 1] * delta
            }
        }
        if !hi.iter().chain(&lo).all(|x| x.is_finite()) {
            return Err("nonfinite result".into());
        }
        Ok((hi, lo, residual))
    }
}
fn rel(y: &[f64], r: &[f64]) -> Result<f64> {
    if y.len() != r.len() || !y.iter().chain(r).all(|v| v.is_finite()) {
        return Err("nonfinite or mismatched output".into());
    }
    let d = y
        .iter()
        .zip(r)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt();
    let v = r.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-30);
    let e = d / v;
    if !e.is_finite() {
        return Err("nonfinite metric".into());
    }
    Ok(e)
}
fn summary(states: &[Vec<f64>], m: &Model) -> Result<(f64, f64)> {
    if states.len() != m.refs.len() {
        return Err("missing observation".into());
    }
    let mut e = 0.0_f64;
    for (y, r) in states.iter().zip(&m.refs) {
        e = e.max(rel(y, r)?)
    }
    Ok((e, rel(states.last().unwrap(), m.refs.last().unwrap())?))
}
fn run(kind: &str, arm: &str, param: f64) -> Result<Value> {
    let nstep = if arm == "rodas" { 10 } else { param as usize };
    if arm != "rodas" && (nstep < 10 || nstep % 10 != 0) {
        return Err("invalid steps".into());
    }
    let m = model(kind, nstep)?;
    let n = m.y0.len();
    let ts = times();
    // Full measured call includes all solver workspace and factorization setup; excludes model construction.
    let start = Instant::now();
    let (states, work, accepted, rejected, extra, mode): (
        Vec<Vec<f64>>,
        Value,
        usize,
        usize,
        Value,
        &str,
    ) = match arm {
        "half" | "full" => {
            let rec = recipes()?.remove(if arm == "half" { 0 } else { 1 });
            let mut ws = BranchWork::new(&m.lp)?;
            let mut work = WorkCounters::default();
            let mut y = m.y0.clone();
            let mut obs = vec![y.clone()];
            let mut residual = 0.0_f64;
            let mut defect = 0.0_f64;
            let mut embedded_last = vec![];
            let h = TF / nstep as f64;
            for i in 0..nstep {
                let (hi, lo, r) = ws.step(&rec, &m.imex, &y, i as f64 * h, h, &mut work)?;
                residual = residual.max(r);
                defect = defect.max(rel(&lo, &hi)?);
                y = hi;
                embedded_last = lo;
                work.accepted_steps += 1;
                if (i + 1) % (nstep / 10) == 0 {
                    obs.push(y.clone())
                }
            }
            (
                obs,
                json!(work),
                nstep,
                0,
                json!({"max_scaled_true_residual":residual,"max_relative_embedded_defect":defect,"embedded_last":embedded_last,"dense":null,"shift_solves_per_step":10}),
                "nodal",
            )
        }
        "ark43" => {
            let mut lin = linear(&m.lp)?;
            let mut ws = ImexRosenbrockWorkspace::new(n)?;
            let r = ws.integrate_fixed_steps_observed(
                &m.imex,
                &mut lin,
                (0., TF),
                &m.y0,
                nstep,
                &OutputSchedule::new(ts.clone())?,
                &ImexRosenbrockConfig::default(),
            )?;
            if !r.observed.success {
                return Err(r.observed.message.into());
            }
            (
                r.observed.y,
                json!(r.observed.counters),
                r.accepted_steps,
                r.rejected_steps,
                json!({"dense":"native cubic available; not scored","defect_sweeps":r.defect_sweeps_applied}),
                "scheduled",
            )
        }
        "ark548" => {
            let mut lin = linear(&m.lp)?;
            let mut ws = peers::ArkPeerWorkspace::<8>::new(n)?;
            let mut out = vec![0.; ts.len() * n];
            let r = ws.integrate_fixed_steps_into(
                &peers::ARK5_4_8L2SA_TABLEAU,
                &m.imex,
                &mut lin,
                (0., TF),
                &m.y0,
                nstep,
                &ts,
                &mut out,
            )?;
            if !r.success {
                return Err(r.message.into_owned().into());
            }
            (
                out.chunks_exact(n).map(|v| v.to_vec()).collect(),
                json!(r.counters),
                r.accepted_steps,
                r.rejected_steps,
                json!({"dense":"peer Hermite available; not scored"}),
                "scheduled",
            )
        }
        "rodas" => {
            if kind.ends_with("fixed_z") {
                return Err("adaptive parameter does not identify fixed-z IVP".into());
            }
            let mut cache = PreparedSparseCache::new(&m.pat, SparseLuPath::FlopThreshold)?;
            let opts = Options {
                rtol: param,
                atol: Atol::Scalar(param * 0.01),
                h0: 1e-5,
                max_steps: 200000,
                dense_output: true,
                ..Options::default()
            };
            let s = cache.solve(&m.full, (0., TF), &m.y0, &opts)?;
            if !s.is_success() {
                return Err(s.stats.driver_message.into());
            }
            let rows = ts
                .iter()
                .map(|&t| s.at(t).ok_or("missing dense observation"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            (
                rows,
                json!(s.stats.counters),
                s.stats.accepted_steps,
                s.stats.rejected_steps,
                json!({"dense":"native interpolation at common observations","route":s.stats.route}),
                "dense_observed",
            )
        }
        _ => return Err("unknown arm".into()),
    };
    let elapsed = start.elapsed().as_secs_f64();
    let (error, endpoint) = summary(&states, &m)?;
    Ok(
        json!({"case":kind,"arm":arm,"parameter":param,"n":n,"error":error,"endpoint":endpoint,"reference_proxy":m.proxy,"wall_seconds":elapsed,"accepted":accepted,"rejected":rejected,"work":work,"observations":states,"extra":extra,"mode":mode,"status":"success"}),
    )
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 4 {
        return Err("usage: rdi_t2 CASE ARM PARAM".into());
    }
    let param = a[3].parse::<f64>()?;
    let start = Instant::now();
    let result = match run(&a[1], &a[2], param) {
        Ok(r) => r,
        Err(e) => {
            json!({"case":a[1],"arm":a[2],"parameter":param,"status":"typed_failure","error_message":e.to_string(),"wall_seconds":start.elapsed().as_secs_f64()})
        }
    };
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equilibrium_and_counts() {
        let m = synthetic("constant_fixed_z", 10).unwrap();
        let mut w = BranchWork::new(&m.lp).unwrap();
        let r = recipes().unwrap();
        let mut c = WorkCounters::default();
        let (hi, lo, _) = w.step(&r[0], &m.imex, &m.y0, 0., 0.05, &mut c).unwrap();
        assert!((hi[0] - 1. + 0.014358641896723909).abs() < 1e-12);
        assert_eq!(c.linear_solves, 10);
        let mut c = WorkCounters::default();
        let (hi, lo1, _) = w.step(&r[1], &m.imex, &m.y0, 0., 0.05, &mut c).unwrap();
        assert!(
            (hi[0] - 1.).abs() < 1e-12 && (lo1[0] - 1.).abs() < 1e-12 && (lo[0] - 1.).abs() > 1e-3
        );
        assert_eq!(c.linear_solves, 10);
    }
    #[test]
    fn wrong_coefficients() {
        let mut r: Vec<Value> = serde_json::from_str(RECIPES).unwrap();
        r[1]["color_stages"][1]["a"]["0"] = json!("1/2");
        assert!(parse_recipe(&r[1]).is_err());
    }
    #[test]
    fn zero_rhs_and_rejection_atomicity() {
        let lp = linpart(1, |_, _| 0.).unwrap();
        let p = ImexSplitProblem::new(
            "zero",
            1,
            true,
            Arc::new(|_, _, out| {
                out.fill(0.);
                Ok(())
            }),
        )
        .unwrap();
        let mut ws = BranchWork::new(&lp).unwrap();
        let r = recipes().unwrap();
        let mut w = WorkCounters::default();
        let y = [3.];
        let (hi, lo, _) = ws.step(&r[0], &p, &y, 0., 0.1, &mut w).unwrap();
        assert_eq!(hi, y);
        assert_eq!(lo, y);
        let pole = linpart(1, |_, _| 10.).unwrap();
        let mut ws = BranchWork::new(&pole).unwrap();
        assert!(ws.step(&r[0], &p, &y, 0., 0.1, &mut w).is_err());
        assert_eq!(y, [3.]);
        assert!(ws.step(&r[0], &p, &y, 0., 0., &mut w).is_err());
    }
}
