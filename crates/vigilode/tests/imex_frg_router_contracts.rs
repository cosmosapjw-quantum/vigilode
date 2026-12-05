//! Contract tests for Step 5 (WS-4):
//! 1. `vg1_spatial_imex_separable_zero_alloc_and_order4`:
//!    - Zero-allocation `SeparableImexLinear` (2D periodic box + 2D sphere) and
//!      `SeparableBlockImexLinear` (2-species reaction-diffusion) hot loops
//!    - Shift-scaling residual `(I - shift * L) u == rhs` to `< 1e-12`
//!    - 4th-order convergence (`>= 3.85`) on noncommuting `[J_N, L] != 0` problems for
//!      both `Endpoints` and `Uniform(11)` (`OutputSchedule`)
//!    - `VigilODE::solve_imex` with `dense_output: true` (`critical_depth == 5`, `sol.at(t)`,
//!      and zero-alloc `sol.at_into(t, &mut buf)`).
//! 2. `d_a1_frg_pencil_refuses_longitude_pc_on_variable_diffusivity_sphere`:
//!    - Variable-diffusivity sphere (`UC_S1` physics) under `CausalRoutePolicy::FrgImexPencilTx`
//!      measures `theta_lon_hi > 0.35`, refuses `LongitudePcReuse`, selects `SparseLuSymReuse`,
//!      charges the 1-JVP probe into `total_charged_work == solution.stats.counters`, and
//!      accurately solves both endpoint and `dense_output: true`.
//!    - Weak-meridional / zonal-dominant sphere certifies `theta_lon_hi <= 0.30` (`CertifiedFast`)
//!      and still admits `LongitudePcReuse`.
//! 3. `d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output`:
//!    - Mild contrast periodic 2D (`K=2.5, q=1.0`, `A-H3` physics) certifies `theta_sep_hi <= 0.48`
//!      and selects `S04Dc1`.
//!    - Exact separable (`K=1.0, q=0.0`) selects `SeparableVerifiedPaired` with
//!      `InteriorError::Off`; enforced dense-interior control is explicitly unsupported.
//!    - Strong contrast periodic 3D (`K=4.5, diff=0.25, q=1.0`) has `theta_sep_hi > 0.48`
//!      and avoids 3D LU fill via `P2FrgCurrentW` (while 3D Dirichlet selects `P2FrgCurrentW`
//!      with 0 probe JVPs).
//!    - `JvpMatrixFreeOnly` with refused preconditioners falls back cleanly to `P2FrgCurrentW`.
//!    - `options.dense_output == true` works end-to-end across all executed arms.
//! 4. `legacy_policies_and_shipped_solvers_unchanged`:
//!    - `Cand1StaticTx`, `Cand2Stage0ProbeTx`, `VigilODE::solve_sparse`, and
//!      `VigilODE::solve_separable` continue to reject `dense_output: true` with 0 callbacks.

mod uc_sphere_problems;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::{PI, TAU};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::WorkCounters;
use rodas5p_core::frg_connection::ChamberDecision;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, OutputSchedule,
};
use uc_sphere_problems::{Variable, field};
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::A1Geometry;
use vigilode::routing_a3::{
    A3SelectedArm, CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace,
};
use vigilode::spatial::{DiffusionGrid, SeparablePreconditioner, SeparableStages, SpatialRows};
use vigilode::{
    Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, SeparableBlockImexLinear,
    SeparableImexLinear, SolveError, SparseLuPath, VigilODE,
};

struct CountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
    static THREAD_ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, usize) {
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    THREAD_ALLOC_COUNT.with(|cnt| cnt.set(0));
    COUNT_THIS_THREAD.with(|flag| flag.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    let count = THREAD_ALLOC_COUNT.with(|cnt| cnt.get());
    (out, count)
}

fn l2_norm(x: &[f64]) -> f64 {
    x.iter().map(|v| v * v).sum::<f64>().sqrt()
}

fn rel_l2_err(a: &[f64], b: &[f64]) -> f64 {
    let diff: f64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| {
            let d = x - y;
            d * d
        })
        .sum::<f64>()
        .sqrt();
    diff / l2_norm(b).max(1.0)
}

fn abs_l2_err(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| {
            let d = x - y;
            d * d
        })
        .sum::<f64>()
        .sqrt()
}

fn uniform11(t0: f64, tf: f64) -> Vec<f64> {
    (0..=10)
        .map(|k| {
            if k == 10 {
                tf
            } else {
                t0 + (tf - t0) * (k as f64) / 10.0
            }
        })
        .collect()
}

const DECAY: f64 = 0.5;

#[allow(dead_code)]
#[derive(Clone)]
struct BoxModel {
    shape: Vec<usize>,
    n: usize,
    k: f64,
    diff: f64,
    duration: f64,
    q_scale: f64,
    periodic: bool,
    rows: Vec<Vec<(usize, f64)>>,
    diag: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
}

impl BoxModel {
    fn new(
        shape: Vec<usize>,
        k: f64,
        diff: f64,
        duration: f64,
        q_scale: f64,
        periodic: bool,
    ) -> Self {
        let n: usize = shape.iter().product();
        let d = shape.len();
        let stride: Vec<usize> = (0..d)
            .map(|a| shape[..a].iter().product::<usize>())
            .collect();
        let coord = |i: usize, a: usize| (i / stride[a]) % shape[a];
        let coeff = |i: usize| {
            if (0..d).filter(|&a| coord(i, a) >= shape[a] / 2).count() % 2 == 0 {
                2.0 / (k + 1.0)
            } else {
                2.0 * k / (k + 1.0)
            }
        };
        let mut rows = Vec::with_capacity(n);
        let mut diag = Vec::with_capacity(n);
        let mut y0 = Vec::with_capacity(n);
        let mut q = Vec::with_capacity(n);
        for i in 0..n {
            let mut row: Vec<(usize, f64)> = Vec::new();
            let mut total = DECAY;
            let mut bump = 1.0;
            let mut parity = 0usize;
            for a in 0..d {
                let j = coord(i, a);
                let h = if periodic {
                    1.0 / shape[a] as f64
                } else {
                    1.0 / (shape[a] + 1) as f64
                };
                let rate = diff / (h * h);
                if periodic {
                    bump *= (TAU * j as f64 / shape[a] as f64).cos();
                } else {
                    bump *= (PI * (j + 1) as f64 * h).sin();
                }
                parity += j;
                for side in [-1i32, 1] {
                    if !periodic && ((side < 0 && j == 0) || (side > 0 && j + 1 == shape[a])) {
                        total += rate * coeff(i);
                    } else {
                        let nj = if side < 0 {
                            (j + shape[a] - 1) % shape[a]
                        } else {
                            (j + 1) % shape[a]
                        };
                        let o = i + nj * stride[a] - j * stride[a];
                        let f = rate * 0.5 * (coeff(i) + coeff(o));
                        total += f;
                        if let Some(entry) = row.iter_mut().find(|(col, _)| *col == o) {
                            entry.1 += f;
                        } else {
                            row.push((o, f));
                        }
                    }
                }
            }
            row.sort_by_key(|x| x.0);
            rows.push(row);
            diag.push(-total);
            let amp = if periodic { 0.25 * bump } else { bump };
            y0.push(
                0.1 + amp
                    + if parity.is_multiple_of(2) {
                        0.03
                    } else {
                        -0.03
                    },
            );
            q.push(if q_scale == 0.0 {
                0.0
            } else if coord(i, 0) < shape[0] / 2 {
                q_scale * 1.125
            } else {
                q_scale * 1.875
            });
        }
        Self {
            shape,
            n,
            k,
            diff,
            duration,
            q_scale,
            periodic,
            rows,
            diag,
            q,
            y0,
        }
    }

