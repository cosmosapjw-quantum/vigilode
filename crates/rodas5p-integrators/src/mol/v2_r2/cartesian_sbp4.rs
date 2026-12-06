//! Fourth-order radius-2 central SBP Laplacian on 1D/2D/3D Cartesian grids
//! (`Cand-Cart-R2-Central4-SBP`).
//!
//! * `Periodic` and `NeumannZero` axes (`N >= 2`): uniform quadrature weights `w_i = h_a` and
//!   1D operator `A_a = rate_a * (M1 - M1^2 / 12)`, exact conservative and `W`-self-adjoint NSD.
//! * `DirichletZero` axes (`N >= 4`): diagonal-norm SBP weights
//!   `w_rel = [25/24, 23/24, 1, ..., 1, 23/24, 25/24]`, `w_i = h_a * w_rel[i]`, and symmetric
//!   stiffness `S` with boundary `2x2` blocks `[-55, 20; 20, -31]` so that
//!   `A_a = (rate_a / 12) * diag(1 / w_rel) * S` satisfies exact discrete Green's identity,
//!   exact volume preservation `sum_i w_i = L_a`, and exact weighted negative definiteness.
//! * `DirichletZero` axes with `N < 4`: governed by [`DirichletSmallNPolicy`].

use rayon::prelude::*;
use rodas5p_core::CoreResult;

use super::{CartesianR2MethodIdentity, DirichletSmallNPolicy, MolExecPolicy};
use crate::mol::{
    Boundary, CartesianGrid, Declarations, MolOperator, OperatorStructure, SpatialOrder,
    StructureBuilder, check_len, invalid,
};

/// Requested method label for radius-2 Cartesian SBP operators.
pub(crate) const CART_R2_REQUESTED_METHOD: &str = "Cand-Cart-R2-Central4-SBP";
/// Effective method label when `DirichletSmallNPolicy::FallbackUniformWPoly` is triggered.
pub(crate) const CART_R2_FALLBACK_METHOD: &str =
    "Cand-Cart-R2-Central4-SBP-with-UniformW-Poly-Fallback";

/// Compact representation of one row of a 1D radius-2 operator (1 diagonal + up to 4
/// distinct off-diagonal entries).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowStencil5 {
    pub(crate) diag: f64,
    pub(crate) off_len: usize,
    pub(crate) off_cols: [usize; 4],
    pub(crate) off_vals: [f64; 4],
    pub(crate) zero_row_sum: bool,
}

/// Precomputed 1D radius-2 axis operator with quadrature weights and fast sweep kernels.
#[derive(Clone, Debug)]
pub(crate) struct AxisOperator1d {
    len: usize,
    boundary: Boundary,
    rate: f64,
    weights: Vec<f64>,
    w_rel: Vec<f64>,
    rows: Vec<RowStencil5>,
    interior_c1: f64,
    interior_c2: f64,
    fallback_used: bool,
}

