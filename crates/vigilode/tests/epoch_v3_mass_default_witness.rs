//! Native Epoch-v3 witness test for default promotion of `MassDenseLuClient`
//! (`OD-REL-EPOCH-V3-20261207` / `OD-EPOCH-V3-MASS-DEFAULT-OPEN-20261209`).
//!
//! Witnesses:
//! 1. Promoted default mass route (`Rodas5p::solve`) bit-for-bit parity with
//!    `VigilODE::solve_mass_fast` across endpoint, dense `Off`, and dense
//!    `WFilteredEnforce` on both `n = 3` (Robertson DAE) and `n = 180 >= 165`
//!    (spindle-regime reaction-diffusion Dirichlet-algebraic DAE), plus
//!    one-shot setup allocation visibility and `0 req / 0 B` steady-state
//!    allocations in the prewarmed hot loop.
//! 2. Bit-for-bit preservation of all out-of-scope mass fallbacks (events,
//!    `InteriorError::Enforce`, general non-banded `SparseJvp`) and all
//!    pre-callback refusals (`Jvp` + mass, `Dense` + declared band + mass,
//!    `Atol::Vector` + mass, `events` without `dense_output`).
//! 3. Bit-for-bit preservation of non-mass default routes (`DenseFast`,
//!    `BandedFast`, `MatrixFree`, `FastDense`, `FastBandedDense`, and
//!    `SequentialDense` under `InteriorError::Enforce`) against their direct
//!    drivers.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};

use rodas5p_core::{CoreResult, DenseMatrix};
use rodas5p_integrators::{
    AcceptControl, AcceptedStepView, AdaptiveStepConfig, BandedJacobian, DenseErrorControl,
    FastInteriorControl, IntegrationMethod, InteriorSampling, OdeProblem, OutputSamplingPlan,
    OutputSchedule, RODAS5P_FAST_BANDED_DENSE_DRIVER_ID, RODAS5P_FAST_BANDED_DRIVER_ID,
    RODAS5P_FAST_DENSE_DRIVER_ID, RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID, RoutingOptions,
    integrate_adaptive_dense_observed_with_partial,
    integrate_adaptive_dense_observed_with_segments, integrate_rodas5p_fast_banded_dense_observed,
    integrate_rodas5p_fast_banded_observed,
    integrate_rodas5p_fast_client_observed_with_atol_and_control,
    integrate_rodas5p_fast_dense_observed, integrate_rodas5p_fast_observed,
    integrate_rodas5p_mf_fast_observed_gmres_into, stage_clients::MassDenseLuClient,
};
use vigilode::coloring::SparsityPattern;
use vigilode::mass_fast::{
    ENTRY_MASS_FAST_DENSE, ENTRY_MASS_FAST_DENSE_INTERIOR, ENTRY_MASS_FAST_ENDPOINT,
    MassFastRefusal,
};
use vigilode::{
    Atol, CallbackError, Direction, DriverWork, InteriorError, Jacobian, LuRecord, Options,
    Problem, Rodas5p, SolveError, Tier, Unsupported, VigilODE,
};

struct WitnessAlloc;

static ALLOC_ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for WitnessAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: WitnessAlloc = WitnessAlloc;

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

fn robertson_dae_mass() -> Vec<f64> {
    vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]
}

fn robertson_dae_facade() -> Problem {
    Problem::new(3, |_t, y, dy| {
        dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        dy[2] = y[0] + y[1] + y[2] - 1.0;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_t, y, jac| {
        jac.copy_from_slice(&[
            -0.04,
            1.0e4 * y[2],
            1.0e4 * y[1],
            0.04,
            -1.0e4 * y[2] - 6.0e7 * y[1],
            -1.0e4 * y[1],
            1.0,
            1.0,
            1.0,
        ]);
        Ok(())
    }))
    .mass(robertson_dae_mass())
    .autonomous()
}