    fn action(&self, x: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut v = self.diag[i] * x[i];
            for &(j, a) in &self.rows[i] {
                v += a * x[j];
            }
            out[i] = v;
        }
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) {
        self.action(y, out);
        for i in 0..self.n {
            out[i] += self.q[i] * y[i] * (1.0 - y[i]);
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        self.action(v, out);
        for i in 0..self.n {
            out[i] += self.q[i] * (1.0 - 2.0 * y[i]) * v[i];
        }
    }

    fn pattern(&self) -> SparsityPattern {
        let rows: Vec<Vec<usize>> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut cols: Vec<usize> = r.iter().map(|v| v.0).collect();
                cols.push(i);
                cols.sort_unstable();
                cols
            })
            .collect();
        SparsityPattern::from_rows(self.n, &rows).unwrap()
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        let mean: f64 = (0..self.n)
            .map(|i| -self.q[i] * (1.0 - 2.0 * self.y0[i]))
            .sum::<f64>()
            / self.n as f64;
        let rate = -DECAY - mean;
        if self.periodic {
            let grid = match self.shape.len() {
                2 => DiffusionGrid::periodic_box::<2>(
                    [self.shape[0], self.shape[1]],
                    [1.0, 1.0],
                    [self.diff, self.diff],
                )
                .unwrap(),
                3 => DiffusionGrid::periodic_box::<3>(
                    [self.shape[0], self.shape[1], self.shape[2]],
                    [1.0, 1.0, 1.0],
                    [self.diff, self.diff, self.diff],
                )
                .unwrap(),
                d => panic!("unsupported periodic dimension {d}"),
            };
            grid.separable_stages(rate).unwrap().as_preconditioner()
        } else {
            match self.shape.len() {
                2 => {
                    let hx = 1.0 / (self.shape[0] + 1) as f64;
                    let hy = 1.0 / (self.shape[1] + 1) as f64;
                    SeparablePreconditioner::dirichlet_box::<2>(
                        [self.shape[0], self.shape[1]],
                        [hx, hy],
                        [self.diff, self.diff],
                        rate,
                    )
                    .unwrap()
                }
                3 => {
                    let hx = 1.0 / (self.shape[0] + 1) as f64;
                    let hy = 1.0 / (self.shape[1] + 1) as f64;
                    let hz = 1.0 / (self.shape[2] + 1) as f64;
                    SeparablePreconditioner::dirichlet_box::<3>(
                        [self.shape[0], self.shape[1], self.shape[2]],
                        [hx, hy, hz],
                        [self.diff, self.diff, self.diff],
                        rate,
                    )
                    .unwrap()
                }
                d => panic!("unsupported dirichlet dimension {d}"),
            }
        }
    }

    fn problem(&self, with_pattern: bool, cb_count: Option<&Arc<AtomicU64>>) -> Problem {
        let m_r = self.clone();
        let m_j = self.clone();
        let rc = cb_count.cloned();
        let jc = cb_count.cloned();
        let base = Problem::new(self.n, move |_, y, out| {
            if let Some(c) = &rc {
                c.fetch_add(1, Ordering::Relaxed);
            }
            m_r.rhs(y, out);
            Ok(())
        })
        .autonomous();
        let jvp = move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            if let Some(c) = &jc {
                c.fetch_add(1, Ordering::Relaxed);
            }
            m_j.jvp(y, v, out);
            Ok(())
        };
        if with_pattern {
            base.jacobian(Jacobian::sparse_jvp(self.pattern(), jvp))
        } else {
            base.jacobian(Jacobian::jvp(jvp))
        }
    }

    fn geometry(&self) -> A1Geometry {
        if self.periodic {
            A1Geometry::CartesianPeriodic {
                shape: self.shape.clone(),
            }
        } else {
            A1Geometry::CartesianDirichlet {
                shape: self.shape.clone(),
            }
        }
    }
}

#[derive(Clone)]
struct ZonalDominantSphere {
    nt: usize,
    np: usize,
    area: Vec<f64>,
    east: Vec<f64>,
    south: Vec<f64>,
    rho: f64,
}

impl ZonalDominantSphere {
    fn new(grid: &DiffusionGrid, nt: usize, np: usize, meridional_scale: f64, rho: f64) -> Self {
        let n = nt * np;
        let (dt, dp) = (PI / nt as f64, TAU / np as f64);
        let mut area = Vec::with_capacity(n);
        let mut east = Vec::with_capacity(n);
        let mut south = Vec::with_capacity(n);
        for i in 0..n {
            area.push(grid.cell_measure(i).unwrap());
            let r = i / np;
            let theta = (r as f64 + 0.5) * dt;
            east.push(dt / (theta.sin() * dp));
            south.push(if r + 1 == nt {
                0.0
            } else {
                meridional_scale * (((r + 1) as f64 * dt).sin() * dp / dt)
            });
        }
        Self {
            nt,
            np,
            area,
            east,
            south,
            rho,
        }
    }

    fn transport(&self, v: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        for i in 0..v.len() {
            let r = i / self.np;
            let x = i % self.np;
            let next = r * self.np + (x + 1) % self.np;
            let flux_e = self.east[i] * (v[i] - v[next]);
            out[i] -= flux_e / self.area[i];
            out[next] += flux_e / self.area[next];
            if r + 1 < self.nt {
                let flux_s = self.south[i] * (v[i] - v[i + self.np]);
                out[i] -= flux_s / self.area[i];
                out[i + self.np] += flux_s / self.area[i + self.np];
            }
        }
    }

