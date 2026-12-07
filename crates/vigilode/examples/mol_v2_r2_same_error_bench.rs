//! Same-PDE-error wall-clock, work-counter, preconditioner, Rayon-parallelism, and zero-allocation
//! benchmark for opt-in fourth-order (`r = 2`) SBP Cartesian and FV4 Sphere operators
//! (`OPT_IN_R2_SBP_FV4`, `rodas5p_integrators::mol::v2_r2`).
//!
//! Usage:
//! `cargo run --profile measurement -p vigilode --example mol_v2_r2_same_error_bench -- [--reps 3] [--out path.json]`

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::PI;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::{CoreResult, Preconditioner};
use rodas5p_integrators::mol::v2_r2::{
    CartesianLaplacian4Sbp, GrayScott4Sbp, LineLowOrderSpdPreconditioner,
    LineLowOrderSpdStagePreconditioner, LinePentadiagonalPreconditioner,
    LinePentadiagonalStagePreconditioner, SpatialExecMode, SphereLaplacian4Fv, WeightedCgConfig,
    WeightedCgWorkspace,
};
use rodas5p_integrators::mol::{
    self, Boundary, CartesianGrid, CartesianLaplacian, LineTridiagonalPreconditioner, MolOperator,
    SphereGrid, SphereLaplacian,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions,
    StagePreconditioner,
};
use serde_json::{Value, json};

struct CountingAllocator;

static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOC_REQS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

