//! Track A2 backend economy, symbolic reuse, Stage-0 probe receipt,
//! verified separable exit, and verified-current sparse contracts.

use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::{CoreError, SparseLuPath, WorkCounters};
use rodas5p_integrators::stage_clients::{
    SparseLuStageClient, VerifiedCurrentSparseClient, assembly::SparsityPattern as ClientPattern,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, Rodas5pMfFastWorkspace,
    RoutingOptions, StageLinearSystem,
};
use rodas5p_krylov::ResidualAccounting;
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a2::PreparedSparseCache;
use vigilode::spatial::{BoxTransform, DiffusionGrid, SeparableMode, SpatialRows};
use vigilode::{
    Atol, CallbackError, DriverWork, Jacobian, Options, Problem, Rodas5p, SolveError, Status,
    VigilODE,
};

type TestRhsFn = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
type TestJvpFn =
    Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;

fn make_2d_dirichlet_grid(
    nx: usize,
    ny: usize,
    contrast: f64,
    diff: f64,
    q_scale: f64,
) -> (SparsityPattern, Vec<f64>, TestRhsFn, TestJvpFn) {
    let n = nx * ny;
    let hx = 1.0 / (nx + 1) as f64;
    let hy = 1.0 / (ny + 1) as f64;
    let rx = diff / (hx * hx);
    let ry = diff / (hy * hy);
    let coeff = |i: usize| {
        let x = i % nx;
        let y = i / nx;
        let parity = (x >= nx / 2) as usize + (y >= ny / 2) as usize;
        if parity.is_multiple_of(2) {
            2.0 / (contrast + 1.0)
        } else {
            2.0 * contrast / (contrast + 1.0)
        }
    };
    let mut rows = Vec::with_capacity(n);
    let mut diag = Vec::with_capacity(n);
    let mut q = Vec::with_capacity(n);
    let mut y0 = Vec::with_capacity(n);
    for i in 0..n {
        let x = i % nx;
        let y = i / nx;
        let mut row = Vec::new();
        let mut d = 0.5;
        for (cond, nb, rate) in [
            (x > 0, i.wrapping_sub(1), rx),
            (x + 1 < nx, i + 1, rx),
            (y > 0, i.wrapping_sub(nx), ry),
            (y + 1 < ny, i + nx, ry),
        ] {
            if cond {
                let f = rate * 0.5 * (coeff(i) + coeff(nb));
                d += f;
                row.push((nb, f));
            } else {
                d += rate * coeff(i);
            }
        }
        row.sort_by_key(|v| v.0);
        rows.push(row);
        diag.push(-d);
        q.push(if q_scale == 0.0 {
            0.0
        } else if x < nx / 2 {
            q_scale * 1.125
        } else {
            q_scale * 1.875
        });
        y0.push(
            0.1 + ((std::f64::consts::PI * (x + 1) as f64 * hx).sin()
                * (std::f64::consts::PI * (y + 1) as f64 * hy).sin()),
        );
    }
    let pat_rows: Vec<Vec<usize>> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut cols: Vec<usize> = r.iter().map(|v| v.0).collect();
            cols.push(i);
            cols.sort_unstable();
            cols
        })
        .collect();
    let pat = SparsityPattern::from_rows(n, &pat_rows).unwrap();
    let rows_arc = Arc::new(rows);
    let diag_arc = Arc::new(diag);
    let q_arc = Arc::new(q);

    let r1 = Arc::clone(&rows_arc);
    let d1 = Arc::clone(&diag_arc);
    let q1 = Arc::clone(&q_arc);
    let rhs: TestRhsFn = Arc::new(move |_: f64, y: &[f64], out: &mut [f64]| {
        for i in 0..n {
            let mut v = d1[i] * y[i];
            for &(j, a) in &r1[i] {
                v += a * y[j];
            }
            out[i] = v + q1[i] * y[i] * (1.0 - y[i]);
        }
        Ok(())
    });

    let jvp: TestJvpFn = Arc::new(move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
        for i in 0..n {
            let mut val = diag_arc[i] * v[i];
            for &(j, a) in &rows_arc[i] {
                val += a * v[j];
            }
            out[i] = val + q_arc[i] * (1.0 - 2.0 * y[i]) * v[i];
        }
        Ok(())
    });
    (pat, y0, rhs, jvp)
}

