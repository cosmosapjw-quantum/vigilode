//! Contract tests for Dual-Track G1 physical-coordinate right-preconditioned GMRES.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::{
    CoreError, CoreResult, InitialGuess, LinearSolverConfig, WorkCounters, rodas5p_coefficients,
    safe_l2,
};
use rodas5p_integrators::{
    MfStageSolvePolicy, OdeProblem, PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions,
    StagePreconditioner, StageTargetOptions, StageTargetPolicy,
};
use rodas5p_krylov::ResidualAccounting;

const P2: MfStageSolvePolicy = MfStageSolvePolicy::ColumnTestedDoubling;

struct DiagonalPc {
    d: Vec<f64>,
    shift: f64,
    prepared: Arc<AtomicU64>,
}

impl DiagonalPc {
    fn boxed(d: Vec<f64>) -> (Box<dyn StagePreconditioner>, Arc<AtomicU64>) {
        let prepared = Arc::new(AtomicU64::new(0));
        let b = Box::new(Self {
            d,
            shift: f64::NAN,
            prepared: Arc::clone(&prepared),
        });
        (b, prepared)
    }
}

impl StagePreconditioner for DiagonalPc {
    fn dimension(&self) -> usize {
        self.d.len()
    }
    fn id(&self) -> &'static str {
        "g1-test-diagonal"
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prepared.fetch_add(1, Ordering::Relaxed);
        if !shift.is_finite()
            || self
                .d
                .iter()
                .any(|d| !(shift - d).is_finite() || shift == *d)
        {
            return Err(CoreError::LinearSolve("invalid shift in DiagonalPc".into()));
        }
        self.shift = shift;
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        for (v, d) in x.iter_mut().zip(&self.d) {
            *v /= self.shift - d;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(Self {
            d: self.d.clone(),
            shift: f64::NAN,
            prepared: Arc::clone(&self.prepared),
        })
    }
}

fn linear() -> LinearSolverConfig {
    RoutingOptions::default().matrix_free
}

fn decay_problem(lambda: &[f64]) -> OdeProblem {
    let a = lambda.to_vec();
    let b = lambda.to_vec();
    OdeProblem::new(
        "g1-decay",
        lambda.len(),
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for ((o, l), v) in out.iter_mut().zip(&a).zip(y) {
                *o = l * v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for ((o, l), x) in out.iter_mut().zip(&b).zip(v) {
                    *o = l * x;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .expect("decay problem")
}

#[derive(Clone)]
struct NonsepGrid2d {
    nx: usize,
    ny: usize,
    n: usize,
    k: f64,
    rows: Vec<Vec<(usize, f64)>>,
    diag: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
}

impl NonsepGrid2d {
    fn new(nx: usize, ny: usize, k: f64, diff: f64, q_scale: f64) -> Self {
        let n = nx * ny;
        let hx = 1.0 / (nx + 1) as f64;
        let hy = 1.0 / (ny + 1) as f64;
        let rx = diff / (hx * hx);
        let ry = diff / (hy * hy);
        let coeff = |ix: usize, iy: usize| {
            let p = (ix >= nx / 2) as usize + (iy >= ny / 2) as usize;
            if p % 2 == 0 {
                2.0 / (k + 1.0)
            } else {
                2.0 * k / (k + 1.0)
            }
        };
        let mut rows = Vec::with_capacity(n);
        let mut diag = Vec::with_capacity(n);
        let mut q = Vec::with_capacity(n);
        let mut y0 = Vec::with_capacity(n);
        for iy in 0..ny {
            for ix in 0..nx {
                let mut row = Vec::new();
                let mut total = 0.5;
                let c_here = coeff(ix, iy);
                for (dx, dy, r) in [(-1isize, 0, rx), (1, 0, rx), (0, -1, ry), (0, 1, ry)] {
                    let nix = ix as isize + dx;
                    let niy = iy as isize + dy;
                    if nix < 0 || nix >= nx as isize || niy < 0 || niy >= ny as isize {
                        total += r * c_here;
                    } else {
                        let ux = nix as usize;
                        let uy = niy as usize;
                        let o = uy * nx + ux;
                        let f = r * 0.5 * (c_here + coeff(ux, uy));
                        total += f;
                        row.push((o, f));
                    }
                }
                row.sort_by_key(|v| v.0);
                rows.push(row);
                diag.push(-total);
                let bump = (std::f64::consts::PI * (ix + 1) as f64 * hx).sin()
                    * (std::f64::consts::PI * (iy + 1) as f64 * hy).sin();
                let parity = ix + iy;
                y0.push(0.1 + bump + if parity % 2 == 0 { 0.03 } else { -0.03 });
                q.push(if ix < nx / 2 {
                    q_scale * 1.125
                } else {
                    q_scale * 1.875
                });
            }
        }
        Self {
            nx,
            ny,
            n,
            k,
            rows,
            diag,
            q,
            y0,
        }
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut v = self.diag[i] * y[i];
            for &(j, a) in &self.rows[i] {
                v += a * y[j];
            }
            out[i] = v + self.q[i] * y[i] * (1.0 - y[i]);
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut acc = self.diag[i] * v[i];
            for &(j, a) in &self.rows[i] {
                acc += a * v[j];
            }
            out[i] = acc + self.q[i] * (1.0 - 2.0 * y[i]) * v[i];
        }
    }

    fn problem(&self) -> OdeProblem {
        let g1 = Arc::new(self.clone());
        let g2 = Arc::clone(&g1);
        OdeProblem::new(
            format!("nonsep-{}x{}-k{}", self.nx, self.ny, self.k),
            self.n,
            Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
                g1.rhs(y, out);
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(
                move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    g2.jvp(y, v, out);
                    Ok(())
                },
            )),
            None,
            true,
            None,
            None,
        )
        .expect("grid problem")
    }
}