fn robertson_dae_direct(with_mass: bool) -> OdeProblem {
    let jac_into = Arc::new(
        |_t: f64, y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
            out.as_mut_slice().copy_from_slice(&[
                -0.04,
                1.0e4 * y[2],
                1.0e4 * y[1],
                0.04,
                -1.0e4 * y[2] - 6.0e7 * y[1],
                -1.0e4 * y[1],
                1.0,
                1.0,
                1.0,
            ]);
            Ok(())
        },
    );
    let jac_alloc = {
        let jac_into = Arc::clone(&jac_into);
        Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(3, 3);
            jac_into(t, y, &mut m)?;
            Ok(m)
        })
    };
    let mass = with_mass.then(|| DenseMatrix::new(3, 3, robertson_dae_mass()).unwrap());
    OdeProblem::new(
        "robertson-dae-witness",
        3,
        Arc::new(|_t, y, dy| {
            dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
            dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
            dy[2] = y[0] + y[1] + y[2] - 1.0;
            Ok(())
        }),
        None,
        Some(jac_alloc),
        None,
        None,
        true,
        mass,
        None,
    )
    .unwrap()
    .with_jacobian_into(jac_into)
}

fn rd_dirichlet_alg_case(n: usize) -> (Problem, OdeProblem, Vec<f64>, Vec<f64>) {
    let diff = 0.04;
    let react = 1.5;
    let omega = 2.0;
    let dx = 1.0 / ((n - 1) as f64);
    let inv_dx2 = diff / (dx * dx);
    let mut mass = vec![0.0; n * n];
    for i in 1..n - 1 {
        mass[i * n + i] = 1.0;
    }
    let mut y0 = vec![0.0; n];
    y0[0] = 0.2;
    y0[n - 1] = 0.5;
    for (i, slot) in y0.iter_mut().enumerate().take(n - 1).skip(1) {
        let x = i as f64 * dx;
        *slot = 0.2 + 0.3 * x + 0.1 * (std::f64::consts::PI * x).sin();
    }

    let facade = Problem::new(n, move |t, y, dy| {
        dy[0] = y[0] - (0.2 + 0.1 * (omega * t).sin());
        for i in 1..n - 1 {
            dy[i] = inv_dx2 * (y[i - 1] - 2.0 * y[i] + y[i + 1]) + react * y[i] * (1.0 - y[i]);
        }
        dy[n - 1] = y[n - 1] - (0.4 + 0.1 * (omega * t).cos());
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(move |_t, y, j| {
        j.fill(0.0);
        j[0] = 1.0;
        for i in 1..n - 1 {
            j[i * n + (i - 1)] = inv_dx2;
            j[i * n + i] = -2.0 * inv_dx2 + react * (1.0 - 2.0 * y[i]);
            j[i * n + (i + 1)] = inv_dx2;
        }
        j[(n - 1) * n + (n - 1)] = 1.0;
        Ok(())
    }))
    .time_derivative(move |t, _y, out| {
        out.fill(0.0);
        out[0] = -0.1 * omega * (omega * t).cos();
        out[n - 1] = 0.1 * omega * (omega * t).sin();
        Ok(())
    })
    .mass(mass.clone());

    let jac_into = Arc::new(
        move |_t: f64, y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
            let j = out.as_mut_slice();
            j.fill(0.0);
            j[0] = 1.0;
            for i in 1..n - 1 {
                j[i * n + (i - 1)] = inv_dx2;
                j[i * n + i] = -2.0 * inv_dx2 + react * (1.0 - 2.0 * y[i]);
                j[i * n + (i + 1)] = inv_dx2;
            }
            j[(n - 1) * n + (n - 1)] = 1.0;
            Ok(())
        },
    );
    let jac_alloc = {
        let jac_into = Arc::clone(&jac_into);
        Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            jac_into(t, y, &mut m)?;
            Ok(m)
        })
    };
    let direct_no_mass = OdeProblem::new(
        "rd-dirichlet-alg-witness",
        n,
        Arc::new(move |t, y, dy| {
            dy[0] = y[0] - (0.2 + 0.1 * (omega * t).sin());
            for i in 1..n - 1 {
                dy[i] = inv_dx2 * (y[i - 1] - 2.0 * y[i] + y[i + 1]) + react * y[i] * (1.0 - y[i]);
            }
            dy[n - 1] = y[n - 1] - (0.4 + 0.1 * (omega * t).cos());
            Ok(())
        }),
        None,
        Some(jac_alloc),
        None,
        Some(Arc::new(move |t, _y, out| {
            out.fill(0.0);
            out[0] = -0.1 * omega * (omega * t).cos();
            out[n - 1] = 0.1 * omega * (omega * t).sin();
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap()
    .with_jacobian_into(jac_into);

    (facade, direct_no_mass, y0, mass)
}

fn measure_hotloop_allocs(
    driver_problem_no_mass: &OdeProblem,
    mass: &[f64],
    t_span: (f64, f64),
    y0: &[f64],
    rtol: f64,
    atol: f64,
) -> (usize, u64, u64) {
    let n = driver_problem_no_mass.dimension;
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: 1.0e-3,
        max_attempts: 200_000,
        ..AdaptiveStepConfig::default()
    };
    let atol_vec = vec![atol; n];
    let schedule = OutputSchedule::new(vec![t_span.0, t_span.1]).unwrap();
    let mut readings: Vec<(u64, u64)> = Vec::with_capacity(65_536);
    let mut control = |_view: &AcceptedStepView<'_>| {
        if readings.len() < 65_536 {
            readings.push((
                ALLOC_COUNT.load(Ordering::Relaxed),
                ALLOC_BYTES.load(Ordering::Relaxed),
            ));
        }
        AcceptControl::Continue
    };
    let client = Box::new(MassDenseLuClient::new(n, mass).unwrap());
    ALLOC_COUNT.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
    ALLOC_ACTIVE.store(true, Ordering::Relaxed);
    let (res, partial, client) = integrate_rodas5p_fast_client_observed_with_atol_and_control(
        driver_problem_no_mass,
        client,
        t_span,
        y0,
        &adaptive,
        &schedule,
        &atol_vec,
        &mut control,
    )
    .unwrap();
    ALLOC_ACTIVE.store(false, Ordering::Relaxed);
    drop(client);
    assert!(res.observed.success && partial.is_none());
    let between: Vec<(u64, u64)> = readings
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1))
        .collect();
    let steady = if between.len() > 2 {
        &between[1..between.len() - 1]
    } else {
        &between[..]
    };
    let max_req = steady.iter().map(|&(r, _)| r).max().unwrap_or(0);
    let max_bytes = steady.iter().map(|&(_, b)| b).max().unwrap_or(0);
    (steady.len(), max_req, max_bytes)
}