fn to_client_pattern(pat: &SparsityPattern) -> ClientPattern {
    let n = pat.n();
    let rows: Vec<Vec<usize>> = (0..n).map(|i| pat.row(i).to_vec()).collect();
    ClientPattern::from_rows(n, &rows).unwrap()
}

fn to_ode_problem(
    n: usize,
    rhs: TestRhsFn,
    jvp: TestJvpFn,
    epoch: Option<Arc<dyn Fn() -> u64 + Send + Sync>>,
) -> OdeProblem {
    let mut ode = OdeProblem::new(
        "a2-contract",
        n,
        Arc::new(move |t, y, out| {
            rhs(t, y, out).map_err(|e| match e {
                CallbackError::Recoverable(m) => CoreError::NonFinite(m),
                CallbackError::Fatal(m) => CoreError::FatalCallback(m),
                other => CoreError::FatalCallback(other.to_string()),
            })
        }),
        None,
        None,
        Some(Arc::new(move |t, y, v, out| {
            jvp(t, y, v, out).map_err(|e| match e {
                CallbackError::Recoverable(m) => CoreError::NonFinite(m),
                CallbackError::Fatal(m) => CoreError::FatalCallback(m),
                other => CoreError::FatalCallback(other.to_string()),
            })
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    if let Some(ep) = epoch {
        ode = ode.with_model_epoch(ep);
    }
    ode
}

#[test]
fn contract_1_prepared_sparse_reuse_is_bit_identical_to_cold_and_resets_numeric_state() {
    let (pat, y0, rhs, jvp) = make_2d_dirichlet_grid(12, 14, 1.5, 0.03, 1.5);
    let n = pat.n();
    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-6,
        max_steps: 5_000,
        ..Options::default()
    };

    let problem1 = Problem::new(n, {
        let rhs = Arc::clone(&rhs);
        move |t, y, out| rhs(t, y, out)
    })
    .jacobian(Jacobian::SparseJvp {
        pattern: pat.clone(),
        jvp: Arc::clone(&jvp),
    })
    .autonomous();

    let cold1 = VigilODE::solve_sparse(
        &problem1,
        (0.0, 0.15),
        &y0,
        &opts,
        SparseLuPath::FlopThreshold,
    )
    .unwrap();

    let client =
        SparseLuStageClient::with_path(&to_client_pattern(&pat), SparseLuPath::FlopThreshold)
            .unwrap();
    let (warm1, client) =
        Rodas5p::solve_prepared_sparse(&problem1, (0.0, 0.15), &y0, &opts, client).unwrap();
    assert!(
        !client.is_factored(),
        "returned client must have numeric state cleared"
    );
    assert_eq!(
        warm1
            .final_state()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        cold1
            .final_state()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
    );
    assert_eq!(warm1.stats.counters, cold1.stats.counters);
    assert_eq!(warm1.stats.attempts, cold1.stats.attempts);

    // Reuse exact same client on a different reaction problem + initial state with same pattern
    let (_, y0_b, rhs_b, jvp_b) = make_2d_dirichlet_grid(12, 14, 2.0, 0.03, 4.0);
    let y0_b: Vec<f64> = y0_b.into_iter().map(|v| 0.5 * v).collect();
    let problem2 = Problem::new(n, {
        let rhs_b = Arc::clone(&rhs_b);
        move |t, y, out| rhs_b(t, y, out)
    })
    .jacobian(Jacobian::SparseJvp {
        pattern: pat.clone(),
        jvp: Arc::clone(&jvp_b),
    })
    .autonomous();

    let cold2 = VigilODE::solve_sparse(
        &problem2,
        (0.0, 0.1),
        &y0_b,
        &opts,
        SparseLuPath::FlopThreshold,
    )
    .unwrap();
    let (warm2, client) =
        Rodas5p::solve_prepared_sparse(&problem2, (0.0, 0.1), &y0_b, &opts, client).unwrap();
    assert!(!client.is_factored());
    assert_eq!(
        warm2
            .final_state()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        cold2
            .final_state()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
    );
    assert_eq!(warm2.stats.counters, cold2.stats.counters);

    // Also test PreparedSparseCache wrapper
    let mut cache = PreparedSparseCache::new(&pat, SparseLuPath::FlopThreshold).unwrap();
    let cached1 = cache.solve(&problem1, (0.0, 0.15), &y0, &opts).unwrap();
    assert_eq!(
        cached1
            .final_state()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        cold1
            .final_state()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
    );
}

#[test]
fn contract_2_sparse_pattern_violation_fails_closed_and_wrong_dimension_refuses_pre_callback() {
    let (pat, y0, rhs, jvp) = make_2d_dirichlet_grid(6, 6, 1.0, 0.03, 0.0);
    let n = pat.n();
    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-6,
        max_steps: 500,
        ..Options::default()
    };

    // Wrong dimension refuses before any callback
    let calls = Arc::new(AtomicU64::new(0));
    let calls_r = Arc::clone(&calls);
    let calls_j = Arc::clone(&calls);
    let bad_client = SparseLuStageClient::with_path(
        &to_client_pattern(&make_2d_dirichlet_grid(4, 4, 1.0, 0.03, 0.0).0),
        SparseLuPath::FlopThreshold,
    )
    .unwrap();
    let prob = Problem::new(n, move |t, y, out| {
        calls_r.fetch_add(1, Ordering::Relaxed);
        rhs(t, y, out)
    })
    .jacobian(Jacobian::SparseJvp {
        pattern: pat.clone(),
        jvp: Arc::new(move |t, y, v, out| {
            calls_j.fetch_add(1, Ordering::Relaxed);
            jvp(t, y, v, out)
        }),
    })
    .autonomous();
    let dim_err = Rodas5p::solve_prepared_sparse(&prob, (0.0, 0.1), &y0, &opts, bad_client);
    assert!(matches!(dim_err, Err(SolveError::InvalidInput(_))));
    assert_eq!(calls.load(Ordering::Relaxed), 0);

    // Undeclared coupling: omit the `(0, 1)` entry from the 2D 6x6 pattern so
    // column 1's colour group does not cover row 0, triggering fail-closed detection.
    let mut violated_rows: Vec<Vec<usize>> = (0..n).map(|i| pat.row(i).to_vec()).collect();
    violated_rows[0].retain(|&c| c != 1);
    let violated_pat = SparsityPattern::from_rows(n, &violated_rows).unwrap();
    let violated_client = SparseLuStageClient::with_path(
        &to_client_pattern(&violated_pat),
        SparseLuPath::FlopThreshold,
    )
    .unwrap();
    let ode = to_ode_problem(
        n,
        Arc::new({
            let (_, _, r, _) = make_2d_dirichlet_grid(6, 6, 1.0, 0.03, 0.0);
            move |t, y, out| r(t, y, out)
        }),
        Arc::new({
            let (_, _, _, j) = make_2d_dirichlet_grid(6, 6, 1.0, 0.03, 0.0);
            move |t, y, v, out| j(t, y, v, out)
        }),
        None,
    );
    let mut violated_client_direct = violated_client;
    let mut ctrs = WorkCounters::default();
    let lin_err = violated_client_direct.linearize(&ode, 0.0, &y0, &mut ctrs);
    assert!(matches!(lin_err, Err(CoreError::InvalidInput(_))));

    // Also via solve_prepared_sparse
    let (_, y0_viol, rhs_viol, jvp_viol) = make_2d_dirichlet_grid(6, 6, 1.0, 0.03, 0.0);
    let prob_viol = Problem::new(n, move |t, y, out| rhs_viol(t, y, out))
        .jacobian(Jacobian::SparseJvp {
            pattern: violated_pat.clone(),
            jvp: jvp_viol,
        })
        .autonomous();
    let violated_client_2 = SparseLuStageClient::with_path(
        &to_client_pattern(&violated_pat),
        SparseLuPath::FlopThreshold,
    )
    .unwrap();
    let solve_err =
        Rodas5p::solve_prepared_sparse(&prob_viol, (0.0, 0.1), &y0_viol, &opts, violated_client_2);
    assert!(matches!(solve_err, Err(SolveError::Driver(_))));
}

#[test]
fn contract_3_stage0_probe_receipt_reuses_attempt1_stage0_exact_and_warm_start() {
    // 3a: Exact separable (E2-like): stage0_satisfied == true, exact savings = 1 RHS, 1 PC prep, 1 PC app, 1 JVP
    let (nx, ny) = (16, 20);
    let (_, y0, rhs, jvp) = make_2d_dirichlet_grid(nx, ny, 1.0, 0.03, 0.0);
    let n = nx * ny;
    let ode = to_ode_problem(n, rhs, jvp, None);
    let pc = vigilode::spatial::SeparablePreconditioner::dirichlet_box::<2>(
        [nx, ny],
        [1.0 / (nx + 1) as f64, 1.0 / (ny + 1) as f64],
        [0.03, 0.03],
        -0.5,
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-9,
        initial_step: 1.0e-6,
        max_attempts: 2_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, 0.1]).unwrap();
    let linear = RoutingOptions::default().matrix_free;

    let mut ws_cold = Rodas5pMfFastWorkspace::new(&ode, &linear).unwrap();
    ws_cold.set_gmres_into(true);
    ws_cold
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_cold
        .set_stage_preconditioner(Some(pc.operator()))
        .unwrap();
    ws_cold.set_defect_corrections(1).unwrap();
    let cold_res = ws_cold
        .integrate_observed(&ode, (0.0, 0.1), &y0, &adaptive, &schedule)
        .unwrap();

    let mut ws_probe = Rodas5pMfFastWorkspace::new(&ode, &linear).unwrap();
    ws_probe.set_gmres_into(true);
    ws_probe
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_probe
        .set_stage_preconditioner(Some(pc.operator()))
        .unwrap();
    ws_probe.set_defect_corrections(1).unwrap();
    let mut probe_work = WorkCounters::default();
    let rcpt = ws_probe
        .probe_stage0_reusable(&ode, 0.0, &y0, adaptive.initial_step, &mut probe_work)
        .unwrap();
    assert!(rcpt.stage0_satisfied);
    assert!(rcpt.rel_defect <= 1.0e-12);
    assert_eq!(probe_work.rhs_calls, 1);
    assert_eq!(probe_work.jvp_calls, 1);
    assert_eq!(probe_work.preconditioner_apps, 1);

    ws_probe.set_stage0_probe_receipt(Some(rcpt));
    let warm_res = ws_probe
        .integrate_observed(&ode, (0.0, 0.1), &y0, &adaptive, &schedule)
        .unwrap();
    let stats = ws_probe.stage0_probe_statistics();
    assert_eq!(stats.receipts_offered, 1);
    assert_eq!(stats.receipts_consumed, 1);
    assert_eq!(stats.stage0_exact_exits, 1);
    assert_eq!(stats.receipt_invalidations, 0);
    assert_eq!(stats.saved_rhs_evals, 1);
    assert_eq!(stats.saved_pc_preparations, 1);
    assert_eq!(stats.saved_pc_applications, 1);
    assert_eq!(stats.saved_jvps, 1);

    // Total work (probe + integration) matches cold exact work, and final state is bit-identical!
    assert_eq!(
        probe_work.rhs_calls + warm_res.observed.counters.rhs_calls,
        cold_res.observed.counters.rhs_calls
    );
    assert_eq!(
        probe_work.jvp_calls + warm_res.observed.counters.jvp_calls,
        cold_res.observed.counters.jvp_calls
    );
    assert_eq!(
        probe_work.preconditioner_apps + warm_res.observed.counters.preconditioner_apps,
        cold_res.observed.counters.preconditioner_apps
    );
    assert_eq!(
        warm_res
            .observed
            .y
            .last()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        cold_res
            .observed
            .y
            .last()
            .unwrap()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
    );

    // 3b: Nonseparable weak reaction with defect_corrections = 0 -> warm-start GMRES
    let (_, y0_w, rhs_w, jvp_w) = make_2d_dirichlet_grid(nx, ny, 1.05, 0.03, 1.0);
    let ode_w = to_ode_problem(n, rhs_w, jvp_w, None);
    let pc_w = vigilode::spatial::SeparablePreconditioner::dirichlet_box::<2>(
        [nx, ny],
        [1.0 / (nx + 1) as f64, 1.0 / (ny + 1) as f64],
        [0.03, 0.03],
        -0.5,
    )
    .unwrap();
    let mut ws_w = Rodas5pMfFastWorkspace::new(&ode_w, &linear).unwrap();
    ws_w.set_gmres_into(true);
    ws_w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_w.set_stage_preconditioner(Some(pc_w.operator()))
        .unwrap();
    ws_w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    let mut pw_w = WorkCounters::default();
    let rcpt_w = ws_w
        .probe_stage0_reusable(&ode_w, 0.0, &y0_w, 1.0e-2, &mut pw_w)
        .unwrap();
    assert!(!rcpt_w.stage0_satisfied);
    ws_w.set_stage0_probe_receipt(Some(rcpt_w));
    let warm_w = ws_w
        .integrate_observed(
            &ode_w,
            (0.0, 0.1),
            &y0_w,
            &AdaptiveStepConfig {
                initial_step: 1.0e-2,
                ..adaptive
            },
            &schedule,
        )
        .unwrap();
    assert!(warm_w.observed.success);
    let st_w = ws_w.stage0_probe_statistics();
    assert_eq!(st_w.receipts_consumed, 1);
    assert_eq!(st_w.stage0_warm_starts, 1);
    assert_eq!(st_w.saved_rhs_evals, 1);
    assert_eq!(st_w.saved_pc_applications, 1);
}

#[test]
fn contract_4_stale_h_mutated_y0_and_bumped_epoch_invalidate_stage0_receipt_and_charge_work() {
    let (nx, ny) = (10, 12);
    let (_, y0, rhs, jvp) = make_2d_dirichlet_grid(nx, ny, 1.0, 0.03, 0.0);
    let n = nx * ny;
    let epoch = Arc::new(AtomicU64::new(1));
    let ep_cb = Arc::clone(&epoch);
    let ode = to_ode_problem(
        n,
        rhs,
        jvp,
        Some(Arc::new(move || ep_cb.load(Ordering::Relaxed))),
    );
    let pc = vigilode::spatial::SeparablePreconditioner::dirichlet_box::<2>(
        [nx, ny],
        [1.0 / (nx + 1) as f64, 1.0 / (ny + 1) as f64],
        [0.03, 0.03],
        -0.5,
    )
    .unwrap();
    let linear = RoutingOptions::default().matrix_free;
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-9,
        initial_step: 1.0e-5,
        max_attempts: 1_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, 0.05]).unwrap();

    let run_with_invalidation =
        |mut_fn: &dyn Fn(&mut Vec<f64>, &mut AdaptiveStepConfig, &AtomicU64)| {
            epoch.store(1, Ordering::Relaxed);
            let mut ws = Rodas5pMfFastWorkspace::new(&ode, &linear).unwrap();
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .unwrap();
            ws.set_stage_preconditioner(Some(pc.operator())).unwrap();
            ws.set_defect_corrections(1).unwrap();
            let mut probe_work = WorkCounters::default();
            let rcpt = ws
                .probe_stage0_reusable(&ode, 0.0, &y0, adaptive.initial_step, &mut probe_work)
                .unwrap();
            ws.set_stage0_probe_receipt(Some(rcpt));

            let mut y_run = y0.clone();
            let mut ad_run = adaptive.clone();
            mut_fn(&mut y_run, &mut ad_run, &epoch);
            let res = ws
                .integrate_observed(&ode, (0.0, 0.05), &y_run, &ad_run, &schedule)
                .unwrap();
            (ws.stage0_probe_statistics(), probe_work, res)
        };

    // 4a: stale h
    let (st_h, pw_h, res_h) = run_with_invalidation(&|_, ad, _| ad.initial_step = 2.0e-5);
    assert_eq!(st_h.receipts_offered, 1);
    assert_eq!(st_h.receipts_consumed, 0);
    assert_eq!(st_h.receipt_invalidations, 1);
    assert_eq!(st_h.saved_rhs_evals, 0);
    assert_eq!(pw_h.rhs_calls, 1);
    assert!(res_h.observed.success);

    // 4b: mutated y0
    let (st_y, pw_y, res_y) = run_with_invalidation(&|y, _, _| y[0] += 1.0e-4);
    assert_eq!(st_y.receipts_offered, 1);
    assert_eq!(st_y.receipts_consumed, 0);
    assert_eq!(st_y.receipt_invalidations, 1);
    assert_eq!(st_y.saved_rhs_evals, 0);
    assert_eq!(pw_y.jvp_calls, 1);
    assert!(res_y.observed.success);

    // 4c: bumped model_epoch
    let (st_e, pw_e, res_e) = run_with_invalidation(&|_, _, ep| ep.store(2, Ordering::Relaxed));
    assert_eq!(st_e.receipts_offered, 1);
    assert_eq!(st_e.receipts_consumed, 0);
    assert_eq!(st_e.receipt_invalidations, 1);
    assert_eq!(st_e.saved_rhs_evals, 0);
    assert_eq!(pw_e.preconditioner_apps, 1);
    assert!(res_e.observed.success);
}

