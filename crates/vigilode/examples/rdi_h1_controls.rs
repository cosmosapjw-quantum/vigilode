//! H1 control traces call the three shipped step implementations on the same IVPs.
use std::cell::RefCell;
use std::hint::black_box;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rodas5p_core::frg_imex_algebra::ARK4_3_6L2SA_TABLEAU;
use rodas5p_core::{
    CoreResult, InitialGuess, LinearMethod, LinearSolverConfig, SparseLuPath, WorkCounters,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, Dopri5Config, Dopri5Workspace, FastDenseSegments, ImexRosenbrockConfig,
    ImexRosenbrockWorkspace, ImexSplitProblem, OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace,
    SparseDirectImexLinear, SparseLinearPart, integrate_dopri5_dense_observed,
};
use serde_json::{Value, json};

type Pair = [f64; 2];
type Matrix = [Pair; 2];
const H: f64 = 0.125;
const Y0: Pair = [1.0, 2.0];
const E: Matrix = [[-2.0, 1.0], [0.0, -3.0]];
const G: Matrix = [[0.0, -1.0], [2.0, 0.0]];
const ZERO: Matrix = [[0.0; 2]; 2];
const CASES: [&str; 5] = ["noncommuting", "nonlinear", "zero_f", "zero_g", "scalar"];
type Trace = Arc<Mutex<Vec<Pair>>>;

fn matvec(a: &Matrix, x: &[f64]) -> Pair {
    [
        a[0][0] * x[0] + a[0][1] * x[1],
        a[1][0] * x[0] + a[1][1] * x[1],
    ]
}
fn scale(a: Pair, v: f64) -> Pair {
    [a[0] * v, a[1] * v]
}
fn sub(a: Pair, b: Pair) -> Pair {
    [a[0] - b[0], a[1] - b[1]]
}

#[derive(Clone, Copy)]
struct Model {
    e: Matrix,
    g: Matrix,
    nonlinear: bool,
}
impl Model {
    fn from_name(name: &str) -> Self {
        let (e, g) = match name {
            "noncommuting" | "nonlinear" => (E, G),
            "zero_f" => (ZERO, G),
            "zero_g" => (E, ZERO),
            "scalar" => ([[-2., 0.], [0., -2.]], [[-3., 0.], [0., -3.]]),
            _ => unreachable!(),
        };
        Self {
            e,
            g,
            nonlinear: name == "nonlinear",
        }
    }
    fn f(&self, x: &[f64]) -> Pair {
        let mut v = matvec(&self.e, x);
        if self.nonlinear {
            v[0] += x[0] * x[1] / 8.0;
            v[1] -= x[0] * x[0] / 16.0;
        }
        v
    }
    fn full(&self, x: &[f64]) -> Pair {
        let f = self.f(x);
        let g = matvec(&self.g, x);
        [f[0] + g[0], f[1] + g[1]]
    }
    fn jvp(&self, x: &[f64], v: &[f64]) -> Pair {
        let e = matvec(&self.e, v);
        let g = matvec(&self.g, v);
        let mut p = [e[0] + g[0], e[1] + g[1]];
        if self.nonlinear {
            p[0] += (x[1] * v[0] + x[0] * v[1]) / 8.0;
            p[1] -= x[0] * v[0] / 8.0;
        }
        p
    }
}

