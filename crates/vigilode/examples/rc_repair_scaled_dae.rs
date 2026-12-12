//! Research-only singular-mass and extreme RHS witness.
use serde_json::json;
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

fn main() {
    let n = 65;
    let h = 2f64.powi(-18);
    for exponent in [0, 1008, 1023] {
        let a = 2f64.powi(exponent);
        let mut mass = vec![0.0; n * n];
        for i in (0..n).filter(|&i| i != 1) {
            mass[n * i + i] = a;
        }
        let problem = Problem::new(n, move |_, y, f| {
            f.fill(0.);
            f[0] = -a * y[0];
            f[1] = a * (y[0] * y[0] - y[1]);
            Ok(())
        })
        .autonomous()
        .mass(mass)
        .jacobian(Jacobian::dense(move |_, y, j| {
            j.fill(0.);
            j[0] = -a;
            j[n] = a * (2.0 * y[0]);
            j[n + 1] = -a;
            Ok(())
        }));
        let mut y0 = vec![0.0; n];
        y0[0] = 0.5;
        y0[1] = 0.25;
        for (mode, dense, interior) in [
            ("end", false, InteriorError::Off),
            ("off", true, InteriorError::Off),
            ("wf", true, InteriorError::WFilteredEnforce),
        ] {
            let result = Rodas5p::solve(
                &problem,
                (0., h),
                &y0,
                &Options {
                    h0: h,
                    rtol: 1e-6,
                    atol: Atol::Scalar(1e-12),
                    max_steps: 8,
                    dense_output: dense,
                    interior_error: interior,
                    ..Options::default()
                },
            )
            .unwrap();
            let t = *result.t.last().unwrap();
            let mut error = 0.0_f64;
            let mut constraint = 0.0_f64;
            let last = result.final_state().unwrap();
            assert!(last.iter().all(|v| v.is_finite()));
            for i in if dense && t == h { 0..=128 } else { 128..=128 } {
                let at = t * (f64::from(i) / 128.0);
                let state = result.at(at).unwrap();
                assert!(state.iter().all(|v| v.is_finite()));
                let exact = 0.5 * (-at).exp();
                error = error
                    .max((state[0] - exact).abs())
                    .max((state[1] - exact * exact).abs());
                constraint = constraint.max((state[1] - state[0] * state[0]).abs());
            }
            println!(
                "{}",
                json!({"exponent": exponent, "mode": mode, "target": h, "actual_t": t,
                "status": result.status, "success": result.is_success(), "error": error,
                "constraint": constraint, "end_bits": last.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                "stop": result.stats.stop, "counters": result.stats.counters, "driver_work": result.stats.driver_work})
            );
        }
    }
}