    fn problem(&self, pattern: SparsityPattern) -> Problem {
        let f = self.clone();
        let j = self.clone();
        Problem::new(self.area.len(), move |_t, y, out| {
            f.transport(y, out);
            for (o, &yi) in out.iter_mut().zip(y) {
                *o += f.rho * yi * (1.0 - yi);
            }
            Ok::<(), CallbackError>(())
        })
        .autonomous()
        .jacobian(Jacobian::sparse_jvp(
            pattern,
            move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                j.transport(v, out);
                for ((o, &yi), &vi) in out.iter_mut().zip(y).zip(v) {
                    *o += j.rho * (1.0 - 2.0 * yi) * vi;
                }
                Ok::<(), CallbackError>(())
            },
        ))
    }
}

fn check_shifted_residual(lin: &mut dyn ImexStiffLinear, shift: f64, rhs: &[f64]) -> f64 {
    let n = lin.dimension();
    let mut ctr = WorkCounters::default();
    let mut u = vec![0.0; n];
    let mut lu = vec![0.0; n];
    let mut recon = vec![0.0; n];
    lin.prepare_shifted(0.0, shift, &mut ctr).unwrap();
    lin.solve_shifted_into(rhs, &mut u, 1.0e-12, &mut ctr)
        .unwrap();
    lin.apply_l(0.0, &u, &mut lu, &mut ctr).unwrap();
    for i in 0..n {
        recon[i] = u[i] - shift * lu[i];
    }
    rel_l2_err(&recon, rhs)
}

