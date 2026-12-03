//! Fixed-size autonomous research interpreter. All stored stages are state increments.
use rodas5p_core::frg_imex_algebra::ARK4_3_6L2SA_TABLEAU;
use rodas5p_core::{DenseMatrix, rodas5p_coefficients};
use rodas5p_integrators::{
    DOPRI5_A, DOPRI5_B, DOPRI5_B_EMBEDDED, DOPRI5_C, DOPRI5_DENSE_P, sequential_gamma,
};
use serde::Serialize;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub type V = [f64; 2];
pub type M = [V; 2];
pub const CAP: usize = 8;
pub const ZERO: V = [0.0; 2];

#[derive(Clone, Copy, Serialize, Debug, PartialEq)]
pub enum StageKind {
    Explicit,
    Rosenbrock,
    AdditiveLinear,
}

#[derive(Clone, Serialize)]
pub struct Graph {
    pub method: &'static str,
    pub kind: StageKind,
    pub c: Vec<f64>,
    /// Explicit/ROS argument weights, or explicit partition weights for additive RK.
    pub a: Vec<Vec<f64>>,
    /// Additive implicit argument weights, or Rosenbrock Jacobian weights.
    pub implicit: Vec<Vec<f64>>,
    pub b: Vec<f64>,
    pub b_hat: Vec<f64>,
    pub error_weights: Vec<f64>,
    /// Stage-major columns multiplying theta to powers 1,2,... .
    pub dense: Vec<Vec<f64>>,
}

pub fn rows(matrix: &DenseMatrix) -> Vec<Vec<f64>> {
    (0..matrix.nrows())
        .map(|i| matrix.row(i).to_vec())
        .collect()
}

pub fn graphs() -> Result<Vec<Graph>> {
    let ar = &ARK4_3_6L2SA_TABLEAU;
    let rc = rodas5p_coefficients()?;
    let n = rc.stages();
    let difference =
        |hi: &[f64], lo: &[f64]| hi.iter().zip(lo).map(|(x, y)| x - y).collect::<Vec<_>>();
    let explicit = Graph {
        method: "DOPRI5",
        kind: StageKind::Explicit,
        c: DOPRI5_C.to_vec(),
        a: DOPRI5_A.iter().map(|r| r.to_vec()).collect(),
        implicit: vec![vec![0.; 7]; 7],
        b: DOPRI5_B.to_vec(),
        b_hat: DOPRI5_B_EMBEDDED.to_vec(),
        // The native ERROR_WEIGHTS are crate-private and round these rational
        // differences once. Subtracting the public b,b_hat after rounding
        // changes four of the seven coefficients. The control step checks
        // the directly accumulated defect on every fixture.
        error_weights: vec![
            71. / 57600.,
            0.,
            -71. / 16695.,
            71. / 1920.,
            -17253. / 339200.,
            22. / 525.,
            -1. / 40.,
        ],
        dense: DOPRI5_DENSE_P.iter().map(|r| r.to_vec()).collect(),
    };
    // The native K target uses precisely the strictly lower alpha and lower
    // Gamma with the stored common diagonal. raw_stage_allowance bounds the
    // finite-coefficient differences to its raw-U control.
    let mut alpha = rows(&rc.alpha);
    for (i, row) in alpha.iter_mut().enumerate() {
        row[i..].fill(0.0);
    }
    let ros = Graph {
        method: "RODAS5P",
        kind: StageKind::Rosenbrock,
        c: rc.c.clone(),
        a: alpha,
        implicit: sequential_gamma(rc),
        b: rc.b.clone(),
        b_hat: difference(&rc.b, &rc.btilde),
        error_weights: rc.btilde.clone(),
        dense: (0..n)
            .map(|i| {
                let d = |r| rc.dense_d[(r, i)];
                vec![rc.b[i] + d(0), d(1) - d(0), d(2) - d(1), -d(2)]
            })
            .collect(),
    };
    let ark = Graph {
        method: "ARK43",
        kind: StageKind::AdditiveLinear,
        c: ar.c.to_vec(),
        a: ar.a_exp.iter().map(|r| r.to_vec()).collect(),
        implicit: ar.a_imp.iter().map(|r| r.to_vec()).collect(),
        b: ar.b.to_vec(),
        b_hat: ar.b_hat.to_vec(),
        error_weights: difference(&ar.b, &ar.b_hat),
        dense: (0..6)
            .map(|i| vec![ar.dense_d1[i], ar.dense_d2[i], ar.dense_d3[i]])
            .collect(),
    };
    let graphs = vec![explicit, ros, ark];
    for graph in &graphs {
        graph.validate()?;
    }
    Ok(graphs)
}

