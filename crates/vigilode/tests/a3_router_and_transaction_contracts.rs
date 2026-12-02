//! Track A3 explicit causal routing consumer, permission enforcement,
//! workspace pattern-change safety, and accepted-state transaction fallback contracts.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::A1Geometry;
use vigilode::routing_a3::{
    A3SelectedArm, CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace, RoutePermission,
};
use vigilode::spatial::{
    BoxTransform, DiffusionGrid, SeparableMode, SeparablePreconditioner, SpatialRows,
};
use vigilode::{
    Atol, CallbackError, Direction, FailureReason, Jacobian, Options, Problem, Rodas5p, SolveError,
    Status, VigilODE,
};

const DECAY: f64 = 0.5;

fn make_2d_dirichlet(
    nx: usize,
    ny: usize,
    contrast: f64,
    diff: f64,
    q_scale: f64,
    rhs_count: &Arc<AtomicU64>,
    jvp_count: &Arc<AtomicU64>,
) -> (SparsityPattern, Vec<f64>, Problem, SeparablePreconditioner) {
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
        let mut d = DECAY;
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

    let potential_mean: f64 =
        (0..n).map(|i| -q_arc[i] * (1.0 - 2.0 * y0[i])).sum::<f64>() / n as f64;
    let pc = SeparablePreconditioner::dirichlet_box::<2>(
        [nx, ny],
        [hx, hy],
        [diff, diff],
        -DECAY - potential_mean,
    )
    .unwrap();

    let r_rows = Arc::clone(&rows_arc);
    let r_diag = Arc::clone(&diag_arc);
    let r_q = Arc::clone(&q_arc);
    let rc = Arc::clone(rhs_count);
    let jc = Arc::clone(jvp_count);
    let problem = Problem::new(n, move |_: f64, y: &[f64], out: &mut [f64]| {
        rc.fetch_add(1, Ordering::Relaxed);
        for i in 0..n {
            let mut v = r_diag[i] * y[i];
            for &(j, a) in &r_rows[i] {
                v += a * y[j];
            }
            out[i] = v + r_q[i] * y[i] * (1.0 - y[i]);
        }
        Ok::<(), CallbackError>(())
    })
    .autonomous()
    .jacobian(Jacobian::sparse_jvp(
        pat.clone(),
        move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            jc.fetch_add(1, Ordering::Relaxed);
            for i in 0..n {
                let mut val = diag_arc[i] * v[i];
                for &(j, a) in &rows_arc[i] {
                    val += a * v[j];
                }
                out[i] = val + q_arc[i] * (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok::<(), CallbackError>(())
        },
    ));

    (pat, y0, problem, pc)
}

#[test]
fn contract_1_pre_callback_zero_callback_refusals() {
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));
    let (_pat, y0, base_problem, pc) =
        make_2d_dirichlet(8, 8, 1.0, 0.03, 0.0, &rhs_calls, &jvp_calls);
    let n = y0.len();
    let opts = Options::default();
    let desc = CausalRouteDescriptor::new();

    // 1. Mass matrix unsupported
    let p_mass = base_problem.clone().mass(vec![0.0; n * n]);
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &p_mass,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &desc,
        ),
        Err(SolveError::Unsupported(_))
    ));

    // 2. Events unsupported
    let p_ev = base_problem.clone().event(|_t, y| y[0], Direction::Either);
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &p_ev,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &desc,
        ),
        Err(SolveError::Unsupported(_))
    ));

    // 3. Dense output unsupported
    let opts_dense = Options {
        dense_output: true,
        ..Options::default()
    };
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.0, 0.1),
            &y0,
            &opts_dense,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &desc,
        ),
        Err(SolveError::Unsupported(_))
    ));

    // 4. Dimension 0, y0 mismatch, reversed span, invalid tol
    let p_zero = Problem::new(0, |_, _, _| Ok(()));
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &p_zero,
            (0.0, 0.1),
            &[],
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &desc,
        ),
        Err(SolveError::InvalidInput(_))
    ));
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.0, 0.1),
            &y0[..n - 1],
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &desc,
        ),
        Err(SolveError::InvalidInput(_))
    ));
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.2, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &desc,
        ),
        Err(SolveError::InvalidInput(_))
    ));
    for bad_opts in [
        Options {
            rtol: 0.0,
            ..Options::default()
        },
        Options {
            rtol: f64::NAN,
            ..Options::default()
        },
        Options {
            atol: Atol::Scalar(0.0),
            ..Options::default()
        },
        Options {
            atol: Atol::Vector(vec![1.0e-8; n - 1]),
            ..Options::default()
        },
        Options {
            max_steps: 0,
            ..Options::default()
        },
    ] {
        assert!(matches!(
            VigilODE::solve_routed_causal(
                &base_problem,
                (0.0, 0.1),
                &y0,
                &bad_opts,
                CausalRoutePolicy::Cand1StaticTx,
                &desc,
            ),
            Err(SolveError::InvalidInput(_))
        ));
    }

    // 5. Atol::Vector on Jvp-only refused via Rodas5p::capabilities
    let rc_j = Arc::clone(&rhs_calls);
    let jc_j = Arc::clone(&jvp_calls);
    let p_jvp = Problem::new(n, move |_, y, out| {
        rc_j.fetch_add(1, Ordering::Relaxed);
        out.copy_from_slice(y);
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::jvp(move |_, _, v, out| {
        jc_j.fetch_add(1, Ordering::Relaxed);
        out.copy_from_slice(v);
        Ok(())
    }));
    let opts_vec = Options {
        atol: Atol::Vector(vec![1.0e-9; n]),
        ..Options::default()
    };
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &p_jvp,
            (0.0, 0.1),
            &y0,
            &opts_vec,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &desc,
        ),
        Err(SolveError::Unsupported(_))
    ));

    // 6. SeparableMode::Trusted (non-Verified) refused
    let grid = DiffusionGrid::periodic_box([8, 8], [1.0, 1.0], [0.03, 0.03]).unwrap();
    let trusted_stages = grid
        .separable_stages(-DECAY)
        .unwrap()
        .with_mode(SeparableMode::Trusted)
        .unwrap();
    let desc_trusted = CausalRouteDescriptor::new().with_separable_stages(&trusted_stages);
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
            &desc_trusted,
        ),
        Err(SolveError::InvalidInput(_))
    ));

    // 7. Descriptor dimension mismatches (stages, pc, longitude_pc, colouring)
    let wrong_grid = DiffusionGrid::periodic_box([6, 6], [1.0, 1.0], [0.03, 0.03]).unwrap();
    let wrong_stages = wrong_grid.separable_stages(-DECAY).unwrap();
    let wrong_pc =
        SeparablePreconditioner::dirichlet_box::<2>([6, 6], [1.0 / 7.0; 2], [0.03; 2], -DECAY)
            .unwrap();
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &CausalRouteDescriptor::new().with_separable_stages(&wrong_stages),
        ),
        Err(SolveError::InvalidInput(_))
    ));
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &CausalRouteDescriptor::new().with_separable_pc(&wrong_pc),
        ),
        Err(SolveError::InvalidInput(_))
    ));
    // Non-spherical longitude_pc or dimension mismatch
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &CausalRouteDescriptor::new().with_longitude_pc(&grid, -DECAY),
        ),
        Err(SolveError::InvalidInput(_))
    ));
    let bad_colouring = vec![0usize; n];
    assert!(matches!(
        VigilODE::solve_routed_causal(
            &base_problem,
            (0.0, 0.1),
            &y0,
            &opts,
            CausalRoutePolicy::Cand1StaticTx,
            &CausalRouteDescriptor::new()
                .with_separable_pc(&pc)
                .with_sparse_colouring(&bad_colouring),
        ),
        Err(SolveError::InvalidInput(_))
    ));

    assert_eq!(rhs_calls.load(Ordering::SeqCst), 0);
    assert_eq!(jvp_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn contract_2_strict_permission_table_enforced() {
    let n = 16usize;
    let y0 = vec![1.0; n];
    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-4,
        ..Options::default()
    };

    // FiniteDifference -> RhsOnlyFd, Rc2Banded, 0 JVPs even when separable_pc/stages passed
    let grid = DiffusionGrid::periodic_box([4, 4], [1.0, 1.0], [0.03, 0.03]).unwrap();
    let stages = grid.separable_stages(-DECAY).unwrap();
    let pc = stages.as_preconditioner();
    let p_fd = Problem::new(n, |_, y, out| {
        for i in 0..y.len() {
            out[i] = -DECAY * y[i];
        }
        Ok(())
    })
    .autonomous();
    let desc_with_ops = CausalRouteDescriptor::new()
        .with_separable_stages(&stages)
        .with_separable_pc(&pc)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(0.0);

    for policy in [
        CausalRoutePolicy::Cand1StaticTx,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        CausalRoutePolicy::FixedSimpleRule,
    ] {
        let out =
            VigilODE::solve_routed_causal(&p_fd, (0.0, 0.1), &y0, &opts, policy, &desc_with_ops)
                .unwrap();
        assert_eq!(out.decision.permission, RoutePermission::RhsOnlyFd);
        assert_eq!(out.decision.arm, A3SelectedArm::Rc2Banded);
        assert_eq!(out.total_charged_work.jvp_calls, 0);
        assert!(out.solution.is_success());
    }

    // Dense -> DeclaredDenseAssembly, Rc2Banded
    let p_dense = Problem::new(n, |_, y, out| {
        for i in 0..y.len() {
            out[i] = -DECAY * y[i];
        }
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::dense(move |_, _, jac| {
        jac.fill(0.0);
        for i in 0..n {
            jac[i * n + i] = -DECAY;
        }
        Ok(())
    }));
    let out_dense = VigilODE::solve_routed_causal(
        &p_dense,
        (0.0, 0.1),
        &y0,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc_with_ops,
    )
    .unwrap();
    assert_eq!(
        out_dense.decision.permission,
        RoutePermission::DeclaredDenseAssembly
    );
    assert_eq!(out_dense.decision.arm, A3SelectedArm::Rc2Banded);

    // Banded -> DeclaredBandedAssembly, Rc2Banded
    let p_banded = Problem::new(n, |_, y, out| {
        for i in 0..y.len() {
            out[i] = -DECAY * y[i];
        }
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::banded(0, 0, move |_, _, band| {
        band.fill(-DECAY);
        Ok(())
    }));
    let out_banded = VigilODE::solve_routed_causal(
        &p_banded,
        (0.0, 0.1),
        &y0,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc_with_ops,
    )
    .unwrap();
    assert_eq!(
        out_banded.decision.permission,
        RoutePermission::DeclaredBandedAssembly
    );
    assert_eq!(out_banded.decision.arm, A3SelectedArm::Rc2Banded);

    // Jvp-only -> JvpMatrixFreeOnly: NEVER assembles J (never SparseLu* or Rc2Banded)
    let sphere = DiffusionGrid::sphere(4, 8, 1.0, 0.03).unwrap();
    let sn = sphere.dimension();
    let sy0: Vec<f64> = (0..sn).map(|i| 0.3 + 0.05 * (i as f64).sin()).collect();
    let sg_rhs = sphere.clone();
    let sg_jvp = sphere.clone();
    let p_jvp = Problem::new(sn, move |_, y, out| {
        sg_rhs.apply(y, out, SpatialRows::Serial)
    })
    .autonomous()
    .jacobian(Jacobian::jvp(move |_, _, v, out| {
        sg_jvp.apply(v, out, SpatialRows::Serial)
    }));
    let desc_lon = CausalRouteDescriptor::new()
        .with_longitude_pc(&sphere, 0.0)
        .with_geometry_hint(A1Geometry::Sphere { nt: 4, np: 8 });
    for policy in [
        CausalRoutePolicy::Cand1StaticTx,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        CausalRoutePolicy::FixedSimpleRule,
    ] {
        let out_jvp =
            VigilODE::solve_routed_causal(&p_jvp, (0.0, 0.1), &sy0, &opts, policy, &desc_lon)
                .unwrap();
        assert_eq!(
            out_jvp.decision.permission,
            RoutePermission::JvpMatrixFreeOnly
        );
        assert!(!matches!(
            out_jvp.decision.arm,
            A3SelectedArm::Rc2Banded
                | A3SelectedArm::SparseLuSymReuse
                | A3SelectedArm::SparseLuColdFlop
        ));
        assert_eq!(out_jvp.total_charged_work.jacobian_builds, 0);
        assert!(out_jvp.solution.is_success());
        if !matches!(policy, CausalRoutePolicy::FixedSimpleRule) {
            assert_eq!(out_jvp.decision.arm, A3SelectedArm::LongitudePcReuse);
        }
    }
}

#[test]
fn contract_3_cand2_probe_work_conservation_on_r3_and_zero_waste_reuse_on_e2() {
    // R3 10x12x14 reaction-diffusion (strong reaction q_scale=32 -> Cand2 falls back to SparseLuSymReuse)
    let rhs_r3 = Arc::new(AtomicU64::new(0));
    let jvp_r3 = Arc::new(AtomicU64::new(0));
    let (nx, ny, nz) = (10, 12, 14);
    let n = nx * ny * nz;
    let hx = 1.0 / (nx + 1) as f64;
    let hy = 1.0 / (ny + 1) as f64;
    let hz = 1.0 / (nz + 1) as f64;
    let diff = 0.015;
    let rx = diff / (hx * hx);
    let ry = diff / (hy * hy);
    let rz = diff / (hz * hz);
    let q_scale = 32.0;
    let mut rows = Vec::with_capacity(n);
    let mut diag = Vec::with_capacity(n);
    let mut q = Vec::with_capacity(n);
    let mut y0 = Vec::with_capacity(n);
    for i in 0..n {
        let x = i % nx;
        let y = (i / nx) % ny;
        let z = i / (nx * ny);
        let mut row = Vec::new();
        let mut d = DECAY;
        for (cond, nb, rate) in [
            (x > 0, i.wrapping_sub(1), rx),
            (x + 1 < nx, i + 1, rx),
            (y > 0, i.wrapping_sub(nx), ry),
            (y + 1 < ny, i + nx, ry),
            (z > 0, i.wrapping_sub(nx * ny), rz),
            (z + 1 < nz, i + nx * ny, rz),
        ] {
            if cond {
                d += rate;
                row.push((nb, rate));
            } else {
                d += rate;
            }
        }
        row.sort_by_key(|v| v.0);
        rows.push(row);
        diag.push(-d);
        q.push(if x < nx / 2 {
            q_scale * 1.125
        } else {
            q_scale * 1.875
        });
        y0.push(
            0.1 + (std::f64::consts::PI * (x + 1) as f64 * hx).sin()
                * (std::f64::consts::PI * (y + 1) as f64 * hy).sin()
                * (std::f64::consts::PI * (z + 1) as f64 * hz).sin(),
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
    let pat_r3 = SparsityPattern::from_rows(n, &pat_rows).unwrap();
    let mean_q: f64 = (0..n).map(|i| -q[i] * (1.0 - 2.0 * y0[i])).sum::<f64>() / n as f64;
    let pc_r3 = SeparablePreconditioner::dirichlet_box::<3>(
        [nx, ny, nz],
        [hx, hy, hz],
        [diff; 3],
        -DECAY - mean_q,
    )
    .unwrap();
    let rows_a = Arc::new(rows);
    let diag_a = Arc::new(diag);
    let q_a = Arc::new(q);
    let p_r3 = Problem::new(n, {
        let rows_a = Arc::clone(&rows_a);
        let diag_a = Arc::clone(&diag_a);
        let q_a = Arc::clone(&q_a);
        let rc = Arc::clone(&rhs_r3);
        move |_, y, out| {
            rc.fetch_add(1, Ordering::Relaxed);
            for i in 0..n {
                let mut v = diag_a[i] * y[i];
                for &(j, a) in &rows_a[i] {
                    v += a * y[j];
                }
                out[i] = v + q_a[i] * y[i] * (1.0 - y[i]);
            }
            Ok(())
        }
    })
    .autonomous()
    .jacobian(Jacobian::sparse_jvp(pat_r3.clone(), {
        let jc = Arc::clone(&jvp_r3);
        move |_, y, v, out| {
            jc.fetch_add(1, Ordering::Relaxed);
            for i in 0..n {
                let mut val = diag_a[i] * v[i];
                for &(j, a) in &rows_a[i] {
                    val += a * v[j];
                }
                out[i] = val + q_a[i] * (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok(())
        }
    }));

    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-6,
        max_steps: 5_000,
        ..Options::default()
    };
    let desc_r3 = CausalRouteDescriptor::new()
        .with_separable_pc(&pc_r3)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(q_scale)
        .with_geometry_hint(A1Geometry::CartesianDirichlet {
            shape: vec![nx, ny, nz],
        });

    let out_r3 = VigilODE::solve_routed_causal(
        &p_r3,
        (0.0, 0.1),
        &y0,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc_r3,
    )
    .unwrap();
    assert!(out_r3.solution.is_success());
    assert_eq!(out_r3.decision.arm, A3SelectedArm::P2);
    assert!(out_r3.decision.feature_cost.probe_executed);
    assert_eq!(out_r3.decision.feature_cost.probe_work.rhs_calls, 1);
    assert_eq!(out_r3.decision.feature_cost.probe_work.jvp_calls, 1);
    assert_eq!(
        out_r3.decision.feature_cost.probe_work.preconditioner_apps,
        1
    );
    assert_eq!(out_r3.attempt_ledger.len(), 1);
    assert_eq!(
        out_r3.total_charged_work.rhs_calls,
        out_r3.decision.feature_cost.probe_work.rhs_calls + out_r3.attempt_ledger[0].work.rhs_calls
    );
    assert_eq!(
        out_r3.total_charged_work.jvp_calls,
        out_r3.decision.feature_cost.probe_work.jvp_calls + out_r3.attempt_ledger[0].work.jvp_calls
    );
    assert_eq!(
        rhs_r3.load(Ordering::SeqCst),
        out_r3.total_charged_work.rhs_calls
    );
    assert_eq!(
        jvp_r3.load(Ordering::SeqCst),
        out_r3.total_charged_work.jvp_calls
    );

    // S03_C1-like 28x36 strong-reaction 2D Dirichlet box (q_scale=64 -> Cand2 probes Stage 0,
    // rejects separable PC, routes to SparseLuSymReuse with cached symbolic prep, and preserves
    // probe_work + sparse_work!)
    let rhs_c1 = Arc::new(AtomicU64::new(0));
    let jvp_c1 = Arc::new(AtomicU64::new(0));
    let (_pat_c1, y0_c1, p_c1, pc_c1) =
        make_2d_dirichlet(28, 36, 1.0, 0.03, 64.0, &rhs_c1, &jvp_c1);
    let desc_c1 = CausalRouteDescriptor::new()
        .with_separable_pc(&pc_c1)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(64.0)
        .with_geometry_hint(A1Geometry::CartesianDirichlet {
            shape: vec![28, 36],
        });
    let mut ws_c1 = CausalRouteWorkspace::new();
    let _warm_c1 = VigilODE::solve_routed_causal_with_workspace(
        &p_c1,
        (0.0, 0.1),
        &y0_c1,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc_c1,
        &mut ws_c1,
    )
    .unwrap();
    rhs_c1.store(0, Ordering::SeqCst);
    jvp_c1.store(0, Ordering::SeqCst);
    let out_c1 = VigilODE::solve_routed_causal_with_workspace(
        &p_c1,
        (0.0, 0.1),
        &y0_c1,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc_c1,
        &mut ws_c1,
    )
    .unwrap();
    assert!(out_c1.solution.is_success());
    assert_eq!(out_c1.decision.arm, A3SelectedArm::SparseLuSymReuse);
    assert!(out_c1.decision.feature_cost.probe_executed);
    assert_eq!(out_c1.decision.feature_cost.probe_work.rhs_calls, 1);
    assert_eq!(out_c1.decision.feature_cost.probe_work.jvp_calls, 1);
    assert_eq!(
        out_c1.decision.feature_cost.probe_work.preconditioner_apps,
        1
    );
    assert_eq!(out_c1.attempt_ledger.len(), 1);
    assert_eq!(
        out_c1.total_charged_work.rhs_calls,
        out_c1.decision.feature_cost.probe_work.rhs_calls + out_c1.attempt_ledger[0].work.rhs_calls
    );
    assert_eq!(
        out_c1.total_charged_work.jvp_calls,
        out_c1.decision.feature_cost.probe_work.jvp_calls + out_c1.attempt_ledger[0].work.jvp_calls
    );
    assert_eq!(
        rhs_c1.load(Ordering::SeqCst),
        out_c1.total_charged_work.rhs_calls
    );
    assert_eq!(
        jvp_c1.load(Ordering::SeqCst),
        out_c1.total_charged_work.jvp_calls
    );

    // E2-like 16x20 constant-coefficient Dirichlet box (without separable_stages):
    // Cand2 probes Stage 0, sees stage0_satisfied, routes to S04Dc1 consuming Stage0ProbeReceipt
    // with zero double-counting!
    let rhs_e2 = Arc::new(AtomicU64::new(0));
    let jvp_e2 = Arc::new(AtomicU64::new(0));
    let (_pat_e2, y0_e2, p_e2, pc_e2) = make_2d_dirichlet(16, 20, 1.0, 0.03, 0.0, &rhs_e2, &jvp_e2);
    let desc_e2 = CausalRouteDescriptor::new()
        .with_separable_pc(&pc_e2)
        .with_geometry_hint(A1Geometry::CartesianDirichlet {
            shape: vec![16, 20],
        });
    let out_e2 = VigilODE::solve_routed_causal(
        &p_e2,
        (0.0, 0.2),
        &y0_e2,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc_e2,
    )
    .unwrap();
    assert!(out_e2.solution.is_success());
    assert_eq!(out_e2.decision.arm, A3SelectedArm::S04Dc1);
    assert!(out_e2.decision.feature_cost.probe_executed);
    assert_eq!(
        rhs_e2.load(Ordering::SeqCst),
        out_e2.total_charged_work.rhs_calls
    );
    assert_eq!(
        jvp_e2.load(Ordering::SeqCst),
        out_e2.total_charged_work.jvp_calls
    );
    assert_eq!(out_e2.total_charged_work, out_e2.solution.stats.counters);
}

#[test]
fn contract_4_mid_trajectory_accepted_state_transaction_fallback_and_clock_conservation() {
    // Periodic 2D grid: for t < t_switch, pure constant-coefficient diffusion (-DECAY + L).
    // For t >= t_switch, a strong spatially heterogeneous nonlinear reaction switches on,
    // causing SeparableVerifiedPaired to commit >= 1 accepted step (t_acc > t0), fail linear
    // verification when t >= t_switch, and hand off from (t_acc, y_acc) to SparseLuSymReuse!
    let (nx, ny) = (12, 16);
    let n = nx * ny;
    let diff = 0.03;
    let t_switch = 0.05;
    let t_end = 0.2;
    let grid = DiffusionGrid::periodic_box([nx, ny], [1.0, 1.0], [diff, diff]).unwrap();
    let stages = grid
        .separable_stages(-DECAY)
        .unwrap()
        .with_mode(SeparableMode::Verified {
            max_corrections: 0,
            tolerance: 1.0e-12,
        })
        .unwrap()
        .with_box_transform(BoxTransform::PairedReal);
    let pat = grid.sparsity_pattern().unwrap();
    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = i % nx;
            let y = i / nx;
            0.2 + 0.15 * (TAU * x as f64 / nx as f64).cos() * (TAU * y as f64 / ny as f64).sin()
        })
        .collect();
    let q_het: Vec<f64> = (0..n)
        .map(|i| {
            if (i % nx) < nx / 2 {
                12_000.0
            } else {
                24_000.0
            }
        })
        .collect();
    let ramp = move |t: f64| -> f64 { if t >= t_switch { 1.0 } else { 0.0 } };

    let rhs_times: Arc<Mutex<Vec<f64>>> = Arc::new(Mutex::new(Vec::new()));
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));

    let g_r = grid.clone();
    let q_r = q_het.clone();
    let rt_log = Arc::clone(&rhs_times);
    let rc = Arc::clone(&rhs_calls);
    let g_j = grid.clone();
    let q_j = q_het;
    let jc = Arc::clone(&jvp_calls);

    let problem = Problem::new(n, move |t: f64, y: &[f64], out: &mut [f64]| {
        rc.fetch_add(1, Ordering::Relaxed);
        rt_log.lock().unwrap().push(t);
        g_r.apply(y, out, SpatialRows::Serial)?;
        let r = ramp(t);
        for i in 0..n {
            out[i] -= DECAY * y[i];
            if r > 0.0 {
                let d = y[i] - 0.25;
                out[i] -= r * q_r[i] * (d + d.tanh());
            }
        }
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(
        pat,
        move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            jc.fetch_add(1, Ordering::Relaxed);
            g_j.apply(v, out, SpatialRows::Serial)?;
            let r = ramp(t);
            for i in 0..n {
                out[i] -= DECAY * v[i];
                if r > 0.0 {
                    let ch = (y[i] - 0.25).cosh();
                    let sech2 = 1.0 / (ch * ch);
                    out[i] -= r * q_j[i] * (1.0 + sech2) * v[i];
                }
            }
            Ok(())
        },
    ))
    .time_derivative(move |_, _, out| {
        out.fill(0.0);
        Ok(())
    });

    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-4,
        max_steps: 5_000,
        ..Options::default()
    };
    let desc = CausalRouteDescriptor::new()
        .with_separable_stages(&stages)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(0.0)
        .with_geometry_hint(A1Geometry::CartesianPeriodic {
            shape: vec![nx, ny],
        });

    let routed = VigilODE::solve_routed_causal(
        &problem,
        (0.0, t_end),
        &y0,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    )
    .unwrap();

    assert!(
        routed.solution.is_success(),
        "status={:?}, fallback_triggered={}, ledger={:?}",
        routed.solution.status,
        routed.fallback_triggered,
        routed.attempt_ledger
    );
    assert!(routed.fallback_triggered);
    assert_eq!(routed.decision.arm, A3SelectedArm::SeparableVerifiedPaired);
    assert_eq!(
        routed.decision.fallback_arm,
        Some(A3SelectedArm::SparseLuSymReuse)
    );
    assert_eq!(routed.attempt_ledger.len(), 2);

    let a0 = &routed.attempt_ledger[0];
    let a1 = &routed.attempt_ledger[1];
    assert_eq!(a0.arm, A3SelectedArm::SeparableVerifiedPaired);
    assert_eq!(a1.arm, A3SelectedArm::SparseLuSymReuse);
    let t_acc = a0.span.1;
    assert!(
        t_acc > 0.0 && t_acc < t_end,
        "expected >= 1 accepted step before fallback (t_acc={t_acc})"
    );
    assert!(a0.accepted_steps >= 1);
    assert_eq!(a1.span, (t_acc, t_end));
    assert_eq!(routed.solution.t, vec![0.0, t_end]);

    // Check that Attempt 1 (fallback) never replayed t < t_acc (e.g. t == 0.0 never recurs).
    {
        let logged = rhs_times.lock().unwrap();
        let split_idx = a0.work.rhs_calls as usize;
        assert!(logged.len() > split_idx);
        let fallback_times = &logged[split_idx..];
        assert!(
            fallback_times.iter().all(|&t| t >= t_acc - 1.0e-15),
            "fallback replayed t < t_acc ({t_acc}): min={}",
            fallback_times.iter().copied().fold(f64::INFINITY, f64::min)
        );
    }

    // Total callback conservation (100% of primary + rollback + fallback accounted)
    assert_eq!(
        rhs_calls.load(Ordering::SeqCst),
        routed.total_charged_work.rhs_calls
    );
    assert_eq!(
        jvp_calls.load(Ordering::SeqCst),
        routed.total_charged_work.jvp_calls
    );
    assert_eq!(
        routed.total_charged_work.rhs_calls,
        a0.work.rhs_calls + a1.work.rhs_calls
    );
    assert_eq!(
        routed.total_charged_work.jvp_calls,
        a0.work.jvp_calls + a1.work.jvp_calls
    );

    // Accuracy against piecewise-smooth direct reference (split at t_switch discontinuity)
    let ref_pre = VigilODE::solve_sparse(
        &problem,
        (0.0, t_switch),
        &y0,
        &opts,
        rodas5p_core::SparseLuPath::FlopThreshold,
    )
    .unwrap();
    assert!(ref_pre.is_success());
    let ref_sol = VigilODE::solve_sparse(
        &problem,
        (t_switch, t_end),
        ref_pre.final_state().unwrap(),
        &opts,
        rodas5p_core::SparseLuPath::FlopThreshold,
    )
    .unwrap();
    assert!(ref_sol.is_success());
    let y_routed = routed.solution.final_state().unwrap();
    let y_ref = ref_sol.final_state().unwrap();
    let rel_l2 = (y_routed
        .iter()
        .zip(y_ref)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        / y_ref.iter().map(|b| b * b).sum::<f64>().max(1.0e-30))
    .sqrt();
    assert!(rel_l2 < 1.0e-4, "rel_l2={rel_l2:.3e}");
}

