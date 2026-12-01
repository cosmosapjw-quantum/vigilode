//! A variable-coefficient transport problem on the latitude-longitude grid of
//! `DiffusionGrid::sphere` (plan VIGILODE-UC-20261201, node UC-S1): shared by the contract
//! tests and by the example `uc_sphere_routes`.
#![allow(dead_code)]

use vigilode::coloring::SparsityPattern;
use vigilode::spatial::DiffusionGrid;
use vigilode::{CallbackError, Jacobian, Problem};

/// A smooth positive field without symmetry.
pub fn field(grid: &DiffusionGrid, width: usize) -> Vec<f64> {
    let rows = grid.dimension() / width;
    (0..grid.dimension())
        .map(|i| {
            let theta = std::f64::consts::PI * ((i / width) as f64 + 0.5) / rows as f64;
            let phi = std::f64::consts::TAU * (i % width) as f64 / width as f64;
            1.0 + 0.4 * theta.cos() + 0.3 * theta.sin() * (phi + 0.3).cos()
                - 0.1 * (2.0 * phi).sin() * theta.sin().powi(2)
        })
        .collect()
}

/// Conservative diffusion with a diffusivity that varies over the cells, a zonal wind
/// (first-order upwind) and a logistic reaction, on the faces of `grid`.
#[derive(Clone)]
pub struct Variable {
    nt: usize,
    np: usize,
    area: Vec<f64>,
    /// Face conductances times the diffusivity: south face and east face of every cell.
    south: Vec<f64>,
    east: Vec<f64>,
    /// Eastward volume flux through the east face of every cell (one sign per ring).
    wind: Vec<f64>,
    rho: f64,
}

impl Variable {
    pub fn new(grid: &DiffusionGrid, nt: usize, np: usize, wind: f64, rho: f64) -> Self {
        let n = nt * np;
        let (dt, dp) = (
            std::f64::consts::PI / nt as f64,
            std::f64::consts::TAU / np as f64,
        );
        let a: Vec<f64> = (0..n)
            .map(|i| {
                let theta = (i / np) as f64 * dt + 0.5 * dt;
                let phi = (i % np) as f64 * dp;
                1.0 + 0.8 * (2.0 * phi + 1.0).sin() * theta.sin() + 0.15 * (3.0 * theta).cos()
            })
            .collect();
        let face = |i: usize, j: usize| 0.5 * (a[i] + a[j]);
        Self {
            nt,
            np,
            area: (0..n)
                .map(|i| grid.cell_measure(i).expect("a cell"))
                .collect(),
            south: (0..n)
                .map(|i| {
                    let r = i / np;
                    if r + 1 == nt {
                        0.0
                    } else {
                        face(i, i + np) * (((r + 1) as f64 * dt).sin() * dp / dt)
                    }
                })
                .collect(),
            east: (0..n)
                .map(|i| {
                    let r = i / np;
                    let next = r * np + (i % np + 1) % np;
                    face(i, next) * dt / (((r as f64 + 0.5) * dt).sin() * dp)
                })
                .collect(),
            wind: (0..n)
                .map(|i| wind * ((i / np) as f64 + 0.5 - 0.5 * nt as f64) / nt as f64 * dt)
                .collect(),
            rho,
        }
    }

    /// The transport part (linear): `out = A v`.
    fn transport(&self, v: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        for i in 0..v.len() {
            let (r, x) = (i / self.np, i % self.np);
            let next = r * self.np + (x + 1) % self.np;
            let mut across = |from: usize, to: usize, flux: f64| {
                out[from] -= flux / self.area[from];
                out[to] += flux / self.area[to];
            };
            let upwind = if self.wind[i] > 0.0 { v[i] } else { v[next] };
            across(
                i,
                next,
                self.east[i] * (v[i] - v[next]) + self.wind[i] * upwind,
            );
            if r + 1 < self.nt {
                across(i, i + self.np, self.south[i] * (v[i] - v[i + self.np]));
            }
        }
    }

    fn rhs(&self, u: &[f64], out: &mut [f64]) {
        self.transport(u, out);
        for (o, v) in out.iter_mut().zip(u) {
            *o += self.rho * v * (1.0 - v);
        }
    }

    fn jvp(&self, u: &[f64], v: &[f64], out: &mut [f64]) {
        self.transport(v, out);
        for ((o, u), v) in out.iter_mut().zip(u).zip(v) {
            *o += self.rho * (1.0 - 2.0 * u) * v;
        }
    }

    pub fn problem(&self, pattern: Option<SparsityPattern>) -> Problem {
        let (f, j) = (self.clone(), self.clone());
        let problem = Problem::new(self.area.len(), move |_t, u, du| {
            f.rhs(u, du);
            Ok::<(), CallbackError>(())
        });
        let product = move |_t: f64, u: &[f64], v: &[f64], out: &mut [f64]| {
            j.jvp(u, v, out);
            Ok::<(), CallbackError>(())
        };
        problem
            .jacobian(match pattern {
                Some(pattern) => Jacobian::sparse_jvp(pattern, product),
                None => Jacobian::jvp(product),
            })
            .autonomous()
    }
}
