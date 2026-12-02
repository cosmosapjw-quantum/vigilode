//! Track A4 frozen holdout physics, zero-callback pre-validation,
//! causal permission isolation, and deterministic repeat parity contracts.

use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::A1Geometry;
use vigilode::routing_a3::{
    A3SelectedArm, CausalRouteDescriptor, CausalRoutePolicy, CausalRouteWorkspace, RoutePermission,
};
use vigilode::spatial::{DiffusionGrid, SeparableMode, SeparablePreconditioner};
use vigilode::{Atol, Direction, Jacobian, Options, Problem, SolveError, VigilODE};

const DECAY: f64 = 0.5;

#[derive(Clone)]
struct BoxHoldout {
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

impl BoxHoldout {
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
            DiffusionGrid::periodic_box::<2>(
                [self.shape[0], self.shape[1]],
                [1.0, 1.0],
                [self.diff, self.diff],
            )
            .unwrap()
            .separable_stages(rate)
            .unwrap()
            .as_preconditioner()
        } else {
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
    }

    fn problem(&self, with_pattern: bool) -> Problem {
        let m_r = self.clone();
        let m_j = self.clone();
        let base = Problem::new(self.n, move |_, y, out| {
            m_r.rhs(y, out);
            Ok(())
        })
        .autonomous();
        let jvp = move |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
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

fn ah1() -> BoxHoldout {
    BoxHoldout::new(vec![36, 44], 1.0, 0.025, 0.25, 0.0, false)
}

fn ah2() -> BoxHoldout {
    BoxHoldout::new(vec![36, 44], 1.12, 0.04, 0.15, 2.0, false)
}

fn ah3() -> BoxHoldout {
    BoxHoldout::new(vec![40, 48], 2.5, 0.02, 0.3, 1.0, true)
}

#[test]
fn a4_ah1_zero_callback_refusals_for_unsupported_scopes() {
    let m = ah1();
    let cb = Arc::new(AtomicU64::new(0));
    let cb_r = Arc::clone(&cb);
    let cb_j = Arc::clone(&cb);
    let mr = m.clone();
    let mj = m.clone();
    let p = Problem::new(m.n, move |_, y, out| {
        cb_r.fetch_add(1, Ordering::Relaxed);
        mr.rhs(y, out);
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::sparse_jvp(m.pattern(), move |_, y, v, out| {
        cb_j.fetch_add(1, Ordering::Relaxed);
        mj.jvp(y, v, out);
        Ok(())
    }));
    let pc = m.preconditioner();
    let desc = CausalRouteDescriptor::new()
        .with_separable_pc(&pc)
        .with_declared_contrast(m.k)
        .with_declared_q_scale(m.q_scale)
        .with_geometry_hint(m.geometry());

    let r_dense = VigilODE::solve_routed_causal(
        &p,
        (0.0, m.duration),
        &m.y0,
        &Options {
            dense_output: true,
            ..Options::default()
        },
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    );
    assert!(matches!(r_dense, Err(SolveError::Unsupported(_))));

    let r_mass = VigilODE::solve_routed_causal(
        &p.clone().mass(vec![0.0; m.n * m.n]),
        (0.0, m.duration),
        &m.y0,
        &Options::default(),
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    );
    assert!(matches!(r_mass, Err(SolveError::Unsupported(_))));

    let r_events = VigilODE::solve_routed_causal(
        &p.clone().event(|_, y| y[0], Direction::Either),
        (0.0, m.duration),
        &m.y0,
        &Options::default(),
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    );
    assert!(matches!(r_events, Err(SolveError::Unsupported(_))));

    let trusted = DiffusionGrid::periodic_box::<2>([36, 44], [1.0, 1.0], [0.025, 0.025])
        .unwrap()
        .separable_stages(-DECAY)
        .unwrap()
        .with_mode(SeparableMode::Trusted)
        .unwrap();
    let r_trusted = VigilODE::solve_routed_causal(
        &p,
        (0.0, m.duration),
        &m.y0,
        &Options::default(),
        CausalRoutePolicy::Cand1StaticTx,
        &CausalRouteDescriptor::new().with_separable_stages(&trusted),
    );
    assert!(matches!(r_trusted, Err(SolveError::InvalidInput(_))));
    assert_eq!(cb.load(Ordering::SeqCst), 0);
}

#[test]
fn a4_ah1_dirichlet_operator_symmetry_and_decay() {
    let m = ah1();
    let x: Vec<f64> = (0..m.n).map(|i| ((i as f64) * 0.13).sin()).collect();
    let y: Vec<f64> = (0..m.n).map(|i| ((i as f64) * 0.29).cos()).collect();
    let mut ax = vec![0.0; m.n];
    let mut ay = vec![0.0; m.n];
    m.action(&x, &mut ax);
    m.action(&y, &mut ay);

    let y_ax: f64 = y.iter().zip(&ax).map(|(a, b)| a * b).sum();
    let x_ay: f64 = x.iter().zip(&ay).map(|(a, b)| a * b).sum();
    assert!((y_ax - x_ay).abs() / y_ax.abs().max(1.0) <= 1.0e-14);

    let x_ax: f64 = x.iter().zip(&ax).map(|(a, b)| a * b).sum();
    let x_norm2: f64 = x.iter().map(|v| v * v).sum();
    assert!(x_ax <= -DECAY * x_norm2 + 1.0e-12);

    let p = m.problem(true);
    let pc = m.preconditioner();
    let desc = CausalRouteDescriptor::new()
        .with_separable_pc(&pc)
        .with_declared_contrast(m.k)
        .with_declared_q_scale(m.q_scale)
        .with_geometry_hint(m.geometry());
    let opts = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-6,
        max_steps: 10_000,
        ..Options::default()
    };
    let out = VigilODE::solve_routed_causal(
        &p,
        (0.0, m.duration),
        &m.y0,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    )
    .unwrap();
    assert!(out.solution.is_success());
    let y0_norm: f64 = m.y0.iter().map(|v| v * v).sum::<f64>().sqrt();
    let yf_norm: f64 = out
        .solution
        .final_state()
        .unwrap()
        .iter()
        .map(|v| v * v)
        .sum::<f64>()
        .sqrt();
    assert!(yf_norm < y0_norm);
}

#[test]
fn a4_ah3_periodic_constant_state_invariance() {
    let m = ah3();
    let ones = vec![1.0; m.n];
    let mut out = vec![0.0; m.n];
    m.action(&ones, &mut out);
    let op_inf = m
        .diag
        .iter()
        .zip(&m.rows)
        .map(|(d, r)| d.abs() + r.iter().map(|(_, a)| a.abs()).sum::<f64>())
        .fold(1.0_f64, f64::max);
    let max_action_defect = out
        .iter()
        .map(|&v| (v + DECAY).abs())
        .fold(0.0_f64, f64::max)
        / op_inf;
    assert!(
        max_action_defect <= 1.0e-14,
        "periodic constant-state backward-scaled defect {max_action_defect}"
    );

    let mut rhs_out = vec![0.0; m.n];
    m.rhs(&ones, &mut rhs_out);
    let max_rhs_defect = rhs_out
        .iter()
        .map(|&v| (v + DECAY).abs())
        .fold(0.0_f64, f64::max)
        / op_inf;
    assert!(
        max_rhs_defect <= 1.0e-14,
        "periodic rhs(1) backward-scaled defect {max_rhs_defect}"
    );
}

#[test]
fn a4_ah7_sphere_cell_area_conservation() {
    let (nt, np, diff, duration) = (48usize, 96usize, 0.03, 0.2);
    let n = nt * np;
    let grid = DiffusionGrid::sphere(nt, np, 1.0, diff).unwrap();
    let dt = PI / nt as f64;
    let dp = TAU / np as f64;
    let area: Vec<f64> = (0..n).map(|i| grid.cell_measure(i).unwrap()).collect();
    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let theta = ((i / np) as f64 + 0.5) * dt;
            let phi = (i % np) as f64 * dp;
            0.3 + 0.1 * theta.sin() * phi.cos() + 0.03 * (2.0 * theta).cos()
        })
        .collect();