#[test]
fn contract_5_fatal_callback_and_max_steps_never_fallback() {
    let grid = DiffusionGrid::periodic_box([8, 8], [1.0, 1.0], [0.03, 0.03]).unwrap();
    let n = grid.dimension();
    let pat = grid.sparsity_pattern().unwrap();
    let stages = grid.separable_stages(-DECAY).unwrap();
    let y0 = vec![0.5; n];
    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-3,
        max_steps: 5_000,
        ..Options::default()
    };
    let desc = CausalRouteDescriptor::new()
        .with_separable_stages(&stages)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(0.0);

    // Fatal callback must stop immediately with 0 fallback retries
    let rhs_calls = Arc::new(AtomicU64::new(0));
    let rc = Arc::clone(&rhs_calls);
    let g_j = grid.clone();
    let p_fatal = Problem::new(n, move |_, _, _| {
        rc.fetch_add(1, Ordering::Relaxed);
        Err(CallbackError::Fatal("intentional fatal stop".into()))
    })
    .autonomous()
    .jacobian(Jacobian::sparse_jvp(pat.clone(), move |_, _, v, out| {
        g_j.apply(v, out, SpatialRows::Serial)
    }));
    let out_fatal = VigilODE::solve_routed_causal(
        &p_fatal,
        (0.0, 0.2),
        &y0,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    )
    .unwrap();
    assert!(!out_fatal.fallback_triggered);
    assert_eq!(out_fatal.attempt_ledger.len(), 1);
    assert!(matches!(
        out_fatal.solution.status,
        Status::Failed(FailureReason::CallbackFailed { .. })
    ));

    // MaxStepsReached must stop immediately with 0 fallback retries
    let g_r = grid.clone();
    let g_j2 = grid;
    let p_ok = Problem::new(n, move |_, y, out| {
        g_r.apply(y, out, SpatialRows::Serial)?;
        for v in out.iter_mut().zip(y) {
            *v.0 -= DECAY * *v.1;
        }
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::sparse_jvp(pat, move |_, _, v, out| {
        g_j2.apply(v, out, SpatialRows::Serial)?;
        for (o, &vi) in out.iter_mut().zip(v) {
            *o -= DECAY * vi;
        }
        Ok(())
    }));
    let opts_tiny_budget = Options {
        rtol: 1.0e-10,
        atol: Atol::Scalar(1.0e-13),
        h0: 1.0e-5,
        max_steps: 2,
        ..Options::default()
    };
    let out_budget = VigilODE::solve_routed_causal(
        &p_ok,
        (0.0, 10.0),
        &y0,
        &opts_tiny_budget,
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    )
    .unwrap();
    assert!(!out_budget.fallback_triggered);
    assert_eq!(out_budget.attempt_ledger.len(), 1);
    assert!(matches!(
        out_budget.solution.status,
        Status::Failed(FailureReason::MaxStepsReached { .. })
    ));
}