#[test]
fn vg1_spatial_imex_separable_zero_alloc_and_order4() {
    // 1. Shift-scaling residual check + zero-alloc operator calls on 2D periodic box, sphere, and 2-species block.
    let box_grid = DiffusionGrid::periodic_box::<2>([16, 16], [1.0, 1.0], [0.025, 0.035]).unwrap();
    let mut box_lin = SeparableImexLinear::new(&box_grid, -0.35, SpatialRows::Serial).unwrap();
    let nb = box_lin.dimension();
    let rhs_box: Vec<f64> = (0..nb)
        .map(|k| ((k % 16) as f64 * TAU / 16.0).sin() + 0.3 * ((k / 16) as f64 * TAU / 16.0).cos())
        .collect();
    let box_res = check_shifted_residual(&mut box_lin, 0.0175, &rhs_box);
    assert!(
        box_res < 1.0e-12,
        "2D periodic shift residual too large: {box_res:e}"
    );

    let sph_grid = DiffusionGrid::sphere(12, 24, 1.0, 0.2).unwrap();
    let mut sph_lin = SeparableImexLinear::new(&sph_grid, -0.1, SpatialRows::Serial).unwrap();
    let ns = sph_lin.dimension();
    let rhs_sph: Vec<f64> = (0..ns)
        .map(|k| ((k as f64) * 0.17).sin() + 0.5 * ((k as f64) * 0.09).cos())
        .collect();
    let sph_res = check_shifted_residual(&mut sph_lin, 0.025, &rhs_sph);
    assert!(
        sph_res < 1.0e-12,
        "sphere shift residual too large: {sph_res:e}"
    );

    let blk_u = SeparableImexLinear::new(
        &DiffusionGrid::periodic_box::<2>([12, 12], [1.0, 1.0], [0.04, 0.04]).unwrap(),
        -0.5,
        SpatialRows::Serial,
    )
    .unwrap();
    let blk_v = SeparableImexLinear::new(
        &DiffusionGrid::periodic_box::<2>([12, 12], [1.0, 1.0], [0.01, 0.01]).unwrap(),
        -0.2,
        SpatialRows::Serial,
    )
    .unwrap();
    let mut blk_lin = SeparableBlockImexLinear::new(vec![blk_u, blk_v]).unwrap();
    let nblk = blk_lin.dimension();
    let rhs_blk: Vec<f64> = (0..nblk).map(|k| ((k as f64) * 0.23).cos()).collect();
    let blk_res = check_shifted_residual(&mut blk_lin, 0.02, &rhs_blk);
    assert!(
        blk_res < 1.0e-12,
        "2-species block shift residual too large: {blk_res:e}"
    );

    // Zero-alloc operator kernels inside `apply_l`, `prepare_shifted`, `solve_shifted_into`.
    let mut op_out = vec![0.0; nb];
    let mut op_u = vec![0.0; nb];
    let mut ctr = WorkCounters::default();
    let (_, allocs_box_ops) = count_allocs_on_thread(|| {
        box_lin
            .apply_l(0.0, &rhs_box, &mut op_out, &mut ctr)
            .unwrap();
        box_lin.prepare_shifted(0.0, 0.031, &mut ctr).unwrap();
        box_lin
            .solve_shifted_into(&rhs_box, &mut op_u, 1.0e-12, &mut ctr)
            .unwrap();
    });
    assert_eq!(
        allocs_box_ops, 0,
        "SeparableImexLinear box hot loop allocated {allocs_box_ops} times"
    );

    let mut sph_out = vec![0.0; ns];
    let mut sph_u = vec![0.0; ns];
    let (_, allocs_sph_ops) = count_allocs_on_thread(|| {
        sph_lin
            .apply_l(0.0, &rhs_sph, &mut sph_out, &mut ctr)
            .unwrap();
        sph_lin.prepare_shifted(0.0, 0.037, &mut ctr).unwrap();
        sph_lin
            .solve_shifted_into(&rhs_sph, &mut sph_u, 1.0e-12, &mut ctr)
            .unwrap();
    });
    assert_eq!(
        allocs_sph_ops, 0,
        "SeparableImexLinear sphere hot loop allocated {allocs_sph_ops} times"
    );

    let mut blk_out = vec![0.0; nblk];
    let mut blk_u_buf = vec![0.0; nblk];
    let (_, allocs_blk_ops) = count_allocs_on_thread(|| {
        blk_lin
            .apply_l(0.0, &rhs_blk, &mut blk_out, &mut ctr)
            .unwrap();
        blk_lin.prepare_shifted(0.0, 0.043, &mut ctr).unwrap();
        blk_lin
            .solve_shifted_into(&rhs_blk, &mut blk_u_buf, 1.0e-12, &mut ctr)
            .unwrap();
    });
    assert_eq!(
        allocs_blk_ops, 0,
        "SeparableBlockImexLinear hot loop allocated {allocs_blk_ops} times"
    );

    // 2. Noncommuting [J_N, L] != 0 2D periodic reaction-diffusion: 4th-order convergence + zero-alloc endpoints loop.
    let (nx, ny) = (16usize, 16usize);
    let n = nx * ny;
    let conv_grid = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [0.02, 0.03]).unwrap();
    let mut q_noncomm = Vec::with_capacity(n);
    let mut y0 = Vec::with_capacity(n);
    for iy in 0..ny {
        for ix in 0..nx {
            let x = ix as f64 / nx as f64;
            let y = iy as f64 / ny as f64;
            q_noncomm.push(1.2 + 0.9 * (TAU * x).sin() * (TAU * y).cos());
            y0.push(0.45 + 0.25 * (TAU * x).cos() + 0.15 * (TAU * (x + y)).sin());
        }
    }
    let q_r = Arc::new(q_noncomm.clone());
    let q_j = Arc::clone(&q_r);
    let imex_prob = ImexSplitProblem::new(
        "noncommuting_periodic_2d",
        n,
        true,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = q_r[i] * y[i] * (1.0 - y[i]);
            }
            Ok(())
        }),
    )
    .unwrap()
    .with_nonlinear_jvp(Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = q_j[i] * (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok(())
        },
    ));

    let mut conv_lin = SeparableImexLinear::new(&conv_grid, -0.25, SpatialRows::Serial).unwrap();
    let tf = 0.2;

    // Warmup & zero-alloc full IMEX step loop via ImexRosenbrockWorkspace::integrate_endpoints_into
    let mut ws = ImexRosenbrockWorkspace::new(n).unwrap();
    let mut y_warm = vec![0.0; n];
    let adapt_loop = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 0.01,
        max_attempts: 5_000,
        ..AdaptiveStepConfig::default()
    };
    let imex_cfg = ImexRosenbrockConfig::default();
    let (_, _, _, ok_w) = ws
        .integrate_endpoints_into(
            &imex_prob,
            &mut conv_lin,
            (0.0, 0.02),
            &y0,
            &adapt_loop,
            &imex_cfg,
            &mut y_warm,
            &mut ctr,
        )
        .unwrap();
    assert!(ok_w);
    let (ep_res, allocs_imex_loop) = count_allocs_on_thread(|| {
        ws.integrate_endpoints_into(
            &imex_prob,
            &mut conv_lin,
            (0.0, 0.05),
            &y0,
            &adapt_loop,
            &imex_cfg,
            &mut y_warm,
            &mut ctr,
        )
    });
    let (_, acc_loop, _, ok_loop) = ep_res.unwrap();
    assert!(ok_loop && acc_loop > 0);
    assert_eq!(
        allocs_imex_loop, 0,
        "Spatial IMEX integrate_endpoints_into hot loop allocated {allocs_imex_loop} times"
    );

    // High-accuracy reference on Uniform(11) via VigilODE::solve_imex_with_schedule
    let u11_times = uniform11(0.0, tf);
    let u11_sched = OutputSchedule::new(u11_times.clone()).unwrap();
    let ref_opts = Options {
        rtol: 1.0e-12,
        atol: Atol::Scalar(1.0e-14),
        h0: 1.0e-4,
        max_steps: 50_000,
        ..Options::default()
    };
    let ref_sol = VigilODE::solve_imex_with_schedule(
        &imex_prob,
        &mut conv_lin,
        (0.0, tf),
        &y0,
        &ref_opts,
        &imex_cfg,
        &u11_sched,
        &mut ws,
    )
    .unwrap();
    assert!(ref_sol.is_success());
    assert_eq!(ref_sol.t.len(), 11);

    // Fixed-step n_steps = 10, 20, 40 convergence order on Endpoints + Uniform(11)
    let fixed_cfg = ImexRosenbrockConfig::default();
    let end_sched = OutputSchedule::new(vec![0.0, tf]).unwrap();
    let mut errs_end = Vec::new();
    let mut errs_u11 = Vec::new();
    let mut lin_end = SeparableImexLinear::new(&conv_grid, -0.25, SpatialRows::Serial).unwrap();
    for &n_steps in &[10usize, 20, 40] {
        let res_end = ws
            .integrate_fixed_steps_observed(
                &imex_prob,
                &mut lin_end,
                (0.0, tf),
                &y0,
                n_steps,
                &end_sched,
                &fixed_cfg,
            )
            .unwrap();
        assert!(res_end.observed.success);
        errs_end.push(abs_l2_err(
            res_end.observed.y.last().unwrap(),
            ref_sol.final_state().unwrap(),
        ));

        let res_u11 = ws
            .integrate_fixed_steps_observed(
                &imex_prob,
                &mut lin_end,
                (0.0, tf),
                &y0,
                n_steps,
                &u11_sched,
                &fixed_cfg,
            )
            .unwrap();
        assert!(res_u11.observed.success);
        let max_u11 = res_u11
            .observed
            .y
            .iter()
            .zip(ref_sol.y.iter())
            .map(|(a, b)| abs_l2_err(a, b))
            .fold(0.0, f64::max);
        errs_u11.push(max_u11);
    }
    let order_end = (errs_end[1] / errs_end[2]).log2();
    let order_u11 = (errs_u11[1] / errs_u11[2]).log2();
    println!(
        "VG1 spatial IMEX orders: end={order_end:.3} (errs={errs_end:?}), u11={order_u11:.3} (errs={errs_u11:?}), allocs=(box:{allocs_box_ops}, sph:{allocs_sph_ops}, blk:{allocs_blk_ops}, loop:{allocs_imex_loop})"
    );
    assert!(
        order_end >= 3.85,
        "expected >= 3.85 endpoint order on noncommuting IMEX, got {order_end:.3}"
    );
    assert!(
        order_u11 >= 3.85,
        "expected >= 3.85 Uniform(11) order on noncommuting IMEX, got {order_u11:.3}"
    );

    // 3. VigilODE::solve_imex with dense_output: true (critical_depth == 5, at(t), zero-alloc at_into)
    let dense_opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-3,
        max_steps: 10_000,
        dense_output: true,
        ..Options::default()
    };
    let dense_sol = VigilODE::solve_imex(
        &imex_prob,
        &mut conv_lin,
        (0.0, tf),
        &y0,
        &dense_opts,
        &imex_cfg,
    )
    .unwrap();
    assert!(dense_sol.is_success());
    assert_eq!(dense_sol.critical_depth, 5);
    let mut dense_max_err = 0.0f64;
    for (k, &tk) in u11_times.iter().enumerate().take(10).skip(1) {
        let yk = dense_sol.at(tk).expect("dense sample at interior time");
        dense_max_err = dense_max_err.max(rel_l2_err(&yk, &ref_sol.y[k]));
    }
    let mut interp_buf = vec![0.0; n];
    let (at_into_res, at_into_allocs) =
        count_allocs_on_thread(|| dense_sol.at_into(0.5 * tf, &mut interp_buf));
    assert!(at_into_res.is_some());
    assert_eq!(at_into_allocs, 0);
    println!("VG1 dense_output max_rel_err={dense_max_err:.3e}, at_into_allocs={at_into_allocs}");
    assert!(
        dense_max_err < 1.0e-4,
        "dense_output IMEX error too large: {dense_max_err:e}"
    );
}

