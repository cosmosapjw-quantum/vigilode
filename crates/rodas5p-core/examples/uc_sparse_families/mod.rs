//! Problems with declared sparsity patterns that are not box grids, for the
//! comparison of the numeric paths of the sparse LU (plan VIGILODE-UC-20261201,
//! node UC-P1, owner decision OD-7). Every problem is `y' = L y + r(y)` with a
//! stored sparse `L` and a reaction inside the same pattern; autonomous.
//!
//!   sphere    diffusion with a variable, non-separable coefficient and a
//!             logistic reaction on a latitude-longitude grid (`size` rows of
//!             latitude, `2 size` columns of longitude, periodic in longitude,
//!             no flux through the poles)
//!   band      the one-dimensional Brusselator, `size` cells of two species,
//!             band (2, 2)
//!   hires     `size` independent copies of HIRES (8 unknowns each)
//!   orego     `size` independent copies of the Oregonator (3 unknowns each)
//!   random    `size` unknowns, four off-diagonal entries per row at random
//!             columns (fixed generator), rates from 1 to 1e4, cubic damping
#![allow(dead_code)]

use std::f64::consts::PI;

#[derive(Clone, Copy)]
enum Reaction {
    Logistic(f64),
    Brusselator,
    Hires,
    Orego,
    Cubic,
}

/// One problem: the pattern, the linear part on it, the reaction and the data
/// of an integration.
pub struct Family {
    pub name: &'static str,
    pub size: usize,
    pub n: usize,
    /// Columns of every row, increasing.
    pub rows: Vec<Vec<usize>>,
    linear: Vec<Vec<f64>>,
    source: Vec<f64>,
    reaction: Reaction,
    pub y0: Vec<f64>,
    pub span: (f64, f64),
    pub h0: f64,
    /// Absolute tolerance over the relative one.
    pub atol_scale: f64,
}

/// Rows of an `n x n` matrix under assembly, columns in any order.
struct Assembly {
    rows: Vec<Vec<(usize, f64)>>,
}

impl Assembly {
    fn new(n: usize) -> Self {
        Self {
            rows: vec![Vec::new(); n],
        }
    }

    /// Declare `(i, j)` and add `value` to it.
    fn add(&mut self, i: usize, j: usize, value: f64) {
        match self.rows[i].iter_mut().find(|(c, _)| *c == j) {
            Some((_, v)) => *v += value,
            None => self.rows[i].push((j, value)),
        }
    }

    fn finish(mut self) -> (Vec<Vec<usize>>, Vec<Vec<f64>>) {
        self.rows
            .iter_mut()
            .for_each(|row| row.sort_unstable_by_key(|&(c, _)| c));
        self.rows
            .into_iter()
            .map(|row| row.into_iter().unzip())
            .unzip()
    }
}

fn sphere(size: usize) -> Family {
    let (nlat, nlon) = (size, 2 * size);
    let n = nlat * nlon;
    let (dlat, dlon) = (PI / nlat as f64, 2.0 * PI / nlon as f64);
    let colat = |j: usize| (j as f64 + 0.5) * dlat;
    let lon = |i: usize| i as f64 * dlon;
    let diffusivity = |j: usize, i: usize| {
        0.02 * (1.0 + 0.5 * (2.0 * colat(j) + lon(i).sin()).sin() * lon(i).cos())
    };
    let mut a = Assembly::new(n);
    for j in 0..nlat {
        for i in 0..nlon {
            let here = i + nlon * j;
            let area = (j as f64 * dlat).cos() - ((j + 1) as f64 * dlat).cos();
            a.add(here, here, 0.0);
            let mut link = |jj: usize, ii: usize, weight: f64| {
                let face = 0.5 * (diffusivity(j, i) + diffusivity(jj, ii));
                let value = face * weight / area;
                a.add(here, ii + nlon * jj, value);
                a.add(here, here, -value);
            };
            // meridional faces carry sin(colatitude of the face), zero at a pole
            if j > 0 {
                link(j - 1, i, (j as f64 * dlat).sin() / dlat);
            }
            if j + 1 < nlat {
                link(j + 1, i, ((j + 1) as f64 * dlat).sin() / dlat);
            }
            let zonal = dlat / (colat(j).sin() * dlon * dlon);
            link(j, (i + 1) % nlon, zonal);
            link(j, (i + nlon - 1) % nlon, zonal);
        }
    }
    let (rows, linear) = a.finish();
    let y0 = (0..n)
        .map(|c| 0.1 + 0.5 * colat(c / nlon).sin() * (1.0 + (2.0 * lon(c % nlon)).cos()))
        .collect();
    Family {
        name: "sphere",
        size,
        n,
        rows,
        linear,
        source: vec![0.0; n],
        reaction: Reaction::Logistic(4.0),
        y0,
        span: (0.0, 0.5),
        h0: 1.0e-6,
        atol_scale: 1.0e-3,
    }
}