#[test]
fn contract_5_separable_verified_exact_mass_and_nonseparable_or_shift_refusal() {
    let grid = DiffusionGrid::periodic_box::<2>([16, 20], [1.0, 1.0], [0.03, 0.03]).unwrap();
    let n = grid.dimension();
    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = i % 16;
            let y = i / 16;
            0.3 + 0.1 * (TAU * x as f64 / 16.0).cos() * (TAU * y as f64 / 20.0).cos()
        })
        .collect();
    let g1 = grid.clone();
    let g2 = grid.clone();
    let prob_exact = Problem::new(n, move |_, u, du| {
        g1.apply(u, du, SpatialRows::Serial)?;
        for (d, &ui) in du.iter_mut().zip(u) {
            *d -= 0.5 * ui;
        }
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_, _, v, out| {
        g2.apply(v, out, SpatialRows::Serial)?;
        for (d, &vi) in out.iter_mut().zip(v) {
            *d -= 0.5 * vi;
        }
        Ok(())
    }))
    .autonomous();

    let stages = grid
        .separable_stages(-0.5)
        .unwrap()
        .with_mode(SeparableMode::Verified {
            max_corrections: 0,
            tolerance: 1.0e-10,
        })
        .unwrap()
        .with_box_transform(BoxTransform::PairedReal);
    let opts = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        h0: 1.0e-4,
        max_steps: 2_000,
        ..Options::default()
    };
    let sol = VigilODE::solve_separable(&prob_exact, (0.0, 0.2), &y0, &opts, &stages).unwrap();
    assert_eq!(sol.status, Status::Success);
    let rep = match &sol.stats.driver_work {
        DriverWork::SeparableClient { report, .. } => *report,
        other => panic!("expected SeparableClient, got {other:?}"),
    };
    assert_eq!(rep.corrections, 0);
    assert_eq!(rep.refused_solves, 0);
    assert!(
        rep.max_mass_defect <= 1.0e-13,
        "expected mass defect <= 1e-13, got {:e}",
        rep.max_mass_defect
    );

    // Nonseparable strong perturbation with max_corrections = 0 must refuse solves and fail
    let g3 = grid.clone();
    let g4 = grid.clone();
    let prob_nonsep = Problem::new(n, move |_, u, du| {
        g3.apply(u, du, SpatialRows::Serial)?;
        for (i, (d, &ui)) in du.iter_mut().zip(u).enumerate() {
            let q = if i % 2 == 0 { 10.0 } else { -10.0 };
            *d += (-0.5 + q) * ui;
        }
        Ok(())
    })
    .jacobian(Jacobian::jvp(move |_, _, v, out| {
        g4.apply(v, out, SpatialRows::Serial)?;
        for (i, (d, &vi)) in out.iter_mut().zip(v).enumerate() {
            let q = if i % 2 == 0 { 10.0 } else { -10.0 };
            *d += (-0.5 + q) * vi;
        }
        Ok(())
    }))
    .autonomous();
    let sol_refuse =
        VigilODE::solve_separable(&prob_nonsep, (0.0, 0.2), &y0, &opts, &stages).unwrap();
    let rep_refuse = match &sol_refuse.stats.driver_work {
        DriverWork::SeparableClient { report, .. } => *report,
        other => panic!("expected SeparableClient, got {other:?}"),
    };
    assert!(
        rep_refuse.refused_solves > 0,
        "nonseparable Jacobian with max_corrections=0 must trigger refused_solves"
    );

    // Invalid PC shift (z <= c) must refuse cleanly before any solve
    let mut pc_op = grid
        .separable_stages(1.0)
        .unwrap()
        .as_preconditioner()
        .operator();
    assert!(matches!(pc_op.prepare(1.0), Err(CoreError::LinearSolve(_))));
    assert!(matches!(pc_op.prepare(0.5), Err(CoreError::LinearSolve(_))));
}