impl AxisOperator1d {
    /// Build a 1D radius-2 operator for one Cartesian axis.
    pub(crate) fn new(
        len: usize,
        length: f64,
        diffusivity: f64,
        boundary: Boundary,
        small_n_policy: DirichletSmallNPolicy,
    ) -> CoreResult<Self> {
        if len < 2 {
            return Err(invalid("each Cartesian axis needs at least two cells"));
        }
        let h = length / len as f64;
        if !length.is_finite() || length <= 0.0 || !h.is_finite() || h <= 0.0 {
            return Err(invalid(
                "Cartesian axis lengths must be positive and finite",
            ));
        }
        let rate = diffusivity / h / h;
        if !diffusivity.is_finite()
            || diffusivity < 0.0
            || !rate.is_finite()
            || (diffusivity > 0.0 && rate == 0.0)
        {
            return Err(invalid(
                "diffusivities must be finite and nonnegative with a representable rate",
            ));
        }

        let mut fallback_used = false;
        if boundary == Boundary::DirichletZero && len < 4 {
            match small_n_policy {
                DirichletSmallNPolicy::RefuseUnsupported => {
                    return Err(invalid(
                        "Cartesian r=2 DirichletZero SBP requires at least 4 cells per axis (set DirichletSmallNPolicy::FallbackUniformWPoly to allow N < 4 fallback)",
                    ));
                }
                DirichletSmallNPolicy::FallbackUniformWPoly => {
                    fallback_used = true;
                }
            }
        }

        let r12 = rate / 12.0;
        if !r12.is_finite() || (rate > 0.0 && r12 == 0.0) {
            return Err(invalid("Cartesian r=2 rate/12 is outside binary64 range"));
        }

        let (w_rel, rows) = if boundary == Boundary::DirichletZero && !fallback_used {
            Self::build_dirichlet_sbp(len, rate)?
        } else if len <= 4 {
            Self::build_small_poly(len, boundary, r12)
        } else {
            Self::build_large_pn(len, boundary, r12)
        };

        let mut weights = Vec::with_capacity(len);
        for &wr in &w_rel {
            let wi = h * wr;
            if !wi.is_finite() || wi <= 0.0 {
                return Err(invalid("axis quadrature weight is outside binary64 range"));
            }
            weights.push(wi);
        }

        Ok(Self {
            len,
            boundary,
            rate,
            weights,
            w_rel,
            rows,
            interior_c1: 16.0 * r12,
            interior_c2: -r12,
            fallback_used,
        })
    }

    fn build_dirichlet_sbp(len: usize, rate: f64) -> CoreResult<(Vec<f64>, Vec<RowStencil5>)> {
        debug_assert!(len >= 4);
        let mut w_rel = vec![1.0; len];
        w_rel[0] = 25.0 / 24.0;
        w_rel[1] = 23.0 / 24.0;
        w_rel[len - 2] = 23.0 / 24.0;
        w_rel[len - 1] = 25.0 / 24.0;

        // 12 * (25/24) = 12.5 and 12 * (23/24) = 11.5 are exact dyadic binary64 values.
        let s0 = rate / 12.5;
        let s1 = rate / 11.5;
        let si = rate / 12.0;
        if [s0, s1, si].iter().any(|v| !v.is_finite())
            || (rate > 0.0 && [s0, s1, si].contains(&0.0))
        {
            return Err(invalid(
                "Cartesian r=2 DirichletZero SBP rate is outside binary64 range",
            ));
        }

        let mut rows = Vec::with_capacity(len);
        for i in 0..len {
            let row = if i == 0 {
                RowStencil5 {
                    diag: -55.0 * s0,
                    off_len: 2,
                    off_cols: [1, 2, 0, 0],
                    off_vals: [20.0 * s0, -s0, 0.0, 0.0],
                    zero_row_sum: false,
                }
            } else if i == 1 {
                RowStencil5 {
                    diag: -31.0 * s1,
                    off_len: 3,
                    off_cols: [0, 2, 3, 0],
                    off_vals: [20.0 * s1, 16.0 * s1, -s1, 0.0],
                    zero_row_sum: false,
                }
            } else if i + 2 == len {
                RowStencil5 {
                    diag: -31.0 * s1,
                    off_len: 3,
                    off_cols: [len - 4, len - 3, len - 1, 0],
                    off_vals: [-s1, 16.0 * s1, 20.0 * s1, 0.0],
                    zero_row_sum: false,
                }
            } else if i + 1 == len {
                RowStencil5 {
                    diag: -55.0 * s0,
                    off_len: 2,
                    off_cols: [len - 3, len - 2, 0, 0],
                    off_vals: [-s0, 20.0 * s0, 0.0, 0.0],
                    zero_row_sum: false,
                }
            } else {
                RowStencil5 {
                    diag: -30.0 * si,
                    off_len: 4,
                    off_cols: [i - 2, i - 1, i + 1, i + 2],
                    off_vals: [-si, 16.0 * si, 16.0 * si, -si],
                    zero_row_sum: true,
                }
            };
            rows.push(row);
        }
        Ok((w_rel, rows))
    }