#[inline]
fn record_alloc(bytes: usize) {
    if TRACK.load(Ordering::Relaxed) {
        ALLOC_REQS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_alloc(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAllocator = CountingAllocator;

fn audit_allocs<T>(f: impl FnOnce() -> T) -> (T, u64, u64) {
    ALLOC_REQS.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
    TRACK.store(true, Ordering::SeqCst);
    let out = f();
    TRACK.store(false, Ordering::SeqCst);
    (
        out,
        ALLOC_REQS.load(Ordering::Relaxed),
        ALLOC_BYTES.load(Ordering::Relaxed),
    )
}

/// Fair `StagePreconditioner` adapter for legacy `r = 1` [`LineTridiagonalPreconditioner`].
#[derive(Clone)]
struct LineTridiagonalStageAdapter {
    pc: LineTridiagonalPreconditioner,
    frozen_values: Vec<f64>,
    scratch: Vec<f64>,
}

impl LineTridiagonalStageAdapter {
    fn new(op: &dyn MolOperator, axis: usize, t0: f64, u0: &[f64]) -> CoreResult<Self> {
        let pc = LineTridiagonalPreconditioner::new(op.structure(), axis)?;
        let mut frozen_values = vec![0.0; op.structure().pattern().nnz()];
        op.jacobian_values_into(t0, u0, &mut frozen_values)?;
        Ok(Self {
            pc,
            frozen_values,
            scratch: vec![0.0; op.dimension()],
        })
    }
}

impl StagePreconditioner for LineTridiagonalStageAdapter {
    fn dimension(&self) -> usize {
        self.pc.dimension()
    }

    fn id(&self) -> &'static str {
        "r1-line-tridiagonal"
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.pc.update_from_values(&self.frozen_values, shift)
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        self.scratch.copy_from_slice(x);
        self.pc.apply(&self.scratch, x)
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

fn time_median_ms<T>(reps: usize, mut f: impl FnMut() -> T) -> (T, f64, f64, f64) {
    // One untimed warmup repetition.
    let _ = black_box(f());
    let mut times = Vec::with_capacity(reps);
    let mut last = None;
    for _ in 0..reps {
        let t0 = Instant::now();
        let val = f();
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        times.push(ms);
        last = Some(val);
    }
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    (
        last.expect("reps >= 1"),
        median,
        times[0],
        times[times.len() - 1],
    )
}

fn neumaier(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut c) = (0.0f64, 0.0f64);
    for v in values {
        let t = sum + v;
        if sum.abs() >= v.abs() {
            c += (sum - t) + v;
        } else {
            c += (v - t) + sum;
        }
        sum = t;
    }
    sum + c
}

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |m, x| m.max(x.abs()))
}

fn helmholtz_pd_manufactured(grid: &CartesianGrid) -> (Vec<f64>, Vec<f64>) {
    let n = grid.count();
    let mut u = vec![0.0; n];
    let mut rhs = vec![0.0; n];
    for cell in 0..n {
        let x = grid.centre(cell);
        let kx = 2.0 * PI;
        let (sx, cx) = (kx * x[0]).sin_cos();
        let gx = sx.exp();
        let gxx = kx * kx * (cx * cx - sx) * gx;

        let ky = PI;
        let (sy, cy) = (ky * x[1]).sin_cos();
        let ey = x[1].exp();
        let gy = sy * ey;
        let gyy = ey * (-ky * ky * sy + 2.0 * ky * cy + sy);

        let val = gx * gy;
        let lap = gxx * gy + gx * gyy;
        u[cell] = val;
        rhs[cell] = val - lap;
    }
    (u, rhs)
}

fn bench_helmholtz_2d(reps: usize) -> Value {
    use Boundary::{DirichletZero as D, Periodic as P};
    let cg_cfg = WeightedCgConfig {
        rtol: 1e-12,
        atol: 0.0,
        max_iterations: 50_000,
        use_initial_guess: false,
    };

    let mut r1_rows = Vec::new();
    for m in [32usize, 64, 128] {
        let grid = CartesianGrid::new(&[m, m], &[1.0, 1.0], &[P, D]).unwrap();
        let op = CartesianLaplacian::new(grid.clone(), &[1.0, 1.0]).unwrap();
        let (u_exact, rhs) = helmholtz_pd_manufactured(&grid);
        let zero = vec![0.0; op.dimension()];
        let mut pc = LineTridiagonalPreconditioner::new(op.structure(), 0).unwrap();
        pc.update(&op, 0.0, &zero, 1.0).unwrap();
        let mut cg = WeightedCgWorkspace::new(op.dimension()).unwrap();
        let mut sol = vec![0.0; op.dimension()];

        let (rep_pre, ms_med, ms_min, ms_max) = time_median_ms(reps, || {
            cg.solve_shifted_into(&op, 1.0, &rhs, &mut sol, Some(&pc), &cg_cfg)
                .unwrap()
        });
        let pde_err = sol
            .iter()
            .zip(&u_exact)
            .fold(0.0f64, |acc, (a, b)| acc.max((a - b).abs()))
            / max_abs(&u_exact);
        r1_rows.push(json!({
            "scheme": "r1_cartesian_line_tridiag",
            "grid": [m, m],
            "dofs": op.dimension(),
            "pde_rel_linf_error": pde_err,
            "w_pcg_iterations": rep_pre.iterations,
            "true_w_rel_residual": rep_pre.true_w_rel_residual,
            "wall_ms_median": ms_med,
            "wall_ms_min": ms_min,
            "wall_ms_max": ms_max,
        }));
    }

    let mut r2_rows = Vec::new();
    for m in [16usize, 32, 64] {
        let grid = CartesianGrid::new(&[m, m], &[1.0, 1.0], &[P, D]).unwrap();
        let op = CartesianLaplacian4Sbp::new(grid.clone(), &[1.0, 1.0]).unwrap();
        let (u_exact, rhs) = helmholtz_pd_manufactured(&grid);
        let mut pc = LineLowOrderSpdPreconditioner::for_cartesian(&op, 0).unwrap();
        pc.update(1.0).unwrap();
        let mut cg = WeightedCgWorkspace::new(op.dimension()).unwrap();
        let mut sol = vec![0.0; op.dimension()];

        let (rep_pre, ms_med, ms_min, ms_max) = time_median_ms(reps, || {
            cg.solve_shifted_into(&op, 1.0, &rhs, &mut sol, Some(&pc), &cg_cfg)
                .unwrap()
        });
        let pde_err = sol
            .iter()
            .zip(&u_exact)
            .fold(0.0f64, |acc, (a, b)| acc.max((a - b).abs()))
            / max_abs(&u_exact);
        r2_rows.push(json!({
            "scheme": "r2_cartesian_4sbp_line_low_order_spd",
            "grid": [m, m],
            "dofs": op.dimension(),
            "pde_rel_linf_error": pde_err,
            "w_pcg_iterations": rep_pre.iterations,
            "true_w_rel_residual": rep_pre.true_w_rel_residual,
            "wall_ms_median": ms_med,
            "wall_ms_min": ms_min,
            "wall_ms_max": ms_max,
        }));
    }

    let r1_128 = &r1_rows[2];
    let r2_16 = &r2_rows[0];
    let r2_32 = &r2_rows[1];
    let matched = if r2_16["pde_rel_linf_error"].as_f64().unwrap()
        <= r1_128["pde_rel_linf_error"].as_f64().unwrap()
    {
        r2_16
    } else {
        r2_32
    };
    let speedup =
        r1_128["wall_ms_median"].as_f64().unwrap() / matched["wall_ms_median"].as_f64().unwrap();

    json!({
        "r1_ladder": r1_rows,
        "r2_ladder": r2_rows,
        "matched_error_comparison": {
            "r1_grid": r1_128["grid"],
            "r1_error": r1_128["pde_rel_linf_error"],
            "r1_wall_ms": r1_128["wall_ms_median"],
            "r2_grid": matched["grid"],
            "r2_error": matched["pde_rel_linf_error"],
            "r2_wall_ms": matched["wall_ms_median"],
            "wall_speedup_r1_over_r2": speedup,
            "dof_reduction_r1_over_r2": r1_128["dofs"].as_f64().unwrap() / matched["dofs"].as_f64().unwrap(),
        },
    })
}

fn cartesian_heat_exact(grid: &CartesianGrid, d: [f64; 2], t: f64) -> Vec<f64> {
    let lam1 = d[0] * (2.0 * PI).powi(2) + d[1] * PI.powi(2);
    let lam2 = d[0] * (4.0 * PI).powi(2) + d[1] * (2.0 * PI).powi(2);
    let e1 = (-lam1 * t).exp();
    let e2 = (-lam2 * t).exp();
    (0..grid.count())
        .map(|cell| {
            let x = grid.centre(cell);
            e1 * (2.0 * PI * x[0]).cos() * (PI * x[1]).sin()
                + 0.5 * e2 * (4.0 * PI * x[0]).sin() * (2.0 * PI * x[1]).sin()
        })
        .collect()
}

fn bench_cartesian_rodas5p(reps: usize) -> Value {
    use Boundary::{DirichletZero as D, Periodic as P};
    let diff = [1.0, 0.05];
    let span = (0.0, 0.05);
    let linear = RoutingOptions::default().matrix_free;
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-10,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let sched = OutputSchedule::new(vec![span.0, span.1]).unwrap();

    type StagePcBuilder<'a> = &'a dyn Fn(&[f64]) -> Option<Box<dyn StagePreconditioner>>;

    let run_case = |label: &str,
                    op: Arc<dyn MolOperator>,
                    grid: &CartesianGrid,
                    make_pc: StagePcBuilder<'_>| {
        let problem = mol::ode_problem(op.clone()).unwrap();
        let y0 = cartesian_heat_exact(grid, diff, span.0);
        let y_exact = cartesian_heat_exact(grid, diff, span.1);
        let w = op.structure().weights();

        let ((res, pc_work), ms_med, ms_min, ms_max) = time_median_ms(reps, || {
            let mut work = Rodas5pMfFastWorkspace::new(&problem, &linear).unwrap();
            work.set_gmres_into(true);
            work.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .unwrap();
            work.set_stage_preconditioner(make_pc(&y0)).unwrap();
            let r = work
                .integrate_observed(&problem, span, &y0, &adaptive, &sched)
                .unwrap();
            assert!(r.observed.success, "ODE solve failed for {label}");
            let pw = work.stage_preconditioner_work();
            (r, pw)
        });

        let y_end = res.observed.y.last().unwrap();
        let rel_linf = y_end
            .iter()
            .zip(&y_exact)
            .fold(0.0f64, |acc, (a, b)| acc.max((a - b).abs()))
            / max_abs(&y_exact);
        let l2_num = neumaier(
            y_end
                .iter()
                .zip(&y_exact)
                .zip(w)
                .map(|((a, b), wi)| wi * (a - b).powi(2)),
        );
        let l2_den = neumaier(y_exact.iter().zip(w).map(|(b, wi)| wi * b * b));
        let rel_l2 = (l2_num / l2_den).sqrt();

        json!({
            "arm": label,
            "grid": grid.cells(),
            "dofs": op.dimension(),
            "pde_rel_linf_error": rel_linf,
            "pde_rel_l2_error": rel_l2,
            "accepted_steps": res.accepted_steps,
            "rejected_steps": res.rejected_steps,
            "rhs_calls": res.observed.counters.rhs_calls,
            "jvp_calls": res.observed.counters.jvp_calls,
            "linear_iterations": res.observed.counters.linear_iterations,
            "preconditioner_apps": pc_work.applications,
            "preconditioner_preparations": pc_work.preparations,
            "wall_ms_median": ms_med,
            "wall_ms_min": ms_min,
            "wall_ms_max": ms_max,
        })
    };

    let mut rows = Vec::new();

    // r=1 baseline at 64x64 (unpreconditioned and with fair LineTridiagonal stage PC).
    let g64 = CartesianGrid::new(&[64, 64], &[1.0, 1.0], &[P, D]).unwrap();
    let op_r1_64 = Arc::new(CartesianLaplacian::new(g64.clone(), &diff).unwrap());
    rows.push(run_case(
        "r1_64x64_unpreconditioned",
        op_r1_64.clone(),
        &g64,
        &|_| None,
    ));
    rows.push(run_case(
        "r1_64x64_line_tridiagonal",
        op_r1_64.clone(),
        &g64,
        &|y0| {
            Some(Box::new(
                LineTridiagonalStageAdapter::new(op_r1_64.as_ref(), 0, 0.0, y0).unwrap(),
            ))
        },
    ));

    // r=2 SBP at matched-or-better accuracy grids (24x24, 32x32) with pentadiagonal & low-order SPD.
    for m in [24usize, 32] {
        let g = CartesianGrid::new(&[m, m], &[1.0, 1.0], &[P, D]).unwrap();
        let op = Arc::new(CartesianLaplacian4Sbp::new(g.clone(), &diff).unwrap());
        rows.push(run_case(
            &format!("r2_{m}x{m}_pentadiagonal"),
            op.clone(),
            &g,
            &|y0| {
                Some(Box::new(
                    LinePentadiagonalStagePreconditioner::new(op.as_ref(), 0, 0.0, y0).unwrap(),
                ))
            },
        ));
        rows.push(run_case(
            &format!("r2_{m}x{m}_low_order_spd"),
            op.clone(),
            &g,
            &|_| {
                Some(Box::new(LineLowOrderSpdStagePreconditioner::new(
                    LineLowOrderSpdPreconditioner::for_cartesian(&op, 0).unwrap(),
                )))
            },
        ));
    }

    // Same-grid 64x64 preconditioner ablation on r=2 SBP.
    let op_r2_64 = Arc::new(CartesianLaplacian4Sbp::new(g64.clone(), &diff).unwrap());
    rows.push(run_case(
        "r2_64x64_unpreconditioned",
        op_r2_64.clone(),
        &g64,
        &|_| None,
    ));
    rows.push(run_case(
        "r2_64x64_low_order_spd",
        op_r2_64.clone(),
        &g64,
        &|_| {
            Some(Box::new(LineLowOrderSpdStagePreconditioner::new(
                LineLowOrderSpdPreconditioner::for_cartesian(&op_r2_64, 0).unwrap(),
            )))
        },
    ));
    rows.push(run_case(
        "r2_64x64_pentadiagonal",
        op_r2_64.clone(),
        &g64,
        &|y0| {
            Some(Box::new(
                LinePentadiagonalStagePreconditioner::new(op_r2_64.as_ref(), 0, 0.0, y0).unwrap(),
            ))
        },
    ));

    json!({
        "diffusivity": diff,
        "span": [span.0, span.1],
        "arms": rows,
    })
}

