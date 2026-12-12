//! Development cases only. No project reference data or confirmatory runner.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

fn main() {
    let h = 2f64.powi(-16);
    let gamma = 0.21193756319429014;
    println!(
        "n,form,exp,mode,driver,success,attempts,reached,max_abs_err,y0,y1,factor_ok,solve_ok,k0,k1"
    );
    for n in [64usize, 65, 180] {
        for (block, exponent) in [
            (false, 0),
            (false, 1004),
            (false, 1010),
            (true, 0),
            (true, 1004),
            (true, 1005),
        ] {
            let a = 2f64.powi(exponent);
            let mut m = vec![0.; n * n];
            for i in 0..n {
                m[i * n + i] = a;
            }
            if block {
                m[1] = a;
                m[n] = a;
                m[n + 1] = -a;
            }
            let mut rhs = vec![a; n];
            if block {
                rhs.fill(0.);
                rhs[0] = a;
                rhs[1] = -a;
            }
            let form = if block { "block" } else { "diag" };
            let mut client = MassDenseLuClient::new(n, &m).unwrap();
            let mut wc = WorkCounters::default();
            let factor = client.factor(1. / (h * gamma), &mut wc).is_ok();
            let mut k = rhs.clone();
            let solved = client.solve_in_place(&mut k, &mut wc).is_ok();
            let p = Problem::new(n, move |_, _, f| {
                f.copy_from_slice(&rhs);
                Ok(())
            })
            .mass(m)
            .autonomous()
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.);
                Ok(())
            }));
            for (mode, dense_output, interior_error) in [
                ("end", false, InteriorError::WFilteredEnforce),
                ("off", true, InteriorError::Off),
                ("wf", true, InteriorError::WFilteredEnforce),
                ("seq", true, InteriorError::Enforce),
            ] {
                let o = Options {
                    h0: h,
                    rtol: 1e-6,
                    atol: Atol::Scalar(1e-12),
                    max_steps: 8,
                    dense_output,
                    interior_error,
                    ..Options::default()
                };
                let s = Rodas5p::solve(&p, (0., h), &vec![0.; n], &o);
                let (driver, success, attempts, reached, err, x, y) = match s {
                    Ok(s) => {
                        let state = s.final_state().unwrap();
                        let t = *s.t.last().unwrap();
                        let error = state
                            .iter()
                            .enumerate()
                            .map(|(i, v)| (v - if !block || i == 1 { t } else { 0. }).abs())
                            .fold(0f64, f64::max);
                        assert!(state.iter().all(|x| x.is_finite()));
                        (
                            s.stats.route.driver_id,
                            s.is_success(),
                            s.stats.attempts,
                            t == h,
                            error,
                            state[0],
                            state[1],
                        )
                    }
                    Err(e) => {
                        eprintln!("{n} {form} {exponent} {mode} {e:?}");
                        ("Err", false, 0, false, f64::NAN, f64::NAN, f64::NAN)
                    }
                };
                println!(
                    "{n},{form},{exponent},{mode},{driver},{success},{attempts},{reached},{err:e},{x:e},{y:e},{factor},{solved},{:e},{:e}",
                    k[0], k[1]
                );
            }
        }
    }
}
