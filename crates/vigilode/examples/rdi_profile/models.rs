//! Frozen dense-repair model factory copied without mathematical changes.
#![allow(dead_code, unused_imports)]
#[path = "../imex_adversarial_bench/cases.rs"]
mod cases;
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::imex_rosenbrock::ImexShiftReuseMode;
use rodas5p_integrators::{
    AdaptiveStepConfig, Dopri5Config, FrgCompositeConfig, FrgCompositeWorkspace,
    ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear,
    MatrixFreeKrylovImexLinear, OdeProblem, OutputSchedule, SparseDirectImexLinear,
    SparseLinearPart, integrate_dopri5_observed,
};
use rodas5p_krylov::GmresConfig;
use serde_json::{Value, json};
use std::{collections::BTreeMap, f64::consts::PI, sync::Arc, time::Instant};
use vigilode::{
    Atol, CallbackError, Jacobian, Options, Problem, coloring::SparsityPattern,
    routing_a2::PreparedSparseCache,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(super) const OFF: [f64; 12] = [
    0., 0.037, 0.119, 0.207, 0.331, 0.419, 0.557, 0.683, 0.771, 0.863, 0.947, 1.,
];
fn lp_apply(l: &SparseLinearPart, x: &[f64], o: &mut [f64]) {
    o.fill(0.);
    for (j, &v) in x.iter().enumerate() {
        for k in l.col_ptr[j]..l.col_ptr[j + 1] {
            o[l.row_idx[k]] += l.values[k] * v;
        }
    }
}
fn lp_add(l: &SparseLinearPart, x: &[f64], factor: f64, o: &mut [f64]) {
    for (j, &v) in x.iter().enumerate() {
        for k in l.col_ptr[j]..l.col_ptr[j + 1] {
            o[l.row_idx[k]] += factor * l.values[k] * v;
        }
    }
}
fn from_rows(rows: &[BTreeMap<usize, f64>]) -> CoreResult<SparseLinearPart> {
    let n = rows.len();
    let mut cols = vec![BTreeMap::new(); n];
    for (i, row) in rows.iter().enumerate() {
        for (&j, &a) in row {
            cols[j].insert(i, a);
        }
    }
    let mut cp = vec![0];
    let mut ri = vec![];
    let mut va = vec![];
    for c in cols {
        for (i, a) in c {
            ri.push(i);
            va.push(a);
        }
        cp.push(ri.len());
    }
    SparseLinearPart::new(n, n, cp, ri, va)
}
struct NewData {
    k: usize,
    n: usize,
    l: SparseLinearPart,
    scale: f64,
}
impl NewData {
    fn q(i: usize) -> f64 {
        1. + 0.3 * (0.19 * i as f64).sin()
    }
    fn g(&self, t: f64, i: usize) -> f64 {
        1. + 0.2 * (self.omega() * t + 0.11 * i as f64).sin()
    }
    fn gp(&self, t: f64, i: usize) -> f64 {
        0.2 * self.omega() * (self.omega() * t + 0.11 * i as f64).cos()
    }
    fn gpp(&self, t: f64, i: usize) -> f64 {
        -0.2 * self.omega().powi(2) * (self.omega() * t + 0.11 * i as f64).sin()
    }
    fn omega(&self) -> f64 {
        if self.k == 6 { 4. } else { 3. }
    }
    fn ldiag(&self, i: usize) -> f64 {
        -(10. + 100000. * i as f64 / (self.n - 1) as f64) * self.scale
    }
    fn fac(&self, t: f64) -> f64 {
        1. + 99. * (PI * t).sin().powi(2)
    }
    fn nonlinear(&self, t: f64, y: &[f64], o: &mut [f64]) {
        for i in 0..self.n {
            o[i] = match self.k {
                1 => -0.4 * y[i] + 0.2 * (t + 0.1 * i as f64).sin() - 0.05 * y[i].powi(3),
                2 => -0.2 * y[i],
                3 => {
                    if i + 1 < self.n {
                        70. * y[i + 1]
                    } else {
                        0.
                    }
                }
                4 => {
                    let w = 15. + 2. * (i / 2) as f64;
                    if i % 2 == 0 {
                        -w * y[i + 1]
                    } else {
                        w * y[i - 1]
                    }
                }
                5 => {
                    let g = self.g(t, i);
                    let lg = self.ldiag(i) * g
                        + if i + 1 < self.n {
                            20. * self.scale * self.g(t, i + 1)
                        } else {
                            0.
                        };
                    self.gp(t, i) - lg - Self::q(i) * (y[i].powi(3) - g.powi(3))
                }
                6 => {
                    let g = self.g(t, i);
                    self.gp(t, i) + self.fac(t) * (1. + 9. * i as f64 / (self.n - 1) as f64) * g
                        - Self::q(i) * (y[i].powi(3) - g.powi(3))
                }
                7 => 2. * y[i] * (1. - y[i]),
                8 => {
                    let row = i / 36;
                    let col = i % 36;
                    let p = row * 36 + (col + 1) % 36;
                    let m = row * 36 + (col + 35) % 36;
                    -0.3 * 18. * (y[p] - y[m]) + 1.2 * y[i] * (1. - y[i])
                }
                9 => 0.8 * y[i] * (1. - y[i]),
                10 => {
                    0.1 * (t + 0.1 * i as f64).cos()
                        + if i + 1 < self.n { 0.3 * y[i + 1] } else { 0. }
                }
                _ => unreachable!(),
            };
        }
    }
    fn stiff(&self, t: f64, y: &[f64], o: &mut [f64]) {
        if self.k == 10 {
            for i in 0..self.n {
                o[i] = -40. * (1. + i as f64 / self.n as f64) * (y[i] - y[i].powi(3) / 3.);
            }
        } else {
            lp_apply(&self.l, y, o);
            if self.k == 6 {
                for x in o {
                    *x *= self.fac(t);
                }
            }
        }
    }
    fn jn(&self, _t: f64, y: &[f64], v: &[f64], o: &mut [f64]) {
        for i in 0..self.n {
            o[i] = match self.k {
                1 => (-0.4 - 0.15 * y[i].powi(2)) * v[i],
                2 => -0.2 * v[i],
                3 => {
                    if i + 1 < self.n {
                        70. * v[i + 1]
                    } else {
                        0.
                    }
                }
                4 => {
                    let w = 15. + 2. * (i / 2) as f64;
                    if i % 2 == 0 {
                        -w * v[i + 1]
                    } else {
                        w * v[i - 1]
                    }
                }
                5 | 6 => -3. * Self::q(i) * y[i].powi(2) * v[i],
                7 => 2. * (1. - 2. * y[i]) * v[i],
                8 => {
                    let row = i / 36;
                    let col = i % 36;
                    let p = row * 36 + (col + 1) % 36;
                    let m = row * 36 + (col + 35) % 36;
                    -0.3 * 18. * (v[p] - v[m]) + 1.2 * (1. - 2. * y[i]) * v[i]
                }
                9 => 0.8 * (1. - 2. * y[i]) * v[i],
                10 => {
                    if i + 1 < self.n {
                        0.3 * v[i + 1]
                    } else {
                        0.
                    }
                }
                _ => unreachable!(),
            };
        }
    }
    fn rhs(&self, t: f64, y: &[f64], o: &mut [f64]) {
        self.nonlinear(t, y, o);
        if self.k == 10 {
            for i in 0..self.n {
                o[i] += -40. * (1. + i as f64 / self.n as f64) * (y[i] - y[i].powi(3) / 3.);
            }
        } else {
            lp_add(&self.l, y, if self.k == 6 { self.fac(t) } else { 1. }, o);
        }
    }
    fn jvp(&self, t: f64, y: &[f64], v: &[f64], o: &mut [f64]) {
        self.jn(t, y, v, o);
        if self.k == 10 {
            for i in 0..self.n {
                o[i] += -40. * (1. + i as f64 / self.n as f64) * (1. - y[i].powi(2)) * v[i];
            }
        } else {
            lp_add(&self.l, v, if self.k == 6 { self.fac(t) } else { 1. }, o);
        }
    }
    fn ft(&self, t: f64, y: &[f64], o: &mut [f64]) {
        o.fill(0.);
        for i in 0..self.n {
            o[i] = match self.k {
                1 => 0.2 * (t + 0.1 * i as f64).cos(),
                5 => {
                    let gp = self.gp(t, i);
                    let lgp = self.ldiag(i) * gp
                        + if i + 1 < self.n {
                            20. * self.scale * self.gp(t, i + 1)
                        } else {
                            0.
                        };
                    self.gpp(t, i) - lgp + 3. * Self::q(i) * self.g(t, i).powi(2) * gp
                }
                6 => {
                    let a = 1. + 9. * i as f64 / (self.n - 1) as f64;
                    let fp = 198. * PI * (PI * t).sin() * (PI * t).cos();
                    self.gpp(t, i) - fp * a * (y[i] - self.g(t, i))
                        + self.fac(t) * a * self.gp(t, i)
                        + 3. * Self::q(i) * self.g(t, i).powi(2) * self.gp(t, i)
                }
                10 => -0.1 * (t + 0.1 * i as f64).sin(),
                _ => 0.,
            }
        }
    }
}
pub(super) struct Model {
    pub(super) n: usize,
    pub(super) tf: f64,
    pub(super) y: Vec<f64>,
    pub(super) lp: SparseLinearPart,
    pub(super) imex: ImexSplitProblem,
    pub(super) full: OdeProblem,
    pub(super) public: Problem,
    pub(super) rhs: cases::ImexRhsFn,
    pub(super) stiff: cases::ImexRhsFn,
    pub(super) jvp: cases::ImexJvpFn,
    pub(super) ft: cases::ImexRhsFn,
    pub(super) pat: SparsityPattern,
    pub(super) rows: Vec<Vec<usize>>,
    pub(super) hist: Option<cases::ImexBenchCase>,
    pub(super) supported: bool,
}
pub(super) fn make_model(name: &str, steps: usize) -> R<Model> {
    if name.starts_with("IMEX-") || name.starts_with("ADV-") {
        let c = cases::build_all_cases()
            .into_iter()
            .find(|c| c.id == name)
            .ok_or("unknown historical case")?;
        let guard = cases::WallCapGuard::new(105.);
        let (cp, ri, va) = c.csc_slices();
        let lp = SparseLinearPart::new(
            c.n,
            c.n,
            cp.iter().map(|x| *x as usize).collect(),
            ri.iter().map(|x| *x as usize).collect(),
            va.to_vec(),
        )?;
        let l = lp.clone();
        let stiff: cases::ImexRhsFn = Arc::new(move |_, y, o| {
            lp_apply(&l, y, o);
            Ok(())
        });
        let f = c.full_rhs_fn.clone();
        let j = c.full_jvp_fn.clone();
        let g1 = guard.clone();
        let g2 = guard.clone();
        let rhs: cases::ImexRhsFn = Arc::new(move |t, y, o| {
            g1.check_core()?;
            f(t, y, o)
        });
        let jvp: cases::ImexJvpFn = Arc::new(move |t, y, v, o| {
            g2.check_core()?;
            j(t, y, v, o)
        });
        let ft = c.full_df_dt_fn.clone().unwrap_or_else(|| {
            Arc::new(|_, _, o| {
                o.fill(0.);
                Ok(())
            })
        });
        let full = OdeProblem::new(
            name,
            c.n,
            rhs.clone(),
            None,
            None,
            Some(jvp.clone()),
            Some(ft.clone()),
            c.autonomous,
            None,
            None,
        )?;
        return Ok(Model {
            n: c.n,
            tf: c.tf,
            y: c.y0.clone(),
            lp,
            imex: c.build_imex_problem(&guard),
            public: c.build_vigilode_problem(&guard),
            full,
            rhs,
            stiff,
            jvp,
            ft,
            pat: c.pattern.clone(),
            rows: vec![],
            supported: c.n <= 8192,
            hist: Some(c),
        });
    }
    let k: usize = if name == "H05EXACT" || name == "H05HL" {
        5
    } else {
        name.trim_start_matches("RDI-")
            .trim_start_matches('H')
            .parse()?
    };
    let (n, tf) = match k {
        1 => (32, 2.),
        2 => (64, 0.5),
        3 => (64, 0.4),
        4 => (64, 1.),
        5 => (32, 0.5),
        6 => (32, 1.),
        7 => (192, 0.3),
        8 => (1008, 0.2),
        9 => (768, 0.2),
        10 => (48, 0.5),
        _ => return Err("unknown heldout case".into()),
    };
    let scale = if name == "H05HL" {
        if steps == 0 {
            return Err("H05HL requires fixed steps".into());
        };
        steps as f64 / 512.
    } else {
        1.
    };
    let mut rows = vec![BTreeMap::new(); n];
    for (i, row) in rows.iter_mut().enumerate().take(n) {
        row.insert(
            i,
            match k {
                2 => -10f64.powf(4. * i as f64 / (n - 1) as f64),
                3 => -(20. + 180. * i as f64 / (n - 1) as f64),
                4 => -(1. + 0.05 * i as f64),
                5 => -(10. + 100000. * i as f64 / (n - 1) as f64) * scale,
                6 => -(1. + 9. * i as f64 / (n - 1) as f64),
                _ => 0.,
            },
        );
        if k == 5 && i + 1 < n {
            row.insert(i + 1, 20. * scale);
        }
        if k == 7 {
            let a = 0.04 * (n * n) as f64;
            row.insert(i, -2. * a);
            row.insert((i + 1) % n, a);
            row.insert((i + n - 1) % n, a);
        }
        if k == 8 || k == 9 {
            let (nx, nz, coef) = if k == 8 {
                (28usize, 36usize, 0.025)
            } else {
                (24usize, 32usize, 0.02)
            };
            let x = i / nz;
            let z = i % nz;
            for (j, ax, az, fac) in [
                (
                    ((x + 1) % nx) * nz + z,
                    (x as f64 + 0.5) / nx as f64,
                    z as f64 / nz as f64,
                    (nx * nx) as f64,
                ),
                (
                    ((x + nx - 1) % nx) * nz + z,
                    (x as f64 - 0.5) / nx as f64,
                    z as f64 / nz as f64,
                    (nx * nx) as f64,
                ),
                (
                    x * nz + (z + 1) % nz,
                    x as f64 / nx as f64,
                    (z as f64 + 0.5) / nz as f64,
                    (nz * nz) as f64,
                ),
                (
                    x * nz + (z + nz - 1) % nz,
                    x as f64 / nx as f64,
                    (z as f64 - 0.5) / nz as f64,
                    (nz * nz) as f64,
                ),
            ] {
                let a = coef
                    * fac
                    * if k == 9 {
                        1. + 0.7 * (2. * PI * ax).sin() * (2. * PI * az).cos()
                    } else {
                        1.
                    };
                *row.entry(j).or_insert(0.) += a;
                *row.entry(i).or_insert(0.) -= a;
            }
        }
    }
    let lp = from_rows(&rows)?;
    let mut patrows: Vec<Vec<usize>> = rows.iter().map(|x| x.keys().copied().collect()).collect();
    for (i, patrow) in patrows.iter_mut().enumerate().take(n) {
        if (k == 3 || k == 10) && i + 1 < n {
            patrow.push(i + 1);
        }
        if k == 4 {
            patrow.push(if i % 2 == 0 { i + 1 } else { i - 1 });
        }
        patrow.sort_unstable();
        patrow.dedup();
    }
    let pat = SparsityPattern::from_rows(n, &patrows)?;
    let d = Arc::new(NewData {
        k,
        n,
        l: lp.clone(),
        scale,
    });
    let y: Vec<f64> = (0..n)
        .map(|i| match k {
            5 | 6 => {
                d.g(0., i)
                    + if name == "H05EXACT" || name == "H05HL" {
                        0.
                    } else {
                        0.015 * (0.23 * i as f64).cos()
                    }
            }
            7 => {
                0.6 + 0.15 * (2. * PI * i as f64 / n as f64).sin()
                    + 0.1 * (6. * PI * i as f64 / n as f64).cos()
            }
            8 => {
                0.6 + 0.15 * (2. * PI * (i / 36) as f64 / 28.).sin()
                    + 0.1 * (4. * PI * (i % 36) as f64 / 36.).cos()
            }
            9 => {
                0.6 + 0.1 * (2. * PI * (i / 32) as f64 / 24.).sin()
                    + 0.12 * (2. * PI * (i % 32) as f64 / 32.).cos()
            }
            10 => 0.2 * (0.2 * i as f64).sin(),
            _ => 1. + 0.2 * (0.17 * (i + 1) as f64).sin() + 0.1 * (0.31 * (i + 1) as f64).cos(),
        })
        .collect();
    let guard = cases::WallCapGuard::new(105.);
    let d1 = d.clone();
    let g1 = guard.clone();
    let nonlinear: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        g1.check_core()?;
        d1.nonlinear(t, y, o);
        Ok(())
    });
    let d1 = d.clone();
    let g1 = guard.clone();
    let jn: cases::ImexJvpFn = Arc::new(move |t, y, v, o| {
        g1.check_core()?;
        d1.jn(t, y, v, o);
        Ok(())
    });
    let d1 = d.clone();
    let g1 = guard.clone();
    let rhs: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        g1.check_core()?;
        d1.rhs(t, y, o);
        Ok(())
    });
    let d1 = d.clone();
    let stiff: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        d1.stiff(t, y, o);
        Ok(())
    });
    let d1 = d.clone();
    let g1 = guard.clone();
    let jvp: cases::ImexJvpFn = Arc::new(move |t, y, v, o| {
        g1.check_core()?;
        d1.jvp(t, y, v, o);
        Ok(())
    });
    let d1 = d.clone();
    let ft: cases::ImexRhsFn = Arc::new(move |t, y, o| {
        d1.ft(t, y, o);
        Ok(())
    });
    let autonomous = !matches!(k, 1 | 5 | 6 | 10);
    let imex = ImexSplitProblem::new(name, n, autonomous, nonlinear)?.with_nonlinear_jvp(jn);
    let full = OdeProblem::new(
        name,
        n,
        rhs.clone(),
        None,
        None,
        Some(jvp.clone()),
        Some(ft.clone()),
        autonomous,
        None,
        None,
    )?;
    let f = rhs.clone();
    let j = jvp.clone();
    let tt = ft.clone();
    let mut public = Problem::new(n, move |t, y, o| {
        f(t, y, o).map_err(|e| CallbackError::Fatal(e.to_string()))
    })
    .jacobian(Jacobian::sparse_jvp(pat.clone(), move |t, y, v, o| {
        j(t, y, v, o).map_err(|e| CallbackError::Fatal(e.to_string()))
    }));
    if autonomous {
        public = public.autonomous();
    } else {
        public = public.time_derivative(move |t, y, o| {
            tt(t, y, o).map_err(|e| CallbackError::Fatal(e.to_string()))
        });
    }
    Ok(Model {
        n,
        tf,
        y,
        lp,
        imex,
        full,
        public,
        rhs,
        stiff,
        jvp,
        ft,
        pat,
        rows: patrows,
        hist: None,
        supported: k != 6 && k != 10,
    })
}
pub(super) fn make_krylov(lp: &SparseLinearPart, transport: bool) -> R<MatrixFreeKrylovImexLinear> {
    let l = lp.clone();
    let k = MatrixFreeKrylovImexLinear::new(
        lp.nrows,
        true,
        Arc::new(move |_, x, o| {
            lp_apply(&l, x, o);
            Ok(())
        }),
        GmresConfig {
            restart: 40,
            max_arnoldi: 400,
            rtol: 1e-8,
            atol: 1e-12,
        },
    )?;
    Ok(if transport {
        k.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)?
    } else {
        k
    })
}
pub(super) fn baseline(m: &Model) -> R<Box<dyn ImexStiffLinear>> {
    if let Some(c) = &m.hist {
        Ok(c.build_linear())
    } else {
        Ok(Box::new(SparseDirectImexLinear::new(
            &m.lp,
            SparseLuPath::FlopThreshold,
        )?))
    }
}