fn band(size: usize) -> Family {
    let (cells, n) = (size, 2 * size);
    let c = (cells as f64 + 1.0).powi(2) / 50.0;
    let mut a = Assembly::new(n);
    let mut source = vec![0.0; n];
    for i in 0..cells {
        for (s, wall) in [(0, 1.0), (1, 3.0)] {
            let k = 2 * i + s;
            a.add(k, k, -2.0 * c);
            // the reaction couples the two species of a cell
            a.add(k, 2 * i + 1 - s, 0.0);
            if i > 0 {
                a.add(k, k - 2, c);
            } else {
                source[k] += c * wall;
            }
            if i + 1 < cells {
                a.add(k, k + 2, c);
            } else {
                source[k] += c * wall;
            }
        }
        source[2 * i] += 1.0;
    }
    let (rows, linear) = a.finish();
    let y0 = (0..cells)
        .flat_map(|i| {
            let x = (i as f64 + 1.0) / (cells as f64 + 1.0);
            [1.0 + (2.0 * PI * x).sin(), 3.0]
        })
        .collect();
    Family {
        name: "band",
        size,
        n,
        rows,
        linear,
        source,
        reaction: Reaction::Brusselator,
        y0,
        span: (0.0, 2.0),
        h0: 1.0e-6,
        atol_scale: 1.0,
    }
}

/// `copies` diagonal blocks with the linear part `block` and the extra
/// reaction entries `extra`.
fn copies(
    size: usize,
    width: usize,
    block: &[(usize, usize, f64)],
    extra: &[(usize, usize)],
) -> (Vec<Vec<usize>>, Vec<Vec<f64>>) {
    let mut a = Assembly::new(size * width);
    for k in 0..size {
        for i in 0..width {
            a.add(k * width + i, k * width + i, 0.0);
        }
        for &(i, j, v) in block {
            a.add(k * width + i, k * width + j, v);
        }
        for &(i, j) in extra {
            a.add(k * width + i, k * width + j, 0.0);
        }
    }
    a.finish()
}

fn hires(size: usize) -> Family {
    let block = [
        (0, 0, -1.71),
        (0, 1, 0.43),
        (0, 2, 8.32),
        (1, 0, 1.71),
        (1, 1, -8.75),
        (2, 2, -10.03),
        (2, 3, 0.43),
        (2, 4, 0.035),
        (3, 1, 8.32),
        (3, 2, 1.71),
        (3, 3, -1.12),
        (4, 4, -1.745),
        (4, 5, 0.43),
        (4, 6, 0.43),
        (5, 3, 0.69),
        (5, 4, 1.71),
        (5, 5, -0.43),
        (5, 6, 0.69),
        (6, 6, -1.81),
        (7, 6, 1.81),
    ];
    let extra = [(5, 5), (5, 7), (6, 5), (6, 7), (7, 5), (7, 7)];
    let (rows, linear) = copies(size, 8, &block, &extra);
    let n = 8 * size;
    let mut source = vec![0.0; n];
    let mut y0 = vec![0.0; n];
    for k in 0..size {
        source[8 * k] = 0.0007;
        y0[8 * k] = 1.0;
        y0[8 * k + 7] = 0.0057;
    }
    Family {
        name: "hires",
        size,
        n,
        rows,
        linear,
        source,
        reaction: Reaction::Hires,
        y0,
        span: (0.0, 321.8122),
        h0: 1.0e-4,
        atol_scale: 1.0e-3,
    }
}