fn sphere_exact_state(grid: &SphereGrid, diff: f64, t: f64) -> Vec<f64> {
    let r2 = grid.radius() * grid.radius();
    let e1 = (-diff * 2.0 / r2 * t).exp();
    let e2 = (-diff * 6.0 / r2 * t).exp();
    (0..grid.count())
        .map(|cell| {
            let (th, ph) = grid.centre(cell);
            1.0 + 0.4 * e1 * th.cos()
                + 0.3 * e2 * (1.5 * th.cos().powi(2) - 0.5)
                + 0.25 * e1 * th.sin() * ph.cos()
                + 0.2 * e2 * th.sin().powi(2) * (2.0 * ph).cos()
        })
        .collect()
}

fn bench_sphere_rodas5p(reps: usize) -> Value {
    let radius = 2.0;
    let diff = 0.5;
    let span = (0.0, 0.15);
    let linear = RoutingOptions::default().matrix_free;
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-10,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let sched = OutputSchedule::new(vec![span.0, span.1]).unwrap();

    type StagePcBuilder<'a> = &'a dyn Fn(&[f64]) -> Option<Box<dyn StagePreconditioner>>;

    let run_case =
        |label: &str, op: Arc<dyn MolOperator>, grid: &SphereGrid, make_pc: StagePcBuilder<'_>| {
            let problem = mol::ode_problem(op.clone()).unwrap();
            let y0 = sphere_exact_state(grid, diff, span.0);
            let y_exact = sphere_exact_state(grid, diff, span.1);
            let w = op.structure().weights();

            let ((res, pc_work), ms_med, ms_min, ms_max) = time_median_ms(reps, || {
                let mut work = Rodas5pMfFastWorkspace::new(&problem, &linear).unwrap();
                work.set_gmres_into(true);
                work.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                    .unwrap();
                work.set_stage_preconditioner(make_pc(&y0)).unwrap();
                let r = work
                    .integrate_observed(&problem, span, &y0, &adaptive, &sched)
                    .unwrap();
                assert!(r.observed.success, "Sphere ODE solve failed for {label}");
                let pw = work.stage_preconditioner_work();
                (r, pw)
            });

            let y_end = res.observed.y.last().unwrap();
            let mass0 = neumaier(y0.iter().zip(w).map(|(a, b)| a * b));
            let mass1 = neumaier(y_end.iter().zip(w).map(|(a, b)| a * b));
            let mass_defect = (mass1 - mass0).abs() / mass0.abs();

            let mut band_err = 0.0f64;
            let mut band_scale = 0.0f64;
            let mut l2_num = 0.0f64;
            let mut l2_den = 0.0f64;
            for cell in 0..grid.count() {
                let (th, _) = grid.centre(cell);
                let e = (y_end[cell] - y_exact[cell]).abs();
                l2_num += w[cell] * e * e;
                l2_den += w[cell] * y_exact[cell] * y_exact[cell];
                if (PI / 6.0..=5.0 * PI / 6.0).contains(&th) {
                    band_err = band_err.max(e);
                    band_scale = band_scale.max(y_exact[cell].abs());
                }
            }

            json!({
                "arm": label,
                "grid": [grid.rings(), grid.longitudes()],
                "dofs": op.dimension(),
                "band_rel_linf_error": band_err / band_scale,
                "global_rel_l2_error": (l2_num / l2_den).sqrt(),
                "mass_rel_defect": mass_defect,
                "accepted_steps": res.accepted_steps,
                "jvp_calls": res.observed.counters.jvp_calls,
                "linear_iterations": res.observed.counters.linear_iterations,
                "preconditioner_apps": pc_work.applications,
                "wall_ms_median": ms_med,
                "wall_ms_min": ms_min,
                "wall_ms_max": ms_max,
            })
        };

    let mut rows = Vec::new();

    for nt in [32usize, 64] {
        let g = SphereGrid::new(nt, 2 * nt, radius).unwrap();
        let op = Arc::new(SphereLaplacian::new(g.clone(), diff).unwrap());
        rows.push(run_case(
            &format!("r1_sphere_{nt}x{}_line_tridiag", 2 * nt),
            op.clone(),
            &g,
            &|y0| {
                Some(Box::new(
                    LineTridiagonalStageAdapter::new(op.as_ref(), 0, 0.0, y0).unwrap(),
                ))
            },
        ));
    }

    let g16 = SphereGrid::new(16, 32, radius).unwrap();
    let op_r2_16 = Arc::new(SphereLaplacian4Fv::new(g16.clone(), diff).unwrap());
    rows.push(run_case(
        "r2_sphere_16x32_pentadiagonal",
        op_r2_16.clone(),
        &g16,
        &|y0| {
            Some(Box::new(
                LinePentadiagonalStagePreconditioner::new(op_r2_16.as_ref(), 0, 0.0, y0).unwrap(),
            ))
        },
    ));

    let g32 = SphereGrid::new(32, 64, radius).unwrap();
    let op_r2_32 = Arc::new(SphereLaplacian4Fv::new(g32.clone(), diff).unwrap());
    rows.push(run_case(
        "r2_sphere_32x64_unpreconditioned",
        op_r2_32.clone(),
        &g32,
        &|_| None,
    ));
    rows.push(run_case(
        "r2_sphere_32x64_low_order_spd",
        op_r2_32.clone(),
        &g32,
        &|_| {
            Some(Box::new(LineLowOrderSpdStagePreconditioner::new(
                LineLowOrderSpdPreconditioner::for_sphere(&op_r2_32, 0).unwrap(),
            )))
        },
    ));
    rows.push(run_case(
        "r2_sphere_32x64_pentadiagonal",
        op_r2_32.clone(),
        &g32,
        &|y0| {
            Some(Box::new(
                LinePentadiagonalStagePreconditioner::new(op_r2_32.as_ref(), 0, 0.0, y0).unwrap(),
            ))
        },
    ));

    json!({
        "radius": radius,
        "diffusivity": diff,
        "span": [span.0, span.1],
        "arms": rows,
    })
}

