//! Audit probe (2026-12-21, scratch only): `Options::default()` exactly (rtol 1e-6, atol 1e-9,
//! h0 1e-3, max_steps 100_000, W-filtered interior estimate) on ordinary stiff problems, plain ODE
//! against the same system declared with a constant mass matrix.
use std::sync::Arc;
use vigilode::{Jacobian, Options, Problem, Rodas5p};

type F = Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync>;

struct Case {
    name: &'static str,
    n: usize,
    f: F,
    j: F,
    y0: Vec<f64>,
    t1: f64,
}

fn cases() -> Vec<Case> {
    let eps = 1.0e-6;
    let (n, kappa) = (32usize, 1.0e4);
    vec![
        Case {
            name: "robertson_t40",
            n: 3,
            f: Arc::new(|y, f| {
                f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
                f[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
                f[2] = 3.0e7 * y[1] * y[1];
            }),
            j: Arc::new(|y, j| {
                j.copy_from_slice(&[-0.04, 1.0e4 * y[2], 1.0e4 * y[1], 0.04, -1.0e4 * y[2] - 6.0e7 * y[1], -1.0e4 * y[1], 0.0, 6.0e7 * y[1], 0.0]);
            }),
            y0: vec![1.0, 0.0, 0.0],
            t1: 40.0,
        },
        Case {
            name: "vanderpol_eps1e-6_t2",
            n: 2,
            f: Arc::new(move |y, f| {
                f[0] = y[1];
                f[1] = ((1.0 - y[0] * y[0]) * y[1] - y[0]) / eps;
            }),
            j: Arc::new(move |y, j| {
                j.copy_from_slice(&[0.0, 1.0, (-2.0 * y[0] * y[1] - 1.0) / eps, (1.0 - y[0] * y[0]) / eps]);
            }),
            y0: vec![2.0, 0.0],
            t1: 2.0,
        },
        Case {
            name: "oregonator_t360",
            n: 3,
            f: Arc::new(|y, f| {
                f[0] = 77.27 * (y[1] + y[0] * (1.0 - 8.375e-6 * y[0] - y[1]));
                f[1] = (y[2] - (1.0 + y[0]) * y[1]) / 77.27;
                f[2] = 0.161 * (y[0] - y[2]);
            }),
            j: Arc::new(|y, j| {
                j.copy_from_slice(&[77.27 * (1.0 - 2.0 * 8.375e-6 * y[0] - y[1]), 77.27 * (1.0 - y[0]), 0.0, -y[1] / 77.27, -(1.0 + y[0]) / 77.27, 1.0 / 77.27, 0.161, 0.0, -0.161]);
            }),
            y0: vec![1.0, 2.0, 3.0],
            t1: 360.0,
        },
        Case {
            name: "diffusion_n32_k1e4_t1",
            n,
            f: Arc::new(move |y, f| {
                for i in 0..n {
                    let l = if i > 0 { y[i - 1] } else { 0.0 };
                    let r = if i + 1 < n { y[i + 1] } else { 0.0 };
                    f[i] = -kappa * (2.0 * y[i] - l - r) + ((i + 1) as f64).sin();
                }
            }),
            j: Arc::new(move |_, j| {
                j.fill(0.0);
                for i in 0..n {
                    j[i * n + i] = -2.0 * kappa;
                    if i > 0 {
                        j[i * n + i - 1] = kappa;
                    }
                    if i + 1 < n {
                        j[i * n + i + 1] = kappa;
                    }
                }
            }),
            y0: (0..n).map(|i| 1.0 + 0.5 * ((3 * i + 1) as f64).cos()).collect(),
            t1: 1.0,
        },
    ]
}

fn solve(c: &Case, diag: Option<&[f64]>, opts: &Options) -> (bool, Vec<f64>, usize, usize, usize, String, String, f64) {
    let n = c.n;
    let (f, j) = (c.f.clone(), c.j.clone());
    let (d1, d2) = (diag.map(|d| d.to_vec()), diag.map(|d| d.to_vec()));
    let p = Problem::new(n, move |_, y, out| {
        f(y, out);
        if let Some(d) = &d1 {
            for i in 0..n {
                out[i] *= d[i];
            }
        }
        Ok(())
    })
    .autonomous();
    let p = match diag {
        Some(d) => {
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = d[i];
            }
            p.mass(m)
        }
        None => p,
    };
    let p = p.jacobian(Jacobian::dense(move |_, y, out| {
        j(y, out);
        if let Some(d) = &d2 {
            for i in 0..n {
                for k in 0..n {
                    out[i * n + k] *= d[i];
                }
            }
        }
        Ok(())
    }));
    let t0 = std::time::Instant::now();
    let r = Rodas5p::solve(&p, (0.0, c.t1), &c.y0, opts);
    let secs = t0.elapsed().as_secs_f64();
    match r {
        Err(e) => (false, vec![f64::NAN; n], 0, 0, 0, String::new(), format!("refused: {e:?}").chars().take(140).collect(), secs),
        Ok(s) => (
            s.is_success(),
            s.final_state().map(|v| v.to_vec()).unwrap_or_else(|| vec![f64::NAN; n]),
            s.stats.accepted_steps,
            s.stats.rejected_steps,
            s.stats.attempts,
            s.stats.route.driver_id.to_string(),
            format!("{:?}", s.stats.stop).chars().take(140).collect(),
            secs,
        ),
    }
}

fn main() {
    let defaults = Options::default();
    println!("AUDITD options: rtol={:e} atol={:?} h0={:e} max_steps={} dense_output={} interior={:?}", defaults.rtol, defaults.atol, defaults.h0, defaults.max_steps, defaults.dense_output, defaults.interior_error);
    for c in cases() {
        let n = c.n;
        let tight = Options { rtol: 1.0e-12, atol: vigilode::Atol::Scalar(1.0e-14), max_steps: 5_000_000, ..Options::default() };
        let reference = solve(&c, None, &tight);
        let pattern = [2.0, 0.5, 4.0];
        let mild: Vec<f64> = (0..n).map(|i| pattern[i % 3]).collect();
        let ones = vec![1.0; n];
        let wide: Vec<f64> = (0..n).map(|i| [1.0e3, 1.0, 1.0e-3][i % 3]).collect();
        let odd: Vec<f64> = (0..n).map(|i| [3.0, 0.7, 5.0][i % 3]).collect();
        let mut plain_attempts = 1usize;
        for (mname, d) in [("plain-ode", None), ("mass=identity", Some(&ones)), ("mass=diag(2,0.5,4,...)", Some(&mild)), ("mass=diag(3,0.7,5,...)", Some(&odd)), ("mass=diag(1e3,1,1e-3,...)", Some(&wide))] {
            let o = solve(&c, d.map(|v| v.as_slice()), &defaults);
            if d.is_none() {
                plain_attempts = o.4.max(1);
            }
            let err = o.1.iter().zip(&reference.1).map(|(a, b)| (a - b).abs() / (1.0e-9 + 1.0e-6 * b.abs())).fold(0.0_f64, f64::max);
            println!(
                "AUDITD {} {mname} success={} acc={} rej={} attempts={} x{:.2} true_err_scaled={:.3e} secs={:.4} driver={} stop={}",
                c.name, o.0, o.2, o.3, o.4, o.4 as f64 / plain_attempts as f64, err, o.7, o.5, o.6
            );
        }
        println!("AUDITD {} reference_ok={}", c.name, reference.0);
    }
}
