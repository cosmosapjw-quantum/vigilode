//! Audit probe (2026-12-21, scratch only): Robertson through the public facade, plain ODE against
//! mass forms and the standard index-1 DAE form, default options apart from tolerances.
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

fn rob_f(y: &[f64], f: &mut [f64]) {
    f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
    f[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
    f[2] = 3.0e7 * y[1] * y[1];
}
fn rob_j(y: &[f64]) -> [f64; 9] {
    [-0.04, 1.0e4 * y[2], 1.0e4 * y[1], 0.04, -1.0e4 * y[2] - 6.0e7 * y[1], -1.0e4 * y[1], 0.0, 6.0e7 * y[1], 0.0]
}

struct Out {
    ok: bool,
    y: Vec<f64>,
    acc: usize,
    rej: usize,
    attempts: usize,
    driver: String,
    stop: String,
}

fn solve(mass: Option<[f64; 9]>, dae: bool, t1: f64, rtol: f64) -> Out {
    let p = Problem::new(3, move |_, y, out| {
        let mut f = [0.0; 3];
        rob_f(y, &mut f);
        if dae {
            out[0] = f[0];
            out[1] = f[1];
            out[2] = y[0] + y[1] + y[2] - 1.0;
        } else if let Some(m) = mass {
            for i in 0..3 {
                out[i] = (0..3).map(|j| m[i * 3 + j] * f[j]).sum();
            }
        } else {
            out.copy_from_slice(&f);
        }
        Ok(())
    })
    .autonomous();
    let p = match (dae, mass) {
        (true, _) => p.mass(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
        (false, Some(m)) => p.mass(m.to_vec()),
        (false, None) => p,
    };
    let p = p.jacobian(Jacobian::dense(move |_, y, j| {
        let jj = rob_j(y);
        if dae {
            j[..6].copy_from_slice(&jj[..6]);
            j[6..9].copy_from_slice(&[1.0, 1.0, 1.0]);
        } else if let Some(m) = mass {
            for i in 0..3 {
                for k in 0..3 {
                    j[i * 3 + k] = (0..3).map(|l| m[i * 3 + l] * jj[l * 3 + k]).sum();
                }
            }
        } else {
            j.copy_from_slice(&jj);
        }
        Ok(())
    }));
    let opts = Options {
        h0: 1.0e-4,
        dense_output: false,
        interior_error: InteriorError::Off,
        max_steps: 2_000_000,
        atol: Atol::Scalar(rtol * 1.0e-2),
        rtol,
        ..Options::default()
    };
    match Rodas5p::solve(&p, (0.0, t1), &[1.0, 0.0, 0.0], &opts) {
        Err(e) => Out { ok: false, y: vec![f64::NAN; 3], acc: 0, rej: 0, attempts: 0, driver: String::new(), stop: format!("refused: {e:?}").chars().take(160).collect() },
        Ok(s) => Out {
            ok: s.is_success(),
            y: s.final_state().map(|v| v.to_vec()).unwrap_or_else(|| vec![f64::NAN; 3]),
            acc: s.stats.accepted_steps,
            rej: s.stats.rejected_steps,
            attempts: s.stats.attempts,
            driver: s.stats.route.driver_id.to_string(),
            stop: format!("{:?}", s.stats.stop).chars().take(120).collect(),
        },
    }
}

fn main() {
    let masses: Vec<(&str, Option<[f64; 9]>, bool)> = vec![
        ("plain-ode", None, false),
        ("mass=identity", Some([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]), false),
        ("mass=diag(2,0.5,4)", Some([2.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 4.0]), false),
        ("mass=diag(3,0.7,5)", Some([3.0, 0.0, 0.0, 0.0, 0.7, 0.0, 0.0, 0.0, 5.0]), false),
        ("mass=diag(1e3,1,1e-3)", Some([1.0e3, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0e-3]), false),
        ("mass=dense", Some([2.0, 1.0, 0.0, 1.0, 3.0, 0.5, 0.0, 0.5, 1.5]), false),
        ("dae=diag(1,1,0)+conservation", None, true),
    ];
    for t1 in [40.0, 4.0e3, 4.0e10] {
        // Tight plain-ODE reference for the true error.
        let reference = solve(None, false, t1, 1.0e-12);
        println!("AUDITF t1={t1:e} reference(rtol=1e-12) ok={} acc={} y={:?}", reference.ok, reference.acc, reference.y);
        for rtol in [1.0e-4, 1.0e-6, 1.0e-8] {
            let base = solve(None, false, t1, rtol);
            for (name, mass, dae) in &masses {
                let o = solve(*mass, *dae, t1, rtol);
                let err = o.y.iter().zip(&reference.y).map(|(a, b)| (a - b).abs() / (rtol * 1.0e-2 + rtol * b.abs())).fold(0.0_f64, f64::max);
                println!(
                    "AUDITF   t1={t1:e} rtol={rtol:e} {name} ok={} acc={} rej={} attempts={} attempts_over_plain={:.2} true_err_scaled={:.3e} driver={} stop={}",
                    o.ok,
                    o.acc,
                    o.rej,
                    o.attempts,
                    o.attempts as f64 / base.attempts.max(1) as f64,
                    err,
                    o.driver,
                    o.stop
                );
            }
        }
    }
}