#[test]
fn contract_6_workspace_pattern_change_safety() {
    let rhs_a = Arc::new(AtomicU64::new(0));
    let jvp_a = Arc::new(AtomicU64::new(0));
    let (_pat_a, y0_a, p_a, pc_a) = make_2d_dirichlet(8, 8, 1.5, 0.03, 12.0, &rhs_a, &jvp_a);

    let rhs_b = Arc::new(AtomicU64::new(0));
    let jvp_b = Arc::new(AtomicU64::new(0));
    let (_pat_b, y0_b, p_b, pc_b) = make_2d_dirichlet(10, 10, 1.5, 0.03, 12.0, &rhs_b, &jvp_b);

    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-5,
        max_steps: 5_000,
        ..Options::default()
    };

    let mut ws = CausalRouteWorkspace::new();
    let desc_a = CausalRouteDescriptor::new()
        .with_separable_pc(&pc_a)
        .with_declared_contrast(1.5)
        .with_declared_q_scale(12.0)
        .with_geometry_hint(A1Geometry::CartesianDirichlet { shape: vec![8, 8] });
    let r1 = VigilODE::solve_routed_causal_with_workspace(
        &p_a,
        (0.0, 0.1),
        &y0_a,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc_a,
        &mut ws,
    )
    .unwrap();
    assert!(r1.solution.is_success());
    assert!(!r1.decision.feature_cost.symbolic_prep_reused);
    let key_a = ws.pattern_key();

    // Reuse workspace on pattern B (different dimension/pattern) -> must rebuild cleanly!
    let desc_b = CausalRouteDescriptor::new()
        .with_separable_pc(&pc_b)
        .with_declared_contrast(1.5)
        .with_declared_q_scale(12.0)
        .with_geometry_hint(A1Geometry::CartesianDirichlet {
            shape: vec![10, 10],
        });
    let r2 = VigilODE::solve_routed_causal_with_workspace(
        &p_b,
        (0.0, 0.1),
        &y0_b,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc_b,
        &mut ws,
    )
    .unwrap();
    assert!(r2.solution.is_success());
    assert!(!r2.decision.feature_cost.symbolic_prep_reused);
    let key_b = ws.pattern_key();
    assert_ne!(key_a, key_b);

    // Reuse workspace again on pattern B -> must reuse symbolic prep!
    let r3 = VigilODE::solve_routed_causal_with_workspace(
        &p_b,
        (0.0, 0.1),
        &y0_b,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc_b,
        &mut ws,
    )
    .unwrap();
    assert!(r3.solution.is_success());
    assert!(r3.decision.feature_cost.symbolic_prep_reused);
    assert_eq!(r3.decision.feature_cost.symbolic_setup_ns, 0);
}

