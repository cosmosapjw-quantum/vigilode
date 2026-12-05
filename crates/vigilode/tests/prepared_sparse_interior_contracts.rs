//! Prepared-sparse interior accuracy and client-ownership contracts.
use rodas5p_core::SparseLuPath;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::{Atol, CallbackError, InteriorError, Jacobian, Options, Problem};

fn options(mode: InteriorError, rtol: f64) -> Options {
    Options {
        rtol,
        atol: Atol::Scalar(0.01 * rtol),
        h0: 1.0e-3,
        max_steps: 100_000,
        dense_output: true,
        interior_error: mode,
        ..Options::default()
    }
}
fn pr(mu: f64) -> (Problem, SparsityPattern) {
    let pattern = SparsityPattern::from_rows(1, &[vec![0]]).unwrap();
    let p = Problem::new(1, move |t, y, out| {
        let v = y[0] - t.sin();
        out[0] = -1.0e5 * v + t.cos() + mu * v * v;
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(
        pattern.clone(),
        move |t, y, v, out| {
            out[0] = (-1.0e5 + 2.0 * mu * (y[0] - t.sin())) * v[0];
            Ok(())
        },
    ))
    .time_derivative(move |t, y, out| {
        out[0] = 1.0e5 * t.cos() - t.sin() - 2.0 * mu * (y[0] - t.sin()) * t.cos();
        Ok(())
    });
    (p, pattern)
}
#[test]
fn prepared_wfiltered_controls_manufactured_dense_error() {
    let (p, pat) = pr(0.0);
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let opts = options(InteriorError::WFilteredEnforce, 1.0e-6);
    let sol = cache.solve(&p, (0.0, 2.0), &[0.0], &opts).unwrap();
    assert!(sol.is_success());
    let mut worst = 0.0_f64;
    for k in 0..=200 {
        let t = k as f64 * 0.01;
        let err = (sol.at(t).unwrap()[0] - t.sin()).abs() / (1.0e-8 + 1.0e-6 * t.sin().abs());
        worst = worst.max(err);
    }
    println!(
        "prepared WFiltered PR worst={worst} accepted={} attempts={} counters={:?}",
        sol.stats.accepted_steps, sol.stats.attempts, sol.stats.counters
    );
    assert!(
        worst <= 2.0,
        "requested WFiltered interior control was not honored: {worst}"
    );
}
#[test]
fn unsupported_enforce_refuses_before_callbacks_and_preserves_cache() {
    let n = Arc::new(AtomicUsize::new(0));
    let calls = Arc::clone(&n);
    let pat = SparsityPattern::from_rows(1, &[vec![0]]).unwrap();
    let p = Problem::new(1, move |_, y, out| {
        calls.fetch_add(1, Ordering::SeqCst);
        out[0] = -y[0];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), |_, _, v, out| {
        out[0] = -v[0];
        Ok(())
    }))
    .autonomous();
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let r = cache.solve(
        &p,
        (0.0, 1.0),
        &[1.0],
        &options(InteriorError::Enforce, 1.0e-6),
    );
    assert!(r.is_err(), "unsupported Enforce was silently executed");
    assert_eq!(n.load(Ordering::SeqCst), 0);
    assert!(
        cache
            .solve(&p, (0.0, 1.0), &[1.0], &options(InteriorError::Off, 1.0e-6))
            .unwrap()
            .is_success()
    );
}
#[test]
fn malformed_input_does_not_consume_prepared_cache() {
    let (p, pat) = pr(0.0);
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let opts = options(InteriorError::Off, 1.0e-6);
    assert!(cache.solve(&p, (0.0, 2.0), &[], &opts).is_err());
    let after = cache.solve(&p, (0.0, 2.0), &[0.0], &opts);
    assert!(after.is_ok(), "input failure consumed cache: {after:?}");
    assert!(after.unwrap().is_success());
}