fn bench_serial_vs_rayon(reps: usize) -> Value {
    use Boundary::{DirichletZero as D, NeumannZero as N, Periodic as P};
    let par = SpatialExecMode::RayonParallel { min_cells: 4096 };
    let iters_per_rep = 20usize;

    let cart_s =
        CartesianLaplacian4Sbp::cuboid([48, 48, 48], [1.0, 2.0, 0.5], [1.0, 0.5, 0.2], [P, N, D])
            .unwrap();
    let cart_p = cart_s.clone().with_exec_mode(par);

    let sph_s = SphereLaplacian4Fv::new(SphereGrid::new(128, 256, 2.0).unwrap(), 0.5).unwrap();
    let sph_p = sph_s.clone().with_exec_mode(par);

    let bench_pair = |label: &str, serial: &dyn MolOperator, parallel: &dyn MolOperator| {
        let n = serial.dimension();
        let u: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.013).sin()).collect();
        let mut out_s = vec![0.0; n];
        let mut out_p = vec![0.0; n];

        let (_, ms_s, _, _) = time_median_ms(reps, || {
            for _ in 0..iters_per_rep {
                serial.apply_into(0.0, black_box(&u), &mut out_s).unwrap();
            }
            black_box(out_s[0])
        });
        let (_, ms_p, _, _) = time_median_ms(reps, || {
            for _ in 0..iters_per_rep {
                parallel.apply_into(0.0, black_box(&u), &mut out_p).unwrap();
            }
            black_box(out_p[0])
        });
        let bitwise = out_s
            .iter()
            .zip(&out_p)
            .all(|(a, b)| a.to_bits() == b.to_bits());
        assert!(
            bitwise,
            "{label}: Serial vs RayonParallel was not bitwise identical"
        );

        json!({
            "case": label,
            "dofs": n,
            "applies_per_rep": iters_per_rep,
            "serial_ms_median": ms_s,
            "rayon_ms_median": ms_p,
            "speedup": ms_s / ms_p,
            "bitwise_identical": bitwise,
        })
    };

    json!([
        bench_pair("CartesianLaplacian4Sbp_3D_48x48x48", &cart_s, &cart_p),
        bench_pair("SphereLaplacian4Fv_128x256", &sph_s, &sph_p),
    ])
}

