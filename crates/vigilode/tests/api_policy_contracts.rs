//! Actual execution and refusal contracts for the opt-in API policy.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters, sparse_direct::SparseLuPath};
use rodas5p_integrators::{
    AdaptiveStepConfig, DenseErrorControl, ImexRosenbrockConfig, ImexRosenbrockWorkspace,
    ImexSplitProblem, ImexStiffLinear, IntegrationMethod, InteriorSampling, OdeProblem,
    OutputSamplingPlan, OutputSchedule, integrate_adaptive_dense_observed_with_partial,
};
use vigilode::{
    Atol, CallbackError, DerivativeFallback, Dopri5, DriverWork, InteriorError, Jacobian, Options,
    OutputAccuracy, Problem, Rodas5p,
    api_policy::{
        ApiBackendAuthority, ApiCacheState, ApiFamily, ApiObserver, ApiPermissions, ApiPolicyError,
        ApiRefusal, ApiRequest, OutputRequest, execute_dopri5, execute_imex,
        execute_prepared_sparse, execute_rodas_facade, execute_rodas_sequential,
    },
    coloring::SparsityPattern,
    routing_a2::PreparedSparseCache,
};

fn options() -> Options {
    Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        h0: 0.02,
        max_steps: 2000,
        interior_error: InteriorError::Off,
        ..Options::default()
    }
}

fn permissions(derivatives: DerivativeFallback) -> ApiPermissions {
    ApiPermissions {
        derivatives,
        max_dense_dimension: 64,
        allow_matrix_free: false,
    }
}

