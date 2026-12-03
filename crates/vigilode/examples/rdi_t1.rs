//! T1 fixed-step research evaluator for the published two-color tableau.
use rodas5p_core::frg_imex_algebra::{ARK4_3_6L2SA_TABLEAU, verify_partitioned_imex_order4};
use rodas5p_core::{DenseMatrix, LuFactorization, LuSolveWorkspace, rodas5p_coefficients};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type V = [f64; 2];
type M = [V; 2];
const CAP: usize = 32;
const ZERO: M = [[0.; 2]; 2];
const F: M = [[-2., 1.], [0., -3.]];
const G: M = [[0., -1.], [2., 0.]];
const Z0: V = [2., -1.];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
enum Color {
    F,
    G,
}

#[derive(Clone, Deserialize)]
struct Row {
    color: Color,
    a: BTreeMap<usize, String>,
    gamma: BTreeMap<usize, String>,
    b: String,
    low: String,
}

#[derive(Deserialize)]
struct Graph {
    id: String,
    color_stages: Vec<Row>,
    clock_color: Color,
}

#[derive(Deserialize)]
struct Input {
    selected: Vec<Graph>,
}

struct Stage {
    color: Color,
    a: Vec<(usize, f64)>,
    gamma: Vec<(usize, f64)>,
    b: f64,
    low: f64,
    time: f64,
    factor: Option<usize>,
}

struct Tableau {
    id: String,
    stages: Vec<Stage>,
    shifts: Vec<f64>,
}

fn number(value: &str) -> Result<f64> {
    let n = if let Some((p, q)) = value.split_once('/') {
        p.parse::<f64>()? / q.parse::<f64>()?
    } else {
        value.parse::<f64>()?
    };
    if !n.is_finite() {
        return Err("nonfinite tableau entry".into());
    }
    Ok(n)
}

fn compile(graph: Graph) -> Result<Tableau> {
    if graph.color_stages.is_empty()
        || graph.color_stages.len() > CAP
        || graph.clock_color != Color::F
    {
        return Err("invalid stage count or clock".into());
    }
    let mut stages = Vec::new();
    let mut shifts = Vec::new();
    for (i, row) in graph.color_stages.iter().enumerate() {
        if row.a.keys().any(|&j| j >= i)
            || row.gamma.keys().any(|&j| j > i)
            || (row.color == Color::F && !row.gamma.is_empty())
        {
            return Err("invalid causal edge or explicit shift".into());
        }
        let mut a = Vec::new();
        let mut time = 0.;
        for (&j, v) in &row.a {
            let w = number(v)?;
            a.push((j, w));
            if graph.color_stages[j].color == Color::F {
                time += w;
            }
        }
        let mut gamma = Vec::new();
        let mut factor = None;
        for (&j, v) in &row.gamma {
            let w = number(v)?;
            if j < i {
                gamma.push((j, w));
            } else if w > 0. {
                let key = shifts.iter().position(|&x| x == w);
                factor = Some(key.unwrap_or_else(|| {
                    shifts.push(w);
                    shifts.len() - 1
                }));
            } else {
                return Err("diagonal shift must be positive".into());
            }
        }
        if !time.is_finite() {
            return Err("invalid stage time".into());
        }
        stages.push(Stage {
            color: row.color,
            a,
            gamma,
            b: number(&row.b)?,
            low: number(&row.low)?,
            time,
            factor,
        });
    }
    Ok(Tableau {
        id: graph.id,
        stages,
        shifts,
    })
}