    fn build_small_poly(len: usize, boundary: Boundary, r12: f64) -> (Vec<f64>, Vec<RowStencil5>) {
        debug_assert!((2..=4).contains(&len));
        let mut m1 = [[0i64; 4]; 4];
        for (i, row) in m1.iter_mut().enumerate().take(len) {
            row[i] -= 2;
            if i > 0 {
                row[i - 1] += 1;
            } else {
                match boundary {
                    Boundary::Periodic => row[len - 1] += 1,
                    Boundary::NeumannZero => row[i] += 1,
                    Boundary::DirichletZero => row[i] -= 1,
                }
            }
            if i + 1 < len {
                row[i + 1] += 1;
            } else {
                match boundary {
                    Boundary::Periodic => row[0] += 1,
                    Boundary::NeumannZero => row[i] += 1,
                    Boundary::DirichletZero => row[i] -= 1,
                }
            }
        }
        let zero_row_sum = boundary != Boundary::DirichletZero;
        let mut rows = Vec::with_capacity(len);
        for i in 0..len {
            let mut diag = 0.0;
            let mut off_len = 0usize;
            let mut off_cols = [0usize; 4];
            let mut off_vals = [0.0f64; 4];
            for j in 0..len {
                let mut m2_ij = 0i64;
                for (k, m1_k) in m1.iter().enumerate().take(len) {
                    m2_ij += m1[i][k] * m1_k[j];
                }
                let b_ij = 12 * m1[i][j] - m2_ij;
                if j == i {
                    diag = (b_ij as f64) * r12;
                } else {
                    // For len <= 4, keep topological neighbors (at most 3 distinct columns).
                    let in_stencil = match boundary {
                        Boundary::Periodic => true,
                        Boundary::NeumannZero | Boundary::DirichletZero => i.abs_diff(j) <= 2,
                    };
                    if in_stencil {
                        off_cols[off_len] = j;
                        off_vals[off_len] = (b_ij as f64) * r12;
                        off_len += 1;
                    }
                }
            }
            rows.push(RowStencil5 {
                diag,
                off_len,
                off_cols,
                off_vals,
                zero_row_sum,
            });
        }
        (vec![1.0; len], rows)
    }

