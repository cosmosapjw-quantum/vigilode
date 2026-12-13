use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use serde_json::json;
use vigilode::{
    Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE,
    mass_scaling::RowScaledMassWorkspace,
};
fn main() {
    let h = 2f64.powi(-16);
    let a = 2f64.powi(900);
    let b = 2f64.powi(-200);
    let l = 0.5894751544057045;
    let c = 1. - l;
    for n in [3usize, 64, 65, 180] {
        let mut m = vec![0.; n * n];
        for i in 0..n {
            m[i * n + i] = 1.;
        }
        m[0] = a;
        m[n] = b;
        m[n + 1] = b;
        for p in [0, 100] {
            let mut lu = MassDenseLuClient::new(n, &m).unwrap();
            let mut w = WorkCounters::default();
            let mut rhs = vec![0.; n];
            rhs[0] = a;
            rhs[2] = 2f64.powi(p);
            let ok = lu
                .factor(1., &mut w)
                .and_then(|_| lu.solve_in_place(&mut rhs, &mut w))
                .is_ok();
            let reuse = lu.solve_in_place(&mut vec![0.; n], &mut w).is_ok();
            println!(
                "{}",
                json!({"case":"lu","n":n,"p":p,"ok":ok,"reuse":reuse,"u":rhs[0],"v":rhs[1]})
            );
        }
        m[1] = a * c;
        for r in [0, 51, 52, 100] {
            m[n + 2] = b * 2f64.powi(r);
            let p = Problem::new(n, move |_, _, f| {
                f.fill(0.);
                f[1] = b * l;
                Ok(())
            })
            .autonomous()
            .mass(m.clone())
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.);
                Ok(())
            }));
            for (mode, dense_output, interior_error) in [
                ("end", false, InteriorError::Off),
                ("off", true, InteriorError::Off),
                ("wf", true, InteriorError::WFilteredEnforce),
            ] {
                let o = Options {
                    h0: h,
                    dense_output,
                    interior_error,
                    rtol: 1e-6,
                    atol: Atol::Scalar(1e-12),
                    max_steps: 8,
                    ..Options::default()
                };
                let y0 = vec![0.; n];
                for (arm, s, z) in [
                    (
                        "A",
                        Rodas5p::solve(&p, (0., h), &y0, &o),
                        VigilODE::solve_mass_fast(&p, (0., h), &y0, &o),
                    ),
                    (
                        "B",
                        Rodas5p::solve_row_scaled(&p, (0., h), &y0, &o),
                        VigilODE::solve_mass_fast_row_scaled(&p, (0., h), &y0, &o),
                    ),
                ] {
                    let s = s.unwrap();
                    let z = z.unwrap();
                    let eq = |x: &[f64], y: &[f64]| {
                        x.len() == y.len()
                            && x.iter()
                                .zip(y)
                                .all(|(v, w)| v.is_finite() && v.to_bits() == w.to_bits())
                    };
                    assert!(
                        eq(&s.t, &z.t)
                            && s.status == z.status
                            && s.stats.counters == z.stats.counters
                            && s.y.len() == z.y.len()
                            && s.y.iter().zip(&z.y).all(|(x, y)| x.len() == n && eq(x, y))
                    );
                    let t = *s.t.last().unwrap();
                    let ok = s.is_success();
                    assert!(if ok {
                        t == h
                    } else {
                        t < h && s.stats.stop.is_some()
                    });
                    let mut peak = 0f64;
                    if ok {
                        for k in (if dense_output { 0 } else { 128 })..=128 {
                            let tt = h * (k as f64 / 128.);
                            let v = s.at(tt).unwrap();
                            assert!(v.len() == n && eq(&v, &z.at(tt).unwrap()));
                            for (i, x) in v.iter().enumerate() {
                                peak = peak.max(
                                    (x - match i {
                                        0 => -c * tt,
                                        1 => tt,
                                        _ => 0.,
                                    })
                                    .abs(),
                                );
                            }
                        }
                    }
                    println!(
                        "{}",
                        json!({"case":"split","n":n,"r":r,"arm":arm,"mode":mode,"t":t,"y2":s.final_state().unwrap()[1],"peak":ok.then_some(peak),"state":if !ok{"stopped"}else if peak>1e-12{"wrong"}else{"accurate"},"attempts":s.stats.attempts})
                    );
                }
            }
        }
    }
    let p = Problem::new(1, |_, _, f| {
        f[0] = 1.;
        Ok(())
    })
    .autonomous()
    .mass(vec![1.])
    .jacobian(Jacobian::dense(|_, _, j| {
        j[0] = 0.;
        Ok(())
    }));
    let mut ws = RowScaledMassWorkspace::new();
    let o = Options {
        h0: h,
        ..Options::default()
    };
    for (i, arg) in [Some(&[][..]), None, Some(&[][..]), None]
        .into_iter()
        .enumerate()
    {
        let s = ws.solve_mass_fast(&p, (0., h), &[0.], &o, arg);
        println!(
            "{}",
            json!({"case":"cache","index":i,"ok":s.is_ok_and(|s|s.is_success())})
        );
    }
}