fn graph(input: &str) -> Result<Graph> {
    let mut data: Input = serde_json::from_str(input)?;
    if data.selected.len() != 1 {
        return Err("expected one candidate".into());
    }
    Ok(data.selected.remove(0))
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn scale(c: f64, a: V) -> V {
    [c * a[0], c * a[1]]
}
fn apply(a: M, b: V) -> V {
    [
        a[0][0] * b[0] + a[0][1] * b[1],
        a[1][0] * b[0] + a[1][1] * b[1],
    ]
}
fn norm(a: V) -> f64 {
    a[0].abs().max(a[1].abs())
}

struct Step {
    hi: V,
    lo: V,
    defect: V,
    increments: [V; CAP],
    residual: f64,
}

impl Tableau {
    fn step(
        &self,
        y: V,
        t: f64,
        h: f64,
        w: M,
        fields: impl Fn(Color, f64, V) -> V,
        scratch: &mut LuSolveWorkspace,
    ) -> Result<Step> {
        if !t.is_finite()
            || !h.is_finite()
            || h <= 0.
            || !w.iter().flatten().chain(&y).all(|x| x.is_finite())
        {
            return Err("invalid step input".into());
        }
        let mut factors = Vec::with_capacity(self.shifts.len());
        for &shift in &self.shifts {
            let k = h * shift;
            let m = [
                [1. - k * w[0][0], -k * w[0][1]],
                [-k * w[1][0], 1. - k * w[1][1]],
            ];
            let magnitude = norm(m[0]).max(norm(m[1]));
            if magnitude <= 0. || !m.iter().flatten().all(|x| x.is_finite()) {
                return Err("nonfinite or zero shift matrix".into());
            }
            let a = scale(magnitude.recip(), m[0]);
            let b = scale(magnitude.recip(), m[1]);
            if (a[0] * b[1] - a[1] * b[0]).abs() <= 16. * f64::EPSILON {
                return Err("singular or unresolved shift".into());
            }
            factors.push(LuFactorization::new(&DenseMatrix::from_vec_rows(
                m.map(|x| x.to_vec()).to_vec(),
            )?)?);
        }
        let mut result = Step {
            hi: y,
            lo: y,
            defect: [0.; 2],
            increments: [[0.; 2]; CAP],
            residual: 0.,
        };
        for (i, stage) in self.stages.iter().enumerate() {
            let mut state = y;
            for &(j, a) in &stage.a {
                state = add(state, scale(a, result.increments[j]));
            }
            let time = t + h * stage.time;
            if !time.is_finite() || !state.iter().all(|x| x.is_finite()) {
                return Err("nonfinite evaluation point".into());
            }
            let mut rhs = scale(h, fields(stage.color, time, state));
            if !stage.gamma.is_empty() {
                let mut mix = [0.; 2];
                for &(j, gamma) in &stage.gamma {
                    mix = add(mix, scale(gamma, result.increments[j]));
                }
                rhs = add(rhs, scale(h, apply(w, mix)));
            }
            let mut increment = rhs;
            if let Some(k) = stage.factor {
                factors[k].solve_in_place_with_workspace(&mut increment, scratch)?;
                let correction = scale(h * self.shifts[k], apply(w, increment));
                let residual_vector = add(add(rhs, scale(-1., increment)), correction);
                let residual = norm(residual_vector);
                if !residual_vector.iter().all(|x| x.is_finite())
                    || residual > 1e-11 * (1. + norm(rhs).max(norm(correction)))
                {
                    return Err("invalid shifted residual".into());
                }
                result.residual = result.residual.max(residual);
            }
            if !increment.iter().all(|x| x.is_finite()) {
                return Err("nonfinite increment".into());
            }
            result.increments[i] = increment;
            result.hi = add(result.hi, scale(stage.b, increment));
            result.lo = add(result.lo, scale(stage.low, increment));
            result.defect = add(result.defect, scale(stage.b - stage.low, increment));
        }
        if !result
            .hi
            .iter()
            .chain(&result.lo)
            .chain(&result.defect)
            .all(|x| x.is_finite())
        {
            return Err("nonfinite output".into());
        }
        Ok(result)
    }
}

fn reference(t: f64) -> V {
    [1. + t + t * t / 4., 0.5 - t / 5. + t * t * t / 7.]
}
fn exact_total(y: V) -> V {
    [-y[0] * y[0], -2. * y[1] * y[1]]
}

#[derive(Clone, Copy)]
enum Case {
    Linear,
    Nonlinear,
    Clock,
}

impl Case {
    fn id(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Nonlinear => "nonlinear",
            Self::Clock => "clock",
        }
    }
    fn start(self) -> V {
        match self {
            Self::Linear => Z0,
            Self::Nonlinear => [0.7, 0.5],
            Self::Clock => reference(0.),
        }
    }
    fn eval(self, q: Color, t: f64, y: V) -> V {
        match self {
            Self::Linear => apply(if q == Color::F { F } else { G }, y),
            Self::Nonlinear => {
                let fy = add(apply(F, y), [y[0] * y[1] / 8., y[1] * y[1] / 4.]);
                if q == Color::F {
                    fy
                } else {
                    add(exact_total(y), scale(-1., fy))
                }
            }
            Self::Clock => {
                let d = add(y, scale(-1., reference(t)));
                if q == Color::F {
                    add(
                        [1. + t / 2., -0.2 + 3. * t * t / 7.],
                        add(apply(F, d), [d[0] * d[1] / 8., 0.]),
                    )
                } else {
                    add(apply(G, d), [d[0] * d[0] / 4., d[1] * d[1] / 3.])
                }
            }
        }
    }
    fn exact_state_j(self, t: f64, y: V) -> M {
        match self {
            Self::Linear => G,
            Self::Nonlinear => [
                [2. - 2. * y[0] - y[1] / 8., -1. - y[0] / 8.],
                [0., 3. - 4.5 * y[1]],
            ],
            Self::Clock => [
                [0.5 * (y[0] - reference(t)[0]), -1.],
                [2., (2. / 3.) * (y[1] - reference(t)[1])],
            ],
        }
    }
}

