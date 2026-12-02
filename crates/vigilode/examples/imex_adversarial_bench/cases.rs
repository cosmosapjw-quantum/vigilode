//! Shared 10-case stiff IMEX + adversarial benchmark suite (`IMEX-1..6`, `ADV-1..4`).
#![allow(dead_code)]

use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreError, CoreResult};
use rodas5p_integrators::{
    ImexSplitProblem, ImexStiffLinear, MatrixFreeKrylovImexLinear, SparseDirectImexLinear,
    SparseLinearPart,
};
use rodas5p_krylov::GmresConfig;
use serde::Serialize;
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::{DiffusionGrid, SpatialRows};
use vigilode::{CallbackError, Jacobian, Problem, SeparableBlockImexLinear, SeparableImexLinear};

use crate::peers::NoRecyclingKrylovImexLinear;

#[derive(Clone)]
pub struct WallCapGuard {
    start: Instant,
    calls: Arc<AtomicU64>,
    cap_s: f64,
}

impl WallCapGuard {
    pub fn new(cap_s: f64) -> Self {
        Self {
            start: Instant::now(),
            calls: Arc::new(AtomicU64::new(0)),
            cap_s,
        }
    }

    #[inline(always)]
    pub fn check_cb(&self) -> Result<(), CallbackError> {
        let n = self.calls.fetch_add(1, Ordering::Relaxed);
        if (n & 63) == 63 && self.start.elapsed().as_secs_f64() > self.cap_s {
            return Err(CallbackError::Fatal(format!(
                "wall cap {:.1}s exceeded",
                self.cap_s
            )));
        }
        Ok(())
    }

    #[inline(always)]
    pub fn check_core(&self) -> CoreResult<()> {
        let n = self.calls.fetch_add(1, Ordering::Relaxed);
        if (n & 63) == 63 && self.start.elapsed().as_secs_f64() > self.cap_s {
            return Err(CoreError::FatalCallback(format!(
                "wall cap {:.1}s exceeded",
                self.cap_s
            )));
        }
        Ok(())
    }
}

pub fn non_nodal_dense_times(tf: f64) -> Vec<f64> {
    let mut ts = Vec::with_capacity(12);
    ts.push(0.0);
    for k in 0..10 {
        ts.push(tf * ((k as f64) + 0.371) / 10.0);
    }
    ts.push(tf);
    ts
}

pub fn rel_l2_err(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() {
        return f64::INFINITY;
    }
    let mut diff_sq = 0.0_f64;
    let mut norm_sq = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        if !x.is_finite() || !y.is_finite() {
            return f64::INFINITY;
        }
        let d = x - y;
        diff_sq += d * d;
        norm_sq += y * y;
    }
    if !diff_sq.is_finite() || !norm_sq.is_finite() {
        return f64::INFINITY;
    }
    diff_sq.sqrt() / norm_sq.sqrt().max(1.0)
}

pub fn traj_rel_l2_err(u: &[Vec<f64>], u_ref: &[Vec<f64>]) -> f64 {
    if u.len() != u_ref.len() {
        return f64::INFINITY;
    }
    u.iter()
        .zip(u_ref.iter())
        .map(|(a, b)| rel_l2_err(a, b))
        .fold(0.0_f64, f64::max)
}

#[allow(dead_code)]
pub fn traj_weighted_err(u: &[Vec<f64>], u_ref: &[Vec<f64>], a_k: f64) -> f64 {
    if u.len() != u_ref.len() {
        return f64::INFINITY;
    }
    let mut m = 0.0_f64;
    for (row, ref_row) in u.iter().zip(u_ref.iter()) {
        if row.len() != ref_row.len() {
            return f64::INFINITY;
        }
        for (&yi, &ri) in row.iter().zip(ref_row.iter()) {
            if !yi.is_finite() || !ri.is_finite() {
                return f64::INFINITY;
            }
            m = m.max((yi - ri).abs() / (a_k + ri.abs()));
        }
    }
    m
}

pub enum ImexLinearKind {
    Separable(DiffusionGrid, f64),
    SeparableBlock(Vec<(DiffusionGrid, f64)>),
    Sparse(SparseLinearPart),
}

#[derive(Clone, Debug, Serialize)]
pub struct SphereGridMeta {
    pub nt: usize,
    pub np: usize,
    pub linear_rate: f64,
    pub north: Vec<f64>,
    pub south: Vec<f64>,
    pub azimuth: Vec<f64>,
}

pub type ImexRhsFn = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
pub type ImexJvpFn = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

pub struct ImexBenchCase {
    pub id: &'static str,
    pub description: &'static str,
    pub n: usize,
    pub tf: f64,
    pub autonomous: bool,
    pub linear_kind_name: &'static str,
    pub supports_krylov_track: bool,
    pub targets: Vec<f64>,
    pub y0: Vec<f64>,
    pub pattern: SparsityPattern,
    pub linear_kind: ImexLinearKind,
    pub extra_f64: Vec<f64>,
    pub sphere_grid_meta: Option<SphereGridMeta>,
    pub nonlinear_fn: ImexRhsFn,
    pub nonlinear_jvp_fn: ImexJvpFn,
    pub full_rhs_fn: ImexRhsFn,
    pub full_jvp_fn: ImexJvpFn,
    pub full_df_dt_fn: Option<ImexRhsFn>,
    csc_col_ptr: Vec<i64>,
    csc_row_idx: Vec<i64>,
    csc_values: Vec<f64>,
}

fn periodic_2d_pattern(nx: usize, ny: usize) -> Vec<Vec<usize>> {
    let n = nx * ny;
    let mut rows = Vec::with_capacity(n);
    for iy in 0..ny {
        for ix in 0..nx {
            let i = iy * nx + ix;
            let xm = iy * nx + (ix + nx - 1) % nx;
            let xp = iy * nx + (ix + 1) % nx;
            let ym = ((iy + ny - 1) % ny) * nx + ix;
            let yp = ((iy + 1) % ny) * nx + ix;
            let mut cols = vec![i, xm, xp, ym, yp];
            cols.sort_unstable();
            cols.dedup();
            rows.push(cols);
        }
    }
    rows
}

fn two_species_2d_pattern(nx: usize, ny: usize) -> SparsityPattern {
    let ncell = nx * ny;
    let base = periodic_2d_pattern(nx, ny);
    let mut rows = Vec::with_capacity(2 * ncell);
    for (i, r) in base.iter().enumerate() {
        let mut cols = r.clone();
        cols.push(i + ncell);
        cols.sort_unstable();
        rows.push(cols);
    }
    for (i, r) in base.iter().enumerate() {
        let mut cols: Vec<usize> = r.iter().map(|&c| c + ncell).collect();
        cols.push(i);
        cols.sort_unstable();
        rows.push(cols);
    }
    SparsityPattern::from_rows(2 * ncell, &rows).unwrap()
}