fn run_allocation_audit() -> Value {
    use Boundary::{DirichletZero as D, Periodic as P};

    let cart = CartesianLaplacian4Sbp::rectangle([16, 16], [1.0, 1.0], [1.0, 0.2], [P, D]).unwrap();
    let gs = GrayScott4Sbp::new(
        CartesianGrid::new(&[12, 12], &[1.0, 1.0], &[P, P]).unwrap(),
        2e-3,
        1e-3,
        0.04,
        0.06,
    )
    .unwrap();
    let sph = SphereLaplacian4Fv::new(SphereGrid::new(16, 32, 2.0).unwrap(), 0.5).unwrap();

    let mut cart_penta = LinePentadiagonalPreconditioner::new(cart.structure(), 0).unwrap();
    let mut cart_spd = LineLowOrderSpdPreconditioner::for_cartesian(&cart, 0).unwrap();
    let mut cg = WeightedCgWorkspace::new(cart.dimension()).unwrap();

    let u_c = vec![0.5; cart.dimension()];
    let v_c = vec![0.25; cart.dimension()];
    let mut out_c = vec![0.0; cart.dimension()];
    let mut vals_c = vec![0.0; cart.structure().pattern().nnz()];
    let ((), c_reqs, c_bytes) = audit_allocs(|| {
        cart.apply_into(0.0, &u_c, &mut out_c).unwrap();
        cart.jvp_into(0.0, &u_c, &v_c, &mut out_c).unwrap();
        cart.jacobian_values_into(0.0, &u_c, &mut vals_c).unwrap();
        cart_penta.update(&cart, 0.0, &u_c, 50.0).unwrap();
        cart_penta.apply(&v_c, &mut out_c).unwrap();
        cart_spd.update(50.0).unwrap();
        cart_spd.apply(&v_c, &mut out_c).unwrap();
        let rep = cg
            .solve_shifted_into(
                &cart,
                50.0,
                &v_c,
                &mut out_c,
                Some(&cart_spd),
                &WeightedCgConfig::default(),
            )
            .unwrap();
        assert!(rep.converged);
    });
    assert_eq!(c_reqs, 0, "Cartesian hot loop allocated {c_reqs} times");

    let u_g = vec![0.6; gs.dimension()];
    let v_g = vec![0.1; gs.dimension()];
    let mut out_g = vec![0.0; gs.dimension()];
    let ((), g_reqs, g_bytes) = audit_allocs(|| {
        gs.apply_into(0.0, &u_g, &mut out_g).unwrap();
        gs.jvp_into(0.0, &u_g, &v_g, &mut out_g).unwrap();
    });
    assert_eq!(g_reqs, 0, "GrayScott4Sbp hot loop allocated {g_reqs} times");

    let u_s = vec![0.8; sph.dimension()];
    let v_s = vec![0.2; sph.dimension()];
    let mut out_s = vec![0.0; sph.dimension()];
    let mut sph_penta = LinePentadiagonalPreconditioner::new(sph.structure(), 0).unwrap();
    let mut sph_spd = LineLowOrderSpdPreconditioner::for_sphere(&sph, 0).unwrap();
    let ((), s_reqs, s_bytes) = audit_allocs(|| {
        sph.apply_into(0.0, &u_s, &mut out_s).unwrap();
        sph.jvp_into(0.0, &u_s, &v_s, &mut out_s).unwrap();
        sph_penta.update(&sph, 0.0, &u_s, 50.0).unwrap();
        sph_penta.apply(&v_s, &mut out_s).unwrap();
        sph_spd.update(50.0).unwrap();
        sph_spd.apply(&v_s, &mut out_s).unwrap();
    });
    assert_eq!(s_reqs, 0, "Sphere FV4 hot loop allocated {s_reqs} times");

    json!({
        "cartesian_plus_precond_plus_wcg": {"alloc_requests": c_reqs, "alloc_bytes": c_bytes},
        "gray_scott_4sbp": {"alloc_requests": g_reqs, "alloc_bytes": g_bytes},
        "sphere_fv4_plus_precond": {"alloc_requests": s_reqs, "alloc_bytes": s_bytes},
    })
}

