//! Bounded actual-API profiling. Metadata and validation do not enter solver timers.
#[path = "models.rs"]
mod models;
use crate::instrumentation::{self, Callback, CallbackTimers, Phase, TimedLinear};
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Instant;
use vigilode::api_policy::{
    ApiPermissions, ApiRequest, OutputRequest, execute_dopri5, execute_imex,
    execute_prepared_sparse, execute_rodas_facade, execute_rodas_sequential,
};
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::{
    Atol, CallbackError, DerivativeFallback, InteriorError, Jacobian, Options, Problem,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
const SCHEMA: &str = "vigilode-api-profile-v1";

#[derive(Clone)]
struct Config {
    case: String,
    arm: String,
    rtol: f64,
    q: usize,
    mode: String,
    lifecycle: String,
}
impl Config {
    fn is_imex(&self) -> bool {
        self.arm.starts_with("ark43-") || self.arm == "k1-sampled" || self.arm == "reset-sampled"
    }
    fn is_sequential(&self) -> bool {
        self.arm.starts_with("rodas-sequential-")
    }
    fn retained(&self) -> bool {
        self.arm.ends_with("-full")
    }
    fn validate(&self, allocation_binary: bool) -> R<()> {
        let arms = [
            "ark43-full",
            "ark43-sampled",
            "ark43-endpoints",
            "k1-sampled",
            "reset-sampled",
            "dopri-clipped",
            "dopri-sampled",
            "rodas-sequential-full",
            "rodas-sequential-sampled",
            "rodas-fast-full",
            "rodas-prepared-full",
        ];
        if !arms.contains(&self.arm.as_str()) {
            return Err("unknown explicit API arm".into());
        }
        if !(self.rtol.is_finite() && self.rtol > 0.0 && [2, 12].contains(&self.q)) {
            return Err("rtol must be positive finite; Q must be 2 or 12".into());
        }
        if self.arm == "ark43-endpoints" && self.q != 2 {
            return Err("Endpoint policy accepts Q=2 only".into());
        }
        if allocation_binary && self.mode != "allocation" {
            return Err(
                "allocator binary requires allocation mode; timed runs use the plain binary".into(),
            );
        }
        if !allocation_binary && !["plain", "callbacks"].contains(&self.mode.as_str()) {
            return Err("timing binary mode must be plain or callbacks".into());
        }
        if !["fresh", "reuse"].contains(&self.lifecycle.as_str()) {
            return Err("lifecycle must be fresh or reuse".into());
        }
        if self.lifecycle == "reuse"
            && !(self.arm.starts_with("ark43-") || self.arm == "rodas-prepared-full")
        {
            return Err("reuse is scoped to fixed-L direct/spectral IMEX or same-pattern PreparedSparse; functional APIs and Krylov histories are not relabelled as reused".into());
        }
        Ok(())
    }
}
struct PhaseMeasurement {
    seconds: f64,
    allocation: Value,
}
impl PhaseMeasurement {
    fn value(&self) -> Value {
        json!({"seconds":self.seconds,"rust_allocation":self.allocation})
    }
}
fn measured<T>(
    phase: Phase,
    allocation: bool,
    f: impl FnOnce() -> R<T>,
) -> R<(T, PhaseMeasurement)> {
    let before = instrumentation::allocation_snapshot(phase);
    let guard = instrumentation::enter(phase);
    let start = Instant::now();
    let result = f();
    let seconds = start.elapsed().as_secs_f64();
    drop(guard);
    let allocation = instrumentation::allocation_delta(phase, before, allocation);
    Ok((
        result?,
        PhaseMeasurement {
            seconds,
            allocation,
        },
    ))
}

#[expect(
    clippy::large_enum_variant,
    reason = "preserve inline stack layout in zero-allocation historical benchmark driver"
)]
enum State {
    Imex {
        workspace: ImexRosenbrockWorkspace,
        linear: Box<dyn ImexStiffLinear>,
    },
    Prepared(PreparedSparseCache),
    Functional,
}
struct Context {
    state: State,
    imex: Option<ImexSplitProblem>,
    public: Option<Problem>,
    timers: Option<Arc<CallbackTimers>>,
}
fn context(m: &models::Model, cfg: &Config) -> R<Context> {
    let timers = if cfg.mode == "callbacks" {
        Some(Arc::new(CallbackTimers::default()))
    } else {
        None
    };
    let mut imex_override = None;
    let mut public_override = None;
    if let Some(timers) = timers.as_ref() {
        if cfg.is_imex() {
            let mut problem = m.imex.clone();
            let original = problem.nonlinear.clone();
            let count = timers.clone();
            problem.nonlinear =
                Arc::new(move |t, y, o| count.measure(Callback::ExplicitRhs, || original(t, y, o)));
            imex_override = Some(problem);
        } else {
            let f = m.rhs.clone();
            let j = m.jvp.clone();
            let ft = m.ft.clone();
            let c1 = timers.clone();
            let c2 = timers.clone();
            let c3 = timers.clone();
            let mut p = Problem::new(m.n, move |t, y, o| {
                c1.measure(Callback::FullRhs, || f(t, y, o))
                    .map_err(|e| CallbackError::Fatal(e.to_string()))
            })
            .jacobian(Jacobian::sparse_jvp(m.pat.clone(), move |t, y, v, o| {
                c2.measure(Callback::Jvp, || j(t, y, v, o))
                    .map_err(|e| CallbackError::Fatal(e.to_string()))
            }));
            if m.imex.autonomous {
                p = p.autonomous();
            } else {
                p = p.time_derivative(move |t, y, o| {
                    c3.measure(Callback::PartialT, || ft(t, y, o))
                        .map_err(|e| CallbackError::Fatal(e.to_string()))
                });
            }
            public_override = Some(p);
        }
    }
    let state = if cfg.is_imex() {
        let mut linear: Box<dyn ImexStiffLinear> =
            if cfg.arm.starts_with("k1-") || cfg.arm.starts_with("reset-") {
                Box::new(models::make_krylov(&m.lp, cfg.arm.starts_with("k1-"))?)
            } else {
                models::baseline(m)?
            };
        if let Some(timers) = timers.as_ref() {
            linear = Box::new(TimedLinear {
                inner: linear,
                timers: timers.clone(),
            });
        }
        State::Imex {
            workspace: ImexRosenbrockWorkspace::new(m.n)?,
            linear,
        }
    } else if cfg.arm == "rodas-prepared-full" {
        State::Prepared(PreparedSparseCache::new(
            &m.pat,
            SparseLuPath::FlopThreshold,
        )?)
    } else {
        State::Functional
    };
    Ok(Context {
        state,
        imex: imex_override,
        public: public_override,
        timers,
    })
}