#[test]
fn promoted_default_mass_parity_and_allocation_witness() {
    // 1. Robertson DAE (n = 3): endpoint, dense Off, dense WFilteredEnforce.
    let rob = robertson_dae_facade();
    let rob_y0 = [1.0, 0.0, 0.0];
    let rob_span = (0.0, 40.0);
    for (dense_output, interior_error, expected_driver, expected_entry) in [
        (
            false,
            InteriorError::WFilteredEnforce,
            "rodas5p-fast-client-v1",
            ENTRY_MASS_FAST_ENDPOINT,
        ),
        (
            true,
            InteriorError::Off,
            "rodas5p-fast-client-dense-v1",
            ENTRY_MASS_FAST_DENSE,
        ),
        (
            true,
            InteriorError::WFilteredEnforce,
            "rodas5p-fast-client-dense-wfiltered-v1",
            ENTRY_MASS_FAST_DENSE_INTERIOR,
        ),
    ] {
        let opts = Options {
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-10),
            h0: 1.0e-3,
            max_steps: 100_000,
            dense_output,
            interior_error,
            ..Options::default()
        };
        ALLOC_COUNT.store(0, Ordering::Relaxed);
        ALLOC_BYTES.store(0, Ordering::Relaxed);
        ALLOC_ACTIVE.store(true, Ordering::Relaxed);
        let default_sol = Rodas5p::solve(&rob, rob_span, &rob_y0, &opts).unwrap();
        ALLOC_ACTIVE.store(false, Ordering::Relaxed);
        let setup_reqs = ALLOC_COUNT.load(Ordering::Relaxed);
        let setup_bytes = ALLOC_BYTES.load(Ordering::Relaxed);
        assert!(
            setup_reqs > 0 && setup_bytes > 0,
            "one-shot solve allocates client and driver workspace upfront"
        );

        let explicit_sol = VigilODE::solve_mass_fast(&rob, rob_span, &rob_y0, &opts).unwrap();
        assert!(default_sol.is_success() && explicit_sol.is_success());
        assert_eq!(default_sol.stats.route.driver_id, expected_driver);
        assert_eq!(default_sol.stats.route.entry_point, expected_entry);
        assert_eq!(default_sol.stats.tier_executed, Tier::Protected);
        assert_eq!(explicit_sol.stats.tier_executed, Tier::Performance);
        assert_eq!(bits(&default_sol.t), bits(&explicit_sol.t));
        assert_eq!(default_sol.y.len(), explicit_sol.y.len());
        for (a, b) in default_sol.y.iter().zip(&explicit_sol.y) {
            assert_eq!(bits(a), bits(b));
        }
        assert_eq!(default_sol.stats.counters, explicit_sol.stats.counters);
        assert_eq!(
            default_sol.stats.driver_counters,
            explicit_sol.stats.driver_counters
        );
        assert_eq!(default_sol.stats.attempts, explicit_sol.stats.attempts);
        assert_eq!(
            default_sol.stats.accepted_steps,
            explicit_sol.stats.accepted_steps
        );
        assert_eq!(
            default_sol.stats.rejected_steps,
            explicit_sol.stats.rejected_steps
        );
        assert_eq!(
            serde_json::to_value(&default_sol.stats.driver_work).unwrap(),
            serde_json::to_value(&explicit_sol.stats.driver_work).unwrap()
        );
        if dense_output {
            assert!(matches!(
                default_sol.stats.driver_work,
                DriverWork::FastDense {
                    banded: false,
                    lu: LuRecord::Client,
                    ..
                }
            ));
            for frac in [0.1, 0.3, 0.5, 0.7, 0.9] {
                let t = rob_span.0 + frac * (rob_span.1 - rob_span.0);
                assert_eq!(
                    bits(&default_sol.at(t).unwrap()),
                    bits(&explicit_sol.at(t).unwrap())
                );
            }
        } else {
            assert!(matches!(
                default_sol.stats.driver_work,
                DriverWork::Dense {
                    lu: LuRecord::Client,
                    ..
                }
            ));
        }
    }

    let (rob_intervals, rob_req, rob_bytes) = measure_hotloop_allocs(
        &robertson_dae_direct(false),
        &robertson_dae_mass(),
        rob_span,
        &rob_y0,
        1.0e-6,
        1.0e-10,
    );
    assert!(rob_intervals > 0);
    assert_eq!(
        (rob_req, rob_bytes),
        (0, 0),
        "n=3 prewarmed hot loop must allocate 0 req / 0 B"
    );

    // 2. Spindle-regime DAE (n = 180 >= 165): endpoint & dense WFilteredEnforce parity + 0-alloc hot loop.
    let n = 180usize;
    let (rd_facade, rd_direct_no_mass, rd_y0, rd_mass) = rd_dirichlet_alg_case(n);
    let rd_span = (0.0, 0.5);
    for (dense_output, expected_driver, expected_entry) in [
        (false, "rodas5p-fast-client-v1", ENTRY_MASS_FAST_ENDPOINT),
        (
            true,
            "rodas5p-fast-client-dense-wfiltered-v1",
            ENTRY_MASS_FAST_DENSE_INTERIOR,
        ),
    ] {
        let opts = Options {
            rtol: 1.0e-5,
            atol: Atol::Scalar(1.0e-7),
            h0: 1.0e-3,
            max_steps: 50_000,
            dense_output,
            interior_error: InteriorError::WFilteredEnforce,
            ..Options::default()
        };
        let default_sol = Rodas5p::solve(&rd_facade, rd_span, &rd_y0, &opts).unwrap();
        let explicit_sol = VigilODE::solve_mass_fast(&rd_facade, rd_span, &rd_y0, &opts).unwrap();
        assert!(default_sol.is_success() && explicit_sol.is_success());
        assert_eq!(default_sol.stats.route.driver_id, expected_driver);
        assert_eq!(default_sol.stats.route.entry_point, expected_entry);
        assert_eq!(default_sol.stats.tier_executed, Tier::Protected);
        assert_eq!(bits(&default_sol.t), bits(&explicit_sol.t));
        for (a, b) in default_sol.y.iter().zip(&explicit_sol.y) {
            assert_eq!(bits(a), bits(b));
        }
        assert_eq!(default_sol.stats.counters, explicit_sol.stats.counters);
        assert_eq!(default_sol.stats.attempts, explicit_sol.stats.attempts);
        assert_eq!(
            default_sol.stats.accepted_steps,
            explicit_sol.stats.accepted_steps
        );
        assert_eq!(
            default_sol.stats.rejected_steps,
            explicit_sol.stats.rejected_steps
        );
    }

    let (rd_intervals, rd_req, rd_bytes) = measure_hotloop_allocs(
        &rd_direct_no_mass,
        &rd_mass,
        rd_span,
        &rd_y0,
        1.0e-5,
        1.0e-7,
    );
    assert!(rd_intervals > 0);
    assert_eq!(
        (rd_req, rd_bytes),
        (0, 0),
        "n=180 (>=165 spindle regime) prewarmed hot loop must allocate 0 req / 0 B"
    );
}