#[test]
fn contract_6_verified_current_sparse_reuses_only_on_exact_match_with_live_jvp_verification() {
    let (pat, y0, rhs, jvp) = make_2d_dirichlet_grid(8, 10, 1.5, 0.03, 2.0);
    let n = pat.n();
    let epoch = Arc::new(AtomicU64::new(1));
    let ep_cb = Arc::clone(&epoch);
    let ode1 = to_ode_problem(
        n,
        Arc::clone(&rhs),
        Arc::clone(&jvp),
        Some(Arc::new(move || ep_cb.load(Ordering::Relaxed))),
    );

    let inner =
        SparseLuStageClient::with_path(&to_client_pattern(&pat), SparseLuPath::FlopThreshold)
            .unwrap();
    let mut vc = VerifiedCurrentSparseClient::new(inner, 1.0e-10, 1.0e-14).unwrap();
    let mut ctrs = WorkCounters::default();
    let b_ref: Vec<f64> = (0..n).map(|i| ((i % 7) as f64 - 3.0) * 0.1).collect();

    // Cold call
    vc.linearize(&ode1, 0.0, &y0, &mut ctrs).unwrap();
    vc.factor(100.0, &mut ctrs).unwrap();
    let mut b1 = b_ref.clone();
    vc.solve_in_place(&mut b1, &mut ctrs).unwrap();
    let st = vc.stats();
    assert_eq!(st.linearize_calls, 1);
    assert_eq!(st.factor_calls, 1);
    assert_eq!(st.verified_reuses, 0);

    // Exact matching (t, y, epoch, shift) -> skips linearize & factor, verifies live JVP residual
    vc.linearize(&ode1, 0.0, &y0, &mut ctrs).unwrap();
    vc.factor(100.0, &mut ctrs).unwrap();
    let mut b2 = b_ref.clone();
    vc.solve_in_place(&mut b2, &mut ctrs).unwrap();
    let st = vc.stats();
    assert_eq!(st.linearize_calls, 1);
    assert_eq!(st.factor_calls, 1);
    assert_eq!(st.verified_reuses, 1);
    assert_eq!(st.verification_jvps, 1);
    assert_eq!(b1, b2);

    // Shift change -> invalidates factor immediately (shift_invalidations += 1, factor_calls += 1)
    vc.linearize(&ode1, 0.0, &y0, &mut ctrs).unwrap();
    vc.factor(200.0, &mut ctrs).unwrap();
    let mut b3 = b_ref.clone();
    vc.solve_in_place(&mut b3, &mut ctrs).unwrap();
    let st = vc.stats();
    assert_eq!(st.linearize_calls, 1);
    assert_eq!(st.shift_invalidations, 1);
    assert_eq!(st.factor_calls, 2);

    // State/epoch change -> invalidates immediately (state_invalidations += 1, linearize_calls += 1)
    epoch.store(2, Ordering::Relaxed);
    vc.linearize(&ode1, 0.0, &y0, &mut ctrs).unwrap();
    vc.factor(200.0, &mut ctrs).unwrap();
    let mut b4 = b_ref.clone();
    vc.solve_in_place(&mut b4, &mut ctrs).unwrap();
    let st = vc.stats();
    assert_eq!(st.state_invalidations, 1);
    assert_eq!(st.linearize_calls, 2);
    assert_eq!(st.factor_calls, 3);

    // Unbumped epoch with altered JVP -> live residual check catches mismatch -> residual_rejections += 1,
    // re-linearizes via current JVP, refactors, and satisfies ||b - (zI - J_altered) x|| <= tol.
    type JvpCallback =
        Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
    let jvp_altered: JvpCallback = Arc::new(move |t, y, v, out| -> Result<(), CallbackError> {
        let mut y_mod = y.to_vec();
        y_mod[0] += 2.0;
        jvp(t, &y_mod, v, out)?;
        out[0] += 50.0 * v[0];
        Ok(())
    });
    let ode_altered = to_ode_problem(
        n,
        Arc::clone(&rhs),
        Arc::clone(&jvp_altered),
        Some(Arc::new(|| 2)),
    );
    vc.linearize(&ode_altered, 0.0, &y0, &mut ctrs).unwrap();
    vc.factor(200.0, &mut ctrs).unwrap();
    let mut b5 = b_ref.clone();
    vc.solve_in_place(&mut b5, &mut ctrs).unwrap();
    let st = vc.stats();
    assert_eq!(st.residual_rejections, 1);
    assert_eq!(st.linearize_calls, 3);
    assert_eq!(st.factor_calls, 4);
    assert_eq!(st.verification_jvps, 2);
    let mut jv5 = vec![0.0; n];
    jvp_altered(0.0, &y0, &b5, &mut jv5).unwrap();
    let res5: f64 = b_ref
        .iter()
        .zip(&b5)
        .zip(&jv5)
        .map(|((&bi, &xi), &ji)| (bi - (200.0 * xi - ji)).powi(2))
        .sum::<f64>()
        .sqrt();
    let bnorm: f64 = b_ref.iter().map(|v| v * v).sum::<f64>().sqrt();
    assert!(
        res5 <= 1.0e-10 * bnorm + 1.0e-14,
        "re-linearized solve residual must satisfy tolerance: {res5}"
    );

    // reset_numeric_state clears cached state and factor flags
    vc.reset_numeric_state();
    assert!(!vc.inner().is_factored());
}