fn request<'a>(cfg: &Config, times: &'a [f64]) -> ApiRequest<'a> {
    ApiRequest {
        output: if cfg.retained() {
            OutputRequest::RetainedContinuous
        } else if cfg.arm == "ark43-endpoints" {
            OutputRequest::Endpoints
        } else if cfg.arm == "dopri-clipped" {
            OutputRequest::StepLandings(times)
        } else {
            OutputRequest::RequestedSamples(times)
        },
        interior_error: InteriorError::Off,
        permissions: ApiPermissions {
            derivatives: if cfg.is_imex() || cfg.arm.starts_with("dopri-") {
                DerivativeFallback::Forbidden
            } else {
                DerivativeFallback::ProvidedOnly
            },
            max_dense_dimension: 2048,
            allow_matrix_free: false,
        },
    }
}
fn output_times(m: &models::Model, q: usize) -> Vec<f64> {
    if q == 2 {
        vec![0.0, m.tf]
    } else {
        models::OFF.iter().map(|v| v * m.tf).collect()
    }
}
fn bits_equal(a: &[Vec<f64>], b: &[Vec<f64>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.len() == y.len() && x.iter().zip(y).all(|(u, v)| u.to_bits() == v.to_bits())
        })
}
struct RunData {
    times: Vec<f64>,
    states: Vec<Vec<f64>>,
    success: bool,
    message: String,
    final_time: Option<f64>,
    attempts: usize,
    accepted: usize,
    rejected: usize,
    work: Value,
    receipt: Value,
    storage: Value,
    extra: Value,
    integration: PhaseMeasurement,
    output: PhaseMeasurement,
}
impl RunData {
    fn payload(&self) -> Value {
        json!({"actual_output_times":self.times,"states":self.states,"success":self.success,"message":self.message,
            "native_final_t":self.final_time,"attempts":self.attempts,"accepted":self.accepted,"rejected":self.rejected,
            "work":self.work,"api_receipt":self.receipt,"storage":self.storage,"extra":self.extra,
            "phases":{"integration_api":self.integration.value(),"post_output":self.output.value()}})
    }
}