fn interior(sol: &vigilode::Solution) -> &vigilode::FastInteriorRecord {
    let vigilode::DriverWork::SparseClientDense {
        interior, segments, ..
    } = &sol.stats.driver_work
    else {
        panic!(
            "actual sparse dense interior receipt required: {:?}",
            sol.stats.driver_work
        )
    };
    assert_eq!(*segments, sol.stats.accepted_steps);
    interior
}
fn assert_ledger(sol: &vigilode::Solution) {
    let w = interior(sol);
    let s = &sol.stats;
    let c = &s.counters;
    assert_eq!(s.accepted_steps + s.rejected_steps, s.attempts);
    assert_eq!(w.samples, s.accepted_steps as u64 + w.interior_rejections);
    assert_eq!(w.samples, w.rhs_calls);
    assert_eq!(w.samples, w.back_solves);
    assert_eq!(c.linear_solves, 8 * s.attempts as u64 + w.back_solves);
    assert_eq!(c.direct_solve_calls, c.linear_solves);
    assert_eq!(c.direct_factorizations, s.attempts as u64);
    assert!(c.jacobian_builds <= s.attempts as u64);
    assert!(w.max_estimate <= 1.0);
}
fn error_grid(sol: &vigilode::Solution, rtol: f64) -> (f64, f64, f64) {
    let (mut abs, mut norm) = (0.0_f64, 0.0_f64);
    for k in 0..=200 {
        let t = k as f64 * 0.01;
        let err = (sol.at(t).unwrap()[0] - t.sin()).abs();
        abs = abs.max(err);
        norm = norm.max(err / (0.01 * rtol + rtol * t.sin().abs()));
    }
    let endpoint = (sol.at(2.0).unwrap()[0] - 2.0_f64.sin()).abs();
    (abs, norm, endpoint)
}
#[test]
fn tolerance_sweep_and_dense_reference_separate_endpoint_and_interior() {
    let (p, pat) = pr(0.0);
    let dense = Problem::new(1, |t, y, out| {
        out[0] = -1.0e5 * (y[0] - t.sin()) + t.cos();
        Ok(())
    })
    .jacobian(Jacobian::dense(|_, _, j| {
        j[0] = -1.0e5;
        Ok(())
    }))
    .time_derivative(|t, _, out| {
        out[0] = 1.0e5 * t.cos() - t.sin();
        Ok(())
    });
    let mut previous_abs = f64::INFINITY;
    for rtol in [1.0e-4, 1.0e-6, 1.0e-8] {
        let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
        let mut rows = Vec::new();
        for mode in [InteriorError::Off, InteriorError::WFilteredEnforce] {
            let opts = options(mode, rtol);
            let sol = cache.solve(&p, (0.0, 2.0), &[0.0], &opts).unwrap();
            assert!(sol.is_success());
            let (abs, norm, endpoint) = error_grid(&sol, rtol);
            if mode == InteriorError::WFilteredEnforce {
                assert_ledger(&sol);
                assert!(norm <= 2.0);
                assert!(abs < previous_abs);
                previous_abs = abs;
                let reference =
                    vigilode::Rodas5p::solve(&dense, (0.0, 2.0), &[0.0], &opts).unwrap();
                for k in 0..=200 {
                    let t = k as f64 * 0.01;
                    assert!((sol.at(t).unwrap()[0] - reference.at(t).unwrap()[0]).abs() < 2.0e-11);
                }
                assert_eq!(sol.stats.accepted_steps, reference.stats.accepted_steps);
                assert_eq!(
                    sol.stats.counters.linear_solves,
                    reference.stats.counters.linear_solves
                );
            }
            rows.push(serde_json::json!({"mode":format!("{mode:?}"),"rtol":rtol,
                "max_absolute_dense_error":abs,"max_normalized_dense_error":norm,
                "absolute_endpoint_error":endpoint,"accepted":sol.stats.accepted_steps,
                "attempts":sol.stats.attempts,"rhs":sol.stats.counters.rhs_calls,
                "linear_solves":sol.stats.counters.linear_solves,"factorizations":sol.stats.counters.direct_factorizations,
                "driver_work":sol.stats.driver_work}));
        }
        println!("C8_PR_SWEEP {}", serde_json::to_string(&rows).unwrap());
    }
}
#[test]
fn nonlinear_interior_rejections_change_acceptance_and_keep_exact_work() {
    let (p, pat) = pr(1.0e5);
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let mut opts = options(InteriorError::WFilteredEnforce, 1.0e-6);
    opts.h0 = 0.1;
    let sol = cache.solve(&p, (0.0, 2.0), &[0.0], &opts).unwrap();
    assert!(sol.is_success());
    assert_ledger(&sol);
    assert!(interior(&sol).interior_rejections > 0);
    println!(
        "C8_NONLINEAR_REJECTION {}",
        serde_json::json!({"h0":opts.h0,"interior":interior(&sol),
        "accepted":sol.stats.accepted_steps,"attempts":sol.stats.attempts,"rejected":sol.stats.rejected_steps,
        "dense_error":error_grid(&sol,1.0e-6)})
    );
}
#[test]
fn scalar_and_uniform_vector_atol_are_bit_identical() {
    let (p, pat) = pr(0.0);
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let scalar = options(InteriorError::WFilteredEnforce, 1.0e-6);
    let mut vector = scalar.clone();
    vector.atol = Atol::Vector(vec![1.0e-8]);
    let a = cache.solve(&p, (0.0, 2.0), &[0.0], &scalar).unwrap();
    let b = cache.solve(&p, (0.0, 2.0), &[0.0], &vector).unwrap();
    assert_eq!(
        a.t.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
        b.t.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
    );
    assert_eq!(
        a.y.iter()
            .flatten()
            .map(|x| x.to_bits())
            .collect::<Vec<_>>(),
        b.y.iter()
            .flatten()
            .map(|x| x.to_bits())
            .collect::<Vec<_>>()
    );
    assert_eq!(a.stats.counters, b.stats.counters);
    assert_eq!(a.stats.driver_work, b.stats.driver_work);
}
#[test]
fn zero_scale_component_and_empty_span() {
    let pat = SparsityPattern::from_rows(2, &[vec![0], vec![1]]).unwrap();
    let p = Problem::new(2, |_, y, out| {
        out[0] = -y[0];
        out[1] = 0.0;
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), |_, _, v, out| {
        out[0] = -v[0];
        out[1] = 0.0;
        Ok(())
    }))
    .autonomous();
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let mut opts = options(InteriorError::WFilteredEnforce, 1.0e-6);
    opts.atol = Atol::Vector(vec![0.0, 0.0]);
    let sol = cache.solve(&p, (0.0, 1.0), &[1.0, 0.0], &opts).unwrap();
    assert!(sol.is_success());
    assert_ledger(&sol);
    assert_eq!(sol.at(0.5).unwrap()[1].to_bits(), 0.0f64.to_bits());
    assert!((sol.at(1.0).unwrap()[0] - (-1.0f64).exp()).abs() < 1.0e-6);
    let empty = cache.solve(&p, (2.0, 2.0), &[1.0, 0.0], &opts).unwrap();
    assert!(empty.is_success());
    assert_eq!(empty.stats.attempts, 0);
    assert_eq!(interior(&empty).samples, 0);
    assert_eq!(empty.stats.counters.rhs_calls, 0);
    assert_eq!(empty.at(2.0).unwrap(), vec![1.0, 0.0]);
}
#[test]
fn runtime_driver_error_returns_symbolic_client_for_next_problem() {
    // Pattern forces different colours for columns 0 and 1, but row 1
    // lacks column 0. A nonzero JVP in row 1 from colour 0 is invalid.
    let pat = SparsityPattern::from_rows(2, &[vec![0, 1], vec![1]]).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let jc = Arc::clone(&calls);
    let bad = Problem::new(2, |_, y, out| {
        out[0] = -y[0] + 0.1 * y[1];
        out[1] = y[0] - 2.0 * y[1];
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), move |_, _, v, out| {
        jc.fetch_add(1, Ordering::SeqCst);
        out[0] = -v[0] + 0.1 * v[1];
        out[1] = v[0] - 2.0 * v[1];
        Ok(())
    }))
    .autonomous();
    let good = Problem::new(2, |_, y, out| {
        out[0] = -y[0] + 0.1 * y[1];
        out[1] = -2.0 * y[1];
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), |_, _, v, out| {
        out[0] = -v[0] + 0.1 * v[1];
        out[1] = -2.0 * v[1];
        Ok(())
    }))
    .autonomous();
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let opts = options(InteriorError::WFilteredEnforce, 1.0e-6);
    let err = cache.solve(&bad, (0.0, 1.0), &[1.0, 1.0], &opts);
    assert!(
        matches!(err, Err(vigilode::SolveError::Driver(_))),
        "{err:?}"
    );
    assert!(calls.load(Ordering::SeqCst) > 0);
    let recovered = cache.solve(&good, (0.0, 1.0), &[1.0, 1.0], &opts).unwrap();
    assert!(recovered.is_success());
}
#[test]
fn midpoint_fatal_callback_preserves_partial_and_reusable_cache() {
    let pat = SparsityPattern::from_rows(1, &[vec![0]]).unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let calls = Arc::clone(&count);
    let p = Problem::new(1, move |_, y, out| {
        let call = calls.fetch_add(1, Ordering::SeqCst) + 1;
        if call == 9 {
            return Err(CallbackError::Fatal("midpoint witness".into()));
        }
        out[0] = -y[0];
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), |_, _, v, out| {
        out[0] = -v[0];
        Ok(())
    }))
    .autonomous();
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let opts = options(InteriorError::WFilteredEnforce, 1.0e-6);
    let failed = cache.solve(&p, (0.0, 1.0), &[1.0], &opts).unwrap();
    assert!(!failed.is_success());
    assert_eq!(failed.stats.accepted_steps, 0);
    assert_eq!(failed.stats.rejected_steps, 1);
    assert_eq!(failed.t, vec![0.0]);
    assert!(failed.at(0.5).is_none());
    assert!(failed.stats.stop.is_some());
    let w = interior(&failed);
    assert_eq!(w.rhs_calls, 1);
    assert_eq!(w.back_solves, 0);
    assert_eq!(w.samples, 0);
    assert_eq!(count.load(Ordering::SeqCst), 9);
    assert_eq!(failed.stats.counters.linear_solves, 8);
    let recovered = cache.solve(&p, (0.0, 1.0), &[1.0], &opts).unwrap();
    assert!(recovered.is_success());
}
#[test]
fn max_steps_partial_retains_only_accepted_dense_prefix() {
    let (p, pat) = pr(0.0);
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let mut opts = options(InteriorError::WFilteredEnforce, 1.0e-6);
    opts.max_steps = 1;
    let sol = cache.solve(&p, (0.0, 2.0), &[0.0], &opts).unwrap();
    assert!(!sol.is_success());
    assert_eq!(sol.stats.attempts, 1);
    assert_eq!(sol.stats.accepted_steps, 1);
    assert_eq!(interior(&sol).samples, 1);
    assert!(sol.at(2.0).is_none());
    opts.max_steps = 100_000;
    assert!(
        cache
            .solve(&p, (0.0, 2.0), &[0.0], &opts)
            .unwrap()
            .is_success()
    );
}
#[test]
fn policy_wrapper_admits_actual_wfiltered_and_matches_direct() {
    use vigilode::api_policy::*;
    let (p, pat) = pr(0.0);
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let opts = options(InteriorError::WFilteredEnforce, 1.0e-6);
    let req = ApiRequest {
        output: OutputRequest::RetainedContinuous,
        interior_error: InteriorError::WFilteredEnforce,
        permissions: ApiPermissions {
            derivatives: vigilode::DerivativeFallback::ProvidedOnly,
            max_dense_dimension: 0,
            allow_matrix_free: false,
        },
    };
    let selected =
        execute_prepared_sparse(&mut cache, &p, (0.0, 2.0), &[0.0], &opts, &req).unwrap();
    let direct = cache.solve(&p, (0.0, 2.0), &[0.0], &opts).unwrap();
    assert_eq!(selected.result.t, direct.t);
    assert_eq!(selected.result.y, direct.y);
    assert_eq!(selected.result.stats.counters, direct.stats.counters);
    assert_eq!(
        selected.receipt.native_entry_point,
        "integrate_rodas5p_fast_client_dense_observed_with_interior"
    );
    assert_eq!(
        selected.receipt.accuracy,
        vigilode::OutputAccuracy::EndpointAndInteriorLocalEstimates
    );
    assert!(interior(&selected.result).samples > 0);
}
#[test]
fn quartic_extension_has_fifth_order_local_error_on_manufactured_quintic() {
    let pat = SparsityPattern::from_rows(1, &[vec![0]]).unwrap();
    let p = Problem::new(1, |t, _, out| {
        out[0] = 5.0 * t.powi(4);
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), |_, _, _, out| {
        out[0] = 0.0;
        Ok(())
    }))
    .time_derivative(|t, _, out| {
        out[0] = 20.0 * t.powi(3);
        Ok(())
    });
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let mut errors = Vec::new();
    for h in [0.4_f64, 0.2, 0.1] {
        let mut opts = options(InteriorError::WFilteredEnforce, 1.0);
        opts.atol = Atol::Scalar(1.0);
        opts.h0 = h;
        opts.max_steps = 1;
        let sol = cache.solve(&p, (0.0, h), &[0.0], &opts).unwrap();
        assert!(sol.is_success());
        assert_eq!(sol.stats.accepted_steps, 1);
        let t = 0.37 * h;
        errors.push((sol.at(t).unwrap()[0] - t.powi(5)).abs());
    }
    let orders: Vec<_> = errors.windows(2).map(|w| (w[0] / w[1]).log2()).collect();
    assert!(
        orders.iter().all(|p| *p > 4.9 && *p < 5.1),
        "{errors:?} {orders:?}"
    );
    println!(
        "C8_QUINTIC_LOCAL {}",
        serde_json::json!({"steps":[0.4,0.2,0.1],"errors":errors,"local_orders":orders,
        "scope":"single-step quartic interpolation local order, not global order or G0"})
    );
}