fn two_species_1d_pattern(ncell: usize) -> SparsityPattern {
    let mut rows = Vec::with_capacity(2 * ncell);
    for i in 0..ncell {
        let prev = (i + ncell - 1) % ncell;
        let next = (i + 1) % ncell;
        let mut cols = vec![prev, i, next, ncell + i];
        cols.sort_unstable();
        cols.dedup();
        rows.push(cols);
    }
    for i in 0..ncell {
        let prev = (i + ncell - 1) % ncell;
        let next = (i + 1) % ncell;
        let mut cols = vec![i, ncell + prev, ncell + i, ncell + next];
        cols.sort_unstable();
        cols.dedup();
        rows.push(cols);
    }
    SparsityPattern::from_rows(2 * ncell, &rows).unwrap()
}

fn push_periodic_2d_block_csc(
    nx: usize,
    ny: usize,
    diff: f64,
    linear_rate: f64,
    offset: usize,
    col_ptr: &mut Vec<i64>,
    row_idx: &mut Vec<i64>,
    values: &mut Vec<f64>,
) {
    let dx = 1.0 / nx as f64;
    let dy = 1.0 / ny as f64;
    let rx = diff / (dx * dx);
    let ry = diff / (dy * dy);
    let diag_val = -2.0 * rx - 2.0 * ry + linear_rate;
    for iy in 0..ny {
        for ix in 0..nx {
            let col = iy * nx + ix;
            let xm = iy * nx + (ix + nx - 1) % nx;
            let xp = iy * nx + (ix + 1) % nx;
            let ym = ((iy + ny - 1) % ny) * nx + ix;
            let yp = ((iy + 1) % ny) * nx + ix;
            let mut entries = vec![
                (offset + ym, ry),
                (offset + xm, rx),
                (offset + col, diag_val),
                (offset + xp, rx),
                (offset + yp, ry),
            ];
            entries.sort_by_key(|e| e.0);
            // Merge any duplicates while preserving diagonal
            let mut merged: Vec<(usize, f64)> = Vec::with_capacity(entries.len());
            for (r, v) in entries {
                if let Some(last) = merged.last_mut()
                    && last.0 == r
                {
                    last.1 += v;
                } else {
                    merged.push((r, v));
                }
            }
            for (r, v) in merged {
                row_idx.push(r as i64);
                values.push(v);
            }
            col_ptr.push(row_idx.len() as i64);
        }
    }
}

fn sparse_to_csc_i64(lp: &SparseLinearPart) -> (Vec<i64>, Vec<i64>, Vec<f64>) {
    let n = lp.nrows;
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(lp.values.len() + n);
    let mut values = Vec::with_capacity(lp.values.len() + n);
    col_ptr.push(0);
    for col in 0..n {
        let mut entries: Vec<(usize, f64)> = (lp.col_ptr[col]..lp.col_ptr[col + 1])
            .map(|k| (lp.row_idx[k], lp.values[k]))
            .collect();
        if !entries.iter().any(|&(r, _)| r == col) {
            entries.push((col, 0.0));
        }
        entries.sort_by_key(|e| e.0);
        for (r, v) in entries {
            row_idx.push(r as i64);
            values.push(v);
        }
        col_ptr.push(row_idx.len() as i64);
    }
    (col_ptr, row_idx, values)
}

fn sphere_rings_exact(
    nt: usize,
    np: usize,
    radius: f64,
    diffusivity: f64,
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let dt = PI / nt as f64;
    let dp = 2.0 * PI / np as f64;
    let mut north = Vec::with_capacity(nt);
    let mut south = Vec::with_capacity(nt);
    let mut azimuth = Vec::with_capacity(nt);
    for i in 0..nt {
        let sin_mid = ((i as f64 + 0.5) * dt).sin();
        let area = (radius * (0.5 * dt).sin()) * (radius * dp) * (2.0 * sin_mid);
        let theta_rate = |face: usize| {
            if face == 0 || face == nt {
                0.0
            } else {
                diffusivity * ((face as f64 * dt).sin() * dp / dt) / area
            }
        };
        north.push(theta_rate(i));
        south.push(theta_rate(i + 1));
        azimuth.push(diffusivity * (dt / (sin_mid * dp)) / area);
    }
    (north, south, azimuth)
}

fn build_sphere_csc(
    nt: usize,
    np: usize,
    north: &[f64],
    south: &[f64],
    azimuth: &[f64],
    linear_rate: f64,
) -> (Vec<i64>, Vec<i64>, Vec<f64>) {
    let n = nt * np;
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(5 * n);
    let mut values = Vec::with_capacity(5 * n);
    col_ptr.push(0);
    for cr in 0..nt {
        for cx in 0..np {
            let col = cr * np + cx;
            let xm = cr * np + (cx + np - 1) % np;
            let xp = cr * np + (cx + 1) % np;
            let diag_val = -2.0 * azimuth[cr] - north[cr] - south[cr] + linear_rate;
            let mut entries = Vec::with_capacity(5);
            if cr > 0 {
                // Row cr - 1 reads col = (cr, cx) via south[cr - 1]
                entries.push(((cr - 1) * np + cx, south[cr - 1]));
            }
            entries.push((xm, azimuth[cr]));
            entries.push((col, diag_val));
            entries.push((xp, azimuth[cr]));
            if cr + 1 < nt {
                // Row cr + 1 reads col = (cr, cx) via north[cr + 1]
                entries.push(((cr + 1) * np + cx, north[cr + 1]));
            }
            entries.sort_by_key(|e| e.0);
            for (r, v) in entries {
                row_idx.push(r as i64);
                values.push(v);
            }
            col_ptr.push(row_idx.len() as i64);
        }
    }
    (col_ptr, row_idx, values)
}