fn verify_stage_residuals(problem: &OdeProblem, y: &[f64], h: f64, ws: &Rodas5pMfFastWorkspace) {
    let cf = rodas5p_coefficients().unwrap();
    let hg = h * cf.gamma;
    let n = problem.dimension;
    let mut c_zero = WorkCounters::default();
    let mut rhs_buf = vec![0.0; n];
    let mut y_stage = vec![0.0; n];
    let mut jvp_u = vec![0.0; n];
    let mut b = vec![0.0; n];
    let mut r = vec![0.0; n];
    let lin = linear();
    let lin_atol = cf.gamma.abs() * lin.atol;
    for i in 0..8 {
        y_stage.copy_from_slice(y);
        for j in 0..i {
            let aij = cf.a[(i, j)];
            if aij != 0.0 {
                for (ys, uj) in y_stage.iter_mut().zip(ws.stage(j)) {
                    *ys += aij * uj;
                }
            }
        }
        problem
            .eval_rhs_into(cf.c[i] * h, &y_stage, &mut rhs_buf, &mut c_zero)
            .unwrap();
        for k in 0..n {
            let mut c_term = 0.0;
            for j in 0..i {
                c_term += cf.gamma * cf.c_matrix[(i, j)] * ws.stage(j)[k];
            }
            b[k] = hg * rhs_buf[k] + c_term;
        }
        // Linearized at (0.0, y): W_h U_i = U_i - h*gamma*J(0, y) U_i
        let jvp = problem.linearize_matrix_free(0.0, y).unwrap();
        jvp.apply(ws.stage(i), &mut jvp_u).unwrap();
        for k in 0..n {
            r[k] = b[k] - (ws.stage(i)[k] - hg * jvp_u[k]);
        }
        let target = lin_atol.max(lin.rtol * safe_l2(&b));
        let rnorm = safe_l2(&r);
        assert!(
            rnorm <= target * 1.001 + 1e-15,
            "stage {i} raw-U residual {rnorm:e} exceeds target {target:e}"
        );
    }
}