fn run_once(
    m: &models::Model,
    cfg: &Config,
    ctx: &mut Context,
    times: &[f64],
    allocation: bool,
) -> R<RunData> {
    if let Some(t) = &ctx.timers {
        t.reset();
    }
    let req = request(cfg, times);
    let adaptive = AdaptiveStepConfig {
        rtol: cfg.rtol,
        atol: 0.01 * cfg.rtol,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..Default::default()
    };
    let opts = Options {
        rtol: cfg.rtol,
        atol: Atol::Scalar(0.01 * cfg.rtol),
        h0: 1e-4,
        max_steps: 10_000,
        interior_error: InteriorError::Off,
        ..Default::default()
    };
    let public = ctx.public.as_ref().unwrap_or(&m.public);
    if cfg.is_imex() {
        let problem = ctx.imex.as_ref().unwrap_or(&m.imex);
        let State::Imex { workspace, linear } = &mut ctx.state else {
            return Err("IMEX state missing".into());
        };
        let (packet, integration) = measured(Phase::Integration, allocation, || {
            Ok(execute_imex(
                workspace,
                problem,
                linear.as_mut(),
                (0., m.tf),
                &m.y,
                &adaptive,
                &ImexRosenbrockConfig::default(),
                &req,
            )?)
        })?;
        let mut result = packet.result;
        let full_storage = result.segments.as_ref().map(|d| d.storage_stats());
        let final_time = if let Some(d) = result.segments.as_ref() {
            d.times().last().copied()
        } else if result.run.observed.success {
            Some(m.tf)
        } else {
            None
        };
        let segments = result.segments.take();
        let ((actual, states), output) = measured(Phase::Output, allocation, || {
            if let Some(dense) = segments {
                let last = *dense.times().last().ok_or("empty dense clocks")?;
                let mut actual = Vec::with_capacity(times.len());
                let mut states = Vec::with_capacity(times.len());
                for &t in times.iter().filter(|&&t| t <= last) {
                    let mut y = vec![0.; m.n];
                    dense.evaluate_into(t, &mut y)?;
                    actual.push(t);
                    states.push(y);
                }
                drop(dense);
                result.run.observed.t.clear();
                result.run.observed.y.clear();
                Ok((actual, states))
            } else {
                Ok((
                    std::mem::take(&mut result.run.observed.t),
                    std::mem::take(&mut result.run.observed.y),
                ))
            }
        })?;
        let storage = json!({"mode":if cfg.retained(){"retained_continuous"}else if cfg.arm=="ark43-endpoints"{"endpoints"}else{"requested_only"},
            "full":full_storage,"sampling":result.sampling,"requested_payload_bytes":states.iter().map(|r|r.len()*8).sum::<usize>()+actual.len()*8,
            "full_history_discard":"post-output phase after the declared requests; retained API itself remains available"});
        let extra = json!({"output_clipped_steps":result.run.observed.output_clipped_steps,"critical_depth":result.run.critical_depth,"defect_sweeps":result.run.defect_sweeps_applied});
        return Ok(RunData {
            times: actual,
            states,
            success: result.run.observed.success,
            message: result.run.observed.message,
            final_time,
            attempts: result.run.attempts,
            accepted: result.run.accepted_steps,
            rejected: result.run.rejected_steps,
            work: serde_json::to_value(result.run.observed.counters)?,
            receipt: serde_json::to_value(packet.receipt)?,
            storage,
            extra,
            integration,
            output,
        });
    }
    if cfg.arm.starts_with("dopri-") {
        let (packet, integration) = measured(Phase::Integration, allocation, || {
            Ok(execute_dopri5(public, (0., m.tf), &m.y, &opts, &req)?)
        })?;
        let mut result = packet.result;
        let ((actual, states), output) = measured(Phase::Output, allocation, || {
            Ok((std::mem::take(&mut result.t), std::mem::take(&mut result.y)))
        })?;
        let storage = json!({"mode":"requested_only","retained_segments":0,"requested_payload_bytes":states.iter().map(|r|r.len()*8).sum::<usize>()+actual.len()*8,
            "internal_workspace_bytes":null,"scope":"public result payload only; functional API workspace allocation remains inside integration_api"});
        let extra = json!({"output_clipped_steps":result.stats.output_clipped_steps,"observation_mode":result.stats.observation_mode,"fsal_reuses":result.stats.fsal_reuses,"rhs_completed":result.stats.rhs_completed,"stop_reason":result.stop_reason});
        return Ok(RunData {
            times: actual,
            states,
            success: result.success,
            message: result.message,
            final_time: Some(result.final_time),
            attempts: result.stats.attempts,
            accepted: result.stats.accepted_steps,
            rejected: result.stats.rejected_steps,
            work: serde_json::to_value(result.stats.counters)?,
            receipt: serde_json::to_value(packet.receipt)?,
            storage,
            extra,
            integration,
            output,
        });
    }
    if cfg.is_sequential() {
        let (packet, integration) = measured(Phase::Integration, allocation, || {
            Ok(execute_rodas_sequential(
                public,
                (0., m.tf),
                &m.y,
                &opts,
                &req,
            )?)
        })?;
        let mut result = packet.result;
        let final_time = if result.run.observed.success {
            Some(m.tf)
        } else {
            result.partial.as_ref().map(|p| p.t)
        };
        let segment_count = result.segments.as_ref().map_or(0, Vec::len);
        let segment_values = result.segments.as_ref().map(|v| {
            v.iter()
                .map(|s| {
                    s.y_old.len() + s.y_new.len() + s.stages.iter().map(Vec::len).sum::<usize>()
                })
                .sum::<usize>()
        });
        let segments = result.segments.take();
        let ((actual, states), output) = measured(Phase::Output, allocation, || {
            if let Some(segments) = segments {
                let last = segments.last().map_or(0.0, |s| s.t_new);
                let mut actual = Vec::with_capacity(times.len());
                let mut states = Vec::with_capacity(times.len());
                for &t in times.iter().filter(|&&t| t <= last) {
                    let mut y = vec![0.; m.n];
                    if t == 0.0 {
                        y.copy_from_slice(&m.y);
                    } else {
                        let k = segments.partition_point(|s| s.t_new < t);
                        segments
                            .get(k)
                            .ok_or("missing dense interval")?
                            .evaluate_into(t, &mut y)?;
                    }
                    actual.push(t);
                    states.push(y);
                }
                drop(segments);
                result.run.observed.t.clear();
                result.run.observed.y.clear();
                Ok((actual, states))
            } else {
                Ok((
                    std::mem::take(&mut result.run.observed.t),
                    std::mem::take(&mut result.run.observed.y),
                ))
            }
        })?;
        let storage = json!({"mode":if cfg.retained(){"retained_continuous"}else{"requested_only"},"retained_segments":segment_count,"segment_state_stage_payload_bytes":segment_values.map(|n|n*8),
            "requested_payload_bytes":states.iter().map(|r|r.len()*8).sum::<usize>()+actual.len()*8,"scope":"initialized state/stage payload only; clocks, metadata and capacity slack excluded"});
        let extra = json!({"output_clipped_steps":result.run.observed.output_clipped_steps,"dense_error_report":result.report});
        return Ok(RunData {
            times: actual,
            states,
            success: result.run.observed.success,
            message: result.run.observed.message,
            final_time,
            attempts: result.run.diagnostics.attempts,
            accepted: result.run.diagnostics.accepted_macro_steps,
            rejected: result.run.diagnostics.rejected_macro_steps,
            work: serde_json::to_value(result.run.observed.counters)?,
            receipt: serde_json::to_value(packet.receipt)?,
            storage,
            extra,
            integration,
            output,
        });
    }
    let (packet, integration) = measured(Phase::Integration, allocation, || {
        if cfg.arm == "rodas-prepared-full" {
            let State::Prepared(cache) = &mut ctx.state else {
                return Err("prepared cache missing".into());
            };
            Ok(execute_prepared_sparse(
                cache,
                public,
                (0., m.tf),
                &m.y,
                &opts,
                &req,
            )?)
        } else {
            Ok(execute_rodas_facade(public, (0., m.tf), &m.y, &opts, &req)?)
        }
    })?;
    let solution = packet.result;
    let success = solution.is_success();
    let message = solution.stats.driver_message.clone();
    let final_time = solution.t.last().copied();
    let attempts = solution.stats.attempts;
    let accepted = solution.stats.accepted_steps;
    let rejected = solution.stats.rejected_steps;
    let counters = solution.stats.counters;
    let output_clipped = solution.stats.output_clipped_steps;
    let native_entry = solution.stats.route.entry_point;
    let driver = solution.stats.route.driver_id;
    let native_boundary_payload =
        solution.t.len() * 8 + solution.y.iter().map(|r| r.len() * 8).sum::<usize>();
    let native_rows = solution.t.len();
    let ((actual, states), output) = measured(Phase::Output, allocation, || {
        let last = solution.t.last().copied().unwrap_or(0.0);
        let mut actual = Vec::with_capacity(times.len());
        let mut states = Vec::with_capacity(times.len());
        for &t in times.iter().filter(|&&t| t <= last) {
            let mut y = vec![0.; m.n];
            solution
                .at_into(t, &mut y)
                .ok_or("facade dense query unavailable")?;
            actual.push(t);
            states.push(y);
        }
        drop(solution);
        Ok((actual, states))
    })?;
    Ok(RunData {
        times: actual,
        states,
        success,
        message,
        final_time,
        attempts,
        accepted,
        rejected,
        work: serde_json::to_value(counters)?,
        receipt: serde_json::to_value(packet.receipt)?,
        storage: json!({"mode":"retained_continuous","native_boundary_rows":native_rows,"native_boundary_payload_bytes":native_boundary_payload,"private_extension_capacity_bytes":null,
            "scope":"facade boundary payload; private dense history capacity is not externally observable","full_history_discard":"post-output phase"}),
        extra: json!({"output_clipped_steps":output_clipped,"native_entry_point":native_entry,"driver":driver}),
        integration,
        output,
    })
}