pub fn build_all_cases() -> Vec<ImexBenchCase> {
    let mut cases = Vec::with_capacity(10);
    let default_targets = vec![1.0e-4, 1.0e-6, 1.0e-8];

    // IMEX-1: 2D Periodic Gray-Scott (64x64, n=8192)
    {
        let (nx, ny) = (64usize, 64usize);
        let ncell = nx * ny;
        let n = 2 * ncell;
        let du = 0.06;
        let dv = 0.03;
        let f_rate = 0.04;
        let k_rate = 0.06;
        let rate_u = -f_rate;
        let rate_v = -(f_rate + k_rate);
        let grid_u = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [du, du]).unwrap();
        let grid_v = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [dv, dv]).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                let y = iy as f64 / ny as f64;
                let s = (PI * x).sin().powi(2) * (PI * y).sin().powi(2);
                let idx = iy * nx + ix;
                y0[idx] = 1.0 - 0.25 * s + 0.05 * (TAU * x).cos();
                y0[ncell + idx] = 0.25 * s + 0.05 * (TAU * y).sin().powi(2);
            }
        }
        let pattern = two_species_2d_pattern(nx, ny);
        let mut csc_col_ptr = Vec::with_capacity(n + 1);
        let mut csc_row_idx = Vec::with_capacity(5 * n);
        let mut csc_values = Vec::with_capacity(5 * n);
        csc_col_ptr.push(0);
        push_periodic_2d_block_csc(
            nx,
            ny,
            du,
            rate_u,
            0,
            &mut csc_col_ptr,
            &mut csc_row_idx,
            &mut csc_values,
        );
        push_periodic_2d_block_csc(
            nx,
            ny,
            dv,
            rate_v,
            ncell,
            &mut csc_col_ptr,
            &mut csc_row_idx,
            &mut csc_values,
        );

        let gu = grid_u.clone();
        let gv = grid_v.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let uv2 = u * v * v;
                out[i] = -uv2 + f_rate;
                out[ncell + i] = uv2;
            }
            Ok(())
        });
        let nonlinear_jvp_fn =
            Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
                for i in 0..ncell {
                    let u = y[i];
                    let v = y[ncell + i];
                    let duv = v * v * vvec[i] + 2.0 * u * v * vvec[ncell + i];
                    out[i] = -duv;
                    out[ncell + i] = duv;
                }
                Ok(())
            });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            gu.apply(&y[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv.apply(&y[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let uv2 = u * v * v;
                out[i] += -uv2 + f_rate * (1.0 - u);
                out[ncell + i] += uv2 - (f_rate + k_rate) * v;
            }
            Ok(())
        });
        let gu2 = grid_u.clone();
        let gv2 = grid_v.clone();
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
            gu2.apply(&vvec[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv2.apply(&vvec[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let duv = v * v * vvec[i] + 2.0 * u * v * vvec[ncell + i];
                out[i] += -duv - f_rate * vvec[i];
                out[ncell + i] += duv - (f_rate + k_rate) * vvec[ncell + i];
            }
            Ok(())
        });
        cases.push(ImexBenchCase {
            id: "IMEX-1",
            description: "2D Periodic Gray-Scott (64x64, n=8192, du=0.06, dv=0.03)",
            n,
            tf: 0.5,
            autonomous: true,
            linear_kind_name: "separable_block_2d",
            supports_krylov_track: false,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::SeparableBlock(vec![(grid_u, rate_u), (grid_v, rate_v)]),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // IMEX-2: 2D Periodic Brusselator (64x64, n=8192)
    {
        let (nx, ny) = (64usize, 64usize);
        let ncell = nx * ny;
        let n = 2 * ncell;
        let a_param = 1.0;
        let b_param = 2.5;
        let du = 0.02;
        let dv = 0.04;
        let rate_u = -(b_param + 1.0);
        let rate_v = 0.0;
        let grid_u = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [du, du]).unwrap();
        let grid_v = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [dv, dv]).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                let y = iy as f64 / ny as f64;
                let idx = iy * nx + ix;
                y0[idx] = a_param + 0.15 * (TAU * x).sin() * (TAU * y).cos();
                y0[ncell + idx] = b_param / a_param + 0.15 * (TAU * x).cos() * (TAU * y).sin();
            }
        }
        let pattern = two_species_2d_pattern(nx, ny);
        let mut csc_col_ptr = Vec::with_capacity(n + 1);
        let mut csc_row_idx = Vec::with_capacity(5 * n);
        let mut csc_values = Vec::with_capacity(5 * n);
        csc_col_ptr.push(0);
        push_periodic_2d_block_csc(
            nx,
            ny,
            du,
            rate_u,
            0,
            &mut csc_col_ptr,
            &mut csc_row_idx,
            &mut csc_values,
        );
        push_periodic_2d_block_csc(
            nx,
            ny,
            dv,
            rate_v,
            ncell,
            &mut csc_col_ptr,
            &mut csc_row_idx,
            &mut csc_values,
        );

        let gu = grid_u.clone();
        let gv = grid_v.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let u2v = u * u * v;
                out[i] = a_param + u2v;
                out[ncell + i] = b_param * u - u2v;
            }
            Ok(())
        });
        let nonlinear_jvp_fn =
            Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
                for i in 0..ncell {
                    let u = y[i];
                    let v = y[ncell + i];
                    let du2v = 2.0 * u * v * vvec[i] + u * u * vvec[ncell + i];
                    out[i] = du2v;
                    out[ncell + i] = b_param * vvec[i] - du2v;
                }
                Ok(())
            });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            gu.apply(&y[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv.apply(&y[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let u2v = u * u * v;
                out[i] += a_param - (b_param + 1.0) * u + u2v;
                out[ncell + i] += b_param * u - u2v;
            }
            Ok(())
        });
        let gu2 = grid_u.clone();
        let gv2 = grid_v.clone();
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
            gu2.apply(&vvec[..ncell], &mut out[..ncell], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            gv2.apply(&vvec[ncell..], &mut out[ncell..], SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let du2v = 2.0 * u * v * vvec[i] + u * u * vvec[ncell + i];
                out[i] += -(b_param + 1.0) * vvec[i] + du2v;
                out[ncell + i] += b_param * vvec[i] - du2v;
            }
            Ok(())
        });
        cases.push(ImexBenchCase {
            id: "IMEX-2",
            description: "2D Periodic Brusselator (64x64, n=8192, D_u=0.02, D_v=0.04)",
            n,
            tf: 0.5,
            autonomous: true,
            linear_kind_name: "separable_block_2d",
            supports_krylov_track: false,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::SeparableBlock(vec![(grid_u, rate_u), (grid_v, rate_v)]),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // IMEX-3: 2D Periodic Allen-Cahn (64x64, n=4096, D=0.01)
    {
        let (nx, ny) = (64usize, 64usize);
        let n = nx * ny;
        let diff = 0.01;
        let grid = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [diff, diff]).unwrap();
        let pattern = SparsityPattern::from_rows(n, &periodic_2d_pattern(nx, ny)).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                let y = iy as f64 / ny as f64;
                y0[iy * nx + ix] =
                    0.4 * (TAU * x).sin() * (TAU * y).cos() + 0.2 * (2.0 * TAU * x + TAU * y).cos();
            }
        }
        let mut csc_col_ptr = Vec::with_capacity(n + 1);
        let mut csc_row_idx = Vec::with_capacity(5 * n);
        let mut csc_values = Vec::with_capacity(5 * n);
        csc_col_ptr.push(0);
        push_periodic_2d_block_csc(
            nx,
            ny,
            diff,
            0.0,
            0,
            &mut csc_col_ptr,
            &mut csc_row_idx,
            &mut csc_values,
        );

        let g1 = grid.clone();
        let g2 = grid.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = 5.0 * (y[i] - y[i] * y[i] * y[i]);
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = 5.0 * (1.0 - 3.0 * y[i] * y[i]) * v[i];
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            g1.apply(y, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..n {
                out[i] += 5.0 * (y[i] - y[i] * y[i] * y[i]);
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            g2.apply(v, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..n {
                out[i] += 5.0 * (1.0 - 3.0 * y[i] * y[i]) * v[i];
            }
            Ok(())
        });
        cases.push(ImexBenchCase {
            id: "IMEX-3",
            description: "2D Periodic Allen-Cahn (64x64, n=4096, D=0.01)",
            n,
            tf: 0.5,
            autonomous: true,
            linear_kind_name: "separable_2d",
            supports_krylov_track: true,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::Separable(grid, 0.0),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // IMEX-4: Sphere Advection-Reaction-Diffusion (48x96, n=4608, diff=0.05)
    {
        let (nt, np) = (48usize, 96usize);
        let n = nt * np;
        let diff = 0.05;
        let linear_rate = -0.5;
        let grid = DiffusionGrid::sphere(nt, np, 1.0, diff).unwrap();
        let pattern = grid.sparsity_pattern().unwrap();
        let dt = PI / nt as f64;
        let dp = TAU / np as f64;
        let mut y0 = vec![0.0; n];
        let mut q = vec![0.0; n];
        for r in 0..nt {
            let theta = (r as f64 + 0.5) * dt;
            for x in 0..np {
                let phi = x as f64 * dp;
                let idx = r * np + x;
                y0[idx] = 0.4 + 0.2 * theta.sin() * phi.cos() + 0.1 * (2.0 * theta).cos();
                q[idx] = 1.2 + 0.6 * theta.sin() * (2.0 * phi).sin();
            }
        }
        let (north, south, azimuth) = sphere_rings_exact(nt, np, 1.0, diff);
        let (csc_col_ptr, csc_row_idx, csc_values) =
            build_sphere_csc(nt, np, &north, &south, &azimuth, linear_rate);
        let sphere_meta = SphereGridMeta {
            nt,
            np,
            linear_rate,
            north,
            south,
            azimuth,
        };
        let extra_f64 = q.clone();
        let q1 = Arc::new(q);
        let q2 = Arc::clone(&q1);
        let q3 = Arc::clone(&q1);
        let q4 = Arc::clone(&q1);
        let adv_coeff = 0.5 / (2.0 * dp);
        let g1 = grid.clone();
        let g2 = grid.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (y[next] - y[prev]);
                    out[i] = adv + q1[i] * y[i] * (1.0 - y[i]);
                }
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (v[next] - v[prev]);
                    out[i] = adv + q2[i] * (1.0 - 2.0 * y[i]) * v[i];
                }
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            g1.apply(y, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (y[next] - y[prev]);
                    out[i] += linear_rate * y[i] + adv + q3[i] * y[i] * (1.0 - y[i]);
                }
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            g2.apply(v, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for r in 0..nt {
                let row = r * np;
                for x in 0..np {
                    let i = row + x;
                    let prev = row + (x + np - 1) % np;
                    let next = row + (x + 1) % np;
                    let adv = -adv_coeff * (v[next] - v[prev]);
                    out[i] += linear_rate * v[i] + adv + q4[i] * (1.0 - 2.0 * y[i]) * v[i];
                }
            }
            Ok(())
        });
        cases.push(ImexBenchCase {
            id: "IMEX-4",
            description: "Sphere Advection-Reaction-Diffusion (48x96, n=4608, diff=0.05)",
            n,
            tf: 0.2,
            autonomous: true,
            linear_kind_name: "separable_sphere",
            supports_krylov_track: false,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::Separable(grid, linear_rate),
            extra_f64,
            sphere_grid_meta: Some(sphere_meta),
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // IMEX-5: 1D Stiff Viscous Burgers-Reaction (n=512, D=0.05)
    {
        let n = 512usize;
        let dx = 1.0 / n as f64;
        let diff = 0.05;
        let c = diff / (dx * dx);
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(3 * n);
        let mut values = Vec::with_capacity(3 * n);
        let mut pat_rows = Vec::with_capacity(n);
        col_ptr.push(0);
        for col in 0..n {
            let prev = (col + n - 1) % n;
            let next = (col + 1) % n;
            let mut entries = vec![(prev, c), (col, -2.0 * c), (next, c)];
            entries.sort_by_key(|e| e.0);
            for (r, v) in entries {
                row_idx.push(r);
                values.push(v);
            }
            col_ptr.push(row_idx.len());
            let mut prows = vec![prev, col, next];
            prows.sort_unstable();
            pat_rows.push(prows);
        }
        let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap();
        let (csc_col_ptr, csc_row_idx, csc_values) = sparse_to_csc_i64(&lp);
        let pattern = SparsityPattern::from_rows(n, &pat_rows).unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| {
                let x = i as f64 * dx;
                0.5 + 0.3 * (TAU * x).sin() + 0.1 * (2.0 * TAU * x).cos()
            })
            .collect();
        let lp1 = lp.clone();
        let lp2 = lp.clone();
        let burg_scale = 0.5 / (2.0 * dx);
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * (y[next] * y[next] - y[prev] * y[prev]);
                out[i] = adv + y[i] * (1.0 - y[i]);
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * 2.0 * (y[next] * v[next] - y[prev] * v[prev]);
                out[i] = adv + (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &yc) in y.iter().enumerate() {
                for k in lp1.col_ptr[col]..lp1.col_ptr[col + 1] {
                    out[lp1.row_idx[k]] += lp1.values[k] * yc;
                }
            }
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * (y[next] * y[next] - y[prev] * y[prev]);
                out[i] += adv + y[i] * (1.0 - y[i]);
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &vc) in v.iter().enumerate() {
                for k in lp2.col_ptr[col]..lp2.col_ptr[col + 1] {
                    out[lp2.row_idx[k]] += lp2.values[k] * vc;
                }
            }
            for i in 0..n {
                let prev = (i + n - 1) % n;
                let next = (i + 1) % n;
                let adv = -burg_scale * 2.0 * (y[next] * v[next] - y[prev] * v[prev]);
                out[i] += adv + (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok(())
        });
        cases.push(ImexBenchCase {
            id: "IMEX-5",
            description: "1D Stiff Viscous Burgers-Reaction (n=512, D=0.05 periodic)",
            n,
            tf: 0.2,
            autonomous: true,
            linear_kind_name: "sparse_1d",
            supports_krylov_track: true,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::Sparse(lp),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // IMEX-6: Noncommuting Stiff Prothero-Robinson-Reaction (n=256)
    {
        let n = 256usize;
        let mut s_off = vec![0.0; n - 1];
        for (i, slot) in s_off.iter_mut().enumerate() {
            let frac = i as f64 / (n - 2) as f64;
            *slot = 10.0 + 50_000.0 * frac;
        }
        let mut diag = vec![0.0; n];
        for i in 0..n {
            let left = if i > 0 { s_off[i - 1] } else { 0.0 };
            let right = if i + 1 < n { s_off[i] } else { 0.0 };
            let damp = 1.0 + 0.5 * (PI * i as f64 / n as f64).cos();
            diag[i] = -(left + right + damp);
        }
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(3 * n);
        let mut values = Vec::with_capacity(3 * n);
        let mut pat_rows = Vec::with_capacity(n);
        col_ptr.push(0);
        for col in 0..n {
            let mut prows = Vec::with_capacity(3);
            if col > 0 {
                row_idx.push(col - 1);
                values.push(s_off[col - 1]);
                prows.push(col - 1);
            }
            row_idx.push(col);
            values.push(diag[col]);
            prows.push(col);
            if col + 1 < n {
                row_idx.push(col + 1);
                values.push(s_off[col]);
                prows.push(col + 1);
            }
            col_ptr.push(row_idx.len());
            pat_rows.push(prows);
        }
        let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap();
        let (csc_col_ptr, csc_row_idx, csc_values) = sparse_to_csc_i64(&lp);
        let pattern = SparsityPattern::from_rows(n, &pat_rows).unwrap();
        let q: Vec<f64> = (0..n)
            .map(|i| 1.5 + 0.8 * (0.17 * i as f64).sin())
            .collect();

        let mut extra_f64 = Vec::with_capacity(n + n + (n - 1));
        extra_f64.extend_from_slice(&q);
        extra_f64.extend_from_slice(&diag);
        extra_f64.extend_from_slice(&s_off);

        let mut y0 = vec![0.0; n];
        for (i, yi) in y0.iter_mut().enumerate() {
            *yi = 1.0 + 0.2 * (0.1 * i as f64).sin() + 0.02 * (0.3 * i as f64).sin();
        }

        let apply_lp = |lp: &SparseLinearPart, x: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &xc) in x.iter().enumerate() {
                for k in lp.col_ptr[col]..lp.col_ptr[col + 1] {
                    out[lp.row_idx[k]] += lp.values[k] * xc;
                }
            }
        };

        let lp1 = lp.clone();
        let lp2 = lp.clone();
        let lp3 = lp.clone();
        let q1 = Arc::new(q);
        let q2 = Arc::clone(&q1);
        let q3 = Arc::clone(&q1);
        let q4 = Arc::clone(&q1);
        let diag_arc = Arc::new(diag);
        let soff_arc = Arc::new(s_off);

        let nonlinear_fn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let ys = 1.0 + 0.2 * (2.0 * t + 0.1 * i as f64).sin();
                let dys = 0.4 * (2.0 * t + 0.1 * i as f64).cos();
                let ys_prev = if i > 0 {
                    1.0 + 0.2 * (2.0 * t + 0.1 * (i - 1) as f64).sin()
                } else {
                    0.0
                };
                let ys_next = if i + 1 < n {
                    1.0 + 0.2 * (2.0 * t + 0.1 * (i + 1) as f64).sin()
                } else {
                    0.0
                };
                let mut l_ys = diag_arc[i] * ys;
                if i > 0 {
                    l_ys += soff_arc[i - 1] * ys_prev;
                }
                if i + 1 < n {
                    l_ys += soff_arc[i] * ys_next;
                }
                out[i] = dys - l_ys - q1[i] * (y[i] * y[i] * y[i] - ys * ys * ys);
            }
            Ok(())
        });

        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = -3.0 * q2[i] * y[i] * y[i] * v[i];
            }
            Ok(())
        });

        let nl_rhs = Arc::clone(&nonlinear_fn);
        let full_rhs_fn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            apply_lp(&lp1, y, out);
            let mut ys_l = vec![0.0; n];
            nl_rhs(t, y, &mut ys_l)?;
            for i in 0..n {
                out[i] += ys_l[i];
            }
            Ok(())
        });

        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            apply_lp(&lp2, v, out);
            for i in 0..n {
                out[i] += -3.0 * q3[i] * y[i] * y[i] * v[i];
            }
            Ok(())
        });

        let full_df_dt_fn = Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| {
            let mut dys = vec![0.0; n];
            let mut d2ys = vec![0.0; n];
            let mut l_dys = vec![0.0; n];
            for i in 0..n {
                let arg = 2.0 * t + 0.1 * i as f64;
                dys[i] = 0.4 * arg.cos();
                d2ys[i] = -0.8 * arg.sin();
            }
            apply_lp(&lp3, &dys, &mut l_dys);
            for i in 0..n {
                let ys = 1.0 + 0.2 * (2.0 * t + 0.1 * i as f64).sin();
                out[i] = d2ys[i] - l_dys[i] + 3.0 * q4[i] * ys * ys * dys[i];
            }
            Ok(())
        });

        cases.push(ImexBenchCase {
            id: "IMEX-6",
            description: "Noncommuting Stiff Prothero-Robinson-Reaction (n=256)",
            n,
            tf: 0.5,
            autonomous: false,
            linear_kind_name: "sparse_1d",
            supports_krylov_track: true,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::Sparse(lp),
            extra_f64,
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: Some(full_df_dt_fn),
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // ADV-1: Periodic 1D 2-species Brusselator with stiff nonlinear reaction (n=512=2*256, k_r=60.0)
    {
        let ncell = 256usize;
        let n = 2 * ncell;
        let dx = 1.0 / ncell as f64;
        let du = 0.02;
        let dv = 0.04;
        let cu = du / (dx * dx);
        let cv = dv / (dx * dx);
        let k_r = 60.0;

        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(3 * n);
        let mut values = Vec::with_capacity(3 * n);
        col_ptr.push(0);
        for col in 0..ncell {
            let prev = (col + ncell - 1) % ncell;
            let next = (col + 1) % ncell;
            let mut entries = vec![(prev, cu), (col, -2.0 * cu), (next, cu)];
            entries.sort_by_key(|e| e.0);
            for (r, v) in entries {
                row_idx.push(r);
                values.push(v);
            }
            col_ptr.push(row_idx.len());
        }
        for col in 0..ncell {
            let prev = ncell + (col + ncell - 1) % ncell;
            let diag_c = ncell + col;
            let next = ncell + (col + 1) % ncell;
            let mut entries = vec![(prev, cv), (diag_c, -2.0 * cv), (next, cv)];
            entries.sort_by_key(|e| e.0);
            for (r, v) in entries {
                row_idx.push(r);
                values.push(v);
            }
            col_ptr.push(row_idx.len());
        }
        let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap();
        let (csc_col_ptr, csc_row_idx, csc_values) = sparse_to_csc_i64(&lp);
        let pattern = two_species_1d_pattern(ncell);

        let mut y0 = vec![0.0; n];
        for i in 0..ncell {
            let phi = TAU * (i as f64) / (ncell as f64);
            y0[i] = 1.0 + 0.3 * phi.sin() + 0.1 * (2.0 * phi).cos();
            y0[ncell + i] = 3.4 + 0.3 * phi.cos() - 0.1 * (2.0 * phi).sin();
        }

        let lp1 = lp.clone();
        let lp2 = lp.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let u2v = u * u * v;
                out[i] = k_r * (1.0 + u2v - 4.4 * u);
                out[ncell + i] = k_r * (3.4 * u - u2v);
            }
            Ok(())
        });
        let nonlinear_jvp_fn =
            Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
                for i in 0..ncell {
                    let u = y[i];
                    let v = y[ncell + i];
                    let du = vvec[i];
                    let dv = vvec[ncell + i];
                    let du2v = 2.0 * u * v * du + u * u * dv;
                    out[i] = k_r * (du2v - 4.4 * du);
                    out[ncell + i] = k_r * (3.4 * du - du2v);
                }
                Ok(())
            });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &yc) in y.iter().enumerate() {
                for k in lp1.col_ptr[col]..lp1.col_ptr[col + 1] {
                    out[lp1.row_idx[k]] += lp1.values[k] * yc;
                }
            }
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let u2v = u * u * v;
                out[i] += k_r * (1.0 + u2v - 4.4 * u);
                out[ncell + i] += k_r * (3.4 * u - u2v);
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], vvec: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &vc) in vvec.iter().enumerate() {
                for k in lp2.col_ptr[col]..lp2.col_ptr[col + 1] {
                    out[lp2.row_idx[k]] += lp2.values[k] * vc;
                }
            }
            for i in 0..ncell {
                let u = y[i];
                let v = y[ncell + i];
                let du = vvec[i];
                let dv = vvec[ncell + i];
                let du2v = 2.0 * u * v * du + u * u * dv;
                out[i] += k_r * (du2v - 4.4 * du);
                out[ncell + i] += k_r * (3.4 * du - du2v);
            }
            Ok(())
        });

        cases.push(ImexBenchCase {
            id: "ADV-1",
            description: "Stiff-Reaction 1D Periodic Brusselator (n=512=2*256, k_r=60.0)",
            n,
            tf: 0.15,
            autonomous: true,
            linear_kind_name: "sparse_1d",
            supports_krylov_track: true,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::Sparse(lp),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // ADV-2: Advection-dominated 2D periodic (48x48, n=2304, D=2e-3, vx=2.5, vy=-1.75)
    {
        let (nx, ny) = (48usize, 48usize);
        let n = nx * ny;
        let diff = 2.0e-3;
        let vx = 2.5;
        let vy = -1.75;
        let dx = 1.0 / nx as f64;
        let dy = 1.0 / ny as f64;
        let ax = vx / (2.0 * dx);
        let ay = vy / (2.0 * dy);
        let grid = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [diff, diff]).unwrap();
        let pattern = SparsityPattern::from_rows(n, &periodic_2d_pattern(nx, ny)).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            let y = iy as f64 / ny as f64;
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                y0[iy * nx + ix] = 0.5
                    + 0.25 * (TAU * x).sin() * (TAU * y).cos()
                    + 0.15 * (2.0 * TAU * x - TAU * y).cos();
            }
        }
        let mut csc_col_ptr = Vec::with_capacity(n + 1);
        let mut csc_row_idx = Vec::with_capacity(5 * n);
        let mut csc_values = Vec::with_capacity(5 * n);
        csc_col_ptr.push(0);
        push_periodic_2d_block_csc(
            nx,
            ny,
            diff,
            0.0,
            0,
            &mut csc_col_ptr,
            &mut csc_row_idx,
            &mut csc_values,
        );

        let g1 = grid.clone();
        let g2 = grid.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for iy in 0..ny {
                let ym = ((iy + ny - 1) % ny) * nx;
                let yp = ((iy + 1) % ny) * nx;
                let row = iy * nx;
                for ix in 0..nx {
                    let i = row + ix;
                    let left = row + (ix + nx - 1) % nx;
                    let right = row + (ix + 1) % nx;
                    let down = ym + ix;
                    let up = yp + ix;
                    out[i] =
                        -ax * (y[right] - y[left]) - ay * (y[up] - y[down]) + y[i] * (1.0 - y[i]);
                }
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for iy in 0..ny {
                let ym = ((iy + ny - 1) % ny) * nx;
                let yp = ((iy + 1) % ny) * nx;
                let row = iy * nx;
                for ix in 0..nx {
                    let i = row + ix;
                    let left = row + (ix + nx - 1) % nx;
                    let right = row + (ix + 1) % nx;
                    let down = ym + ix;
                    let up = yp + ix;
                    out[i] = -ax * (v[right] - v[left]) - ay * (v[up] - v[down])
                        + (1.0 - 2.0 * y[i]) * v[i];
                }
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            g1.apply(y, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for iy in 0..ny {
                let ym = ((iy + ny - 1) % ny) * nx;
                let yp = ((iy + 1) % ny) * nx;
                let row = iy * nx;
                for ix in 0..nx {
                    let i = row + ix;
                    let left = row + (ix + nx - 1) % nx;
                    let right = row + (ix + 1) % nx;
                    let down = ym + ix;
                    let up = yp + ix;
                    out[i] +=
                        -ax * (y[right] - y[left]) - ay * (y[up] - y[down]) + y[i] * (1.0 - y[i]);
                }
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            g2.apply(v, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for iy in 0..ny {
                let ym = ((iy + ny - 1) % ny) * nx;
                let yp = ((iy + 1) % ny) * nx;
                let row = iy * nx;
                for ix in 0..nx {
                    let i = row + ix;
                    let left = row + (ix + nx - 1) % nx;
                    let right = row + (ix + 1) % nx;
                    let down = ym + ix;
                    let up = yp + ix;
                    out[i] += -ax * (v[right] - v[left]) - ay * (v[up] - v[down])
                        + (1.0 - 2.0 * y[i]) * v[i];
                }
            }
            Ok(())
        });

        cases.push(ImexBenchCase {
            id: "ADV-2",
            description: "Advection-Dominated 2D Periodic Reaction-Advection-Diffusion (48x48, n=2304)",
            n,
            tf: 0.35,
            autonomous: true,
            linear_kind_name: "separable_2d",
            supports_krylov_track: false,
            targets: default_targets.clone(),
            y0,
            pattern,
            linear_kind: ImexLinearKind::Separable(grid, 0.0),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // ADV-3: Ultra-tight 5th-order regime (48x48, n=2304, D=0.05, N=0.5*sin(y))
    {
        let (nx, ny) = (48usize, 48usize);
        let n = nx * ny;
        let diff = 0.05;
        let grid = DiffusionGrid::periodic_box::<2>([nx, ny], [1.0, 1.0], [diff, diff]).unwrap();
        let pattern = SparsityPattern::from_rows(n, &periodic_2d_pattern(nx, ny)).unwrap();
        let mut y0 = vec![0.0; n];
        for iy in 0..ny {
            let y = iy as f64 / ny as f64;
            for ix in 0..nx {
                let x = ix as f64 / nx as f64;
                y0[iy * nx + ix] = 0.6 * (TAU * x).sin() * (TAU * y).cos()
                    + 0.3 * (2.0 * TAU * x + TAU * y).cos()
                    + 0.2;
            }
        }
        let mut csc_col_ptr = Vec::with_capacity(n + 1);
        let mut csc_row_idx = Vec::with_capacity(5 * n);
        let mut csc_values = Vec::with_capacity(5 * n);
        csc_col_ptr.push(0);
        push_periodic_2d_block_csc(
            nx,
            ny,
            diff,
            0.0,
            0,
            &mut csc_col_ptr,
            &mut csc_row_idx,
            &mut csc_values,
        );

        let g1 = grid.clone();
        let g2 = grid.clone();
        let nonlinear_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = 0.5 * y[i].sin();
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = 0.5 * y[i].cos() * v[i];
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            g1.apply(y, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..n {
                out[i] += 0.5 * y[i].sin();
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            g2.apply(v, out, SpatialRows::Serial)
                .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
            for i in 0..n {
                out[i] += 0.5 * y[i].cos() * v[i];
            }
            Ok(())
        });

        cases.push(ImexBenchCase {
            id: "ADV-3",
            description: "Smooth 5th-Order Sine-Gordon Diffusion (48x48, n=2304, D=0.05)",
            n,
            tf: 0.4,
            autonomous: true,
            linear_kind_name: "separable_2d",
            supports_krylov_track: false,
            targets: vec![1.0e-4, 1.0e-6, 1.0e-8, 1.0e-9],
            y0,
            pattern,
            linear_kind: ImexLinearKind::Separable(grid, 0.0),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: None,
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    // ADV-4: Non-self-adjoint 1D periodic L + time-localized Gaussian forcing (n=512, tf=0.3)
    {
        let n = 512usize;
        let dx = 1.0 / n as f64;
        let diff = 0.03;
        let c_drift = 1.5;
        let diff_c = diff / (dx * dx);
        let drift_c = c_drift / (2.0 * dx);
        // Row r: diff_c * (y[prev] - 2*y[r] + y[next]) - drift_c * (y[next] - y[prev])
        // So in column col:
        //   row prev = (col + n - 1) % n: col is next(prev) -> diff_c - drift_c
        //   row col: -2.0 * diff_c
        //   row next = (col + 1) % n: col is prev(next) -> diff_c + drift_c
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(3 * n);
        let mut values = Vec::with_capacity(3 * n);
        let mut pat_rows = Vec::with_capacity(n);
        col_ptr.push(0);
        for col in 0..n {
            let prev = (col + n - 1) % n;
            let next = (col + 1) % n;
            let mut entries = vec![
                (prev, diff_c - drift_c),
                (col, -2.0 * diff_c),
                (next, diff_c + drift_c),
            ];
            entries.sort_by_key(|e| e.0);
            for (r, v) in entries {
                row_idx.push(r);
                values.push(v);
            }
            col_ptr.push(row_idx.len());
            let mut prows = vec![prev, col, next];
            prows.sort_unstable();
            pat_rows.push(prows);
        }
        let lp = SparseLinearPart::new(n, n, col_ptr, row_idx, values).unwrap();
        let (csc_col_ptr, csc_row_idx, csc_values) = sparse_to_csc_i64(&lp);
        let pattern = SparsityPattern::from_rows(n, &pat_rows).unwrap();
        let y0: Vec<f64> = (0..n)
            .map(|i| {
                let x = i as f64 * dx;
                0.15 + 0.1 * (TAU * x).sin() + 0.05 * (2.0 * TAU * x).cos()
            })
            .collect();
        let gauss_x: Vec<f64> = (0..n)
            .map(|i| {
                let x = i as f64 * dx;
                (-80.0 * (x - 0.5) * (x - 0.5)).exp()
            })
            .collect();
        let gx1 = Arc::new(gauss_x);
        let gx2 = Arc::clone(&gx1);
        let gx3 = Arc::clone(&gx1);
        let gx4 = Arc::clone(&gx1);
        let gx5 = Arc::clone(&gx1);
        let lp1 = lp.clone();
        let lp2 = lp.clone();

        let nonlinear_fn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            let dt_mid = t - 0.15;
            let pulse = 18.0 * (-400.0 * dt_mid * dt_mid).exp();
            for i in 0..n {
                let yi = y[i];
                out[i] = yi * (1.0 - yi) * (yi - 0.25) + pulse * gx1[i] * (1.2 - yi);
            }
            Ok(())
        });
        let nonlinear_jvp_fn = Arc::new(move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            let dt_mid = t - 0.15;
            let pulse = 18.0 * (-400.0 * dt_mid * dt_mid).exp();
            for i in 0..n {
                let yi = y[i];
                let d_cubic = -3.0 * yi * yi + 2.5 * yi - 0.25;
                out[i] = (d_cubic - pulse * gx2[i]) * v[i];
            }
            Ok(())
        });
        let full_rhs_fn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &yc) in y.iter().enumerate() {
                for k in lp1.col_ptr[col]..lp1.col_ptr[col + 1] {
                    out[lp1.row_idx[k]] += lp1.values[k] * yc;
                }
            }
            let dt_mid = t - 0.15;
            let pulse = 18.0 * (-400.0 * dt_mid * dt_mid).exp();
            for i in 0..n {
                let yi = y[i];
                out[i] += yi * (1.0 - yi) * (yi - 0.25) + pulse * gx3[i] * (1.2 - yi);
            }
            Ok(())
        });
        let full_jvp_fn = Arc::new(move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            for (col, &vc) in v.iter().enumerate() {
                for k in lp2.col_ptr[col]..lp2.col_ptr[col + 1] {
                    out[lp2.row_idx[k]] += lp2.values[k] * vc;
                }
            }
            let dt_mid = t - 0.15;
            let pulse = 18.0 * (-400.0 * dt_mid * dt_mid).exp();
            for i in 0..n {
                let yi = y[i];
                let d_cubic = -3.0 * yi * yi + 2.5 * yi - 0.25;
                out[i] += (d_cubic - pulse * gx4[i]) * v[i];
            }
            Ok(())
        });
        let full_df_dt_fn = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            let dt_mid = t - 0.15;
            let dpulse = 18.0 * (-800.0 * dt_mid) * (-400.0 * dt_mid * dt_mid).exp();
            for i in 0..n {
                out[i] = dpulse * gx5[i] * (1.2 - y[i]);
            }
            Ok(())
        });

        cases.push(ImexBenchCase {
            id: "ADV-4",
            description: "Non-Self-Adjoint 1D Periodic Advection-Diffusion + Pulse (n=512, tf=0.3)",
            n,
            tf: 0.3,
            autonomous: false,
            linear_kind_name: "sparse_1d",
            supports_krylov_track: true,
            targets: default_targets,
            y0,
            pattern,
            linear_kind: ImexLinearKind::Sparse(lp),
            extra_f64: Vec::new(),
            sphere_grid_meta: None,
            nonlinear_fn,
            nonlinear_jvp_fn,
            full_rhs_fn,
            full_jvp_fn,
            full_df_dt_fn: Some(full_df_dt_fn),
            csc_col_ptr,
            csc_row_idx,
            csc_values,
        });
    }

    cases
}

