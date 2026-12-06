//! H2 native mixed additive graph vs pinned existing solver controls.
#[path = "imex_adversarial_bench/cases.rs"]
mod cases;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreResult, WorkCounters, safe_l2};
use rodas5p_integrators::imex_rosenbrock::ImexShiftReuseMode;
use rodas5p_integrators::rdi_mixed::{MixedReadout, MixedWorkspace};
use rodas5p_integrators::{
    AdaptiveStepConfig, Dopri5Config, FrgCompositeConfig, FrgCompositeWorkspace,
    ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear,
    MatrixFreeKrylovImexLinear, OdeProblem, OutputSchedule, SparseDirectImexLinear,
    SparseLinearPart, integrate_dopri5_observed,
};
use rodas5p_krylov::GmresConfig;
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};
use vigilode::{
    Atol, CallbackError, Jacobian, Options, Problem, coloring::SparsityPattern,
    routing_a2::PreparedSparseCache,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const H0: &str = include_str!("../../../research/vigilode_rdi/H0/REFERENCES.json");
const REFS: &str = include_str!("../../../research/vigilode_rdi/H2/REFERENCES.json");
const A: [[f64; 2]; 2] = [[-1., 0.4], [0.7, -2.]];
const Q: [f64; 2] = [0.1, -0.08];
const OFF: [f64; 12] = [
    0., 0.037, 0.119, 0.207, 0.331, 0.419, 0.557, 0.683, 0.771, 0.863, 0.947, 1.,
];
fn g(t: f64) -> [f64; 2] {
    [1. + 0.2 * (3. * t).sin(), 0.7 + 0.1 * (2. * t).cos()]
}
fn gp(t: f64) -> [f64; 2] {
    [0.6 * (3. * t).cos(), -0.2 * (2. * t).sin()]
}
fn gpp(t: f64) -> [f64; 2] {
    [-1.8 * (3. * t).sin(), -0.4 * (2. * t).cos()]
}
fn mv(m: [[f64; 2]; 2], x: &[f64]) -> [f64; 2] {
    [
        m[0][0] * x[0] + m[0][1] * x[1],
        m[1][0] * x[0] + m[1][1] * x[1],
    ]
}
fn make_lp(m: [[f64; 2]; 2]) -> CoreResult<SparseLinearPart> {
    SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![m[0][0], m[1][0], m[0][1], m[1][1]],
    )
}
fn lp_apply(lp: &SparseLinearPart, x: &[f64], o: &mut [f64]) {
    o.fill(0.);
    for (j, &xj) in x.iter().enumerate() {
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            o[lp.row_idx[k]] += lp.values[k] * xj;
        }
    }
}
fn direct(lp: &SparseLinearPart) -> R<SparseDirectImexLinear> {
    Ok(SparseDirectImexLinear::new(
        lp,
        SparseLuPath::FlopThreshold,
    )?)
}
fn krylov(lp: &SparseLinearPart) -> R<MatrixFreeKrylovImexLinear> {
    let l = lp.clone();
    Ok(MatrixFreeKrylovImexLinear::new(
        lp.nrows,
        true,
        Arc::new(move |_, x, o| {
            lp_apply(&l, x, o);
            Ok(())
        }),
        GmresConfig {
            restart: 40,
            max_arnoldi: 400,
            rtol: 1e-8,
            atol: 1e-12,
        },
    )?
    .with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)?)
}
fn rel(a: &[f64], b: &[f64]) -> f64 {
    safe_l2(&a.iter().zip(b).map(|(a, b)| a - b).collect::<Vec<_>>()) / safe_l2(b).max(1e-30)
}
struct Model {
    n: usize,
    tf: f64,
    y: Vec<f64>,
    lp: SparseLinearPart,
    imex: ImexSplitProblem,
    full: OdeProblem,
    public: Problem,
    rhs: cases::ImexRhsFn,
    pat: SparsityPattern,
    refs: Vec<Vec<f64>>,
    proxy: f64,
}
fn make_model(name: &str, exact_ic: bool) -> R<Model> {
    if name.starts_with("IMEX-") {
        if exact_ic {
            return Err("historical exact IC unavailable".into());
        }
        let c = cases::build_all_cases()
            .into_iter()
            .find(|x| x.id == name)
            .ok_or("missing historic case")?;
        let guard = cases::WallCapGuard::new(105.);
        let imex = c.build_imex_problem(&guard);
        let public = c.build_vigilode_problem(&guard);
        let (cp, ri, va) = c.csc_slices();
        let lp = SparseLinearPart::new(
            c.n,
            c.n,
            cp.iter().map(|x| *x as usize).collect(),
            ri.iter().map(|x| *x as usize).collect(),
            va.to_vec(),
        )?;
        let f = c.full_rhs_fn.clone();
        let j = c.full_jvp_fn.clone();
        let g1 = guard.clone();
        let g2 = guard.clone();
        let rhs: cases::ImexRhsFn = Arc::new(move |t, y, o| {
            g1.check_core()?;
            f(t, y, o)
        });
        let jvp: cases::ImexJvpFn = Arc::new(move |t, y, v, o| {
            g2.check_core()?;
            j(t, y, v, o)
        });
        let ft: Option<cases::ImexRhsFn> = c.full_df_dt_fn.clone().map(|f| {
            let g3 = guard.clone();
            Arc::new(move |t: f64, y: &[f64], o: &mut [f64]| {
                g3.check_core()?;
                f(t, y, o)
            }) as cases::ImexRhsFn
        });
        let full = OdeProblem::new(
            name,
            c.n,
            rhs.clone(),
            None,
            None,
            Some(jvp),
            ft,
            c.autonomous,
            None,
            None,
        )?;
        let refj: Value = serde_json::from_str(H0)?;
        let r = &refj["cases"][name];
        let refs: Vec<Vec<f64>> = serde_json::from_value(r["reference"].clone())?;
        if refs.len() != 11 || rel(&refs[0], &c.y0) > 2e-15 {
            return Err("historic reference mismatch".into());
        }
        return Ok(Model {
            n: c.n,
            tf: c.tf,
            y: c.y0,
            lp,
            imex,
            full,
            public,
            rhs,
            pat: c.pattern,
            refs,
            proxy: r["proxy"].as_f64().ok_or("missing proxy")?,
        });
    }
    let l = match name {
        "NC2" => [[-5., 1.], [0., -3.]],
        "NL2" => [[-4., 1.], [0.4, -6.]],
        "PR2" => [[-400., 20.], [0., -1600.]],
        _ => return Err("unknown synthetic".into()),
    };
    let nc = name == "NC2";
    let lp = make_lp(l)?;
    let rhs_n: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        if nc {
            o.copy_from_slice(&mv(A, y));
            return Ok(());
        }
        let gt = g(t);
        let gd = gp(t);
        let lg = mv(l, &gt);
        let e = [y[0] - gt[0], y[1] - gt[1]];
        let ae = mv(A, &e);
        for i in 0..2 {
            o[i] = gd[i] - lg[i] + ae[i] + Q[i] * e[i] * e[i];
        }
        Ok(())
    });
    let jn: cases::ImexJvpFn = Arc::new(move |t, y, v, o| {
        let av = mv(A, v);
        let gt = g(t);
        for i in 0..2 {
            o[i] = av[i]
                + if nc {
                    0.
                } else {
                    2. * Q[i] * (y[i] - gt[i]) * v[i]
                };
        }
        Ok(())
    });
    let rn = rhs_n.clone();
    let jnn = jn.clone();
    let rhs: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        rn(t, y, o)?;
        let ly = mv(l, y);
        for i in 0..2 {
            o[i] += ly[i]
        }
        Ok(())
    });
    let jvp: cases::ImexJvpFn = Arc::new(move |t, y, v, o| {
        jnn(t, y, v, o)?;
        let lv = mv(l, v);
        for i in 0..2 {
            o[i] += lv[i]
        }
        Ok(())
    });
    let ft: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        if nc {
            o.fill(0.);
            return Ok(());
        }
        let gt = g(t);
        let gd = gp(t);
        let gdd = gpp(t);
        let lg = mv(l, &gd);
        let ag = mv(A, &gd);
        for i in 0..2 {
            o[i] = gdd[i] - lg[i] - ag[i] - 2. * Q[i] * (y[i] - gt[i]) * gd[i]
        }
        Ok(())
    });
    let imex = ImexSplitProblem::new(name, 2, nc, rhs_n)?.with_nonlinear_jvp(jn);
    let full = OdeProblem::new(
        name,
        2,
        rhs.clone(),
        None,
        None,
        Some(jvp.clone()),
        Some(ft.clone()),
        nc,
        None,
        None,
    )?;
    let pat = SparsityPattern::from_rows(2, &[vec![0, 1], vec![0, 1]])?;
    let f = rhs.clone();
    let j = jvp.clone();
    let mut public = Problem::new(2, move |t, y, o| {
        f(t, y, o).map_err(|e| CallbackError::Fatal(e.to_string()))
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), move |t, y, v, o| {
        j(t, y, v, o).map_err(|e| CallbackError::Fatal(e.to_string()))
    }));
    if nc {
        public = public.autonomous()
    } else {
        public = public.time_derivative(move |t, y, o| {
            ft(t, y, o).map_err(|e| CallbackError::Fatal(e.to_string()))
        })
    }
    let rr: Value = serde_json::from_str(REFS)?;
    let r = &rr["cases"][name];
    let y = if exact_ic && !nc {
        g(0.).to_vec()
    } else {
        serde_json::from_value(r["initial"].clone())?
    };
    Ok(Model {
        n: 2,
        tf: 0.5,
        y,
        lp,
        imex,
        full,
        public,
        rhs,
        pat,
        refs: serde_json::from_value(r["reference"].clone())?,
        proxy: r["proxy"].as_f64().ok_or("no proxy")?,
    })
}
fn mode(a: &str) -> R<MixedReadout> {
    match a {
        "rich" => Ok(MixedReadout::Richardson5),
        "fine" => Ok(MixedReadout::Fine4),
        _ => Err("invalid mixed arm".into()),
    }
}
fn make_cfg(rtol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        atol: 0.01 * rtol,
        rtol,
        initial_step: 1e-4,
        max_attempts: 10000,
        ..Default::default()
    }
}
fn peak() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmHWM:"))
                .and_then(|v| v.split_whitespace().next())
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}
fn adaptive(name: &str, arm: &str, rtol: f64) -> R<Value> {
    let start = Instant::now();
    let m = make_model(name, false)?;
    let n = m.n;
    let cfg = make_cfg(rtol);
    let ts: Vec<f64> = (0..=10).map(|k| m.tf * k as f64 / 10.).collect();
    let schedule = OutputSchedule::new(ts.clone())?;
    let (states, counters, extra, status, message, attempts, accepted, rejected) = match arm {
        "rich" | "fine" => {
            let mut l = direct(&m.lp)?;
            let mut ws = MixedWorkspace::new(n, mode(arm)?)?;
            let o = ws.integrate(&m.imex, &mut l, (0., m.tf), &m.y, &cfg, &ts, None)?;
            let status = if o.success { "success" } else { "incomplete" };
            let extra = json!({"graph":o.graph,"final_time":o.final_time,"final_state":o.final_state,"depth":10,"shifted_solves_per_graph":15});
            (
                o.states, o.counters, extra, status, o.message, o.attempts, o.accepted, o.rejected,
            )
        }
        "ark43" | "k1" => {
            let mut l: Box<dyn ImexStiffLinear> = if arm == "k1" {
                Box::new(krylov(&m.lp)?)
            } else {
                Box::new(direct(&m.lp)?)
            };
            let mut ws = ImexRosenbrockWorkspace::new(n)?;
            let sched = OutputSchedule::new(vec![0., m.tf])?;
            let (o, d) = ws.integrate_dense_observed(
                &m.imex,
                l.as_mut(),
                (0., m.tf),
                &m.y,
                &cfg,
                &sched,
                &ImexRosenbrockConfig::default(),
            )?;
            let mut states = vec![];
            let status = if o.observed.success {
                for t in &ts {
                    let mut y = vec![0.; n];
                    d.evaluate_into(*t, &mut y)?;
                    states.push(y);
                }
                "success"
            } else {
                "incomplete"
            };
            (
                states,
                o.observed.counters,
                json!({}),
                status,
                o.observed.message,
                o.attempts,
                o.accepted_steps,
                o.rejected_steps,
            )
        }
        "ark548" => {
            let mut l = direct(&m.lp)?;
            let mut ws = peers::ArkPeerWorkspace::<8>::new(n)?;
            let mut out = vec![0.; ts.len() * n];
            let o = ws.integrate_adaptive_into(
                &peers::ARK5_4_8L2SA_TABLEAU,
                &m.imex,
                &mut l,
                (0., m.tf),
                &m.y,
                &cfg,
                &ts,
                &mut out,
            )?;
            let (status, states) = if o.success {
                ("success", out.chunks_exact(n).map(|x| x.to_vec()).collect())
            } else {
                ("incomplete", vec![])
            };
            (
                states,
                o.counters,
                json!({}),
                status,
                o.message.into_owned(),
                o.attempts,
                o.accepted_steps,
                o.rejected_steps,
            )
        }
        "rodas" => {
            let mut cache = PreparedSparseCache::new(&m.pat, SparseLuPath::FlopThreshold)?;
            let opts = Options {
                rtol,
                atol: Atol::Scalar(cfg.atol),
                h0: cfg.initial_step,
                max_steps: cfg.max_attempts,
                dense_output: true,
                ..Default::default()
            };
            let o = cache.solve(&m.public, (0., m.tf), &m.y, &opts)?;
            let counters: WorkCounters = o.stats.counters.into();
            let accepted = o.stats.accepted_steps;
            let rejected = o.stats.rejected_steps;
            let attempts = accepted + rejected;
            let message = o.stats.driver_message.clone();
            let mut states = vec![];
            let status = if o.is_success() {
                for t in &ts {
                    states.push(o.at(*t).ok_or("RODAS missing output")?)
                }
                "success"
            } else {
                "incomplete"
            };
            (
                states,
                counters,
                json!({}),
                status,
                message,
                attempts,
                accepted,
                rejected,
            )
        }
        "composite" => {
            let mut ws = FrgCompositeWorkspace::new(&m.full, &FrgCompositeConfig::default(), None)?;
            let o = ws.integrate_observed(&m.full, (0., m.tf), &m.y, &cfg, &schedule)?;
            let counters = o.observed.counters;
            let accepted = counters.accepted_steps as usize;
            let rejected = counters.rejected_steps as usize;
            let attempts = accepted + rejected;
            let (status, states) = if o.observed.success {
                ("success", o.observed.y)
            } else {
                ("incomplete", vec![])
            };
            let extra = json!({"diagnostics":o.diagnostics,"current_w":o.current_w_stats});
            (
                states,
                counters,
                extra,
                status,
                o.observed.message,
                attempts,
                accepted,
                rejected,
            )
        }
        "dopri5" => {
            let o = integrate_dopri5_observed(
                &*m.rhs,
                (0., m.tf),
                &m.y,
                &Dopri5Config {
                    adaptive: cfg,
                    ..Default::default()
                },
                &schedule,
            )?;
            let (status, states) = if o.observed.success {
                ("success", o.observed.y)
            } else {
                ("incomplete", vec![])
            };
            let extra = json!({"fsal_reuses":o.fsal_reuses});
            (
                states,
                o.observed.counters,
                extra,
                status,
                o.observed.message,
                o.attempts,
                o.accepted_steps,
                o.rejected_steps,
            )
        }
        _ => return Err("unknown arm".into()),
    };
    let seconds = start.elapsed().as_secs_f64();
    let mut r = json!({"mode":"adaptive","case":name,"arm":arm,"rtol":rtol,"n":n,"status":status,"message":message,"attempts":attempts,"accepted":accepted,"rejected":rejected,"work":counters,"extra":extra,"reference_proxy":m.proxy,"wall_seconds":seconds});
    if status == "success" {
        if states.len() != ts.len()
            || states
                .iter()
                .any(|v| v.len() != n || v.iter().any(|x| !x.is_finite()))
        {
            return Err("false success/missing outputs".into());
        }
        let es: Vec<_> = states.iter().zip(&m.refs).map(|(a, b)| rel(a, b)).collect();
        r["error"] = json!(es.iter().copied().fold(0., f64::max));
        r["endpoint"] = json!(es[es.len() - 1]);
        r["times"] = json!(ts);
        r["observations"] = json!(states);
    } else if arm == "rich" || arm == "fine" {
        r["committed_prefix"] = json!(states)
    }
    r["peak_rss_kib"] = json!(peak());
    Ok(r)
}
fn fixed(name: &str, arm: &str, steps: usize) -> R<Value> {
    let st = Instant::now();
    let m = make_model(name, true)?;
    let cfg = make_cfg(1e-8);
    let mut l = direct(&m.lp)?;
    let mut ws = MixedWorkspace::new(m.n, mode(arm)?)?;
    let ts: Vec<f64> = OFF.iter().map(|q| m.tf * q).collect();
    let o = ws.integrate(&m.imex, &mut l, (0., m.tf), &m.y, &cfg, &ts, Some(steps))?;
    let h = m.tf / steps as f64;
    let loc = [0., 0.37 * h, h];
    let one = ws.integrate(&m.imex, &mut l, (0., h), &m.y, &cfg, &loc, Some(1))?;
    Ok(
        json!({"mode":"fixed","case":name,"arm":arm,"steps":steps,"h":h,"status":if o.success&&one.success{"success"}else{"incomplete"},"times":o.times,"observations":o.states,"local_times":one.times,"local_observations":one.states,"work":o.counters,"local_work":one.counters,"graph":o.graph,"local_graph":one.graph,"accepted":o.accepted,"rejected":o.rejected,"wall_seconds":st.elapsed().as_secs_f64()}),
    )
}
struct TraceLinear {
    inner: SparseDirectImexLinear,
    t: f64,
    s: f64,
    rows: Vec<Value>,
}
impl ImexStiffLinear for TraceLinear {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }
    fn apply_l(
        &mut self,
        t: f64,
        x: &[f64],
        o: &mut [f64],
        w: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner.apply_l(t, x, o, w)
    }
    fn prepare_shifted(&mut self, t: f64, s: f64, w: &mut WorkCounters) -> CoreResult<()> {
        self.t = t;
        self.s = s;
        self.inner.prepare_shifted(t, s, w)
    }
    fn solve_shifted_into(
        &mut self,
        b: &[f64],
        x: &mut [f64],
        tol: f64,
        w: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner.solve_shifted_into(b, x, tol, w)?;
        self.rows
            .push(json!({"t":self.t,"shift":self.s,"rhs":b,"solution":x,"tol":tol}));
        Ok(())
    }
}
fn diagnostic(name: &str) -> R<Value> {
    let m = make_model(name, false)?;
    let h = if name == "PR2" { 0.001 } else { 0.125 };
    let mut l = TraceLinear {
        inner: direct(&m.lp)?,
        t: 0.,
        s: 0.,
        rows: vec![],
    };
    let mut ws = MixedWorkspace::new(m.n, MixedReadout::Richardson5)?;
    let mut w = WorkCounters::default();
    let err = ws.attempt(&m.imex, &mut l, 0., &m.y, h, 1e-10, 1e-8, &mut w)?;
    let mut dense = vec![];
    for th in [0., 0.25, 0.5, 0.75, 1.] {
        let mut o = vec![0.; m.n];
        ws.dense_into(th, &mut o)?;
        dense.push(o)
    }
    Ok(
        json!({"case":name,"h":h,"y0":m.y,"coarse":ws.coarse()?,"fine":ws.fine()?,"rich":ws.candidate()?,"dense":dense,"wrms":err,"rows":l.rows,"work":w,"graph":ws.stats()}),
    )
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let result = match a.get(1).map(String::as_str) {
        Some("adaptive") if a.len() == 5 => adaptive(&a[2], &a[3], a[4].parse()?),
        Some("fixed") if a.len() == 5 => fixed(&a[2], &a[3], a[4].parse()?),
        Some("diagnostic") if a.len() == 3 => diagnostic(&a[2]),
        _ => {
            return Err(
                "usage: rdi_h2 adaptive CASE ARM RTOL | fixed CASE ARM STEPS | diagnostic CASE"
                    .into(),
            );
        }
    };
    match result {
        Ok(r) => println!("{}", serde_json::to_string(&r)?),
        Err(e) => {
            eprintln!("{e}");
            return Err(e);
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_start_count_and_exact_readouts() {
        let m = make_model("NC2", false).unwrap();
        let mut l = direct(&m.lp).unwrap();
        let mut ws = MixedWorkspace::new(2, MixedReadout::Richardson5).unwrap();
        let mut c = WorkCounters::default();
        let h = 0.125;
        ws.attempt(&m.imex, &mut l, 0., &m.y, h, 1e-10, 1e-8, &mut c)
            .unwrap();
        assert_eq!(c.rhs_calls, 17);
        assert_eq!(c.linear_solves, 15);
        assert_eq!(ws.stats().residual_checks, 15);
        assert_eq!(ws.stats().shared_start_reuses, 1);
        let exact: Value =
            serde_json::from_str(include_str!("../../../research/vigilode_rdi/H2/EXACT.json"))
                .unwrap();
        for (k, v) in [
            ("coarse", ws.coarse().unwrap()),
            ("fine", ws.fine().unwrap()),
            ("rich", ws.candidate().unwrap()),
        ] {
            let e: Vec<f64> = serde_json::from_value(exact[k].clone()).unwrap();
            assert!(rel(v, &e) < 1e-12);
        }
        let main = ws.candidate().unwrap().to_vec();
        let mut out = [0.; 2];
        ws.dense_into(0., &mut out).unwrap();
        assert_eq!(out, m.y.as_slice());
        ws.dense_into(1., &mut out).unwrap();
        assert_eq!(out, main.as_slice());
        let mut a = [0.; 2];
        let mut b = [0.; 2];
        ws.dense_into(0.5 - 1e-12, &mut a).unwrap();
        ws.dense_into(0.5 + 1e-12, &mut b).unwrap();
        assert!(rel(&a, &b) < 1e-10);
        ws.discard();
        assert!(ws.candidate().is_err());
        assert!(ws.dense_into(0.5, &mut out).is_err());
    }
    #[test]
    fn rejected_macro_keeps_prefix_and_recomputes_start() {
        let m = make_model("NC2", false).unwrap();
        let mut ws = MixedWorkspace::new(2, MixedReadout::Fine4).unwrap();
        let mut l = direct(&m.lp).unwrap();
        let cfg = AdaptiveStepConfig {
            atol: 1e-14,
            rtol: 1e-12,
            initial_step: 0.5,
            max_attempts: 1,
            ..Default::default()
        };
        let o = ws
            .integrate(
                &m.imex,
                &mut l,
                (0., 0.5),
                &m.y,
                &cfg,
                &[0., 0.25, 0.5],
                None,
            )
            .unwrap();
        assert!(!o.success);
        assert_eq!(o.accepted, 0);
        assert_eq!(o.rejected, 1);
        assert_eq!(o.states, vec![m.y.clone()]);
        assert_eq!(o.final_state, m.y);
        assert!(ws.candidate().is_err());
        let mut c = WorkCounters::default();
        ws.attempt(&m.imex, &mut l, 0., &m.y, 1e-3, 1e-10, 1e-8, &mut c)
            .unwrap();
        assert_eq!(c.rhs_calls, 17);
    }
    struct WrongL {
        inner: SparseDirectImexLinear,
        variable: bool,
        corrupt: bool,
    }
    impl ImexStiffLinear for WrongL {
        fn dimension(&self) -> usize {
            self.inner.dimension()
        }
        fn is_time_independent(&self) -> bool {
            !self.variable
        }
        fn apply_l(
            &mut self,
            t: f64,
            x: &[f64],
            o: &mut [f64],
            w: &mut WorkCounters,
        ) -> CoreResult<()> {
            self.inner.apply_l(t, x, o, w)
        }
        fn prepare_shifted(&mut self, t: f64, s: f64, w: &mut WorkCounters) -> CoreResult<()> {
            self.inner.prepare_shifted(t, s, w)
        }
        fn solve_shifted_into(
            &mut self,
            b: &[f64],
            x: &mut [f64],
            tol: f64,
            w: &mut WorkCounters,
        ) -> CoreResult<()> {
            self.inner.solve_shifted_into(b, x, tol, w)?;
            if self.corrupt {
                x[0] += 0.1;
            }
            Ok(())
        }
    }
    #[test]
    fn unsupported_or_bad_residual_cannot_commit() {
        let m = make_model("NL2", false).unwrap();
        let mut ws = MixedWorkspace::new(2, MixedReadout::Richardson5).unwrap();
        let mut l = WrongL {
            inner: direct(&m.lp).unwrap(),
            variable: true,
            corrupt: false,
        };
        let mut c = WorkCounters::default();
        assert!(
            ws.attempt(&m.imex, &mut l, 0., &m.y, 0.01, 1e-10, 1e-8, &mut c)
                .is_err()
        );
        assert_eq!(c.rhs_calls, 0);
        assert!(ws.candidate().is_err());
        l.variable = false;
        l.corrupt = true;
        assert!(
            ws.attempt(&m.imex, &mut l, 0., &m.y, 0.01, 1e-10, 1e-8, &mut c)
                .is_err()
        );
        assert_eq!(ws.stats().residual_refusals, 1);
        assert!(ws.candidate().is_err());
        l.corrupt = false;
        ws.attempt(&m.imex, &mut l, 0., &m.y, 0.01, 1e-10, 1e-8, &mut c)
            .unwrap();
        assert!(ws.candidate().is_ok());
    }
    #[test]
    fn explicit_caller_fallback_after_unsupported_and_fatal_prefix() {
        let m = make_model("NL2", false).unwrap();
        let mut l = WrongL {
            inner: direct(&m.lp).unwrap(),
            variable: true,
            corrupt: false,
        };
        let mut mixed = MixedWorkspace::new(2, MixedReadout::Fine4).unwrap();
        let mut work = WorkCounters::default();
        assert!(
            mixed
                .attempt(&m.imex, &mut l, 0., &m.y, 0.001, 1e-10, 1e-8, &mut work)
                .is_err()
        );
        assert_eq!(work.rhs_calls, 0);
        // Explicit caller choice, same model and accepted state, native time-dependent route.
        let mut native = ImexRosenbrockWorkspace::new(2).unwrap();
        let e = native
            .attempt(
                &m.imex,
                &mut l,
                0.,
                &m.y,
                0.001,
                1e-10,
                1e-8,
                &ImexRosenbrockConfig::default(),
                &mut work,
            )
            .unwrap();
        assert!(e.is_finite());
        assert_eq!(work.linear_solves, 5);
        assert!(native.y_new().iter().all(|v| v.is_finite()));
        let failing = ImexSplitProblem::new(
            "fatal",
            2,
            false,
            Arc::new(|t, _, o| {
                if t > 0. {
                    return Err(rodas5p_core::CoreError::FatalCallback(
                        "injected fatal".into(),
                    ));
                }
                o.fill(0.);
                Ok(())
            }),
        )
        .unwrap();
        let cfg = AdaptiveStepConfig {
            initial_step: 0.01,
            max_attempts: 20,
            ..Default::default()
        };
        l.variable = false;
        let out = mixed
            .integrate(
                &failing,
                &mut l,
                (0., 0.1),
                &m.y,
                &cfg,
                &[0., 0.05, 0.1],
                None,
            )
            .unwrap();
        assert!(!out.success);
        assert_eq!(out.attempts, 1);
        assert_eq!(out.accepted, 0);
        assert_eq!(out.final_state, m.y);
        assert_eq!(out.states, vec![m.y.clone()]);
        assert!(mixed.candidate().is_err());
    }
}