fn validation(m: &models::Model, times: &[f64], run: &RunData) -> Value {
    let shape = run.times.len() == run.states.len() && run.states.iter().all(|r| r.len() == m.n);
    let finite = run.times.iter().all(|t| t.is_finite())
        && run.states.iter().flatten().all(|x| x.is_finite());
    let prefix = run.times.len() <= times.len()
        && run
            .times
            .iter()
            .zip(times)
            .all(|(x, y)| x.to_bits() == y.to_bits());
    let initial = run.states.first().is_some_and(|r| {
        r.len() == m.y.len() && r.iter().zip(&m.y).all(|(x, y)| x.to_bits() == y.to_bits())
    });
    let monotone = run.times.windows(2).all(|p| p[0] < p[1]);
    let complete = prefix && run.times.len() == times.len() && run.final_time == Some(m.tf);
    json!({"shape_valid":shape,"finite":finite,"clock_is_requested_prefix":prefix,"initial_state_bits_equal":initial,
        "strict_clock_order":monotone,"complete_requested_grid":complete,"valid":shape&&finite&&prefix&&initial&&monotone&&(!run.success||complete)})
}
fn profile(cfg: &Config, allocation: bool) -> R<Value> {
    cfg.validate(allocation)?;
    let invocation_start = Instant::now();
    for key in [
        "OMP_NUM_THREADS",
        "OPENBLAS_NUM_THREADS",
        "MKL_NUM_THREADS",
        "RAYON_NUM_THREADS",
    ] {
        if std::env::var(key).as_deref() != Ok("1") {
            return Err(
                format!("{key}=1 is required for the bounded single-thread profile").into(),
            );
        }
    }
    let (m, model_phase) = measured(Phase::Model, allocation, || {
        models::make_model(&cfg.case, 0)
    })?;
    if cfg.is_imex() && !m.supported {
        return Ok(
            json!({"schema":SCHEMA,"case":cfg.case,"arm":cfg.arm,"rtol":cfg.rtol,"q":cfg.q,"mode":cfg.mode,"lifecycle":cfg.lifecycle,
            "status":"unsupported","message":"frozen model has no fixed-L permission","n":m.n,"T":m.tf,"phases":{"model_setup":model_phase.value()}}),
        );
    }
    let ((mut ctx, times), setup) = measured(Phase::Setup, allocation, || {
        Ok((context(&m, cfg)?, output_times(&m, cfg.q)))
    })?;
    let mut prime_data = None;
    let mut prime_started_seconds = None;
    let mut prime_finished_seconds = None;
    let mut prime_validation = Value::Null;
    if cfg.lifecycle == "reuse" {
        prime_started_seconds = Some(invocation_start.elapsed().as_secs_f64());
        let p = run_once(&m, cfg, &mut ctx, &times, allocation)?;
        prime_finished_seconds = Some(invocation_start.elapsed().as_secs_f64());
        prime_validation = validation(&m, &times, &p);
        if !p.success || prime_validation["valid"] != true {
            return Ok(
                json!({"schema":SCHEMA,"case":cfg.case,"arm":cfg.arm,"rtol":cfg.rtol,"q":cfg.q,"mode":cfg.mode,"lifecycle":cfg.lifecycle,
                "status":"prime_failed","prime":p.payload(),"prime_validation":prime_validation,"message":"no measured reuse call after failed prime",
                "phases":{"model_setup":model_phase.value(),"caller_setup":setup.value()}}),
            );
        }
        prime_data = Some(p);
    }
    let measured_started_seconds = invocation_start.elapsed().as_secs_f64();
    let run = run_once(&m, cfg, &mut ctx, &times, allocation)?;
    let measured_finished_seconds = invocation_start.elapsed().as_secs_f64();
    let (valid, validation_phase) = measured(Phase::Validation, allocation, || {
        Ok(validation(&m, &times, &run))
    })?;
    let reuse_equal = prime_data.as_ref().map(|p| {
        bits_equal(&p.states, &run.states)
            && p.times.len() == run.times.len()
            && p.times
                .iter()
                .zip(&run.times)
                .all(|(a, b)| a.to_bits() == b.to_bits())
    });
    let status = if valid["valid"] != true {
        "invalid_native_record"
    } else if reuse_equal == Some(false) {
        "reuse_trajectory_mismatch"
    } else if run.success {
        "success"
    } else if run.message.contains("wall cap") {
        "timeout"
    } else {
        "incomplete"
    };
    let callback_profile = ctx.timers.as_ref().map(|t| {
        t.report(
            run.integration.seconds,
            if cfg.is_imex() { "imex" } else { "full" },
        )
    });
    let setup_charged = if cfg.lifecycle == "fresh" {
        setup.seconds
    } else {
        0.0
    };
    let call_seconds = setup_charged + run.integration.seconds + run.output.seconds;
    let mut phases = json!({"model_setup":model_phase.value(),"caller_setup":setup.value(),"integration_api":run.integration.value(),"post_output":run.output.value(),"validation":validation_phase.value()});
    phases["caller_setup"]["charged_to_measured_call"] = json!(cfg.lifecycle == "fresh");
    phases["caller_setup"]["scope"] = json!(
        "caller-created backend/workspace/observer configuration; API-internal initialization remains in integration_api"
    );
    let cache_detail = match &ctx.state {
        State::Imex { .. } => {
            json!({"same_workspace_and_backend":cfg.lifecycle=="reuse","controller_state":"new per integration call","numeric_history":"not explicitly reset; prepare_shifted refreshes actual requested shifts; actual work retained",
            "krylov_history":if cfg.arm.starts_with("k1-")||cfg.arm.starts_with("reset-"){ "fresh backend for this invocation; cross-call reuse unsupported" }else{ "not applicable to direct/spectral backend" },
            "retained_backend":if cfg.arm=="k1-sampled"{"MatrixFreeKrylovImexLinear: fixed-L transported subspace"}else if cfg.arm=="reset-sampled"{"MatrixFreeKrylovImexLinear: default refresh at each prepare"}else{m.hist.as_ref().map_or("SparseDirectImexLinear: CSC/symbolic storage and last shift numeric state",|c|c.linear_kind_name)}})
        }
        State::Prepared(cache) => {
            json!({"same_workspace_and_backend":cfg.lifecycle=="reuse","retained_backend":"same PreparedSparseCache symbolic CSC/colouring/LU storage","numeric_history":"reset_numeric_state on successful cache return; no reuse call after prime failure",
            "retained_bytes":cache.retained_bytes(),"cache_prepare_ns":cache.prepare_ns(),"pattern_binding":"same immutable model-owned pattern for construction and both calls","operator_epoch":0,
            "pattern_rows":(0..m.n).map(|i|m.pat.row(i).to_vec()).collect::<Vec<_>>()})
        }
        State::Functional => {
            json!({"same_workspace_and_backend":false,"retained_backend":null,"numeric_history":"API-local workspace; caller reuse not claimed"})
        }
    };
    let prime = prime_data.as_ref().map(|p| p.payload());
    let prime_work_equal = prime_data.as_ref().map(|p| p.work == run.work);
    let allocations = if allocation {
        json!({"scope":"Rust GlobalAlloc volume/calls only; foreign allocator unmeasured; allocator binary not used for timing ratios",
        "model_setup":model_phase.allocation,"caller_setup":setup.allocation,"integration_api":run.integration.allocation,"post_output":run.output.allocation,"validation":validation_phase.allocation,
        "foreign_allocation_calls":null,"foreign_allocation_bytes":null,"peak_live_bytes":null})
    } else {
        Value::Null
    };
    let reuse_receipt = json!({"prime":prime,"prime_validation":prime_validation,"prime_state_bits_equal":reuse_equal,"prime_work_equal":prime_work_equal,
            "setup_amortization":"fresh: setup charged once; reuse: one recorded prime then measured second call with setup charged to prime",
            "prime_started_seconds":prime_started_seconds,"prime_finished_seconds":prime_finished_seconds,"measured_started_seconds":measured_started_seconds,"measured_finished_seconds":measured_finished_seconds,
            "timestamp_scope":"monotonic seconds from invocation validation; not durations used for performance ratios","prime_output_retained_during_measured_call":cfg.lifecycle=="reuse",
            "callback_timers_reset_before_each_call":cfg.mode=="callbacks","cache":cache_detail});
    Ok(
        json!({"schema":SCHEMA,"case":cfg.case,"arm":cfg.arm,"rtol":cfg.rtol,"q":cfg.q,"mode":cfg.mode,"lifecycle":cfg.lifecycle,
        "status":status,"message":run.message,"n":m.n,"T":m.tf,"requested_output_times":times,"actual_output_times":run.times,"states":run.states,
        "final_t":run.times.last(),"native_final_t":run.final_time,"attempts":run.attempts,"accepted":run.accepted,"rejected":run.rejected,"work":run.work,
        "validation":valid,"phases":phases,"solver_call_seconds":call_seconds,"solver_call_scope":"charged caller setup + integration API + requested materialization/history discard; excludes model, metadata, validation, JSON, process launch and stdout I/O",
        "callback_profile":callback_profile,"allocation_profile":allocations,"storage":run.storage,"api_receipt":run.receipt,"extra":run.extra,
        "reuse_receipt":reuse_receipt,
        "thread_contract":{"numerical_threads":1,"OMP_NUM_THREADS":std::env::var("OMP_NUM_THREADS").ok(),"OPENBLAS_NUM_THREADS":std::env::var("OPENBLAS_NUM_THREADS").ok(),"MKL_NUM_THREADS":std::env::var("MKL_NUM_THREADS").ok(),"RAYON_NUM_THREADS":std::env::var("RAYON_NUM_THREADS").ok()},
        "reference_projection":if cfg.q==2{"frozen endpoint rows only"}else{"frozen 12 requested rows"},
        "accuracy_computation":"external frozen-reference validator; nominal tolerance does not establish matched error",
        "timing_authority":"diagnostic_only_shared_host","cold_lifecycle_seconds":null,"process_cpu_seconds":null}),
    )
}

