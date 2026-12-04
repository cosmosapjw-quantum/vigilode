//! Fixed-contract native cost consumer. No case-name-based backend selection.
use crate::{
    instrumentation::{self, Callback, CallbackTimers, Phase, TimedLinear},
    models,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};
use vigilode::api_policy::{ApiPermissions, ApiRequest, OutputRequest, execute_imex};
use vigilode::{DerivativeFallback, InteriorError, SeparableImexLinear, spatial::SpatialRows};
type R<T> = Result<T, Box<dyn std::error::Error>>;
struct Measurement {
    seconds: f64,
    allocation: Value,
}
impl Measurement {
    fn value(&self) -> Value {
        json!({"seconds":self.seconds,"rust_allocation":self.allocation})
    }
}
fn measure<T>(phase: Phase, audit: bool, f: impl FnOnce() -> R<T>) -> R<(T, Measurement)> {
    let before = instrumentation::allocation_snapshot(phase);
    let guard = instrumentation::enter(phase);
    let t = Instant::now();
    let out = f();
    let seconds = t.elapsed().as_secs_f64();
    drop(guard);
    let allocation = instrumentation::allocation_delta(phase, before, audit);
    Ok((
        out?,
        Measurement {
            seconds,
            allocation,
        },
    ))
}
struct Context {
    workspace: ImexRosenbrockWorkspace,
    linear: Box<dyn ImexStiffLinear>,
    problem: ImexSplitProblem,
    timers: Option<Arc<CallbackTimers>>,
}
fn context(m: &models::Model, arm: &str, mode: &str, cells: &[usize], rates: &[f64]) -> R<Context> {
    let mut linear: Box<dyn ImexStiffLinear> = match arm {
        "direct" => models::baseline(m)?,
        "checked-periodic" => {
            Box::new(SeparableImexLinear::from_checked_sparse_periodic_diffusion(
                &m.lp,
                cells,
                rates,
                SpatialRows::Serial,
            )?)
        }
        _ => return Err("unknown explicit backend arm".into()),
    };
    let timers = (mode == "callbacks").then(|| Arc::new(CallbackTimers::default()));
    let mut problem = m.imex.clone();
    if let Some(count) = timers.as_ref() {
        linear = Box::new(TimedLinear {
            inner: linear,
            timers: count.clone(),
        });
        let original = problem.nonlinear.clone();
        let ct = count.clone();
        problem.nonlinear =
            Arc::new(move |t, y, o| ct.measure(Callback::ExplicitRhs, || original(t, y, o)));
    }
    Ok(Context {
        workspace: ImexRosenbrockWorkspace::new(m.n)?,
        linear,
        problem,
        timers,
    })
}
struct Run {
    times: Vec<f64>,
    states: Vec<Vec<f64>>,
    metadata: Value,
    integration: Measurement,
    output: Measurement,
    callbacks: Value,
}
impl Run {
    fn payload(&self) -> Value {
        json!({"actual_output_times":self.times,"states":self.states,"native":self.metadata,
           "phases":{"integration_api":self.integration.value(),"post_output":self.output.value()},
           "callback_audit":self.callbacks})
    }
}
fn run(m: &models::Model, ctx: &mut Context, times: &[f64], audit: bool) -> R<Run> {
    if let Some(t) = &ctx.timers {
        t.reset();
    }
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-8,
        atol: 1e-10,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..Default::default()
    };
    let req = ApiRequest {
        output: OutputRequest::RequestedSamples(times),
        interior_error: InteriorError::Off,
        permissions: ApiPermissions {
            derivatives: DerivativeFallback::Forbidden,
            max_dense_dimension: 2048,
            allow_matrix_free: false,
        },
    };
    let (packet, integration) = measure(Phase::Integration, audit, || {
        Ok(execute_imex(
            &mut ctx.workspace,
            &ctx.problem,
            ctx.linear.as_mut(),
            (0., m.tf),
            &m.y,
            &adaptive,
            &ImexRosenbrockConfig::default(),
            &req,
        )?)
    })?;
    let mut result = packet.result;
    let ((times, states), output) = measure(Phase::Output, audit, || {
        Ok((
            std::mem::take(&mut result.run.observed.t),
            std::mem::take(&mut result.run.observed.y),
        ))
    })?;
    let metadata = json!({"success":result.run.observed.success,"message":result.run.observed.message,
        "attempts":result.run.attempts,"accepted":result.run.accepted_steps,"rejected":result.run.rejected_steps,
        "work":result.run.observed.counters,"api_receipt":packet.receipt,"sampling":result.sampling,
        "output_clipped_steps":result.run.observed.output_clipped_steps,"critical_depth":result.run.critical_depth,
        "defect_sweeps":result.run.defect_sweeps_applied});
    let callbacks = ctx
        .timers
        .as_ref()
        .map_or(Value::Null, |t| t.report(integration.seconds, "imex"));
    Ok(Run {
        times,
        states,
        metadata,
        integration,
        output,
        callbacks,
    })
}
pub fn main(audit: bool) -> R<()> {
    let args: Vec<_> = std::env::args().collect();
    for key in [
        "OMP_NUM_THREADS",
        "OPENBLAS_NUM_THREADS",
        "MKL_NUM_THREADS",
        "RAYON_NUM_THREADS",
    ] {
        if std::env::var(key).ok().as_deref() != Some("1") {
            return Err(format!("{key}=1 required").into());
        }
    }
    if args.len() == 3 && args[1] == "fixture" {
        println!("{}", serde_json::to_string(&models::fixture(&args[2], 0)?)?);
        return Ok(());
    }
    if args.len() != 8 || args[1] != "run" {
        return Err("usage: run CASE direct|checked-periodic plain|callbacks|allocation fresh|reuse CELLS_CSV RATES_CSV".into());
    }
    let (case, arm, mode, lifecycle) = (&args[2], &args[3], &args[4], &args[5]);
    if !["fresh", "reuse"].contains(&lifecycle.as_str()) {
        return Err("invalid lifecycle".into());
    }
    if (audit && mode != "allocation")
        || (!audit && !["plain", "callbacks"].contains(&mode.as_str()))
    {
        return Err("allocator binary is audit only; speed requires plain binary".into());
    }
    let cells: Vec<usize> = args[6]
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    let rates: Vec<f64> = args[7]
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    let (model, model_phase) = measure(Phase::Model, audit, || models::make_model(case, 0))?;
    let times: Vec<_> = models::OFF.iter().map(|x| x * model.tf).collect();
    let (mut ctx, setup) = measure(Phase::Setup, audit, || {
        context(&model, arm, mode, &cells, &rates)
    })?;
    let prime = if lifecycle == "reuse" {
        Some(run(&model, &mut ctx, &times, audit)?)
    } else {
        None
    };
    let measured = run(&model, &mut ctx, &times, audit)?;
    let charged_setup = if lifecycle == "fresh" {
        setup.seconds
    } else {
        0.
    };
    let cost = charged_setup + measured.integration.seconds + measured.output.seconds;
    let record = json!({"schema":"vigilode-evo-cost-v1","case":case,"n":model.n,"T":model.tf,"arm":arm,"mode":mode,"lifecycle":lifecycle,
        "declared_operator":{"cells":cells,"rates":rates,"layout":"axis0 fastest","periodic":true,"native_admission":arm=="checked-periodic"},
        "rtol":1e-8,"atol":1e-10,"requested_times":times,"measured":measured.payload(),"prime":prime.as_ref().map(Run::payload),
        "phases":{"model":model_phase.value(),"caller_setup":setup.value(),"charged_setup_seconds":charged_setup,"solver_seconds":cost},
        "setup_charged":lifecycle=="fresh","same_backend_and_workspace":lifecycle=="reuse",
        "measurement_scope":"solver=charged caller setup+integration API+post output; model, validation, JSON and process separate",
        "foreign_allocations":Value::Null,"peak_live_bytes":Value::Null,
        "numerical_threads":1,"allocation_binary":audit});
    let started = Instant::now();
    let bytes = serde_json::to_vec(&record)?;
    let metadata_seconds = started.elapsed().as_secs_f64();
    use std::io::Write;
    std::io::stdout().write_all(&bytes)?;
    std::io::stdout().write_all(b"\n")?;
    eprintln!(
        "{}",
        json!({"json_seconds":metadata_seconds,"json_bytes":bytes.len()})
    );
    Ok(())
}
