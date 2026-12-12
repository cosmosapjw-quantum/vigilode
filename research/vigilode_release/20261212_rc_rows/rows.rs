mod adapter;
use adapter::{Fill, Rows, Time};
use serde_json::json;
use std::sync::Arc;
use vigilode::Jacobian;
use vigilode::{Atol, InteriorError, Options, Problem, Rodas5p, Solution, VigilODE};
const LAMBDA: f64 = 0.5894751544057045;
const C: f64 = 1. - LAMBDA;
#[derive(Copy, Clone, Debug, PartialEq)]
enum Case {
    Tiny(u64),
    Diag,
    Block,
    Split(i32),
    Dae(i32),
    Hetero,
    Time(bool),
    Alg,
}
impl Case {
    fn h(self) -> f64 {
        if matches!(
            self,
            Self::Tiny(_) | Self::Diag | Self::Block | Self::Split(_)
        ) {
            2f64.powi(-16)
        } else {
            2f64.powi(-18)
        }
    }
    fn exact(self, t: f64, i: usize) -> f64 {
        match self {
            Self::Tiny(_) | Self::Diag => t,
            Self::Block => {
                if i == 1 {
                    t
                } else {
                    0.
                }
            }
            Self::Split(_) => match i {
                0 => -C * t,
                1 => t,
                _ => 0.,
            },
            Self::Dae(_) | Self::Hetero => {
                let x = 0.5 * (-t).exp();
                match i {
                    0 => x,
                    1 => x * x,
                    _ => 0.,
                }
            }
            Self::Time(_) => 0.5 * t + 0.5 * t * t,
            Self::Alg => {
                if i < 2 {
                    0.5 * t
                } else {
                    0.
                }
            }
        }
    }
    fn build(self, n: usize, arm: &str) -> Result<Problem, &'static str> {
        let unit = arm == "unit";
        let mut m = vec![0.; n * n];
        let mut hint = vec![None; n];
        let mut scale = vec![1.; n];
        if !unit {
            match self {
                Self::Tiny(k) => scale.fill(f64::from_bits(k)),
                Self::Diag => scale.fill(2f64.powi(1010)),
                Self::Block => scale.fill(2f64.powi(1005)),
                Self::Split(p) => {
                    scale[0] = 2f64.powi(900);
                    scale[1] = 2f64.powi(p);
                }
                Self::Dae(p) => scale.fill(2f64.powi(p)),
                Self::Hetero => {
                    scale[0] = 2f64.powi(1023);
                    scale[1] = 2f64.powi(-900);
                }
                Self::Time(_) => scale.fill(2f64.powi(1023)),
                Self::Alg => scale[1] = 2f64.powi(1023),
            }
        }
        for (i, &a) in scale.iter().enumerate() {
            m[i * n + i] = a;
        }
        match self {
            Self::Block => {
                m[1] = scale[0];
                m[n] = scale[1];
                m[n + 1] = -scale[1];
            }
            Self::Split(_) => {
                m[1] = scale[0] * C;
                m[n] = scale[1];
            }
            Self::Dae(p) => {
                m[n + 1] = 0.;
                hint[1] = Some(p);
            }
            Self::Hetero => {
                m[n + 1] = 0.;
                hint[1] = Some(-900);
            }
            Self::Alg => {
                m[n + 1] = 0.;
                hint[1] = Some(1023);
            }
            _ => {}
        }
        let s = scale.clone();
        let f: Fill = Arc::new(move |t, y, f| {
            f.fill(0.);
            match self {
                Self::Tiny(_) | Self::Diag => f.copy_from_slice(&s),
                Self::Block => {
                    f[0] = s[0];
                    f[1] = -s[1];
                }
                Self::Split(_) => f[1] = s[1] * LAMBDA,
                Self::Dae(_) | Self::Hetero => {
                    f[0] = -s[0] * y[0];
                    f[1] = s[1] * (y[0] * y[0] - y[1]);
                }
                Self::Time(_) => f.fill(s[0] * (0.5 + t)),
                Self::Alg => {
                    f[0] = 0.5;
                    f[1] = s[1] * (y[0] - y[1]);
                }
            };
            Ok(())
        });
        let s = scale.clone();
        let j: Fill = Arc::new(move |_, y, j| {
            j.fill(0.);
            match self {
                Self::Dae(_) | Self::Hetero => {
                    j[0] = -s[0];
                    j[n] = s[1] * (2. * y[0]);
                    j[n + 1] = -s[1];
                }
                Self::Alg => {
                    j[n] = s[1];
                    j[n + 1] = -s[1];
                }
                _ => {}
            };
            Ok(())
        });
        let ft: Fill = Arc::new(move |_, _, out| {
            out.copy_from_slice(&scale);
            Ok(())
        });
        let time = match self {
            Self::Time(true) => Time::Explicit(ft),
            Self::Time(false) => Time::Difference,
            _ => Time::Auto,
        };
        if unit || arm == "guard" {
            let p = Problem::new(n, move |t, y, z| f(t, y, z))
                .mass(m)
                .jacobian(Jacobian::dense(move |t, y, z| j(t, y, z)));
            return Ok(match time {
                Time::Auto => p.autonomous(),
                Time::Difference => p,
                Time::Explicit(ft) => p.time_derivative(move |t, y, z| ft(t, y, z)),
            });
        }
        let rows = match arm {
            "rows" => Rows::from_mass(&m, n, &hint)?,
            "shift19" => Rows::fixed(&vec![19; n])?,
            "shift20" => Rows::fixed(&vec![20; n])?,
            "common" => Rows::fixed(&vec![900; n])?,
            _ => panic!(),
        };
        rows.build(m, f, j, time)
    }
}
fn eq(x: &[f64], y: &[f64]) -> bool {
    x.len() == y.len() && x.iter().zip(y).all(|(v, w)| v.to_bits() == w.to_bits())
}
fn same(a: &Solution, b: &Solution) -> bool {
    a.status == b.status
        && a.stats.route.driver_id == b.stats.route.driver_id
        && a.stats.route.entry_point == b.stats.route.entry_point
        && a.stats.counters == b.stats.counters
        && a.stats.attempts == b.stats.attempts
        && a.stats.accepted_steps == b.stats.accepted_steps
        && a.stats.rejected_steps == b.stats.rejected_steps
        && eq(&a.t, &b.t)
        && a.y.len() == b.y.len()
        && a.y.iter().zip(&b.y).all(|(x, y)| eq(x, y))
}
fn main() {
    adapter::controls();
    let mut tasks = Vec::new();
    for n in [1usize, 64, 65, 180] {
        for u in [1u64, 2, 3, 4, 8, 16, 32, 256, 4096] {
            tasks.push((n, Case::Tiny(u)));
        }
    }
    for n in [64usize, 65, 180] {
        for kind in [Case::Diag, Case::Block] {
            tasks.push((n, kind));
        }
    }
    for n in [2usize, 64, 65, 180] {
        for p in [-100, -174, -175, -200] {
            tasks.push((n, Case::Split(p)));
        }
    }
    for n in [64usize, 65, 180] {
        for p in [0, 1003, 1004, 1008, 1023] {
            tasks.push((n, Case::Dae(p)));
        }
        for kind in [Case::Hetero, Case::Time(true), Case::Time(false), Case::Alg] {
            tasks.push((n, kind));
        }
    }
    for (n, c) in tasks {
        let h = c.h();
        let y0 = (0..n).map(|i| c.exact(0., i)).collect::<Vec<_>>();
        for (mode, dense_output, interior_error) in [
            ("end", false, InteriorError::Off),
            ("off", true, InteriorError::Off),
            ("wf", true, InteriorError::WFilteredEnforce),
        ] {
            let opts = Options {
                h0: h,
                dense_output,
                interior_error,
                rtol: 1e-6,
                atol: Atol::Scalar(1e-12),
                max_steps: 8,
                ..Options::default()
            };
            let unit = Rodas5p::solve(&c.build(n, "unit").unwrap(), (0., h), &y0, &opts).unwrap();
            let mut arms = vec!["unit", "guard", "rows"];
            if c == Case::Dae(1023) {
                arms.extend(["shift19", "shift20"]);
            }
            if matches!(c, Case::Split(_)) {
                arms.push("common");
            }
            for arm in arms {
                let id = format!("{c:?}");
                let Ok(p) = c.build(n, arm) else {
                    println!(
                        "{}",
                        json!({"case":id,"n":n,"mode":mode,"arm":arm,"state":"refused_at_setup"})
                    );
                    continue;
                };
                let s = Rodas5p::solve(&p, (0., h), &y0, &opts).unwrap();
                let exp = VigilODE::solve_mass_fast(&p, (0., h), &y0, &opts).unwrap();
                let mut same_api = same(&s, &exp);
                let mut same_unit = same(&s, &unit);
                let t = *s.t.last().unwrap();
                let reached = t == h;
                let success = s.is_success();
                assert!(!success || reached);
                let v = s.final_state().unwrap();
                assert_eq!(v.len(), n);
                assert!(
                    s.t.iter().all(|t| t.is_finite()) && s.t.windows(2).all(|ts| ts[1] > ts[0])
                );
                assert!(
                    s.y.len() == s.t.len()
                        && s.y
                            .iter()
                            .all(|y| y.len() == n && y.iter().all(|x| x.is_finite()))
                );
                let mut peak = 0_f64;
                let mut end = 0_f64;
                let mut con = 0_f64;
                let mut grid = 0;
                if success {
                    for k in (if dense_output { 0 } else { 128 })..=128 {
                        let tk = h * (k as f64 / 128.);
                        let y = s.at(tk).unwrap();
                        assert_eq!(y.len(), n);
                        assert!(y.iter().all(|x| x.is_finite()));
                        same_api &= exp.at(tk).is_some_and(|z| eq(&y, &z));
                        same_unit &= unit.at(tk).is_some_and(|z| eq(&y, &z));
                        for (i, val) in y.iter().enumerate() {
                            let e = (val - c.exact(tk, i)).abs();
                            peak = peak.max(e);
                            if k == 128 {
                                end = end.max(e);
                            }
                        }
                        if matches!(c, Case::Dae(_) | Case::Hetero) {
                            con = con.max((y[1] - y[0] * y[0]).abs());
                        }
                        if c == Case::Alg {
                            con = con.max((y[1] - y[0]).abs());
                        }
                        grid += 1;
                    }
                }
                let state = if !success {
                    "stopped"
                } else if end > 1e-12 {
                    "wrong_endpoint"
                } else if peak > 1e-12 || con > 1e-12 {
                    "wrong_dense"
                } else {
                    "accurate"
                };
                println!(
                    "{}",
                    json!({"case":id,"n":n,"mode":mode,"arm":arm,"state":state,"actual_t":t,"target":h,"driver":s.stats.route.driver_id,
 "attempts":s.stats.attempts,"success":success,"grid":grid,"api_equal":same_api,"unit_equal":same_unit,
 "end":success.then_some(end),"peak":success.then_some(peak),"constraint":success.then_some(con),
 "v0":v[0],"v1":v.get(1),"stop":format!("{:?}",s.stats.stop),"counters":s.stats.counters})
                );
            }
        }
    }
}
