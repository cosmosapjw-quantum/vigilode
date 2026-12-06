//! RDI H1 scoped native evaluator for frozen autonomous 2x2 fixtures.
//! Run without arguments for stage traces; separate flags emit the exact
//! compiled coefficient maps, mutation screen, and diagnostic timings.
#[path = "rdi_h1/algebra.rs"]
mod algebra;
#[path = "../../../tools/mathharness_vigilode/rdi_interval_screen.rs"]
mod rdi_interval_screen;

use algebra::{Graph, Problem, Result, StageKind, V, evaluate, fixtures, graphs, rows};
use rodas5p_core::rodas5p_coefficients;
use rodas5p_integrators::raw_stage_allowance;
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;

const Y0: V = [1., 2.];
const H: f64 = 0.125;

fn coefficient_payload(graphs: &[Graph]) -> Result<Value> {
    let rc = rodas5p_coefficients()?;
    let allowance = raw_stage_allowance(rc)?;
    let ar = &rodas5p_core::frg_imex_algebra::ARK4_3_6L2SA_TABLEAU;
    Ok(json!({
      "units":"K = state increment; dense stage-major theta polynomial starts at power 1",
      "graphs":graphs, "ark43_native":{"gamma":ar.gamma,"dense_d1":ar.dense_d1,"dense_d2":ar.dense_d2,"dense_d3":ar.dense_d3},
      "rodas5p_raw":{"snapshot_sha256":rodas5p_core::RODAS5P_COEFFICIENT_SNAPSHOT_SHA256,
        "gamma":rc.gamma,"A":rows(&rc.a),"C":rows(&rc.c_matrix),"c":rc.c,"b_code":rc.b_code,
        "H":rows(&rc.dense_h),"dense_D":rows(&rc.dense_d),"gamma_rows":rc.gamma_rows,
        "btilde_error":rc.btilde,"loader_alpha":rows(&rc.alpha),"loader_gamma":rows(&rc.gamma_matrix)},
      "raw_to_causal_roundoff":{"target_id":allowance.target_id,"coefficient_digest":allowance.coefficient_sha256,
        "d_gamma_max":allowance.d_gamma_max(),"d_alpha_max":allowance.d_alpha_max(),
        "d_main_max":allowance.d_output_max(),"d_error_max":allowance.d_embedded_max(),"d_dense_max":allowance.d_dense_max()}
    }))
}

fn row(g: &Graph, p: Problem, y0: V, h: f64) -> Result<Value> {
    let t = evaluate(g, p, y0, h, 0.5)?;
    let n = g.c.len();
    let (layers, solves, nsolve) = g.depths();
    let mut row = json!({"method":g.method,"fixture":p.fixture,"f":p.f,"g":p.g,"nonlinear":p.nonlinear,
        "y0":y0,"h":h,"stages":&t.k[..n],"stage_states":&t.states[..n],
        "main":t.main,"embedded":t.embedded,"error":t.error,"dense_half":t.dense,
        "max_true_shift_residual_linf":t.max_residual,
        "stages_count":n,"stage_depth":layers,"shift_depth":solves,"shift_solves":nsolve});
    if g.kind == StageKind::Rosenbrock {
        row["stages_u"] = json!(&t.u[..n]);
    }
    if g.kind == StageKind::AdditiveLinear {
        row["stages_e"] = json!(&t.e[..n]);
        row["stages_i"] = json!(&t.i[..n]);
    }
    Ok(row)
}

fn rejected<T>(r: Result<T>) -> Result<String> {
    match r {
        Ok(_) => Err("expected diagnostic rejection".into()),
        Err(e) => Ok(e.to_string()),
    }
}