fn parse_args() -> (Option<String>, usize) {
    let mut args = std::env::args().skip(1);
    let mut out_path = None;
    let mut reps = 3usize;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--out" => {
                out_path = Some(args.next().expect("--out requires a path argument"));
            }
            "--reps" => {
                let raw = args.next().expect("--reps requires a positive integer");
                reps = raw.parse::<usize>().expect("--reps must be an integer");
                assert!(reps >= 1, "--reps must be >= 1");
            }
            other => panic!("unknown argument: {other}"),
        }
    }
    (out_path, reps)
}

fn main() {
    let (out_path, reps) = parse_args();
    let report = json!({
        "benchmark": "mol_v2_r2_same_error_bench",
        "reps": reps,
        "rayon_threads": rayon::current_num_threads(),
        "same_error_cartesian_helmholtz_2d": bench_helmholtz_2d(reps),
        "same_error_cartesian_time_integration_rodas5p": bench_cartesian_rodas5p(reps),
        "same_error_sphere_time_integration_rodas5p": bench_sphere_rodas5p(reps),
        "serial_vs_rayon_parallel_throughput": bench_serial_vs_rayon(reps),
        "hot_loop_allocation_audit": run_allocation_audit(),
    });

    let serialized = serde_json::to_string_pretty(&report).expect("serialize JSON report");
    if let Some(path) = out_path {
        let p = Path::new(&path);
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).expect("create output directory");
        }
        fs::write(p, &serialized).expect("write benchmark report");
    }
    println!("{serialized}");
}