fn callback_record(trace: &Option<Trace>, x: &[f64]) {
    if let Some(log) = trace {
        log.lock().unwrap().push([x[0], x[1]]);
    }
}
fn ros(model: Model, trace: Option<Trace>) -> CoreResult<(OdeProblem, Rodas5pMfFastWorkspace)> {
    let problem = OdeProblem::new(
        "H1",
        2,
        Arc::new(move |_, x, out| {
            callback_record(&trace, x);
            out.copy_from_slice(&model.full(x));
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, x, v, out| {
            out.copy_from_slice(&model.jvp(x, v));
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;
    let config = LinearSolverConfig {
        method: LinearMethod::Gmres,
        restart: 2,
        maxiter: 8,
        x0_strategy: InitialGuess::Zero,
        rtol: 1.0e-14,
        atol: 1.0e-16,
        ..Default::default()
    };
    let ws = Rodas5pMfFastWorkspace::new(&problem, &config)?;
    Ok((problem, ws))
}
fn ark(
    model: Model,
    trace: Option<Trace>,
) -> CoreResult<(
    ImexSplitProblem,
    SparseDirectImexLinear,
    ImexRosenbrockWorkspace,
)> {
    let problem = ImexSplitProblem::new(
        "H1",
        2,
        true,
        Arc::new(move |_, x, out| {
            callback_record(&trace, x);
            out.copy_from_slice(&model.f(x));
            Ok(())
        }),
    )?;
    let g = model.g;
    let linear = SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![g[0][0], g[1][0], g[0][1], g[1][1]],
    )?;
    Ok((
        problem,
        SparseDirectImexLinear::new(&linear, SparseLuPath::default())?,
        ImexRosenbrockWorkspace::new(2)?,
    ))
}
fn work(c: WorkCounters) -> Value {
    json!({"rhs_calls":c.rhs_calls,"jvp_calls":c.jvp_calls,"linear_solves":c.linear_solves,"direct_factorizations":c.direct_factorizations,"direct_solve_calls":c.direct_solve_calls})
}

fn trace_case(name: &str) -> CoreResult<Vec<Value>> {
    let model = Model::from_name(name);
    let mut rows = vec![];
    let trace = RefCell::new(Vec::new());
    let mut dop = Dopri5Workspace::new(2)?;
    let (mut main, mut err, mut counters) = ([0.; 2], [0.; 2], WorkCounters::default());
    dop.step_into(
        &|_, x, out| {
            trace.borrow_mut().push([x[0], x[1]]);
            out.copy_from_slice(&model.full(x));
            Ok(())
        },
        0.,
        &Y0,
        H,
        &mut main,
        &mut err,
        &mut counters,
    )?;
    let states = trace.into_inner();
    assert_eq!(states.len(), 7);
    let k: Vec<_> = states.iter().map(|x| scale(model.full(x), H)).collect();
    let dense = integrate_dopri5_dense_observed(
        &|_, x, out| {
            out.copy_from_slice(&model.full(x));
            Ok(())
        },
        (0., H),
        &Y0,
        &Dopri5Config {
            adaptive: AdaptiveStepConfig {
                initial_step: H,
                max_step: H,
                atol: 1.,
                rtol: 1.,
                max_attempts: 1,
                ..Default::default()
            },
            ..Default::default()
        },
        &OutputSchedule::new(vec![0., H / 2., H])?,
    )?;
    assert!(dense.observed.success && dense.accepted_steps == 1 && dense.attempts == 1);
    assert_eq!(dense.final_state.as_slice(), main.as_slice());
    rows.push(
        json!({"method":"DOPRI5","fixture":name,"main":main,"error":err,"embedded":sub(main,err),
        "dense_half":dense.observed.y[1],"stages":k,"stage_states":states,"work":work(counters)}),
    );

    let trace = Trace::default();
    let (problem, mut ws) = ros(model, Some(trace.clone()))?;
    let mut counters = WorkCounters::default();
    let wrms = ws.attempt(&problem, 0., &Y0, H, true, None, 1., 1., &mut counters)?;
    let raw = (0..8)
        .map(|i| Pair::try_from(ws.stage(i)).unwrap())
        .collect::<Vec<_>>();
    let states = trace.lock().unwrap().clone();
    assert_eq!(states.len(), 8);
    let main = Pair::try_from(ws.y_new()).unwrap();
    let err = raw[7];
    let mut dense = FastDenseSegments::new(0., &Y0, 1)?;
    dense.push_step(H, &main, &raw.concat())?;
    let mut half = [0.; 2];
    dense.evaluate_into(H / 2., &mut half)?;
    rows.push(
        json!({"method":"RODAS5P","fixture":name,"main":main,"error":err,"embedded":sub(main,err),
        "dense_half":half,"stages_u":raw,"stage_states":states,"wrms":wrms,"work":work(counters)}),
    );

    let trace = Trace::default();
    let (problem, mut linear, mut ws) = ark(model, Some(trace.clone()))?;
    let mut counters = WorkCounters::default();
    let wrms = ws.attempt(
        &problem,
        &mut linear,
        0.,
        &Y0,
        H,
        1.,
        1.,
        &ImexRosenbrockConfig::default(),
        &mut counters,
    )?;
    let states = trace.lock().unwrap().clone();
    assert_eq!(states.len(), 6);
    let ke: Vec<_> = states.iter().map(|x| scale(model.f(x), H)).collect();
    let ki: Vec<_> = states
        .iter()
        .map(|x| scale(matvec(&model.g, x), H))
        .collect();
    let main = Pair::try_from(ws.y_new()).unwrap();
    let mut err = [0.; 2];
    let tab = &ARK4_3_6L2SA_TABLEAU;
    for i in 0..6 {
        for j in 0..2 {
            err[j] += (tab.b[i] - tab.b_hat[i]) * (ke[i][j] + ki[i][j]);
        }
    }
    let reconstructed_wrms = (err
        .iter()
        .enumerate()
        .map(|(i, x)| (x / (1. + Y0[i].abs().max(main[i].abs()))).powi(2))
        .sum::<f64>()
        / 2.)
        .sqrt();
    assert!((reconstructed_wrms - wrms).abs() < 1e-14);
    let mut half = [0.; 2];
    ws.eval_dense_into(&Y0, 0.5, H, &mut half)?;
    rows.push(json!({"method":"ARK43","fixture":name,"main":main,"error":err,"embedded":sub(main,err),"dense_half":half,
        "stages_e":ke,"stages_i":ki,"stage_states":states,"wrms":wrms,"reconstructed_wrms":reconstructed_wrms,"work":work(counters)}));
    Ok(rows)
}

fn time(step: &mut impl FnMut() -> CoreResult<Pair>) -> CoreResult<Vec<f64>> {
    for _ in 0..32 {
        black_box(step()?);
    }
    let mut times = vec![];
    for _ in 0..7 {
        let t = Instant::now();
        for _ in 0..1000 {
            black_box(step()?);
        }
        times.push(t.elapsed().as_secs_f64() * 1e6);
    }
    Ok(times)
}

fn timing() -> CoreResult<Value> {
    let model = Model::from_name("noncommuting");
    let mut dop = Dopri5Workspace::new(2)?;
    let mut counters = WorkCounters::default();
    let dt = time(&mut || {
        let (mut y, mut err) = ([0.; 2], [0.; 2]);
        dop.step_into(
            &|_, x, out| {
                out.copy_from_slice(&model.full(x));
                Ok(())
            },
            0.,
            black_box(&Y0),
            black_box(H),
            &mut y,
            &mut err,
            &mut counters,
        )?;
        black_box(err);
        Ok(y)
    })?;
    let (problem, mut ws) = ros(model, None)?;
    let rt = time(&mut || {
        black_box(ws.attempt(
            &problem,
            0.,
            black_box(&Y0),
            black_box(H),
            true,
            None,
            1.,
            1.,
            &mut counters,
        )?);
        Ok(ws.y_new().try_into().unwrap())
    })?;
    let (problem, mut linear, mut ws) = ark(model, None)?;
    let at = time(&mut || {
        black_box(ws.attempt(
            &problem,
            &mut linear,
            0.,
            black_box(&Y0),
            black_box(H),
            1.,
            1.,
            &ImexRosenbrockConfig::default(),
            &mut counters,
        )?);
        Ok(ws.y_new().try_into().unwrap())
    })?;
    Ok(
        json!({"fixture":"noncommuting","repetitions":7,"steps_per_rep":1000,"warmup_steps":32,
        "scope":"Warm workspaces, same fixed initial value each call. Step, counters and error control only; dense and trace extraction excluded. RODAS refreshes its Jacobian each call; ARK reuses its LU.",
        "ns_per_step":{"DOPRI5":dt,"RODAS5P":rt,"ARK43":at}}),
    )
}

fn main() -> CoreResult<()> {
    let value = if std::env::args().nth(1).as_deref() == Some("--timing") {
        timing()?
    } else {
        let mut rows = vec![];
        for name in CASES {
            rows.extend(trace_case(name)?);
        }
        json!({"h":H,"t":0.0,"y0":Y0,"rows":rows,
            "stage_provenance":"DOPRI full RHS at native callback states times h; RODAS workspace U and callback states; ARK partition increments independently reconstructed at six native N callback states. ARK reports native WRMS and reconstructed vector.",
            "dense_provenance":"DOPRI one accepted step via integrate_dopri5_dense_observed; RODAS FastDenseSegments from native U; ARK eval_dense_into on native trial."})
    };
    println!("{}", serde_json::to_string_pretty(&value).unwrap());
    Ok(())
}