#[test]
fn separable_dense_router_refuses_unsupported_control_before_callbacks() {
    use vigilode::routing_a3::{
        A3SelectedArm, CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace,
    };
    use vigilode::spatial::{DiffusionGrid, SpatialRows};
    let grid = DiffusionGrid::periodic_box::<2>([4, 4], [1.0, 1.0], [0.03, 0.03]).unwrap();
    let n = grid.dimension();
    let count = Arc::new(AtomicUsize::new(0));
    let rhs = Arc::clone(&count);
    let jvp = Arc::clone(&count);
    let g1 = grid.clone();
    let g2 = grid.clone();
    let p = Problem::new(n, move |_, y, out| {
        rhs.fetch_add(1, Ordering::SeqCst);
        g1.apply(y, out, SpatialRows::Serial)?;
        for (d, x) in out.iter_mut().zip(y) {
            *d -= 0.5 * x;
        }
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_, _, v, out| {
        jvp.fetch_add(1, Ordering::SeqCst);
        g2.apply(v, out, SpatialRows::Serial)?;
        for (d, x) in out.iter_mut().zip(v) {
            *d -= 0.5 * x;
        }
        Ok(())
    }))
    .autonomous();
    let stages = grid.separable_stages(-0.5).unwrap();
    let desc = CausalRouteDescriptor::new()
        .with_separable_stages(&stages)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(0.0);
    let mut ws = CausalRouteWorkspace::default();
    let y0 = vec![1.0; n];
    for mode in [InteriorError::WFilteredEnforce, InteriorError::Enforce] {
        let result = vigilode::VigilODE::solve_routed_causal_with_workspace(
            &p,
            (0.0, 0.1),
            &y0,
            &options(mode, 1.0e-6),
            CausalRoutePolicy::FrgImexPencilTx,
            &desc,
            &mut ws,
        );
        assert!(
            matches!(
                result,
                Err(vigilode::SolveError::Unsupported(
                    vigilode::Unsupported::SeparableDenseInteriorControl
                ))
            ),
            "separable dense silently ignored {mode:?}: {result:?}"
        );
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }
    let run = vigilode::VigilODE::solve_routed_causal_with_workspace(
        &p,
        (0.0, 0.1),
        &y0,
        &options(InteriorError::Off, 1.0e-6),
        CausalRoutePolicy::FrgImexPencilTx,
        &desc,
        &mut ws,
    )
    .unwrap();
    assert!(run.solution.is_success());
    assert_eq!(run.decision.arm, A3SelectedArm::SeparableVerifiedPaired);
    assert!(count.load(Ordering::SeqCst) > 0);
    for x in run.solution.at(0.05).unwrap() {
        assert!((x - (-0.025f64).exp()).abs() < 2.0e-6);
    }
}