fn request(output: OutputRequest<'_>) -> ApiRequest<'_> {
    ApiRequest {
        output,
        interior_error: InteriorError::Off,
        permissions: permissions(DerivativeFallback::ProvidedOnly),
    }
}

fn counted_decay(count: &Arc<AtomicUsize>) -> Problem {
    let count = Arc::clone(count);
    Problem::new(1, move |_, y, out| {
        count.fetch_add(1, Ordering::SeqCst);
        out[0] = -2.0 * y[0];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_, _, jac| {
        jac[0] = -2.0;
        Ok(())
    }))
    .autonomous()
}

#[test]
fn dopri_requested_samples_execute_the_real_dense_api_bitwise() {
    let count = Arc::new(AtomicUsize::new(0));
    let problem = counted_decay(&count);
    let times: Vec<_> = (0..=12).map(|k| k as f64 / 12.0).collect();
    let mut opts = options();
    // The typed request, not this legacy retention flag, controls output.
    opts.dense_output = true;
    let mut req = request(OutputRequest::RequestedSamples(&times));
    req.permissions = permissions(DerivativeFallback::Forbidden);
    let selected = execute_dopri5(&problem, (0.0, 1.0), &[1.0], &opts, &req).unwrap();
    let mut direct_options = opts.clone();
    direct_options.dense_output = false;
    let direct =
        Dopri5::solve_dense_observed(&problem, (0.0, 1.0), &[1.0], &direct_options, &times)
            .unwrap();
    assert!(selected.result.success);
    assert_eq!(selected.result.t, direct.t);
    assert_eq!(selected.result.y, direct.y);
    assert_eq!(selected.result.stats.counters, direct.stats.counters);
    assert_eq!(selected.result.stats.output_clipped_steps, 0);
    assert_eq!(selected.receipt.entry_point, "Dopri5::solve_dense_observed");
    assert_eq!(selected.receipt.observer, ApiObserver::DopriQuartic);
    assert_eq!(
        selected.receipt.backend_authority,
        ApiBackendAuthority::RhsOnly
    );
    assert_eq!(selected.receipt.input_options_dense_output, Some(true));
    assert_eq!(selected.receipt.executed_options_dense_output, Some(false));
    assert_eq!(
        selected.receipt.accuracy,
        OutputAccuracy::EndpointEstimateWithUncheckedInterior
    );
    let endpoint = execute_dopri5(
        &problem,
        (0.0, 1.0),
        &[1.0],
        &options(),
        &request(OutputRequest::Endpoints),
    )
    .unwrap();
    assert_eq!(endpoint.result.final_state, selected.result.final_state);
    assert_eq!(
        endpoint.result.stats.counters,
        selected.result.stats.counters
    );
}

#[test]
fn unsupported_dopri_retention_and_controls_make_zero_callbacks() {
    let count = Arc::new(AtomicUsize::new(0));
    let problem = counted_decay(&count);
    let opts = options();
    let err = execute_dopri5(
        &problem,
        (0.0, 1.0),
        &[1.0],
        &opts,
        &request(OutputRequest::RetainedContinuous),
    )
    .unwrap_err();
    assert!(matches!(
        err,
        ApiPolicyError::Unsupported(ApiRefusal::OutputUnsupported {
            family: ApiFamily::Dopri5,
            ..
        })
    ));
    let times = [0.0, 0.5, 1.0];
    let mut req = request(OutputRequest::RequestedSamples(&times));
    req.interior_error = InteriorError::WFilteredEnforce;
    let err = execute_dopri5(&problem, (0.0, 1.0), &[1.0], &opts, &req).unwrap_err();
    assert!(matches!(
        err,
        ApiPolicyError::Unsupported(ApiRefusal::InteriorControlUnsupported { .. })
    ));
    let mut contradictory = opts;
    contradictory.interior_error = InteriorError::WFilteredEnforce;
    let err = execute_dopri5(
        &problem,
        (0.0, 1.0),
        &[1.0],
        &contradictory,
        &request(OutputRequest::Endpoints),
    )
    .unwrap_err();
    assert!(matches!(
        err,
        ApiPolicyError::Unsupported(ApiRefusal::ConflictingInteriorControl)
    ));
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

struct DiagonalLinear {
    shift: f64,
    calls: usize,
}
impl DiagonalLinear {
    fn new() -> Self {
        Self {
            shift: 0.0,
            calls: 0,
        }
    }
}
impl ImexStiffLinear for DiagonalLinear {
    fn dimension(&self) -> usize {
        1
    }
    fn apply_l(
        &mut self,
        _: f64,
        y: &[f64],
        out: &mut [f64],
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.calls += 1;
        c.jvp_calls += 1;
        c.jvp_vectors += 1;
        c.linear_matvecs += 1;
        c.linear_matvec_vectors += 1;
        out[0] = -2.0 * y[0];
        Ok(())
    }
    fn prepare_shifted(&mut self, _: f64, shift: f64, _: &mut WorkCounters) -> CoreResult<()> {
        self.shift = shift;
        Ok(())
    }
    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        out: &mut [f64],
        _: f64,
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        out[0] = rhs[0] / (1.0 + 2.0 * self.shift);
        c.linear_solves += 1;
        c.direct_solve_calls += 1;
        Ok(())
    }
}

#[test]
fn imex_sampled_retained_and_endpoints_use_existing_apis_without_mesh_changes() {
    let problem = ImexSplitProblem::new(
        "decay",
        1,
        true,
        Arc::new(|_, _, out| {
            out[0] = 0.0;
            Ok(())
        }),
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-10,
        initial_step: 0.02,
        max_attempts: 2000,
        ..AdaptiveStepConfig::default()
    };
    let config = ImexRosenbrockConfig::default();
    let times: Vec<_> = (0..=12).map(|k| k as f64 / 12.0).collect();
    let mut ws = ImexRosenbrockWorkspace::new(1).unwrap();
    let mut linear = DiagonalLinear::new();
    let mut req = request(OutputRequest::RequestedSamples(&times));
    req.permissions = permissions(DerivativeFallback::Forbidden);
    let sampled = execute_imex(
        &mut ws,
        &problem,
        &mut linear,
        (0.0, 1.0),
        &[1.0],
        &adaptive,
        &config,
        &req,
    )
    .unwrap();
    req.output = OutputRequest::RetainedContinuous;
    let retained = execute_imex(
        &mut ws,
        &problem,
        &mut linear,
        (0.0, 1.0),
        &[1.0],
        &adaptive,
        &config,
        &req,
    )
    .unwrap();
    req.output = OutputRequest::Endpoints;
    let endpoint = execute_imex(
        &mut ws,
        &problem,
        &mut linear,
        (0.0, 1.0),
        &[1.0],
        &adaptive,
        &config,
        &req,
    )
    .unwrap();
    assert!(sampled.result.run.observed.success);
    assert!(sampled.result.segments.is_none());
    assert!(sampled.result.sampling.is_some());
    let segments = retained.result.segments.as_ref().unwrap();
    for (&t, row) in times.iter().zip(&sampled.result.run.observed.y) {
        let mut value = [0.0];
        segments.evaluate_into(t, &mut value).unwrap();
        assert_eq!(value.as_slice(), row);
    }
    assert_eq!(sampled.result.run.attempts, retained.result.run.attempts);
    assert_eq!(
        sampled.result.run.observed.counters,
        retained.result.run.observed.counters
    );
    assert_eq!(
        sampled.result.run.observed.counters,
        endpoint.result.run.observed.counters
    );
    assert_eq!(sampled.result.run.observed.output_clipped_steps, 0);
    assert_eq!(endpoint.receipt.observer, ApiObserver::Endpoints);
    assert_eq!(
        sampled.receipt.backend_authority,
        ApiBackendAuthority::DeclaredSplitOperator
    );
    // A direct native call is the executable oracle, not a receipt string.
    let mut ws2 = ImexRosenbrockWorkspace::new(1).unwrap();
    let mut linear2 = DiagonalLinear::new();
    let (direct, _) = ws2
        .integrate_sampled_dense_observed(
            &problem,
            &mut linear2,
            (0.0, 1.0),
            &[1.0],
            &adaptive,
            &OutputSchedule::new(times).unwrap(),
            &config,
        )
        .unwrap();
    assert_eq!(direct.observed.y, sampled.result.run.observed.y);
    assert_eq!(
        direct.observed.counters,
        sampled.result.run.observed.counters
    );
}

#[test]
fn imex_unsupported_control_precedes_operator_callbacks() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = Arc::clone(&count);
    let problem = ImexSplitProblem::new(
        "counted",
        1,
        true,
        Arc::new(move |_, _, out| {
            calls.fetch_add(1, Ordering::SeqCst);
            out[0] = 0.0;
            Ok(())
        }),
    )
    .unwrap();
    let mut req = request(OutputRequest::RetainedContinuous);
    req.interior_error = InteriorError::WFilteredEnforce;
    let mut ws = ImexRosenbrockWorkspace::new(1).unwrap();
    let mut linear = DiagonalLinear::new();
    let error = execute_imex(
        &mut ws,
        &problem,
        &mut linear,
        (0.0, 1.0),
        &[1.0],
        &AdaptiveStepConfig::default(),
        &ImexRosenbrockConfig::default(),
        &req,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        ApiPolicyError::Unsupported(ApiRefusal::InteriorControlUnsupported { .. })
    ));
    assert_eq!(count.load(Ordering::SeqCst), 0);
    assert_eq!(linear.calls, 0);
}