impl Graph {
    pub fn validate(&self) -> Result<()> {
        let n = self.c.len();
        if n == 0
            || n > CAP
            || [
                self.a.len(),
                self.implicit.len(),
                self.dense.len(),
                self.b.len(),
                self.b_hat.len(),
                self.error_weights.len(),
            ]
            .iter()
            .any(|&k| k != n)
        {
            return Err("invalid graph dimensions".into());
        }
        if self
            .c
            .iter()
            .chain(&self.b)
            .chain(&self.b_hat)
            .chain(&self.error_weights)
            .any(|x| !x.is_finite())
        {
            return Err("nonfinite output weights or abscissae".into());
        }
        let degree = self.dense[0].len();
        for i in 0..n {
            let (a, g) = (&self.a[i], &self.implicit[i]);
            if a.len() != n || g.len() != n || degree == 0 || self.dense[i].len() != degree {
                return Err("invalid coefficient row dimensions".into());
            }
            if a.iter()
                .chain(g)
                .chain(&self.dense[i])
                .any(|x| !x.is_finite())
            {
                return Err("nonfinite stage coefficients".into());
            }
            if a[i..].iter().any(|&x| x != 0.) || g[i + 1..].iter().any(|&x| x != 0.) {
                return Err("forward or cyclic stage dependency".into());
            }
            if self.kind == StageKind::Explicit && g.iter().any(|&x| x != 0.) {
                return Err("explicit stage has a Jacobian/implicit edge".into());
            }
        }
        Ok(())
    }