#[test]
fn g1_eliminates_repeated_pc_applications_vs_pc_reuse() {
    // 1. 40-D exact diagonal: PC-reuse charges 24 PC apps (3 * 8);
    //    G1 (exact_exit=false) charges exact 8 PC apps (== linear_iterations).
    let lambda: Vec<f64> = (0..40).map(|i| -(10.0_f64.powf(i as f64 / 10.0))).collect();
    let p = decay_problem(&lambda);
    let y0 = vec![1.0; 40];

    let mut ws_pc = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
    ws_pc.set_gmres_into(true);
    ws_pc.set_stage_solve_policy(P2).unwrap();
    ws_pc.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_pc
        .set_stage_preconditioner(Some(DiagonalPc::boxed(lambda.clone()).0))
        .unwrap();

    let mut ws_g1 = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
    ws_g1.set_gmres_into(true);
    ws_g1.set_stage_solve_policy(P2).unwrap();
    ws_g1.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_g1
        .set_stage_preconditioner(Some(DiagonalPc::boxed(lambda).0))
        .unwrap();
    ws_g1
        .set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit: false,
            restart_cap: Some(40),
        }))
        .unwrap();

    let mut c_pc = WorkCounters::default();
    let mut c_g1 = WorkCounters::default();
    ws_pc
        .attempt(&p, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut c_pc)
        .unwrap();
    ws_g1
        .attempt(&p, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut c_g1)
        .unwrap();

    assert_eq!(c_pc.linear_iterations, 8);
    assert_eq!(c_pc.preconditioner_apps, 24);
    assert_eq!(c_g1.linear_iterations, 8);
    assert_eq!(c_g1.preconditioner_apps, 8);
    assert_eq!(c_g1.preconditioner_apps, c_g1.linear_iterations);
    assert_eq!(c_g1.linear_solves, 8);
    let stats_g1 = ws_g1.physical_krylov_statistics();
    assert_eq!(stats_g1.trials, 8);
    assert_eq!(stats_g1.exact_exits, 0);
    assert_eq!(stats_g1.arnoldi_columns, 8);
    assert_eq!(stats_g1.pc_applications, 8);
    assert_eq!(ws_g1.stage_preconditioner_work().applications, 8);
    for (a, b) in ws_pc.y_new().iter().zip(ws_g1.y_new()) {
        assert!((a - b).abs() < 1e-12, "{a} vs {b}");
    }

    // 2. Nonseparable 2D grid with K columns over C cycles:
    //    G1 (exact_exit=false) charges c.preconditioner_apps == K,
    //    strictly < PC-reuse's K + C + 8 (i.e. K_i + C_i + 1 per stage).
    let grid = NonsepGrid2d::new(10, 12, 1.5, 0.25, 1.0);
    let gp = grid.problem();
    let d_approx = vec![-80.0; grid.n];

    let mut g_pc = Rodas5pMfFastWorkspace::new(&gp, &linear()).unwrap();
    g_pc.set_gmres_into(true);
    g_pc.set_stage_solve_policy(P2).unwrap();
    g_pc.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    g_pc.set_stage_preconditioner(Some(DiagonalPc::boxed(d_approx.clone()).0))
        .unwrap();

    let mut g_g1 = Rodas5pMfFastWorkspace::new(&gp, &linear()).unwrap();
    g_g1.set_gmres_into(true);
    g_g1.set_stage_solve_policy(P2).unwrap();
    g_g1.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    g_g1.set_stage_preconditioner(Some(DiagonalPc::boxed(d_approx).0))
        .unwrap();
    g_g1.set_physical_krylov(Some(PhysicalKrylovConfig {
        exact_exit: false,
        restart_cap: Some(40),
    }))
    .unwrap();

    let mut cp = WorkCounters::default();
    let mut cg = WorkCounters::default();
    g_pc.attempt(&gp, 0.0, &grid.y0, 0.05, true, None, 1e-9, 1e-6, &mut cp)
        .unwrap();
    g_g1.attempt(&gp, 0.0, &grid.y0, 0.05, true, None, 1e-9, 1e-6, &mut cg)
        .unwrap();

    let pc_cycles = g_pc.stage_solve_policy_statistics().cycles;
    assert!(cg.linear_iterations > 8, "expected multi-column solves");
    assert!(pc_cycles >= 8);
    assert_eq!(cg.preconditioner_apps, cg.linear_iterations);
    assert_eq!(cp.preconditioner_apps, cp.linear_iterations + pc_cycles + 8);
    assert!(cg.preconditioner_apps < cp.preconditioner_apps);
    verify_stage_residuals(&gp, &grid.y0, 0.05, &g_g1);
}