#[test]
fn sequential_requested_sampler_matches_native_and_retains_no_segments() {
    let count = Arc::new(AtomicUsize::new(0));
    let problem = counted_decay(&count);
    let opts = options();
    let times = [0.0, 0.123, 0.55, 1.0];
    let selected = execute_rodas_sequential(
        &problem,
        (0.0, 1.0),
        &[1.0],
        &opts,
        &request(OutputRequest::RequestedSamples(&times)),
    )
    .unwrap();
    let native = OdeProblem::new(
        "decay",
        1,
        Arc::new(|_, y, out| {
            out[0] = -2.0 * y[0];
            Ok(())
        }),
        None,
        Some(Arc::new(|_, _| DenseMatrix::new(1, 1, vec![-2.0]))),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: opts.rtol,
        atol: 1e-10,
        initial_step: opts.h0,
        max_attempts: opts.max_steps,
        ..AdaptiveStepConfig::default()
    };
    let (direct, _, _) = integrate_adaptive_dense_observed_with_partial(
        &native,
        (0.0, 1.0),
        &[1.0],
        IntegrationMethod::Sequential,
        None,
        None,
        &adaptive,
        &OutputSamplingPlan::dense(OutputSchedule::new(times.to_vec()).unwrap()),
        DenseErrorControl::Off,
        InteriorSampling::EveryStep,
    )
    .unwrap();
    assert!(selected.result.run.observed.success);
    assert!(selected.result.segments.is_none());
    assert_eq!(selected.result.run.observed.t, direct.observed.t);
    assert_eq!(selected.result.run.observed.y, direct.observed.y);
    assert_eq!(
        selected.result.run.observed.counters,
        direct.observed.counters
    );
    let retained = execute_rodas_sequential(
        &problem,
        (0.0, 1.0),
        &[1.0],
        &opts,
        &request(OutputRequest::RetainedContinuous),
    )
    .unwrap();
    assert!(!retained.result.segments.as_ref().unwrap().is_empty());
    assert_eq!(
        selected.result.run.observed.counters,
        retained.result.run.observed.counters
    );
}

