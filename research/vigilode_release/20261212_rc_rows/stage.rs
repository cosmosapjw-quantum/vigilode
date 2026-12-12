//! Isolate the very first linear solve from the ODE controller.
mod adapter;
use adapter::{Rows, Time};
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use serde_json::json;
use std::sync::Arc;
use vigilode::{Options, Rodas5p};
fn main() {
    adapter::controls();
    let gamma = 0.21193756319429014;
    let h = 2f64.powi(-16);
    let inv = 1. / (h * gamma);
    let lambda = 0.5894751544057045;
    let c = 1. - lambda;
    for n in [2usize, 64, 65, 180] {
        for p in [-100, -174, -175, -200] {
            for normalized in [false, true] {
                let a = if normalized { 1. } else { 2f64.powi(900) };
                let b = if normalized { 1. } else { 2f64.powi(p) };
                let mut m = vec![0.; n * n];
                for i in 0..n {
                    m[i * n + i] = 1.;
                }
                m[0] = a;
                m[1] = a * c;
                m[n] = b;
                m[n + 1] = b;
                let mut rhs = vec![0.; n];
                rhs[1] = b * lambda;
                let mut lu = MassDenseLuClient::new(n, &m).unwrap();
                let mut wc = WorkCounters::default();
                lu.factor(inv, &mut wc).unwrap();
                lu.solve_in_place(&mut rhs, &mut wc).unwrap();
                let u = rhs[0] * inv;
                let v = rhs[1] * inv;
                assert!(u.is_finite() && v.is_finite() && rhs[2..].iter().all(|x| *x == 0.));
                let eta1 = (u + c * v).abs() / (u.abs() + c * v.abs());
                let eta2 = (lambda - u - v).abs() / (lambda + u.abs() + v.abs());
                assert!(eta1 < 1e-14);
                if normalized || p >= -174 {
                    assert!(eta2 < 1e-14 && (v - 1.).abs() < 1e-14);
                }
                if p == -200 && !normalized {
                    assert!(eta2 > 0.17 && (v - lambda).abs() < 1e-14);
                }
                println!(
                    "{}",
                    json!({"n":n,"p":p,"rows":normalized,"u":u,"v":v,"eta1":eta1,"eta2":eta2,"div":(b*inv)/(a*inv)})
                );
            }
        }
    }
    // Two equivalent real expressions differ in binary64 before the adapter.
    let a = f64::from_bits(1);
    for producer_scaled in [false, true] {
        let m = if producer_scaled { 1. } else { a };
        let r = Rows::from_mass(&[m], 1, &[None]).unwrap();
        let prob = r
            .build(
                vec![m],
                Arc::new(move |_, _, out| {
                    out[0] = m * 0.25;
                    Ok(())
                }),
                Arc::new(|_, _, j| {
                    j[0] = 0.;
                    Ok(())
                }),
                Time::Auto,
            )
            .unwrap();
        let o = Options {
            h0: h,
            max_steps: 8,
            ..Options::default()
        };
        let s = Rodas5p::solve(&prob, (0., h), &[0.], &o).unwrap();
        assert!(s.is_success() && s.t.last() == Some(&h));
        let value = s.final_state().unwrap()[0];
        if producer_scaled {
            assert!((value - h / 4.).abs() < 1e-18);
        } else {
            assert_eq!(value, 0.);
        }
        println!(
            "{}",
            json!({"producer_scaled":producer_scaled,"raw_f":m*0.25,"value":value,"real":h/4.})
        );
    }

    // A nonfinite or nonreversible value reaching the wrapper must not yield Success.
    for (name, raw, time) in [
        ("inf_rhs", f64::INFINITY, Time::Difference),
        ("lost_nonzero_rhs", 3. * 2f64.powi(-52), Time::Auto),
        (
            "inf_ft",
            2f64.powi(1022),
            Time::Explicit(Arc::new(|_, _, v| {
                v[0] = f64::INFINITY;
                Ok(())
            })),
        ),
    ] {
        let m = 2f64.powi(1023);
        let r = Rows::from_mass(&[m], 1, &[None]).unwrap();
        let prob = r
            .build(
                vec![m],
                Arc::new(move |_, _, out| {
                    out[0] = raw;
                    Ok(())
                }),
                Arc::new(|_, _, j| {
                    j[0] = 0.;
                    Ok(())
                }),
                time,
            )
            .unwrap();
        let o = Options {
            h0: h,
            max_steps: 8,
            ..Options::default()
        };
        let how = match Rodas5p::solve(&prob, (0., h), &[0.], &o) {
            Ok(s) => {
                assert!(
                    !s.is_success()
                        && s.stats.stop.is_some()
                        && s.t.last().copied().unwrap_or(0.) < h
                );
                format!("{:?}", s.stats.stop)
            }
            Err(e) => format!("{e:?}"),
        };
        println!("{}", json!({"negative":name,"result":how}));
    }
}