#[test]
fn contract_7_default_solvers_unchanged() {
    let rhs_a = Arc::new(AtomicU64::new(0));
    let jvp_a = Arc::new(AtomicU64::new(0));
    let (_pat, y0, problem, _pc) = make_2d_dirichlet(8, 8, 1.5, 0.03, 1.0, &rhs_a, &jvp_a);
    let opts = Options::default();
    let sol_rodas = Rodas5p::solve(&problem, (0.0, 0.1), &y0, &opts).unwrap();
    let sol_sparse = VigilODE::solve_sparse(
        &problem,
        (0.0, 0.1),
        &y0,
        &opts,
        rodas5p_core::SparseLuPath::FlopThreshold,
    )
    .unwrap();
    assert!(sol_rodas.is_success());
    assert!(sol_sparse.is_success());
    let sol_unified = VigilODE::solve(
        &problem,
        (0.0, 0.1),
        &y0,
        vigilode::VigilodeOptions::default(),
    )
    .unwrap();
    assert!(sol_unified.success);
}

#[test]
fn contract_8_fixed_simple_rule_and_probe_conservation_on_no_fallback_failure() {
    let rhs_a = Arc::new(AtomicU64::new(0));
    let jvp_a = Arc::new(AtomicU64::new(0));
    let (_pat, y0, p_sparse, pc) = make_2d_dirichlet(8, 8, 1.5, 0.03, 1.0, &rhs_a, &jvp_a);
    let opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-9),
        h0: 1.0e-4,
        max_steps: 5_000,
        ..Options::default()
    };

    // FixedSimpleRule on SparseJvp -> SparseLuColdFlop
    let out_fixed = VigilODE::solve_routed_causal(
        &p_sparse,
        (0.0, 0.1),
        &y0,
        &opts,
        CausalRoutePolicy::FixedSimpleRule,
        &CausalRouteDescriptor::new().with_separable_pc(&pc),
    )
    .unwrap();
    assert!(out_fixed.solution.is_success());
    assert_eq!(out_fixed.decision.arm, A3SelectedArm::SparseLuColdFlop);
    assert!(!out_fixed.decision.feature_cost.probe_executed);

    // Cand2Stage0ProbeTx on JvpMatrixFreeOnly where primary hits MaxStepsReached (no fallback):
    // probe_work MUST still be folded into solution.stats.counters and total_charged_work!
    let grid = DiffusionGrid::periodic_box([6, 6], [1.0, 1.0], [0.03, 0.03]).unwrap();
    let n = grid.dimension();
    let y0_mf: Vec<f64> = (0..n)
        .map(|i| 0.3 + 0.1 * ((i as f64) * 0.2).sin())
        .collect();
    let pc_mf = grid.separable_stages(-DECAY).unwrap().as_preconditioner();
    let rhs_mf = Arc::new(AtomicU64::new(0));
    let jvp_mf = Arc::new(AtomicU64::new(0));
    let rc = Arc::clone(&rhs_mf);
    let jc = Arc::clone(&jvp_mf);
    let g_r = grid.clone();
    let g_j = grid;
    let p_mf = Problem::new(n, move |_, y, out| {
        rc.fetch_add(1, Ordering::Relaxed);
        g_r.apply(y, out, SpatialRows::Serial)?;
        for (o, &yi) in out.iter_mut().zip(y) {
            *o -= (DECAY + 10.0) * yi;
        }
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::jvp(move |_, _, v, out| {
        jc.fetch_add(1, Ordering::Relaxed);
        g_j.apply(v, out, SpatialRows::Serial)?;
        for (o, &vi) in out.iter_mut().zip(v) {
            *o -= (DECAY + 10.0) * vi;
        }
        Ok(())
    }));
    let tiny_opts = Options {
        rtol: 1.0e-10,
        atol: Atol::Scalar(1.0e-13),
        h0: 1.0e-5,
        max_steps: 2,
        ..Options::default()
    };
    let out_mf = VigilODE::solve_routed_causal(
        &p_mf,
        (0.0, 1.0),
        &y0_mf,
        &tiny_opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &CausalRouteDescriptor::new()
            .with_separable_pc(&pc_mf)
            .with_declared_contrast(1.0)
            .with_declared_q_scale(10.0),
    )
    .unwrap();
    assert!(!out_mf.fallback_triggered);
    assert!(out_mf.decision.feature_cost.probe_executed);
    assert_eq!(out_mf.total_charged_work, out_mf.solution.stats.counters);
    assert_eq!(
        rhs_mf.load(Ordering::SeqCst),
        out_mf.total_charged_work.rhs_calls
    );
    assert_eq!(
        jvp_mf.load(Ordering::SeqCst),
        out_mf.total_charged_work.jvp_calls
    );
}
