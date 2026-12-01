//! Bounded research consumer of existing public backends; no production changes.
use serde_json::json;
use std::{sync::Arc, time::Instant};
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::SeparablePreconditioner;
use vigilode::{
    Atol, CallbackError, Jacobian, MfStageSolvePolicy, Options, Problem, SparseLuPath, VigilODE,
};
struct Grid {
    shape: Vec<usize>,
    n: usize,
    rows: Vec<Vec<(usize, f64)>>,
    diag: Vec<f64>,
    y0: Vec<f64>,
}
const DIFF: f64 = 0.03;
const DECAY: f64 = 0.5;
impl Grid {
    fn new(shape: Vec<usize>, contrast: usize) -> Self {
        assert!(
            shape == [32, 32] || shape == [64, 64] || shape == [16, 16, 16] || shape == [64, 16, 4]
        );
        assert!(contrast == 1 || contrast == 7);
        let n: usize = shape.iter().product();
        let d = shape.len();
        let stride = (0..d)
            .map(|a| shape[..a].iter().product::<usize>())
            .collect::<Vec<_>>();
        let coord = |i: usize, a: usize| (i / stride[a]) % shape[a];
        let coeff = |i: usize| {
            if contrast == 1 {
                1.
            } else if (0..d).filter(|&a| coord(i, a) >= shape[a] / 2).count() % 2 == 0 {
                0.25
            } else {
                1.75
            }
        };
        let mut rows = Vec::with_capacity(n);
        let mut diag = Vec::with_capacity(n);
        let mut y0 = Vec::with_capacity(n);
        for i in 0..n {
            let mut row = Vec::new();
            let mut total = DECAY;
            let mut bump = 1.;
            let mut parity = 0;
            for a in 0..d {
                let k = coord(i, a);
                let h = 1. / (shape[a] + 1) as f64;
                bump *= (std::f64::consts::PI * (k + 1) as f64 * h).sin();
                parity += k;
                let rate = DIFF / h / h;
                for side in [-1i32, 1] {
                    if (side < 0 && k == 0) || (side > 0 && k + 1 == shape[a]) {
                        total += rate * coeff(i);
                    } else {
                        let j = if side < 0 {
                            i - stride[a]
                        } else {
                            i + stride[a]
                        };
                        let f = rate * (coeff(i) + coeff(j)) / 2.;
                        total += f;
                        row.push((j, f));
                    }
                }
            }
            row.sort_by_key(|v| v.0);
            rows.push(row);
            diag.push(-total);
            y0.push(0.1 + bump + if parity % 2 == 0 { 0.03 } else { -0.03 });
        }
        Self {
            shape,
            n,
            rows,
            diag,
            y0,
        }
    }
    fn apply(&self, x: &[f64], o: &mut [f64]) {
        for i in 0..self.n {
            let mut z = self.diag[i] * x[i];
            for &(j, w) in &self.rows[i] {
                z += w * x[j];
            }
            o[i] = z;
        }
    }
    fn pattern(&self) -> SparsityPattern {
        let rows = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut x = row.iter().map(|&(j, _)| j).collect::<Vec<_>>();
                x.push(i);
                x.sort_unstable();
                x
            })
            .collect::<Vec<_>>();
        SparsityPattern::from_rows(self.n, &rows).unwrap()
    }
    fn preconditioner(&self) -> SeparablePreconditioner {
        let h = self
            .shape
            .iter()
            .map(|&m| 1. / (m + 1) as f64)
            .collect::<Vec<_>>();
        if self.shape.len() == 2 {
            SeparablePreconditioner::dirichlet_box::<2>(
                self.shape.clone().try_into().unwrap(),
                h.try_into().unwrap(),
                [DIFF; 2],
                -DECAY,
            )
            .unwrap()
        } else {
            SeparablePreconditioner::dirichlet_box::<3>(
                self.shape.clone().try_into().unwrap(),
                h.try_into().unwrap(),
                [DIFF; 3],
                -DECAY,
            )
            .unwrap()
        }
    }
}
fn main() {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    assert_eq!(a.len(), 4);
    let shape = a[0]
        .split('x')
        .map(|s| s.parse().unwrap())
        .collect::<Vec<usize>>();
    let contrast = a[1].parse().unwrap();
    let arm = a[2].as_str();
    let tol: f64 = a[3].parse().unwrap();
    let g = Arc::new(Grid::new(shape, contrast));
    let n = g.n;
    if arm == "source" {
        let dirs = vec![
            g.y0.clone(),
            vec![1.; n],
            (0..n).map(|i| ((i % 17) as f64 - 8.) / 16.).collect(),
        ];
        let mut actions = Vec::new();
        for v in &dirs {
            let mut o = vec![0.; n];
            g.apply(v, &mut o);
            actions.push(o);
        }
        println!(
            "{}",
            json!({"shape":g.shape,"contrast":contrast,"n":n,"y0":g.y0,"directions":dirs,"actions":actions,"nnz":g.pattern().nnz()})
        );
        return;
    }
    let (name, t) = if let Some(s) = arm.strip_prefix("prefix-") {
        (s, 0.01)
    } else {
        (arm, 0.2)
    };
    assert!(matches!(name, "sparse" | "p2" | "pc") && [1e-5, 1e-6, 1e-7].contains(&tol));
    let start = Instant::now();
    let r = g.clone();
    let j = g.clone();
    let p = Problem::new(n, move |_, y, o| {
        r.apply(y, o);
        Ok::<(), CallbackError>(())
    })
    .autonomous();
    let v = move |_: f64, _: &[f64], x: &[f64], o: &mut [f64]| {
        j.apply(x, o);
        Ok::<(), CallbackError>(())
    };
    let opts = Options {
        rtol: tol,
        atol: Atol::Scalar(0.001 * tol),
        h0: 1e-6,
        max_steps: 10000,
        ..Default::default()
    };
    let sol = match name {
        "sparse" => VigilODE::solve_sparse(
            &p.jacobian(Jacobian::sparse_jvp(g.pattern(), v)),
            (0., t),
            &g.y0,
            &opts,
            SparseLuPath::FlopThreshold,
        ),
        "p2" => VigilODE::solve_matrix_free(
            &p.jacobian(Jacobian::jvp(v)),
            (0., t),
            &g.y0,
            &opts,
            MfStageSolvePolicy::ColumnTestedDoubling,
        ),
        _ => VigilODE::solve_matrix_free_preconditioned(
            &p.jacobian(Jacobian::jvp(v)),
            (0., t),
            &g.y0,
            &opts,
            MfStageSolvePolicy::ColumnTestedDoubling,
            &g.preconditioner(),
        ),
    };
    let wall = start.elapsed().as_nanos();
    let result = match sol {
        Ok(s) => {
            json!({"success":s.is_success(),"end_t":s.t.last(),"endpoint":s.final_state(),"accepted":s.stats.accepted_steps,"rejected":s.stats.rejected_steps,"attempts":s.stats.attempts,"work":s.stats.counters,"driver":s.stats.driver_work})
        }
        Err(e) => json!({"success":false,"error":e.to_string()}),
    };
    println!(
        "{}",
        json!({"shape":g.shape,"n":n,"contrast":contrast,"arm":arm,"rtol":tol,"T":t,"native_wall_ns":wall,"result":result})
    );
}