    let mut diff_y0 = vec![0.0; n];
    grid.apply(&y0, &mut diff_y0, vigilode::spatial::SpatialRows::Serial)
        .unwrap();
    let area_flux: f64 = area.iter().zip(&diff_y0).map(|(a, d)| a * d).sum();
    let total_area: f64 = area.iter().sum();
    assert!(
        area_flux.abs() / total_area <= 1.0e-14,
        "sphere diffusion conservation defect: {area_flux}"
    );

    let stages = grid
        .separable_stages(-DECAY)
        .unwrap()
        .with_mode(SeparableMode::Verified {
            max_corrections: 4,
            tolerance: 1.0e-10,
        })
        .unwrap();
    let g_r = grid.clone();
    let g_j = grid.clone();
    let p = Problem::new(n, move |_, y, out| {
        g_r.apply(y, out, vigilode::spatial::SpatialRows::Serial)?;
        for (o, &yi) in out.iter_mut().zip(y) {
            *o -= DECAY * yi;
        }
        Ok(())
    })
    .autonomous()
    .jacobian(Jacobian::sparse_jvp(
        grid.sparsity_pattern().unwrap(),
        move |_, _, v, out| {
            g_j.apply(v, out, vigilode::spatial::SpatialRows::Serial)?;
            for (o, &vi) in out.iter_mut().zip(v) {
                *o -= DECAY * vi;
            }
            Ok(())
        },
    ));
    let desc = CausalRouteDescriptor::new()
        .with_separable_stages(&stages)
        .with_declared_contrast(1.0)
        .with_declared_q_scale(0.0)
        .with_geometry_hint(A1Geometry::Sphere { nt, np });
    let opts = Options {
        rtol: 1.0e-7,
        atol: Atol::Scalar(1.0e-10),
        h0: 1.0e-6,
        max_steps: 10_000,
        ..Options::default()
    };
    let routed = VigilODE::solve_routed_causal(
        &p,
        (0.0, duration),
        &y0,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &desc,
    )
    .unwrap();
    assert!(routed.solution.is_success());
    let m0: f64 = area.iter().zip(&y0).map(|(a, y)| a * y).sum();
    let mf: f64 = area
        .iter()
        .zip(routed.solution.final_state().unwrap())
        .map(|(a, y)| a * y)
        .sum();
    let expected_mf = (-DECAY * duration).exp() * m0;
    assert!((mf - expected_mf).abs() / m0 <= 1.0e-6);
}