#[test]
fn general_facade_wfiltered_is_executed_and_matches_direct_facade() {
    let count = Arc::new(AtomicUsize::new(0));
    let problem = counted_decay(&count);
    let mut opts = options();
    opts.interior_error = InteriorError::WFilteredEnforce;
    let mut req = request(OutputRequest::RetainedContinuous);
    req.interior_error = InteriorError::WFilteredEnforce;
    let selected = execute_rodas_facade(&problem, (0.0, 1.0), &[1.0], &opts, &req).unwrap();
    assert!(selected.result.is_success());
    let mut native_opts = opts.clone();
    native_opts.dense_output = true;
    let direct = Rodas5p::solve(&problem, (0.0, 1.0), &[1.0], &native_opts).unwrap();
    assert_eq!(selected.result.t, direct.t);
    assert_eq!(selected.result.y, direct.y);
    assert_eq!(selected.result.stats.counters, direct.stats.counters);
    let DriverWork::FastDense { interior, .. } = &selected.result.stats.driver_work else {
        panic!("actual fast dense route required")
    };
    assert!(interior.rhs_calls > 0);
    assert!(interior.back_solves > 0);
    assert_eq!(interior.rhs_calls, interior.back_solves);
    assert_eq!(
        selected.receipt.interior_error,
        InteriorError::WFilteredEnforce
    );
    assert_eq!(
        selected.receipt.accuracy,
        OutputAccuracy::EndpointAndInteriorLocalEstimates
    );
    assert_eq!(
        selected.receipt.native_entry_point,
        "integrate_rodas5p_fast_dense_observed"
    );
    println!(
        "actual general-facade WFiltered rhs={} backsolves={}",
        interior.rhs_calls, interior.back_solves
    );
}