pub fn main(allocation_binary: bool) -> R<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("fixture") {
        let v = models::fixture(args.get(2).ok_or("case required")?, 0)?;
        println!("{}", serde_json::to_string(&v)?);
        return Ok(());
    }
    let result = (|| -> R<Value> {
        if args.get(1).map(String::as_str) != Some("run") || args.len() != 8 {
            return Err("usage: rdi_profile run CASE ARM RTOL Q plain|callbacks fresh|reuse; allocator entry mode=allocation; or fixture CASE".into());
        }
        let cfg = Config {
            case: args[2].clone(),
            arm: args[3].clone(),
            rtol: args[4].parse()?,
            q: args[5].parse()?,
            mode: args[6].clone(),
            lifecycle: args[7].clone(),
        };
        profile(&cfg, allocation_binary)
    })();
    let value = match result {
        Ok(v) => v,
        Err(e) => {
            json!({"schema":SCHEMA,"case":args.get(2),"arm":args.get(3),"mode":args.get(6),"lifecycle":args.get(7),"status":"typed_failure","message":e.to_string(),"allocation_profile":null})
        }
    };
    // Exactly one serialization of the trajectory object. The receipt append
    // and stdout write are excluded and stated explicitly.
    let start = Instant::now();
    let mut serialized = serde_json::to_string(&value)?;
    let seconds = start.elapsed().as_secs_f64();
    if serialized.pop() != Some('}') {
        return Err("profile output must be an object".into());
    }
    serialized.push_str(&format!(",\"serialization\":{{\"seconds\":{seconds:.17e},\"passes\":1,\"scope\":\"one serialization of body JSON; receipt append and stdout I/O excluded\"}}}}"));
    println!("{serialized}");
    Ok(())
}