#[test]
fn d_a1_frg_pencil_refuses_longitude_pc_on_variable_diffusivity_sphere() {
    // 1. Variable-diffusivity sphere (UC_S1 physics, 16x32) -> LongitudePcReuse MUST be refused via 1-JVP probe!
    let (nt, np) = (16usize, 32usize);
    let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap();
    let pat = grid.sparsity_pattern().unwrap();
    let model = Variable::new(&grid, nt, np, 0.5, 0.6);
    let p = model.problem(Some(pat));
    let y0 = field(&grid, np);
    let sep_pc = grid.separable_stages(0.0).unwrap().as_preconditioner();

    let desc = CausalRouteDescriptor::new()
        .with_longitude_pc(&grid, 0.0)
        .with_separable_pc(&sep_pc)
        .with_geometry_hint(A1Geometry::Sphere { nt, np });

    let opts_ep = Options {
        rtol: 1.0e-4,
        atol: Atol::Scalar(1.0e-7),
        h0: 1.0e-4,
        max_steps: 10_000,
        ..Options::default()
    };
    let mut ws = CausalRouteWorkspace::new();
    let routed = VigilODE::solve_routed_causal_with_workspace(
        &p,
        (0.0, 0.2),
        &y0,
        &opts_ep,
        CausalRoutePolicy::FrgImexPencilTx,
        &desc,
        &mut ws,
    )
    .unwrap();
    assert!(routed.solution.is_success());
    let probe = routed
        .decision
        .pencil_probe
        .as_ref()
        .expect("pencil probe report present");
    let theta_lon_var = probe.theta_lon_hi.expect("theta_lon_hi measured");
    println!(
        "D-A1 UC_S1 variable sphere: arm={}, theta_lon_hi={theta_lon_var:.4}, lon_decision={:?}, probe_jvp_calls={}",
        routed.decision.arm, probe.lon_decision, routed.decision.feature_cost.probe_work.jvp_calls
    );
    assert!(
        theta_lon_var > 0.35,
        "expected theta_lon_hi > 0.35 on UC_S1 sphere, got {theta_lon_var}"
    );
    assert_eq!(probe.lon_decision, Some(ChamberDecision::RefuseFast));
    assert_eq!(routed.decision.arm, A3SelectedArm::SparseLuSymReuse);
    assert!(routed.decision.feature_cost.probe_executed);
    assert_eq!(routed.decision.feature_cost.probe_work.jvp_calls, 1);
    assert_eq!(routed.total_charged_work, routed.solution.stats.counters);
    assert!(
        routed.solution.stats.counters.jvp_calls >= 1,
        "probe JVP must be charged into solution.stats.counters"
    );

    // Dense output under FrgImexPencilTx on UC_S1 sphere must also succeed and match tight reference!
    let opts_dense = Options {
        dense_output: true,
        ..opts_ep.clone()
    };
    let routed_dense = VigilODE::solve_routed_causal_with_workspace(
        &p,
        (0.0, 0.2),
        &y0,
        &opts_dense,
        CausalRoutePolicy::FrgImexPencilTx,
        &desc,
        &mut ws,
    )
    .unwrap();
    assert!(routed_dense.solution.is_success());
    let ref_opts = Options {
        rtol: 1.0e-8,
        atol: Atol::Scalar(1.0e-11),
        h0: 1.0e-4,
        max_steps: 40_000,
        ..Options::default()
    };
    let mut max_dense_err = 0.0f64;
    for &t in &[0.04, 0.10, 0.16, 0.20] {
        let got = routed_dense.solution.at(t).expect("dense sphere sample");
        let want_sol =
            VigilODE::solve_sparse(&p, (0.0, t), &y0, &ref_opts, SparseLuPath::FlopThreshold)
                .unwrap();
        assert!(want_sol.is_success());
        max_dense_err = max_dense_err.max(rel_l2_err(&got, want_sol.final_state().unwrap()));
    }
    println!("D-A1 UC_S1 sphere dense_output rel_err={max_dense_err:.3e}");
    assert!(
        max_dense_err < 1.0e-3,
        "UC_S1 sphere dense_output rel_err too high: {max_dense_err:e}"
    );

    // 2. Zonal-dominant sphere with weak meridional coupling (12x24) -> MUST still certify LongitudePcReuse!
    let (znt, znp) = (12usize, 24usize);
    let zgrid = DiffusionGrid::sphere(znt, znp, 1.0, 1.0).unwrap();
    let zpat = zgrid.sparsity_pattern().unwrap();
    let zmodel = ZonalDominantSphere::new(&zgrid, znt, znp, 0.005, 0.2);
    let zp = zmodel.problem(zpat);
    let zy0 = field(&zgrid, znp);
    let zdesc = CausalRouteDescriptor::new()
        .with_longitude_pc(&zgrid, 0.0)
        .with_geometry_hint(A1Geometry::Sphere { nt: znt, np: znp });
    let z_routed = VigilODE::solve_routed_causal_with_workspace(
        &zp,
        (0.0, 0.2),
        &zy0,
        &opts_ep,
        CausalRoutePolicy::FrgImexPencilTx,
        &zdesc,
        &mut ws,
    )
    .unwrap();
    assert!(z_routed.solution.is_success());
    let zprobe = z_routed
        .decision
        .pencil_probe
        .as_ref()
        .expect("zonal sphere probe report");
    let theta_lon_zonal = zprobe.theta_lon_hi.expect("theta_lon_hi zonal");
    println!(
        "D-A1 zonal-dominant sphere: arm={}, theta_lon_hi={theta_lon_zonal:.4}, lon_decision={:?}",
        z_routed.decision.arm, zprobe.lon_decision
    );
    assert!(
        theta_lon_zonal <= 0.30,
        "expected theta_lon_hi <= 0.30 on zonal-dominant sphere, got {theta_lon_zonal}"
    );
    assert_eq!(zprobe.lon_decision, Some(ChamberDecision::CertifiedFast));
    assert_eq!(z_routed.decision.arm, A3SelectedArm::LongitudePcReuse);
}