#[test]
fn prepared_sparse_refuses_unsupported_control_before_callbacks_and_cache_take() {
    let count = Arc::new(AtomicUsize::new(0));
    let rhs_calls = Arc::clone(&count);
    let jvp_calls = Arc::clone(&count);
    let pattern = SparsityPattern::from_rows(1, &[vec![0]]).unwrap();
    let problem = Problem::new(1, move |_, y, out| {
        rhs_calls.fetch_add(1, Ordering::SeqCst);
        out[0] = -2.0 * y[0];
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(
        pattern.clone(),
        move |_, _, v, out| {
            jvp_calls.fetch_add(1, Ordering::SeqCst);
            out[0] = -2.0 * v[0];
            Ok(())
        },
    ))
    .autonomous();
    let mut cache = PreparedSparseCache::new(&pattern, SparseLuPath::FlopThreshold).unwrap();
    for control in [InteriorError::WFilteredEnforce, InteriorError::Enforce] {
        let mut opts = options();
        opts.interior_error = control;
        let mut req = request(OutputRequest::RetainedContinuous);
        req.interior_error = control;
        let error = execute_prepared_sparse(&mut cache, &problem, (0.0, 1.0), &[1.0], &opts, &req)
            .unwrap_err();
        assert!(matches!(
            error,
            ApiPolicyError::Unsupported(ApiRefusal::InteriorControlUnsupported {
                family: ApiFamily::PreparedSparse,
                ..
            })
        ));
    }
    let times = [0.0, 0.5, 1.0];
    let error = execute_prepared_sparse(
        &mut cache,
        &problem,
        (0.0, 1.0),
        &[1.0],
        &options(),
        &request(OutputRequest::RequestedSamples(&times)),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        ApiPolicyError::Unsupported(ApiRefusal::OutputUnsupported { .. })
    ));
    assert_eq!(count.load(Ordering::SeqCst), 0);
    // Successful execution on the same cache proves prior refusals did not take it.
    let run = execute_prepared_sparse(
        &mut cache,
        &problem,
        (0.0, 1.0),
        &[1.0],
        &options(),
        &request(OutputRequest::RetainedContinuous),
    )
    .unwrap();
    assert!(run.result.is_success());
    assert_eq!(run.receipt.cache, ApiCacheState::CallerProvided);
    assert_eq!(
        run.receipt.accuracy,
        OutputAccuracy::EndpointEstimateWithUncheckedInterior
    );
    assert_eq!(
        run.receipt.native_entry_point,
        "integrate_rodas5p_fast_client_dense_observed"
    );
    assert_eq!(run.result.stats.options.interior_error, InteriorError::Off);
    assert!(count.load(Ordering::SeqCst) > 0);
}