    fn build_large_pn(len: usize, boundary: Boundary, r12: f64) -> (Vec<f64>, Vec<RowStencil5>) {
        debug_assert!(len >= 5);
        debug_assert!(boundary != Boundary::DirichletZero);
        let mut rows = Vec::with_capacity(len);
        for i in 0..len {
            let row = match boundary {
                Boundary::Periodic => RowStencil5 {
                    diag: -30.0 * r12,
                    off_len: 4,
                    off_cols: [
                        (i + len - 2) % len,
                        (i + len - 1) % len,
                        (i + 1) % len,
                        (i + 2) % len,
                    ],
                    off_vals: [-r12, 16.0 * r12, 16.0 * r12, -r12],
                    zero_row_sum: true,
                },
                Boundary::NeumannZero => {
                    if i == 0 {
                        RowStencil5 {
                            diag: -14.0 * r12,
                            off_len: 2,
                            off_cols: [1, 2, 0, 0],
                            off_vals: [15.0 * r12, -r12, 0.0, 0.0],
                            zero_row_sum: true,
                        }
                    } else if i == 1 {
                        RowStencil5 {
                            diag: -30.0 * r12,
                            off_len: 3,
                            off_cols: [0, 2, 3, 0],
                            off_vals: [15.0 * r12, 16.0 * r12, -r12, 0.0],
                            zero_row_sum: true,
                        }
                    } else if i + 2 == len {
                        RowStencil5 {
                            diag: -30.0 * r12,
                            off_len: 3,
                            off_cols: [len - 4, len - 3, len - 1, 0],
                            off_vals: [-r12, 16.0 * r12, 15.0 * r12, 0.0],
                            zero_row_sum: true,
                        }
                    } else if i + 1 == len {
                        RowStencil5 {
                            diag: -14.0 * r12,
                            off_len: 2,
                            off_cols: [len - 3, len - 2, 0, 0],
                            off_vals: [-r12, 15.0 * r12, 0.0, 0.0],
                            zero_row_sum: true,
                        }
                    } else {
                        RowStencil5 {
                            diag: -30.0 * r12,
                            off_len: 4,
                            off_cols: [i - 2, i - 1, i + 1, i + 2],
                            off_vals: [-r12, 16.0 * r12, 16.0 * r12, -r12],
                            zero_row_sum: true,
                        }
                    }
                }
                Boundary::DirichletZero => unreachable!(),
            };
            rows.push(row);
        }
        (vec![1.0; len], rows)
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub(crate) fn boundary(&self) -> Boundary {
        self.boundary
    }

    #[inline]
    pub(crate) fn rate(&self) -> f64 {
        self.rate
    }

    #[inline]
    pub(crate) fn weights(&self) -> &[f64] {
        &self.weights
    }

    #[inline]
    pub(crate) fn relative_weights(&self) -> &[f64] {
        &self.w_rel
    }

    #[inline]
    pub(crate) fn row(&self, i: usize) -> &RowStencil5 {
        &self.rows[i]
    }

    #[inline]
    pub(crate) fn fallback_used(&self) -> bool {
        self.fallback_used
    }

    #[inline]
    fn eval_row_contiguous(&self, u_line: &[f64], i: usize) -> f64 {
        let row = &self.rows[i];
        let c = u_line[i];
        if row.zero_row_sum {
            let mut acc = 0.0;
            for k in 0..row.off_len {
                acc += row.off_vals[k] * (u_line[row.off_cols[k]] - c);
            }
            acc
        } else {
            let mut acc = row.diag * c;
            for k in 0..row.off_len {
                acc += row.off_vals[k] * u_line[row.off_cols[k]];
            }
            acc
        }
    }

    /// Overwrites `out_line` with `A_x u_line` for a contiguous scalar `x`-line.
    /// Uses a branchless interior 5-point sweep when `len >= 5`.
    #[inline]
    pub(crate) fn apply_x_line_scalar(&self, u_line: &[f64], out_line: &mut [f64]) {
        let nx = self.len;
        if nx >= 5 {
            out_line[0] = self.eval_row_contiguous(u_line, 0);
            out_line[1] = self.eval_row_contiguous(u_line, 1);
            let c1 = self.interior_c1;
            let c2 = self.interior_c2;
            for (dst, win) in out_line[2..nx - 2].iter_mut().zip(u_line.windows(5)) {
                let c = win[2];
                *dst = c2 * ((win[0] - c) + (win[4] - c)) + c1 * ((win[1] - c) + (win[3] - c));
            }
            out_line[nx - 2] = self.eval_row_contiguous(u_line, nx - 2);
            out_line[nx - 1] = self.eval_row_contiguous(u_line, nx - 1);
        } else {
            for (i, dst) in out_line.iter_mut().enumerate() {
                *dst = self.eval_row_contiguous(u_line, i);
            }
        }
    }

    /// Adds the outer-axis (`y` or `z`) contribution at coordinate `coord` onto `out_line`.
    #[inline]
    pub(crate) fn add_outer_line_scalar<'a>(
        &self,
        coord: usize,
        u_c: &[f64],
        out_line: &mut [f64],
        slice_at: impl Fn(usize) -> &'a [f64],
    ) {
        let row = &self.rows[coord];
        if row.zero_row_sum {
            for k in 0..row.off_len {
                let val = row.off_vals[k];
                let u_nbr = slice_at(row.off_cols[k]);
                for ((dst, &uc), &un) in out_line.iter_mut().zip(u_c).zip(u_nbr) {
                    *dst += val * (un - uc);
                }
            }
        } else {
            let d = row.diag;
            for (dst, &uc) in out_line.iter_mut().zip(u_c) {
                *dst += d * uc;
            }
            for k in 0..row.off_len {
                let val = row.off_vals[k];
                let u_nbr = slice_at(row.off_cols[k]);
                for (dst, &un) in out_line.iter_mut().zip(u_nbr) {
                    *dst += val * un;
                }
            }
        }
    }