#[test]
fn mass_fallbacks_and_refusals_remain_bit_identical_to_base() {
    let rob_y0 = [1.0, 0.0, 0.0];
    let span = (0.0, 5.0);
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-10,
        initial_step: 1.0e-3,
        max_attempts: 100_000,
        ..AdaptiveStepConfig::default()
    };
    let base_opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-10),
        h0: 1.0e-3,
        max_steps: 100_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        ..Options::default()
    };

    // 1. Mass + events stays on sequential-dense bit-for-bit.
    let prob_ev = robertson_dae_facade().event(|_t, y| y[0] - 0.95, Direction::Down);
    let sol_ev = Rodas5p::solve(&prob_ev, span, &rob_y0, &base_opts).unwrap();
    let (fb_ev, reason_ev) = VigilODE::solve_mass(&prob_ev, span, &rob_y0, &base_opts).unwrap();
    assert!(sol_ev.is_success());
    assert_eq!(reason_ev, Some(MassFastRefusal::Events));
    assert_eq!(
        sol_ev.stats.route.driver_id,
        RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID
    );
    assert_eq!(bits(&sol_ev.t), bits(&fb_ev.t));
    assert_eq!(sol_ev.stats.counters, fb_ev.stats.counters);
    assert_eq!(sol_ev.events.len(), 1);
    assert_eq!(sol_ev.events[0].t.to_bits(), fb_ev.events[0].t.to_bits());
    let direct_seq = integrate_adaptive_dense_observed_with_segments(
        &robertson_dae_direct(true),
        span,
        &rob_y0,
        IntegrationMethod::Sequential,
        None,
        None,
        &adaptive,
        &OutputSamplingPlan::dense(OutputSchedule::new(vec![span.0, span.1]).unwrap()),
        DenseErrorControl::WFilteredEnforce,
        InteriorSampling::EveryStep,
    )
    .unwrap();
    assert_eq!(
        bits(sol_ev.final_state().unwrap()),
        bits(direct_seq.result.observed.y.last().unwrap())
    );
    assert_eq!(sol_ev.stats.counters, direct_seq.result.observed.counters);

    // 2. Mass + dense_output + InteriorError::Enforce stays on sequential-dense bit-for-bit.
    let opts_enf = Options {
        interior_error: InteriorError::Enforce,
        ..base_opts.clone()
    };
    let sol_enf = Rodas5p::solve(&robertson_dae_facade(), span, &rob_y0, &opts_enf).unwrap();
    assert!(sol_enf.is_success());
    assert_eq!(
        sol_enf.stats.route.driver_id,
        RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID
    );
    let direct_enf = integrate_adaptive_dense_observed_with_segments(
        &robertson_dae_direct(true),
        span,
        &rob_y0,
        IntegrationMethod::Sequential,
        None,
        None,
        &adaptive,
        &OutputSamplingPlan::dense(OutputSchedule::new(vec![span.0, span.1]).unwrap()),
        DenseErrorControl::Enforce,
        InteriorSampling::EveryStep,
    )
    .unwrap();
    assert_eq!(
        bits(sol_enf.final_state().unwrap()),
        bits(direct_enf.result.observed.y.last().unwrap())
    );
    assert_eq!(sol_enf.stats.counters, direct_enf.result.observed.counters);

    // 3. Mass + non-banded general SparseJvp stays on sequential-dense bit-for-bit.
    let n = 6usize;
    let rows: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let mut r = vec![(i + n - 1) % n, i, (i + 1) % n];
            r.sort_unstable();
            r
        })
        .collect();
    let pattern = SparsityPattern::from_rows(n, &rows).unwrap();
    assert!(!pattern.is_banded());
    let mut mass_6 = vec![0.0; n * n];
    for i in 0..n - 1 {
        mass_6[i * n + i] = 1.0;
    }
    let sp_mass_prob = Problem::new(n, move |_t, y, dy| {
        for i in 0..n - 1 {
            dy[i] = 0.2 * (y[(i + n - 1) % n] - 2.0 * y[i] + y[(i + 1) % n]) - y[i];
        }
        dy[n - 1] = y[n - 1] - 0.5 * (y[0] + y[n - 2]);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_t, _y, v, out| {
        for i in 0..n - 1 {
            out[i] = 0.2 * (v[(i + n - 1) % n] - 2.0 * v[i] + v[(i + 1) % n]) - v[i];
        }
        out[n - 1] = v[n - 1] - 0.5 * (v[0] + v[n - 2]);
        Ok(())
    }))
    .mass(mass_6.clone())
    .autonomous();
    let y0_6 = [1.0, 0.8, 0.6, 0.4, 0.2, 0.6];
    let opts_ep = Options {
        dense_output: false,
        ..base_opts.clone()
    };
    let sol_sp_err = Rodas5p::solve(&sp_mass_prob, (0.0, 1.0), &y0_6, &opts_ep)
        .expect_err("non-banded SparseJvp + mass stays on SequentialDense and refuses without explicit Jacobian");
    let direct_sp_ode = OdeProblem::new(
        "sparse-jvp-mass-witness",
        n,
        Arc::new(move |_t, y, dy| {
            for i in 0..n - 1 {
                dy[i] = 0.2 * (y[(i + n - 1) % n] - 2.0 * y[i] + y[(i + 1) % n]) - y[i];
            }
            dy[n - 1] = y[n - 1] - 0.5 * (y[0] + y[n - 2]);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, out| {
            for i in 0..n - 1 {
                out[i] = 0.2 * (v[(i + n - 1) % n] - 2.0 * v[i] + v[(i + 1) % n]) - v[i];
            }
            out[n - 1] = v[n - 1] - 0.5 * (v[0] + v[n - 2]);
            Ok(())
        })),
        None,
        true,
        Some(DenseMatrix::new(n, n, mass_6).unwrap()),
        None,
    )
    .unwrap();
    let direct_sp_err = integrate_adaptive_dense_observed_with_partial(
        &direct_sp_ode,
        (0.0, 1.0),
        &y0_6,
        IntegrationMethod::Sequential,
        None,
        None,
        &adaptive,
        &OutputSamplingPlan::dense(OutputSchedule::new(vec![0.0, 1.0]).unwrap()),
        DenseErrorControl::Off,
        InteriorSampling::OutputTimes,
    )
    .expect_err("direct sequential driver refuses non-banded SparseJvp without explicit Jacobian");
    assert_eq!(
        sol_sp_err.to_string(),
        SolveError::Driver(direct_sp_err.to_string()).to_string()
    );

    // 4. Pre-callback refusals remain unchanged and invoke 0 callbacks.
    let calls = Arc::new(AtomicUsize::new(0));
    let mk_counted = |calls: &Arc<AtomicUsize>| {
        let c = Arc::clone(calls);
        Problem::new(2, move |_t, y, dy| {
            c.fetch_add(1, Ordering::Relaxed);
            dy[0] = -y[0];
            dy[1] = -y[1];
            Ok(())
        })
        .mass(vec![1.0, 0.0, 0.0, 1.0])
        .autonomous()
    };
    let jvp_calls = Arc::clone(&calls);
    let p_jvp = mk_counted(&calls).jacobian(Jacobian::jvp(move |_t, _y, v, out| {
        jvp_calls.fetch_add(1, Ordering::Relaxed);
        out.copy_from_slice(v);
        Ok(())
    }));
    assert!(matches!(
        Rodas5p::solve(&p_jvp, (0.0, 1.0), &[1.0, 1.0], &Options::default()),
        Err(SolveError::Unsupported(
            Unsupported::JvpWithMassOrDenseOutput
        ))
    ));
    let dense_calls = Arc::clone(&calls);
    let p_band_dense = mk_counted(&calls)
        .jacobian(Jacobian::dense(move |_t, _y, j| {
            dense_calls.fetch_add(1, Ordering::Relaxed);
            j.copy_from_slice(&[-1.0, 0.0, 0.0, -1.0]);
            Ok(())
        }))
        .banded(0, 0);
    assert!(matches!(
        Rodas5p::solve(&p_band_dense, (0.0, 1.0), &[1.0, 1.0], &Options::default()),
        Err(SolveError::Unsupported(
            Unsupported::DeclaredBandOnDenseWithMassOrDenseOutput
        ))
    ));
    let opts_vec = Options {
        atol: Atol::Vector(vec![1.0e-9, 1.0e-9]),
        ..Options::default()
    };
    assert!(matches!(
        Rodas5p::solve(&mk_counted(&calls), (0.0, 1.0), &[1.0, 1.0], &opts_vec),
        Err(SolveError::Unsupported(
            Unsupported::VectorAtolOnSequentialRoute
        ))
    ));
    let ev_calls = Arc::clone(&calls);
    let p_ev_no_dense = mk_counted(&calls).event(
        move |_t, y| {
            ev_calls.fetch_add(1, Ordering::Relaxed);
            y[0] - 0.5
        },
        Direction::Down,
    );
    assert!(matches!(
        Rodas5p::solve(&p_ev_no_dense, (0.0, 1.0), &[1.0, 1.0], &Options::default()),
        Err(SolveError::Unsupported(
            Unsupported::EventsWithoutDenseOutput
        ))
    ));
    assert_eq!(
        calls.load(Ordering::Relaxed),
        0,
        "refused requests must not enter user callbacks"
    );
}