#[test]
fn g1_exact_exit_preserves_s04_fast_exit() {
    let lambda: Vec<f64> = (0..40).map(|i| -(10.0_f64.powf(i as f64 / 10.0))).collect();
    let p = decay_problem(&lambda);
    let y0 = vec![1.0; 40];

    let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(P2).unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_stage_preconditioner(Some(DiagonalPc::boxed(lambda).0))
        .unwrap();
    ws.set_physical_krylov(Some(PhysicalKrylovConfig {
        exact_exit: true,
        restart_cap: Some(40),
    }))
    .unwrap();
    ws.set_stage_solve_records(true);

    let mut c = WorkCounters::default();
    ws.attempt(&p, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut c)
        .unwrap();

    assert_eq!(c.linear_solves, 8);
    assert_eq!(c.preconditioner_apps, 8);
    assert_eq!(c.jvp_calls, 8);
    assert_eq!(c.linear_iterations, 0);
    assert_eq!(ws.stage_preconditioner_work().applications, 8);
    let stats = ws.physical_krylov_statistics();
    assert_eq!(stats.trials, 8);
    assert_eq!(stats.exact_exits, 8);
    assert_eq!(stats.warm_starts, 0);
    assert_eq!(stats.cold_fallbacks, 0);
    assert_eq!(stats.arnoldi_columns, 0);
    assert_eq!(stats.pc_applications, 8);
    assert_eq!(stats.residual_checks, 8);
    for rec in ws.stage_solve_records().unwrap() {
        assert!(rec.residual_norm <= rec.threshold);
        assert_eq!(rec.columns, 0);
    }
    verify_stage_residuals(&p, &y0, 0.01, &ws);
}

#[test]
fn g1_warm_and_cold_fallbacks_avoid_redundant_pass0_and_verify_live_residual() {
    let lambda = [-1.0, -4.0, -11.0, -70.0];
    let p = decay_problem(&lambda);
    let y0 = [1.0, -0.4, 0.2, 0.9];

    for (diag, expect_warm) in [(vec![0.0; 4], true), (vec![1000.0; 4], false)] {
        let mut ws_g1 = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
        ws_g1.set_gmres_into(true);
        ws_g1.set_stage_solve_policy(P2).unwrap();
        ws_g1.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        ws_g1
            .set_stage_preconditioner(Some(DiagonalPc::boxed(diag.clone()).0))
            .unwrap();
        ws_g1
            .set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit: true,
                restart_cap: Some(40),
            }))
            .unwrap();

        let mut ws_dc1 = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
        ws_dc1.set_gmres_into(true);
        ws_dc1.set_stage_solve_policy(P2).unwrap();
        ws_dc1.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        ws_dc1
            .set_stage_preconditioner(Some(DiagonalPc::boxed(diag).0))
            .unwrap();
        ws_dc1.set_defect_corrections(1).unwrap();

        let mut c_g1 = WorkCounters::default();
        let mut c_dc1 = WorkCounters::default();
        ws_g1
            .attempt(&p, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut c_g1)
            .unwrap();
        ws_dc1
            .attempt(&p, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut c_dc1)
            .unwrap();

        let stats = ws_g1.physical_krylov_statistics();
        assert_eq!(stats.trials, 8);
        assert_eq!(stats.exact_exits, 0);
        if expect_warm {
            assert_eq!(stats.warm_starts, 8);
            assert_eq!(stats.cold_fallbacks, 0);
        } else {
            assert_eq!(stats.warm_starts, 0);
            assert_eq!(stats.cold_fallbacks, 8);
        }
        assert_eq!(c_g1.preconditioner_apps, 8 + c_g1.linear_iterations);
        assert_eq!(stats.pc_applications, c_g1.preconditioner_apps);
        assert!(
            c_g1.preconditioner_apps < c_dc1.preconditioner_apps,
            "G1 ({}) should use strictly fewer PC apps than S04 DC1 ({})",
            c_g1.preconditioner_apps,
            c_dc1.preconditioner_apps
        );
        verify_stage_residuals(&p, &y0, 0.01, &ws_g1);
    }
}

