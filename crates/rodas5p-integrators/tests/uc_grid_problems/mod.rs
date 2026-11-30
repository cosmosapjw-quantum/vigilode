//! A reaction-diffusion problem with a variable, non-separable coefficient on
//! a box grid in two or three dimensions (research run
//! `research/unified_combination_referee_20261201`, node UC-C5):
//!
//! `u_t = D div(a grad u) + rho u (1 - u)`, homogeneous Dirichlet walls,
//! conservative 5- or 7-point differences with the face coefficient
//! `(a_here + a_neighbour) / 2`. The Jacobian is the stencil matrix plus a
//! state-dependent diagonal; it is neither narrow-banded (bandwidth `m` or
//! `m^2`) nor diagonalized by a product of one-dimensional transforms.
#![allow(dead_code)]

use std::sync::Arc;

use rodas5p_core::CoreResult;
use rodas5p_integrators::OdeProblem;

/// The discrete operator: neighbours and face coefficients of every cell.
pub struct GridOperator {
    pub dim: usize,
    pub points: usize,
    pub n: usize,
    /// Neighbours in the order `-z, -y, -x, +x, +y, +z`; `usize::MAX` at a wall.
    neighbours: Vec<[usize; 6]>,
    /// `D a_face / h^2` for the six faces (zero for an absent axis).
    faces: Vec<[f64; 6]>,
    /// Sum of the face coefficients of a cell, walls included.
    total: Vec<f64>,
    pub rho: f64,
    /// The diffusion factor `D`.
    pub diffusion: f64,
    /// Arithmetic mean of the coefficient `a` over the cells.
    pub mean_coefficient: f64,
}

fn coefficient(x: f64, y: f64, z: f64) -> f64 {
    1.0 + 0.5 * (3.0 * x + 2.0 * y * y + z).sin() * (1.0 + x * y - z).cos()
}

impl GridOperator {
    /// `points` cells per axis in `dim` (2 or 3) dimensions.
    pub fn new(dim: usize, points: usize, diffusion: f64, rho: f64) -> Arc<Self> {
        assert!(dim == 2 || dim == 3, "two or three dimensions");
        let m = points;
        let mz = if dim == 3 { m } else { 1 };
        let h = 1.0 / (m as f64 + 1.0);
        let at = |i: usize, j: usize, k: usize| {
            coefficient(
                (i as f64 + 1.0) * h,
                (j as f64 + 1.0) * h,
                (k as f64 + 1.0) * h,
            )
        };
        let index = |i: usize, j: usize, k: usize| i + m * (j + m * k);
        let n = m * m * mz;
        let mut coefficient_sum = 0.0;
        let (mut neighbours, mut faces, mut total) = (
            Vec::with_capacity(n),
            Vec::with_capacity(n),
            Vec::with_capacity(n),
        );
        for k in 0..mz {
            for j in 0..m {
                for i in 0..m {
                    let here = at(i, j, k);
                    coefficient_sum += here;
                    let scale = diffusion / (h * h);
                    let mut nb = [usize::MAX; 6];
                    let mut fc = [0.0; 6];
                    let mut sum = 0.0;
                    // (slot, axis in use, inside the grid, neighbour cell)
                    let slots = [
                        (0, dim == 3, k > 0, (i, j, k.wrapping_sub(1))),
                        (1, true, j > 0, (i, j.wrapping_sub(1), k)),
                        (2, true, i > 0, (i.wrapping_sub(1), j, k)),
                        (3, true, i + 1 < m, (i + 1, j, k)),
                        (4, true, j + 1 < m, (i, j + 1, k)),
                        (5, dim == 3, k + 1 < mz, (i, j, k + 1)),
                    ];
                    for (slot, used, inside, (a, b, c)) in slots {
                        if !used {
                            continue;
                        }
                        if inside {
                            let face = scale * 0.5 * (here + at(a, b, c));
                            nb[slot] = index(a, b, c);
                            fc[slot] = face;
                            sum += face;
                        } else {
                            sum += scale * here;
                        }
                    }
                    neighbours.push(nb);
                    faces.push(fc);
                    total.push(sum);
                }
            }
        }
        Arc::new(Self {
            dim,
            points,
            n,
            neighbours,
            faces,
            total,
            rho,
            diffusion,
            mean_coefficient: coefficient_sum / n as f64,
        })
    }

