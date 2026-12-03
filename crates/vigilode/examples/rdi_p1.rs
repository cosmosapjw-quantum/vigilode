//! P1 historical training diagnostic only; no production selector.
#[path = "imex_adversarial_bench/cases.rs"]
mod cases;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
#[path = "rdi_p1/probe.rs"]
mod probe;
use probe::{Action, Decl, Snapshot, norm, normalized, probe};
use rodas5p_core::WorkCounters;
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_integrators::{
    ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear,
    SparseDirectImexLinear, SparseLinearPart,
};
use serde_json::{Value, json};
use std::{hint::black_box, sync::Arc, time::Instant};
use vigilode::SeparableImexLinear;
use vigilode::spatial::{DiffusionGrid, SpatialRows};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Lop = Arc<dyn Fn(&[f64], &mut [f64]) + Send + Sync>;
const REF: &str = include_str!("../../../research/vigilode_rdi/H0/REFERENCES.json");
struct Model {
    name: String,
    tf: f64,
    y0: Vec<f64>,
    p: ImexSplitProblem,
    lin: Box<dyn ImexStiffLinear>,
    oracle_l: Lop,
    full: cases::ImexRhsFn,
    jac: cases::ImexJvpFn,
    dt: Option<cases::ImexRhsFn>,
    conservation: Option<(Vec<f64>, f64)>,
    exact_pr: bool,
}
fn history(c: cases::ImexBenchCase) -> R<Model> {
    let p = c.build_imex_problem(&cases::WallCapGuard::new(100.));
    let lin = c.build_linear();
    let (cp, ri, va) = c.csc_slices();
    let (cp, ri, va) = (cp.to_vec(), ri.to_vec(), va.to_vec());
    let l: Lop = Arc::new(move |x, o| {
        o.fill(0.);
        for (j, &v) in x.iter().enumerate() {
            for k in cp[j] as usize..cp[j + 1] as usize {
                o[ri[k] as usize] += va[k] * v
            }
        }
    });
    let conservation = if let Some(m) = &c.sphere_grid_meta {
        let w = (0..c.n)
            .map(|i| {
                let r = i / m.np;
                let a = std::f64::consts::PI / m.nt as f64;
                ((r as f64) * a).cos() - (((r + 1) as f64) * a).cos()
            })
            .collect();
        Some((w, m.linear_rate))
    } else {
        None
    };
    Ok(Model {
        name: c.id.into(),
        tf: c.tf,
        y0: c.y0,
        p,
        lin,
        oracle_l: l,
        full: c.full_rhs_fn,
        jac: c.full_jvp_fn,
        dt: c.full_df_dt_fn,
        conservation,
        exact_pr: false,
    })
}
fn manufactured(name: &str) -> R<Model> {
    if name == "P1-PR" {
        let l = SparseLinearPart::new(1, 1, vec![0, 1], vec![0], vec![-1000.])?;
        let lin = Box::new(SparseDirectImexLinear::new(
            &l,
            SparseLuPath::FlopThreshold,
        )?);
        let f: cases::ImexRhsFn = Arc::new(|t, _, o| {
            o[0] = t.cos() + 1000. * (1. + t.sin());
            Ok(())
        });
        let j: cases::ImexJvpFn = Arc::new(|_, _, _, o| {
            o[0] = 0.;
            Ok(())
        });
        return Ok(Model {
            name: name.into(),
            tf: 0.5,
            y0: vec![1.],
            p: ImexSplitProblem::new(name, 1, false, f)?.with_nonlinear_jvp(j),
            lin,
            oracle_l: Arc::new(|x, o| o[0] = -1000. * x[0]),
            full: Arc::new(|t, y, o| {
                o[0] = t.cos() - 1000. * (y[0] - 1. - t.sin());
                Ok(())
            }),
            jac: Arc::new(|_, _, v, o| {
                o[0] = -1000. * v[0];
                Ok(())
            }),
            dt: Some(Arc::new(|t, _, o| {
                o[0] = -t.sin() + 1000. * t.cos();
                Ok(())
            })),
            conservation: None,
            exact_pr: true,
        });
    }
    if name != "P1-BOX3D" {
        return Err("unknown manufactured case".into());
    }
    let (nx, ny, nz) = (12usize, 10usize, 8usize);
    let n = nx * ny * nz;
    let grid = DiffusionGrid::periodic_box::<3>([nx, ny, nz], [1., 1., 1.], [0.03, 0.05, 0.07])?;
    let lin = Box::new(SeparableImexLinear::new(&grid, 0., SpatialRows::Serial)?);
    let oracle_l: Lop = Arc::new(move |x, o| {
        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let idx = |a: usize, b: usize, c: usize| (c * ny + b) * nx + a;
                    let i = idx(ix, iy, iz);
                    let v = x[i];
                    o[i] = 0.03
                        * (nx * nx) as f64
                        * (x[idx((ix + 1) % nx, iy, iz)] + x[idx((ix + nx - 1) % nx, iy, iz)]
                            - 2. * v)
                        + 0.05
                            * (ny * ny) as f64
                            * (x[idx(ix, (iy + 1) % ny, iz)] + x[idx(ix, (iy + ny - 1) % ny, iz)]
                                - 2. * v)
                        + 0.07
                            * (nz * nz) as f64
                            * (x[idx(ix, iy, (iz + 1) % nz)] + x[idx(ix, iy, (iz + nz - 1) % nz)]
                                - 2. * v);
                }
            }
        }
    });
    let q = Arc::new(
        (0..n)
            .map(|i| 1.5 + 0.5 * (0.17 * i as f64).sin())
            .collect::<Vec<_>>(),
    );
    let y0 = (0..n)
        .map(|i| 0.6 + 0.1 * (0.13 * i as f64).sin())
        .collect();
    let q1 = q.clone();
    let q2 = q.clone();
    let q3 = q.clone();
    let q4 = q.clone();
    let l1 = oracle_l.clone();
    let l2 = oracle_l.clone();
    let f: cases::ImexRhsFn = Arc::new(move |_, y, o| {
        for i in 0..n {
            o[i] = q1[i] * y[i] * (1. - y[i])
        }
        Ok(())
    });
    let j: cases::ImexJvpFn = Arc::new(move |_, y, v, o| {
        for i in 0..n {
            o[i] = q2[i] * (1. - 2. * y[i]) * v[i]
        }
        Ok(())
    });
    Ok(Model {
        name: name.into(),
        tf: 0.2,
        y0,
        p: ImexSplitProblem::new(name, n, true, f)?.with_nonlinear_jvp(j),
        lin,
        oracle_l,
        full: Arc::new(move |_, y, o| {
            l1(y, o);
            for i in 0..n {
                o[i] += q3[i] * y[i] * (1. - y[i])
            }
            Ok(())
        }),
        jac: Arc::new(move |_, y, v, o| {
            l2(v, o);
            for i in 0..n {
                o[i] += q4[i] * (1. - 2. * y[i]) * v[i]
            }
            Ok(())
        }),
        dt: None,
        conservation: Some((vec![1.; n], 0.)),
        exact_pr: false,
    })
}
fn action(
    p: &ImexSplitProblem,
    l: &mut dyn ImexStiffLinear,
    s: &Snapshot<'_>,
    q: Action,
    v: &[f64],
    o: &mut [f64],
    w: &mut WorkCounters,
) -> probe::Result<()> {
    let r = match q {
        Action::F => p.eval_nonlinear_into(s.t, v, o, w),
        Action::G | Action::Jg => l.apply_l(s.t, v, o, w),
        Action::Jf => p.eval_nonlinear_jvp_into(s.t, s.y, v, o, w),
    };
    r.map_err(|e| e.to_string())
}
fn scan(
    m: &mut Model,
    d: Decl,
    s: &Snapshot<'_>,
    dirs: &[Vec<f64>],
) -> R<(probe::Report, WorkCounters)> {
    let mut w = WorkCounters::default();
    let r = probe(d, s, dirs, |q, v, o| {
        action(&m.p, m.lin.as_mut(), s, q, v, o, &mut w)
    })?;
    assert_eq!(w.rhs_calls, 1);
    assert_eq!(w.jvp_calls, 2 * dirs.len() as u64);
    assert_eq!(w.linear_matvecs, 1 + 2 * dirs.len() as u64);
    Ok((r, w))
}
fn diff(a: &[f64], b: &[f64]) -> f64 {
    norm(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>())
}
fn scaled(a: &[f64], b: &[f64]) -> f64 {
    diff(a, b) / (1. + norm(a) + norm(b))
}
fn endpoint(a: &[f64], b: &[f64]) -> f64 {
    diff(a, b) / norm(b).max(1e-30)
}
fn fd(m: &Model, t: f64, y: &[f64], v: &[f64], eps: f64, counts: &mut usize) -> R<Vec<f64>> {
    let vn = norm(v);
    if vn == 0. {
        return Ok(vec![0.; v.len()]);
    }
    let u = normalized(v)?;
    let step = eps * (1. + norm(y) / (y.len() as f64).sqrt());
    let yp = y
        .iter()
        .zip(&u)
        .map(|(x, z)| x + step * z)
        .collect::<Vec<_>>();
    let ym = y
        .iter()
        .zip(&u)
        .map(|(x, z)| x - step * z)
        .collect::<Vec<_>>();
    let mut a = vec![0.; v.len()];
    let mut b = a.clone();
    (m.p.nonlinear)(t, &yp, &mut a)?;
    (m.p.nonlinear)(t, &ym, &mut b)?;
    *counts += 2;
    Ok(a.iter()
        .zip(&b)
        .map(|(x, z)| (x - z) * vn / (2. * step))
        .collect())
}
fn audit(m: &mut Model, s: &Snapshot<'_>, dirs: &[Vec<f64>], report: &probe::Report) -> R<Value> {
    let n = s.y.len();
    let mut f = vec![0.; n];
    let mut g = f.clone();
    let mut a = f.clone();
    let mut b = f.clone();
    let mut c = f.clone();
    let mut w = WorkCounters::default();
    action(&m.p, m.lin.as_mut(), s, Action::F, s.y, &mut f, &mut w)?;
    action(&m.p, m.lin.as_mut(), s, Action::G, s.y, &mut g, &mut w)?;
    (m.full)(s.t, s.y, &mut a)?;
    let sum = f.iter().zip(&g).map(|(x, y)| x + y).collect::<Vec<_>>();
    let rhs_error = scaled(&sum, &a);
    (m.oracle_l)(s.y, &mut b);
    let mut l_error = scaled(&g, &b);
    let mut jac_error = 0.0_f64;
    let mut fd_error = 0.0_f64;
    let mut comm_error = 0.0_f64;
    let mut count = 0;
    let mut oracle_actions = 1;
    let mut full_jvp = 0;
    for (v, r) in dirs.iter().zip(&report.directions) {
        let u = normalized(v)?;
        action(&m.p, m.lin.as_mut(), s, Action::Jf, &u, &mut f, &mut w)?;
        action(&m.p, m.lin.as_mut(), s, Action::Jg, &u, &mut g, &mut w)?;
        (m.jac)(s.t, s.y, &u, &mut a)?;
        full_jvp += 1;
        for i in 0..n {
            c[i] = f[i] + g[i]
        }
        jac_error = jac_error.max(scaled(&c, &a));
        (m.oracle_l)(&u, &mut b);
        oracle_actions += 1;
        l_error = l_error.max(scaled(&g, &b));
        for eps in [1e-4, 3e-5] {
            let av = fd(m, s.t, s.y, &u, eps, &mut count)?;
            fd_error = fd_error.max(scaled(&av, &f));
            let ab = fd(m, s.t, s.y, &b, eps, &mut count)?;
            let mut ba = vec![0.; n];
            (m.oracle_l)(&av, &mut ba);
            oracle_actions += 1;
            let cc = ab.iter().zip(&ba).map(|(x, y)| x - y).collect::<Vec<_>>();
            let ec = diff(&cc, &r.comm) / (1. + norm(&ab) + norm(&ba) + r.denom);
            if !ec.is_finite() {
                return Err("nonfinite independent commutator".into());
            }
            comm_error = comm_error.max(ec);
        }
    }
    let mut time_error = None;
    if let Some(dt) = &m.dt {
        let eps = 3e-6;
        (m.p.nonlinear)(s.t + eps, s.y, &mut f)?;
        (m.p.nonlinear)(s.t - eps, s.y, &mut g)?;
        count += 2;
        (dt)(s.t, s.y, &mut a)?;
        for i in 0..n {
            c[i] = (f[i] - g[i]) / (2. * eps)
        }
        time_error = Some(scaled(&a, &c));
    }
    let conservation = if let Some((weights, rate)) = &m.conservation {
        (m.oracle_l)(s.y, &mut b);
        oracle_actions += 1;
        let terms = b
            .iter()
            .zip(s.y)
            .zip(weights)
            .map(|((g, y), w)| w * (g - rate * y))
            .collect::<Vec<_>>();
        Some(terms.iter().sum::<f64>().abs() / (1. + terms.iter().map(|x| x.abs()).sum::<f64>()))
    } else {
        None
    };
    let passes = rhs_error <= 1e-10
        && jac_error <= 1e-10
        && l_error <= 1e-10
        && fd_error <= 1e-6
        && comm_error <= 1e-6
        && time_error.is_none_or(|x| x <= 1e-6)
        && conservation.is_none_or(|x| x <= 1e-10);
    Ok(
        json!({"pass":passes,"rhs_identity":rhs_error,"jvp_identity":jac_error,"linear_oracle":l_error,"fd_jf":fd_error,"fd_commutator":comm_error,"time_derivative":time_error,"diffusion_conservation":conservation,"audit_work":w,"fd_rhs_calls":count,"full_rhs_calls":1,"full_jvp_calls":full_jvp,"oracle_l_calls":oracle_actions,"full_time_derivative_calls":usize::from(m.dt.is_some())}),
    )
}
fn directions(y: &[f64]) -> Vec<Vec<f64>> {
    let n = y.len();
    vec![
        if norm(y) == 0. {
            vec![1.; n]
        } else {
            y.to_vec()
        },
        (0..n).map(|i| if i % 2 == 0 { 1. } else { -1. }).collect(),
        (0..n)
            .map(|i| {
                let x = (i + 1) as f64;
                (0.731 * x).sin() + (0.193 * x).cos()
            })
            .collect(),
    ]
}
fn attempt(
    m: &mut Model,
    y: &[f64],
    t: f64,
    h: f64,
) -> R<(
    Option<Vec<f64>>,
    Option<f64>,
    Option<String>,
    WorkCounters,
    f64,
)> {
    let mut ws = ImexRosenbrockWorkspace::new(y.len())?;
    let mut w = WorkCounters::default();
    let st = Instant::now();
    let r = ws.attempt(
        &m.p,
        m.lin.as_mut(),
        t,
        y,
        h,
        1e-8,
        1e-6,
        &ImexRosenbrockConfig::default(),
        &mut w,
    );
    let sec = st.elapsed().as_secs_f64();
    match r {
        Ok(x) if x.is_finite() && ws.y_new().iter().all(|v| v.is_finite()) => {
            Ok((Some(ws.y_new().to_vec()), Some(x), None, w, sec))
        }
        Ok(_) => Ok((None, None, Some("nonfinite result".into()), w, sec)),
        Err(e) => Ok((None, None, Some(e.to_string()), w, sec)),
    }
}
fn reference(
    m: &mut Model,
    y: &[f64],
    t: f64,
    h: f64,
    denom: usize,
    epoch: u64,
) -> R<(Vec<f64>, f64, String)> {
    if m.exact_pr {
        return Ok((
            vec![1. + (t + h).sin() + (-1000. * h).exp() * (y[0] - 1. - t.sin())],
            0.,
            "analytic_PR".into(),
        ));
    }
    if epoch == 0 && denom == 10 && (m.name == "IMEX-5" || m.name == "IMEX-6") {
        let j: Value = serde_json::from_str(REF)?;
        let x = &j["cases"][&m.name];
        let ini: Vec<f64> = serde_json::from_value(x["reference"][0].clone())?;
        if ini.len() != y.len() || endpoint(&ini, y) > 2e-15 {
            return Err("H0 initial identity mismatch".into());
        }
        return Ok((
            serde_json::from_value(x["reference"][1].clone())?,
            x["proxy"].as_f64().ok_or("no proxy")?,
            "H0_Radau_BDF".into(),
        ));
    }
    let mut states = Vec::new();
    let n = y.len();
    let mut ws = peers::ArkPeerWorkspace::<8>::new(n)?;
    for ns in [8, 16, 32] {
        let mut out = vec![0.; n];
        let r = ws.integrate_fixed_steps_into(
            &peers::ARK5_4_8L2SA_TABLEAU,
            &m.p,
            m.lin.as_mut(),
            (t, t + h),
            y,
            ns,
            &[t + h],
            &mut out,
        )?;
        if !r.success || !out.iter().all(|x| x.is_finite()) {
            return Err(format!("peer refinement failed: {}", r.message).into());
        }
        states.push(out)
    }
    let r = states.pop().unwrap();
    let d = endpoint(&states[0], &r).max(endpoint(&states[1], &r));
    if !d.is_finite() {
        return Err("nonfinite reference proxy".into());
    }
    Ok((r, d, "ARK548_refined_8_16_32".into()))
}
fn timed(m: &mut Model, d: Decl, s: &Snapshot<'_>, dirs: &[Vec<f64>]) -> R<Value> {
    let mut f = |n: usize, count: usize| -> R<f64> {
        let t = Instant::now();
        for _ in 0..count {
            black_box(scan(m, d, s, &dirs[..n])?);
        }
        Ok(t.elapsed().as_secs_f64() / count as f64)
    };
    f(1, 2)?;
    f(3, 2)?;
    let mut samples = Vec::new();
    for i in 0..7 {
        let (a, b) = if i % 2 == 0 {
            (f(1, 20)?, f(3, 20)?)
        } else {
            let b = f(3, 20)?;
            (f(1, 20)?, b)
        };
        samples.push([a, b]);
    }
    Ok(json!(samples))
}
fn run(mut m: Model) -> R<Value> {
    let n = m.y0.len();
    let y0 = m.y0.clone();
    let mut states = vec![(0u64, 0.0, y0.clone())];
    let mut setup = Vec::new();
    let mut h0 = m.tf / 1024.;
    for _ in 0..7 {
        let (y, e, err, w, sec) = attempt(&mut m, &y0, 0., h0)?;
        setup.push(json!({"h":h0,"wrms":e,"error":err,"work":w,"seconds":sec}));
        if let (Some(y), Some(e)) = (y, e) {
            if e <= 1. {
                states.push((1, h0, y));
                break;
            }
        }
        h0 *= 0.5;
    }
    let mut snapshots = Vec::new();
    for (epoch, t, y) in states {
        let dirs = directions(&y);
        let d = Decl {
            owner: 1,
            epoch,
            n,
            fixed_linear: m.lin.is_time_independent(),
            jvp: m.p.nonlinear_jvp.is_some(),
        };
        let s = Snapshot {
            owner: 1,
            epoch,
            t,
            y: &y,
            h: m.tf / 128.,
        };
        let (report, w) = scan(&mut m, d, &s, &dirs)?;
        let checks = audit(&mut m, &s, &dirs, &report)?;
        let timing = timed(&mut m, d, &s, &dirs)?;
        let metrics=report.directions.iter().map(|r|json!({"c_at_probe_h":r.c,"c_over_h2":norm(&r.comm),"stiffness_over_h":r.stiffness/s.h,"f_ray_over_h":r.f_ray/s.h,"g_ray_over_h":r.g_ray/s.h,"commutator_action_scale":r.denom})).collect::<Vec<_>>();
        let mut trials = Vec::new();
        for denom in [128, 32, 10, 4] {
            let h = m.tf / denom as f64;
            let (hi, wrms, fail, work, sec) = attempt(&mut m, &y, t, h)?;
            let mut row = json!({"denom":denom,"h":h,"wrms":wrms,"failure":fail,"trial_work":work,"trial_seconds":sec,"trial_success":hi.is_some()});
            if let Some(v) = hi {
                match reference(&mut m, &y, t, h, denom, epoch) {
                    Ok((r, proxy, kind)) => {
                        let e = endpoint(&v, &r);
                        if e.is_finite() {
                            row["error"] = json!(e);
                            row["proxy"] = json!(proxy);
                            row["reference"] = json!(kind)
                        } else {
                            row["reference_error"] = json!("nonfinite endpoint metric")
                        }
                    }
                    Err(e) => row["reference_error"] = json!(e.to_string()),
                }
            }
            trials.push(row);
        }
        snapshots.push(json!({"epoch":epoch,"t":t,"norm_y":norm(&y),"balance":report.balance,"forcing_over_h":report.forcing/s.h,"directions":metrics,"three_direction_work":w,"one_direction_work":{"rhs_calls":1,"jvp_calls":2,"linear_matvecs":3},"audit":checks,"probe_timing_pairs_seconds":timing,"trials":trials}));
    }
    Ok(
        json!({"case":m.name,"n":n,"tf":m.tf,"setup_trials":setup,"snapshots":snapshots,"status":"success"}),
    )
}