#[test]
fn g1_nonnormal_and_poor_pc_enforces_live_w_residual() {
    let n = 16;
    let rate = 50.0;
    let coupling = 120.0;
    let p = OdeProblem::new(
        "g1-nonnormal-chain",
        n,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = -rate * y[i] + if i + 1 < n { coupling * y[i + 1] } else { 0.0 };
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for i in 0..n {
                    out[i] = -rate * v[i] + if i + 1 < n { coupling * v[i + 1] } else { 0.0 };
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let y0: Vec<f64> = (0..n).map(|i| 1.0 / (1.0 + i as f64)).collect();
    let poor_diag: Vec<f64> = (0..n).map(|i| 200.0 - 15.0 * i as f64).collect();

    for exact_exit in [false, true] {
        let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(P2).unwrap();
        ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        ws.set_stage_preconditioner(Some(DiagonalPc::boxed(poor_diag.clone()).0))
            .unwrap();
        ws.set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit,
            restart_cap: Some(8),
        }))
        .unwrap();
        ws.set_stage_solve_records(true);

        let mut c = WorkCounters::default();
        ws.attempt(&p, 0.0, &y0, 0.02, true, None, 1e-9, 1e-6, &mut c)
            .unwrap();

        assert_eq!(c.linear_solves, 8);
        for rec in ws.stage_solve_records().unwrap() {
            assert!(
                rec.residual_norm <= rec.threshold,
                "reported residual {} > threshold {}",
                rec.residual_norm,
                rec.threshold
            );
        }
        verify_stage_residuals(&p, &y0, 0.02, &ws);
    }
}

#[test]
fn g1_zero_rhs_performs_zero_pc_applications() {
    let lambda = [-1.0, -4.0, -11.0, -70.0];
    let p = decay_problem(&lambda);
    let y0 = [0.0; 4];

    for exact_exit in [false, true] {
        for accounting in [
            ResidualAccounting::ReuseConfirmed,
            ResidualAccounting::RecomputeFinal,
        ] {
            let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(P2).unwrap();
            ws.set_residual_accounting(accounting);
            ws.set_stage_preconditioner(Some(DiagonalPc::boxed(lambda.to_vec()).0))
                .unwrap();
            ws.set_physical_krylov(Some(PhysicalKrylovConfig {
                exact_exit,
                restart_cap: Some(40),
            }))
            .unwrap();

            let mut c = WorkCounters::default();
            ws.attempt(&p, 0.0, &y0, 0.01, true, None, 1e-9, 1e-6, &mut c)
                .unwrap();

            assert_eq!(c.preconditioner_apps, 0);
            assert_eq!(c.linear_iterations, 0);
            assert_eq!(c.linear_solves, 8);
            assert_eq!(ws.stage_preconditioner_work().applications, 0);
            assert_eq!(ws.physical_krylov_statistics().pc_applications, 0);
            assert_eq!(ws.y_new(), &[0.0; 4]);
            for i in 0..8 {
                assert_eq!(ws.stage(i), &[0.0; 4]);
            }
        }
    }
}

#[test]
fn g1_changed_shift_and_clone_have_no_stale_z_basis() {
    let grid = NonsepGrid2d::new(8, 10, 1.2, 0.05, 1.0);
    let p = grid.problem();
    let d_approx: Vec<f64> = (0..grid.n).map(|i| -50.0 - i as f64).collect();

    let make = |exact_exit| {
        let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(P2).unwrap();
        ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        ws.set_stage_preconditioner(Some(DiagonalPc::boxed(d_approx.clone()).0))
            .unwrap();
        ws.set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit,
            restart_cap: Some(40),
        }))
        .unwrap();
        ws
    };

    // Unpreconditioned workspace stays at 0 z_basis bytes.
    let mut unpc = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
    unpc.set_gmres_into(true);
    unpc.set_stage_solve_policy(P2).unwrap();
    unpc.attempt(
        &p,
        0.0,
        &grid.y0,
        0.01,
        true,
        None,
        1e-8,
        1e-5,
        &mut WorkCounters::default(),
    )
    .unwrap();

    let mut ws = make(true);
    let mut c1 = WorkCounters::default();
    ws.attempt(&p, 0.0, &grid.y0, 0.01, true, None, 1e-8, 1e-5, &mut c1)
        .unwrap();
    let first_y = ws.y_new().to_vec();

    assert!(
        ws.krylov_workspace_bytes().staged_bytes > unpc.krylov_workspace_bytes().staged_bytes,
        "physical Krylov must account z_basis in staged_bytes"
    );
    assert!(
        ws.krylov_workspace_bytes().driver_scratch_bytes
            > unpc.krylov_workspace_bytes().driver_scratch_bytes,
        "physical_u0/r0 must be accounted in driver_scratch_bytes"
    );

    let mut cloned = ws.clone();
    assert_eq!(cloned.physical_krylov(), ws.physical_krylov());
    assert_eq!(
        cloned.physical_krylov_statistics(),
        Default::default(),
        "clone resets physical_stats"
    );

    // Changed shift on ws (fresh=false) must match a fresh workspace bit-for-bit.
    let mut c2 = WorkCounters::default();
    ws.attempt(&p, 0.0, &grid.y0, 0.004, false, None, 1e-8, 1e-5, &mut c2)
        .unwrap();
    let mut fresh = make(true);
    fresh
        .attempt(
            &p,
            0.0,
            &grid.y0,
            0.004,
            true,
            None,
            1e-8,
            1e-5,
            &mut WorkCounters::default(),
        )
        .unwrap();
    assert_eq!(ws.y_new(), fresh.y_new());

    // Cloned workspace run on a third shift does not perturb ws, and matches when run on 0.01.
    cloned
        .attempt(
            &p,
            0.0,
            &grid.y0,
            0.02,
            true,
            None,
            1e-8,
            1e-5,
            &mut WorkCounters::default(),
        )
        .unwrap();
    cloned
        .attempt(
            &p,
            0.0,
            &grid.y0,
            0.01,
            false,
            None,
            1e-8,
            1e-5,
            &mut WorkCounters::default(),
        )
        .unwrap();
    assert_eq!(cloned.y_new(), &first_y[..]);
}