impl ImexBenchCase {
    pub fn csc_slices(&self) -> (&[i64], &[i64], &[f64]) {
        (&self.csc_col_ptr, &self.csc_row_idx, &self.csc_values)
    }

    pub fn csc_apply(&self, x: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        for (col, &xc) in x.iter().enumerate() {
            let start = self.csc_col_ptr[col] as usize;
            let end = self.csc_col_ptr[col + 1] as usize;
            for k in start..end {
                out[self.csc_row_idx[k] as usize] += self.csc_values[k] * xc;
            }
        }
    }

    pub fn build_linear(&self) -> Box<dyn ImexStiffLinear> {
        match &self.linear_kind {
            ImexLinearKind::Separable(grid, rate) => {
                Box::new(SeparableImexLinear::new(grid, *rate, SpatialRows::Serial).unwrap())
            }
            ImexLinearKind::SeparableBlock(specs) => {
                let blocks = specs
                    .iter()
                    .map(|(g, r)| SeparableImexLinear::new(g, *r, SpatialRows::Serial).unwrap())
                    .collect();
                Box::new(SeparableBlockImexLinear::new(blocks).unwrap())
            }
            ImexLinearKind::Sparse(lp) => {
                Box::new(SparseDirectImexLinear::new(lp, SparseLuPath::FlopThreshold).unwrap())
            }
        }
    }