#[test]
fn a4_ah1_causal_permission_isolation() {
    let m = ah1();
    let pc = m.preconditioner();
    let desc = CausalRouteDescriptor::new()
        .with_separable_pc(&pc)
        .with_declared_contrast(m.k)
        .with_declared_q_scale(m.q_scale)
        .with_geometry_hint(m.geometry());
    let opts = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-6,
        max_steps: 10_000,
        ..Options::default()
    };

    let mr = m.clone();
    let p_fd = Problem::new(m.n, move |_, y, out| {
        mr.rhs(y, out);
        Ok(())
    })
    .autonomous();
    let out_fd = VigilODE::solve_routed_causal(
        &p_fd,
        (0.0, m.duration),
        &m.y0,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc,
    )
    .unwrap();
    assert_eq!(out_fd.decision.permission, RoutePermission::RhsOnlyFd);
    assert_eq!(out_fd.decision.arm, A3SelectedArm::Rc2Banded);
    assert_eq!(out_fd.total_charged_work.jvp_calls, 0);
    assert!(out_fd.solution.is_success());

    let p_mf = m.problem(false);
    let out_mf = VigilODE::solve_routed_causal(
        &p_mf,
        (0.0, m.duration),
        &m.y0,
        &opts,
        CausalRoutePolicy::Cand2Stage0ProbeTx,
        &desc,
    )
    .unwrap();
    assert_eq!(
        out_mf.decision.permission,
        RoutePermission::JvpMatrixFreeOnly
    );
    assert_eq!(out_mf.total_charged_work.jacobian_builds, 0);
    assert!(out_mf.solution.is_success());
}