#[test]
fn g1_unsupported_configs_refuse_before_callbacks() {
    let calls = Arc::new(AtomicU64::new(0));
    let c1 = Arc::clone(&calls);
    let c2 = Arc::clone(&calls);
    let p = OdeProblem::new(
        "g1-refusal-counted",
        3,
        Arc::new(move |_t: f64, _y: &[f64], out: &mut [f64]| {
            c1.fetch_add(1, Ordering::Relaxed);
            out.fill(0.0);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], _v: &[f64], out: &mut [f64]| {
                c2.fetch_add(1, Ordering::Relaxed);
                out.fill(0.0);
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();

    let cfg = Some(PhysicalKrylovConfig {
        exact_exit: true,
        restart_cap: Some(40),
    });
    let pc = || DiagonalPc::boxed(vec![-1.0; 3]).0;

    let try_attempt = |ws: &mut Rodas5pMfFastWorkspace| {
        let mut c = WorkCounters::default();
        ws.attempt(&p, 0.0, &[1.0; 3], 0.01, true, None, 1e-8, 1e-5, &mut c)
    };

    // 1. Missing preconditioner.
    let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(P2).unwrap();
    ws.set_physical_krylov(cfg).unwrap();
    assert!(matches!(
        try_attempt(&mut ws),
        Err(CoreError::InvalidInput(_))
    ));

    // 2. restart_cap = Some(0) refused at setter.
    assert!(matches!(
        ws.set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit: true,
            restart_cap: Some(0),
        })),
        Err(CoreError::InvalidInput(_))
    ));

    // 3. Shipped policy refused pre-callback.
    ws.set_stage_preconditioner(Some(pc())).unwrap();
    ws.set_stage_solve_policy(MfStageSolvePolicy::Shipped)
        .unwrap();
    assert!(matches!(
        try_attempt(&mut ws),
        Err(CoreError::InvalidInput(_))
    ));

    // 4. defect_corrections = 1 + physical_krylov refused pre-callback.
    ws.set_stage_solve_policy(P2).unwrap();
    ws.set_defect_corrections(1).unwrap();
    assert!(matches!(
        try_attempt(&mut ws),
        Err(CoreError::InvalidInput(_))
    ));

    // 5. gmres_into = false refused pre-callback.
    ws.set_defect_corrections(0).unwrap();
    ws.set_gmres_into(false);
    assert!(matches!(
        try_attempt(&mut ws),
        Err(CoreError::InvalidInput(_))
    ));

    // 6. DupFix stage target refused pre-callback.
    ws.set_gmres_into(true);
    ws.set_stage_target(StageTargetOptions::new(StageTargetPolicy::DupFix))
        .unwrap();
    assert!(matches!(
        try_attempt(&mut ws),
        Err(CoreError::InvalidInput(_))
    ));

    // 7. InitialGuess::Previous refused when setting preconditioner.
    let mut warm = linear();
    warm.x0_strategy = InitialGuess::Previous;
    let mut ws_warm = Rodas5pMfFastWorkspace::new(&p, &warm).unwrap();
    assert!(matches!(
        ws_warm.set_stage_preconditioner(Some(pc())),
        Err(CoreError::InvalidInput(_))
    ));

    assert_eq!(calls.load(Ordering::Relaxed), 0);
}