fn report(table: &Tableau) -> Result<Value> {
    let start = Instant::now();
    let mut scratch = LuSolveWorkspace::new(2);
    let mut rows = Vec::new();
    let mut trace = None;
    for case in [Case::Linear, Case::Nonlinear, Case::Clock] {
        for (mode, frozen) in [
            ("exact_state_j", None),
            ("independent_w", Some([[-1.2, 0.7], [-0.3, -0.9]])),
            ("zero_w", Some(ZERO)),
        ] {
            for n in [8u32, 16, 32, 64, 128] {
                let mut hi = case.start();
                let mut low = hi;
                let h = 1. / f64::from(n);
                let mut max_res = 0.0_f64;
                for i in 0..n {
                    let t = f64::from(i) * h;
                    let step = table.step(
                        hi,
                        t,
                        h,
                        frozen.unwrap_or_else(|| case.exact_state_j(t, hi)),
                        |q, t, y| case.eval(q, t, y),
                        &mut scratch,
                    )?;
                    if matches!(case, Case::Linear) && mode == "independent_w" && n == 8 && i == 0 {
                        trace = Some(json!({"hi":step.hi,"lo":step.lo,"defect":step.defect,
                            "increments":&step.increments[..table.stages.len()]}));
                    }
                    let low_step = table.step(
                        low,
                        t,
                        h,
                        frozen.unwrap_or_else(|| case.exact_state_j(t, low)),
                        |q, t, y| case.eval(q, t, y),
                        &mut scratch,
                    )?;
                    hi = step.hi;
                    low = low_step.lo;
                    max_res = max_res.max(step.residual).max(low_step.residual);
                }
                rows.push(
                    json!({"case":case.id(),"mode":mode,"steps":n,"hi":hi,"low":low,
                                 "max_shift_residual_linf":max_res}),
                );
            }
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    let verify = verify_partitioned_imex_order4(&ARK4_3_6L2SA_TABLEAU)?;
    Ok(
        json!({"id":table.id,"rows":rows,"trace":trace,"batch_seconds":seconds,
          "shift_factors_per_step":table.shifts.len(),"ark43_control_interval":verify.passes_order4_l_stable(1e-12),
          "rodas_control_stages":rodas5p_coefficients()?.stages(),"dopri_control_stages":rodas5p_integrators::DOPRI5_C.len()}),
    )
}

fn timing(table: &Tableau) -> Result<Value> {
    let mut scratch = LuSolveWorkspace::new(2);
    let mut run = |count| {
        let now = Instant::now();
        for _ in 0..count {
            black_box(table.step(
                black_box(Z0),
                0.,
                0.01,
                G,
                |q, t, y| Case::Linear.eval(q, t, y),
                &mut scratch,
            )?);
        }
        Ok::<f64, Box<dyn std::error::Error>>(now.elapsed().as_secs_f64() * 1e9 / f64::from(count))
    };
    run(32)?;
    let samples = (0..7).map(|_| run(1000)).collect::<Result<Vec<_>>>()?;
    Ok(json!({"warmups":32,"batch":1000,"ns_per_step":samples,
        "scope":"serialized 2D fixed step with four reseeded shifted factorizations, both output maps and residuals"}))
}

const SOURCE: &str = include_str!("../../../research/vigilode_rdi/T1/TABLEAU_CANDIDATES.json");

fn main() -> Result<()> {
    let table = compile(graph(SOURCE)?)?;
    let cli = std::env::args().nth(1);
    let out = match cli.as_deref() {
        None => report(&table)?,
        Some("--timing") => timing(&table)?,
        _ => return Err("expected no arguments or --timing".into()),
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn causal_edges_and_numbers_rejected() -> Result<()> {
        let mut g = graph(SOURCE)?;
        g.color_stages[0].a.insert(1, "1".into());
        assert!(compile(g).is_err());
        let mut g = graph(SOURCE)?;
        g.color_stages[1].gamma.insert(2, "1".into());
        assert!(compile(g).is_err());
        let mut g = graph(SOURCE)?;
        g.color_stages[0].b = "1/0".into();
        assert!(compile(g).is_err());
        Ok(())
    }
    #[test]
    fn zero_and_singular() -> Result<()> {
        let table = compile(graph(SOURCE)?)?;
        let mut scratch = LuSolveWorkspace::new(2);
        let result = table.step(Z0, 0., 1., ZERO, |_, _, _| [0.; 2], &mut scratch)?;
        assert_eq!((result.hi, result.lo, result.defect), (Z0, Z0, [0.; 2]));
        assert!(
            table
                .step(
                    Z0,
                    0.,
                    1.,
                    [[1., 0.], [0., 1.]],
                    |_, _, _| [1.; 2],
                    &mut scratch
                )
                .is_err()
        );
        Ok(())
    }
}
