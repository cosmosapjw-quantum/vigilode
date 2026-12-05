//! Identical old/new finite cases, raw observations, and explicit output path.
use crate::instrumentation::{self, Phase};
use rodas5p_core::CoreResult;
use rodas5p_integrators::evo_wave02::ShiftedStructureBandLinear;
use rodas5p_integrators::{AdaptiveStepConfig, ImexSplitProblem, OdeProblem, SparseLinearPart};
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;
use vigilode::evo_wave06::{
    ComposedJvpDiscreteQuinticConfig, ComposedJvpDiscreteQuinticWorkspace,
    ComposedResidualQuinticConfig, ComposedResidualQuinticWorkspace,
};

const H: f64 = 1.0 / 32.0;

fn lambda(i: usize) -> f64 {
    4.0 + (i % 13) as f64 * 0.25
}

fn model(n: usize) -> CoreResult<(ImexSplitProblem, OdeProblem, SparseLinearPart, Vec<f64>)> {
    let split = ImexSplitProblem::new(
        "frg-cache-diagonal-riccati",
        n,
        true,
        Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
            for (o, &v) in out.iter_mut().zip(y) {
                *o = -0.1 * v * v;
            }
            Ok(())
        }),
    )?
    .with_nonlinear_jvp(Arc::new(
        move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for ((o, &yi), &vi) in out.iter_mut().zip(y).zip(v) {
                *o = -0.2 * yi * vi;
            }
            Ok(())
        },
    ));
    let full = OdeProblem::new(
        "frg-cache-diagonal-riccati",
        n,
        Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
            for (i, (o, &v)) in out.iter_mut().zip(y).enumerate() {
                *o = -lambda(i) * v - 0.1 * v * v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                for (i, ((o, &yi), &vi)) in out.iter_mut().zip(y).zip(v).enumerate() {
                    *o = (-lambda(i) - 0.2 * yi) * vi;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )?;
    let linear = SparseLinearPart::new(
        n,
        n,
        (0..=n).collect(),
        (0..n).collect(),
        (0..n).map(|i| -lambda(i)).collect(),
    )?;
    let initial = (0..n).map(|i| 1.0 + i as f64 / (2 * n) as f64).collect();
    Ok((split, full, linear, initial))
}

fn times(m: usize) -> Vec<f64> {
    (0..=m + 1).map(|i| H * i as f64 / (m + 1) as f64).collect()
}

fn fixed_config() -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0,
        initial_step: H,
        min_step: H,
        max_step: H,
        max_attempts: 4,
        ..AdaptiveStepConfig::default()
    }
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

fn reference_error(samples: &[Vec<f64>], requested: &[f64], y0: &[f64]) -> f64 {
    let mut error = 0.0_f64;
    for (state, &t) in samples.iter().zip(requested) {
        for (i, (&observed, &initial)) in state.iter().zip(y0).enumerate() {
            let rate = lambda(i);
            let e = (-rate * t).exp();
            let reference = rate * initial * e / (rate + 0.1 * initial * (1.0 - e));
            error = error.max((observed - reference).abs());
        }
    }
    error
}

#[allow(clippy::too_many_arguments)]
fn record(
    route: &str,
    n: usize,
    m: usize,
    lifted: bool,
    iteration: usize,
    reuse: bool,
    elapsed_ns: u128,
    setup_ns: u128,
    model_ns: u128,
    returned_time: f64,
    final_state: &[f64],
    output: &[Vec<f64>],
    requested: &[f64],
    initial: &[f64],
    counters: String,
    stats: Value,
    partial: bool,
    allocation: Value,
) -> Value {
    json!({
        "route":route,"dimension":n,"interior_queries":m,"lifted":lifted,
        "iteration":iteration,"workspace_reused":reuse,
        "integration_output_ns":elapsed_ns,"solver_setup_ns":setup_ns,
        "solver_setup_plus_integration_output_ns":elapsed_ns+setup_ns,
        "shared_model_construction_ns":model_ns,
        "final_time_bits":returned_time.to_bits(),"final_state_bits":bits(final_state),
        "requested_times_bits":bits(requested),
        "sample_bits":output.iter().map(|row|bits(row)).collect::<Vec<_>>(),
        "max_absolute_error_named_riccati_reference":reference_error(output,requested,initial),
        "complete":!partial && returned_time.to_bits()==H.to_bits(),
        "work_counters_debug":counters,"stats":stats,"allocations":allocation
    })
}