// Independent algebraic stencil for the quadratic Burgers source. This
// audits the original analytic-JVP probe, not a replacement trial solver.
fn stencil_recheck(mut m: Model) -> R<Value> {
    if m.name != "IMEX-5" {
        return Err("only IMEX-5 stencil recheck".into());
    }
    let n = m.y0.len();
    let y0 = m.y0.clone();
    let mut states = vec![(0u64, 0.0, y0.clone())];
    let mut h0 = m.tf / 1024.;
    for _ in 0..7 {
        let (y, e, _, _, _) = attempt(&mut m, &y0, 0., h0)?;
        if let (Some(y), Some(e)) = (y, e) {
            if e <= 1. {
                states.push((1, h0, y));
                break;
            }
        }
        h0 *= 0.5;
    }
    let dx = 1. / n as f64;
    let l = |v: &[f64]| -> Vec<f64> {
        (0..n)
            .map(|i| 0.05 / (dx * dx) * ((v[(i + 1) % n] - v[i]) + (v[(i + n - 1) % n] - v[i])))
            .collect()
    };
    let mut out = Vec::new();
    for (epoch, t, y) in states {
        let s = Snapshot {
            owner: 1,
            epoch,
            t,
            y: &y,
            h: m.tf / 128.,
        };
        let d = Decl {
            owner: 1,
            epoch,
            n,
            fixed_linear: true,
            jvp: true,
        };
        let dirs = directions(&y);
        let (report, w) = scan(&mut m, d, &s, &dirs)?;
        let a = |v: &[f64]| -> Vec<f64> {
            // F = -D_c(y^2)/2 + y(1-y), so A v = -D_c(y*v)+(1-2y)*v.
            let prod: Vec<_> = y.iter().zip(v).map(|(x, z)| x * z).collect();
            (0..n)
                .map(|i| {
                    (prod[(i + n - 1) % n] - prod[(i + 1) % n]) / (2. * dx)
                        + (1. - 2. * y[i]) * v[i]
                })
                .collect()
        };
        let mut values = Vec::new();
        for (v, r) in dirs.iter().zip(&report.directions) {
            let u = normalized(v)?;
            let ab = a(&l(&u));
            let ba = l(&a(&u));
            let cc = ab.iter().zip(&ba).map(|(x, z)| x - z).collect::<Vec<_>>();
            let err = diff(&cc, &r.comm) / (1. + norm(&ab) + norm(&ba) + r.denom);
            assert!(err.is_finite());
            values.push(json!({"actual_norm":norm(&r.comm),"stencil_norm":norm(&cc),"scaled_difference":err,"pass":err<=1e-6}));
        }
        out.push(json!({"epoch":epoch,"t":t,"norm_y":norm(&y),"balance":report.balance,"forcing_over_h":report.forcing/s.h,"directions":values,"probe_work":w,"stencil_actions":12}));
    }
    Ok(json!({"case":m.name,"snapshots":out,"status":"success"}))
}
fn main() -> R<()> {
    let name = std::env::args().nth(1).ok_or("usage: rdi_p1 CASE")?;
    let m = if name.starts_with("P1-") {
        manufactured(&name)?
    } else {
        history(
            cases::build_all_cases()
                .into_iter()
                .find(|c| c.id == name)
                .ok_or("unknown case")?,
        )?
    };
    let row = if std::env::args().nth(2).as_deref() == Some("--audit-stencil") {
        stencil_recheck(m)?
    } else {
        run(m)?
    };
    println!("{}", serde_json::to_string(&row)?);
    Ok(())
}