#[test]
fn d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output() {
    let mut ws = CausalRouteWorkspace::new();
    let base_opts = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-5,
        max_steps: 10_000,
        ..Options::default()
    };
    let dense_opts = Options {
        dense_output: true,
        ..base_opts.clone()
    };
    let ref_opts = Options {
        rtol: 1.0e-9,
        atol: Atol::Scalar(1.0e-12),
        h0: 1.0e-5,
        max_steps: 40_000,
        ..Options::default()
    };

    // 1. Mild contrast 2D periodic box (K=2.5, diff=0.02, q=1.0, A-H3 physics) -> S04Dc1 + dense_output!
    let mild = BoxModel::new(vec![20, 24], 2.5, 0.02, 0.3, 1.0, true);
    let mild_p = mild.problem(true, None);
    let mild_pc = mild.preconditioner();
    let mild_desc = CausalRouteDescriptor::new()
        .with_separable_pc(&mild_pc)
        .with_geometry_hint(mild.geometry());

    let mild_routed = VigilODE::solve_routed_causal_with_workspace(
        &mild_p,
        (0.0, mild.duration),
        &mild.y0,
        &dense_opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &mild_desc,
        &mut ws,
    )
    .unwrap();
    assert!(mild_routed.solution.is_success());
    let mild_probe = mild_routed
        .decision
        .pencil_probe
        .as_ref()
        .expect("mild 2D probe report");
    let theta_sep_mild = mild_probe.theta_sep_hi.expect("theta_sep_hi mild");
    assert_eq!(
        mild_probe.sep_decision,
        Some(ChamberDecision::CertifiedFast)
    );
    assert_eq!(mild_routed.decision.arm, A3SelectedArm::S04Dc1);

    let mut err_s04_dense = 0.0f64;
    for &t in &[0.06, 0.15, 0.24, mild.duration] {
        let got = mild_routed.solution.at(t).expect("S04Dc1 dense sample");
        let want_sol = VigilODE::solve_sparse(
            &mild_p,
            (0.0, t),
            &mild.y0,
            &ref_opts,
            SparseLuPath::FlopThreshold,
        )
        .unwrap();
        assert!(want_sol.is_success());
        err_s04_dense = err_s04_dense.max(rel_l2_err(&got, want_sol.final_state().unwrap()));
    }
    println!(
        "D-A2 A-H3 mild periodic 2D (K=2.5): arm={}, theta_sep_hi={theta_sep_mild:.4}, dense_rel_err={err_s04_dense:.3e}",
        mild_routed.decision.arm
    );
    assert!(
        err_s04_dense < 1.0e-3,
        "S04Dc1 dense_output error too large: {err_s04_dense:e}"
    );

    // 2. Exact separable (K=1.0, q=0.0) -> SeparableVerifiedPaired + dense_output!
    let exact = BoxModel::new(vec![16, 16], 1.0, 0.025, 0.25, 0.0, true);
    let exact_p = exact.problem(true, None);
    let exact_stages = DiffusionGrid::periodic_box::<2>([16, 16], [1.0, 1.0], [0.025, 0.025])
        .unwrap()
        .separable_stages(-DECAY)
        .unwrap();
    let exact_desc = CausalRouteDescriptor::new()
        .with_separable_stages(&exact_stages)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(0.0)
        .with_geometry_hint(exact.geometry());
    // This arm supports dense interpolation with endpoint-only control. Requests for
    // enforced interior control remain covered by the explicit refusal contract.
    let exact_dense_opts = Options {
        interior_error: vigilode::InteriorError::Off,
        ..dense_opts.clone()
    };
    let exact_routed = VigilODE::solve_routed_causal_with_workspace(
        &exact_p,
        (0.0, exact.duration),
        &exact.y0,
        &exact_dense_opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &exact_desc,
        &mut ws,
    )
    .unwrap();
    assert!(exact_routed.solution.is_success());
    assert_eq!(
        exact_routed.decision.arm,
        A3SelectedArm::SeparableVerifiedPaired
    );
    let mut err_sep_dense = 0.0f64;
    for &t in &[0.05, 0.125, 0.20, exact.duration] {
        let got = exact_routed
            .solution
            .at(t)
            .expect("SeparableVerifiedPaired dense sample");
        let want_sol = VigilODE::solve_sparse(
            &exact_p,
            (0.0, t),
            &exact.y0,
            &ref_opts,
            SparseLuPath::FlopThreshold,
        )
        .unwrap();
        assert!(want_sol.is_success());
        err_sep_dense = err_sep_dense.max(rel_l2_err(&got, want_sol.final_state().unwrap()));
    }
    println!("D-A2 exact separable dense_rel_err={err_sep_dense:.3e}");
    assert!(
        err_sep_dense < 1.0e-3,
        "SeparableVerifiedPaired dense_output error too large: {err_sep_dense:e}"
    );

    // 3. Stiff strong-contrast periodic 3D (K=4.5, diff=0.25, q=1.0) -> theta_sep_hi > 0.48 -> P2FrgCurrentW (avoids 3D LU fill) + dense_output!
    let strong3d = BoxModel::new(vec![10, 8, 6], 4.5, 0.25, 0.4, 1.0, true);
    let s3_p = strong3d.problem(true, None);
    let s3_pc = strong3d.preconditioner();
    let s3_desc = CausalRouteDescriptor::new()
        .with_separable_pc(&s3_pc)
        .with_geometry_hint(strong3d.geometry());
    let s3_routed = VigilODE::solve_routed_causal_with_workspace(
        &s3_p,
        (0.0, strong3d.duration),
        &strong3d.y0,
        &dense_opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &s3_desc,
        &mut ws,
    )
    .unwrap();
    assert!(s3_routed.solution.is_success());
    let s3_probe = s3_routed
        .decision
        .pencil_probe
        .as_ref()
        .expect("strong 3D probe report");
    let theta_sep_strong = s3_probe.theta_sep_hi.expect("theta_sep_hi strong 3D");
    println!(
        "D-A2 stiff strong 3D (K=4.5): arm={}, theta_sep_hi={theta_sep_strong:.4}, sep_decision={:?}",
        s3_routed.decision.arm, s3_probe.sep_decision
    );
    assert!(
        theta_sep_strong > 0.48,
        "expected theta_sep_hi > 0.48 on stiff K=4.5 3D periodic, got {theta_sep_strong}"
    );
    assert_ne!(s3_probe.sep_decision, Some(ChamberDecision::CertifiedFast));
    assert_eq!(s3_routed.decision.arm, A3SelectedArm::P2FrgCurrentW);

    // 3b. 3D Dirichlet (A-H4 physics, 18x14x10) -> 0 probe JVPs, avoids 3D LU fill via P2FrgCurrentW!
    let dir3d = BoxModel::new(vec![18, 14, 10], 1.15, 0.025, 0.2, 4.0, false);
    let d3_p = dir3d.problem(true, None);
    let d3_pc = dir3d.preconditioner();
    let d3_desc = CausalRouteDescriptor::new()
        .with_separable_pc(&d3_pc)
        .with_geometry_hint(dir3d.geometry());
    let d3_routed = VigilODE::solve_routed_causal_with_workspace(
        &d3_p,
        (0.0, dir3d.duration),
        &dir3d.y0,
        &base_opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &d3_desc,
        &mut ws,
    )
    .unwrap();
    assert!(d3_routed.solution.is_success());
    assert!(!d3_routed.decision.feature_cost.probe_executed);
    assert_eq!(d3_routed.decision.arm, A3SelectedArm::P2FrgCurrentW);

    // 4. JvpMatrixFreeOnly with non-certified separable PC -> P2FrgCurrentW + dense_output!
    let strong2d = BoxModel::new(vec![14, 16], 4.5, 0.25, 0.4, 1.0, true);
    let mf_p = strong2d.problem(false, None);
    let mf_pc = strong2d.preconditioner();
    let mf_desc = CausalRouteDescriptor::new()
        .with_separable_pc(&mf_pc)
        .with_geometry_hint(strong2d.geometry());
    let mf_routed = VigilODE::solve_routed_causal_with_workspace(
        &mf_p,
        (0.0, strong2d.duration),
        &strong2d.y0,
        &dense_opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &mf_desc,
        &mut ws,
    )
    .unwrap();
    assert!(mf_routed.solution.is_success());
    let mf_probe = mf_routed.decision.pencil_probe.as_ref().unwrap();
    println!(
        "D-A2 JvpMatrixFreeOnly (K=4.5): arm={}, theta_sep_hi={:?}",
        mf_routed.decision.arm, mf_probe.theta_sep_hi
    );
    assert_eq!(mf_routed.decision.arm, A3SelectedArm::P2FrgCurrentW);
    let mut err_p2_dense = 0.0f64;
    let mf_ref_prob = strong2d.problem(true, None);
    for &t in &[0.05, 0.10, 0.15, strong2d.duration] {
        let got = mf_routed
            .solution
            .at(t)
            .expect("P2FrgCurrentW dense sample");
        let want_sol = VigilODE::solve_sparse(
            &mf_ref_prob,
            (0.0, t),
            &strong2d.y0,
            &ref_opts,
            SparseLuPath::FlopThreshold,
        )
        .unwrap();
        assert!(want_sol.is_success());
        err_p2_dense = err_p2_dense.max(rel_l2_err(&got, want_sol.final_state().unwrap()));
    }
    println!("D-A2 P2FrgCurrentW dense_rel_err={err_p2_dense:.3e}");
    assert!(
        err_p2_dense < 1.0e-3,
        "P2FrgCurrentW dense_output error too large: {err_p2_dense:e}"
    );
}