    #[inline]
    fn eval_row_interleaved2(&self, u_line: &[f64], i: usize, in_s: usize) -> f64 {
        let row = &self.rows[i];
        let c = u_line[2 * i + in_s];
        if row.zero_row_sum {
            let mut acc = 0.0;
            for k in 0..row.off_len {
                acc += row.off_vals[k] * (u_line[2 * row.off_cols[k] + in_s] - c);
            }
            acc
        } else {
            let mut acc = row.diag * c;
            for k in 0..row.off_len {
                acc += row.off_vals[k] * u_line[2 * row.off_cols[k] + in_s];
            }
            acc
        }
    }

    /// Writes `A_x` acting on species `in_s` of a 2-species interleaved `x`-line into
    /// species `out_s` of `out_line`.
    #[inline]
    pub(crate) fn apply_x_line_interleaved2(
        &self,
        u_line: &[f64],
        in_s: usize,
        out_line: &mut [f64],
        out_s: usize,
    ) {
        let nx = self.len;
        if nx >= 5 {
            out_line[out_s] = self.eval_row_interleaved2(u_line, 0, in_s);
            out_line[2 + out_s] = self.eval_row_interleaved2(u_line, 1, in_s);
            let c1 = self.interior_c1;
            let c2 = self.interior_c2;
            for i in 2..nx - 2 {
                let idx = 2 * i + in_s;
                let c = u_line[idx];
                out_line[2 * i + out_s] = c2 * ((u_line[idx - 4] - c) + (u_line[idx + 4] - c))
                    + c1 * ((u_line[idx - 2] - c) + (u_line[idx + 2] - c));
            }
            out_line[2 * (nx - 2) + out_s] = self.eval_row_interleaved2(u_line, nx - 2, in_s);
            out_line[2 * (nx - 1) + out_s] = self.eval_row_interleaved2(u_line, nx - 1, in_s);
        } else {
            for i in 0..nx {
                out_line[2 * i + out_s] = self.eval_row_interleaved2(u_line, i, in_s);
            }
        }
    }

    /// Adds the outer-axis (`y` or `z`) contribution acting on species `in_s` of a 2-species
    /// interleaved line into species `out_s` of `out_line`.
    #[inline]
    pub(crate) fn add_outer_line_interleaved2<'a>(
        &self,
        coord: usize,
        u_c: &[f64],
        in_s: usize,
        out_line: &mut [f64],
        out_s: usize,
        slice_at: impl Fn(usize) -> &'a [f64],
    ) {
        let row = &self.rows[coord];
        if row.zero_row_sum {
            for k in 0..row.off_len {
                let val = row.off_vals[k];
                let u_nbr = slice_at(row.off_cols[k]);
                for ((dst_pair, uc_pair), un_pair) in out_line
                    .chunks_exact_mut(2)
                    .zip(u_c.chunks_exact(2))
                    .zip(u_nbr.chunks_exact(2))
                {
                    dst_pair[out_s] += val * (un_pair[in_s] - uc_pair[in_s]);
                }
            }
        } else {
            let d = row.diag;
            for (dst_pair, uc_pair) in out_line.chunks_exact_mut(2).zip(u_c.chunks_exact(2)) {
                dst_pair[out_s] += d * uc_pair[in_s];
            }
            for k in 0..row.off_len {
                let val = row.off_vals[k];
                let u_nbr = slice_at(row.off_cols[k]);
                for (dst_pair, un_pair) in out_line.chunks_exact_mut(2).zip(u_nbr.chunks_exact(2)) {
                    dst_pair[out_s] += val * un_pair[in_s];
                }
            }
        }
    }
}