fn orego(size: usize) -> Family {
    let block = [
        (0, 0, 77.27),
        (0, 1, 77.27),
        (1, 1, -1.0 / 77.27),
        (1, 2, 1.0 / 77.27),
        (2, 0, 0.161),
        (2, 2, -0.161),
    ];
    let extra = [(0, 0), (0, 1), (1, 0), (1, 1)];
    let (rows, linear) = copies(size, 3, &block, &extra);
    let n = 3 * size;
    Family {
        name: "orego",
        size,
        n,
        rows,
        linear,
        source: vec![0.0; n],
        reaction: Reaction::Orego,
        y0: (0..n).map(|i| (i % 3) as f64 + 1.0).collect(),
        span: (0.0, 360.0),
        h0: 1.0e-4,
        atol_scale: 1.0e-2,
    }
}

fn random(size: usize) -> Family {
    let n = size;
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut draw = || {
        // xorshift64
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut a = Assembly::new(n);
    for i in 0..n {
        let rate = 10.0_f64.powf(4.0 * i as f64 / n as f64);
        a.add(i, i, -rate);
        for _ in 0..4 {
            let j = (draw() % n as u64) as usize;
            let weight = (draw() % 1001) as f64 / 1000.0 - 0.5;
            if j != i {
                a.add(i, j, 0.4 * rate * weight);
            }
        }
    }
    let (rows, linear) = a.finish();
    Family {
        name: "random",
        size,
        n,
        rows,
        linear,
        source: vec![0.0; n],
        reaction: Reaction::Cubic,
        y0: (0..n).map(|i| 1.0 + 0.5 * (i as f64).sin()).collect(),
        span: (0.0, 2.0),
        h0: 1.0e-6,
        atol_scale: 1.0e-3,
    }
}

impl Family {
    /// The problem `name` at `size`; `None` for an unknown name or a size
    /// without meaning.
    pub fn new(name: &str, size: usize) -> Option<Self> {
        if size < 3 && matches!(name, "sphere" | "band" | "random") || size == 0 {
            return None;
        }
        match name {
            "sphere" => Some(sphere(size)),
            "band" => Some(band(size)),
            "hires" => Some(hires(size)),
            "orego" => Some(orego(size)),
            "random" => Some(random(size)),
            _ => None,
        }
    }

    pub fn rhs(&self, u: &[f64], out: &mut [f64]) {
        for (i, value) in out.iter_mut().enumerate() {
            let mut sum = self.source[i];
            for (&j, a) in self.rows[i].iter().zip(&self.linear[i]) {
                sum += a * u[j];
            }
            *value = sum;
        }
        match self.reaction {
            Reaction::Logistic(rho) => {
                for (o, &v) in out.iter_mut().zip(u) {
                    *o += rho * v * (1.0 - v);
                }
            }
            Reaction::Cubic => {
                for (o, &v) in out.iter_mut().zip(u) {
                    *o -= v * v * v;
                }
            }
            Reaction::Brusselator => {
                for (o, y) in out.chunks_exact_mut(2).zip(u.chunks_exact(2)) {
                    let w = y[0] * y[0] * y[1];
                    o[0] += w - 4.0 * y[0];
                    o[1] += 3.0 * y[0] - w;
                }
            }
            Reaction::Hires => {
                for (o, y) in out.chunks_exact_mut(8).zip(u.chunks_exact(8)) {
                    let w = 280.0 * y[5] * y[7];
                    o[5] -= w;
                    o[6] += w;
                    o[7] -= w;
                }
            }
            Reaction::Orego => {
                for (o, y) in out.chunks_exact_mut(3).zip(u.chunks_exact(3)) {
                    o[0] -= 77.27 * (8.375e-6 * y[0] * y[0] + y[0] * y[1]);
                    o[1] -= y[0] * y[1] / 77.27;
                }
            }
        }
    }

    pub fn jvp(&self, u: &[f64], v: &[f64], out: &mut [f64]) {
        for (i, value) in out.iter_mut().enumerate() {
            let mut sum = 0.0;
            for (&j, a) in self.rows[i].iter().zip(&self.linear[i]) {
                sum += a * v[j];
            }
            *value = sum;
        }
        match self.reaction {
            Reaction::Logistic(rho) => {
                for (o, (&y, &d)) in out.iter_mut().zip(u.iter().zip(v)) {
                    *o += rho * (1.0 - 2.0 * y) * d;
                }
            }
            Reaction::Cubic => {
                for (o, (&y, &d)) in out.iter_mut().zip(u.iter().zip(v)) {
                    *o -= 3.0 * y * y * d;
                }
            }
            Reaction::Brusselator => {
                let points = u.chunks_exact(2).zip(v.chunks_exact(2));
                for (o, (y, d)) in out.chunks_exact_mut(2).zip(points) {
                    let w = 2.0 * y[0] * y[1] * d[0] + y[0] * y[0] * d[1];
                    o[0] += w - 4.0 * d[0];
                    o[1] += 3.0 * d[0] - w;
                }
            }
            Reaction::Hires => {
                let points = u.chunks_exact(8).zip(v.chunks_exact(8));
                for (o, (y, d)) in out.chunks_exact_mut(8).zip(points) {
                    let w = 280.0 * (y[5] * d[7] + y[7] * d[5]);
                    o[5] -= w;
                    o[6] += w;
                    o[7] -= w;
                }
            }
            Reaction::Orego => {
                let points = u.chunks_exact(3).zip(v.chunks_exact(3));
                for (o, (y, d)) in out.chunks_exact_mut(3).zip(points) {
                    let w = y[0] * d[1] + y[1] * d[0];
                    o[0] -= 77.27 * (2.0 * 8.375e-6 * y[0] * d[0] + w);
                    o[1] -= w / 77.27;
                }
            }
        }
    }

    /// CSC arrays of `W = shift I - J(u)` on the pattern. The values come from
    /// `jvp` over groups of columns that share no row.
    pub fn stage_matrix(&self, u: &[f64], shift: f64) -> (Vec<usize>, Vec<usize>, Vec<f64>) {
        let n = self.n;
        let mut columns: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, row) in self.rows.iter().enumerate() {
            for &j in row {
                columns[j].push(i);
            }
        }
        let mut group = vec![usize::MAX; n];
        let mut taken = vec![usize::MAX; n + 1];
        let mut count = 0;
        for j in 0..n {
            for &i in &columns[j] {
                for &k in &self.rows[i] {
                    if group[k] != usize::MAX {
                        taken[group[k]] = j;
                    }
                }
            }
            group[j] = (0..=n).find(|&g| taken[g] != j).expect("a free group");
            count = count.max(group[j] + 1);
        }
        let mut col_ptr = vec![0];
        let mut row_idx = Vec::new();
        for column in &columns {
            row_idx.extend_from_slice(column);
            col_ptr.push(row_idx.len());
        }
        let mut values = vec![0.0; row_idx.len()];
        let (mut seed, mut product) = (vec![0.0; n], vec![0.0; n]);
        for g in 0..count {
            for (s, &h) in seed.iter_mut().zip(&group) {
                *s = if h == g { 1.0 } else { 0.0 };
            }
            self.jvp(u, &seed, &mut product);
            for j in (0..n).filter(|&j| group[j] == g) {
                for p in col_ptr[j]..col_ptr[j + 1] {
                    let i = row_idx[p];
                    values[p] = if i == j { shift } else { 0.0 } - product[i];
                }
            }
        }
        (col_ptr, row_idx, values)
    }
}