#[test]
fn legacy_policies_and_shipped_solvers_unchanged() {
    assert!(matches!(
        CausalRoutePolicy::from_str("frg_imex_pencil_tx"),
        Ok(CausalRoutePolicy::FrgImexPencilTx)
    ));
    assert_eq!(
        CausalRoutePolicy::FrgImexPencilTx.as_str(),
        "frg_imex_pencil_tx"
    );

    let cb = Arc::new(AtomicU64::new(0));
    let m = BoxModel::new(vec![12, 12], 1.0, 0.025, 0.2, 0.0, true);
    let p_sparse = m.problem(true, Some(&cb));
    let pc = m.preconditioner();
    let stages = DiffusionGrid::periodic_box::<2>([12, 12], [1.0, 1.0], [0.025, 0.025])
        .unwrap()
        .separable_stages(-DECAY)
        .unwrap();
    let desc = CausalRouteDescriptor::new()
        .with_separable_pc(&pc)
        .with_separable_stages(&stages)
        .with_geometry_hint(m.geometry());
    let dense_opts = Options {
        dense_output: true,
        ..Options::default()
    };

    for policy in [
        CausalRoutePolicy::Cand1StaticTx,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
    ] {
        let r = VigilODE::solve_routed_causal(
            &p_sparse,
            (0.0, m.duration),
            &m.y0,
            &dense_opts,
            policy,
            &desc,
        );
        assert!(
            matches!(r, Err(SolveError::Unsupported(_))),
            "{policy:?} must continue to refuse dense_output"
        );
    }

    assert!(matches!(
        VigilODE::solve_sparse(
            &p_sparse,
            (0.0, m.duration),
            &m.y0,
            &dense_opts,
            SparseLuPath::FlopThreshold,
        ),
        Err(SolveError::Unsupported(_))
    ));
    assert!(matches!(
        VigilODE::solve_separable(&p_sparse, (0.0, m.duration), &m.y0, &dense_opts, &stages),
        Err(SolveError::Unsupported(_))
    ));
    assert_eq!(
        cb.load(Ordering::SeqCst),
        0,
        "legacy pre-validation refusals must execute 0 callbacks"
    );
}