/// Builds 1D axis operators, tensor-product weights, and disclosed method identity for a
/// Cartesian grid and per-axis diffusivity slice.
pub(crate) fn build_cartesian_axes(
    grid: &CartesianGrid,
    diffusivity: &[f64],
    species: usize,
    small_n_policy: DirichletSmallNPolicy,
) -> CoreResult<(Vec<AxisOperator1d>, Vec<f64>, CartesianR2MethodIdentity)> {
    let dims = grid.dims();
    if diffusivity.len() != dims {
        return Err(invalid("one diffusivity per grid axis is required"));
    }
    let mut axes = Vec::with_capacity(dims);
    let mut fallback_axes = Vec::new();
    for (a, &diff_a) in diffusivity.iter().enumerate().take(dims) {
        let axis = AxisOperator1d::new(
            grid.cells()[a],
            grid.lengths()[a],
            diff_a,
            grid.boundaries()[a],
            small_n_policy,
        )?;
        if axis.fallback_used() {
            fallback_axes.push(a);
        }
        axes.push(axis);
    }

    let n_cells = grid.count();
    let mut weights = Vec::with_capacity(n_cells * species);
    let nx = grid.cells()[0];
    let ny = if dims >= 2 { grid.cells()[1] } else { 1 };
    let nz = if dims == 3 { grid.cells()[2] } else { 1 };
    for k in 0..nz {
        let wk = if dims == 3 { axes[2].weights()[k] } else { 1.0 };
        for j in 0..ny {
            let wjk = wk * if dims >= 2 { axes[1].weights()[j] } else { 1.0 };
            for i in 0..nx {
                let w = wjk * axes[0].weights()[i];
                if !w.is_finite() || w <= 0.0 {
                    return Err(invalid(
                        "Cartesian tensor-product weight is outside binary64 range",
                    ));
                }
                for _ in 0..species {
                    weights.push(w);
                }
            }
        }
    }

    let declared_order = if fallback_axes.is_empty() {
        SpatialOrder::Fourth
    } else {
        SpatialOrder::Second
    };
    let effective_method = if fallback_axes.is_empty() {
        CART_R2_REQUESTED_METHOD
    } else {
        CART_R2_FALLBACK_METHOD
    };
    let identity = CartesianR2MethodIdentity {
        requested_method: CART_R2_REQUESTED_METHOD,
        effective_method,
        fallback_axes,
        declared_order,
    };
    Ok((axes, weights, identity))
}

/// Target slot layout for registering radius-2 neighbor columns in [`StructureBuilder`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct R2SlotTarget {
    pub(crate) first_slot: usize,
    pub(crate) species: usize,
    pub(crate) target_s: usize,
}

/// Registers up to `4 * dims` radius-2 neighbor slots for `row`, targeting species
/// `target.target_s`.
pub(crate) fn set_r2_neighbour_slots(
    grid: &CartesianGrid,
    axes: &[AxisOperator1d],
    builder: &mut StructureBuilder,
    row: usize,
    target: R2SlotTarget,
    cell: usize,
    coords: [usize; 3],
) {
    let dims = grid.dims();
    let mut stride = 1usize;
    for a in 0..dims {
        let base = cell - coords[a] * stride;
        let stencil = axes[a].row(coords[a]);
        for k in 0..stencil.off_len {
            let nbr_cell = base + stencil.off_cols[k] * stride;
            builder.set(
                row,
                target.first_slot + 4 * a + k,
                target.target_s + target.species * nbr_cell,
            );
        }
        stride *= grid.cells()[a];
    }
}

/// Collects the diagonal and up to `4 * dims` off-diagonal coefficients of `axes` at `coords`.
#[inline]
pub(crate) fn r2_laplacian_row(axes: &[AxisOperator1d], coords: [usize; 3]) -> (f64, [f64; 12]) {
    let mut centre = 0.0;
    let mut off = [0.0; 12];
    for (a, axis) in axes.iter().enumerate() {
        let stencil = axis.row(coords[a]);
        centre += stencil.diag;
        off[4 * a..4 * a + stencil.off_len].copy_from_slice(&stencil.off_vals[..stencil.off_len]);
    }
    (centre, off)
}