fn checks(graphs: &[Graph], p: Problem) -> Result<Value> {
    let mut malformed = graphs[0].clone();
    malformed.b_hat.pop();
    let mut cycle = graphs[0].clone();
    cycle.a[0][1] = 1.;
    let mut nan = graphs[0].clone();
    nan.a[1][0] = f64::NAN;
    let mut forbidden = graphs[0].clone();
    forbidden.implicit[0][0] = 0.125;
    let mut pole = p;
    pole.g = [[32., 0.], [0., 32.]];
    let mut endpoint_max = 0.0_f64;
    for g in graphs {
        for model in fixtures() {
            let start = evaluate(g, model, Y0, H, 0.)?;
            let end = evaluate(g, model, Y0, H, 1.)?;
            for (k, &y0_k) in Y0.iter().enumerate() {
                endpoint_max = endpoint_max
                    .max((start.dense[k] - y0_k).abs())
                    .max((end.dense[k] - end.main[k]).abs());
            }
        }
    }
    if endpoint_max > 2e-12 {
        return Err("dense endpoint mismatch".into());
    }
    Ok(
        json!({"malformed":rejected(malformed.validate())?,"cycle":rejected(cycle.validate())?,
        "nonfinite_coefficient":rejected(nan.validate())?,"invalid_explicit":rejected(forbidden.validate())?,
        "unsupported_nonautonomous":rejected(evaluate(&graphs[1],Problem{autonomous:false,..p},Y0,H,0.5))?,
        "unsupported_mass":rejected(evaluate(&graphs[1],Problem{identity_mass:false,..p},Y0,H,0.5))?,
        "singular_ark_shift":rejected(evaluate(&graphs[2],pole,Y0,H,0.5))?,
        "zero_step":rejected(evaluate(&graphs[0],p,Y0,0.,0.5))?,
        "dense_endpoint_max_abs":endpoint_max}),
    )
}

fn timing(graphs: &[Graph], p: Problem) -> Result<Value> {
    const REPEATS: usize = 7;
    const CALLS: usize = 1000;
    fn median(mut values: Vec<f64>) -> f64 {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    }
    let mut records = Vec::new();
    for g in graphs {
        let batch = |validate: bool, count: usize| -> Result<f64> {
            let now = Instant::now();
            for _ in 0..count {
                let graph = black_box(g);
                if validate {
                    graph.validate()?;
                }
                black_box(evaluate(graph, black_box(p), black_box(Y0), H, 0.5)?);
            }
            Ok(now.elapsed().as_nanos() as f64 / count as f64)
        };
        batch(false, 32)?;
        batch(true, 32)?;
        let mut plain = Vec::new();
        let mut checked = Vec::new();
        for block in 0..REPEATS {
            let first = block % 2 == 0;
            if first {
                plain.push(batch(false, CALLS)?);
                checked.push(batch(true, CALLS)?);
            } else {
                checked.push(batch(true, CALLS)?);
                plain.push(batch(false, CALLS)?);
            }
        }
        let ratio = median(plain.iter().zip(&checked).map(|(a, b)| b / a).collect());
        let delta = median(plain.iter().zip(&checked).map(|(a, b)| b - a).collect());
        records.push(
            json!({"method":g.method,"ns_per_step":plain,"validate_and_step_ns":checked,
            "paired_median_ratio":ratio,"paired_median_delta_ns":delta}),
        );
    }
    Ok(
        json!({"fixture":p.fixture,"warmups_per_arm":32,"per_sample":CALLS,"repetitions":REPEATS,
        "scope":"alternating prevalidated vs validate then evaluate, identical stages and main/embedded/error/dense_half; 2x2 direct solve; no JSON inside timing",
        "rows":records}),
    )
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    method: String,
    f: algebra::M,
    g: algebra::M,
    y0: V,
    h: f64,
    #[serde(default)]
    nonlinear: bool,
    #[serde(default = "yes")]
    autonomous: bool,
    #[serde(default = "yes")]
    identity_mass: bool,
}
fn yes() -> bool {
    true
}
fn evaluate_input(graphs: &[Graph]) -> Result<Value> {
    let input: Input = serde_json::from_reader(std::io::stdin().lock())?;
    let graph = graphs
        .iter()
        .find(|g| g.method == input.method)
        .ok_or("unknown method")?;
    let problem = Problem {
        fixture: "input",
        f: input.f,
        g: input.g,
        nonlinear: input.nonlinear,
        autonomous: input.autonomous,
        identity_mass: input.identity_mass,
    };
    row(graph, problem, input.y0, input.h)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let graphs = graphs()?;
    let problems = fixtures();
    let payload = match args.as_slice() {
        [] => {
            let mut result = Vec::new();
            for &p in &problems {
                for g in &graphs {
                    result.push(row(g, p, Y0, H)?);
                }
            }
            json!({"rows":result,"checks":checks(&graphs,problems[0])?})
        }
        [flag] if flag == "--evaluate" => evaluate_input(&graphs)?,
        [flag] if flag == "--coefficients" => coefficient_payload(&graphs)?,
        [flag] if flag == "--mutation-screen" => rdi_interval_screen::screen()?,
        [flag] if flag == "--timing" => timing(&graphs, problems[0])?,
        _ => {
            return Err(
                "expected no args, --evaluate, --coefficients, --mutation-screen or --timing"
                    .into(),
            );
        }
    };
    println!("{}", serde_json::to_string_pretty(&payload)?);
    Ok(())
}