#[test]
fn unauthorized_derivatives_and_dense_assembly_are_refused_before_callbacks() {
    let count = Arc::new(AtomicUsize::new(0));
    let problem = counted_decay(&count);
    let mut req = request(OutputRequest::Endpoints);
    req.permissions.derivatives = DerivativeFallback::Forbidden;
    assert!(matches!(
        execute_rodas_facade(&problem, (0.0, 1.0), &[1.0], &options(), &req),
        Err(ApiPolicyError::Unsupported(
            ApiRefusal::DerivativesForbidden
        ))
    ));
    let rhs_calls = Arc::clone(&count);
    let jvp_calls = Arc::clone(&count);
    let bare = Problem::new(1, move |_, y, out| {
        rhs_calls.fetch_add(1, Ordering::SeqCst);
        out[0] = -2.0 * y[0];
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_, _, v, out| {
        jvp_calls.fetch_add(1, Ordering::SeqCst);
        out[0] = -2.0 * v[0];
        Ok(())
    }))
    .autonomous();
    assert!(matches!(
        execute_rodas_sequential(
            &bare,
            (0.0, 1.0),
            &[1.0],
            &options(),
            &request(OutputRequest::Endpoints)
        ),
        Err(ApiPolicyError::Unsupported(
            ApiRefusal::DenseAssemblyFromBareJvp
        ))
    ));
    let nonautonomous = Problem::new(1, |_, _, out| {
        out[0] = 1.0;
        Ok(())
    })
    .jacobian(Jacobian::dense(|_, _, jac| {
        jac[0] = 0.0;
        Ok(())
    }));
    assert!(matches!(
        execute_rodas_facade(
            &nonautonomous,
            (0.0, 1.0),
            &[0.0],
            &options(),
            &request(OutputRequest::Endpoints)
        ),
        Err(ApiPolicyError::Unsupported(
            ApiRefusal::MissingTimeDerivative
        ))
    ));
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn failed_native_runs_preserve_status_work_and_partial_state() {
    let count = Arc::new(AtomicUsize::new(0));
    let problem = counted_decay(&count);
    let mut opts = options();
    opts.max_steps = 1;
    opts.h0 = 0.001;
    let req = request(OutputRequest::Endpoints);
    let explicit = execute_dopri5(&problem, (0.0, 10.0), &[1.0], &opts, &req).unwrap();
    assert!(!explicit.result.success);
    assert!(explicit.result.final_time < 10.0);
    assert!(explicit.result.stats.counters.rhs_calls > 0);
    let sequential = execute_rodas_sequential(&problem, (0.0, 10.0), &[1.0], &opts, &req).unwrap();
    assert!(!sequential.result.run.observed.success);
    let partial = sequential.result.partial.unwrap();
    assert!(partial.t < 10.0);
    assert!(partial.y[0].is_finite());
    assert!(sequential.result.run.observed.counters.rhs_calls > 0);
    let implicit = execute_rodas_facade(&problem, (0.0, 10.0), &[1.0], &opts, &req).unwrap();
    assert!(!implicit.result.is_success());
    assert!(implicit.result.final_state().unwrap()[0].is_finite());
}

#[test]
fn step_landings_remain_an_explicit_different_observation_contract() {
    let count = Arc::new(AtomicUsize::new(0));
    let problem = counted_decay(&count);
    let times = [0.0, 0.0001, 0.0002, 0.01, 1.0];
    let selected = execute_dopri5(
        &problem,
        (0.0, 1.0),
        &[1.0],
        &options(),
        &request(OutputRequest::StepLandings(&times)),
    )
    .unwrap();
    let direct = Dopri5::solve_observed(&problem, (0.0, 1.0), &[1.0], &options(), &times).unwrap();
    assert_eq!(selected.result.y, direct.y);
    assert_eq!(selected.result.stats.counters, direct.stats.counters);
    assert!(selected.receipt.output_can_clip_steps);
    assert!(selected.result.stats.output_clipped_steps > 0);
    assert_eq!(selected.receipt.observer, ApiObserver::StepLandings);
}

#[test]
fn sequential_nonband_sparse_provider_has_typed_refusal_before_callbacks() {
    let calls = Arc::new(AtomicUsize::new(0));
    let rhs_calls = Arc::clone(&calls);
    let jvp_calls = Arc::clone(&calls);
    let pattern = SparsityPattern::from_rows(3, &[vec![0, 2], vec![1], vec![2]]).unwrap();
    assert!(!pattern.is_banded());
    let problem = Problem::new(3, move |_, y, out| {
        rhs_calls.fetch_add(1, Ordering::SeqCst);
        for (o, v) in out.iter_mut().zip(y) {
            *o = -2.0 * v;
        }
        out[0] += 0.1 * y[2];
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_, _, v, out| {
        jvp_calls.fetch_add(1, Ordering::SeqCst);
        for (o, x) in out.iter_mut().zip(v) {
            *o = -2.0 * x;
        }
        out[0] += 0.1 * v[2];
        Ok(())
    }))
    .autonomous();
    for control in [InteriorError::Off, InteriorError::WFilteredEnforce] {
        let mut opts = options();
        opts.interior_error = control;
        let mut req = request(OutputRequest::RetainedContinuous);
        req.interior_error = control;
        assert!(matches!(
            execute_rodas_sequential(&problem, (0.0, 1.0), &[1.0; 3], &opts, &req),
            Err(ApiPolicyError::Unsupported(
                ApiRefusal::SequentialNeedsExplicitJacobian
            ))
        ));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