#[test]
fn a4_ah1_ah2_deterministic_repeat_parity_cand1_and_cand2() {
    let opts = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-6,
        max_steps: 10_000,
        ..Options::default()
    };
    for m in [ah1(), ah2()] {
        let p = m.problem(true);
        let pc = m.preconditioner();
        let desc = CausalRouteDescriptor::new()
            .with_separable_pc(&pc)
            .with_declared_contrast(m.k)
            .with_declared_q_scale(m.q_scale)
            .with_geometry_hint(m.geometry());
        for policy in [
            CausalRoutePolicy::Cand1StaticTx,
            CausalRoutePolicy::Cand2Stage0ProbeTx,
        ] {
            let mut ws1 = CausalRouteWorkspace::new();
            let mut ws2 = CausalRouteWorkspace::new();
            let r1 = VigilODE::solve_routed_causal_with_workspace(
                &p,
                (0.0, m.duration),
                &m.y0,
                &opts,
                policy,
                &desc,
                &mut ws1,
            )
            .unwrap();
            let r2 = VigilODE::solve_routed_causal_with_workspace(
                &p,
                (0.0, m.duration),
                &m.y0,
                &opts,
                policy,
                &desc,
                &mut ws2,
            )
            .unwrap();
            assert!(r1.solution.is_success() && r2.solution.is_success());
            assert_eq!(r1.decision.arm, r2.decision.arm);
            assert_eq!(r1.total_charged_work, r2.total_charged_work);
            let y1 = r1.solution.final_state().unwrap();
            let y2 = r2.solution.final_state().unwrap();
            assert!(y1.iter().zip(y2).all(|(a, b)| a.to_bits() == b.to_bits()));
        }
    }
}

#[test]
fn a4_workspace_pattern_switch_safety_ah1_to_ah3() {
    let m1 = ah1();
    let m3 = ah3();
    let opts = Options {
        rtol: 1.0e-5,
        atol: Atol::Scalar(1.0e-8),
        h0: 1.0e-6,
        max_steps: 10_000,
        ..Options::default()
    };
    let mut ws = CausalRouteWorkspace::new();
    let p1 = m1.problem(true);
    let pc1 = m1.preconditioner();
    let d1 = CausalRouteDescriptor::new()
        .with_separable_pc(&pc1)
        .with_declared_contrast(m1.k)
        .with_declared_q_scale(m1.q_scale)
        .with_geometry_hint(m1.geometry());
    let r1 = VigilODE::solve_routed_causal_with_workspace(
        &p1,
        (0.0, m1.duration),
        &m1.y0,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &d1,
        &mut ws,
    )
    .unwrap();
    assert!(r1.solution.is_success());

    let p3 = m3.problem(true);
    let pc3 = m3.preconditioner();
    let d3 = CausalRouteDescriptor::new()
        .with_separable_pc(&pc3)
        .with_declared_contrast(m3.k)
        .with_declared_q_scale(m3.q_scale)
        .with_geometry_hint(m3.geometry());
    let r3 = VigilODE::solve_routed_causal_with_workspace(
        &p3,
        (0.0, m3.duration),
        &m3.y0,
        &opts,
        CausalRoutePolicy::Cand1StaticTx,
        &d3,
        &mut ws,
    )
    .unwrap();
    assert!(r3.solution.is_success());
    assert_eq!(r3.solution.final_state().unwrap().len(), m3.n);
}
