//! Audit survey (2026-12-21, scratch only): ordinary stiff problems written in mass form
//! `M y' = M f(y)` with benign constant masses, through the public facade with default options
//! apart from tolerances. For every cell the plain ODE `y' = f(y)` is solved with the same
//! tolerances; a tight plain solve gives the true error. One JSON line per mass-form run.
use std::sync::Arc;
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

type F = Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync>;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Case {
    name: String,
    n: usize,
    f: F,
    j: F, // row-major n*n
    y0: Vec<f64>,
    t1: f64,
}

fn robertson() -> Case {
    Case {
        name: "robertson".into(),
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
    }
}

fn vdp() -> Case {
    let eps = 1.0e-6;
    Case {
        name: "vanderpol_eps1e-6".into(),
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
    }
}

fn orego() -> Case {
    Case {
        name: "oregonator".into(),
        n: 3,
        f: Arc::new(|y, f| {
            f[0] = 77.27 * (y[1] + y[0] * (1.0 - 8.375e-6 * y[0] - y[1]));
            f[1] = (y[2] - (1.0 + y[0]) * y[1]) / 77.27;
            f[2] = 0.161 * (y[0] - y[2]);
        }),
        j: Arc::new(|y, j| {
            j.copy_from_slice(&[
                77.27 * (1.0 - 2.0 * 8.375e-6 * y[0] - y[1]),
                77.27 * (1.0 - y[0]),
                0.0,
                -y[1] / 77.27,
                -(1.0 + y[0]) / 77.27,
                1.0 / 77.27,
                0.161,
                0.0,
                -0.161,
            ]);
        }),
        y0: vec![1.0, 2.0, 3.0],
        t1: 360.0,
    }
}

fn diffusion(n: usize, kappa: f64) -> Case {
    Case {
        name: format!("diffusion_n{n}_k{kappa:e}"),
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
    }
}

struct Out {
    ok: bool,
    y: Vec<f64>,
    acc: usize,
    rej: usize,
    attempts: usize,
    stop: String,
    secs: f64,
}

fn solve(c: &Case, mass: Option<&[f64]>, rtol: f64, max_steps: usize) -> Out {
    let n = c.n;
    let (f, j) = (c.f.clone(), c.j.clone());
    let m_rhs = mass.map(|m| m.to_vec());
    let m_jac = mass.map(|m| m.to_vec());
    let p = Problem::new(n, move |_, y, out| {
        match &m_rhs {
            None => f(y, out),
            Some(m) => {
                let mut tmp = vec![0.0; n];
                f(y, &mut tmp);
                for i in 0..n {
                    out[i] = (0..n).map(|k| m[i * n + k] * tmp[k]).sum();
                }
            }
        }
        Ok(())
    })
    .autonomous();
    let p = match mass {
        Some(m) => p.mass(m.to_vec()),
        None => p,
    };
    let p = p.jacobian(Jacobian::dense(move |_, y, out| {
        match &m_jac {
            None => j(y, out),
            Some(m) => {
                let mut tmp = vec![0.0; n * n];
                j(y, &mut tmp);
                for i in 0..n {
                    for k in 0..n {
                        out[i * n + k] = (0..n).map(|l| m[i * n + l] * tmp[l * n + k]).sum();
                    }
                }
            }
        }
        Ok(())
    }));
    let opts = Options {
        h0: 1.0e-6,
        dense_output: false,
        interior_error: InteriorError::Off,
        max_steps,
        atol: Atol::Scalar(rtol * 1.0e-2),
        rtol,
        ..Options::default()
    };
    let t0 = std::time::Instant::now();
    let r = Rodas5p::solve(&p, (0.0, c.t1), &c.y0, &opts);
    let secs = t0.elapsed().as_secs_f64();
    match r {
        Err(e) => Out { ok: false, y: vec![f64::NAN; n], acc: 0, rej: 0, attempts: 0, stop: format!("refused: {e:?}").chars().take(120).collect(), secs },
        Ok(s) => Out {
            ok: s.is_success(),
            y: s.final_state().map(|v| v.to_vec()).unwrap_or_else(|| vec![f64::NAN; n]),
            acc: s.stats.accepted_steps,
            rej: s.stats.rejected_steps,
            attempts: s.stats.attempts,
            stop: format!("{:?}", s.stats.stop).chars().take(110).collect(),
            secs,
        },
    }
}

fn masses(n: usize, rng: &mut Rng) -> Vec<(String, Vec<f64>)> {
    let diag = |d: &[f64]| {
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            m[i * n + i] = d[i];
        }
        m
    };
    let mut out = vec![("identity".to_string(), diag(&vec![1.0; n]))];
    for s in 0..2 {
        let d: Vec<f64> = (0..n).map(|_| 2f64.powi((rng.next() % 13) as i32 - 6)).collect();
        out.push((format!("diag_pow2_pm6_{s}"), diag(&d)));
    }
    for s in 0..5 {
        let d: Vec<f64> = (0..n).map(|_| 10f64.powf(rng.unit() * 2.0 - 1.0)).collect();
        out.push((format!("diag_1e-1..1e1_{s}"), diag(&d)));
    }
    for s in 0..3 {
        let d: Vec<f64> = (0..n).map(|_| 10f64.powf(rng.unit() * 6.0 - 3.0)).collect();
        out.push((format!("diag_1e-3..1e3_{s}"), diag(&d)));
    }
    if n <= 8 {
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            for k in 0..n {
                m[i * n + k] = if i == k { 2.0 + rng.unit() } else { (rng.unit() - 0.5) / n as f64 };
            }
        }
        out.push(("dense_diag_dominant".to_string(), m));
    }
    out
}

fn main() {
    let cases = vec![robertson(), vdp(), orego(), diffusion(8, 1.0e2), diffusion(8, 1.0e5), diffusion(32, 1.0e4), diffusion(65, 1.0e4)];
    for c in &cases {
        let n = c.n;
        let reference = solve(c, None, 1.0e-12, 2_000_000);
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (n as u64 * 7919 + c.name.len() as u64));
        let ms = masses(n, &mut rng);
        for rtol in [1.0e-4, 1.0e-6, 1.0e-8] {
            let plain = solve(c, None, rtol, 2_000_000);
            let scaled = |y: &[f64]| -> f64 {
                y.iter().zip(&reference.y).map(|(a, b)| (a - b).abs() / (rtol * 1.0e-2 + rtol * b.abs())).fold(0.0_f64, f64::max)
            };
            let cap = (200 * plain.attempts).max(20_000);
            for (mname, m) in &ms {
                let o = solve(c, Some(m), rtol, cap);
                println!(
                    "{{\"case\":\"{}\",\"n\":{n},\"mass\":\"{mname}\",\"rtol\":{rtol:e},\"ref_ok\":{},\"plain_ok\":{},\"plain_attempts\":{},\"plain_rej\":{},\"plain_err\":{:e},\"ok\":{},\"acc\":{},\"rej\":{},\"attempts\":{},\"err\":{:e},\"cap\":{cap},\"secs\":{:e},\"plain_secs\":{:e},\"stop\":{:?}}}",
                    c.name, reference.ok, plain.ok, plain.attempts, plain.rej, scaled(&plain.y), o.ok, o.acc, o.rej, o.attempts, scaled(&o.y), o.secs, plain.secs, o.stop
                );
            }
        }
    }
}