    pub fn depths(&self) -> (usize, usize, usize) {
        let n = self.c.len();
        let mut logical = [0; CAP];
        let mut solves = [0; CAP];
        let mut count = 0;
        for i in 0..n {
            for j in 0..i {
                if self.a[i][j] != 0. || self.implicit[i][j] != 0. {
                    logical[i] = logical[i].max(logical[j]);
                    solves[i] = solves[i].max(solves[j]);
                }
            }
            logical[i] += 1;
            if self.implicit[i][i] != 0. {
                solves[i] += 1;
                count += 1;
            }
        }
        (
            *logical.iter().max().unwrap(),
            *solves.iter().max().unwrap(),
            count,
        )
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Problem {
    pub fixture: &'static str,
    pub f: M,
    pub g: M,
    pub nonlinear: bool,
    pub autonomous: bool,
    pub identity_mass: bool,
}
pub fn fixtures() -> Vec<Problem> {
    let base = Problem {
        fixture: "noncommuting",
        f: [[-2., 1.], [0., -3.]],
        g: [[0., -1.], [2., 0.]],
        nonlinear: false,
        autonomous: true,
        identity_mass: true,
    };
    vec![
        base,
        Problem {
            fixture: "zero_f",
            f: [ZERO; 2],
            ..base
        },
        Problem {
            fixture: "zero_g",
            g: [ZERO; 2],
            ..base
        },
        Problem {
            fixture: "scalar",
            f: [[-2., 0.], [0., -2.]],
            g: [[-3., 0.], [0., -3.]],
            ..base
        },
        Problem {
            fixture: "nonlinear",
            nonlinear: true,
            ..base
        },
    ]
}
fn mv(m: M, v: V) -> V {
    [
        m[0][0] * v[0] + m[0][1] * v[1],
        m[1][0] * v[0] + m[1][1] * v[1],
    ]
}
fn plus(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn times(k: f64, a: V) -> V {
    [k * a[0], k * a[1]]
}

impl Problem {
    fn explicit(self, y: V) -> V {
        let lin = mv(self.f, y);
        if self.nonlinear {
            plus(lin, [y[0] * y[1] / 8., -y[0] * y[0] / 16.])
        } else {
            lin
        }
    }
    fn jacobian(self, y: V) -> M {
        let mut j = [plus(self.f[0], self.g[0]), plus(self.f[1], self.g[1])];
        if self.nonlinear {
            j[0][0] += y[1] / 8.;
            j[0][1] += y[0] / 8.;
            j[1][0] -= y[0] / 8.;
        }
        j
    }
}

fn solve_shift(m: M, shift: f64, rhs: V) -> Result<(V, f64)> {
    let (a, b, c, d) = (
        1. - shift * m[0][0],
        -shift * m[0][1],
        -shift * m[1][0],
        1. - shift * m[1][1],
    );
    // Scaled 2x2 solve on the certified-size fixtures; refuse singular and
    // numerically unresolved shifts, including overflowed inputs.
    let norm = a.abs().max(b.abs()).max(c.abs()).max(d.abs());
    if !norm.is_finite() || norm == 0. {
        return Err("singular shifted system".into());
    }
    let (a, b, c, d) = (a / norm, b / norm, c / norm, d / norm);
    let det = a * d - b * c;
    if !det.is_finite() || det.abs() <= 16. * f64::EPSILON {
        return Err("singular or unresolved shifted system".into());
    }
    let r = times(1. / norm, rhs);
    let x = [(d * r[0] - b * r[1]) / det, (a * r[1] - c * r[0]) / det];
    let left = plus(x, times(-shift, mv(m, x)));
    let res = plus(rhs, times(-1., left));
    if x.iter().chain(&res).any(|v| !v.is_finite()) {
        return Err("nonfinite shifted solution or true residual".into());
    }
    Ok((x, res[0].abs().max(res[1].abs())))
}

pub struct Trace {
    pub states: [V; CAP],
    pub k: [V; CAP],
    pub e: [V; CAP],
    pub i: [V; CAP],
    pub u: [V; CAP],
    pub main: V,
    pub embedded: V,
    pub error: V,
    pub dense: V,
    pub max_residual: f64,
}

/// Called only with a prevalidated graph. No heap allocations on this path.
pub fn evaluate(graph: &Graph, p: Problem, y: V, h: f64, theta: f64) -> Result<Trace> {
    if !p.autonomous {
        return Err("nonautonomous callback requires time augmentation".into());
    }
    if !p.identity_mass {
        return Err("unsupported mass matrix".into());
    }
    if !h.is_finite() || h <= 0. || !(0.0..=1.).contains(&theta) {
        return Err("unsupported step or interpolation time".into());
    }
    let mut t = Trace {
        states: [ZERO; CAP],
        k: [ZERO; CAP],
        e: [ZERO; CAP],
        i: [ZERO; CAP],
        u: [ZERO; CAP],
        main: y,
        embedded: y,
        error: ZERO,
        dense: y,
        max_residual: 0.,
    };
    let j = if graph.kind == StageKind::Rosenbrock {
        p.jacobian(y)
    } else {
        [ZERO; 2]
    };
    for s in 0..graph.c.len() {
        let mut state = y;
        let mut mix = ZERO;
        for r in 0..s {
            match graph.kind {
                StageKind::AdditiveLinear => {
                    state = plus(state, times(graph.a[s][r], t.e[r]));
                    state = plus(state, times(graph.implicit[s][r], t.i[r]));
                }
                _ => {
                    state = plus(state, times(graph.a[s][r], t.k[r]));
                    mix = plus(mix, times(graph.implicit[s][r], t.k[r]));
                }
            }
        }
        let diag = graph.implicit[s][s];
        let shift = h * diag;
        match graph.kind {
            StageKind::AdditiveLinear => {
                if diag != 0. {
                    let (ys, res) = solve_shift(p.g, shift, state)?;
                    state = ys;
                    t.max_residual = t.max_residual.max(res);
                }
                t.e[s] = times(h, p.explicit(state));
                t.i[s] = times(h, mv(p.g, state));
                t.k[s] = plus(t.e[s], t.i[s]);
            }
            StageKind::Explicit => t.k[s] = times(h, plus(p.explicit(state), mv(p.g, state))),
            StageKind::Rosenbrock => {
                let rhs = times(h, plus(plus(p.explicit(state), mv(p.g, state)), mv(j, mix)));
                let (ks, res) = solve_shift(j, shift, rhs)?;
                t.k[s] = ks;
                t.u[s] = plus(mix, times(diag, ks));
                t.max_residual = t.max_residual.max(res);
            }
        }
        t.states[s] = state;
        t.main = plus(t.main, times(graph.b[s], t.k[s]));
        t.embedded = plus(t.embedded, times(graph.b_hat[s], t.k[s]));
        t.error = plus(t.error, times(graph.error_weights[s], t.k[s]));
        let w = theta
            * graph.dense[s]
                .iter()
                .rev()
                .fold(0., |acc, d| acc * theta + d);
        t.dense = plus(t.dense, times(w, t.k[s]));
    }
    if [&t.k, &t.states, &t.u, &t.e, &t.i]
        .into_iter()
        .flat_map(|stages| stages[..graph.c.len()].iter().flatten())
        .chain(&t.main)
        .chain(&t.embedded)
        .chain(&t.error)
        .chain(&t.dense)
        .any(|x| !x.is_finite())
    {
        return Err("nonfinite stage or output".into());
    }
    Ok(t)
}