#[test]
fn non_mass_routes_remain_bit_identical_to_direct_drivers() {
    let n = 6usize;
    let y0 = [1.0, 0.5, -0.25, 2.0, 0.0, 1.5];
    let span = (0.0, 1.0);
    let opts_ep = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        h0: 1.0e-3,
        max_steps: 100_000,
        ..Options::default()
    };
    let adaptive = AdaptiveStepConfig {
        rtol: opts_ep.rtol,
        atol: 1.0e-10,
        initial_step: opts_ep.h0,
        max_attempts: opts_ep.max_steps,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![span.0, span.1]).unwrap();

    let rhs_fn = move |_t: f64, y: &[f64], dy: &mut [f64]| {
        for i in 0..n {
            let l = if i > 0 { y[i - 1] } else { 0.0 };
            let r = if i + 1 < n { y[i + 1] } else { 0.0 };
            dy[i] = l - 2.0 * y[i] + r;
        }
    };
    let dense_fn = move |_t: f64, _y: &[f64], j: &mut [f64]| {
        j.fill(0.0);
        for i in 0..n {
            if i > 0 {
                j[i * n + i - 1] = 1.0;
            }
            j[i * n + i] = -2.0;
            if i + 1 < n {
                j[i * n + i + 1] = 1.0;
            }
        }
    };
    let band_fn = move |_t: f64, _y: &[f64], b: &mut [f64]| {
        b.fill(0.0);
        for i in 0..n {
            if i > 0 {
                b[i * 3] = 1.0;
            }
            b[i * 3 + 1] = -2.0;
            if i + 1 < n {
                b[i * 3 + 2] = 1.0;
            }
        }
    };

    let p_dense = Problem::new(n, move |t, y, dy| {
        rhs_fn(t, y, dy);
        Ok(())
    })
    .jacobian(Jacobian::dense(move |t, y, j| {
        dense_fn(t, y, j);
        Ok(())
    }))
    .autonomous();

    let p_banded = Problem::new(n, move |t, y, dy| {
        rhs_fn(t, y, dy);
        Ok(())
    })
    .jacobian(Jacobian::banded(1, 1, move |t, y, b| {
        band_fn(t, y, b);
        Ok(())
    }))
    .autonomous();

    let p_jvp = Problem::new(n, move |t, y, dy| {
        rhs_fn(t, y, dy);
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_t, _y, v, out| {
        for i in 0..n {
            let l = if i > 0 { v[i - 1] } else { 0.0 };
            let r = if i + 1 < n { v[i + 1] } else { 0.0 };
            out[i] = l - 2.0 * v[i] + r;
        }
        Ok(())
    }))
    .autonomous();

    let direct_dense_ode = OdeProblem::new(
        "nonmass-dense",
        n,
        Arc::new(move |t, y, dy| {
            rhs_fn(t, y, dy);
            Ok(())
        }),
        None,
        Some(Arc::new(move |t, y| {
            let mut m = DenseMatrix::zeros(n, n);
            dense_fn(t, y, m.as_mut_slice());
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let direct_jvp_ode = OdeProblem::new(
        "nonmass-jvp",
        n,
        Arc::new(move |t, y, dy| {
            rhs_fn(t, y, dy);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_t, _y, v, out| {
            for i in 0..n {
                let l = if i > 0 { v[i - 1] } else { 0.0 };
                let r = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = l - 2.0 * v[i] + r;
            }
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();

    // 1. DenseFast
    let s_df = Rodas5p::solve(&p_dense, span, &y0, &opts_ep).unwrap();
    let d_df = integrate_rodas5p_fast_observed(&direct_dense_ode, span, &y0, &adaptive, &schedule)
        .unwrap();
    assert_eq!(s_df.stats.route.driver_id, d_df.driver);
    assert_eq!(
        bits(s_df.final_state().unwrap()),
        bits(d_df.observed.y.last().unwrap())
    );
    assert_eq!(s_df.stats.counters, d_df.observed.counters);

    // 2. BandedFast
    let band_jac = BandedJacobian {
        lower: 1,
        upper: 1,
        fill: Arc::new(move |t, y, b| {
            band_fn(t, y, b);
            Ok(())
        }),
    };
    let s_bf = Rodas5p::solve(&p_banded, span, &y0, &opts_ep).unwrap();
    let d_bf = integrate_rodas5p_fast_banded_observed(
        &direct_dense_ode,
        &band_jac,
        span,
        &y0,
        &adaptive,
        &schedule,
    )
    .unwrap();
    assert_eq!(s_bf.stats.route.driver_id, RODAS5P_FAST_BANDED_DRIVER_ID);
    assert_eq!(
        bits(s_bf.final_state().unwrap()),
        bits(d_bf.fast.observed.y.last().unwrap())
    );
    assert_eq!(s_bf.stats.counters, d_bf.fast.observed.counters);

    // 3. MatrixFree
    let s_mf = Rodas5p::solve(&p_jvp, span, &y0, &opts_ep).unwrap();
    let d_mf = integrate_rodas5p_mf_fast_observed_gmres_into(
        &direct_jvp_ode,
        span,
        &y0,
        &RoutingOptions::default().matrix_free,
        &adaptive,
        &schedule,
    )
    .unwrap();
    assert_eq!(s_mf.stats.route.driver_id, d_mf.driver);
    assert_eq!(
        bits(s_mf.final_state().unwrap()),
        bits(d_mf.observed.y.last().unwrap())
    );
    assert_eq!(s_mf.stats.counters, d_mf.observed.counters);

    // 4. FastDense
    let opts_fd = Options {
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        ..opts_ep.clone()
    };
    let s_fd = Rodas5p::solve(&p_dense, span, &y0, &opts_fd).unwrap();
    let d_fd = integrate_rodas5p_fast_dense_observed(
        &direct_dense_ode,
        span,
        &y0,
        &adaptive,
        FastInteriorControl::WFilteredEnforce,
    )
    .unwrap();
    assert_eq!(s_fd.stats.route.driver_id, RODAS5P_FAST_DENSE_DRIVER_ID);
    assert_eq!(
        bits(s_fd.final_state().unwrap()),
        bits(d_fd.fast.observed.y.last().unwrap())
    );
    assert_eq!(s_fd.stats.counters, d_fd.fast.observed.counters);

    // 5. FastBandedDense
    let s_fbd = Rodas5p::solve(&p_banded, span, &y0, &opts_fd).unwrap();
    let d_fbd = integrate_rodas5p_fast_banded_dense_observed(
        &direct_dense_ode,
        &band_jac,
        span,
        &y0,
        &adaptive,
        FastInteriorControl::WFilteredEnforce,
    )
    .unwrap();
    assert_eq!(
        s_fbd.stats.route.driver_id,
        RODAS5P_FAST_BANDED_DENSE_DRIVER_ID
    );
    assert_eq!(
        bits(s_fbd.final_state().unwrap()),
        bits(d_fbd.fast.observed.y.last().unwrap())
    );
    assert_eq!(s_fbd.stats.counters, d_fbd.fast.observed.counters);

    // 6. SequentialDense (InteriorError::Enforce, identity mass)
    let opts_seq = Options {
        dense_output: true,
        interior_error: InteriorError::Enforce,
        ..opts_ep
    };
    let s_seq = Rodas5p::solve(&p_dense, span, &y0, &opts_seq).unwrap();
    let d_seq = integrate_adaptive_dense_observed_with_segments(
        &direct_dense_ode,
        span,
        &y0,
        IntegrationMethod::Sequential,
        None,
        None,
        &adaptive,
        &OutputSamplingPlan::dense(schedule),
        DenseErrorControl::Enforce,
        InteriorSampling::EveryStep,
    )
    .unwrap();
    assert_eq!(
        s_seq.stats.route.driver_id,
        RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID
    );
    assert_eq!(
        bits(s_seq.final_state().unwrap()),
        bits(d_seq.result.observed.y.last().unwrap())
    );
    assert_eq!(s_seq.stats.counters, d_seq.result.observed.counters);
}