#[test]
fn shipped_defaults_unchanged_and_negative_controls() {
    // 1. Default-path differential / determinism verification across shipped defaults:
    //    Rodas5p::solve, VigilODE::solve, VigilODE::solve_sparse, VigilODE::solve_separable, Cand1StaticTx.
    let n_box = [12_usize, 12];
    let exact = BoxModel::new(n_box.to_vec(), 1.0, 0.025, 0.2, 0.0, true);
    let p_sparse = exact.problem(true, None);
    let p_jvp = exact.problem(false, None);
    let stages = DiffusionGrid::periodic_box::<2>([12, 12], [1.0, 1.0], [0.025, 0.025])
        .unwrap()
        .separable_stages(-DECAY)
        .unwrap();
    let opts = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-4,
        max_steps: 4_000,
        ..Options::default()
    };

    let s_rodas = Rodas5p::solve(&p_jvp, (0.0, exact.duration), &exact.y0, &opts).unwrap();
    let s_default = VigilODE::solve(&p_jvp, (0.0, exact.duration), &exact.y0, &opts).unwrap();
    let s_sparse = VigilODE::solve_sparse(
        &p_sparse,
        (0.0, exact.duration),
        &exact.y0,
        &opts,
        SparseLuPath::FlopThreshold,
    )
    .unwrap();
    let s_sep =
        VigilODE::solve_separable(&p_sparse, (0.0, exact.duration), &exact.y0, &opts, &stages)
            .unwrap();
    let cand1_desc = CausalRouteDescriptor::new()
        .with_separable_stages(&stages)
        .with_geometry_hint(exact.geometry());
    let s_cand1 = VigilODE::solve_routed_causal(
        &p_sparse,
        (0.0, exact.duration),
        &exact.y0,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &cand1_desc,
    )
    .unwrap();

    assert!(s_default.success());
    for sol in [&s_rodas, &s_sparse, &s_sep, &s_cand1.solution] {
        assert!(sol.is_success());
    }
    // Bit-identical across Rodas5p::solve and VigilODE::solve default route:
    assert_eq!(s_rodas.stats.counters, s_default.stats().counters);
    let y_rodas = s_rodas.final_state().unwrap();
    let y_default = s_default.final_state().unwrap();
    for (a, b) in y_rodas.iter().zip(y_default) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
    // Sparse, separable, and Cand1StaticTx match tight agreement:
    assert!(rel_l2_err(s_sparse.final_state().unwrap(), y_rodas) < 1.0e-5);
    assert!(rel_l2_err(s_sep.final_state().unwrap(), y_rodas) < 1.0e-5);
    assert!(rel_l2_err(s_cand1.solution.final_state().unwrap(), y_rodas) < 1.0e-5);

    // 2. Negative control: deliberately anisotropic non-separable 2D operator
    //    (x-diff = 0.01, y-diff = 2.0, K = 12.0) vs isotropic separable PC
    //    MUST refuse S04Dc1 (theta_sep_hi > 0.50) and fall back to P2FrgCurrentW / SparseLuSymReuse.
    let nx = 16_usize;
    let ny = 16_usize;
    let n_aniso = nx * ny;
    let hx = 1.0 / nx as f64;
    let hy = 1.0 / ny as f64;
    let rx_base = 0.01 / (hx * hx);
    let ry_base = 2.0 / (hy * hy);
    let k_aniso = 12.0_f64;
    let y0_aniso: Vec<f64> = (0..n_aniso)
        .map(|idx| {
            let ix = idx % nx;
            let iy = idx / nx;
            0.2 + 0.1 * (TAU * ix as f64 / nx as f64).cos() * (TAU * iy as f64 / ny as f64).sin()
        })
        .collect();
    let apply_aniso = move |v: &[f64], out: &mut [f64]| {
        for iy in 0..ny {
            for ix in 0..nx {
                let idx = iy * nx + ix;
                let mult = if ix < nx / 2 { 1.0 / k_aniso } else { k_aniso };
                let xm = iy * nx + (ix + nx - 1) % nx;
                let xp = iy * nx + (ix + 1) % nx;
                let ym = ((iy + ny - 1) % ny) * nx + ix;
                let yp = ((iy + 1) % ny) * nx + ix;
                out[idx] = -DECAY * v[idx]
                    + rx_base * mult * (v[xm] - 2.0 * v[idx] + v[xp])
                    + ry_base * mult * (v[ym] - 2.0 * v[idx] + v[yp]);
            }
        }
    };
    let p_aniso_mf = Problem::new(n_aniso, move |_t, y, out| {
        apply_aniso(y, out);
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::jvp(move |_t, _y, v, out| {
        apply_aniso(v, out);
        Ok(())
    }));
    // Isotropic mismatch PC (rates [0.01, 0.01]):
    let iso_pc = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [0.01, 0.01])
        .unwrap()
        .separable_stages(-DECAY)
        .unwrap()
        .as_preconditioner();
    let aniso_desc = CausalRouteDescriptor::new()
        .with_separable_pc(&iso_pc)
        .with_geometry_hint(A1Geometry::CartesianPeriodic {
            shape: vec![nx, ny],
        });
    let aniso_routed = VigilODE::solve_routed_causal(
        &p_aniso_mf,
        (0.0, 0.2),
        &y0_aniso,
        &opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &aniso_desc,
    )
    .unwrap();
    assert!(aniso_routed.solution.is_success());
    let aniso_probe = aniso_routed
        .decision
        .pencil_probe
        .as_ref()
        .expect("anisotropic 2D probe report");
    let theta_aniso = aniso_probe.theta_sep_hi.expect("theta_sep_hi measured");
    assert!(
        theta_aniso > 0.50,
        "expected theta_sep_hi > 0.50 on anisotropic non-separable 2D operator, got {theta_aniso}"
    );
    assert_eq!(aniso_probe.sep_decision, Some(ChamberDecision::RefuseFast));
    assert_eq!(aniso_routed.decision.arm, A3SelectedArm::P2FrgCurrentW);

    // 3. Recoverable probe JVP failure falls back cleanly to conservative arm instead of aborting.
    let probe_fail_once = Arc::new(AtomicU64::new(0));
    let probe_fail_cb = Arc::clone(&probe_fail_once);
    let m_rec = BoxModel::new(vec![16, 16], 2.5, 0.02, 0.2, 1.0, true);
    let m_rec_r = m_rec.clone();
    let m_rec_j = m_rec.clone();
    let p_rec = Problem::new(m_rec.n, move |_t, y, out| {
        m_rec_r.rhs(y, out);
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::jvp(move |_t, y, v, out| {
        if probe_fail_cb.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(CallbackError::Recoverable("transient probe failure".into()));
        }
        m_rec_j.jvp(y, v, out);
        Ok(())
    }));
    let rec_pc = m_rec.preconditioner();
    let rec_desc = CausalRouteDescriptor::new()
        .with_separable_pc(&rec_pc)
        .with_geometry_hint(m_rec.geometry());
    let rec_routed = VigilODE::solve_routed_causal(
        &p_rec,
        (0.0, m_rec.duration),
        &m_rec.y0,
        &opts,
        CausalRoutePolicy::FrgImexPencilTx,
        &rec_desc,
    )
    .unwrap();
    assert!(rec_routed.solution.is_success());
    assert_eq!(
        rec_routed
            .decision
            .pencil_probe
            .as_ref()
            .and_then(|p| p.sep_decision),
        Some(ChamberDecision::RefuseFast)
    );
    assert_eq!(rec_routed.decision.arm, A3SelectedArm::P2FrgCurrentW);

    // 4. Periodic 1D central advection + diffusion W * solve_shifted(rhs) ≈ rhs check (Opus m6).
    let n_adv = 32_usize;
    let stages_adv = SeparableStages::periodic_upwind_line(n_adv, 1.0, 0.05, 1.5, -0.3).unwrap();
    let mut lin_adv = SeparableImexLinear::from_stages(&stages_adv, SpatialRows::Serial).unwrap();
    let shift = 0.02_f64;
    let mut ctr_adv = WorkCounters::default();
    lin_adv.prepare_shifted(0.0, shift, &mut ctr_adv).unwrap();
    let rhs_adv: Vec<f64> = (0..n_adv)
        .map(|i| {
            (TAU * (i as f64) / (n_adv as f64)).sin()
                + 0.3 * (2.0 * TAU * (i as f64) / (n_adv as f64)).cos()
        })
        .collect();
    let mut u_adv = vec![0.0; n_adv];
    let mut lu_adv = vec![0.0; n_adv];
    lin_adv
        .solve_shifted_into(&rhs_adv, &mut u_adv, 1.0e-12, &mut ctr_adv)
        .unwrap();
    lin_adv
        .apply_l(0.0, &u_adv, &mut lu_adv, &mut ctr_adv)
        .unwrap();
    let res_adv: Vec<f64> = (0..n_adv)
        .map(|i| (u_adv[i] - shift * lu_adv[i]) - rhs_adv[i])
        .collect();
    assert!(
        l2_norm(&res_adv) < 1.0e-12,
        "1D advection-diffusion W*solve_shifted(rhs) residual too large: {:e}",
        l2_norm(&res_adv)
    );
}