    /// `out = D div(a grad u) + rho u (1 - u)`.
    pub fn rhs(&self, u: &[f64], out: &mut [f64]) {
        for (c, value) in out.iter_mut().enumerate() {
            let mut sum = -self.total[c] * u[c];
            for slot in 0..6 {
                let other = self.neighbours[c][slot];
                if other != usize::MAX {
                    sum += self.faces[c][slot] * u[other];
                }
            }
            *value = sum + self.rho * u[c] * (1.0 - u[c]);
        }
    }

    /// `out = J(u) v`.
    pub fn jvp(&self, u: &[f64], v: &[f64], out: &mut [f64]) {
        for (c, value) in out.iter_mut().enumerate() {
            let mut sum = (self.rho * (1.0 - 2.0 * u[c]) - self.total[c]) * v[c];
            for slot in 0..6 {
                let other = self.neighbours[c][slot];
                if other != usize::MAX {
                    sum += self.faces[c][slot] * v[other];
                }
            }
            *value = sum;
        }
    }

    /// The columns of every row of the Jacobian, increasing.
    pub fn pattern_rows(&self) -> Vec<Vec<usize>> {
        (0..self.n)
            .map(|c| {
                let nb = &self.neighbours[c];
                let mut row: Vec<usize> = nb[..3]
                    .iter()
                    .copied()
                    .filter(|&o| o != usize::MAX)
                    .collect();
                row.push(c);
                row.extend(nb[3..].iter().copied().filter(|&o| o != usize::MAX));
                row
            })
            .collect()
    }

    /// Half bandwidth of the Jacobian in the natural ordering.
    pub fn half_bandwidth(&self) -> usize {
        self.points.pow(self.dim as u32 - 1)
    }

    /// The Jacobian in band storage: row `i` holds columns
    /// `i - b ..= i + b` at `band[i * (2 b + 1) + (j + b - i)]`.
    pub fn band_fill(&self, u: &[f64], band: &mut [f64]) {
        let b = self.half_bandwidth();
        let width = 2 * b + 1;
        band.fill(0.0);
        for c in 0..self.n {
            band[c * width + b] = self.rho * (1.0 - 2.0 * u[c]) - self.total[c];
            for slot in 0..6 {
                let other = self.neighbours[c][slot];
                if other != usize::MAX {
                    band[c * width + (other + b - c)] = self.faces[c][slot];
                }
            }
        }
    }

    /// A smooth initial state between 0.1 and 1.1.
    pub fn initial_state(&self) -> Vec<f64> {
        let m = self.points;
        let h = 1.0 / (m as f64 + 1.0);
        (0..self.n)
            .map(|c| {
                let (i, j, k) = (c % m, (c / m) % m, c / (m * m));
                let mut bump = (std::f64::consts::PI * (i as f64 + 1.0) * h).sin()
                    * (std::f64::consts::PI * (j as f64 + 1.0) * h).sin();
                if self.dim == 3 {
                    bump *= (std::f64::consts::PI * (k as f64 + 1.0) * h).sin();
                }
                0.1 + bump
            })
            .collect()
    }
}

/// The driver-level problem: right-hand side and JVP, no explicit Jacobian.
pub fn ode_problem(grid: &Arc<GridOperator>) -> CoreResult<OdeProblem> {
    let (rhs_grid, jvp_grid) = (Arc::clone(grid), Arc::clone(grid));
    OdeProblem::new(
        format!("uc-grid-{}d-{}", grid.dim, grid.points),
        grid.n,
        Arc::new(move |_t: f64, u: &[f64], out: &mut [f64]| {
            rhs_grid.rhs(u, out);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, u: &[f64], v: &[f64], out: &mut [f64]| {
                jvp_grid.jvp(u, v, out);
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
}