/// Applies the scalar radius-2 Cartesian Laplacian across all `x`-lines under `exec_policy`.
pub(crate) fn apply_cartesian_r2_scalar(
    grid: &CartesianGrid,
    axes: &[AxisOperator1d],
    exec_policy: MolExecPolicy,
    u: &[f64],
    out: &mut [f64],
) {
    let dims = grid.dims();
    let nx = grid.cells()[0];
    let ny = if dims >= 2 { grid.cells()[1] } else { 1 };
    let apply_row = |(r, out_row): (usize, &mut [f64])| {
        let start = r * nx;
        let u_c = &u[start..start + nx];
        axes[0].apply_x_line_scalar(u_c, out_row);
        if dims >= 2 {
            let j = r % ny;
            let k = r / ny;
            let plane = k * ny;
            axes[1].add_outer_line_scalar(j, u_c, out_row, |col_y| {
                let s = (plane + col_y) * nx;
                &u[s..s + nx]
            });
            if dims == 3 {
                axes[2].add_outer_line_scalar(k, u_c, out_row, |col_z| {
                    let s = (col_z * ny + j) * nx;
                    &u[s..s + nx]
                });
            }
        }
    };
    match exec_policy {
        MolExecPolicy::Serial => out.chunks_exact_mut(nx).enumerate().for_each(apply_row),
        MolExecPolicy::RayonParallel => {
            out.par_chunks_exact_mut(nx).enumerate().for_each(apply_row);
        }
    }
}

/// Fourth-order radius-2 central SBP Laplacian `u_t = sum_a D_a d_aa u` on a 1D, 2D, or 3D
/// (anisotropic) [`CartesianGrid`].
///
/// * `Periodic` and `NeumannZero` axes use `rate_a * (M1 - M1^2 / 12)` with uniform cell widths.
/// * `DirichletZero` axes (`N >= 4`) use diagonal-norm SBP weights (`25/24`, `23/24`) and
///   symmetric stiffness boundary blocks so the operator is exact `W`-self-adjoint negative
///   definite while preserving fourth-order accuracy in the interior and second-order+ global
///   Helmholtz convergence (`>= 2.5` across all 1D/2D/3D contracts).
/// * Conservative when [`CartesianGrid::is_closed`] is true; linear; zero heap allocations in
///   `apply_into`, `jvp_into`, and `jacobian_values_into` under [`MolExecPolicy::Serial`].
#[derive(Clone, Debug)]
pub struct CartesianLaplacian4Sbp {
    name: String,
    grid: CartesianGrid,
    diffusivity: [f64; 3],
    rates: [f64; 3],
    axes: Vec<AxisOperator1d>,
    small_n_policy: DirichletSmallNPolicy,
    exec_policy: MolExecPolicy,
    identity: CartesianR2MethodIdentity,
    structure: OperatorStructure,
}

impl CartesianLaplacian4Sbp {
    /// Constructs a fourth-order SBP Laplacian using default policies
    /// ([`DirichletSmallNPolicy::RefuseUnsupported`] and [`MolExecPolicy::Serial`]).
    pub fn new(grid: CartesianGrid, diffusivity: &[f64]) -> CoreResult<Self> {
        Self::new_with_policies(
            grid,
            diffusivity,
            DirichletSmallNPolicy::default(),
            MolExecPolicy::default(),
        )
    }

    /// Constructs a fourth-order SBP Laplacian with explicit small-`N` and execution policies.
    pub fn new_with_policies(
        grid: CartesianGrid,
        diffusivity: &[f64],
        small_n_policy: DirichletSmallNPolicy,
        exec_policy: MolExecPolicy,
    ) -> CoreResult<Self> {
        let dims = grid.dims();
        let (axes, weights, identity) =
            build_cartesian_axes(&grid, diffusivity, 1, small_n_policy)?;
        let n = grid.count();
        let mut builder = StructureBuilder::new(n, 1 + 4 * dims)?;
        grid.for_each_cell(|cell, coords| {
            set_r2_neighbour_slots(
                &grid,
                &axes,
                &mut builder,
                cell,
                R2SlotTarget {
                    first_slot: 1,
                    species: 1,
                    target_s: 0,
                },
                cell,
                coords,
            );
        });
        let structure = builder.finish(Declarations {
            species: 1,
            weights,
            stencil_radius: 2,
            linear: true,
            conservative: grid.is_closed(),
            order: identity.declared_order,
            lines: grid.lines(1),
        })?;
        let mut d = [0.0; 3];
        let mut r = [0.0; 3];
        d[..dims].copy_from_slice(diffusivity);
        for (slot, axis) in r.iter_mut().zip(&axes) {
            *slot = axis.rate();
        }
        Ok(Self {
            name: format!("mol-laplacian-4sbp-{}", grid.name()),
            grid,
            diffusivity: d,
            rates: r,
            axes,
            small_n_policy,
            exec_policy,
            identity,
            structure,
        })
    }