pub(super) fn fixture(name: &str, steps: usize) -> R<Value> {
    let m = make_model(name, steps)?;
    let n = m.n;
    let t = 0.173 * m.tf;
    let y: Vec<f64> = (0..n)
        .map(|i| m.y[i] + 0.03 * ((i + 1) as f64).sin())
        .collect();
    let v: Vec<f64> = (0..n).map(|i| (0.37 * (i + 1) as f64).cos()).collect();
    let mut f = vec![0.; n];
    let mut g = vec![0.; n];
    let mut full = vec![0.; n];
    let mut jv = vec![0.; n];
    let mut ft = vec![0.; n];
    (m.imex.nonlinear)(t, &y, &mut f)?;
    (m.stiff)(t, &y, &mut g)?;
    (m.rhs)(t, &y, &mut full)?;
    (m.jvp)(t, &y, &v, &mut jv)?;
    (m.ft)(t, &y, &mut ft)?;
    let mut f0 = vec![0.; n];
    let mut g0 = vec![0.; n];
    (m.imex.nonlinear)(0., &m.y, &mut f0)?;
    (m.stiff)(0., &m.y, &mut g0)?;
    Ok(
        json!({"case":name,"n":n,"T":m.tf,"times":OFF.iter().map(|q|q*m.tf).collect::<Vec<_>>(),"y0":m.y,"L_csc":{"col_ptr":m.lp.col_ptr,"row_idx":m.lp.row_idx,"values":m.lp.values},"pattern_rows":m.rows,"extra_f64":m.hist.as_ref().map(|c|c.extra_f64.clone()),"sphere_grid_meta":m.hist.as_ref().and_then(|c|c.sphere_grid_meta.clone()),"supported":m.supported,"F0":f0,"G0":g0,"diagnostic":{"t":t,"y":y,"v":v,"F":f,"G":g,"full":full,"Jv":jv,"partial_t":ft}}),
    )
}