#[test]
fn contract_7_stage0_probe_tighter_tolerance_rejected() {
    let (nx, ny) = (8, 8);
    let n = nx * ny;
    let (_, y0, rhs, jvp) = make_2d_dirichlet_grid(nx, ny, 1.05, 0.03, 1.0);
    let ode = to_ode_problem(n, rhs, jvp, None);
    let pc = vigilode::spatial::SeparablePreconditioner::dirichlet_box::<2>(
        [nx, ny],
        [1.0 / (nx + 1) as f64, 1.0 / (ny + 1) as f64],
        [0.03, 0.03],
        -0.5,
    )
    .unwrap();

    // Probe under a loose linear tolerance so stage0_satisfied == true on the weak perturbation.
    let mut loose_lin = RoutingOptions::default().matrix_free;
    loose_lin.rtol = 1.0e-1;
    loose_lin.atol = 1.0e-1;
    let mut ws_loose = Rodas5pMfFastWorkspace::new(&ode, &loose_lin).unwrap();
    ws_loose.set_gmres_into(true);
    ws_loose
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_loose
        .set_stage_preconditioner(Some(pc.operator()))
        .unwrap();
    let mut probe_ctrs = WorkCounters::default();
    let rcpt = ws_loose
        .probe_stage0_reusable(&ode, 0.0, &y0, 1.0e-2, &mut probe_ctrs)
        .unwrap();
    assert!(
        rcpt.stage0_satisfied,
        "loose probe should mark stage0_satisfied"
    );
    assert!(
        rcpt.r0_norm > 1.0e-12,
        "weak nonseparable defect must be nontrivial"
    );

    // Attach loose receipt to a tighter-tolerance workspace: receiver must reject exact exit.
    let mut tight_lin = RoutingOptions::default().matrix_free;
    tight_lin.rtol = 1.0e-11;
    tight_lin.atol = 1.0e-13;
    let mut ws_tight = Rodas5pMfFastWorkspace::new(&ode, &tight_lin).unwrap();
    ws_tight.set_gmres_into(true);
    ws_tight
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_tight
        .set_stage_preconditioner(Some(pc.operator()))
        .unwrap();
    ws_tight.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_tight.set_stage0_probe_receipt(Some(rcpt));

    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-9,
        initial_step: 1.0e-2,
        max_attempts: 400,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, 0.05]).unwrap();
    let res = ws_tight
        .integrate_observed(&ode, (0.0, 0.05), &y0, &adaptive, &schedule)
        .unwrap();
    assert!(res.observed.success);
    let st = ws_tight.stage0_probe_statistics();
    assert_eq!(st.receipts_consumed, 1);
    assert_eq!(
        st.stage0_exact_exits, 0,
        "tighter receiver must NOT accept loose-probe Stage-0 exact exit"
    );
}