fn case_c2(
    n: usize,
    m: usize,
    lift: bool,
    iterations: usize,
    alloc: bool,
) -> CoreResult<Vec<Value>> {
    let model_start = Instant::now();
    let (split, _, linear, initial) = model(n)?;
    let requested = times(m);
    let model_ns = model_start.elapsed().as_nanos();
    let mut records = Vec::new();
    for iteration in 0..iterations {
        let before_setup = instrumentation::allocation_snapshot(Phase::Setup);
        let setup_guard = instrumentation::enter(Phase::Setup);
        let setup_start = Instant::now();
        let mut config = ComposedResidualQuinticConfig::candidate_w6_c2();
        config.enable_quintic_lift = lift;
        let mut workspace = ComposedResidualQuinticWorkspace::new(n, config)?;
        let mut backend = ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear)?;
        let mut output = vec![vec![f64::NAN; n]; requested.len()];
        let mut final_state = vec![f64::NAN; n];
        let setup_ns = setup_start.elapsed().as_nanos();
        drop(setup_guard);
        let setup_alloc = instrumentation::allocation_delta(Phase::Setup, before_setup, alloc);
        for reuse in [false, true] {
            let before = instrumentation::allocation_snapshot(Phase::Integration);
            let guard = instrumentation::enter(Phase::Integration);
            let start = Instant::now();
            let (t, counters, stats, partial, _) = workspace.integrate_sampled_into(
                &split,
                &mut backend,
                None,
                (0.0, H),
                &initial,
                &requested,
                &fixed_config(),
                &mut output,
                &mut final_state,
            )?;
            black_box(&output);
            black_box(&final_state);
            let elapsed_ns = start.elapsed().as_nanos();
            drop(guard);
            let allocation = json!({"setup":if reuse {Value::Null}else{setup_alloc.clone()},
                "integration_output":instrumentation::allocation_delta(Phase::Integration,before,alloc)});
            records.push(record(
                "C2",
                n,
                m,
                lift,
                iteration,
                reuse,
                elapsed_ns,
                if reuse { 0 } else { setup_ns },
                model_ns,
                t,
                &final_state,
                &output,
                &requested,
                &initial,
                format!("{counters:?}"),
                serde_json::to_value(&stats).expect("serializable stats"),
                partial.is_some(),
                allocation,
            ));
        }
    }
    Ok(records)
}

fn case_c3(
    n: usize,
    m: usize,
    lift: bool,
    iterations: usize,
    alloc: bool,
) -> CoreResult<Vec<Value>> {
    let model_start = Instant::now();
    let (_, full, _, initial) = model(n)?;
    let requested = times(m);
    let model_ns = model_start.elapsed().as_nanos();
    let mut records = Vec::new();
    for iteration in 0..iterations {
        let before_setup = instrumentation::allocation_snapshot(Phase::Setup);
        let setup_guard = instrumentation::enter(Phase::Setup);
        let setup_start = Instant::now();
        let mut config = ComposedJvpDiscreteQuinticConfig::candidate_w6_c3();
        config.enable_quintic_lift = lift;
        let mut workspace = ComposedJvpDiscreteQuinticWorkspace::new(n, config)?;
        let mut output = vec![vec![f64::NAN; n]; requested.len()];
        let mut final_state = vec![f64::NAN; n];
        let setup_ns = setup_start.elapsed().as_nanos();
        drop(setup_guard);
        let setup_alloc = instrumentation::allocation_delta(Phase::Setup, before_setup, alloc);
        for reuse in [false, true] {
            let before = instrumentation::allocation_snapshot(Phase::Integration);
            let guard = instrumentation::enter(Phase::Integration);
            let start = Instant::now();
            let (t, counters, stats, partial, _) = workspace.integrate_sampled_into(
                &full,
                (0.0, H),
                &initial,
                &requested,
                &fixed_config(),
                &mut output,
                &mut final_state,
            )?;
            black_box(&output);
            black_box(&final_state);
            let elapsed_ns = start.elapsed().as_nanos();
            drop(guard);
            let allocation = json!({"setup":if reuse {Value::Null}else{setup_alloc.clone()},
                "integration_output":instrumentation::allocation_delta(Phase::Integration,before,alloc)});
            records.push(record(
                "C3",
                n,
                m,
                lift,
                iteration,
                reuse,
                elapsed_ns,
                if reuse { 0 } else { setup_ns },
                model_ns,
                t,
                &final_state,
                &output,
                &requested,
                &initial,
                format!("{counters:?}"),
                serde_json::to_value(&stats).expect("serializable stats"),
                partial.is_some(),
                allocation,
            ));
        }
    }
    Ok(records)
}

pub fn main(alloc: bool) -> Result<(), Box<dyn std::error::Error>> {
    let mut label = None;
    let mut output = None;
    let mut iterations = 3_usize;
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        let value = args.next().ok_or("argument requires value")?;
        match key.as_str() {
            "--label" => label = Some(value),
            "--out" => output = Some(value),
            "--iterations" => iterations = value.parse()?,
            _ => return Err(format!("unknown argument {key}").into()),
        }
    }
    let label = label.ok_or("--label is required")?;
    let output = output.ok_or("--out is required; historical paths have no default")?;
    if !(1..=16).contains(&iterations) {
        return Err("--iterations must be in 1..=16".into());
    }
    let mut records = Vec::new();
    for n in [32, 128] {
        for m in [0, 1, 16] {
            for lifted in [false, true] {
                records.extend(case_c2(n, m, lifted, iterations, alloc)?);
                records.extend(case_c3(n, m, lifted, iterations, alloc)?);
            }
        }
    }
    let all_complete = records.iter().all(|r| r["complete"] == true);
    let document = json!({"schema":"vigilode.frg-dense-cache-probe.v1","label":label,
        "scope":"shared-host diagnostic only; no G0 or solver qualification claim",
        "allocator_instrumented":alloc,"iterations":iterations,
        "model":"y_i'=-lambda_i*y_i-0.1*y_i^2; lambda_i=4+0.25*(i mod 13)",
        "clock_scope":"solver setup includes workspace/backend/sample/final buffers; integration includes complete output production; shared immutable model construction recorded separately; JSON/reference checking excluded",
        "all_complete":all_complete,"records":records});
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    serde_json::to_writer_pretty(file, &document)?;
    println!(
        "{}",
        json!({"label":label,"all_complete":all_complete,"records":document["records"].as_array().map(Vec::len)})
    );
    if !all_complete {
        return Err("one or more finite cases did not complete".into());
    }
    Ok(())
}