    pub fn build_krylov_linear(
        &self,
        recycling: bool,
        gmres_cfg: GmresConfig,
    ) -> Option<Box<dyn ImexStiffLinear>> {
        if !self.supports_krylov_track {
            return None;
        }
        let apply_l_fn: Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync> =
            match &self.linear_kind {
                ImexLinearKind::Separable(grid, rate) => {
                    let g = grid.clone();
                    let r = *rate;
                    Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
                        g.apply(x, out, SpatialRows::Serial)
                            .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
                        if r != 0.0 {
                            for (dst, &xi) in out.iter_mut().zip(x.iter()) {
                                *dst += r * xi;
                            }
                        }
                        Ok(())
                    })
                }
                ImexLinearKind::SeparableBlock(specs) => {
                    let specs_c = specs.clone();
                    Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
                        let mut offset = 0usize;
                        for (g, r) in &specs_c {
                            let dim = g.dimension();
                            g.apply(
                                &x[offset..offset + dim],
                                &mut out[offset..offset + dim],
                                SpatialRows::Serial,
                            )
                            .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
                            if *r != 0.0 {
                                for (dst, &xi) in out[offset..offset + dim]
                                    .iter_mut()
                                    .zip(&x[offset..offset + dim])
                                {
                                    *dst += *r * xi;
                                }
                            }
                            offset += dim;
                        }
                        Ok(())
                    })
                }
                ImexLinearKind::Sparse(lp) => {
                    let lp_c = lp.clone();
                    Arc::new(move |_t: f64, x: &[f64], out: &mut [f64]| {
                        out.fill(0.0);
                        for (col, &xc) in x.iter().enumerate() {
                            for k in lp_c.col_ptr[col]..lp_c.col_ptr[col + 1] {
                                out[lp_c.row_idx[k]] += lp_c.values[k] * xc;
                            }
                        }
                        Ok(())
                    })
                }
            };
        if recycling {
            Some(Box::new(
                MatrixFreeKrylovImexLinear::new(self.n, true, apply_l_fn, gmres_cfg).unwrap(),
            ))
        } else {
            Some(Box::new(
                NoRecyclingKrylovImexLinear::new(self.n, true, apply_l_fn, gmres_cfg).unwrap(),
            ))
        }
    }

    pub fn build_imex_problem(&self, guard: &WallCapGuard) -> ImexSplitProblem {
        let nl = Arc::clone(&self.nonlinear_fn);
        let jvp = Arc::clone(&self.nonlinear_jvp_fn);
        let g1 = guard.clone();
        let g2 = guard.clone();
        ImexSplitProblem::new(
            self.id,
            self.n,
            self.autonomous,
            Arc::new(move |t, y, out| {
                g1.check_core()?;
                nl(t, y, out)
            }),
        )
        .unwrap()
        .with_nonlinear_jvp(Arc::new(move |t, y, v, out| {
            g2.check_core()?;
            jvp(t, y, v, out)
        }))
    }

    pub fn build_vigilode_problem(&self, guard: &WallCapGuard) -> Problem {
        let rhs = Arc::clone(&self.full_rhs_fn);
        let jvp = Arc::clone(&self.full_jvp_fn);
        let dt = self.full_df_dt_fn.clone();
        let g1 = guard.clone();
        let g2 = guard.clone();
        let g3 = guard.clone();
        let core_to_cb = |e: CoreError| -> CallbackError {
            match e {
                CoreError::FatalCallback(s) => CallbackError::Fatal(s),
                other => CallbackError::Fatal(other.to_string()),
            }
        };
        let mut p = Problem::new(self.n, move |t, y, out| {
            g1.check_cb()?;
            rhs(t, y, out).map_err(core_to_cb)
        })
        .jacobian(Jacobian::sparse_jvp(
            self.pattern.clone(),
            move |t, y, v, out| {
                g2.check_cb()?;
                jvp(t, y, v, out).map_err(core_to_cb)
            },
        ));
        if self.autonomous {
            p = p.autonomous();
        } else if let Some(ft_fn) = dt {
            p = p.time_derivative(move |t, y, out| {
                g3.check_cb()?;
                ft_fn(t, y, out).map_err(core_to_cb)
            });
        }
        p
    }
}