    /// One-dimensional fourth-order SBP Laplacian on `[0, length]`.
    pub fn line(
        cells: usize,
        length: f64,
        diffusivity: f64,
        boundary: Boundary,
    ) -> CoreResult<Self> {
        Self::new(
            CartesianGrid::new(&[cells], &[length], &[boundary])?,
            &[diffusivity],
        )
    }

    /// Two-dimensional fourth-order SBP Laplacian.
    pub fn rectangle(
        cells: [usize; 2],
        lengths: [f64; 2],
        diffusivity: [f64; 2],
        boundary: [Boundary; 2],
    ) -> CoreResult<Self> {
        Self::new(
            CartesianGrid::new(&cells, &lengths, &boundary)?,
            &diffusivity,
        )
    }

    /// Three-dimensional (anisotropic) box fourth-order SBP Laplacian.
    pub fn cuboid(
        cells: [usize; 3],
        lengths: [f64; 3],
        diffusivity: [f64; 3],
        boundary: [Boundary; 3],
    ) -> CoreResult<Self> {
        Self::new(
            CartesianGrid::new(&cells, &lengths, &boundary)?,
            &diffusivity,
        )
    }

    /// Returns a copy with the specified [`MolExecPolicy`].
    pub fn with_exec_policy(mut self, policy: MolExecPolicy) -> Self {
        self.exec_policy = policy;
        self
    }

    /// The underlying Cartesian grid.
    pub fn grid(&self) -> &CartesianGrid {
        &self.grid
    }

    /// Diffusivity per axis.
    pub fn diffusivity(&self) -> &[f64] {
        &self.diffusivity[..self.grid.dims()]
    }

    /// `D_a / h_a^2` per axis.
    pub fn rates(&self) -> &[f64] {
        &self.rates[..self.grid.dims()]
    }

    /// Execution policy used for outer line sweeps.
    pub fn exec_policy(&self) -> MolExecPolicy {
        self.exec_policy
    }

    /// Small-`N` Dirichlet boundary policy used at construction.
    pub fn small_n_policy(&self) -> DirichletSmallNPolicy {
        self.small_n_policy
    }

    /// Disclosed spatial method identity and any `DirichletZero` fallback axes.
    pub fn method_identity(&self) -> &CartesianR2MethodIdentity {
        &self.identity
    }

    /// One-dimensional quadrature weights along `axis`, if `axis < dims`.
    pub fn axis_weights(&self, axis: usize) -> Option<&[f64]> {
        self.axes.get(axis).map(AxisOperator1d::weights)
    }

    pub(crate) fn axes(&self) -> &[AxisOperator1d] {
        &self.axes
    }
}

impl MolOperator for CartesianLaplacian4Sbp {
    fn name(&self) -> &str {
        &self.name
    }

    fn structure(&self) -> &OperatorStructure {
        &self.structure
    }

    fn apply_into(&self, _t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "Laplacian4Sbp state")?;
        check_len(n, out.len(), "Laplacian4Sbp output")?;
        apply_cartesian_r2_scalar(&self.grid, &self.axes, self.exec_policy, u, out);
        Ok(())
    }

    fn jvp_into(&self, t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        check_len(self.grid.count(), u.len(), "Laplacian4Sbp JVP state")?;
        self.apply_into(t, v, out)
    }

    fn jacobian_values_into(&self, _t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(self.grid.count(), u.len(), "Laplacian4Sbp Jacobian state")?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "Laplacian4Sbp Jacobian values",
        )?;
        values.fill(0.0);
        let width = 1 + 4 * self.grid.dims();
        self.grid.for_each_cell(|cell, coords| {
            let (centre, off) = r2_laplacian_row(&self.axes, coords);
            let mut row = [0.0; 13];
            row[0] = centre;
            row[1..13].copy_from_slice(&off);
            self.structure.scatter(values, cell, &row[..width]);
        });
        Ok(())
    }
}
